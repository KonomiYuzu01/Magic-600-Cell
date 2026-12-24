"""The spending guard of K2's paid solver-agent units: one locked ledger, one hard cap, a reservation before every request.

`send` is the only way to the API. It checks the final request body against the list of what has a price here, reserves the
worst case, hands the bytes to the driver's transport once, and books what the returned usage costs.

- The body may hold only what `BODY` lists: the priced model, text, client tools, cache lifetimes with a price, global
  inference at standard speed. Server tools, fallbacks, containers, images, files and every other field are refused.
- The worst case is the whole prompt at the dearest price a prompt token can have, which is the one-hour cache write, and
  the body's whole `max_tokens`. A prompt has at most as many tokens as the body has bytes, with `HIDDEN` for what the API
  adds and the unit's earlier output for the thinking that a signature may hold. A count of the same body lowers that to
  the count x 1.15 + 1,000; a count above that bound proves it wrong, and the request is not sent.
- A reservation belongs to the digest of the bytes and to one dispatch. A reply settles it once, with an id that no other
  reply had, the reserved model, and a usage in which every count has a price. Any other reply leaves it reserved and stops
  everything. A request that timed out, or whose process died, stays reserved too, and nothing releases it. Two units never
  have the same body open, so that no exchanged reply moves a cost from one unit to another.
- The cap is USD 100 for all runs together; a unit of M3 may cost USD 8 and one of M6 USD 4, and no other task is paid. No
  argument raises that: `credit_left` can only make a reservation stricter.
- From a unit's second request on, a usage without a cache read stops the unit. A usage above its reservation stops
  everything, because the bound was wrong.

The ledger lies under the home folder, so every checkout of one user shares it, and `create` makes it once. Each of its
lines is one JSON record, chained to the line before by its SHA-256. A second small file, the head, holds the number and
the chain of the last record and is written after it. So a changed, cut, shortened or older ledger is refused, and one
without its head too; after a crash between the two writes the ledger is one record longer, and that record counts. A
person looks at a refused ledger; it is not repaired here.

What this does not stop: a person who edits both files by hand, puts back an older copy of both, removes both, changes this
file, or works as another user or with another home folder has another budget. The spend limit of the account in the Claude
Console is the independent second lock.

    python -B renderer/shell/k2_reference/spend.py estimate   the cost formula on the planned cases
    python -B renderer/shell/k2_reference/spend.py create     makes the ledger, once
    python -B renderer/shell/k2_reference/spend.py status     what is settled, reserved and left

It holds no API client, reads no key and calls nothing by itself. Standard library only.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import sys
import time
from collections.abc import Callable
from contextlib import contextmanager
from decimal import Decimal
from pathlib import Path

# Amounts are whole nano-dollars, so no sum is rounded: USD 1 for a million tokens is 1,000 nano-dollars for one token.
USD = 1_000_000_000
CAP = 100 * USD
UNIT_CAPS = {"M3": 8 * USD, "M6": 4 * USD}
OUTPUT_LIMIT = 16_000
MODEL = "claude-opus-5-6"
# The one price table, in nano-dollars for one token (Claude API, model page of Claude Opus 5.6). A model that is not in
# it has no price, and a request without a price is not sent.
PRICES_DATE = "2026-12-24"
PRICES = {"claude-opus-5-6": {"input": 4_000, "write_5m": 5_000, "write_1h": 8_000, "read": 200, "output": 20_000}}

RATES = ("input", "write_5m", "write_1h", "read", "output")

# The tokens that the API adds to a prompt: its own text about tools is 285 for Claude Opus 5.6, and each tool and turn has a
# frame of a few tokens. The rest is room.
HIDDEN = 2_000

# What a request may hold, after the reference of POST /v1/messages (read on PRICES_DATE), as shapes for `odd`. Only these
# fields and values have a known price. Without `inference_geo` a workspace's own default would choose, and "us" costs more.
CACHE = {"type": {"ephemeral"}, "ttl": {"5m", "1h"}}
TEXT = {"type": {"text"}, "text": str, "citations": None, "cache_control": CACHE}
BLOCKS = [(TEXT,
           {"type": {"thinking"}, "thinking": str, "signature": str},
           {"type": {"redacted_thinking"}, "data": str},
           {"type": {"tool_use"}, "id": str, "name": str, "input": dict, "caller": {"type": {"direct"}}, "toolset_name": None,
            "cache_control": CACHE},
           {"type": {"tool_result"}, "tool_use_id": str, "content": (str, [TEXT]), "is_error": bool, "cache_control": CACHE})]
BODY = {
    "model": str, "max_tokens": int, "inference_geo": {"global"}, "service_tier": {"standard_only"},
    "messages": [{"role": {"user", "assistant", "system"}, "content": (str, BLOCKS)}],
    "system": (str, [TEXT]),
    "tools": [{"type": {"custom"}, "name": str, "description": str, "input_schema": dict, "strict": bool,
               "eager_input_streaming": bool, "cache_control": CACHE}],
    "tool_choice": {"type": {"auto"}, "disable_parallel_tool_use": bool},
    "thinking": {"type": {"adaptive"}, "display": {"summarized", "omitted"}},
    "output_config": {"effort": {"low", "medium", "high", "xhigh", "max"}},
    "cache_control": CACHE, "stream": bool, "metadata": {"user_id": str}}
NEEDED = ("model", "max_tokens", "inference_geo", "messages")

# A returned usage: the four counts with a price, the two parts of the cache writes, and what has to be standard.
COUNTS = ("input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens")
WRITES = ("ephemeral_5m_input_tokens", "ephemeral_1h_input_tokens")
STANDARD = {"service_tier": "standard", "inference_geo": "global", "speed": "standard"}

LEDGER_FORMAT = "m600-k2-spend/3"
LEDGER = Path.home() / ".magic600" / "k2-spend" / "ledger.jsonl"
UNIT = re.compile(r"[a-z0-9-]+/(M\d+)/[1-9]\d*")
LOCK_SECONDS = 30.0
NO_LEDGER = "there is no ledger: `create` makes it once, and a lost one is looked for first"


class Refused(Exception):
    """The request is not sent."""


class Damaged(Refused):
    """The ledger cannot be trusted, so nothing is sent until a person has looked at it."""


def price(model: str) -> dict[str, int]:
    if model not in PRICES:
        raise Refused(f"no price is known for {model!r}")
    return PRICES[model]


def estimate(prefix: int, decisions: int, observation: int, reply: int, cached: bool = True, model: str = MODEL) -> dict:
    """The cost of one unit with a fixed prefix of `prefix` tokens, `decisions` requests, and `observation` and `reply`
    tokens for each, thinking included. It holds while each request comes within five minutes of the one before.
    Without the cache every request writes its whole prompt again."""
    # A prompt is the one before with its reply and the next observation: the cache reads the first and writes the rest.
    write = prefix + decisions * observation + (decisions - 1) * reply
    read = (prefix * (decisions - 1) + observation * decisions * (decisions - 1) // 2
            + reply * (decisions - 1) * (decisions - 2) // 2)
    output = decisions * reply
    if not cached:
        write, read = write + read, 0
    rates = price(model)
    nano = rates["write_5m"] * write + rates["read"] * read + rates["output"] * output
    return {"write": write, "read": read, "output": output, "usd": nano / USD}


def worst_case(prompt_tokens: int, output_limit: int, model: str) -> int:
    """What one request can cost at most: its whole prompt at the dearest prompt price, and its whole output limit."""
    rates = price(model)
    return prompt_tokens * max(rates[name] for name in RATES if name != "output") + output_limit * rates["output"]


def whole(value: object) -> bool:
    return type(value) is int and value >= 0


def odd(value: object, shape: object, where: str) -> str | None:
    """Where `value` first leaves `shape`, or None. A shape is a type, None, a set of words, a list with the shape of every
    item, a dict with the shape of every field that may be there, or a tuple of shapes of which one has to fit."""
    if isinstance(shape, tuple):
        found = [odd(value, one, where) for one in shape]
        return None if None in found else max(found, key=len)
    if isinstance(shape, dict) and type(value) is dict:
        found = [odd(one, shape[name], f"{where}.{name}") if name in shape else f"{where}.{name}" for name, one in value.items()]
        return next((place for place in found if place), None)
    if isinstance(shape, list) and type(value) is list:
        found = (odd(one, shape[0], f"{where}[{number}]") for number, one in enumerate(value))
        return next((place for place in found if place), None)
    if isinstance(shape, set):
        return None if type(value) is str and value in shape else where
    return None if value is None and shape is None or type(value) is shape else where


def authorized(body: dict) -> tuple[bytes, dict]:
    """The bytes to send for `body`, and what they say. A body with anything that has no known price is refused."""
    try:
        payload = json.dumps(body, ensure_ascii=False, allow_nan=False, separators=(",", ":")).encode("utf-8")
    except (TypeError, ValueError) as error:
        raise Refused(f"the body is no JSON: {error}") from None
    asked = json.loads(payload)
    place = odd(asked, BODY, "body")
    if place:
        raise Refused(f"{place} is not on the list of what has a price")
    for name in NEEDED:
        if name not in asked:
            raise Refused(f"the body has no {name}")
    price(asked["model"])
    if not 0 < asked["max_tokens"] <= OUTPUT_LIMIT:
        raise Refused(f"max_tokens is at most {OUTPUT_LIMIT}, and not 0")
    return payload, asked


def nothing(value: object) -> bool:
    """Whether a field that this file does not know counts nothing."""
    if isinstance(value, (dict, list)):
        return all(map(nothing, value.values() if isinstance(value, dict) else value))
    return value is None or isinstance(value, str) or type(value) in (int, float) and value == 0


def usage_cost(usage: object, rates: dict[str, int]) -> tuple[int, dict[str, int]]:
    """The cost of a returned usage at `rates`, and its four counts. It is refused as unknown when a count is missing, when
    the parts of the cache writes are not their total, and when anything else in it counts something or is not standard. A
    write without its parts may have been either, so it costs what a one-hour write costs."""
    if not isinstance(usage, dict) or not all(whole(usage.get(name)) for name in COUNTS):
        raise Refused("the usage is unknown")
    tokens = {name: usage[name] for name in COUNTS}
    written = tokens["cache_creation_input_tokens"]
    parts = usage.get("cache_creation")
    if parts is None:
        parts = {WRITES[1]: written}
    if not isinstance(parts, dict):
        raise Refused("the usage is unknown")
    five, hour = (parts.get(name, 0) for name in WRITES)
    if not whole(five) or not whole(hour) or five + hour != written or not nothing(
            [value for name, value in parts.items() if name not in WRITES]):
        raise Refused("the usage is unknown: its cache writes do not add up")
    for name, value in usage.items():
        if name in COUNTS or name == "cache_creation" or value is None:
            continue
        if name in STANDARD:
            known = value == STANDARD[name]
        elif name == "output_tokens_details":  # parts of the output, which has its price
            known = isinstance(value, dict) and all(whole(part) and part <= tokens["output_tokens"] for part in value.values())
        elif name == "iterations":  # a body of BODY has one attempt: known when that says what the usage says, and no more
            known = (isinstance(value, list) and len(value) == 1 and isinstance(value[0], dict)
                     and value[0].get("type") == "message"
                     and all(whole(value[0].get(count)) and value[0][count] == tokens[count] for count in COUNTS)
                     and all(part in (None, usage.get(field), STANDARD.get(field))
                             or field not in usage and field not in STANDARD and nothing(part)
                             for field, part in value[0].items() if field != "type"))
        else:
            known = nothing(value)
        if not known:
            raise Refused(f"the usage is unknown: {name} has no price here")
    return (rates["input"] * tokens["input_tokens"] + rates["write_1h"] * hour + rates["write_5m"] * five
            + rates["read"] * tokens["cache_read_input_tokens"] + rates["output"] * tokens["output_tokens"]), tokens


@contextmanager
def locked(path: Path):
    """Holds the ledger's lock file. The system frees it when its process ends, however it ends."""
    if not path.parent.is_dir():
        raise Damaged(NO_LEDGER)
    with open(path.with_suffix(".lock"), "a+b") as file:
        deadline = time.monotonic() + LOCK_SECONDS
        while True:
            try:
                file.seek(0)
                if os.name == "nt":
                    import msvcrt
                    msvcrt.locking(file.fileno(), msvcrt.LK_NBLCK, 1)
                else:
                    import fcntl
                    fcntl.flock(file.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
                break
            except OSError:
                if time.monotonic() > deadline:
                    raise Refused("another process holds the ledger") from None
                time.sleep(0.02)
        try:
            yield
        finally:
            file.seek(0)
            if os.name == "nt":
                msvcrt.locking(file.fileno(), msvcrt.LK_UNLCK, 1)
            else:
                fcntl.flock(file.fileno(), fcntl.LOCK_UN)


def chained(record: dict, before: str) -> str:
    body = json.dumps(record, sort_keys=True, separators=(",", ":"))
    return hashlib.sha256((before + body).encode("utf-8")).hexdigest()


class Books:
    """What the ledger's records add up to."""

    def __init__(self) -> None:
        self.settled = 0
        self.open: dict[str, dict] = {}
        self.units: dict[str, dict] = {}
        self.replies: set[str] = set()
        self.requests = 0
        self.stopped: str | None = None
        self.records = 0
        self.chain = ""

    def take(self, record: dict) -> None:
        if record["kind"] == "reserve":
            unit = self.units.setdefault(record["unit"], {"requests": 0, "settled": 0, "output": 0, "stopped": None})
            unit["requests"] += 1
            self.requests += 1
            if record["id"] != f"r{self.requests}":
                raise ValueError("a reservation is out of order")
            if not all(whole(record["rates"][name]) for name in RATES) or not whole(record["nano"]):
                raise ValueError("a reservation has no amount")
            self.open[record["id"]] = record | {"request": unit["requests"]}
        elif record["kind"] == "settle":
            unit = self.units[self.open.pop(record["id"])["unit"]]
            if not whole(record["nano"]) or record["reply"] in self.replies:
                raise ValueError("a settlement has no amount or a reply that was booked before")
            self.replies.add(record["reply"])
            unit["settled"] += record["nano"]
            unit["output"] += record["usage"]["output_tokens"]
            self.settled += record["nano"]
            unit["stopped"] = unit["stopped"] or record["unit_stopped"]
            self.stopped = self.stopped or record["run_stopped"]
        elif record["kind"] == "stop":
            self.stopped = self.stopped or record["run_stopped"]
        else:
            raise ValueError(f"unknown record {record['kind']!r}")

    def reserved(self, unit: str | None = None) -> int:
        return sum(row["nano"] for row in self.open.values() if unit in (None, row["unit"]))


class Ledger:
    """The one ledger of all runs. Every call reads the whole file under the lock, so two processes never both fit."""

    def __init__(self) -> None:
        self.path = LEDGER
        self.head = LEDGER.with_name("head.json")

    def create(self) -> None:
        """Makes the ledger, once. An existing one is never replaced, because an empty ledger would free the cap."""
        self.path.parent.mkdir(parents=True, exist_ok=True)
        with locked(self.path):
            if self.path.exists() or self.head.exists():
                raise Refused("the ledger, or its head, exists already")
            self._append({"kind": "open", "format": LEDGER_FORMAT}, Books())

    def _append(self, record: dict, books: Books) -> None:
        chain = chained(record, books.chain)
        with open(self.path, "ab") as file:
            file.write((json.dumps(record | {"chain": chain}, separators=(",", ":")) + "\n").encode("utf-8"))
            file.flush()
            os.fsync(file.fileno())
        self._mark(books.records + 1, chain)

    def _mark(self, records: int, chain: str) -> None:
        """Moves the head on. Until the new one is in place the old one stays."""
        fresh = self.head.with_suffix(".new")
        with open(fresh, "wb") as file:
            file.write(json.dumps({"records": records, "chain": chain}, separators=(",", ":")).encode("utf-8"))
            file.flush()
            os.fsync(file.fileno())
        os.replace(fresh, self.head)

    def _read(self) -> Books:
        if not self.path.is_file():
            raise Damaged(NO_LEDGER)
        if not self.head.is_file():
            raise Damaged("the ledger has no head, so nobody knows whether its end is there")
        books = Books()
        raw = self.path.read_bytes()
        try:
            head = json.loads(self.head.read_bytes())
            if not raw.endswith(b"\n"):
                raise ValueError("the last line is cut off")
            for number, line in enumerate(raw.decode("utf-8").splitlines(), 1):
                record = json.loads(line)
                chain = record.pop("chain")
                if chain != chained(record, books.chain):
                    raise ValueError(f"line {number} was changed")
                books.records, books.chain = number, chain
                if number == head["records"] and chain != head["chain"]:
                    raise ValueError("it differs from its head")
                if number > 1:
                    books.take(record)
                elif record.get("kind") != "open" or record.get("format") != LEDGER_FORMAT:
                    raise ValueError(f"the first line is no {LEDGER_FORMAT}")
            if not whole(head["records"]) or not head["records"] or books.records > head["records"] + 1:
                raise ValueError("it runs on beyond its head")
            if books.records < head["records"]:
                raise ValueError("it is shorter than its head: records are missing")
        except (ValueError, KeyError, TypeError, AttributeError) as error:
            raise Damaged(f"the ledger is damaged: {error}") from None
        if books.records > head["records"]:  # a process died between the last record and its head
            self._mark(books.records, books.chain)
        return books

    def _reserve(self, unit: str, payload: bytes, asked: dict, counted: int | None, credit_left: str | int | None) -> str:
        """Reserves one request at its worst case and answers its id, or refuses."""
        task = UNIT.fullmatch(unit)
        if not task or task[1] not in UNIT_CAPS:
            raise Refused(f"{unit!r} is no paid unit; a unit is named run/task/number, and the paid tasks are "
                          f"{' and '.join(UNIT_CAPS)}")
        with locked(self.path):
            books = self._read()
            state = books.units.get(unit, {"settled": 0, "output": 0, "stopped": None})
            if books.stopped or state["stopped"]:
                raise Refused(f"stopped: {books.stopped or state['stopped']}")
            digest = hashlib.sha256(payload).hexdigest()
            if any(row["body"] == digest and row["unit"] != unit for row in books.open.values()):
                raise Refused("another unit has the same body open: name the unit in metadata.user_id")
            prompt = len(payload) + HIDDEN + state["output"]
            if counted is not None and counted > prompt:
                raise Refused("the count is above the bound of the body's bytes")
            if counted is not None:
                prompt = min(prompt, -(-counted * 115 // 100) + 1_000)
            nano = worst_case(prompt, asked["max_tokens"], asked["model"])
            reserved = books.reserved() + nano
            if books.settled + reserved > CAP:
                raise Refused("the request does not fit under the cap")
            if credit_left is not None and reserved > Decimal(str(credit_left)) * USD:
                raise Refused("the request does not fit into the credit that is left")
            if state["settled"] + books.reserved(unit) + nano > UNIT_CAPS[task[1]]:
                raise Refused(f"the request does not fit under the cap of a unit of {task[1]}")
            name = f"r{books.requests + 1}"
            self._append({"kind": "reserve", "id": name, "unit": unit, "body": digest,
                          "model": asked["model"], "prompt_tokens": prompt, "output_limit": asked["max_tokens"], "nano": nano,
                          "prices": PRICES_DATE, "rates": price(asked["model"])}, books)
        return name

    def _settle(self, name: str, answer: object) -> dict:
        """Books what the request really cost, at the rates of its reservation: a table that changed since then reprices
        nothing. A reply that does not belong to it, or that nobody can price, books nothing and stops everything."""
        with locked(self.path):
            books = self._read()
            row = books.open[name]
            try:
                sent, reply = answer if isinstance(answer, tuple) and len(answer) == 2 else (None, None)
                if sent != row["body"]:
                    raise Refused("the answer belongs to another request")
                if not isinstance(reply, dict) or not isinstance(reply.get("id"), str) or not reply["id"]:
                    raise Refused("the reply has no id")
                if reply["id"] in books.replies:
                    raise Refused(f"the reply {reply['id']} was booked before")
                if reply.get("model") != row["model"]:
                    raise Refused("another model replied")
                nano, tokens = usage_cost(reply.get("usage"), row["rates"])
            except Refused as error:
                self._append({"kind": "stop", "id": name, "run_stopped": f"{name}: {error}"}, books)
                raise Refused(f"{error}; {name} stays reserved, and nothing more is sent") from None
            prompt = sum(tokens.values()) - tokens["output_tokens"]
            over = prompt > row["prompt_tokens"] or tokens["output_tokens"] > row["output_limit"] or nano > row["nano"]
            record = {"kind": "settle", "id": name, "reply": reply["id"], "nano": nano, "usage": tokens,
                      "unit_stopped": "no cache read from the second request on"
                      if row["request"] > 1 and not tokens["cache_read_input_tokens"] else None,
                      "run_stopped": f"{name} used more than its reservation" if over else None}
            self._append(record, books)
        return {"usd": nano / USD, "stop": record["run_stopped"] or record["unit_stopped"]}

    def status(self) -> dict:
        with locked(self.path):
            books = self._read()
        left = CAP - books.settled - books.reserved()
        return {"settled": books.settled / USD, "reserved": books.reserved() / USD, "left": left / USD,
                "open": sorted(books.open), "stopped": books.stopped,
                "units": {unit: {"requests": state["requests"], "settled": state["settled"] / USD, "stopped": state["stopped"]}
                          for unit, state in books.units.items()}}


def send(unit: str, body: dict, transport: Callable[[bytes], tuple[str, dict]], count: Callable[[dict], int] | None = None,
         credit_left: str | int | None = None) -> tuple[dict, dict]:
    """Sends one request of `unit`, or raises `Refused`, and answers the reply and {"usd", "stop"}: `stop` says why the unit,
    or everything, ends here. `transport` gets the bytes to send, sends them once, without a retry, and answers the SHA-256
    of what it sent and the reply as a dict. `count` gets the same body and answers its counted tokens. `credit_left` is
    what the account still holds, in dollars, when that is less than the cap leaves. Whatever the transport raises comes
    through, and the request stays reserved."""
    payload, asked = authorized(body)
    counted = None
    if count is not None:
        counted = count(json.loads(payload))
        if not whole(counted) or not counted:
            raise Refused("a count is a positive whole number")
    ledger = Ledger()
    name = ledger._reserve(unit, payload, asked, counted, credit_left)
    answer = transport(payload)
    booked = ledger._settle(name, answer)
    return answer[1], booked


# The planned units: a prefix of 12,000 tokens and 1,000 tokens of observation for each decision.
PLAN = {"M3": (12_000, 40, 1_000, 1_500), "M6": (12_000, 20, 1_000, 1_800)}
CASES = (("expected", 1, True), ("twice the tokens", 2, True), ("three times", 3, True), ("the cache never hits", 1, False))


def planned(task: str, times: int = 1, cached: bool = True) -> float:
    """A planned unit's cost with `times` the tokens of each decision; the prefix stays."""
    prefix, decisions, observation, reply = PLAN[task]
    return estimate(prefix, decisions, times * observation, times * reply, cached)["usd"]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("action", choices=("estimate", "create", "status"))
    action = parser.parse_args(argv).action
    try:
        if action == "estimate":
            print(f"USD for one unit, prices of {PRICES_DATE}; the cap is {CAP // USD}")
            print(f"{'case':<22}{'M3':>8}{'M6':>8}{'one pair':>10}{'3 pairs':>10}{'7 pairs':>10}")
            for name, times, cached in CASES:
                m3, m6 = planned("M3", times, cached), planned("M6", times, cached)
                print(f"{name:<22}{m3:>8.2f}{m6:>8.2f}{m3 + m6:>10.2f}{3 * (m3 + m6):>10.1f}{7 * (m3 + m6):>10.1f}")
        elif action == "create":
            Ledger().create()
            print("the ledger is ready")
        else:
            print(json.dumps(Ledger().status(), indent=1))
    except Refused as error:
        print(f"refused: {error}")
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
