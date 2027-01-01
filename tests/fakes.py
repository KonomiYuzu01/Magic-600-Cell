"""What stands in for the real thing in the tests of K2's driver: a clock, a small program behind the window's contract of driver.py,
the calls of Windows, the other end of the paid channel's connection, and a client of the MCP server. None of them opens a
window, reaches the desktop or the network, or costs anything.

Program, connection and Windows can fail at every point: `faults` maps a call by its name and number ("do 3", "see 1") to what
happens there, which is an exception to raise, a function to call first, or an answer in place of the usual one.

A model's turns are a list, the same for both channels. A turn is the list of a reply's calls, each a tool's name and its input;
an empty list is a reply without a call, and "cut", "refusal" and "broken" are replies that ended so. A turn may be a whole reply
too, with its stop reason and its blocks.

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


WHY = {"cut": "max_tokens", "refusal": "refusal", "broken": "schema_enforcement_failed"}


# What a solver answers to the form of the report (feel.py).
REPORT = json.dumps({"suggestions": [{"moment": "the first turn", "seen": "nothing moved for a while", "feels": "slowed", "cause": "no sign of work",
                                      "change": "show that it computes", "size": "small", "rule": "none", "helped": "nobody presses twice", "gives_up": False}],
                     "broken": [{"moment": "the entry", "seen": "Escape did nothing", "expected": "the menu closes"}],
                     "keep": [{"moment": "the task", "seen": "undo", "why": "it takes back what I did"}]})


def last(message):
    """The turn for a message after the planned ones: words, and the report for its form."""
    return {"stop_reason": "end_turn", "content": [{"type": "text", "text": REPORT}]} if "one JSON object" in json.dumps(message) else []


def reply(turn, number, prefix=""):
    """A whole reply with an id of its own, and an id for each of its calls."""
    if isinstance(turn, dict):
        return {"id": f"msg_{number}"} | turn
    calls = [] if isinstance(turn, str) else turn
    return {"id": f"msg_{number}", "stop_reason": WHY[turn] if isinstance(turn, str) else "tool_use" if calls else "end_turn", "content": [
        {"type": "thinking", "thinking": "", "signature": "s" * 40}, {"type": "text", "text": "I look."},
        *({"type": "tool_use", "id": f"toolu_{number}_{at}", "name": prefix + name, "input": given} for at, (name, given) in enumerate(calls))]}


def stream(whole, model):
    """The events in which the API's stream brings a reply."""
    yield {"type": "message_start", "message": {"id": whole["id"], "model": model, "content": [], "stop_reason": None}}
    for index, block in enumerate(whole["content"]):
        parts = [{"type": kind, name: block[name]} for name, kind in (("text", "text_delta"), ("thinking", "thinking_delta"),
                                                                      ("signature", "signature_delta")) if block.get(name)]
        if block["type"] == "tool_use":
            given = json.dumps(block["input"])
            parts = [{"type": "input_json_delta", "partial_json": part} for part in (given[:5], given[5:])]
        empty = {name: type(block[name])() for name in ("text", "thinking", "signature", "input") if name in block}
        yield {"type": "content_block_start", "index": index, "content_block": block | empty}
        for part in parts:
            yield {"type": "content_block_delta", "index": index, "delta": part}
        yield {"type": "content_block_stop", "index": index}
    yield {"type": "message_delta", "delta": {"stop_reason": whole["stop_reason"]}, "usage": {"output_tokens": 5}}
    yield {"type": "message_stop"}


def client(flags):
    """Claude Code, as far as serve.py has to do with it. `turns.json` holds the `turns` after the greeting, the `era` of its MCP
    ("modern" or "legacy"), and changes to what it reports of itself in the trial (`init`) and after it (`late`). A turn may also be
    "gone": the client ends there. One that is `deaf` reads no answer to a call. What it is given stands in `given.jsonl` then."""
    plan = json.loads(Path("turns.json").read_text(encoding="utf-8"))
    config = json.loads(Path(flags[flags.index("--mcp-config") + 1]).read_text(encoding="utf-8"))["mcpServers"]["k2"]
    prompt, model = Path(flags[flags.index("--system-prompt-file") + 1]).read_text(encoding="utf-8"), flags[flags.index("--model") + 1]
    trial = "check a connection" in prompt
    server = subprocess.Popen([config["command"], *config["args"]], env=os.environ | config["env"], stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE)
    numbers = iter(range(1, 10**6))

    def report(**fields):
        print(json.dumps(fields), flush=True)

    def ask(method, **params):
        if plan["era"] == "modern":
            params["_meta"] = params.get("_meta", {}) | {"io.modelcontextprotocol/protocolVersion": "2026-07-28",
                                                         "io.modelcontextprotocol/clientCapabilities": {}}
        number = next(numbers)
        server.stdin.write(json.dumps({"jsonrpc": "2.0", "id": number, "method": method, "params": params}).encode() + b"\n")
        server.stdin.flush()
        if method == "tools/call" and plan["deaf"] and not trial:
            time.sleep(600)
        answer = json.loads(server.stdout.readline())
        assert answer["id"] == number
        return answer["result"]

    ask("server/discover") if plan["era"] == "modern" else ask("initialize", protocolVersion="2025-11-25", capabilities={})
    tools = ["mcp__k2__" + tool["name"] for tool in ask("tools/list")["tools"]]
    turns = iter([[["finish", {"statement": "ready"}]]] if trial else [[], *plan["turns"]])
    for line in sys.stdin:
        with open("given.jsonl", "a", encoding="utf-8") as given:
            given.write(json.dumps({"prompt": prompt, "message": json.loads(line)["message"]["content"]}) + "\n")
        report(**{"type": "system", "subtype": "init", "tools": tools, "mcp_servers": [{"name": "k2", "status": "connected"}],
                  "model": model, "apiKeySource": "none"} | plan["init"] | ({} if trial else plan["late"]))
        while True:
            turn = next(turns, None)
            turn = last(line) if turn is None else turn
            if turn == "gone":
                os._exit(3)
            whole = reply(turn, next(numbers), "mcp__k2__")
            for event in stream(whole, model):
                report(type="stream_event", event=event, parent_tool_use_id=None)
            for block in whole["content"]:
                report(type="assistant", message={"id": whole["id"], "model": model, "content": [block]})
            if whole["stop_reason"] != "tool_use":
                report(type="result", subtype="success", is_error=False, stop_reason=whole["stop_reason"])
                break
            for block in whole["content"]:
                if block["type"] == "tool_use":
                    answer = ask("tools/call", name=block["name"][8:], arguments=block["input"], _meta={"claudecode/toolUseId": block["id"]})
                    report(type="user", message={"role": "user", "content": [{"type": "tool_result", "content": answer["content"]}]})


if __name__ == "__main__":  # before the imports, which take their time
    client(sys.argv[1:])
    sys.exit()

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "renderer" / "shell" / "k2_reference"))

import driver  # noqa: E402
import facts  # noqa: E402
import spend  # noqa: E402
import window  # noqa: E402

READY = {"build": "b" * 64, "session": "session-5c1e", "epoch": 1, "sample": False, "services": ["engine", "journal"]}
SCREEN = {"width": 2560, "height": 1440, "hertz": 60, "dpi": 96}
CARD = "Card 1"
BUILT = "c600-kernel 0.0.0 sources-sha256:"  # as the compiler leaves it in every binary that holds the kernel, with the version of the workspace
LOG = "Godot Engine v4\nD3D12 12_0 - Forward+ - Using Device #0: Maker - {}\n"  # as the program's own log names its graphics card
FULL, JUMBLE = ({"contract_rev": None, "model_id": "58c8", "puzzle": "full"}, {"contract_rev": "A6", "model_id": "58c8", "puzzle": "jumbling"})


def frame(**fields):
    """A frame of a journal."""
    text = json.dumps(fields, sort_keys=True, separators=(",", ":")).encode()
    return struct.pack("<II", len(text), len(text) ^ 0xFFFFFFFF) + text + hashlib.sha256(text).digest()


@functools.lru_cache(maxsize=None)
def host():
    """The bytes of a host library, as far as it holds the kernel's sources and the tables of this checkout word for word."""
    kernel = facts.KERNEL / "src" / "lib.rs"
    return b"\0".join([BUILT.encode(), *(path.read_bytes() for path in facts.sources(kernel.read_text(encoding="utf-8")).values()),
                       *((facts.ROOT / place).read_bytes() for place in facts.TABLES.values())])


def product(program):
    """A program's folder with all files that a product build is known by."""
    build = program / "build"
    for path in (*facts.build_product.part_paths(build).values(), program / "game.exe"):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(path.name.encode())
    (build / facts.build_product.HOST_DLL).write_bytes(host())
    for puzzle, frames in (("jumble-off", ()), ("jumble-on", (frame(record="command_action", transaction={"crossing": {"identity": JUMBLE}, "post": "p"}),))):
        folder = build / facts.build_product.fixture_session(puzzle)
        folder.mkdir(parents=True, exist_ok=True)
        (folder / "journal").write_bytes(b"".join([frame(record="command_session", identity=FULL, session="s", start="0"), *frames]))


class Clock:
    """Time passes only while somebody sleeps."""

    def __init__(self):
        self.now, self.ticks = 0.0, 0

    def perf_counter_ns(self):
        """Each look at it is a little later, as in a real run."""
        self.ticks = max(self.ticks + 1_000, round(self.now * 1e9))
        return self.ticks

    def monotonic(self):
        return self.now

    def time(self):
        return 1_800_000_000 + self.now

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
        return fault() if callable(fault) else fault


@functools.lru_cache(maxsize=None)
def picture(text="", size=driver.SIZE):
    """A picture of the right size that shows this text: one pixel for a letter."""
    pixels = bytearray(4 * size[0] * size[1])
    pixels[0:4 * len(text):4] = text.encode("ascii")
    return window.png(bytes(pixels), *size)


def shown(png):
    """The text that such a picture shows."""
    row = zlib.decompressobj().decompress(png[png.index(b"IDAT") + 4:], 1 + 3 * driver.SIZE[0])
    return row[3::3].rstrip(b"\0").decode("ascii")


class Program(Faulty):
    """A program that is nothing but its session's journal: a key that is pressed is a turn, which it writes down and shows, and
    Alt+F4 closes it. "lost" as the answer of `do` is an input that never arrived and of which nobody knows.

    P puts up a preview, `slow` seconds later, and Enter commits the one that stands then, as a turn with its number, whether anybody has
    seen it or not. A picture shows it as "?" and its number. `silent` is a program that does not count its previews."""

    def __init__(self, world, clock, faults=None, **ready):
        self.journal, self.clock, self.faults, self.ready = world / "session" / "journal", clock, faults or {}, READY | ready
        self.running, self.code, self.down, self.done, self.sent, self.size = False, 0, [], [], [], driver.SIZE
        self.slow, self.silent, self.coming, self.committed = 0.05, False, [], 0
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
        self.running, self.code, self.coming, self.committed = True, 0, [], 0
        with open(self.journal.with_name("engine.log"), "ab") as file:  # a program writes files before it says that it is ready
            file.write(b"started\n")
        return self.ready if fault is None else fault

    def alive(self):
        if not self.running:
            raise driver.Exited(self.code)

    def previews(self):
        self.at("previews")
        if self.silent:
            raise driver.Stop("incomplete evidence", "the program does not say when it puts up a preview")
        return sum(at <= self.clock.monotonic() for at in self.coming)

    def standing(self):
        """The number of the preview that stands now, if one does."""
        return number if (number := self.previews()) > self.committed else None

    def see(self):
        fault = self.at("see")
        self.alive()
        self.clock.sleep(1)
        there = [f"?{self.standing()}"] if self.standing() else []
        return fault or picture(" ".join(self.turns() + there), self.size), {"answer": 0.1, "row": [], "previews": self.previews()}

    def went(self):
        sent, self.sent = self.sent, []
        return sent

    def do(self, action, until):
        self.alive()
        fault = self.at("do")
        if fault == driver.NOTHING or self.clock.monotonic() >= until:
            return driver.NOTHING
        self.sent += [[*event, self.clock.time() if fault != "lost" else None] for event in window.events(action)]
        if fault == "lost":
            return driver.PART
        self.done.append(action)
        if action["do"] == "hold":
            self.down.append(action["key"])
        elif action["do"] == "release":
            self.down.remove(action["key"])
        elif action["do"] == "press" and action["key"] == "F4":
            self.running = False
        elif action["do"] == "press" and action["key"] == "P":
            self.coming.append(self.clock.monotonic() + self.slow)
        elif action["do"] == "press" and action["key"] == "Enter":
            if number := self.standing():
                self.committed = number
                self.turn(f"P{number}")
        elif action["do"] == "press":
            self.turn("+".join([*action["with"], action["key"]]))
        return fault or driver.DONE

    def neutral(self):
        fault = self.at("neutral")
        self.sent += [["key", key, False, self.clock.time()] for key in self.down]
        self.down = []
        return fault or []

    def close(self):
        fault = self.at("close")
        self.running = False
        return fault or {"code": self.code, "ended": False}


class Windows(Faulty):
    """window.Api with one window of one program, which draws what the test puts into `pixels`, and another window beside it. COPY is the
    window of a practice copy: a second process of the program."""
    OURS, OTHER, COPY = 11, 22, 33

    def __init__(self, faults=None):
        self.faults, self.log, self.down, self.place, self.exit = faults or {}, [], set(), (0, 0), None
        self.focus, self.pixels, self.found, self.language = self.OTHER, [], [self.OURS], window.US
        self.pid, self.drawn, self.shows = 77, None, SCREEN | {"card": CARD}
        self.clicks = []  # what coming to the front takes each time, if Windows does not give it

    def poll(self):
        return self.exit

    def start(self, command, environment, folder):
        self.log.append(("start", command, environment, folder))
        self.at("start")
        return self

    def end_job(self):
        self.log.append("end job")
        self.exit = 1 if self.exit is None and self.at("end job") is None else self.exit

    def windows(self):
        return [one for one in self.found if one != self.OURS or self.exit is None]

    def screen(self, handle=None):
        self.at("screen")
        return self.shows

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
        return self.clicks.pop(0) if self.clicks else []

    def on_screen(self, handle, x, y):
        self.at("on screen")
        return x + 100, y + 50

    def pointer(self):
        return self.at("pointer") or self.place

    def under(self, x, y):
        return self.at("under") or (self.focus if self.focus in self.found else self.OURS)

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
        return self.at(f"is down {name}") or name in self.down

    def keyboard(self, handle):
        return self.language

    def draw(self, handle, width, height):
        self.at("draw")
        self.drawn = handle
        return self.pixels.pop(0) if len(self.pixels) > 1 else self.pixels[0]

    def ask_to_close(self, handle):
        self.log.append("ask to close")
        self.exit = 0 if self.at("ask to close") is None else None

    def empty_clipboard(self, own):
        self.log.append(("empty clipboard", own))
        return self.at("empty clipboard") is None


def tokens(asked, output):
    """What the API might count for a body: `output` for each earlier reply with its thinking, a picture by its size, and a token
    for three and a half letters of the rest."""
    said = [row for row in asked["messages"] if row["role"] == "user"]
    text = json.dumps(asked | {"messages": said}, ensure_ascii=False)
    pictures = [block["source"]["data"] for row in said for outer in row["content"] for block in (outer.get("content") or [outer])
                if block["type"] == "image"]
    seen = sum(spend.image_tokens(*spend.png_size(data)) for data in pictures)
    return 300 + output * (len(asked["messages"]) - len(said)) + seen + (len(text) - sum(map(len, pictures))) * 2 // 7


class Connection(Faulty):
    """The other end of the paid channel's connection, in place of http.client.HTTPSConnection. It answers POST /v1/messages with
    the next of `turns`; a fault of "messages" may be the status of a failure too. Its usage is that of a cache which keeps the
    whole prompt of the request before, except at the requests in `misses`."""
    numbers = itertools.count(1)  # no two replies have the same id

    def __init__(self, turns, faults=None, output=1_500, misses=()):
        self.turns, self.faults, self.output, self.misses = iter(turns), faults or {}, output, misses
        self.bodies, self.headers, self.kept, self.status, self.data, self.length = [], [], 0, 0, b"", 0
        self.sock, self.waits = self, []

    def __call__(self, host, timeout):
        assert host == "api.anthropic.com"
        self.settimeout(timeout)
        return self

    def settimeout(self, seconds):
        assert 0 < seconds <= 900
        self.waits.append(seconds)

    def connect(self):
        self.at("connect")

    def request(self, method, path, body, headers):
        asked = json.loads(body)
        assert (method, path) == ("POST", "/v1/messages")
        self.headers.append(headers)
        self.bodies.append(asked)
        fault = self.at("messages")
        self.status, self.data = fault if type(fault) is tuple else (fault, b"{}") if type(fault) is int else (
            200, fault or json.dumps(self.reply(asked)).encode())
        self.length = len(self.data)

    def reply(self, asked):
        now, number = tokens(asked, self.output), next(self.numbers)
        read = 0 if len(self.bodies) in self.misses or self.kept > now else self.kept  # a shorter one is another conversation
        used = {"input_tokens": 0, "cache_creation_input_tokens": now - read, "cache_read_input_tokens": read, "output_tokens": self.output,
                "cache_creation": {"ephemeral_5m_input_tokens": now - read, "ephemeral_1h_input_tokens": 0}}
        self.kept = now
        turn = next(self.turns, None)
        return reply(last(asked["messages"][-1]) if turn is None else turn, number) | {"type": "message", "role": "assistant", "model": asked["model"], "usage": used}

    def getresponse(self):
        self.at("answer")
        return self

    def isclosed(self):
        return not self.data

    def read1(self, most):
        self.at("read")
        size = max(1, len(self.data) // 2)
        part, self.data = self.data[:size], self.data[size:]
        self.length -= len(part)
        return part

    def close(self):
        pass
