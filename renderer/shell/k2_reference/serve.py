"""The subscription's channel: a unit played by Claude Code, whose only tools are the unit's, over a local stdio MCP server
(packet.md, section 10).

The client starts the server itself, as MCP's stdio transport wants it. That process is relay.py, which only carries the lines, so
window, evidence and counts stay in the one process that plays the unit. The client's own reports, one JSON object a line, tell
the driver what no server could know: which tools the solver has, which reply a call stands in, a reply without a call, and the
end.

Written after the specification of 2026-07-28 (every request names its version) with the handshake of the versions before it,
read on 24 December 2026 as the client's reference was. Standard library only.
"""
from __future__ import annotations

import base64
import hashlib
import json
import queue
import secrets
import subprocess
import sys
import threading
from multiprocessing.connection import Listener
from pathlib import Path
from typing import Callable

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from driver import Stop, Unit  # noqa: E402
from paid import EFFORT, MODEL, blocks  # noqa: E402

SERVER = "k2"
PREFIX = f"mcp__{SERVER}__"  # what the client puts before a tool's name
MODERN, LEGACY = "2026-07-28", ("2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05")
META = "io.modelcontextprotocol/"
INFO = {"name": SERVER, "version": "1"}
PATIENCE = 120  # seconds until the client has to show its tools, or the reply that a call stands in
# Beside the unit's tools a client may have this one, which only ends its own conversation.
HARMLESS = "EndConversation"


def flags(unit: Unit, folder: Path) -> list[str]:
    """What the client is started with: no tool, setting, command or server but ours, and nothing kept of the conversation."""
    return ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--model", MODEL, "--effort", EFFORT,
            "--system-prompt-file", str(folder / "prompt.txt"), "--tools", "", "--strict-mcp-config",
            "--mcp-config", str(folder / "server.json"), "--allowedTools", ",".join(PREFIX + tool["name"] for tool in unit.tools),
            "--permission-mode", "dontAsk", "--setting-sources", "user", "--disable-slash-commands", "--no-chrome",
            "--no-session-persistence"]


def content(answer: list) -> list[dict]:
    """An answer of the unit as content of MCP."""
    return [{"type": "text", "text": one} if isinstance(one, str) else
            {"type": "image", "data": base64.b64encode(one).decode("ascii"), "mimeType": "image/png"} for one in answer]


def short(value: object) -> object:
    """A report with the digest of each picture in the picture's place."""
    if isinstance(value, dict):
        if value.get("type") in ("base64", "image") and isinstance(value.get("data"), str):
            return value | {"data": hashlib.sha256(base64.b64decode(value["data"])).hexdigest()}
        return {name: short(one) for name, one in value.items()}
    return [short(one) for one in value] if isinstance(value, list) else value


class Server:
    """Answers the messages of one client, and keeps what its reports say of the solver's replies."""

    def __init__(self, unit: Unit) -> None:
        self.unit, self.proven, self.cancelled = unit, False, set()
        self.calls, self.last = [], None  # the calls that are reported and not yet here, and the last reply that was counted

    # -- what the client reports --

    def begins(self, report: dict) -> None:
        """The client has to show that the solver has the unit's tools and no other, that it is the right model, and that the
        subscription pays."""
        tools, servers = set(report.get("tools", ())), [(one.get("name"), one.get("status")) for one in report.get("mcp_servers", ())]
        if tools - {HARMLESS} != {PREFIX + tool["name"] for tool in self.unit.tools} or servers != [(SERVER, "connected")] \
                or report.get("model") != MODEL or report.get("apiKeySource") not in ("none", "oauth"):
            raise Stop("channel failure", f"the client is not alone with the unit's tools: {sorted(tools)}, {servers}, "
                                          f"{report.get('model')}, {report.get('apiKeySource')}")
        self.proven = True

    def replied(self, message: dict) -> None:
        """One block of a reply; all blocks of a reply have its id."""
        for block in message.get("content", ()):
            if block.get("type") != "tool_use":
                continue
            if block["name"].startswith(PREFIX):
                self.calls.append((message["id"], block["name"][len(PREFIX):], block["input"]))
            elif message["id"] != self.last:  # the client itself answers that there is no such tool
                self.last = message["id"]
                self.unit.spend("call", name=block["name"], given=block["input"])

    # -- what the client asks --

    def found(self, message: object) -> tuple | None:
        """The reported call that this message brings."""
        params = message.get("params") if isinstance(message, dict) else None
        return next((call for call in self.calls if isinstance(params, dict)
                     and call[1:] == (params.get("name"), params.get("arguments", {}))), None)

    def waits(self, message: object) -> bool:
        """Whether this is a call and the client has not reported yet the reply that it stands in."""
        return isinstance(message, dict) and message.get("method") == "tools/call" and not self.found(message)

    def answer(self, message: object) -> dict | None:
        if not isinstance(message, dict) or message.get("jsonrpc") != "2.0" or not isinstance(message.get("method"), str):
            return {"jsonrpc": "2.0", "id": None, "error": {"code": -32600, "message": "Invalid request"}}
        if "id" not in message:
            return None
        params = message.get("params") if isinstance(message.get("params"), dict) else {}
        version = (params.get("_meta") or {}).get(META + "protocolVersion")
        head = {"jsonrpc": "2.0", "id": message["id"]}
        if version not in (None, MODERN):
            return head | {"error": {"code": -32022, "message": "Unsupported protocol version",
                                     "data": {"supported": [MODERN, *LEGACY], "requested": version}}}
        result = self.call(message) if message["method"] == "tools/call" else self.result(message["method"], params, version)
        if result is None:
            return head | {"error": {"code": -32601, "message": "Method not found"}}
        if message["id"] in self.cancelled:  # nothing more is said about it
            return None
        return head | {"result": result | ({"resultType": "complete"} if version else {})}

    def result(self, method: str, params: dict, version: str | None) -> dict | None:
        kept = {"ttlMs": 3_600_000, "cacheScope": "private"} if version else {}
        if method == "initialize":
            asked = params.get("protocolVersion")
            return {"protocolVersion": asked if asked in LEGACY else LEGACY[0], "capabilities": {"tools": {}}, "serverInfo": INFO}
        if method == "server/discover":
            return {"supportedVersions": [MODERN, *LEGACY], "capabilities": {"tools": {}}, "_meta": {META + "serverInfo": INFO}} | kept
        if method == "tools/list":
            return {"tools": [{"name": tool["name"], "description": tool["description"], "inputSchema": tool["input_schema"]}
                              for tool in self.unit.tools]} | kept
        return {} if method == "ping" else None

    def call(self, message: dict) -> dict:
        """A call, of which `found` has the reply. The client sends the calls of one reply one after another, so only the reply's
        id tells that a call is not its first."""
        self.calls.remove(found := self.found(message))
        reply, name, given = found
        refused, again, self.last = self.unit.refused, reply == self.last, reply
        if message["id"] in self.cancelled:
            if not again:
                self.unit.spend("cancelled", name=name, given=given)
            return {}
        answer = self.unit.refuse("a reply has one call") if again else self.unit.call(name, given)
        return {"content": content(answer), "isError": self.unit.refused > refused}


def talk(unit: Unit, client: list[str], environment: dict[str, str], folder: Path) -> None:
    """Plays the unit with a client that is started for it, in the `folder` of its own."""
    prompt, first = unit.begin()
    key, server = secrets.token_hex(32), Server(unit)
    inbox, messages, answers = queue.Queue(), queue.Queue(), queue.Queue()
    with Listener(authkey=bytes.fromhex(key)) as door:
        (folder / "prompt.txt").write_text(prompt, encoding="utf-8", newline="\n")
        (folder / "server.json").write_text(json.dumps({"mcpServers": {SERVER: {
            "type": "stdio", "command": sys.executable, "args": ["-B", str(HERE / "relay.py"), str(door.address)],
            "env": {"K2_RELAY": key}}}}), encoding="utf-8")

        def writes(box: queue.Queue, write: Callable[[bytes], object]) -> None:
            """Each pipe has a thread of its own for this: the client may not read the one before it has the answer on the
            other, and nothing that it does not read may keep the unit from its end."""
            try:
                while (data := box.get()) is not None:
                    write(data)
            except OSError as error:
                inbox.put(("gone", f"the client does not read: {error!r}"))

        def asks() -> None:
            try:
                with door.accept() as line:
                    threading.Thread(target=writes, args=(answers, line.send_bytes), daemon=True).start()
                    while True:
                        message = json.loads(line.recv_bytes())
                        if isinstance(message, dict) and message.get("method") == "notifications/cancelled":
                            server.cancelled.add((message.get("params") or {}).get("requestId"))
                        inbox.put(("asked", message))
            except Exception as error:
                inbox.put(("gone", f"the server's line: {error!r}"))

        def reports() -> None:
            try:
                with process.stdout as lines:
                    for text in lines:
                        inbox.put(("report", dict(json.loads(text))))
                inbox.put(("gone", "the client has ended"))
            except (ValueError, TypeError):
                inbox.put(("gone", "the client reports something else than objects"))

        def hand(data: bytes) -> None:
            process.stdin.write(data)
            process.stdin.flush()

        def say(answer: list) -> None:
            text = json.dumps({"type": "user", "message": {"role": "user", "content": blocks(answer)}, "parent_tool_use_id": None})
            messages.put(text.encode() + b"\n")

        with open(folder / "client.log", "ab") as log:
            process = subprocess.Popen(  # in a group of its own, so that a person's Ctrl+C reaches the driver alone
                [*client, *flags(unit, folder)], env=environment, cwd=folder, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                stderr=log, creationflags=getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0))
        try:
            for work, *given in ((asks,), (reports,), (writes, messages, hand)):
                threading.Thread(target=work, args=given, daemon=True).start()
            say(first)
            waiting, since = [], unit.clock.monotonic()
            while True:
                try:
                    kind, what = inbox.get(timeout=0.2)
                except queue.Empty:
                    kind = what = ""
                unit.in_time()
                if kind == "gone":
                    raise Stop("no reply", what)
                if kind == "asked":
                    waiting.append(what)
                elif kind == "report":
                    unit.note("client", report=short(what))
                    if what.get("type") == "assistant":
                        server.replied(what["message"])
                    elif what.get("type") == "system" and what.get("subtype") == "init":
                        server.begins(what)
                    elif what.get("type") == "result":  # the client stops when a reply has no call
                        if what.get("is_error") or what.get("subtype") != "success":
                            raise Stop("no reply", f"{what.get('subtype')}: {what.get('api_error_status')}")
                        if what.get("stop_reason") == "refusal":
                            raise Stop("refusal by the model")
                        say(unit.cut() if what.get("stop_reason") == "max_tokens" else unit.silent())
                while waiting and not server.waits(waiting[0]):
                    message = waiting.pop(0)
                    if isinstance(message, dict) and message.get("method") == "tools/call" and not server.proven:
                        raise Stop("channel failure", "the client calls a tool before it has shown which tools it has")
                    answer = server.answer(message)
                    if answer is not None:
                        answers.put(json.dumps(answer).encode())
                if server.proven and not waiting:
                    since = unit.clock.monotonic()
                elif unit.clock.monotonic() - since > PATIENCE:
                    raise Stop("channel failure", "the client does not show its tools, or the reply that a call stands in")
        finally:  # the threads end with their pipes
            messages.put(None)
            answers.put(None)
            process.kill()
            process.wait()
            try:
                process.stdin.close()
            except OSError:  # it holds what the client has not read any more
                pass


def play(unit: Unit, client: list[str], environment: dict[str, str], folder: Path) -> dict:
    """Plays the unit, and answers how it ended."""
    return unit.played(lambda: talk(unit, client, environment, folder))
