"""The spending guard of K2's paid solver-agent units: one locked ledger, one hard cap, a reservation before every request.

`send` is the only way to the API. It checks the final request body against the list of what has a price here, reserves the
worst case, hands the bytes to the driver's transport once, and books what the returned usage costs.

- The body may hold only what `BODY` lists: the priced model, text, pictures of one kind, client tools, cache lifetimes with
  a price, global inference at standard speed. Server tools, fallbacks, containers, files, links and every other field are
  refused. A picture stands in the body as a PNG of plain pixels, small enough that the API does not make it smaller.
- The worst case is the whole prompt at the dearest price a prompt token can have, which is the one-hour cache write, and
  the body's whole `max_tokens`. A prompt has at most as many tokens as the body has bytes, with `IMAGE_TOKENS` for each
  picture in place of its bytes, `HIDDEN` for what the API adds, and the unit's earlier output for the thinking that a
  signature may hold. Nothing lowers that bound, and each reservation says how many pictures it holds and their tokens.
- A reservation belongs to the digest of the bytes and to one dispatch. A reply settles it once, with an id that no other
  reply had, the reserved model, and a usage in which every count has a price. Any other reply leaves it reserved and stops
  everything. A request that timed out, or whose process died, stays reserved too, and nothing releases it: only a request
  that `send` itself has not handed to the transport, because it was too late, gives its reservation back. Two units never
  have the same body open, so that no exchanged reply moves a cost from one unit to another.
- Every cap is hard: the USD 100 of all runs together, the share of each formal run in them (owner, 27 December 2026: USD 80 for
  `run2`, and USD 20 for `run1` with every other run), and a unit's own (USD 8 for M3, the one task that is paid; the USD 4
  of M6 stay, and play.py gives it no paid unit). What is settled, every open bound and the bound of the new request have to
  fit under each of them before anything is sent. No argument raises a cap: `credit_left` can only make a reservation stricter.
- A usage with zero cache reads stops the unit, except for the first request of a conversation, and when the last reply that
  wrote or read the cache is proven to be older than the lifetime that its request asked for: such a miss books its full
  price. A null cache read count is no proof of a miss and never stops. A null cache count books the whole reservation only
  if the known charges stay within it; if the known charges alone are more, they are booked and everything stops, as for any
  bound that failed.

The ledger lies under the home folder, so every checkout of one user shares it, and `create` makes it once. Each of its
lines is one JSON record, chained to the line before by its SHA-256. A second small file, the head, holds the number and
the chain of the last record and is written after it. So a changed, cut, shortened or older ledger is refused, and one
without its head too; after a crash between the two writes the ledger is one record longer, and that record counts. A
person looks at a refused ledger; it is not repaired here.

Beside it lies the folder `units` with a mark for each unit's evidence (record.py): the number of its rows and the digest of the
last one. Each line of the ledger takes up the marks that are new since the line before, so a mark that is lost or goes back stops
everything too.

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
import base64
import hashlib
import json
import os
import re
import struct
import sys
import time
import zlib
from collections.abc import Callable
from contextlib import contextmanager, suppress
from decimal import Decimal, InvalidOperation
from pathlib import Path

# Amounts are whole nano-dollars, so no sum is rounded: USD 1 for a million tokens is 1,000 nano-dollars for one token.
USD = 1_000_000_000
CAP = 100 * USD
# The share of the second formal run, and the one that the first draws on with every other run, a rehearsal or a trial included.
RUN_CAPS, OTHER_CAP = {"run2": 80 * USD}, 20 * USD
# `run1b` is the later part of run 1: its long units, played on a program that was repaired after the short ones had shown what was missing. A
# sealed program is never changed, so the part has a name and a seal of its own. It draws on run 1's share and has run 1's limits.
FORMAL = ("run1", "run1b", "run2")
PART_OF = {"run1b": "run1"}
UNIT_CAPS = {"M3": 8 * USD, "M6": 4 * USD, "ES": 55 * USD, "EJ": 25 * USD}
# The long units cost nothing in run 1. In run 2 they go on over the API while the subscription's quota is used up (owner, 31 December 2026: USD 80,
# which is that run's whole share); a trial of them draws on the USD 20 of every other run.
CARRIED, NEVER_CARRIED = ("ES", "EJ"), ("run1", "run1b")
# A conversation of 80 decisions reads up to 180,000 tokens from the cache with each. One miss books its full price there, and the next request finds
# the cache again; so many in a row mean that there is no cache, and nobody pays ten times the price for that.
MISSES = 3
OUTPUT_LIMIT = 16_000
MAX_TOKENS = 10**12
MAX_WHOLE = 10**18
MODEL = "claude-opus-5-6"
# The one price table, in nano-dollars for one token (Claude API, model page of Claude Opus 5.6). A model that is not in
# it has no price, and a request without a price is not sent.
PRICES_DATE = "2026-12-24"
PRICES = {"claude-opus-5-6": {"input": 4_000, "write_5m": 5_000, "write_1h": 8_000, "read": 200, "output": 20_000}}

RATES = ("input", "write_5m", "write_1h", "read", "output")

# The tokens that the API adds to a prompt: its own text about tools is 285 for Claude Opus 5.6, and each tool and turn has a
# frame of a few tokens. The rest is room.
HIDDEN = 2_000

# What a picture costs, after the vision guide (read on PRICES_DATE): ceil(width / 28) x ceil(height / 28) tokens, and never
# more than IMAGE_TOKENS, because the API makes a larger one smaller first. Such a one is refused here, so that the pixels
# that the solver names are the window's. The other three are the API's own limits for a request.
PATCH = 28
IMAGE_TOKENS = 4_784
IMAGE_SIDE = 2_576
IMAGES = 600
IMAGE_BYTES = 10_000_000
PAYLOAD_BYTES = 128_000_000

# What a request may hold, after the reference of POST /v1/messages (read on PRICES_DATE), as shapes for `odd`. Only these
# fields and values have a known price. Without `inference_geo` or `service_tier` a workspace's own default would choose, and
# "us" or "priority" costs more.
CACHE = {"type": {"ephemeral"}, "ttl": {"5m", "1h"}}
TEXT = {"type": {"text"}, "text": str, "citations": None, "cache_control": CACHE}
IMAGE = {"type": {"image"}, "source": {"type": {"base64"}, "media_type": {"image/png"}, "data": str}, "cache_control": CACHE}
BLOCKS = [(TEXT, IMAGE,
           {"type": {"thinking"}, "thinking": str, "signature": str},
           {"type": {"redacted_thinking"}, "data": str},
           {"type": {"tool_use"}, "id": str, "name": str, "input": dict, "caller": {"type": {"direct"}}, "toolset_name": None,
            "cache_control": CACHE},
           {"type": {"tool_result"}, "tool_use_id": str, "content": (str, [(TEXT, IMAGE)]), "is_error": bool,
            "cache_control": CACHE})]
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

LEDGER_FORMAT = "m600-k2-spend/5"
LEDGER = Path.home() / ".magic600" / "k2-spend" / "ledger.jsonl"
UNIT = re.compile(r"[a-z0-9-]+/(M\d+|ES|EJ)/[1-9]\d*")
LOCK_SECONDS = 30.0
NO_LEDGER = "there is no ledger: `create` makes it once, and a lost one is looked for first"


class Failure(Exception):
    """A request that brought no booked reply. `sent` is its reservation if it had left, which then stays open, and None if
    nothing was sent and nothing reserved. Nobody can change it afterwards."""

    def __init__(self, reason: str = "", sent: str | None = None) -> None:
        super().__init__(reason)
        self._sent = sent

    @property
    def sent(self) -> str | None:
        return self._sent


class Refused(Failure):
    """The request is not sent, or its reply cannot be booked. It ends the run, if it is no `UnitCap`."""


class UnitCap(Refused):
    """The request fits under the cap of all runs and into the credit, but not under its unit's: only the unit ends.
    `send` raises it before the dispatch and never after it."""


class UnitStopped(UnitCap):
    """Another reply has stopped this unit, and it alone."""


class Damaged(Refused):
    """The ledger cannot be trusted, so nothing is sent until a person has looked at it."""


class NoReply(Failure):
    """The connection lost the request or its reply, for certain, or the transport did not send it any more. A transport raises
    it, never the ledger, and `send` raises its own one with the reservation."""


# The types of the API's errors. A type that is not here is not repeated, because it is somebody else's text.
ERRORS = {"invalid_request_error", "authentication_error", "billing_error", "permission_error", "not_found_error", "conflict_error",
          "request_too_large", "rate_limit_error", "api_error", "timeout_error", "overloaded_error"}


class Answered(Exception):
    """The API answered, and not with a reply."""

    def __init__(self, status: int, data: bytes) -> None:
        super().__init__(status)
        try:
            kind = json.loads(data)["error"]["type"]
        except (ValueError, KeyError, TypeError, RecursionError):
            kind = None
        self.status, self.kind = status, kind if isinstance(kind, str) and kind in ERRORS else "another error"


def why(error: BaseException) -> str:
    """The one text of a failure on the way of a request: our own words, the status and type of an API's error, or the name of an
    exception. What any other exception says itself is told to nobody: it may hold the request with its headers, and so the key."""
    if isinstance(error, Answered):
        return f"HTTP {error.status}, {error.kind}"
    return str(error) if isinstance(error, Failure) else type(error).__name__


def run_of(name: str) -> str:
    """The run that a unit of this name, or a run of this name, belongs to. The formal ones are those in FORMAL. A name that only looks like one
    is refused: it would draw on another run's share and look like that run in every row."""
    run = name.partition("/")[0]
    if run.startswith("run") and run not in FORMAL:
        raise Refused(f"{run!r} is no name of a run: a formal one is {', '.join(FORMAL[:-1])} or {FORMAL[-1]}, and no other begins with 'run'")
    return run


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


def png_size(data: object) -> tuple[int, int]:
    """Width and height of a picture in base64. It has to have the form that window.py's encoder gives it: 8-bit RGB, a header
    of 13 bytes, pixels, an empty end, and no other chunk or byte. What the pixels hold is not looked at."""
    try:
        raw = base64.b64decode(data, validate=True)
        if raw[:8] != b"\x89PNG\r\n\x1a\n" or base64.b64encode(raw).decode("ascii") != data:
            raise ValueError
        at, chunks = 8, []
        while at < len(raw):
            size, kind = struct.unpack_from(">I4s", raw, at)
            if struct.unpack_from(">I", raw, at + 8 + size)[0] != zlib.crc32(raw[at + 4:at + 8 + size]):
                raise ValueError
            chunks.append((kind, size))
            at += 12 + size
        width, height, *layout = struct.unpack_from(">IIBBBBB", raw, 16)
        if (chunks[0], chunks[-1], {kind for kind, _ in chunks[1:-1]}) != ((b"IHDR", 13), (b"IEND", 0), {b"IDAT"}) \
                or layout != [8, 2, 0, 0, 0] or not width or not height:
            raise ValueError
    except (TypeError, ValueError, struct.error, IndexError):
        raise Refused("a picture is no PNG in base64 as window.py makes it") from None
    return width, height


def image_tokens(width: int, height: int) -> int:
    return -(-width // PATCH) * -(-height // PATCH)


def pictures(asked: dict) -> tuple[int, int, int]:
    """How many pictures `asked` holds, their characters in the body, and the tokens of their pixels."""
    rows = [row["content"] for row in asked["messages"] if isinstance(row.get("content"), list)]
    blocks = [block for row in rows for block in row]
    blocks += [one for block in blocks if isinstance(block.get("content"), list) for one in block["content"]]
    found = [block for block in blocks if block.get("type") == "image"]
    characters = tokens = 0
    for block in found:
        source = block.get("source", {})
        if set(source) != {"type", "media_type", "data"}:
            raise Refused("a picture has no complete source")
        if len(source["data"]) > IMAGE_BYTES:
            raise Refused(f"a picture has more than {IMAGE_BYTES} characters")
        size = png_size(source["data"])
        if max(size) > IMAGE_SIDE or image_tokens(*size) > IMAGE_TOKENS:
            raise Refused("the API would make a picture of {} x {} smaller".format(*size))
        characters += len(source["data"])
        tokens += image_tokens(*size)
    if len(found) > IMAGES:
        raise Refused(f"a request holds at most {IMAGES} pictures")
    return len(found), characters, tokens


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


def authorized(body: dict) -> tuple[bytes, dict, int, list[int]]:
    """The bytes to send for `body`, what they say, the most tokens that their prompt can have without the thinking of earlier
    replies, and how many pictures it holds with their tokens. A body with anything that has no known price is refused."""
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
    if len(payload) > PAYLOAD_BYTES:
        raise Refused(f"a request holds at most {PAYLOAD_BYTES} bytes")
    number, characters, tokens = pictures(asked)
    return payload, asked, len(payload) - characters + number * IMAGE_TOKENS + HIDDEN, [number, tokens]


def lifetime(payload: bytes) -> int:
    """The longest cache lifetime in seconds that a request asks for, or 0. No text can look like a field here: JSON escapes the
    quotation marks inside of it."""
    return 3_600 if b'"ttl":"1h"' in payload else 300 if b'"cache_control":' in payload else 0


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
    # A sum that the service leaves out is known as soon as its parts are: whoever asks later whether something was written looks at the sum.
    saved = tokens if five is None else tokens | {"cache_creation_input_tokens": five + hour, "cache_creation": {WRITES[0]: five, WRITES[1]: hour}}
    return known_nano, complete, saved


def conversation(asked: dict) -> str:
    """What stays the same in all requests of one conversation: the model, the tools, the prompt and the first message."""
    said = [asked["model"], asked.get("tools"), asked.get("system"), asked["messages"][0]]
    return hashlib.sha256(json.dumps(said, sort_keys=True).encode("utf-8")).hexdigest()


BUSY_SECONDS = 5.0


ANSWERS = (FileNotFoundError, FileExistsError, NotADirectoryError, IsADirectoryError)


def retry_busy(step: Callable, seconds: float = BUSY_SECONDS):
    """Tries a call to the disk again for a few seconds: another program may hold the file, as a scanner or an indexer of Windows does, and a disk
    may have a fault that passes. That a file is there or is not is an answer, and none is waited for."""
    deadline = time.monotonic() + seconds
    while True:
        try:
            return step()
        except OSError as error:
            if isinstance(error, ANSWERS) or time.monotonic() >= deadline:
                raise
            time.sleep(0.1)


def data(path: Path) -> bytes:
    """What stands in a file, also if another program holds it for a moment. Whoever plays reads by this alone."""
    return retry_busy(path.read_bytes)


def replaced(path: Path, value: dict) -> None:
    """Puts `value` into a small JSON file. Until the new one is in place the old one stays."""
    fresh = path.with_suffix(".new")
    payload = json.dumps(value, separators=(",", ":")).encode("utf-8")

    def write_fresh() -> None:
        with open(fresh, "wb") as file:
            file.write(payload)
            file.flush()
            os.fsync(file.fileno())
    retry_busy(write_fresh)
    retry_busy(lambda: os.replace(fresh, path))


class Tail:
    """The end of a file that only grows, line by line, and that nobody else writes. Once `append` has come back the line is on the disk. If it fails,
    after the time that `retry_busy` has, the line is none: what a write left of it is cut off again, at once or before the next line, and a file
    without a line is taken away. `size` is how long the file is, and `damaged` is raised if it holds anything else."""

    def __init__(self, path: Path, size: int, damaged: Exception, sync: bool = True) -> None:
        self.path, self.size, self.damaged, self.sync = path, size, damaged, sync
        self.made, self.rest = bool(size), b""  # whether the file is there, and the line of which a part may stand behind `size`

    def append(self, line: bytes) -> None:
        def write() -> None:
            self.cut()
            with open(self.path, "ab" if self.made else "xb", 0) as file:
                self.made = True
                if file.tell() != self.size:
                    raise self.damaged
                self.rest = line
                file.write(line)
                if file.tell() != self.size + len(line):
                    raise OSError("the disk took only a part of a line")
                if self.sync:
                    os.fsync(file.fileno())
        try:
            retry_busy(write)
        except OSError:
            with suppress(OSError):
                self.cut()
            raise
        self.size, self.rest = self.size + len(line), b""

    def cut(self) -> None:
        if self.rest:
            with open(self.path, "rb+") as file:
                file.seek(self.size)
                there = file.read()
                if not self.rest.startswith(there):
                    raise self.damaged
                file.truncate(self.size)
            if not self.size:  # whoever reads an empty file has to think that a line was lost
                self.path.unlink()
                self.made = False
            self.rest = b""


@contextmanager
def locked(path: Path, seconds: float = LOCK_SECONDS):
    """Holds the lock file of the ledger, or of the one driver that plays. The system frees it when its process ends, however it
    ends."""
    if not path.parent.is_dir():
        raise Damaged(NO_LEDGER)
    with open(path.with_suffix(".lock"), "a+b") as file:
        deadline = time.monotonic() + seconds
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
                    raise Refused(f"another process holds the {path.stem}") from None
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
        self.confirmed = 0  # the part of `settled` that a usage says, without what a missing count adds as a bound
        self.open: dict[str, dict] = {}
        self.units: dict[str, dict] = {}
        self.replies: set[str] = set()
        self.requests = 0
        self.stopped: str | None = None
        self.marks: dict[str, list] = {}  # of each unit's evidence, the number of rows and the last digest
        self.records = 0
        self.chain = ""
        self.size = 0  # the bytes of its lines

    def news(self, marks: dict[str, list]) -> dict[str, list]:
        """Those of these marks that are new. A mark only goes on, and none is ever gone."""
        for name, (rows, digest) in marks.items():
            known, last = self.marks.get(name, [0, ""])
            if not whole(rows) or not isinstance(digest, str) or rows < known or rows == known and digest != last:
                raise ValueError(f"the evidence of {name} went back")
        return {name: mark for name, mark in marks.items() if mark != self.marks.get(name)}

    def take(self, record: dict) -> None:
        self.marks |= self.news(record.get("marks", {}))
        if record["kind"] in ("open", "marks"):
            return
        if record["kind"] != "stop" and (type(record["at"]) not in (int, float) or not 0 < record["at"] < MAX_WHOLE):
            raise ValueError("a record has no time")
        if record["kind"] == "reserve":
            unit = self.units.setdefault(record["unit"], {"requests": 0, "settled": 0, "output": {}, "stopped": None, "cached": {},
                                                          "pictures": [0, 0], "missed": 0})
            unit["requests"] += 1
            self.requests += 1
            if record["id"] != f"r{self.requests}":
                raise ValueError("a reservation is out of order")
            rates, (number, seen) = record["rates"], record["pictures"]
            if (not isinstance(rates, dict) or set(rates) != set(RATES)
                    or not all(whole(rates[name]) for name in RATES)
                    or not whole(record["prompt_tokens"], MAX_TOKENS)
                    or not whole(record["output_limit"], OUTPUT_LIMIT) or not record["output_limit"]
                    or not whole(record["nano"]) or not whole(record["lifetime"]) or not isinstance(record["talk"], str)):
                raise ValueError("a reservation has no valid amount")
            if not whole(number, IMAGES) or not whole(seen) or not seen <= number * IMAGE_TOKENS <= record["prompt_tokens"]:
                raise ValueError("a reservation is too small for its pictures")
            if record["nano"] != record["prompt_tokens"] * max(rates[name] for name in RATES if name != "output") \
                    + record["output_limit"] * rates["output"]:
                raise ValueError("a reservation's amount does not match its bound")
            unit["pictures"] = max(unit["pictures"], record["pictures"])
            self.open[record["id"]] = record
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
            if not complete and expected <= opened["nano"]:
                if record.get("booked_reservation") is not True or record["nano"] != opened["nano"]:
                    raise ValueError("a null-cache settlement within its reservation must book the full reservation")
            elif record.get("booked_reservation") or record["nano"] != expected:
                raise ValueError("a settlement's amount does not match its usage")
            self.replies.add(record["reply"])
            # When this conversation last wrote or read the cache for certain, and for how long it asked for that.
            unit["cached"][opened["talk"]] = [record["at"], opened["lifetime"]] \
                if opened["lifetime"] and any(tokens[name] for name in CACHE_COUNTS) else None
            unit["settled"] += record["nano"]
            unit["output"][opened["talk"]] = unit["output"].get(opened["talk"], 0) + tokens["output_tokens"]
            unit["missed"] = record.get("missed", 0)
            self.settled += record["nano"]
            self.confirmed += expected
            unit["stopped"] = unit["stopped"] or record["unit_stopped"]
            self.stopped = self.stopped or record["run_stopped"]
        elif record["kind"] == "unsent":
            del self.open[record["id"]]
        elif record["kind"] == "stop":
            self.stopped = self.stopped or record["run_stopped"]
        else:
            raise ValueError(f"unknown record {record['kind']!r}")

    def reserved(self, unit: str | None = None) -> int:
        """What the requests without a settled reply may still cost."""
        return sum(row["nano"] for row in self.open.values() if unit in (None, row["unit"]))

    def share(self, unit: str) -> tuple[int, int]:
        """What the runs that draw on the same share as this unit's may cost together, and what they have, open bounds included."""
        def drawn(name: str) -> str | None:
            return run if (run := name.partition("/")[0]) in RUN_CAPS else None

        mine = [name for name in self.units if drawn(name) == drawn(unit)]
        return (RUN_CAPS.get(drawn(unit), OTHER_CAP),
                sum(self.units[name]["settled"] + self.reserved(name) for name in mine))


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

    def _marks(self, books: Books) -> dict[str, list]:
        """The marks of the units' evidence that no line of the ledger holds yet."""
        try:
            found = {path.stem: json.loads(data(path)) for path in sorted(self.path.with_name("units").glob("*.json"))}
            if gone := set(books.marks) - set(found):
                raise ValueError(f"the evidence of {', '.join(sorted(gone))} has no mark")
            return books.news({name: [held["rows"], held["head"]] for name, held in found.items()})
        except (ValueError, KeyError, TypeError) as error:
            raise Damaged(f"a mark is damaged: {error}") from None

    def carry(self) -> None:
        """Takes up the marks that are new, if there are any, in a line of their own."""
        with locked(self.path):
            books = self._read()
            if self._marks(books):
                self._append({"kind": "marks"}, books)

    def marked(self, name: str) -> list:
        """The mark of an evidence that the ledger holds: the number of rows, and the digest of the last."""
        with locked(self.path):
            return self._read().marks.get(name, [0, ""])

    def _append(self, record: dict, books: Books) -> None:
        if marks := self._marks(books):
            record = record | {"marks": marks}
        chain = chained(record, books.chain)
        Tail(self.path, books.size, Damaged("somebody else wrote to the ledger")).append(
            (json.dumps(record | {"chain": chain}, separators=(",", ":")) + "\n").encode("utf-8"))
        self._mark(books.records + 1, chain)

    def _mark(self, records: int, chain: str) -> None:
        """Moves the head on."""
        replaced(self.head, {"records": records, "chain": chain})

    def _read(self, repair: bool = True) -> Books:
        if not self.path.is_file():
            raise Damaged(NO_LEDGER)
        if not self.head.is_file():
            raise Damaged("the ledger has no head, so nobody knows whether its end is there")
        books = Books()
        raw = data(self.path)
        try:
            head = json.loads(data(self.head))
            kept = raw[:raw.rfind(b"\n") + 1]
            if kept != raw and not (repair and kept and kept.count(b"\n") == head["records"]):
                raise ValueError("the last line is cut off")
            for number, line in enumerate(kept.decode("utf-8").splitlines(), 1):
                record = json.loads(line)
                chain = record.pop("chain")
                if chain != chained(record, books.chain):
                    raise ValueError(f"line {number} was changed")
                books.records, books.chain = number, chain
                if number == head["records"] and chain != head["chain"]:
                    raise ValueError("it differs from its head")
                if (number == 1) != (record["kind"] == "open"):
                    raise ValueError("a ledger is opened once, by its first line")
                if number == 1 and record.get("format") != LEDGER_FORMAT:
                    found = record.get("format")
                    if record.get("kind") == "open" and isinstance(found, str) and found.startswith("m600-k2-spend/"):
                        raise ValueError(f"older ledger format {found!r}; expected {LEDGER_FORMAT!r}")
                    raise ValueError(f"the first line is no {LEDGER_FORMAT}")
                books.take(record)
            if not whole(head["records"]) or not head["records"] or books.records > head["records"] + 1:
                raise ValueError("it runs on beyond its head")
            if books.records < head["records"]:
                raise ValueError("it is shorter than its head: records are missing")
        except (ValueError, KeyError, TypeError, AttributeError) as error:
            raise Damaged(f"the ledger is damaged: {error}") from None
        if kept != raw:  # a process died in its last line, and nobody has gone on from that: the head names the one before
            with retry_busy(lambda: open(self.path, "rb+")) as file:
                file.truncate(len(kept))
        if repair and books.records > head["records"]:  # a process died between the last record and its head
            self._mark(books.records, books.chain)
        books.size = len(kept)
        return books

    def _reserve(self, unit: str, payload: bytes, asked: dict, most: int, shown: list[int], credit_left: str | int | None) -> str:
        """Reserves one request at its worst case and answers its id, or refuses."""
        task = UNIT.fullmatch(unit)
        if not task or task[1] not in UNIT_CAPS:
            raise Refused(f"{unit!r} is no paid unit; a unit is named run/task/number, and the paid tasks are "
                          f"{' and '.join(UNIT_CAPS)}")
        if run_of(unit) in NEVER_CARRIED and task[1] in CARRIED:
            raise Refused(f"the long units of {run_of(unit)} are on the subscription alone")
        if asked["metadata"]["user_id"] != unit:
            raise Refused("metadata.user_id must equal the unit")
        with locked(self.path):
            books = self._read()
            state = books.units.get(unit, {"settled": 0, "output": {}, "stopped": None})
            said = state["output"].get(conversation(asked), 0)  # what this conversation's replies had: no other one's thinking can stand in it
            if books.stopped or state["stopped"]:
                raise (Refused if books.stopped else UnitStopped)(f"stopped: {books.stopped or state['stopped']}")
            digest = hashlib.sha256(payload).hexdigest()
            if any(row["body"] == digest and row["unit"] != unit for row in books.open.values()):
                raise Refused("another unit has the same body open: name the unit in metadata.user_id")
            if has_thinking(asked) and not said:
                raise Refused("a thinking block is not allowed before this conversation has settled output")
            prompt = most + said
            nano = worst_case(prompt, asked["max_tokens"], asked["model"])
            reserved = books.reserved() + nano
            if books.settled + reserved > CAP:
                raise Refused("the request does not fit under the cap")
            most_of_run, spent_by_run = books.share(unit)
            if spent_by_run + nano > most_of_run:
                raise Refused("the request does not fit under its run's share of the cap")
            if credit_left is not None:
                if type(credit_left) is bool or not isinstance(credit_left, (int, float, str, Decimal)):
                    raise Refused("credit_left is not a finite number of zero or more")
                try:
                    credit = Decimal(str(credit_left))
                except InvalidOperation:
                    raise Refused("credit_left is not a finite number of zero or more") from None
                if not credit.is_finite() or credit < 0:
                    raise Refused("credit_left is not a finite number of zero or more")
                if reserved > credit * USD:
                    raise Refused("the request does not fit into the credit that is left")
            if state["settled"] + books.reserved(unit) + nano > UNIT_CAPS[task[1]]:
                raise UnitCap(f"the request does not fit under the cap of a unit of {task[1]}")
            name = f"r{books.requests + 1}"
            self._append({"kind": "reserve", "id": name, "unit": unit, "at": round(time.time(), 3), "body": digest,
                          "model": asked["model"], "prompt_tokens": prompt, "output_limit": asked["max_tokens"], "nano": nano,
                          "pictures": shown, "lifetime": lifetime(payload),
                          "talk": conversation(asked),
                          "prices": PRICES_DATE, "rates": price(asked["model"])}, books)
        return name

    def _unsent(self, name: str) -> None:
        """Gives a reservation back. Only `send` may do that, and only for a request that it has not handed to the transport."""
        with locked(self.path):
            self._append({"kind": "unsent", "id": name, "at": round(time.time(), 3)}, self._read())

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
            if not complete and known_nano <= row["nano"]:
                nano = row["nano"]
                extra = {"booked_reservation": True}
            else:
                nano = known_nano
                extra = {}
            over = known_prompt > row["prompt_tokens"] or tokens["output_tokens"] > row["output_limit"] or known_nano > row["nano"]
            # A miss is expected before the conversation's first reply, and when the cache was idle for longer than its lifetime. A
            # clock that went back proves nothing.
            before = books.units[row["unit"]]["cached"]
            cached = before.get(row["talk"])
            expected = row["talk"] not in before or cached is not None and row["at"] - cached[0] > cached[1]
            missed = tokens["cache_read_input_tokens"] == 0 and not expected
            row_ = {"missed": books.units[row["unit"]]["missed"] + 1} if missed and UNIT.fullmatch(row["unit"])[1] in CARRIED else {}
            unit_stopped = "no cache read within its lifetime" if missed and row_.get("missed", MISSES) >= MISSES else None
            record = {"kind": "settle", "id": name, "at": round(time.time(), 3), "reply": reply["id"], "nano": nano, "usage": tokens,
                      **extra, **row_, "unit_stopped": unit_stopped,
                      "run_stopped": f"{name} used more than its reservation" if over else None}
            self._append(record, books)
        # The strongest stop, one that was on the books before this reply included.
        run, one = books.stopped or record["run_stopped"], books.units[row["unit"]]["stopped"] or unit_stopped
        return {"id": name, "nano": nano, "known": known_nano, "stop": run or one, "scope": "run" if run else "unit" if one else None}

    def room(self, unit: str) -> tuple[int, int, str | None]:
        """What a unit may still cost under each cap there is, what it has cost so far with its open bounds, and what has stopped it."""
        with locked(self.path):
            books = self._read()
        state, (most, spent) = books.units.get(unit, {"settled": 0, "stopped": None}), books.share(unit)
        mine = state["settled"] + books.reserved(unit)
        return (max(0, min(CAP - books.settled - books.reserved(), most - spent, UNIT_CAPS[UNIT.fullmatch(unit)[1]] - mine)), mine,
                books.stopped or state["stopped"])

    def status(self, readonly: bool = False) -> dict:
        if readonly:
            books = self._read(repair=False)
        else:
            with locked(self.path):
                books = self._read()
        left = CAP - books.settled - books.reserved()
        return {"settled": books.settled / USD, "confirmed": books.confirmed / USD, "reserved": books.reserved() / USD, "left": left / USD,
                "open": sorted(books.open), "stopped": books.stopped,
                "units": {unit: {"requests": state["requests"], "settled": state["settled"] / USD, "stopped": state["stopped"],
                                 "pictures": state["pictures"]}  # the most in one request, and their tokens
                          for unit, state in books.units.items()}}


def send(unit: str, body: dict, transport: Callable[[bytes], tuple[str, dict]], credit_left: str | int | None = None,
         late: Callable[[], str | None] = lambda: None) -> tuple[dict, dict]:
    """Sends one request of `unit`, and answers the reply and its booking {"id", "nano", "known", "stop", "scope"}: the
    reservation, what is booked in nano-dollars, how much of that the usage says for certain, and why the "unit" or the whole
    "run" ends here, also if another reply had stopped it before.

    `transport` gets the bytes to send and answers the SHA-256 of what it sent and the reply as a dict. `send` cannot observe
    retries inside `transport`: `transport` MUST send the bytes at most once, with SDK automatic retries off and no manual
    retry on time-out, 429, 5xx or connection error, or real spend can exceed the ledger and cap. `credit_left` is a fresh
    finite non-negative reading of what the account still holds, in dollars, when that is less than the cap leaves (already
    reflecting settled spend). `late` says after the reservation why the request is not wanted any more, or None: this is the one
    place where it is certain that nothing left, so the reservation is given back.

    Each failure is a new `Failure`, whose `sent` names the reservation that stays open. `NoReply` says that a transport lost
    its connection for certain, or that the request was too late, after which a new one may follow. `UnitCap` ends the unit, before
    anything was sent, and `UnitStopped` says that another reply had stopped it before. No text of another exception gets into any of
    them (`why`), and none is chained to them.
    Every other one is `Refused` and ends the run: also whatever else a transport raises, a `UnitCap` included, and
    `Damaged`, a failure of the ledger's own files, after which nobody knows what is booked."""
    payload, asked, most, shown = authorized(body)
    ledger = Ledger()
    try:
        name = ledger._reserve(unit, payload, asked, most, shown, credit_left)
    except OSError as error:
        raise Damaged(f"the ledger failed before the request, and nothing was sent: {why(error)}") from None
    if reason := late():
        try:
            ledger._unsent(name)
        except (OSError, Refused) as error:
            raise Damaged(f"the ledger failed, and {name} stays reserved, though nothing was sent: {why(error)}", name) from None
        raise NoReply(f"not sent: {reason}")
    try:
        answer = transport(payload)
    except NoReply as error:
        raise NoReply(why(error), name) from None
    except Exception as error:
        raise Refused(f"the transport failed, and {name} stays reserved: {why(error)}", name) from None
    try:
        booked = ledger._settle(name, answer)
    except OSError as error:
        raise Damaged(f"the ledger failed after the reply to {name}: {why(error)}", name) from None
    except Damaged as error:
        raise Damaged(why(error), name) from None
    except Refused as error:
        raise Refused(why(error), name) from None
    return answer[1], booked


# The planned units: the tokens of prompt and tools, the decisions, the tokens of an answer with its picture and the row under it
# (1,518) and its words, and those of a reply. The first and the third come from played units (tests/test_k2_driver.py). Before the
# task comes the entry with its own decisions, and after each of the two come the questions.
PLAN = {"M3": (12_000, 40, 1_620, 1_500), "M6": (15_000, 20, 1_620, 1_800)}
ENTRY, QUESTIONS, REPORT = 12, 3, 1  # decisions of an entry, questions after each part, and after the task the report's form
CASES = (("expected", 1, True), ("twice the tokens", 2, True), ("three times", 3, True), ("the cache never hits", 1, False))


def planned(task: str, times: int = 1, cached: bool = True) -> float:
    """The most that a planned unit costs, with `times` the tokens of each decision; the prefix stays."""
    prefix, decisions, observation, reply = PLAN[task]
    return sum(estimate(prefix, turns, times * observation, times * reply, cached)["usd"]
               for turns in (ENTRY + QUESTIONS, decisions + QUESTIONS + REPORT))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("action", choices=("estimate", "create", "status"))
    parser.add_argument("--read-only", action="store_true", help="read status without creating a lock or modifying head.json")
    parsed = parser.parse_args(argv)
    action = parsed.action
    try:
        if action == "estimate":
            print(f"USD for units of M3, the one paid task, prices of {PRICES_DATE}; the cap is {CAP // USD}")
            print(f"{'case':<22}{'one unit':>10}{'3 units':>10}{'7 units':>10}")
            for name, times, cached in CASES:
                m3 = planned("M3", times, cached)
                print(f"{name:<22}{m3:>10.2f}{3 * m3:>10.1f}{7 * m3:>10.1f}")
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
