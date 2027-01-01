"""The paid channel: a unit played through POST /v1/messages (packet.md, section 10). Of the short tasks M3 alone costs money
(play.py refuses a paid unit of any other); the cap that spend.py has for M6 is drawn on by none. A long unit goes this way while the
subscription's quota is used up, and only for as long as that (conduct.py).

Every request goes through `spend.send`, which reserves its worst case first and hands the bytes to the connection once. What was
lost for certain is followed by a new request with a reservation of its own; nothing here sends the same one again. What a reply
cost, and what the ledger stops, counts before anybody writes the reply down or looks into it.

The key is read from the environment by play.py, and stands in no file, evidence or message. So nothing here says of a failure more than
`spend.why` does. Standard library only.
"""
from __future__ import annotations

import base64
import hashlib
import http.client
import json
import re
import sys
from pathlib import Path
from typing import Callable

sys.path.insert(0, str(Path(__file__).resolve().parent))

import spend  # noqa: E402
from driver import PAID, Stop, Unit  # noqa: E402

MODEL, EFFORT = spend.MODEL, "medium"
HOST, VERSION = "api.anthropic.com", "2026-10-21"
LOST, PACE = 3, 30  # lost requests in a row that a unit survives, and the seconds after the first one; then twice and three times
LONGEST = 900  # seconds for one request
NEAR = 3  # seconds: so close to the next change of the limits no request sets out, because it would stay here with its reservation
BOOKED = {"id": [str], "nano": [int], "known": [int], "stop": [str, type(None)], "scope": [str, type(None)]}


def blocks(answer: list) -> list[dict]:
    """An answer of the unit as blocks of the API: pictures first."""
    return [{"type": "text", "text": one} if isinstance(one, str) else {"type": "image", "source": {
        "type": "base64", "media_type": "image/png", "data": base64.b64encode(one).decode("ascii")}} for one in answer]


def body(unit: Unit, messages: list[dict]) -> dict:
    return {"model": MODEL, "max_tokens": spend.OUTPUT_LIMIT, "inference_geo": "global", "service_tier": "standard_only",
            "metadata": {"user_id": unit.name}, "system": [{"type": "text", "text": unit.prompt}],
            "tools": [{"type": "custom", **tool} for tool in unit.tools],
            "tool_choice": {"type": "auto", "disable_parallel_tool_use": True}, "thinking": {"type": "adaptive"},
            "output_config": {"effort": EFFORT}, "cache_control": {"type": "ephemeral", "ttl": "5m"}, "messages": messages}


def usable(key: str) -> bool:
    """Whether a text can be a key: printable ASCII, without the spaces, the end of a line or the quotation marks of the place that it
    was taken from."""
    return re.fullmatch(r"[!#-&(-~]+", key) is not None


def channel(unit: Unit, key: str, connect: Callable = http.client.HTTPSConnection) -> Callable[[dict], tuple[dict, dict]]:
    """What sends one body for the unit, with one connection for each request and no other try. A request that is not wanted any more
    stays here. Its reservation is given back if no connection was opened for it yet, and stays open after that."""
    if not usable(key):
        raise Stop("fixture", "the key cannot stand in a request")
    def transport(payload: bytes) -> tuple[str, dict]:
        end = unit.clock.monotonic() + LONGEST

        def left() -> float:
            seconds = min(end, unit.until) - unit.clock.monotonic()
            if seconds <= 0:
                raise spend.NoReply("the time is over")
            return seconds
        digest, data = hashlib.sha256(payload).hexdigest(), b""
        unit.note("sent", bytes=len(payload), digest=digest)
        line = connect(HOST, timeout=left())
        try:
            line.connect()
            if late := unit.late():
                raise spend.NoReply(f"not sent: {late}")
            wire = line.sock  # the answer has it, once it is there
            wire.settimeout(left())
            line.request("POST", "/v1/messages", body=payload, headers={
                "x-api-key": key, "anthropic-version": VERSION, "content-type": "application/json"})
            wire.settimeout(left())
            answer = line.getresponse()
            while not answer.isclosed():
                wire.settimeout(left())
                data += (part := answer.read1(1 << 16))
                if not part:
                    break
            if answer.length:
                raise spend.NoReply("the answer broke off")
        except (OSError, http.client.HTTPException) as error:
            raise spend.NoReply(spend.why(error)) from None
        finally:
            line.close()
        if answer.status != 200:
            error = spend.Answered(answer.status, data)
            raise spend.NoReply(spend.why(error)) if answer.status in (408, 429) or answer.status >= 500 else error
        return digest, json.loads(data)
    return lambda asked: spend.send(unit.name, asked, transport, late=unit.late)


def picture(messages: list[dict]) -> str | None:
    """The digest of the last picture in a request, read back from what is sent: with this one before it the solver replies."""
    parts = (part for message in reversed(messages) for block in reversed(message["content"]) for part in reversed(block.get("content") or [block]))
    data = next((part["source"]["data"] for part in parts if part.get("type") == "image"), None)
    return data and hashlib.sha256(base64.b64decode(data)).hexdigest()


def asked(unit: Unit, send: Callable[[dict], tuple[dict, dict]], messages: list[dict]) -> dict | None:
    """The reply to one request, or None if it was lost."""
    unit.note("asked", messages=len(messages), picture=picture(messages))
    try:
        reply, booked = send(body(unit, messages))
    except spend.NoReply as error:
        unit.note("no reply", why=spend.why(error), open=error.sent)
        return None
    except spend.Refused as error:
        stop = Stop("unit stopped by the ledger" if isinstance(error, spend.UnitStopped) else
                    "unit cap reached" if isinstance(error, spend.UnitCap) else "budget refused", spend.why(error))
        unit.ends.append(stop)  # before the evidence, which may fail too
        unit.note("no request", why=spend.why(error), open=error.sent)
        raise unit.ends.pop() from None
    fits = isinstance(booked, dict) and set(booked) == set(BOOKED) \
        and all(type(booked[name]) in types for name, types in BOOKED.items()) \
        and 0 <= booked["known"] <= booked["nano"] <= spend.CAP \
        and booked["scope"] in (None, "unit", "run") and (booked["stop"] is None) == (booked["scope"] is None)
    before = len(unit.ends)
    if not fits:
        unit.ends.append(Stop("channel failure", "nobody knows what the reply cost, or what it stops"))
    elif booked["scope"]:
        unit.ends.append(Stop(f"{booked['scope']} stopped by the ledger", booked["stop"]))
    unit.note("reply", reply=reply, booked=booked if fits else repr(booked))
    if len(unit.ends) > before:
        raise unit.ends.pop()
    return reply


def ask(unit: Unit, send: Callable[[dict], tuple[dict, dict]], messages: list[dict]) -> dict:
    """The next reply. Each request ends with the limits as they are when it is sent. In a unit that goes on the time of a request without a reply
    is none of the solver's: it was the network's or the API's."""
    for lost in range(LOST + 1):
        began = unit.clock.monotonic()
        if lost:
            unit.clock.sleep(max(0.0, min(PACE * lost, unit.rest_of_time())))
        if 0 < (edge := unit.rest_of_time() % 60) < NEAR:
            unit.clock.sleep(edge + 0.01)
        if unit.late():
            messages.append({"role": "user", "content": blocks(unit.tell(""))})
        reply = asked(unit, send, messages)
        if reply is not None:
            return reply
        if unit.goes_on:
            unit.nobodys(unit.clock.monotonic() - began)
    raise Stop("no reply", f"{LOST + 1} requests in a row")


def results(messages: list[dict], answer: Callable[[str], tuple[list, bool]]) -> list[dict]:
    """The answers to the calls of the last message. The API takes no conversation in which a call has none."""
    found = []
    for call in messages[-1]["content"] if messages[-1]["role"] == "assistant" else ():
        if call["type"] == "tool_use":
            said, refused = answer(call["id"])
            found.append({"type": "tool_result", "tool_use_id": call["id"], "content": blocks(said), "is_error": refused})
    return found


def turn(unit: Unit, reply: dict, messages: list[dict]) -> None:
    """One decision: what the reply asks for, and what the solver is told of it."""
    kept = reply.get("stop_reason") in ("tool_use", "end_turn")  # nobody looks at what any other one holds
    if kept and (place := spend.odd(reply.get("content"), spend.BLOCKS, "content")):
        raise Stop("unusable reply", f"no price is known for {place}")
    said = unit.decide(reply)
    if kept and reply["content"]:
        messages.append({"role": "assistant", "content": reply["content"]})
    messages.append({"role": "user", "content": blocks(unit.tell(said)) if said is not None else results(messages, unit.serve)})


def play(unit: Unit, send: Callable[[dict], tuple[dict, dict]]) -> dict:
    """Plays the unit, and answers how it ended."""
    messages = []

    def talk() -> None:
        messages.append({"role": "user", "content": blocks(unit.begin())})
        while True:
            turn(unit, ask(unit, send, messages), messages)

    def asks(message: list) -> str:
        over = results(messages, lambda _: (["This part is over, and nothing more has to be done."], False))
        messages.append({"role": "user", "content": over + blocks(message)})
        reply = asked(unit, send, messages)
        if reply is None:
            raise Stop("no reply", "to a question")
        said = [block for block in reply.get("content") or [] if block.get("type") in ("text", "tool_use", "thinking", "redacted_thinking")]
        if said and reply.get("stop_reason") in ("tool_use", "end_turn"):
            messages.append({"role": "assistant", "content": said})
        return "\n".join(block["text"] for block in said if block["type"] == "text")
    return unit.played(talk, asks)
