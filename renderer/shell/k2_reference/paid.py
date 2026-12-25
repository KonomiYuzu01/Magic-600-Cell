"""The paid channel: a unit played through POST /v1/messages (packet.md, section 10). Only M3 and M6 may cost money.

Every request goes through `spend.send`, which reserves its worst case first and hands the bytes to the connection once. What was
lost for certain is followed by a new request with a reservation of its own; nothing here sends the same one again. What a reply
cost, and what the ledger stops, counts before anybody writes the reply down or looks into it.

The key is read from the environment by play.py, and stands in no file, evidence or message. Standard library only.
"""
from __future__ import annotations

import base64
import hashlib
import http.client
import json
import sys
from pathlib import Path
from typing import Callable

sys.path.insert(0, str(Path(__file__).resolve().parent))

import spend  # noqa: E402
from driver import Stop, Unit  # noqa: E402

MODEL, EFFORT = spend.MODEL, "medium"
HOST, VERSION = "api.anthropic.com", "2026-10-21"
LOST, PACE = 3, 30  # lost requests in a row that a unit survives, and the seconds after the first one; then twice and three times
LONGEST = 900  # seconds for one request
BOOKED = {"id": [str], "nano": [int], "known": [int], "stop": [str, type(None)], "scope": [str, type(None)]}
REPLIED = ("thinking", "redacted_thinking", "text", "tool_use")
COUNTED = ("model", "system", "messages", "tools", "tool_choice", "thinking", "output_config")


def blocks(answer: list) -> list[dict]:
    """An answer of the unit as blocks of the API: pictures first."""
    return [{"type": "text", "text": one} if isinstance(one, str) else {"type": "image", "source": {
        "type": "base64", "media_type": "image/png", "data": base64.b64encode(one).decode("ascii")}} for one in answer]


def body(unit: Unit, prompt: str, messages: list[dict]) -> dict:
    return {"model": MODEL, "max_tokens": spend.OUTPUT_LIMIT, "inference_geo": "global", "service_tier": "standard_only",
            "metadata": {"user_id": unit.name}, "system": [{"type": "text", "text": prompt}],
            "tools": [{"type": "custom", **tool} for tool in unit.tools],
            "tool_choice": {"type": "auto", "disable_parallel_tool_use": True}, "thinking": {"type": "adaptive"},
            "output_config": {"effort": EFFORT}, "cache_control": {"type": "ephemeral", "ttl": "5m"}, "messages": messages}


def channel(unit: Unit, key: str, connect: Callable = http.client.HTTPSConnection) -> Callable[[dict], tuple[dict, dict]]:
    """What sends one body for the unit, with one connection for each request and no other try."""
    def post(path: str, payload: bytes) -> dict:
        line = connect(HOST, timeout=max(1.0, min(LONGEST, unit.rest_of_time())))
        try:
            line.request("POST", path, body=payload, headers={
                "x-api-key": key, "anthropic-version": VERSION, "content-type": "application/json"})
            answer = line.getresponse()
            data = answer.read()
        except (OSError, http.client.HTTPException) as error:
            raise spend.NoReply(type(error).__name__) from None
        finally:
            line.close()
        if answer.status in (408, 429) or answer.status >= 500:
            raise spend.NoReply(f"HTTP {answer.status}")
        if answer.status != 200:
            raise ValueError(f"HTTP {answer.status}: {data[:300]!r}")
        return json.loads(data)

    def transport(payload: bytes) -> tuple[str, dict]:
        digest = hashlib.sha256(payload).hexdigest()
        unit.note("sent", bytes=len(payload), digest=digest)
        return digest, post("/v1/messages", payload)

    def count(asked: dict) -> int:
        few = {name: asked[name] for name in COUNTED if name in asked}
        return post("/v1/messages/count_tokens", json.dumps(few, ensure_ascii=False).encode("utf-8"))["input_tokens"]
    return lambda asked: spend.send(unit.name, asked, transport, count)


def ask(unit: Unit, send: Callable[[dict], tuple[dict, dict]], prompt: str, messages: list[dict]) -> dict:
    """The next reply. Each request ends with the limits as they are when it is sent."""
    for lost in range(LOST + 1):
        if lost:
            unit.clock.sleep(max(0.0, min(PACE * lost, unit.rest_of_time())))
        unit.over()
        now = unit.left()
        if now != unit.told:
            unit.told = now
            unit.note("told", text=now, frame=None)
            messages.append({"role": "user", "content": blocks([now])})
        unit.note("asked", messages=len(messages))
        try:
            reply, booked = send(body(unit, prompt, messages))
        except spend.NoReply as error:
            unit.note("no reply", why=str(error), open=error.sent)
            continue
        except spend.Refused as error:
            stop = Stop("unit cap reached" if isinstance(error, spend.UnitCap) else "budget refused", str(error))
            unit.ends.append(stop)  # before the evidence, which may fail too
            unit.note("no request", why=str(error), open=error.sent)
            raise unit.ends.pop() from None
        fits = isinstance(booked, dict) and set(booked) == set(BOOKED) \
            and all(type(booked[name]) in types for name, types in BOOKED.items()) \
            and 0 <= booked["known"] <= booked["nano"] <= spend.CAP \
            and booked["scope"] in (None, "unit", "run") and (booked["stop"] is None) == (booked["scope"] is None)
        if not fits:
            unit.ends.append(Stop("channel failure", "nobody knows what the reply cost, or what it stops"))
        elif booked["scope"]:
            unit.ends.append(Stop(f"{booked['scope']} stopped by the ledger", booked["stop"]))
        unit.note("reply", reply=reply, booked=booked if fits else repr(booked))
        if unit.ends:
            raise unit.ends.pop()
        return reply
    raise Stop("no reply", f"{LOST + 1} requests in a row")


def turn(unit: Unit, reply: dict, messages: list[dict]) -> None:
    """One decision: what the reply asks for, and what the solver is told of it."""
    why, content = reply["stop_reason"], reply.get("content")
    if why == "refusal":  # nobody looks at what these three hold
        raise Stop("refusal by the model")
    if why == "schema_enforcement_failed":  # the next request has the same messages and the new limits
        return unit.spend("broken")
    if why in ("max_tokens", "model_context_window_exceeded"):
        messages.append({"role": "user", "content": blocks(unit.cut())})
        return None
    place = spend.odd(content, spend.BLOCKS, "content")
    kinds = [] if place else [block.get("type") for block in content]
    calls = [block for block, kind in zip(content or [], kinds) if kind == "tool_use"]
    if place or not set(kinds) <= set(REPLIED) or why not in ("tool_use", "end_turn") or (why == "tool_use") != bool(calls) \
            or any(not {"id", "name", "input"} <= set(call) for call in calls):
        raise Stop("unusable reply", f"{why} with {place or kinds}")
    if content:
        messages.append({"role": "assistant", "content": content})
    if not calls:
        messages.append({"role": "user", "content": blocks(unit.silent())})
        return None
    results = []
    for call in calls:  # the API takes no conversation in which a call has no answer
        refused = unit.refused
        answer = unit.refuse("a reply has one call") if results else unit.call(call["name"], call["input"])
        results.append({"type": "tool_result", "tool_use_id": call["id"], "content": blocks(answer), "is_error": unit.refused > refused})
    messages.append({"role": "user", "content": results})
    return None


def play(unit: Unit, send: Callable[[dict], tuple[dict, dict]]) -> dict:
    """Plays the unit, and answers how it ended."""
    def talk() -> None:
        prompt, first = unit.begin()
        messages = [{"role": "user", "content": blocks(first)}]
        while True:
            turn(unit, ask(unit, send, prompt, messages), messages)
    return unit.played(talk)
