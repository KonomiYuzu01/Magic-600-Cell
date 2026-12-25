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
- The USD 100 cap is a guarantee for all runs together (it never trusts `count` and always weighs the full payload-byte
  bound). A unit's cap (USD 8 for M3, USD 4 for M6, and no other task is paid) is not a guarantee: a wrong count can take a
  unit past its cap by one request, never past the USD 100, and the unit then stops. No argument raises any cap:
  `credit_left` can only make a reservation stricter.
- From a unit's second request on, a usage with zero cache reads stops the unit; a null cache read count is no proof
  of a miss and never does. A null cache count books the whole reservation only if the known charges stay within
  it; if the known charges alone are more, they are booked and everything stops, as for any bound that failed.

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
from decimal import Decimal, InvalidOperation
from pathlib import Path

# Amounts are whole nano-dollars, so no sum is rounded: USD 1 for a million tokens is 1,000 nano-dollars for one token.
USD = 1_000_000_000
CAP = 100 * USD
UNIT_CAPS = {"M3": 8 * USD, "M6": 4 * USD}
OUTPUT_LIMIT = 16_000
MAX_TOKENS = 10**12
MAX_WHOLE = 10**18
# Plausibility floor only (not a proof): the USD 100 cap never trusts a count and always uses the full payload-byte bound.
MAX_BYTES_PER_TOKEN = 64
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
# fields and values have a known price. Without `inference_geo` or `service_tier` a workspace's own default would choose, and
# "us" or "priority" costs more.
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
NEEDED = ("model", "max_tokens", "inference_geo", "service_tier", "messages", "metadata")
PLAIN = (dict, list, str, int, float, bool, type(None))

# A returned usage: the four counts with a price, the two parts of the cache writes, what has to be standard, the final
# stop_reason values, and the known harmless extra fields listed by name.
COUNTS = ("input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens")
CACHE_COUNTS = ("cache_creation_input_tokens", "cache_read_input_tokens")
WRITES = ("ephemeral_5m_input_tokens", "ephemeral_1h_input_tokens")
STANDARD = {"service_tier": "standard", "inference_geo": "global", "speed": "standard"}
STOP_REASONS = frozenset({"end_turn", "max_tokens", "stop_sequence", "tool_use", "pause_turn", "refusal",
                          "model_context_window_exceeded", "schema_enforcement_failed"})
OUTPUT_DETAILS = ("thinking_tokens", "text_tokens")
ZERO_FIELDS = {"server_tool_use": ("web_search_requests", "web_fetch_requests")}

LEDGER_FORMAT = "m600-k2-spend/4"
LEDGER = Path.home() / ".magic600" / "k2-spend" / "ledger.jsonl"
UNIT = re.compile(r"[a-z0-9-]+/(M\d+)/[1-9]\d*")
LOCK_SECONDS = 30.0
NO_LEDGER = "there is no ledger: `create` makes it once, and a lost one is looked for first"


class Refused(Exception):
    """The request is not sent, or its reply cannot be booked (`sent`). It ends the run, if it is no `UnitCap`."""

    sent = False


class UnitCap(Refused):
    """The request fits under the cap of all runs and into the credit, but not under its unit's: only the unit ends."""


class Damaged(Refused):
    """The ledger cannot be trusted, so nothing is sent until a person has looked at it."""


class NoReply(Exception):
    """The connection lost the request or its reply, for certain. Only a transport or a `count` raises it, never the ledger. `send`
    sets `sent` where the request had left and stays reserved; a lost count has cost and reserved nothing."""

    sent = False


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


def whole(value: object, limit: int = MAX_WHOLE) -> bool:
    return type(value) is int and 0 <= value <= limit


def plain_json(value: object) -> bool:
    """Whether `value` uses only exact JSON-native Python types (dict, list, str, int, float, bool, None; no tuples or subclasses)."""
    kind = type(value)
    if kind is dict:
        return all(type(key) is str and plain_json(one) for key, one in value.items())
    if kind is list:
        return all(plain_json(one) for one in value)
    return kind in PLAIN


def text_bytes(asked: dict) -> int:
    """UTF-8 byte count of prompt text that the model tokenizes (system, tools, and non-thinking message blocks)."""
    total = 0
    system = asked.get("system")
    if isinstance(system, str):
        total += len(system.encode("utf-8"))
    elif isinstance(system, list):
        total += sum(len(block.get("text", "").encode("utf-8")) for block in system)
    for tool in asked.get("tools", ()):
        total += len(tool.get("name", "").encode("utf-8")) + len(tool.get("description", "").encode("utf-8"))
        if "input_schema" in tool:
            total += len(json.dumps(tool["input_schema"], ensure_ascii=False, separators=(",", ":")).encode("utf-8"))
    for row in asked["messages"]:
        content = row.get("content")
        if isinstance(content, str):
            total += len(content.encode("utf-8"))
        elif isinstance(content, list):
            for block in content:
                kind = block.get("type")
                if kind == "text":
                    total += len(block.get("text", "").encode("utf-8"))
                elif kind == "tool_use":
                    total += len(block.get("name", "").encode("utf-8"))
                    if "input" in block:
                        total += len(json.dumps(block["input"], ensure_ascii=False, separators=(",", ":")).encode("utf-8"))
                elif kind == "tool_result":
                    inner = block.get("content")
                    if isinstance(inner, str):
                        total += len(inner.encode("utf-8"))
                    elif isinstance(inner, list):
                        total += sum(len(item.get("text", "").encode("utf-8")) for item in inner)
    return total


def has_thinking(asked: dict) -> bool:
    """Whether `asked` carries any thinking or redacted_thinking block whose signature may hold hidden tokens."""
    return any(isinstance(row.get("content"), list)
               and any(block.get("type") in ("thinking", "redacted_thinking") for block in row["content"])
               for row in asked["messages"])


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
    if not plain_json(body):
        raise Refused("the body is no JSON: only plain dict, list, str, int, float, bool and None are allowed")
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
    if not asked["metadata"].get("user_id"):
        raise Refused("the body has no metadata.user_id")
    price(asked["model"])
    if not 0 < asked["max_tokens"] <= OUTPUT_LIMIT:
        raise Refused(f"max_tokens is at most {OUTPUT_LIMIT}, and not 0")
    return payload, asked


def cache_parts(parts: object, written: int | None) -> tuple[int, int]:
    """The 5m and 1h cache write counts from `parts`, checked against `written` when given; refuses unknown keys or
    non-whole values. Without a sum both parts are needed: a missing one is unknown, not zero."""
    if not isinstance(parts, dict) or set(parts) - set(WRITES) or (written is None and set(parts) != set(WRITES)):
        raise Refused("the usage is unknown: its cache writes do not add up")
    five, hour = (parts.get(name, 0) for name in WRITES)
    if not whole(five, MAX_TOKENS) or not whole(hour, MAX_TOKENS) or (written is not None and five + hour != written):
        raise Refused("the usage is unknown: its cache writes do not add up")
    return five, hour


def zero_dict(value: object, allowed: tuple[str, ...]) -> bool:
    """Whether `value` is a dict of known zero-count fields with plain integer 0 values."""
    return (isinstance(value, dict) and not (set(value) - set(allowed))
            and all(type(part) is int and part == 0 for part in value.values()))


def output_details_ok(value: object, output_tokens: int) -> bool:
    """Whether `value` is a known output_tokens_details breakdown whose parts do not exceed `output_tokens`."""
    return (isinstance(value, dict) and not (set(value) - set(OUTPUT_DETAILS))
            and all(whole(part, MAX_TOKENS) for part in value.values())
            and sum(value.values()) <= output_tokens)


def usage_cost(usage: object, rates: dict[str, int]) -> tuple[int, bool, dict]:
    """The known cost of a returned usage at `rates`, whether all priced counts are known, and the saved counts with
    cache-write breakdown. A null in service_tier, inference_geo or speed counts as left out. If cache_creation_input_tokens
    is null and cache_creation parts are given, the parts count; if both are given they must agree. When any cache count
    remains unknown, complete is False and the caller books the full reservation only if the known charges stay within it.
    Any unknown field, bad count or non-standard value is refused."""
    if (not isinstance(usage, dict)
            or not whole(usage.get("input_tokens"), MAX_TOKENS)
            or not whole(usage.get("output_tokens"), MAX_TOKENS)):
        raise Refused("the usage is unknown")
    for name in CACHE_COUNTS:
        if name not in usage or (usage[name] is not None and not whole(usage[name], MAX_TOKENS)):
            raise Refused("the usage is unknown")
    tokens = {name: usage[name] for name in COUNTS}
    written = tokens["cache_creation_input_tokens"]
    parts = usage.get("cache_creation")
    if written is None:
        five, hour = (None, None) if parts is None else cache_parts(parts, None)
    else:
        five, hour = (0, written) if parts is None else cache_parts(parts, written)
    for name, value in usage.items():
        if name in COUNTS or name == "cache_creation":
            continue
        if name in STANDARD:
            known = value is None or (type(value) is str and value == STANDARD[name])
        elif value is None and name in ("output_tokens_details", "iterations", *ZERO_FIELDS):
            continue
        elif name == "output_tokens_details":
            known = output_details_ok(value, tokens["output_tokens"])
        elif name in ZERO_FIELDS:
            known = zero_dict(value, ZERO_FIELDS[name])
        elif name == "iterations":  # a body of BODY has one attempt: known when that says what the usage says, and no more
            known = (isinstance(value, list) and len(value) == 1 and isinstance(value[0], dict)
                     and value[0].get("type") == "message"
                     and all((tokens[count] is None and value[0].get(count) is None)
                             or (whole(value[0].get(count), MAX_TOKENS) and value[0][count] == tokens[count])
                             for count in COUNTS))
            if known:
                for field, part in value[0].items():
                    if field == "type" or field in COUNTS:
                        continue
                    if field == "cache_creation":
                        if part is None:
                            continue
                        if five is None:
                            known = False
                        else:
                            try:
                                known = cache_parts(part, written) == (five, hour)
                            except Refused:
                                known = False
                    elif field in STANDARD:
                        known = part is None or (type(part) is str and part == STANDARD[field])
                    elif field == "output_tokens_details":
                        known = part is None or (output_details_ok(part, tokens["output_tokens"])
                                                 and (usage.get(field) is None or part == usage[field]))
                    elif field in ZERO_FIELDS:
                        known = part is None or zero_dict(part, ZERO_FIELDS[field])
                    else:
                        known = False
                    if not known:
                        break
        else:
            known = False
        if not known:
            raise Refused(f"the usage is unknown: {name} has no price here")
    complete = five is not None and tokens["cache_read_input_tokens"] is not None
    known_nano = (rates["input"] * tokens["input_tokens"]
                  + (rates["write_1h"] * hour + rates["write_5m"] * five if five is not None else 0)
                  + (rates["read"] * tokens["cache_read_input_tokens"] if tokens["cache_read_input_tokens"] is not None else 0)
                  + rates["output"] * tokens["output_tokens"])
    saved = tokens if five is None else tokens | {"cache_creation": {WRITES[0]: five, WRITES[1]: hour}}
    return known_nano, complete, saved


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
            rates = record["rates"]
            if (not isinstance(rates, dict) or set(rates) != set(RATES)
                    or not all(whole(rates[name]) for name in RATES)
                    or not whole(record["prompt_tokens"], MAX_TOKENS)
                    or not whole(record["full_prompt_tokens"], MAX_TOKENS)
                    or record["prompt_tokens"] > record["full_prompt_tokens"]
                    or not whole(record["output_limit"], OUTPUT_LIMIT) or not record["output_limit"]
                    or not whole(record["nano"]) or not whole(record["cap_nano"])):
                raise ValueError("a reservation has no valid amount")
            top = max(rates[name] for name in RATES if name != "output")
            if (record["nano"] != record["prompt_tokens"] * top + record["output_limit"] * rates["output"]
                    or record["cap_nano"] != record["full_prompt_tokens"] * top + record["output_limit"] * rates["output"]):
                raise ValueError("a reservation's amount does not match its bounds")
            self.open[record["id"]] = record | {"request": unit["requests"]}
        elif record["kind"] == "settle":
            opened = self.open.pop(record["id"])
            unit = self.units[opened["unit"]]
            if (not whole(record["nano"]) or not isinstance(record["reply"], str)
                    or not record["reply"] or record["reply"] in self.replies):
                raise ValueError("a settlement has no amount or a reply that was booked before")
            try:
                expected, complete, tokens = usage_cost(record["usage"], opened["rates"])
            except Refused as error:
                raise ValueError(f"a settlement has an invalid usage: {error}") from None
            if not complete and expected <= opened["cap_nano"]:
                if record.get("booked_reservation") is not True or record["nano"] != opened["cap_nano"]:
                    raise ValueError("a null-cache settlement within its reservation must book the full reservation")
            elif record.get("booked_reservation") or record["nano"] != expected:
                raise ValueError("a settlement's amount does not match its usage")
            self.replies.add(record["reply"])
            unit["settled"] += record["nano"]
            unit["output"] += tokens["output_tokens"]
            self.settled += record["nano"]
            unit["stopped"] = unit["stopped"] or record["unit_stopped"]
            self.stopped = self.stopped or record["run_stopped"]
        elif record["kind"] == "stop":
            self.stopped = self.stopped or record["run_stopped"]
        else:
            raise ValueError(f"unknown record {record['kind']!r}")

    def reserved(self, unit: str | None = None) -> int:
        """What the requests without a settled reply may still cost: their full bound, for a unit as for the cap, since
        nobody knows whether their count was right."""
        return sum(row["cap_nano"] for row in self.open.values() if unit in (None, row["unit"]))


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

    def _read(self, repair: bool = True) -> Books:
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
                    found = record.get("format")
                    if record.get("kind") == "open" and isinstance(found, str) and found.startswith("m600-k2-spend/"):
                        raise ValueError(f"older ledger format {found!r}; expected {LEDGER_FORMAT!r}")
                    raise ValueError(f"the first line is no {LEDGER_FORMAT}")
            if not whole(head["records"]) or not head["records"] or books.records > head["records"] + 1:
                raise ValueError("it runs on beyond its head")
            if books.records < head["records"]:
                raise ValueError("it is shorter than its head: records are missing")
        except (ValueError, KeyError, TypeError, AttributeError) as error:
            raise Damaged(f"the ledger is damaged: {error}") from None
        if repair and books.records > head["records"]:  # a process died between the last record and its head
            self._mark(books.records, books.chain)
        return books

    def _reserve(self, unit: str, payload: bytes, asked: dict, counted: int | None, credit_left: str | int | None) -> str:
        """Reserves one request at its worst case and answers its id, or refuses."""
        task = UNIT.fullmatch(unit)
        if not task or task[1] not in UNIT_CAPS:
            raise Refused(f"{unit!r} is no paid unit; a unit is named run/task/number, and the paid tasks are "
                          f"{' and '.join(UNIT_CAPS)}")
        if asked["metadata"]["user_id"] != unit:
            raise Refused("metadata.user_id must equal the unit")
        with locked(self.path):
            books = self._read()
            state = books.units.get(unit, {"settled": 0, "output": 0, "stopped": None})
            if books.stopped or state["stopped"]:
                raise Refused(f"stopped: {books.stopped or state['stopped']}")
            digest = hashlib.sha256(payload).hexdigest()
            if any(row["body"] == digest and row["unit"] != unit for row in books.open.values()):
                raise Refused("another unit has the same body open: name the unit in metadata.user_id")
            thinking = has_thinking(asked)
            if thinking and not state["output"]:
                raise Refused("a thinking block is not allowed before this unit has settled output")
            full_prompt = len(payload) + HIDDEN + state["output"]
            if counted is not None and counted > full_prompt:
                raise Refused("the count is above the bound of the body's bytes")
            # Plausibility check only (not a proof): the USD 100 cap below always uses full_prompt.
            if counted is not None and counted < text_bytes(asked) // MAX_BYTES_PER_TOKEN:
                raise Refused("the count is below the lower bound of the body's bytes")
            if counted is not None:
                unit_prompt = min(full_prompt, -(-counted * 115 // 100) + 1_000 + (state["output"] if thinking else 0))
            else:
                unit_prompt = full_prompt
            cap_nano = worst_case(full_prompt, asked["max_tokens"], asked["model"])
            unit_nano = worst_case(unit_prompt, asked["max_tokens"], asked["model"])
            cap_reserved = books.reserved() + cap_nano
            if books.settled + cap_reserved > CAP:
                raise Refused("the request does not fit under the cap")
            if credit_left is not None:
                if type(credit_left) is bool or not isinstance(credit_left, (int, float, str, Decimal)):
                    raise Refused("credit_left is not a finite number of zero or more")
                try:
                    credit = Decimal(str(credit_left))
                except InvalidOperation:
                    raise Refused("credit_left is not a finite number of zero or more") from None
                if not credit.is_finite() or credit < 0:
                    raise Refused("credit_left is not a finite number of zero or more")
                if cap_reserved > credit * USD:
                    raise Refused("the request does not fit into the credit that is left")
            if state["settled"] + books.reserved(unit) + unit_nano > UNIT_CAPS[task[1]]:
                raise UnitCap(f"the request does not fit under the cap of a unit of {task[1]}")
            name = f"r{books.requests + 1}"
            self._append({"kind": "reserve", "id": name, "unit": unit, "body": digest,
                          "model": asked["model"], "prompt_tokens": unit_prompt, "full_prompt_tokens": full_prompt,
                          "output_limit": asked["max_tokens"], "nano": unit_nano, "cap_nano": cap_nano,
                          "prices": PRICES_DATE, "rates": price(asked["model"])}, books)
        return name

    def _settle(self, name: str, answer: object) -> dict:
        """Books what the request really cost, at the rates of its reservation: a table that changed since then reprices
        nothing. A reply that does not belong to it, is not finished, or cannot be priced books nothing and stops everything."""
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
                if type(reply.get("stop_reason")) is not str or reply["stop_reason"] not in STOP_REASONS:
                    raise Refused("the reply is not finished")
                known_nano, complete, tokens = usage_cost(reply.get("usage"), row["rates"])
            except Refused as error:
                self._append({"kind": "stop", "id": name, "run_stopped": f"{name}: {error}"}, books)
                raise Refused(f"{error}; {name} stays reserved, and nothing more is sent") from None
            parts = tokens.get("cache_creation")
            writes = parts[WRITES[0]] + parts[WRITES[1]] if parts is not None else 0
            known_prompt = tokens["input_tokens"] + writes + (tokens["cache_read_input_tokens"] or 0)
            if not complete and known_nano <= row["cap_nano"]:
                nano = row["cap_nano"]
                extra = {"booked_reservation": True}
            else:
                nano = known_nano
                extra = {}
            over = (known_prompt > row["prompt_tokens"] or tokens["output_tokens"] > row["output_limit"]
                    or known_nano > row["nano"] or known_nano > row["cap_nano"])
            read = tokens["cache_read_input_tokens"]
            if row["request"] > 1 and read == 0:
                unit_stopped = "no cache read from the second request on"
            else:
                unit_stopped = None
            record = {"kind": "settle", "id": name, "reply": reply["id"], "nano": nano, "usage": tokens, **extra,
                      "unit_stopped": unit_stopped,
                      "run_stopped": f"{name} used more than its reservation" if over else None}
            self._append(record, books)
        # The strongest stop, one that was on the books before this reply included.
        run, one = books.stopped or record["run_stopped"], books.units[row["unit"]]["stopped"] or unit_stopped
        return {"usd": nano / USD, "stop": run or one, "scope": "run" if run else "unit" if one else None}

    def status(self, readonly: bool = False) -> dict:
        if readonly:
            books = self._read(repair=False)
        else:
            with locked(self.path):
                books = self._read()
        left = CAP - books.settled - books.reserved()
        return {"settled": books.settled / USD, "reserved": books.reserved() / USD, "left": left / USD,
                "open": sorted(books.open), "stopped": books.stopped,
                "units": {unit: {"requests": state["requests"], "settled": state["settled"] / USD, "stopped": state["stopped"]}
                          for unit, state in books.units.items()}}


def send(unit: str, body: dict, transport: Callable[[bytes], tuple[str, dict]], count: Callable[[dict], int] | None = None,
         credit_left: str | int | None = None) -> tuple[dict, dict]:
    """Sends one request of `unit`, or raises `Refused`, and answers the reply and {"usd", "stop", "scope"}: `stop` says why the
    "unit" or the whole "run" ends here, also if another reply had stopped it before, and `scope` which of the two. `transport`
    gets the bytes to send and answers the SHA-256 of what it sent and the reply as a dict. `send` cannot observe retries inside `transport`: `transport` MUST send the bytes at most once, with SDK automatic
    retries off and no manual retry on time-out, 429, 5xx or connection error, or real spend can exceed the ledger and cap.
    `count` gets the same body and answers its counted tokens. `credit_left` is a fresh finite non-negative reading of what
    the account still holds, in dollars, when that is less than the cap leaves (already reflecting settled spend). Whatever
    the transport raises comes through, and the request stays reserved: `NoReply` for a time-out, a rate limit, an overload or a
    lost connection, after which a new request may follow, and anything else is a failure that ends the run. A failure of the
    ledger's own files is `Damaged`: after it nobody knows what is booked, so no other request may follow."""
    payload, asked = authorized(body)
    counted = None
    if count is not None:
        try:
            counted = count(json.loads(payload))
        except NoReply:
            raise
        except Exception as error:
            raise Refused(f"the count failed, and nothing was sent: {error!r}") from error
        if not whole(counted, MAX_TOKENS) or not counted:
            raise Refused("a count is a positive whole number")
    ledger = Ledger()
    try:
        name = ledger._reserve(unit, payload, asked, counted, credit_left)
    except OSError as error:
        raise Damaged(f"the ledger failed before the request, and nothing was sent: {error!r}") from error
    try:
        answer = transport(payload)
    except NoReply as lost:
        lost.sent = True
        raise
    try:
        booked = ledger._settle(name, answer)
    except Refused as error:
        error.sent = True
        raise
    except OSError as error:
        failed = Damaged(f"the ledger failed after the reply to {name}: {error!r}")
        failed.sent = True
        raise failed from error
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
    parser.add_argument("--read-only", action="store_true", help="read status without creating a lock or modifying head.json")
    parsed = parser.parse_args(argv)
    action = parsed.action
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
            print(json.dumps(Ledger().status(readonly=parsed.read_only), indent=1))
    except Refused as error:
        print(f"refused: {error}")
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
