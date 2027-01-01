"""The subscription's channel: a unit played by Claude Code, whose only tools are the unit's, over a local stdio MCP server
(packet.md, section 10).

The client starts the server itself, as MCP's stdio transport wants it. That process is relay.py, which only carries the lines, so
window, evidence and counts stay in the one process that plays the unit. The client's own reports, one JSON object a line, tell
the driver what no server could know: which tools the solver has, and its replies, which are put together here from the events of
the API's stream. Only a reply that came to its end goes to the unit. A call names the block of the reply that it stands in, and
waits here for that reply.

Before anything of a unit reaches a client, `prove` has seen one that has exactly the unit's tools, the right model and the
subscription, and that names its calls. The client that plays shows the same again before the first picture.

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
import time
from contextlib import contextmanager
from multiprocessing.connection import Listener
from pathlib import Path
from typing import Callable, Iterator

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import check  # noqa: E402
import spend  # noqa: E402
from driver import MESSAGES, PREFIX, PREPARE, SERVER, Stop, Unit, fault  # noqa: E402
from paid import EFFORT, MODEL, blocks  # noqa: E402
from window import Job  # noqa: E402

MODERN, LEGACY = "2026-07-28", ("2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05")
META = "io.modelcontextprotocol/"
CALL = "claudecode/toolUseId"  # where the client's call names the block that it comes from
INFO = {"name": SERVER, "version": "1"}
PATIENCE = 120  # seconds without a word until the client has to show its tools, a reply for a call, or a call for a reply
# Seconds without any word in the middle of a turn, and not the length of a turn. A turn may take as long as it needs: a client that lives says something
# every half minute, also while the solver thinks and while it shortens the conversation (in 1,500 turns of run 1 it was never silent for more than 30
# seconds, and no turn took more than 109), and each word of any kind starts this time anew. Only the unit's own minutes end a turn that speaks. After
# so long a silence nobody is there any more: the unit rests, nothing of the turn was done or counted, and the next start asks for the reply anew. In
# a unit that goes on the client has as long to show its tools and to make a call: one that is silent is the same, wherever it falls silent.
STILL = 600
QUIET = 60  # and from here on the silence is the client's or the network's, and none of the solver's time in a unit that goes on
GRACE = 5  # seconds without a word after the notice of a used-up quota; the reply that such a notice may come with begins sooner
# How much of a window of the quota is as good as all of it: for a unit that goes on, and for one that has a single conversation, which must not begin
# then. Such a unit took two hundredths of the five hours at most in run 1, and the ten decisions that a long one gets for its note less than one.
# Somebody else may use the same subscription at the same time, so there is room beyond that.
FULL, LONGER = {"five_hour": (0.95, 0.85)}, (0.99, 0.97)
WINDOWS = ("five_hour", "seven_day", "seven_day_opus", "seven_day_sonnet")  # the names that a row may hold
# Beside the unit's tools a client may have this one, which only ends its own conversation.
HARMLESS = "EndConversation"
# What a client is asked before any unit: its prompt, its message, and the one call that has to come back.
TRIAL = ("You help to check a connection.", "Call the tool `finish` once, with the statement `ready`. Then answer with one word.", ["finish"])
DELTAS = {"text_delta": "text", "thinking_delta": "thinking", "signature_delta": "signature"}


def window(info: object, single: bool = False) -> dict | None:
    """Of a client's notice the window of the quota that is used up, or as good as that: its name, how much of it is used, and when it begins anew
    (None if nobody knows). Of several the last one to begin anew, because nothing goes on before that. None if there is enough of each."""
    info, found = info if isinstance(info, dict) else {}, []
    given = info.get("unifiedWindows")
    for name, one in given.items() if isinstance(given, dict) else ():
        if isinstance(one, dict) and type(used := one.get("utilization")) in (int, float) and used >= FULL.get(name, LONGER)[single]:
            found.append((name, used, one.get("resetsAt")))
    if info.get("status") == "rejected":
        found.append((info.get("rateLimitType"), 1.0, info.get("resetsAt")))
    named = [{"window": name if name in WINDOWS else "of the subscription", "used": used, "resets": at if type(at) is int and 0 < at < 2**33 else None}
             for name, used, at in found]
    return max(named, key=lambda one: one["resets"] or 2**33) if named else None


def when(quota: dict) -> str:
    """The words for it, for a row and for the person."""
    until = time.strftime("%Y-%m-%d %H:%M UTC", time.gmtime(quota["resets"])) if quota["resets"] else "an unknown time"
    return f"the quota {quota['window']} is {'used up' if quota['used'] >= 1 else 'nearly used up'} until {until}"


def flags(tools: list[dict], folder: Path) -> list[str]:
    """What the client is started with: no tool, setting, command or server but ours, and nothing kept of the conversation."""
    return ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--include-partial-messages", "--verbose",
            "--model", MODEL, "--effort", EFFORT, "--system-prompt-file", str(folder / "prompt.txt"), "--tools", "", "--strict-mcp-config",
            "--mcp-config", str(folder / "server.json"), "--allowedTools", ",".join(PREFIX + tool["name"] for tool in tools),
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


class Words:
    """A port like the unit's for what is no part of its work: the trial and the questions. It keeps what the solver says, does
    nothing and counts nothing. `in_time` raises when its time is over."""

    def __init__(self, in_time: Callable[[], None], ids: set[str]) -> None:
        self.in_time, self.ids, self.waiting, self.said, self.called = in_time, set(ids), [], [], []

    def decide(self, reply: dict) -> str | None:
        found = [block for block in reply["content"] if block["type"] == "tool_use"]
        self.said += [block["text"] for block in reply["content"] if block["type"] == "text"]
        self.called += [block["name"] for block in found]
        self.ids |= {block["id"] for block in found}
        return None if found else ""

    def ready(self, name: str) -> bool:
        return name in self.ids

    def serve(self, name: str) -> tuple[list, bool]:
        return ["This part is over, and nothing more has to be done."], False

    def drop(self, name: str, why: str) -> None:
        pass

    def tell(self, text: str) -> None:
        pass


class Talk:
    """One conversation with a running client: it answers the client's requests, puts the solver's replies together, and hands both
    to a port, which is the unit or Words."""

    def __init__(self, tools: list[dict], inbox: queue.Queue, messages: queue.Queue, answers: queue.Queue, keep: Callable, clock) -> None:
        self.tools, self.inbox, self.messages, self.answers, self.keep, self.clock = tools, inbox, messages, answers, keep, clock
        self.proven, self.turning, self.asked, self.cancelled = False, False, [], set()
        self.foreign = {}  # the calls that the client answers itself, and why
        self.thrown = {}  # the calls that nobody serves any more, and what a request is told that still comes for one
        self.reply, self.parts, self.whole = None, "", set()  # the reply that is on its way, the input of its last call as text, and all that were whole
        self.quota = None  # the reason of a rejection, and until when a word of the solver's may still come (`limited`, `until`)
        self.near = None  # the window of the quota that is as good as used up, by the last notice
        self.unit = None  # whom that concerns (`play`)
        self.goes_on = any(tool["name"] == "note" for tool in tools)  # a unit that does: a long one, which alone has this tool, or its entry (`play`)

    # -- what the client reports --

    def begins(self, report: dict) -> None:
        """The client has to show that the solver has the unit's tools and no other, that it is the right model, and that no key
        pays for it."""
        tools, servers = set(report.get("tools", ())), [(one.get("name"), one.get("status")) for one in report.get("mcp_servers", ())]
        if tools - {HARMLESS} != {PREFIX + tool["name"] for tool in self.tools} or servers != [(SERVER, "connected")] \
                or report.get("model") != MODEL or report.get("apiKeySource") not in ("none", "oauth"):
            raise Stop("channel failure", "the client did not show the required tools, model and subscription")
        self.proven = True

    def event(self, event: dict) -> dict | None:
        """Takes the next event of the API's stream, and answers the reply that is whole with it."""
        kind = event["type"]
        if kind == "message_start":  # what came of one before that did not end is gone
            if event["message"]["model"] != MODEL:
                raise Stop("channel failure", "a reply came from another model")
            self.reply = {"id": event["message"]["id"], "stop_reason": None, "content": []}
        elif kind == "content_block_start":
            self.reply["content"].append(dict(event["content_block"]))
            self.parts = ""
        elif kind == "content_block_delta":
            delta, block = event["delta"], self.reply["content"][event["index"]]
            if delta["type"] == "input_json_delta":
                self.parts += delta["partial_json"]
            elif delta["type"] in DELTAS:
                name = DELTAS[delta["type"]]
                block[name] = block.get(name, "") + delta[name]
        elif kind == "content_block_stop" and self.reply["content"][-1]["type"] == "tool_use":
            try:
                self.reply["content"][-1]["input"] = json.loads(self.parts or "{}")
            except ValueError:  # it may be cut off; no unit takes a call without input
                self.reply["content"][-1]["input"] = None
        elif kind == "message_delta":
            self.reply["stop_reason"] = event["delta"]["stop_reason"]
        elif kind == "message_stop":
            whole, self.reply = self.reply, None
            return whole
        return None

    def own(self, reply: dict) -> dict:
        """The reply with the tools' names as the unit knows them. The client itself answers a call of any other tool."""
        content = []
        for block in reply["content"]:
            if block["type"] == "tool_use":
                if block["name"].startswith(PREFIX):
                    block = block | {"name": block["name"][len(PREFIX):]}
                else:
                    self.foreign[block["id"]] = "there is no such tool"
            content.append(block)
        return reply | {"content": content}

    def throw(self, reply: dict, words: str) -> None:
        """Nothing of this reply is done, but the client may have begun with its calls, and its requests need an answer all the same."""
        self.thrown |= {block["id"]: words for block in reply["content"] if block.get("type") == "tool_use" and isinstance(block.get("id"), str)}

    def moved_on(self, broken: dict | None, port: Unit | Words) -> None:
        """Another reply has begun. So the solver has an answer to every earlier call, whoever gave it; a reply that `broke` off is gone;
        and no quota keeps the solver from answering."""
        if broken:
            self.throw(broken, Unit.CUT_OFF)
        for call in port.waiting:
            self.foreign.setdefault(call["id"], "the client went on without it")
        self.quota = None

    def told(self, message: object) -> None:
        """The client reports what the solver was told. A call that still waits then was answered by the client itself."""
        content = message.get("content") if isinstance(message, dict) else None
        for block in content if isinstance(content, list) else ():
            if isinstance(block, dict) and isinstance(block.get("tool_use_id"), str):
                self.foreign.setdefault(block["tool_use_id"], "the client answered it itself")

    def limited(self, info: object) -> None:
        """The client's notice about the quota. A used-up one stands until a reply begins or a better notice comes. A reply that is on its
        way may still come to its end, and is silent while the solver thinks."""
        if not isinstance(info, dict):
            return
        self.near = window(info)
        if self.unit:
            self.unit.hurry(self.near)
        status, limit = info.get("status"), info.get("rateLimitType")
        # Each ordinary notice of an account without paid extra use says "rejected" there: that is the safe state, and no reason to stop.
        if info.get("isUsingOverage") or limit == "overage" or (
                status == "rejected" and info.get("overageStatus") in ("allowed", "allowed_warning")):
            raise Stop("no reply", "the client reported overage, which this run cannot use")
        if status in ("allowed", "allowed_warning"):
            self.quota = None
        elif status == "rejected" and self.quota is None:
            self.quota = when(self.near), self.clock.monotonic() + (PATIENCE if self.reply else GRACE)

    def withdraw(self, message: object) -> bool:
        """Notice a withdrawal even during a press, before handing back a picture."""
        if isinstance(message, dict) and message.get("method") == "notifications/cancelled":
            self.cancelled.add((message.get("params") or {}).get("requestId"))
            return True
        return False

    # -- what the client asks --

    def answer(self, message: object, port: Unit | Words) -> dict | None:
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
        if message["method"] == "tools/call":
            name = self.block(message)
            said, refused = port.serve(name) if name not in self.thrown else (port.tell(self.thrown[name]) or port.serve(name)[0], True)
            result = {"content": content(said), "isError": refused}
        else:
            result = self.result(message["method"], params, version)
        if result is None:
            return head | {"error": {"code": -32601, "message": "Method not found"}}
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
                              for tool in self.tools]} | kept
        return {} if method == "ping" else None

    def block(self, message: object) -> str | None:
        """The id of the block that a call comes from; None if this is no call."""
        if not isinstance(message, dict) or message.get("method") != "tools/call":
            return None
        params = message.get("params") if isinstance(message.get("params"), dict) else {}
        name = (params.get("_meta") or {}).get(CALL)
        if not self.proven or not isinstance(name, str) or not name:
            raise Stop("channel failure", "the client calls a tool before it has shown which tools it has, or without the call's id")
        return name

    def serve(self, port: Unit | Words) -> None:
        """Answers all that can be answered now: a call as soon as it is the next one of a whole reply, or once nobody serves it any more."""
        while True:
            while port.waiting and (name := port.waiting[0]["id"]) in self.foreign:
                self.thrown[name] = "Nothing was done."
                port.drop(name, self.foreign[name])
            message = next((one for one in self.asked if (name := self.block(one)) is None or name in self.thrown or port.ready(name)), None)
            if message is None:
                return
            if isinstance(message, dict) and message.get("id") in self.cancelled:
                if (name := self.block(message)) and name not in self.thrown:
                    port.drop(name, "the client took the call back")
                answer = None
            else:
                answer = self.answer(message, port)  # a call at which the unit ends stays asked, and gets its answer with the questions
            self.asked.remove(message)
            if answer is not None and message.get("id") not in self.cancelled:
                self.answers.put(json.dumps(answer).encode())

    # -- the conversation --

    def say(self, answer: list) -> None:
        self.turning = True
        self.messages.put(json.dumps({"type": "user", "message": {"role": "user", "content": blocks(answer)},
                                      "parent_tool_use_id": None}).encode() + b"\n")

    def until(self, port: Unit | Words) -> None:
        """Carries everything between client and port, until the port raises something or has no more to tell."""
        text, since = None, self.clock.monotonic()  # what the port says to the last reply, if that had no call
        waiting, still, free = False, None, 0.0  # since when nothing at all has come, and how much of it was taken from nobody's time
        while True:
            try:
                kind, what = self.inbox.get(timeout=0.2)
            except queue.Empty:
                kind = what = ""
            now = self.clock.monotonic()
            still, free = (None, 0.0) if kind else (now if still is None else still, free)
            if self.goes_on and isinstance(port, Unit) and still is not None and self.turning and now - still > QUIET:
                port.nobodys(now - still - free)
                free = now - still
            port.in_time()
            if still is not None and self.turning and now - still >= STILL:
                raise Stop("no reply", self.quota[0] if self.quota else "the client stands still in the middle of a turn")
            if kind == "gone":
                raise Stop("no reply", self.quota[0] if self.quota else what)
            # A client that is silent cannot hold up a rest. A reply on its way, a call that it still has to make, the end of a turn without
            # one and a request that waits are finished first: the decision is spent, and the questions need the conversation at rest.
            if not kind and isinstance(port, Unit) and port.long and not (self.reply or self.asked or port.waiting or text is not None) and port.rest():
                raise Stop("paused")
            progress = False
            if kind == "asked":
                if not self.withdraw(what):
                    self.asked.append(what)
            elif kind == "report" and what.get("type") == "stream_event":
                before = self.reply
                try:
                    whole = self.event(what["event"])
                except (KeyError, TypeError, IndexError, AttributeError) as error:
                    raise Stop("channel failure", f"the client's stream is not the API's: {fault(error)}") from None
                progress = whole is not None or what["event"]["type"] in ("content_block_start", "content_block_delta", "content_block_stop", "message_delta")
                if self.reply:
                    text = None
                    if self.reply is not before:
                        self.moved_on(before, port)
                if whole:
                    if whole["id"] in self.whole:  # it would be a second decision
                        raise Stop("channel failure", "a reply came twice")
                    self.whole.add(whole["id"])
                    self.keep("reply", reply=whole)
                    text = port.decide(self.own(whole))
                    if text is not None:
                        self.throw(whole, text)
            elif kind == "report":
                self.keep("client", report=short(what))
                if what.get("type") == "system" and what.get("subtype") == "init":
                    progress = not self.proven
                    self.begins(what)
                elif what.get("type") == "user":
                    self.told(what.get("message"))
                elif what.get("type") == "rate_limit_event":
                    self.limited(what.get("rate_limit_info"))
                elif what.get("type") == "result":  # the client stops when a reply has no call
                    self.turning = False
                    if text is None or what.get("api_error_status") == 429:
                        note = "the client reported 429" if what.get("api_error_status") == 429 else "the client ended the turn"
                        raise Stop("no reply", note + (f"; {self.quota[0]}" if self.quota else ""))
                    answer, text = port.tell(text), None
                    if answer is None:
                        return
                    self.say(answer)
            before_calls = len(port.waiting)
            self.serve(port)
            if progress or len(port.waiting) < before_calls:
                waiting = False
                since = self.clock.monotonic()
                if self.quota:  # the solver still gets its answer, however long it thinks: each word of it gives it the time anew
                    self.quota = self.quota[0], max(self.quota[1], since + PATIENCE)
            elif kind == "report" and what.get("type") == "system" and what.get("subtype") in ("waiting", "api_retry"):
                waiting = True
            if self.quota and self.clock.monotonic() >= self.quota[1]:
                raise Stop("no reply", self.quota[0])
            if not (self.asked or port.waiting or self.turning and not self.proven or waiting):
                since = self.clock.monotonic()
            elif self.clock.monotonic() - since >= (STILL if (silent := self.goes_on and not (self.quota or waiting or self.asked)) else PATIENCE):
                if self.quota or waiting:
                    raise Stop("no reply", self.quota[0] if self.quota else "the client kept waiting")
                raise Stop("no reply" if silent else "channel failure", "the client does not show its tools, a reply for its call, or a call for its reply")


@contextmanager
def client(command: list[str], environment: dict[str, str], folder: Path, tools: list[dict], prompt: str, keep: Callable,
           clock=time) -> Iterator[Talk]:
    """A client that is started for one conversation, in the `folder` of its own. `keep` writes down what it reports. It ends with all
    that it started, a real client behind a shim included, when the conversation does or the driver."""
    key = secrets.token_hex(32)
    inbox, messages, answers = queue.Queue(), queue.Queue(), queue.Queue()
    talk = Talk(tools, inbox, messages, answers, keep, clock)
    with Listener(authkey=bytes.fromhex(key)) as door:
        spend.retry_busy(lambda: (folder / "prompt.txt").write_text(prompt, encoding="utf-8", newline="\n"))
        spend.retry_busy(lambda: (folder / "server.json").write_text(json.dumps({"mcpServers": {SERVER: {
            "type": "stdio", "command": sys.executable, "args": ["-B", str(HERE / "relay.py"), str(door.address)],
            "env": {"K2_RELAY": key}}}}), encoding="utf-8"))

        def writes(box: queue.Queue, write: Callable[[bytes], object]) -> None:
            """Each pipe has a thread of its own for this: the client may not read the one before it has the answer on the
            other, and nothing that it does not read may keep the unit from its end."""
            try:
                while (data := box.get()) is not None:
                    write(data)
            except OSError as error:
                inbox.put(("gone", f"the client does not read: {fault(error)}"))

        def asks() -> None:
            try:
                with door.accept() as line:
                    threading.Thread(target=writes, args=(answers, line.send_bytes), daemon=True).start()
                    while True:
                        message = json.loads(line.recv_bytes())
                        if not talk.withdraw(message):
                            inbox.put(("asked", message))
            except Exception as error:
                inbox.put(("gone", f"the server's line: {fault(error)}"))

        def reports() -> None:
            try:
                with process.stdout as lines:
                    for text in lines:
                        inbox.put(("report", dict(json.loads(text))))
                inbox.put(("gone", "the client has ended"))
            except (ValueError, TypeError):
                inbox.put(("gone", "the client reports something else than objects"))
            except OSError as error:
                inbox.put(("gone", f"the client's output: {fault(error)}"))

        def hand(data: bytes) -> None:
            process.stdin.write(data)
            process.stdin.flush()

        job = Job()
        with spend.retry_busy(lambda: open(folder / "client.log", "ab")) as log:
            process = job.start([*command, *flags(tools, folder)], env=environment, cwd=folder, stdin=subprocess.PIPE,
                                stdout=subprocess.PIPE, stderr=log)
        try:
            for work, *given in ((asks,), (reports,), (writes, messages, hand)):
                threading.Thread(target=work, args=given, daemon=True).start()
            yield talk
        finally:  # the threads end with their pipes
            messages.put(None)
            answers.put(None)
            job.end()
            try:
                process.wait(timeout=30)
            except subprocess.TimeoutExpired:  # what the unit came to counts, and not that the system is slow to let a dead client go
                pass
            try:
                process.stdin.close()
            except OSError:  # it holds what the client has not read any more
                pass


def prove(command: list[str], environment: dict[str, str], folder: Path, tools: list[dict], single: bool = False) -> list[dict]:
    """Shows with a conversation about nothing that such a client is fit for a unit, and answers what it reported. If the quota is as good as used up,
    no unit begins, and a `single` one, which cannot be interrupted, not even near that: the `Stop` says with which window that is so."""
    kept, end = [], time.monotonic() + PREPARE

    def in_time() -> None:
        if time.monotonic() >= end:
            raise Stop("no reply", "the trial took too long")
    with client(command, environment, folder, tools, TRIAL[0], lambda kind, **fields: kept.append(fields), time) as talk:
        words = Words(in_time, set())
        talk.say([TRIAL[1]])
        try:
            talk.until(words)
        except Stop as stop:
            stop.quota = talk.near
            raise
    notices = [window(one.get("report", {}).get("rate_limit_info"), single) for one in kept if one.get("report", {}).get("type") == "rate_limit_event"]
    if notices and notices[-1]:
        stop = Stop("no reply", when(notices[-1]))
        stop.quota = notices[-1]
        raise stop
    if words.called != TRIAL[2]:
        raise Stop("channel failure", "the trial did not make just the required call")
    return kept


def play(unit: Unit, command: list[str], environment: dict[str, str], folder: Path, trial: list[dict]) -> dict:
    """Plays the unit, and answers how it ended. `trial` is what `prove` answered."""
    with client(command, environment, folder, unit.tools, unit.prompt, unit.note, unit.clock) as talk:
        talk.goes_on, talk.unit = unit.goes_on, unit

        def plays() -> None:
            unit.note("trial", reports=trial)
            words = Words(unit.in_time, set())
            talk.say([check.marked(MESSAGES, "greeting")])
            talk.until(words)
            if not talk.proven or words.called:
                raise Stop("channel failure", "the client did not show its tools before the first picture, or used one")
            talk.say(unit.begin())
            talk.until(unit)

        def asks(message: list) -> str:
            words = Words(unit.in_time, unit.ids)
            if talk.turning:  # the reply to the last answer
                talk.until(words)
                words.said.clear()
            talk.say(message)
            talk.until(words)
            return "\n".join(words.said)
        return unit.played(plays, asks)
