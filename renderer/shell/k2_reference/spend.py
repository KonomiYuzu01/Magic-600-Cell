"""The spending guard of K2's paid solver-agent units: one locked ledger, one hard cap, a reservation before every request.

The driver asks `Ledger.reserve` before each request and sends the request only when that returns. The reservation is the
worst case: the whole prompt at the dearest price a prompt token can have, which is the one-hour cache write whatever cache
the driver asks for, and the whole output limit. After the reply `Ledger.settle` books what the returned usage costs, at the
rates that its reservation wrote down. A request that timed out, or whose process died, stays reserved at its worst case
until its usage is known; nothing else releases it. The driver keeps the SDK's retries off, so one reservation is one
request.

- The cap is USD 100 for all runs together. No argument and no environment variable raises it: `credit_left` can only
  make a reservation stricter, and the ledger has one fixed place, the private work/ folder of the main checkout.
- The ledger covers one checkout with its worktrees, and no more: a second clone could make a ledger, and so a cap, of its
  own. So paid runs start only from the main checkout (packet.md), and a ledger that was made in another checkout is
  refused.
- A unit of M3 may cost USD 8 and one of M6 USD 4. No other task is paid.
- From a unit's second request on, a usage without a cache read stops the unit. A usage above its reservation stops
  everything, because the prompt was counted wrongly.
- A missing or damaged ledger, an unknown model and an unknown usage refuse the request. A usage is also unknown when its
  cache breakdown contradicts its total or counts something that has no price here. `create` makes the ledger once.

Each line of the ledger is one JSON record, chained to the line before by its SHA-256, so a changed line is found. A last
line that was cut off is not repaired: a person looks at it.

    python -B renderer/shell/k2_reference/spend.py estimate   the cost formula on the planned cases
    python -B renderer/shell/k2_reference/spend.py create     makes the ledger, once
    python -B renderer/shell/k2_reference/spend.py status     what is settled, reserved and left

It holds no API client and sends nothing. Standard library only.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import sys
import time
from contextlib import contextmanager
from decimal import Decimal
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]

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

LEDGER_FORMAT = "m600-k2-spend/2"
UNIT = re.compile(r"[a-z0-9-]+/(M\d+)/[1-9]\d*")
LOCK_SECONDS = 30.0
NO_LEDGER = "there is no ledger: `create` makes it once, and a lost one is looked for first"


def main_checkout() -> Path:
    """The checkout this file belongs to; a linked worktree's .git file leads to the one it was made from."""
    git = ROOT / ".git"
    if not git.is_file():
        return ROOT
    own = Path(git.read_text(encoding="utf-8").split("gitdir:", 1)[1].strip())
    return (own / (own / "commondir").read_text(encoding="utf-8").strip()).resolve().parent


def ledger_path() -> Path:
    """The ledger's one place, in the main checkout's work/ folder, which Git ignores."""
    return main_checkout() / "work" / "k2-runs" / "spend-ledger.jsonl"


LEDGER = ledger_path()
# What the ledger remembers of the checkout it was made in: its folder, as a digest, so that no path is written down.
CHECKOUT = hashlib.sha256(os.path.normcase(main_checkout()).encode("utf-8")).hexdigest()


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


def usage_cost(usage: dict, rates: dict[str, int]) -> tuple[int, dict[str, int]]:
    """The cost of a returned usage at `rates`, and its token counts. A usage without all four counts is unknown, and so is
    one whose cache breakdown is not the total: the API returns it as the sum of the five-minute and the one-hour writes. A
    write without a breakdown may have been either, so it costs what a one-hour write costs."""
    unknown = Refused("the usage is unknown: the request stays reserved")
    names = ("input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens")
    if not isinstance(usage, dict) or not all(whole(usage.get(name)) for name in names):
        raise unknown
    tokens = {name: usage[name] for name in names}
    written = tokens["cache_creation_input_tokens"]
    parts = usage.get("cache_creation")
    if parts is None:
        parts = {"ephemeral_1h_input_tokens": written}
    if not isinstance(parts, dict):
        raise unknown
    five, hour = (parts.get(name, 0) for name in ("ephemeral_5m_input_tokens", "ephemeral_1h_input_tokens"))
    others = [value for name, value in parts.items() if name not in ("ephemeral_5m_input_tokens", "ephemeral_1h_input_tokens")]
    if not whole(five) or not whole(hour) or five + hour != written or any(value not in (0, None) for value in others):
        raise unknown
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
        self.requests = 0
        self.stopped: str | None = None
        self.chain = ""

    def take(self, record: dict) -> None:
        if record["kind"] == "reserve":
            unit = self.units.setdefault(record["unit"], {"requests": 0, "settled": 0, "stopped": None})
            unit["requests"] += 1
            self.requests += 1
            if record["id"] != f"r{self.requests}":
                raise ValueError("a reservation is out of order")
            if not all(whole(record["rates"][name]) for name in RATES):
                raise ValueError("a reservation has no rates")
            self.open[record["id"]] = record | {"request": unit["requests"]}
        elif record["kind"] == "settle":
            unit = self.units[self.open.pop(record["id"])["unit"]]
            unit["settled"] += record["nano"]
            self.settled += record["nano"]
            unit["stopped"] = unit["stopped"] or record["unit_stopped"]
            self.stopped = self.stopped or record["run_stopped"]
        else:
            raise ValueError(f"unknown record {record['kind']!r}")
        if not whole(record["nano"]):
            raise ValueError("an amount is a whole number")

    def reserved(self, unit: str | None = None) -> int:
        return sum(row["nano"] for row in self.open.values() if unit in (None, row["unit"]))


class Ledger:
    """The one ledger of all runs. Every call reads the whole file under the lock, so two processes never both fit."""

    def __init__(self) -> None:
        self.path = LEDGER

    def create(self) -> None:
        """Makes the ledger, once. An existing one is never replaced, because an empty ledger would free the cap."""
        self.path.parent.mkdir(parents=True, exist_ok=True)
        with locked(self.path):
            if self.path.exists():
                raise Refused("the ledger exists already")
            self._append({"kind": "open", "format": LEDGER_FORMAT, "checkout": CHECKOUT}, "")

    def _append(self, record: dict, before: str) -> None:
        line = json.dumps(record | {"chain": chained(record, before)}, separators=(",", ":")) + "\n"
        with open(self.path, "ab") as file:
            file.write(line.encode("utf-8"))
            file.flush()
            os.fsync(file.fileno())

    def _read(self) -> Books:
        if not self.path.is_file():
            raise Damaged(NO_LEDGER)
        books = Books()
        raw = self.path.read_bytes()
        try:
            if not raw.endswith(b"\n"):
                raise ValueError("the last line is cut off")
            for number, line in enumerate(raw.decode("utf-8").splitlines()):
                record = json.loads(line)
                chain = record.pop("chain")
                if chain != chained(record, books.chain):
                    raise ValueError(f"line {number + 1} was changed")
                books.chain = chain
                if number:
                    books.take(record)
                elif record.get("kind") != "open" or record.get("format") != LEDGER_FORMAT:
                    raise ValueError(f"the first line is no {LEDGER_FORMAT}")
                elif record["checkout"] != CHECKOUT:
                    raise Damaged("this ledger was made in another checkout, which may still spend from it")
        except (ValueError, KeyError, TypeError, AttributeError) as error:
            raise Damaged(f"the ledger is damaged: {error}") from None
        return books

    def reserve(self, unit: str, model: str, prompt_tokens: int, output_limit: int = OUTPUT_LIMIT,
                credit_left: str | int | None = None) -> str:
        """Reserves one request at its worst case and answers its id, or refuses, and then the request is not sent.
        `credit_left` is what the account still holds, in dollars, when that is less than the cap leaves."""
        task = UNIT.fullmatch(unit)
        if not task or task[1] not in UNIT_CAPS:
            raise Refused(f"{unit!r} is no paid unit; a unit is named run/task/number, and the paid tasks are "
                          f"{' and '.join(UNIT_CAPS)}")
        if not whole(prompt_tokens) or not prompt_tokens or not whole(output_limit) or not 0 < output_limit <= OUTPUT_LIMIT:
            raise Refused(f"a request has a counted prompt and an output limit of at most {OUTPUT_LIMIT}")
        nano = worst_case(prompt_tokens, output_limit, model)
        with locked(self.path):
            books = self._read()
            state = books.units.get(unit, {"settled": 0, "stopped": None})
            if books.stopped or state["stopped"]:
                raise Refused(f"stopped: {books.stopped or state['stopped']}")
            reserved = books.reserved() + nano
            if books.settled + reserved > CAP:
                raise Refused("the request does not fit under the cap")
            if credit_left is not None and reserved > Decimal(str(credit_left)) * USD:
                raise Refused("the request does not fit into the credit that is left")
            if state["settled"] + books.reserved(unit) + nano > UNIT_CAPS[task[1]]:
                raise Refused(f"the request does not fit under the cap of a unit of {task[1]}")
            name = f"r{books.requests + 1}"
            self._append({"kind": "reserve", "id": name, "unit": unit, "model": model, "prompt_tokens": prompt_tokens,
                          "output_limit": output_limit, "nano": nano, "prices": PRICES_DATE, "rates": price(model)},
                         books.chain)
        return name

    def settle(self, name: str, usage: dict) -> dict:
        """Books what the request really cost, at the rates of its reservation: a table that changed since then reprices
        nothing. `stop` says why the unit, or everything, ends here, and is None otherwise. An unknown usage books nothing,
        and the request stays reserved."""
        with locked(self.path):
            books = self._read()
            row = books.open.get(name)
            if row is None:
                raise Refused(f"no open reservation is named {name!r}")
            nano, tokens = usage_cost(usage, row["rates"])
            prompt = sum(tokens.values()) - tokens["output_tokens"]
            over = prompt > row["prompt_tokens"] or tokens["output_tokens"] > row["output_limit"] or nano > row["nano"]
            record = {"kind": "settle", "id": name, "nano": nano, "usage": tokens,
                      "unit_stopped": "no cache read from the second request on"
                      if row["request"] > 1 and not tokens["cache_read_input_tokens"] else None,
                      "run_stopped": f"{name} used more than its reservation" if over else None}
            self._append(record, books.chain)
        return {"usd": nano / USD, "stop": record["run_stopped"] or record["unit_stopped"]}

    def status(self) -> dict:
        with locked(self.path):
            books = self._read()
        left = CAP - books.settled - books.reserved()
        return {"settled": books.settled / USD, "reserved": books.reserved() / USD, "left": left / USD,
                "open": sorted(books.open), "stopped": books.stopped,
                "units": {unit: {"requests": state["requests"], "settled": state["settled"] / USD, "stopped": state["stopped"]}
                          for unit, state in books.units.items()}}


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
