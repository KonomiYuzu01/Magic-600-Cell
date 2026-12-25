"""What stands in for the real thing in the tests of K2's driver: a clock, a small program behind the window's contract of driver.py,
the calls of Windows, the other end of the paid channel's connection, and a client of the MCP server. None of them opens a
window, reaches the desktop or the network, or costs anything.

Program, connection and Windows can fail at every point: `faults` maps a call by its name and number ("do 3", "see 1") to what
happens there, which is an exception to raise or an answer in place of the usual one.

A model's turns are a list, the same for both channels. A turn is the list of a reply's calls, each a tool's name and its input;
an empty list is a reply without a call, and "cut" and "refusal" are replies that ended so.

    python -B tests/fakes.py FLAGS...     plays Claude Code with the flags of serve.py, by `turns.json` in its folder

Standard library only.
"""
import functools
import hashlib
import itertools
import json
import os
import struct
import subprocess
import sys
import time
import zlib
from pathlib import Path


def client(flags):
    """Claude Code, as far as serve.py has to do with it. `turns.json` holds the `turns`, the `era` of its MCP ("modern" or
    "legacy"), and changes to what it reports of itself. A turn may also be "gone": the client ends there. One that is `deaf`
    reads no answer to a call."""
    plan = json.loads(Path("turns.json").read_text(encoding="utf-8"))
    config = json.loads(Path(flags[flags.index("--mcp-config") + 1]).read_text(encoding="utf-8"))["mcpServers"]["k2"]
    server = subprocess.Popen([config["command"], *config["args"]], env=os.environ | config["env"], stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE)
    numbers = iter(range(1, 10**6))

    def report(**fields):
        print(json.dumps(fields), flush=True)

    def ask(method, **params):
        if plan["era"] == "modern":
            params["_meta"] = {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientCapabilities": {}}
        number = next(numbers)
        server.stdin.write(json.dumps({"jsonrpc": "2.0", "id": number, "method": method, "params": params}).encode() + b"\n")
        server.stdin.flush()
        if method == "tools/call" and plan["deaf"]:
            time.sleep(60)
        answer = json.loads(server.stdout.readline())
        assert answer["id"] == number
        return answer["result"]

    ask("server/discover") if plan["era"] == "modern" else ask("initialize", protocolVersion="2025-11-25", capabilities={})
    tools = ["mcp__k2__" + tool["name"] for tool in ask("tools/list")["tools"]]
    turns = iter(plan["turns"])
    for _ in sys.stdin:
        report(**{"type": "system", "subtype": "init", "tools": tools, "mcp_servers": [{"name": "k2", "status": "connected"}],
                  "model": flags[flags.index("--model") + 1], "apiKeySource": "none"} | plan["init"])
        for number, turn in enumerate(turns, 1):
            if turn == "gone":
                os._exit(3)
            reply = {"id": f"msg_{next(numbers)}", "model": flags[flags.index("--model") + 1]}
            calls = [] if isinstance(turn, str) else turn
            if not calls:
                report(type="assistant", message=reply | {"content": [{"type": "text", "text": "I look."}]})
                report(type="result", subtype="success", is_error=False, num_turns=number,
                       stop_reason={"cut": "max_tokens", "refusal": "refusal"}.get(turn or "", "end_turn"))
                break
            for name, given in calls:
                report(type="assistant", message=reply | {"content": [
                    {"type": "tool_use", "id": f"toolu_{next(numbers)}", "name": "mcp__k2__" + name, "input": given}]})
            for name, given in calls:
                answer = ask("tools/call", name=name, arguments=given)
                report(type="user", message={"role": "user", "content": [{"type": "tool_result", "content": answer["content"]}]})


if __name__ == "__main__":  # before the imports, which take their time
    client(sys.argv[1:])
    sys.exit()

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "renderer" / "shell" / "k2_reference"))

import driver  # noqa: E402
import window  # noqa: E402

READY = {"build": "b" * 64, "session": "session-5c1e", "epoch": 1, "sample": False, "services": ["engine", "journal"]}


class Clock:
    """Time passes only while somebody sleeps."""

    def __init__(self):
        self.now = 0.0

    def monotonic(self):
        return self.now

    def sleep(self, seconds):
        self.now += seconds


class Faulty:
    """Keeps its calls, and does what is planned for this one."""
    faults, calls = {}, ()

    def at(self, call):
        self.calls = [*self.calls, call]
        fault = self.faults.get(f"{call} {self.calls.count(call)}")
        if isinstance(fault, BaseException):
            raise fault
        return fault


@functools.lru_cache(maxsize=None)
def picture(text=""):
    """A picture of the right size that shows this text: one pixel for a letter."""
    pixels = bytearray(4 * driver.SIZE[0] * driver.SIZE[1])
    pixels[0:4 * len(text):4] = text.encode("ascii")
    return window.png(bytes(pixels), *driver.SIZE)


def shown(png):
    """The text that such a picture shows."""
    row = zlib.decompressobj().decompress(png[png.index(b"IDAT") + 4:], 1 + 3 * driver.SIZE[0])
    return row[3::3].rstrip(b"\0").decode("ascii")


class Program(Faulty):
    """A program that is nothing but its session's journal: a key that is pressed is a turn, which it writes down and shows, and
    Alt+F4 closes it. "lost" as the answer of `do` is an input that never arrived and of which nobody knows."""

    def __init__(self, world, clock, faults=None, **ready):
        self.journal, self.clock, self.faults, self.ready = world / "session" / "journal", clock, faults or {}, READY | ready
        self.running, self.code, self.down, self.done = False, 0, [], []
        self.journal.parent.mkdir(parents=True, exist_ok=True)

    def turns(self):
        data, at, found = self.journal.read_bytes() if self.journal.exists() else b"", 0, []
        while at < len(data):
            size = struct.unpack_from("<I", data, at)[0]
            found.append(data[at + 8:at + 8 + size].decode())
            at += size + 40
        return found

    def turn(self, name):
        text = name.encode()
        with open(self.journal, "ab") as file:
            file.write(struct.pack("<II", len(text), len(text) ^ 0xFFFFFFFF) + text + hashlib.sha256(text).digest())

    def open(self):
        fault = self.at("open")
        self.running, self.code = True, 0
        return self.ready if fault is None else fault

    def alive(self):
        if not self.running:
            raise driver.Exited(self.code)

    def see(self):
        fault = self.at("see")
        self.alive()
        self.clock.sleep(1)
        return fault or picture(" ".join(self.turns()))

    def do(self, action):
        self.alive()
        fault = self.at("do")
        if fault in (driver.NOTHING, "lost"):
            return driver.PART if fault == "lost" else fault
        self.done.append(action)
        if action["do"] == "hold":
            self.down.append(action["key"])
        elif action["do"] == "release":
            self.down.remove(action["key"])
        elif action["do"] == "press" and action["key"] == "F4":
            self.running = False
        elif action["do"] == "press":
            self.turn("+".join([*action["with"], action["key"]]))
        return fault or driver.DONE

    def neutral(self):
        fault = self.at("neutral")
        self.down = []
        return fault or []

    def close(self):
        fault = self.at("close")
        self.running = False
        return fault or {"code": self.code, "ended": False}


class Windows(Faulty):
    """window.Api with one window of one program, which draws what the test puts into `pixels`, and another window beside it."""
    OURS, OTHER = 11, 22

    def __init__(self, faults=None):
        self.faults, self.log, self.down, self.place, self.exit = faults or {}, [], set(), (0, 0), None
        self.focus, self.pixels, self.found, self.language = self.OTHER, [], [self.OURS], window.US
        self.pid = 77

    def poll(self):
        return self.exit

    def start(self, command, environment, folder):
        self.log.append(("start", command, environment, folder))
        self.at("start")
        return self

    def end_job(self):
        self.log.append("end job")
        self.exit = 1 if self.exit is None and self.at("end job") is None else self.exit

    def windows(self, pid):
        return self.found if pid == self.pid else []

    def exists(self, handle):
        return handle in self.found

    def answers(self, handle):
        return self.at("answers") is None

    def size(self, handle):
        return self.at("size") or driver.SIZE

    def front(self):
        return self.at("front") or self.focus

    def bring_to_front(self, handle):
        self.focus = self.focus if self.at("bring to front") else handle

    def on_screen(self, handle, x, y):
        return x + 100, y + 50

    def pointer(self):
        return self.at("pointer") or self.place

    def under(self, x, y):
        return self.at("under") or self.OURS

    def send(self, event):
        if self.at("send") is not None:
            return False
        self.log.append(event)
        if event[0] == "move":
            self.place = event[1:]
        elif event[0] in ("key", "button"):
            (self.down.add if event[2] else self.down.discard)(event[1])
        return True

    def is_down(self, name):
        return self.at("is down") or name in self.down

    def keyboard(self, handle):
        return self.language

    def draw(self, handle, width, height):
        self.at("draw")
        return self.pixels.pop(0) if len(self.pixels) > 1 else self.pixels[0]

    def ask_to_close(self, handle):
        self.log.append("ask to close")
        self.exit = 0 if self.at("ask to close") is None else None

    def empty_clipboard(self, pid):
        self.log.append(("empty clipboard", pid))
        return self.at("empty clipboard") is None


def tokens(asked, output):
    """What the API might count for a body: `output` for each earlier reply with its thinking, a picture by its size, and a token
    for three and a half letters of the rest."""
    said = [row for row in asked["messages"] if row["role"] == "user"]
    text = json.dumps(asked | {"messages": said}, ensure_ascii=False)
    pictures = [block["source"]["data"] for row in said for outer in row["content"] for block in (outer.get("content") or [outer])
                if block["type"] == "image"]
    return 300 + output * (len(asked["messages"]) - len(said)) + 1_196 * len(pictures) + (len(text) - sum(map(len, pictures))) * 2 // 7


class Connection(Faulty):
    """The other end of the paid channel's connection, in place of http.client.HTTPSConnection. It answers POST /v1/messages with
    the next of `turns`; a fault of "messages" or "count" may be the status of a failure too. Its usage is that of a cache which
    keeps the whole prompt of the request before, except at the requests in `misses`."""
    numbers = itertools.count(1)  # no two replies have the same id

    def __init__(self, turns, faults=None, output=1_500, misses=()):
        self.turns, self.faults, self.output, self.misses = iter(turns), faults or {}, output, misses
        self.bodies, self.headers, self.kept, self.status, self.data = [], [], 0, 0, b""

    def __call__(self, host, timeout):
        assert host == "api.anthropic.com" and 0 < timeout <= 900
        return self

    def request(self, method, path, body, headers):
        asked = json.loads(body)
        self.headers.append(headers)
        name = {"/v1/messages": "messages", "/v1/messages/count_tokens": "count"}[path]
        assert method == "POST"
        if name == "messages":
            self.bodies.append(asked)
        fault = self.at(name)
        self.status, self.data = (fault, b"{}") if type(fault) is int else (200, fault) if fault else \
            (200, json.dumps({"input_tokens": tokens(asked, self.output)} if name == "count" else self.reply(asked)).encode())

    def reply(self, asked):
        now, turn, number = tokens(asked, self.output), next(self.turns), next(self.numbers)
        read = 0 if len(self.bodies) in self.misses else self.kept
        used = {"input_tokens": 0, "cache_creation_input_tokens": now - read, "cache_read_input_tokens": read, "output_tokens": self.output,
                "cache_creation": {"ephemeral_5m_input_tokens": now - read, "ephemeral_1h_input_tokens": 0}}
        self.kept = now
        calls = [] if isinstance(turn, str) else [
            {"type": "tool_use", "id": f"toolu_{number}_{at}", "name": name, "input": given} for at, (name, given) in enumerate(turn)]
        why = {"cut": "max_tokens", "refusal": "refusal"}[turn] if isinstance(turn, str) else "tool_use" if calls else "end_turn"
        return {"id": f"msg_{number}", "type": "message", "role": "assistant", "model": asked["model"], "stop_reason": why, "usage": used,
                "content": [{"type": "thinking", "thinking": "", "signature": "s" * 40}, {"type": "text", "text": "I look."}, *calls]}

    def getresponse(self):
        return self

    def read(self):
        return self.data

    def close(self):
        pass
