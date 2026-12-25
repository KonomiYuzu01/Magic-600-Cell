"""The driver of K2's solver-agent runs: it plays one unit, one task once with a fresh solver (packet.md, sections 2 to 6).

`play` holds the loop. What it needs from outside comes in as small interfaces, and this file opens no window, network or process:

- `window.open()` starts the program on the unit's own session folder, the first time and after each exit, and answers its
  identity. `window.read()` answers the raw dump (screen.py) once the frame has settled. `window.do(action)` does one action of
  tools.json, with the pane's inner name, and answers one of OUTCOMES. `window.close()` ends the program. Each may raise `Exited`
  when the process has ended, `TimeoutError` when the program does not answer, and `Stop` with a reason of REASONS.
- `journal(seen)` reads the durable journal: {"head": {"digest", "revision"}, "rows": the records after the first `seen`}, with
  receipts, frame rows and transactions among them.
- `channel(messages)` answers (reply, booked) as `spend.send` does. An OSError means that no reply came.
- `log(row)` appends one row and answers its digest (`Log`). `clock` has `monotonic` and `sleep`, as the module `time` has.

A paid channel puts `messages` and TOOLS into a body and calls `spend.send`, and nothing else. A subscription channel fits too:
another program owns that conversation and calls the two tools on a small local server. The server's handler turns each call into
a reply with one `tool_use` block, puts it into a queue and waits. `channel` gives the waiting handler the user messages that it
has not passed on yet, as the tool's answer, and takes the next reply from the queue. A turn that ended without a call is a reply
with `end_turn`, and the reminder is the next user message. Such a channel books {"usd": 0, "stop": None}.

Standard library only.
"""
from __future__ import annotations

import hashlib
import json
import os
import re
import sys
import time
import unicodedata
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent)]

import check  # noqa: E402
import screen  # noqa: E402
import solve_test  # noqa: E402
import spend  # noqa: E402

TOOLS = json.loads((HERE / "tools.json").read_text(encoding="utf-8"))
SCHEMAS = {tool["name"]: tool["input_schema"] for tool in TOOLS}
MESSAGES = (HERE / "solver_prompt.md").read_text(encoding="utf-8")
ACTIONS = 8  # in one decision
TEXT = 1_000  # characters in one `type`
LOST = 3  # requests in a row without a reply that a unit survives
PACE = 30  # seconds before the request after a lost one, and as many more for each further one
# What the window answers for an action.
DONE, HIDDEN, DOUBLE = OUTCOMES = "done", "not on the screen", "more than once in its pane"

# How a unit can end: its class (packet.md, section 7) and whether the whole run stops with it (section 6). The class of a unit
# that did not finish is a first one, until somebody has looked at it.
REASONS = {
    "finish": ("finished", False),
    "decisions used up": ("solver", False), "actions used up": ("solver", False), "minutes used up": ("solver", False),
    "two replies without a call": ("solver", False), "the solver closed the program": ("solver", False),
    "crash": ("product", False), "no answer from the program": ("product", False), "unclear commit": ("product", False),
    "refusal by the model": ("infrastructure", False), "no reply": ("infrastructure", False),
    "unusable reply": ("infrastructure", False), "stopped by the ledger": ("infrastructure", False),
    "unknown key": ("infrastructure", False), "lost focus": ("infrastructure", False), "wrong size": ("infrastructure", False),
    "missing service": ("infrastructure", False), "lost isolation": ("infrastructure", False),
    "boundary breach": ("infrastructure", True), "sample data": ("infrastructure", True), "wrong identity": ("infrastructure", True),
    "damaged evidence": ("infrastructure", True), "budget refused": ("infrastructure", True),
    "leaked private data": ("driver", True), "driver error": ("driver", False), "fixture": ("fixture", False),
}

TABLE = check.Table()
COMMANDS = re.compile(r"(?<![\w.])(?:%s)(?!\w|\.\w)" % "|".join(
    sorted(map(re.escape, TABLE.rows.keys() | TABLE.drafts), key=len, reverse=True)))
PATH = re.compile(solve_test.ROOTED.pattern + r"|\.\.[\\/]|~[\\/]|\bfile:")
DIGEST = re.compile(r"(?<![0-9a-zA-Z])[0-9a-f]{64}(?![0-9a-zA-Z])")


class Stop(Exception):
    """Ends the unit for one of REASONS. The note is for the log and never for the solver."""

    def __init__(self, reason: str, note: str = "") -> None:
        super().__init__(reason, note)
        self.reason, self.note = reason, note
        self.kind, self.stops_run = REASONS[reason]


class Exited(Exception):
    """The program's process has ended with this exit code."""

    def __init__(self, code: int) -> None:
        super().__init__(code)
        self.code = code


# ---- the log -----------------------------------------------------------------------------------------------------------

class Log:
    """A unit's log: a new file that is only appended to. Each line holds the digest of the line before in `before`."""

    def __init__(self, path: Path) -> None:
        self.path, self.size, self.before = path, 0, ""
        path.touch(exist_ok=False)

    def __call__(self, row: dict) -> str:
        line = (json.dumps({"before": self.before, **row}, ensure_ascii=False) + "\n").encode("utf-8")
        try:
            if self.path.stat().st_size != self.size:
                raise Stop("damaged evidence", "somebody else wrote to the log")
            with open(self.path, "ab") as file:
                file.write(line)
                file.flush()
                os.fsync(file.fileno())
        except OSError as error:
            raise Stop("damaged evidence", repr(error)) from None
        self.size, self.before = self.size + len(line), hashlib.sha256(line).hexdigest()
        return self.before


def read_log(path: Path) -> list[dict]:
    """The rows of a log, or `Stop` when a line was changed, taken out or cut off."""
    rows, before = [], ""
    try:
        for line in path.read_bytes().splitlines(keepends=True):
            rows.append(json.loads(line))
            if rows[-1]["before"] != before or not line.endswith(b"\n"):
                raise ValueError(f"line {len(rows)} does not follow the one before")
            before = hashlib.sha256(line).hexdigest()
    except (ValueError, KeyError, TypeError) as error:
        raise Stop("damaged evidence", str(error)) from None
    return rows


# ---- what the solver asks for ------------------------------------------------------------------------------------------

TYPES = {"object": dict, "array": list, "string": str, "integer": int, "number": (int, float)}


def misfit(value: object, schema: dict, defs: dict, at: str) -> str | None:
    """Where `value` first leaves a schema of tools.json, or None. The API holds a strict tool to its schema; another channel may
    not. In these schemas every field is required, and `do` says which of the actions one is."""
    if "$ref" in schema:
        schema = defs[schema["$ref"].rsplit("/", 1)[1]]
    if "anyOf" in schema:
        word = value.get("do") if isinstance(value, dict) else None
        schema = next((one for one in schema["anyOf"] if word in one["properties"]["do"]["enum"]), None)
        if schema is None:
            return f"{at} is none of the actions"
    if not isinstance(value, TYPES[schema["type"]]) or isinstance(value, bool):
        return f"{at} is no {schema['type']}"
    if "enum" in schema and value not in schema["enum"]:
        return f"{at} is not one of its words"
    parts = []
    if isinstance(value, dict):
        if set(value) != set(schema["properties"]):
            return f"{at} has other fields than {', '.join(schema['properties'])}"
        parts = [(value[name], one, f"{at}.{name}") for name, one in schema["properties"].items()]
    elif isinstance(value, list):
        parts = [(one, schema["items"], f"{at}[{number}]") for number, one in enumerate(value)]
    return next((found for part in parts if (found := misfit(part[0], part[1], defs, part[2]))), None)


def wrong(action: dict, held: list[str], shown: set[str]) -> str | None:
    """Why this action is not allowed, or None. `held` is kept up to date with the keys that are down after it."""
    key, text = action.get("key"), action.get("text", "")
    down = {*held, *action.get("with", ()), key}
    if {"Alt", "Tab"} <= down or "Escape" in down and down & {"Alt", "Ctrl"}:
        return "leaves the program"
    if action["do"] == "hold":
        if key in held:
            return "holds a key that is down already"
        held.append(key)
    if action["do"] == "release":
        if key not in held:
            return "releases a key that is not held"
        held.remove(key)
    if action["do"] == "type" and not 0 < len(text) <= TEXT:
        return f"types no text, or more than {TEXT} characters"
    if action["do"] == "type" and any(unicodedata.category(one) in ("Cc", "Cf", "Cs", "Co", "Cn", "Zl", "Zp") for one in text):
        return "types a control character"
    if PATH.search(text):
        return "gives a path"
    if set(COMMANDS.findall(text)) - shown:
        return "gives an inner name that the window has not shown"
    if not all(0 <= action[name] <= 1 for name in ("x", "y", "to_x", "to_y") if name in action):
        return "points outside its pane"
    if not 1 <= abs(action.get("by", 1)) <= 10 or not 1 <= action.get("ms", 1) <= 60_000:
        return "has a number outside its bounds"
    return None


def refusal(actions: list[dict], left: int, shown: set[str]) -> str | None:
    """Why nothing of this list is done, or None. `shown` holds the command ids that the window has shown in this unit."""
    if not 1 <= len(actions) <= ACTIONS:
        return f"a list has one to {ACTIONS} actions"
    if len(actions) > left:
        return "the list has more actions than are left"
    held: list[str] = []
    for number, action in enumerate(actions, 1):
        why = wrong(action, held, shown)
        if why:
            return f"action {number} {why}"
    return "a held key is not released in the list" if held else None


def opening(task: dict, cards: str, manifest: dict) -> str:
    """The prompt with its three places filled. The names of the start state stand on lines of their own under the brief."""
    view, named = check.solver_view(task), manifest["named"]
    if set(named) != set(view.get("named", {})):
        raise Stop("fixture", "the start state does not name what the task names")
    brief = view["brief"] + "".join(["\n", *(f"{name}: {named[name]}\n" for name in view["named"])] if named else [])
    places = {"{brief}": brief, "{cards of your level}": cards, "{n}": str(manifest["history"])}
    return re.sub("|".join(map(re.escape, places)), lambda place: places[place[0]], check.marked(MESSAGES, "prompt"))


def text(value: str) -> dict:
    return {"type": "text", "text": value}


# ---- one unit ----------------------------------------------------------------------------------------------------------

class Unit:
    """One unit while it is played. Every method either comes back or ends the unit with `Stop`."""

    def __init__(self, name, task, cards, manifest, window, channel, journal, log, clock) -> None:
        self.name, self.task, self.cards, self.manifest = name, task, cards, manifest
        self.window, self.channel, self.journal, self.log, self.clock = window, channel, journal, log, clock
        self.began = clock.monotonic()
        self.deadline = float("inf")
        self.used = {"decisions": 0, "actions": 0}
        self.refused = 0  # lists and actions that the solver may not have
        self.silent = 0  # replies without a call in a row
        self.usd = 0.0
        self.messages: list[str] = []  # each as the JSON text that it was first sent as
        self.rows: list | None = None  # the screen that the solver has seen last
        self.shown: set[str] = set()  # the command ids that the window has shown
        self.head: dict | None = None  # the journal's
        self.records = 0

    def note(self, kind: str, **fields) -> str:
        return self.log({"kind": kind, "at": round(self.clock.monotonic() - self.began, 3), **fields})

    def run(self) -> None:
        canonical = json.dumps(self.manifest, sort_keys=True, separators=(",", ":")).encode("utf-8")
        self.note("unit", unit=self.name, task=self.task["id"], manifest=self.manifest,
                  manifest_digest=hashlib.sha256(canonical).hexdigest(), tools=TOOLS)
        prompt = opening(self.task, self.cards, self.manifest)
        self.guard(prompt)
        self.open()
        self.deadline = self.clock.monotonic() + 60 * self.task["limits"]["minutes"]
        self.read_journal()
        self.say(text(prompt), text(self.observation([])))
        while True:
            self.turn()

    # -- the window and the journal --

    def open(self) -> None:
        identity = self.window.open()
        self.note("open", identity=identity)
        if identity != self.manifest["identity"]:
            raise Stop("wrong identity")
        self.rows = None

    def read(self) -> dict:
        raw = self.window.read()
        why = screen.problem(raw, self.manifest["size"])
        if why:
            raise Stop(why)
        return raw

    def read_journal(self) -> dict:
        found = self.journal(self.records)
        if found["rows"] or found["head"] != self.head:
            self.note("journal", head=found["head"], rows=found["rows"])
        self.records, self.head = self.records + len(found["rows"]), found["head"]
        return self.head

    def one(self, action: dict) -> str:
        """Does one action once, and answers what became of it."""
        if "pane" in action:
            inner = screen.group(self.read(), action["pane"], action.get("text"))
            if inner is None:
                return HIDDEN
            action = action | {"pane": inner}
        before = self.head
        try:
            outcome = self.window.do(action)
        except TimeoutError:
            return self.unclear(before)
        if outcome not in OUTCOMES:
            raise ValueError(f"the window answered {outcome!r}")
        self.read_journal()
        return outcome

    def unclear(self, before: dict | None) -> str:
        """After a time-out: the journal says whether the action took effect, and the screen has to say the same. The action
        itself is never sent again."""
        try:
            head, bound = self.read_journal(), self.read().get("bound")
        except TimeoutError:
            raise Stop("unclear commit", "the journal or the screen does not answer") from None
        if bound != head:
            raise Stop("unclear commit", f"the journal is at {head}, the screen at {bound}")
        return "no answer in time, and the puzzle's state is " + ("the same" if head == before else "a new one")

    def act(self, actions: list[dict], outcomes: list[str]) -> None:
        """Does the actions in order, up to the first that is not done, and then lets go of the keys that are still held."""
        held = []
        for action in actions:
            self.in_time()
            self.used["actions"] += 1
            self.note("action", action=action)
            outcome = self.one(action)
            self.note("outcome", outcome=outcome)
            outcomes.append(outcome)
            if action["do"] == "hold":
                held.append(action["key"])
            if action["do"] == "release":  # also after a time-out: it is not sent again
                held.remove(action["key"])
            if outcome != DONE:
                self.refused += outcome == HIDDEN
                break
        for key in held:
            self.note("release", key=key, outcome=self.one({"do": "release", "key": key}))

    def come_back(self, gone: Exited) -> None:
        """Opens the program again after a clean exit, if the brief asks the solver to close it."""
        self.note("exit", code=gone.code)
        if gone.code:
            raise Stop("crash", f"exit code {gone.code}")
        if "close the program" not in self.task["brief"]:
            raise Stop("the solver closed the program")
        self.open()
        self.read_journal()

    # -- the conversation --

    def left(self) -> dict:
        limits = self.task["limits"]
        return {name: limits[name] - used for name, used in self.used.items()} \
            | {"minutes": max(0, int(self.deadline - self.clock.monotonic()) // 60)}

    def in_time(self) -> None:
        if self.clock.monotonic() >= self.deadline:
            raise Stop("minutes used up")

    def observation(self, outcomes: list[str]) -> str:
        rows = screen.rows(self.read())
        self.shown.update(found for row in rows for found in COMMANDS.findall(row[1]))
        self.guard(*(row[1] for row in rows))
        seen, self.rows = self.rows, rows
        return screen.dumps({"outcomes": outcomes, "left": self.left(), **screen.observation(seen, rows)})

    @staticmethod
    def guard(*texts: str) -> None:
        """The last look at what goes out. A folder of this machine or a whole digest never does, not even from the screen."""
        if any(solve_test.ROOTED.search(one) or DIGEST.search(one) for one in texts):
            raise Stop("leaked private data", "a text for the solver holds a path or a digest")

    def say(self, *blocks: dict) -> None:
        message = {"role": "user", "content": list(blocks)}
        self.note("said", message=message)
        self.messages.append(screen.dumps(message))

    def answer(self, calls: list[dict], value: str, bad: bool) -> None:
        """Each call gets an answer, because the API takes no conversation in which one has none."""
        self.say(*({"type": "tool_result", "tool_use_id": call["id"], "content": value, "is_error": bad} for call in calls))

    def ask(self) -> tuple[dict, dict]:
        """The next reply. A request without one is followed by a new one with the same messages, later."""
        for lost in range(1, LOST + 2):
            self.in_time()
            try:
                reply, booked = self.channel([json.loads(message) for message in self.messages])
            except spend.Refused as error:
                raise Stop("budget refused", str(error)) from None
            except OSError as error:
                self.note("no reply", error=repr(error))
                if lost <= LOST:
                    self.clock.sleep(PACE * lost)
                continue
            self.note("reply", reply=reply, booked=booked)
            self.used["decisions"] += 1
            self.usd += booked["usd"]
            return reply, booked
        raise Stop("no reply", f"{LOST + 1} requests in a row")

    def turn(self) -> None:
        """One decision."""
        for name, left in self.left().items():
            if name in self.used and left <= 0:
                raise Stop(f"{name} used up")
        reply, booked = self.ask()
        self.in_time()
        why, content = reply["stop_reason"], reply["content"]
        calls = [block for block in content if block["type"] == "tool_use"]
        self.silent = self.silent + 1 if why == "end_turn" and not calls else 0
        if why == "refusal":
            raise Stop("refusal by the model")
        bad = self.unfit(calls) if why == "tool_use" and calls else None
        if why == "tool_use" and calls and not bad and calls[0]["name"] == "finish":
            raise Stop("finish", calls[0]["input"]["statement"])
        if booked["stop"]:
            raise Stop("stopped by the ledger", booked["stop"])
        if why == "schema_enforcement_failed":  # thrown away: the next turn sends the same messages as a new request
            return
        if why in ("max_tokens", "model_context_window_exceeded"):  # not kept: its last block may be half a block
            return self.say(text(self.nothing_done("your reply was cut off")))
        if why not in ("tool_use", "end_turn") or (why == "tool_use") != bool(calls):
            raise Stop("unusable reply", f"{why} with {len(calls)} calls")
        if content:
            self.messages.append(screen.dumps({"role": "assistant", "content": content}))
        if self.silent == 2:
            raise Stop("two replies without a call")
        if not calls:
            return self.say(text(check.marked(MESSAGES, "reminder")))
        if bad:
            self.refused += 1
            return self.answer(calls, self.nothing_done(bad), True)
        outcomes: list[str] = []
        try:
            self.act(calls[0]["input"]["actions"], outcomes)
            seen = self.observation(outcomes)
        except Exited as gone:
            self.come_back(gone)
            seen = self.observation([*outcomes, "the program closed and is open again"])
        self.answer(calls, seen, False)

    def unfit(self, calls: list[dict]) -> str | None:
        """Why nothing of the reply's calls is done, or None."""
        if len(calls) > 1:
            return "a reply has one call"
        name, given = calls[0]["name"], calls[0]["input"]
        if name not in SCHEMAS:
            return "there is no such tool"
        return misfit(given, SCHEMAS[name], SCHEMAS[name].get("$defs", {}), "the input") or (
            refusal(given["actions"], self.left()["actions"], self.shown) if name == "act" else None)

    def nothing_done(self, why: str) -> str:
        return screen.dumps({"refused": f"{why}; nothing was done", "left": self.left()})


def play(name: str, task: dict, cards: str, manifest: dict, window, channel, journal, log, clock=time) -> dict:
    """Plays the unit `name` (`<run>/<task>/<number>`) and answers how it ended: one class and one reason. `cards` is the text of
    cards.py. `manifest` is the start state's: `identity`, `size` of the window, `named` (a text for each name of the task),
    `history` (the count of prepared actions), and whatever else the log should hold."""
    unit = Unit(name, task, cards, manifest, window, channel, journal, log, clock)
    try:
        unit.run()
    except Stop as stop:
        end = stop
    except Exited as gone:
        end = Stop("crash", f"exit code {gone.code}")
    except TimeoutError as error:
        end = Stop("no answer from the program", repr(error))
    except Exception as error:
        end = Stop("driver error", repr(error))
    try:
        window.close()
    except Exception as error:
        end.note += f" (and the program did not close: {error!r})"
    try:
        return ended(unit, end)
    except Stop as late:  # the log itself is damaged, and so the unit has no other end
        return ended(unit, late, log=False)


def ended(unit: Unit, end: Stop, log: bool = True) -> dict:
    result = {"unit": unit.name, "class": end.kind, "reason": end.reason, "stops_run": end.stops_run, "note": end.note,
              "used": unit.used, "refused": unit.refused, "usd": round(unit.usd, 9)}
    return result | {"log": unit.note("end", **result) if log else None}
