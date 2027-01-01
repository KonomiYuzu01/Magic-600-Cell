"""One unit of K2's runs: a task that a solver plays once, through pictures of the program's window, with keyboard and pointer
(packet.md, sections 2 to 6). Before it comes the entry, a unit of its own without a task, on a copy of the same session.

`Unit` is the one port of both channels: paid.py and serve.py hand it a model's whole replies, and it answers what the solver is
told next. It counts, keeps the limits, writes down each step before and after it happens (record.py) and says at the end why the
unit ended. It reads no text and no control of the program, and it filters nothing. What no solver may see is kept away by the
place in which the program runs (surroundings.py), and `search` looks for private texts there before every picture.

Nothing is done twice here. A call is known by its id and served once. An input of which nobody knows whether it arrived ends its
list, and the solver looks at the next picture and decides. That holds for a driver that died as well: its unit gets the end
"driver died" at the next start.

The actions of a reply end where the program puts up a preview. What comes after it is not done, not kept and not repeated, and the answer
says so; nor is anything done as long as a preview stands that came up after the solver's last picture. So a preview and its commit are
always two decisions, with a picture between them. Each decision names the picture that the solver had been given last.

Only a `long` unit goes on then, or after a pause between two decisions, if its evidence is whole: on the same session, in a new
conversation that gets the prompt, a picture and the solver's own last note. All that the next driver needs stands in the evidence.

`window` is window.Window, or a fake in the tests. Its methods may raise `Stop`, and `Exited` when the program has ended:

    open() -> dict       starts the program on the unit's session, and answers what the program says of itself (READY); a window with
                         `_opening_hook` calls what it is given right before the start
    see() -> bytes, dict the inside of the window at rest, as an RGB PNG of SIZE, or of ROWED if a row of small pictures stands under
                         it; in seconds after the last input its first `answer` and the moments of the `row`; and in `previews` how
                         many previews the program had put up before the large picture was taken; `copy` only if it is a practice copy's
    previews() -> int    how many previews the program has put up since it started
    do(action, until)    does one action of tools.json, and nothing after the moment `until`: DONE, NOTHING or, if nobody knows,
                         PART; it raises `Exited` only as long as it has sent nothing
    neutral() -> list    lets go of all keys and buttons, and names those that are down all the same
    went() -> list       the events that went in since the last time that somebody asked
    close() -> dict      closes the program: its exit `code`, and whether it had to be `ended`

Standard library only.
"""
from __future__ import annotations

import json
import math
import re
import struct
import sys
import time
import traceback
import unicodedata
from pathlib import Path
from typing import Callable

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import check  # noqa: E402
import feel  # noqa: E402
import record  # noqa: E402
import spend  # noqa: E402

SIZE, ROWED = (1280, 720), (1280, 900)
WITHIN = {"x": SIZE[0], "to_x": SIZE[0], "y": SIZE[1], "to_y": SIZE[1]}
TOOLS = {tool["name"]: tool for tool in check.load(HERE / "tools.json")}
MESSAGES = (HERE / "solver_prompt.md").read_text(encoding="utf-8")
ACTIONS, TEXT, NOTE = 8, 1_000, 8_000  # actions in a list, characters in one text, characters in a note
# A long unit takes a new conversation after so many decisions, and says so for the last ones. A decision with its picture weighs up to
# 2,000 tokens (1,800 in run 1). The client shortened run 1's conversations by itself, at some 360,000 tokens, after 177 to 203 decisions. This is
# before that, so what the solver knows of its work is its own note and not the client's.
TALK, NEAR = 160, 10
# Over the API each decision pays for all that was said before it. With the numbers of run 1 a decision costs USD 0.05 in a conversation of 80 and
# 0.07 in one of 250, and each new one costs its entry of about 0.5.
PAID_TALK = 80
PAID = "paid"  # the way over the API; the other one is the unit's own, "subscription"
SETTLE = 0.25  # seconds between two actions of a list: what the first one brings needs a moment to come up
# Where the unit has a private record, the next action also waits for the result of the last commit to stand on the screen: the judge asks for
# that of each. In the first run it took 0.8 seconds at most after commits of 1.8, and the program said within 0.2 that a result would come.
RESULT, SOON, GLANCE = 10, 0.25, 0.05
# What the solver is told if the rest of a list stayed undone. It does not say what came up: that is the window's to say.
UNSEEN = "What is not done was left out, because the program has put something up that you have not seen yet."
OPENS = {"opening", "opened"}  # the rows of a launch: after either of them the files may be the program's own work
DONE, NOTHING, PART = "done", "not done", "perhaps done, perhaps only in part"
LISTED = "in the program's list"
UNPROVEN = "the private record is lost"
# What the program says of itself once it takes input. A unit's start says what it has to be.
READY = {"build": str, "session": str, "epoch": int, "sample": bool, "services": list}
# What a block of a reply has to hold, whichever channel brings it.
BLOCKS = {"text": {"text": str}, "thinking": {"thinking": str, "signature": str}, "redacted_thinking": {"data": str},
          "tool_use": {"id": str, "name": str, "input": dict}}
FULL = ("signature", "data", "id", "name")  # these are never empty
CUT = ("max_tokens", "model_context_window_exceeded")
# The entry has limits of its own, the same for every level.
ENTRY = {"brief": "", "limits": {"decisions": 12, "actions": 80, "minutes": 10}}
# Seconds: for the channel to get ready, for the answer to a question, and the longest action, which a killed driver may have begun.
PREPARE, ASK, ACTION = 600, 300, 60

# How a unit can end: its class (packet.md, section 7) and whether the whole run stops with it (section 6). The class of a unit
# that did not finish is a first one, until somebody has looked at it.
REASONS = {
    "finish": ("finished", False), "paused": ("paused", False),
    "decisions used up": ("solver", False), "actions used up": ("solver", False), "minutes used up": ("solver", False),
    "two replies without a call": ("solver", False), "the solver closed the program": ("solver", False),
    "closed over unsaved text": ("solver", False),
    "crash": ("product", False), "no answer from the program": ("product", False),
    "refusal by the model": ("infrastructure", False), "no reply": ("infrastructure", False),
    "unusable reply": ("infrastructure", False), "unit stopped by the ledger": ("infrastructure", False),
    "unit cap reached": ("infrastructure", False), "lost focus": ("infrastructure", False),
    "wrong keyboard": ("infrastructure", False), "wrong size": ("infrastructure", False),
    "missing service": ("infrastructure", False), "incomplete evidence": ("infrastructure", False),
    "private text in reach": ("infrastructure", True), "sample data": ("infrastructure", True),
    "wrong identity": ("infrastructure", True), "damaged evidence": ("infrastructure", True),
    "budget refused": ("infrastructure", True), "run stopped by the ledger": ("infrastructure", True),
    "channel failure": ("infrastructure", True), "keys still down": ("infrastructure", True),
    "program still runs": ("infrastructure", True), "interrupted": ("infrastructure", True),
    "driver error": ("driver", False), "driver died": ("driver", True), "fixture": ("fixture", False),
}
# The one rule for a long unit, which plays for up to 100 hours: these four alone end it. Whatever its surroundings do (the client, the network, the
# disk, the clock, a machine that sleeps, the program, a driver that is killed) is a pause, and the next start goes on. Beside these a private
# record that contradicts itself ends it, as "incomplete evidence" (`Unit.became`).
ENDS = {
    "the solver's own end": ("finish", "two replies without a call"),
    "a used-up limit": ("decisions used up", "actions used up", "minutes used up"),
    "evidence that contradicts itself": ("damaged evidence",),
    "another program or start state": ("wrong identity", "sample data")}
OVER = {reason for reasons in ENDS.values() for reason in reasons}
LASTING = {"damaged evidence", "wrong identity", "sample data"}  # those of them that an entry hands on to its unit
PROGRAM = ("crash", "no answer from the program")
# A pause costs none of the limits, so nothing else bounds how often a unit is started and does nothing. After so many starts in a row without a
# new decision a person is told, and it can still go on. What passes is gone by the second or third start, and a used-up quota takes one start
# that meets it and one after its reset; five are more than either, and cost five short entries at most.
STARTS = 5
STOOD = 60  # seconds between two looks at the clock that nobody asked for: the driver looks several times in a second while it waits
# The program's exit code where its window closed over a draft word, a record's words or a recording that nobody had finished
# (SessionLifecycle.UnsavedExit). It is no fault of the program, and where the driver closed the window it is nobody's.
UNSAVED_EXIT, UNSAVED = 4, "closed over unsaved text"
AT_END = "at the end: "  # how the note of what the driver met as it closed the program begins


class Stop(Exception):
    """Ends the unit for one of REASONS. The note is for the evidence and never for the solver."""

    def __init__(self, reason: str, note: str = "") -> None:
        super().__init__(reason, note)
        self.reason, self.note = reason, note
        self.kind, self.stops_run = REASONS[reason]
        self.quota = None  # the window of the quota that is used up, if that is why (`serve.window`)

    @property
    def passing(self) -> bool:
        """Whether this is a pause for a unit that goes on: it is no end, and no fault of the unit's file."""
        return self.reason not in OVER and self.kind != "fixture"


class Ended(Stop):
    """The unit has its end already, and no start changes that."""
    passing = False


class Exited(Exception):
    """The program's process has ended with this exit code."""

    def __init__(self, code: int) -> None:
        super().__init__(code)
        self.code = code


def fault(error: BaseException) -> str:
    """What is written down of a failure: our own words, or the name of the exception and the last places that it came through. What
    another exception says itself may hold anything, so that is told to nobody (`spend.why`)."""
    if isinstance(error, Stop):
        return f"{error.reason}: {error.note}"
    if isinstance(error, (record.Damaged, record.Broken, spend.Failure)):
        return str(error)
    places = [f"{Path(frame.f_code.co_filename).name}:{line}" for frame, line in traceback.walk_tb(error.__traceback__)]
    return " < ".join([spend.why(error), *places[:-4:-1]])


class Steady:
    """The clock of a long unit. Time in which the driver itself stood still is taken out: the machine slept, or a call to the system hung. That is
    more than STOOD seconds from one look at the clock to the next, beyond what a sleep was asked for. `stood` is how much it was."""

    def __init__(self, clock) -> None:
        self.clock, self.last, self.stood = clock, clock.monotonic(), 0.0

    def monotonic(self, asked: float = 0.0) -> float:
        now = self.clock.monotonic()
        lost, self.last = now - self.last - asked, now
        self.stood += lost if lost > STOOD else 0.0
        return now - self.stood

    def sleep(self, seconds: float) -> None:
        self.monotonic()
        self.clock.sleep(seconds)
        self.monotonic(seconds)

    def __getattr__(self, name: str):
        return getattr(self.clock, name)


# ---- what the solver asks for ------------------------------------------------------------------------------------------

TYPES = {"object": dict, "array": list, "string": str, "integer": int}


def misfit(value: object, schema: dict, defs: dict, at: str) -> str | None:
    """Where `value` first leaves a schema of tools.json, or None. The API holds a strict tool to its schema; the other channel
    does not. In these schemas every field is required, and `do` says which of the actions one is."""
    if "$ref" in schema:
        schema = defs[schema["$ref"].rsplit("/", 1)[1]]
    if "anyOf" in schema:
        word = value.get("do") if isinstance(value, dict) else None
        schema = next((one for one in schema["anyOf"] if word in one["properties"]["do"]["enum"]), None)
        if schema is None:
            return f"{at} is none of the actions"
    if type(value) is not TYPES[schema["type"]]:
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


def wrong(action: dict, held: list[str]) -> str | None:
    """Why this action is not allowed on any picture, or None. `held` is kept up to date with the keys that are down after it."""
    key, text, others = action.get("key"), action.get("text", ""), [*held, *action.get("with", ())]
    down = {key, *others}
    if "Alt" in down and down & {"Tab", "Escape", "Space"} or {"Ctrl", "Escape"} <= down:
        return "leaves the program"
    if action["do"] == "release":
        if key not in held:
            return "releases a key that is not held"
        held.remove(key)
    elif len(down) != 1 + len(others):
        return "gives a key twice, or one that is down already"
    if action["do"] == "hold":
        held.append(key)
    if action["do"] == "type" and (held or not 0 < len(text) <= TEXT):
        return f"types no text, more than {TEXT} characters, or while a key is held"
    if any(unicodedata.category(one) in ("Cc", "Cf", "Cs", "Co", "Cn", "Zl", "Zp") for one in text):
        return "types a control character"
    if not all(0 <= action[name] < size for name, size in WITHIN.items() if name in action):
        return "has a place outside the picture"
    if not 1 <= abs(action.get("by", 1)) <= 10 or not 1 <= action.get("ms", 1) <= 60_000:
        return "has a number outside its bounds"
    return None


def refusal(actions: list[dict], left: int) -> str | None:
    """Why nothing of this list is done, or None."""
    if not 1 <= len(actions) <= ACTIONS:
        return f"a list has one to {ACTIONS} actions"
    if len(actions) > left:
        return "the list has more actions than are left"
    held: list[str] = []
    for number, action in enumerate(actions, 1):
        why = wrong(action, held)
        if why:
            return f"action {number} {why}"
    return f"{held[0]} is held and never released" if held else None


def calls(reply: dict) -> list[dict]:
    """The calls of a whole reply, in order: every block has its fields, every call an id of its own, and the stop reason fits."""
    why, content = reply.get("stop_reason"), reply.get("content")
    blocks = content if isinstance(content, list) and all(isinstance(block, dict) for block in content) else [{}]
    shapes = [BLOCKS.get(str(block.get("type"))) for block in blocks]
    found = [block for block in blocks if block.get("type") == "tool_use"]
    if not all(shapes) or any(type(block.get(name)) is not kind or name in FULL and not block[name]
                              for block, shape in zip(blocks, shapes) for name, kind in shape.items()) \
            or len({one["id"] for one in found}) != len(found) or why not in ("tool_use", "end_turn") or (why == "tool_use") != bool(found):
        raise Stop("unusable reply", "the blocks, call ids and stop reason do not fit")
    return found


def tools(long: bool) -> list[dict]:
    return [tool for tool in TOOLS.values() if long or tool["name"] != "note"]


def opening(task: dict, cards: str, start: dict, long: bool = False) -> str:
    """The prompt with its three places filled. The names of the start state stand on lines of their own under the brief. Without a
    brief it is the entry's, which tells the level's cards alone. In a `formal` run a last line says what does not count there.
    A short task that speaks of a practice copy has one prepared; the solver of a long unit opens its own."""
    if not task["brief"]:
        return check.marked(MESSAGES, "entry").replace("{cards of your level}", cards or "No prior lessons")
    named, wanted, brief = start.get("named"), task.get("named", {}), task["brief"]
    if not isinstance(named, dict) or set(named) != set(wanted) or type(start.get("history")) is not int \
            or bool(start.get("practice_fixture")) != ("practice copy" in brief and not long):
        raise Stop("fixture", "the start state does not say what it has to")
    brief += "\n" if named else ""
    for name, what in wanted.items():
        text = named[name]
        if not isinstance(text, str) or not text.isprintable() or not 0 < len(text) <= TEXT:
            raise Stop("fixture", f"{name} has no name that a person can read")
        if LISTED in what:  # names of files inside the unit's folder, as they are typed, each once, and as many as the task says
            files = text.split(" and ")
            if len(files) != {"a": 1, "two": 2}.get(what.split()[0], max(2, len(files))) or len(set(files)) != len(files) \
                    or any(file != file.strip() or re.search(r'[\\:*?"<>|]', file) or {"", ".", ".."} & {*file.split("/")} for file in files):
                raise Stop("fixture", f"{name} is not {what}")
        brief += f"{name}: {text}\n"
    places = {"{brief}": brief, "{cards of your level}": cards or "No prior lessons", "{n}": str(start["history"])}
    said = re.sub("|".join(map(re.escape, places)), lambda place: places[place[0]], check.marked(MESSAGES, "prompt"))
    return f"{said}\n{check.marked(MESSAGES, 'formal')}" if start.get("formal") else said


def unready(ready: object, wanted: dict) -> list[Stop]:
    """All that keeps the program that says this of itself from being the one that the unit needs."""
    said = ready if isinstance(ready, dict) else {}
    found = [Stop("sample data", "the program shows sample data")] if said.get("sample") is True else []
    others = {name: said[name] for name in ("build", "session") if type(said.get(name)) is str and said[name] != wanted[name]}
    if others:
        found.append(Stop("wrong identity", "unexpected " + ", ".join(others)))
    if {name: type(value) for name, value in said.items()} != READY:
        found.append(Stop("incomplete evidence", "the program does not say what it is"))
    if type(said.get("services")) is list and (missing := [name for name in wanted["services"] if name not in said["services"]]):
        found.append(Stop("missing service", f"{len(missing)} required services missing"))
    return found


def unlike(facts: dict, wanted: dict) -> list[Stop]:
    """All that this start shows of itself and that is not as the run's seal has it. What a start does not show is not proven."""
    facts = {name: {one: value.get(one) for one in wanted[name]} if isinstance(value := facts.get(name), dict) else value for name in wanted}
    others = {name: facts[name] for name in wanted if facts[name] != wanted[name]}
    silent = [name for name, value in others.items() if value is None]
    found = [Stop("incomplete evidence", f"the program does not show its {', '.join(silent)}")] if silent else []
    others = {name: value for name, value in others.items() if value is not None}
    return ([Stop("wrong identity", "not as sealed: " + ", ".join(others))] if others else []) + found


# ---- the unit ----------------------------------------------------------------------------------------------------------

def worth(reply: dict, ids: set[str]) -> tuple[str, list[dict]]:
    """Classify one whole reply for both live play and recovery."""
    why = reply.get("stop_reason")
    if why == "refusal":
        raise Stop("refusal by the model")
    if why == "schema_enforcement_failed" or why in CUT:
        return "cut off" if why in CUT else "broken", []
    found = calls(reply)
    if any(one["id"] in ids for one in found):
        raise Stop("unusable reply", "a call has the id of an earlier one")
    return "call" if found else "silent", found


SERVER = "k2"  # under which a client of the subscription has the unit's tools (serve.py)
PREFIX = f"mcp__{SERVER}__"  # what the client puts before a tool's name, and so what a reply has there on the disk


def finished(name: str, given: object) -> str | None:
    """The statement of a call that is a whole `finish`, or None."""
    schema = TOOLS["finish"]["input_schema"]
    return given["statement"] if name.removeprefix(PREFIX) == "finish" and not misfit(given, schema, schema.get("$defs", {}), "the input") else None


def opening_faults(ready: object, facts: dict, start: dict | None, goes_on: bool = False) -> list[Stop]:
    """A unit that goes on for days does not end over what somebody can put right: another card or screen is a pause. And its customisations are the
    solver's own by then: a power cut can tear their file, and the program lays it aside and goes on without it, which `facts` says."""
    if not start:
        return []
    found = unlike(facts, {name: value for name, value in start.get("shows", {}).items() if name != "overlay" or not goes_on})
    return unready(ready, start["ready"]) + [Stop("incomplete evidence", one.note) if goes_on else one for one in found]


def exit_faults(code: int, sent: bool, reopens: bool, goes_on: bool = False) -> list[Stop]:
    """In a unit that goes on the program is opened again after every exit in good order, and the solver is told: one wrong key would else end a unit of
    thirty hours, and Windows or a person at the machine may have closed it as well. Whoever wants to end such a unit says `finish`."""
    if goes_on and sent and code in (0, UNSAVED_EXIT):
        return []
    if code or not sent:
        return [Stop(UNSAVED if sent and code == UNSAVED_EXIT else "crash", f"exit code {code}")]
    return [] if reopens else [Stop("the solver closed the program")]


def close_faults(opened: bool, code: int | None, ended: bool) -> list[Stop]:
    if opened and (code or ended):
        return [Stop(UNSAVED if code == UNSAVED_EXIT and not ended else "crash", f"{AT_END}code {code}, ended {ended}")]
    return []


def key_faults(down: list | None) -> list[Stop]:
    return [] if down == [] else [Stop("keys still down", ", ".join(down or ["nobody knows which"]))]


class Decisions:
    """The same counters while playing and while reading a prefix."""

    def decision(self, what: str, ids: list[str]) -> None:
        self.used["decisions"] += 1
        self.quiet = self.quiet + 1 if what == "silent" else 0
        self.ids.update(ids)

    def silent_stop(self) -> Stop | None:
        return Stop("two replies without a call") if self.quiet > 1 else None


class Before(Decisions):
    """What the drivers before this one have left of an attempt, a task or an entry, by the rows of its evidence. Nothing else reads those
    rows for whoever goes on: neither the unit, nor play.py, nor the private record. What must never happen after a pause, a death or a
    restart:

    1. A client or the program starts after a stop that the rows of the last driver tell of: in its `end`, in a row after that (the first
       `end` is only what was known before the keys were let go and the program was closed), or in one before an `end` that never came.
    2. A unit goes on in files, or beside a private record, that are not as they were sealed.
    3. A whole reply on the disk costs no decision, or two, or somebody gets a third silent turn.
    4. How late somebody starts again changes what the unit has left.
    5. What a dead driver left half copied keeps the unit from going on, or somebody plays in it (play.both).
    6. A `finish` on the disk is not the end, because something else went wrong right after it.

    `start` is the unit's start state, `reopens` whether the solver may close the program, and `goes_on` whether the unit is a long one, or an entry
    of one, for which ENDS holds."""

    def __init__(self, rows: list[dict], start: dict | None = None, reopens: bool = True, goes_on: bool = False) -> None:
        # `found` tells of the program's folder and of nothing that a driver did: whatever the last one left is as it was before that row.
        self.rows, self.goes_on, last = rows, goes_on, next((row for row in reversed(rows) if row["kind"] != "found"), {"kind": None, "active": 0.0})
        self.ended = last["kind"] == "result" and last["class"] != "paused"
        # What the evidence says of a driver that died, or None if the last one wrote down its result.
        self.died = None if last["kind"] in (None, "result") else f"after row {last['n']}" + (
            "; a request had left, and only the ledger knows what became of it"
            if next((row["kind"] for row in reversed(rows) if row["kind"] in ("sent", "reply", "no reply")), None) == "sent" else "")
        self.used, self.quiet, self.ids = {"decisions": 0, "actions": sum(row["kind"] == "input" for row in rows)}, 0, set()
        self.refused = sum(row["kind"] == "refused" for row in rows)
        self.back = next((row["text"] for row in reversed(rows) if row["kind"] == "note"), "") if rows else None
        self.owed = False  # whether the last reply had no call, and the solver was told nothing after it
        # The picture of each moment, and none once it was asked about.
        self.moments = {row["moment"]: row.get("frame") for row in rows if row["kind"] in ("moment", "answer")}
        action = next((row for row in reversed(rows) if row["kind"] == "input"), None)
        self.unknown = action["n"] if action and not any(
            row["kind"] == "became" and row["outcome"] is not None for row in rows[action["n"]:]) else None

        here = [row for row in rows[max((number for number, row in enumerate(rows) if row["kind"] == "began"), default=0):] if row["kind"] != "found"]
        timed = any(row["kind"] == "told" for row in here) and all(row["kind"] != "end" for row in here)
        # Nobody knows when a driver died. Its last row is the one witness, so each death costs the same minute after it.
        self.active, self.charge = last["active"], ACTION if self.died and timed else 0

        since = max((row["n"] for row in rows if row["kind"] in OPENS), default=0)
        there = next((row for row in reversed(rows) if row["kind"] in ("sealed", "found")), None)
        self.sealed = there["files"] if there and there["n"] > since else None  # the program's files, as long as nobody opened it again
        self.closing = next((row for row in reversed(rows) if row["kind"] == "sealed"), None)  # the last one, whatever came after it
        # What the last driver could not write down any more, for the next one to say.
        self.left = self.died or ("nobody sealed the files of the program" if any(row["kind"] in OPENS for row in here) and not (
            self.closing and self.closing["n"] > since) else None)

        own = [row for row in rows if row["kind"] == "record"]
        self.recorded, self.lost = bool(own), any(row["state"] == "lost" for row in own)
        self.segment, self.starts = max((row["segment"] for row in own), default=0), next((row["starts"] for row in reversed(own) if "starts" in row), {})
        self.segments = {}  # each segment that was sealed: its files then, and whether they have to be the same still or only began so
        for row in own:
            if row["state"] == "kept":
                self.segments[row["segment"]] = (row["files"], True)
            elif "mended" in row:
                self.segments[row["segment"]] = (row["mended"]["files"], False)
            elif row["segment"] in self.segments:
                self.segments[row["segment"]] = (self.segments[row["segment"]][0], False)
        # A driver that could not take a sealed segment up wrote `open`, and changed nothing in it: the next one goes on from the same seal.
        taken = next((row for row in reversed(own) if row["state"] != "open"), None)
        self.resumes = bool(taken) and taken["state"] == "kept" and all(row["kind"] not in OPENS for row in rows[taken["n"]:])

        found = self.count(rows)
        self.ends = (self.stops(here, start, reopens, goes_on) if self.died else []) + (found if self.died and all(row["kind"] != "end" for row in here) else [])
        for stop in (self.silent_stop(), Stop("incomplete evidence", UNPROVEN) if self.lost else None):
            if stop and all(one.reason != stop.reason for one in self.ends):
                self.ends.append(stop)
        told = [row for row in rows if row["kind"] == "told" and row["frame"]]
        self.numbers = {"looks": sum(row["kind"] == "seen" for row in rows), "deliveries": len(told), "decisions": self.used["decisions"],
                        "presses": self.used["actions"]}

    def count(self, rows: list[dict]) -> list[Stop]:
        """Counts the decisions, and answers how the last reply ends the unit, if it does. A whole reply that the solver gave to the unit, not
        to the greeting or a question, is on the disk before its decision is. If its driver died in between, or somebody interrupted it, it is
        one all the same. Any other end that follows it directly is what the driver made of it, and then it is none."""
        told, alone, late, found, said = False, None, False, [], None
        for row in [*rows, {"kind": "began"}]:
            kind = row["kind"]
            if kind in ("began", "end"):
                said = None if "n" in row and kind == "began" else said
                # A recovery may itself die while sealing a decision it
                # counted from the reply. Its end already includes that one.
                if alone and (kind == "began" or row.get("used", {}).get("decisions", 0) > self.used["decisions"] or
                              {"interrupted", "driver died", "incomplete evidence"} & {row["reason"], *(one for one, _ in row["also"])} or
                              self.goes_on and row["class"] == "paused"):
                    try:
                        if self.goes_on and late:  # so its own driver would have said it
                            raise Stop("minutes used up")
                        what, blocks = worth(alone, self.ids)
                        self.decision(what, [one["id"] for one in blocks])
                        self.owed = self.quiet > 0
                        said = finished(blocks[0]["name"], blocks[0]["input"]) if blocks else None
                    except Stop as stop:
                        found = [stop]
                told, alone = False, None
            elif kind == "told":
                told, self.owed, said = True, False, None
            elif kind == "refused":
                said = None
            elif kind == "decision":
                alone = None  # a message id need not be unique across conversations
                self.decision(row["what"], row["ids"])
                self.owed = self.quiet > 0
                said = finished(row.get("name", ""), row.get("given"))
            elif kind == "reply" and told:
                alone, late = row["reply"], self.goes_on and row["active"] >= rows[0]["pins"]["limits"]["minutes"] * 60
        return found or ([Stop("finish", said)] if self.goes_on and said is not None else [])

    @staticmethod
    def stops(here: list[dict], start: dict | None, reopens: bool, goes_on: bool = False) -> list[Stop]:
        """All that had stopped a driver which died, as far as its rows show it: its last `end`, and each fault in a row after that, or in any
        row if there is no `end`."""
        found, opened, sent, closed = [], False, False, False
        for row in here:
            kind, met = row["kind"], []
            if kind == "end":
                found, closed = [Stop(reason, note) for reason, note in ([row["reason"], row["note"]], *row["also"], *row.get("beside", ()))], False
            elif kind == "opened":
                opened, sent, met = True, False, opening_faults(row["ready"], row["facts"], start, goes_on)
            elif kind in ("seen", "became"):
                sent = kind == "became" and (sent or bool(row["events"]))
                if "failure" in row:
                    met = [Stop(*row["failure"])]
                elif "exit_code" in row and row is here[-1]:  # killed before come_back wrote exit, and so before it asked
                    met = exit_faults(row["exit_code"], sent, reopens, goes_on)
            elif kind == "let go":
                met = key_faults(row["outcome"])
            elif kind == "exit":
                opened, met = False, exit_faults(row["code"], sent, reopens, goes_on)
            elif kind == "closed":
                met = close_faults(opened, row["code"], row["ended"])
                opened, closed = False, True
            elif kind == "sealed" and not closed:
                met = [Stop("program still runs", "nobody saw it end")]
            elif kind == "no answer":  # a question that a stop of the run broke off
                reason, _, note = row["why"].partition(": ")
                met = [Stop(reason, note)] if REASONS.get(reason, ("", False))[1] else []
            found += met
        return found


def bereft(was: Before, kept) -> str | None:
    """Why the private record of an attempt proves nothing any more: something of it that was sealed is gone or changed. `kept` is the record
    as the next driver has it (private_record.py), or None if the unit's file asks for none."""
    if kept is None:
        return "the unit's file asks for no private record any more" if was.recorded else None
    return kept.gone(was)


class Unit(Decisions):
    """A unit named `name` (`<run>/<task>/<number>`). `task` is what `check.solver_view` answers, or ENTRY, `cards` the text of
    cards.py and `start` the start state: `named`, `history` and `practice_fixture` of fixtures.py's record, in `ready` what the
    program has to say of itself, in `program` the digest of the list of its files, in `shows` what each start has to show of itself,
    in `formal` whether the run is one of the two that count, and in `text` the version and the digest of the file that the task comes from. `search` answers where a private text stands,
    `rest` whether a person wants a pause, and `channel` names who plays: a script's unit is never a solver's. `goes_on` says that ENDS alone end it
    and all else is a pause: so it is with a `long` unit and with an entry of one."""

    def __init__(self, name: str, task: dict, cards: str, start: dict, window, evidence: record.Evidence,
                 search: Callable[[], list[str]] = list, long: bool = False, rest: Callable[[], bool] = bool, clock=time,
                 allow_restart: bool = False, channel: str | None = None, recorder=None, goes_on: bool | None = None) -> None:
        self.name, self.task, self.start, self.window, self.evidence = name, task, start, window, evidence
        self.goes_on = long if goes_on is None else goes_on
        self.search, self.long, self.rest, self.clock = search, long, rest, clock
        self.prompt, self.tools = opening(task, cards, start, long), tools(long)
        self.pins = {"unit": name, "channel": channel, "long": long, "limits": task["limits"], "program": start.get("program"), **start.get("text", {}), **{
            what: record.sha(json.dumps(value, sort_keys=True).encode())
            for what, value in (("prompt", self.prompt), ("tools", self.tools), ("start", start))}}
        self.reopens = allow_restart or "close the program" in task["brief"]
        was = Before(evidence.rows, start, self.reopens, self.goes_on)
        self.used, self.refused, self.quiet = was.used, was.refused, was.quiet
        self.ids, self.waiting = was.ids, []  # of every call, and the calls not yet served
        self.back, self.moments, self.unknown, self.owed = was.back, was.moments, was.unknown, was.owed
        self.earlier, self.began, self.until = was.active, None, 0.0
        self.sent, self.opened, self.told, self.frame, self.size = False, False, "", None, 0
        self.shown, self.given = {}, None  # the last look, and the last one that the solver was told of
        self.ends, self.dead = [], None
        # How long this conversation is, which way it goes, when a paid one has to go back to the subscription, and which quota is as good as used up.
        self.lasts, self.way, self.back_at, self.quota = TALK, channel, None, None
        self.said = None  # the statement of a `finish` that was counted: from there on nothing but this can end the unit
        self.gap = None  # why a row did not get to the disk: none comes after it, and the next driver goes on from the last one that did
        self.forfeit, self.recorded = was.lost, was.recorded  # whether the private record contradicts itself, and whether there is one
        self.stood, self.noted = 0.0, 0.0  # the seconds that looks without an answer and a silent client have cost, and what the evidence has of all lost time
        self.since, self.starts, self.fell = self.used["decisions"], 0, False  # of `Tally` (play.py): how many starts in a row did nothing, and whether the program failed the last one
        self.lacks = was.left
        self.found = []  # where a private text stood once the program had closed
        self.halted = False  # whether somebody broke off the last search: the unit keeps its end, and the run stops
        self.report = None  # whether the report on the feel is there, once it was asked for
        self.facts = dict  # what the start that has just been shows of itself
        self.same = lambda: None  # raises if the program's files are not those that it was sealed with
        self.stored, self.closing = None, None  # what the program's folder held when the last driver left it, until it is opened, and the last row that sealed it
        self.record = recorder  # the attempt's private record (private_record.py), if the unit's file asks for one
        if recorder:
            recorder.goes_on = self.goes_on
        if was.rows:
            self.again(was)

    def again(self, was: Before) -> None:
        """What becomes of a unit that has rows. A long one that nothing had stopped goes on, if all that was sealed is as it was. Any other
        gets its end now, which is `dead`: "driver died", or that its private record is lost, which stops this unit and not the run."""
        if was.ended:
            raise Ended("incomplete evidence", "the unit has ended")
        self.ends = was.ends
        stopped = not self.long or bool(self.ends) and self.became()["class"] != "paused"
        if not (stopped and was.died) and was.rows[0]["pins"] != self.pins:
            raise Stop("damaged evidence", "it is not the unit that began")
        if stopped:
            # New long attempts finish sealing a known end. Short units
            # and older evidence retain the original death ruling.
            known = self.ends and was.rows[0].get("resume_end")
            if known:
                self.earlier += was.charge
            elif self.long and was.died:
                self.goes_on = False
            self.dead = self.ends.pop() if known or not was.died else Stop("driver died", was.died)
            return
        self.kept(self.evidence.journal)
        self.stored, self.closing = was.sealed, was.closing
        self.differs()
        if why := bereft(was, self.record):
            self.dead, self.forfeit = Stop("incomplete evidence", why), True
            return
        self.ends, self.earlier = [], was.active + was.charge

    # -- the evidence --

    def differs(self) -> tuple[dict, dict]:
        """The program's files as they lie there now, and the names in which they differ from what the evidence has of them. Between two starts of the
        program nobody has anything to do in its folder: if a file of it is another one or is gone, nobody can prove the unit any more. The graphics
        driver's caches are no part of what the unit did, and a file more says nothing of those that were there."""
        files, known = self.kept(self.evidence.files), self.stored if self.stored is not None else self.closing["files"] if self.closing else {}
        names = {"new": sorted(files.keys() - known), "other": sorted(name for name in files.keys() & known if files[name] != known[name]),
                 "gone": sorted(known.keys() - files)}
        if self.stored is not None and any(not record.HELD.search(name) for name in names["other"] + names["gone"]):
            raise Stop("damaged evidence", "somebody changed the program's files during the pause")
        return files, names

    def stock(self) -> None:
        """Looks at the program's folder before anybody plays in it or in a copy of it, and once more before the program is opened there: an entry may
        have been played in between. If its last driver sealed nothing, a row says what lies there, and from then on that is compared too. What
        turned up in it goes into a folder beside the evidence, after the row that names it: so it is not lost if the driver dies in between."""
        if self.dead or not self.evidence.count:
            return
        files, names = self.differs()
        if self.stored is not None and not any(names.values()):
            return
        strays = {name: files.pop(name) for name in names["new"]} if self.stored is not None else {}
        self.note("found", files=files, since=self.closing["n"] if self.closing else None, **names, **({"aside": strays} if strays else {}))
        self.stored = files
        if strays:
            self.kept(self.evidence.aside, [*strays])

    def ruled(self, reason: str, failure: type) -> str:
        """The reason that a failure of this class is for the unit, at a step that has this `reason` for it. Where the unit goes on, the evidence is
        damaged and the program another one only if somebody could see that. A disk that did not answer shows neither."""
        if not self.goes_on or reason not in LASTING or issubclass(failure, (Stop, record.Damaged, spend.Damaged)):
            return reason
        return "incomplete evidence" if issubclass(failure, (OSError, spend.Failure)) else "interrupted" if failure is KeyboardInterrupt else "driver error"

    def kept(self, step: Callable, *given: object, **fields: object):
        """A step of the evidence. Whatever goes wrong with it, nobody can trust it after that. In a unit that goes on, that is so if it contradicts
        itself; what the disk did not do in its time is a pause."""
        try:
            return step(*given, **fields)
        except Exception as error:
            raise Stop(self.ruled("damaged evidence", error.__class__), fault(error)) from None

    def note(self, kind: str, **fields: object) -> str:
        """Writes a row. `stood` is the time that was lost since the last one and that is none of the unit's (`Steady`, `nobodys`)."""
        if self.gap:
            raise Stop("incomplete evidence", self.gap)
        active, stood = round(self.seconds(), 3), round(self.stood + getattr(self.clock, "stood", 0.0), 3)
        lost = {"stood": round(stood - self.noted, 3)} if stood > self.noted else {}
        try:
            head = self.kept(self.evidence.put, kind, active=active, **lost, **fields)
        except Stop as stop:
            if not self.goes_on or stop.reason == "damaged evidence":
                raise
            self.gap = f"no row {kind!r}: {stop.note}"
            raise Stop(stop.reason, self.gap) from None
        self.noted = stood
        if self.record and (lost := self.record.heard(kind, self.evidence.count, fields)):
            head = self.note("record", **lost)
        return head

    def proven(self) -> None:
        """Ends a unit whose private record is lost: nobody could prove what comes after that. It is asked before each press and
        before each answer to the solver, and a reply that is there already is still taken. If the record only stays open, the unit rests."""
        if self.record and self.record.lost:
            self.forfeit = self.forfeit or not self.record.passing
            raise Stop("incomplete evidence", UNPROVEN if self.forfeit or not self.goes_on else f"the private record stays open: {self.record.lost}")

    # -- the limits --

    def seconds(self) -> float:
        """The unit's active time: from each conversation's first picture on, without the pauses and the questions."""
        return self.earlier + (self.clock.monotonic() - self.began if self.began is not None else 0.0)

    def rest_of_time(self) -> float:
        return self.task["limits"]["minutes"] * 60 - self.seconds()

    def nobodys(self, lost: float) -> None:
        """So many seconds that have just passed are none of the solver's. The next row says how many."""
        self.stood, self.until = self.stood + lost, self.until + lost
        self.began = None if self.began is None else self.began + lost

    def in_time(self) -> None:
        """The one deadline of whatever happens now, which every wait, request and event keeps: `until`."""
        if self.clock.monotonic() >= self.until:
            raise Stop("minutes used up") if self.began is not None else Stop("no reply", "the solver did not answer in time")

    def late(self) -> str | None:
        """Why a request that is about to leave stays here: its time is over, the limits in it are not the limits any more, or the
        private record is lost."""
        if self.clock.monotonic() >= self.until:
            return "the time is over"
        if self.record and self.record.lost:
            return UNPROVEN
        return "the limits have changed" if self.began is not None and self.told != self.left() else None

    def left(self) -> str:
        """The solver's limits as they are now, and the minutes that are still whole when it reads this: 34 at the very start of 35."""
        return "Left: {decisions} decisions, {actions} actions, {minutes} minutes.".format(
            minutes=max(0, math.ceil(self.rest_of_time() / 60) - 1),
            **{name: self.task["limits"][name] - used for name, used in self.used.items()})

    # -- the program --

    def did(self, kind: str, step: Callable, *given: object):
        """A step of the window that sends input. The row of it says which events went in, also if the step broke off: then it has no
        outcome."""
        before, outcome = len(self.ends), None
        try:
            outcome = step(*given)
        except BaseException as error:
            self.ends += [error] if isinstance(error, Stop) else []  # before the evidence, which may fail too
            cause = {}
            if kind == "became":
                if isinstance(error, Stop):
                    cause["failure"] = [error.reason, error.note]
                elif isinstance(error, Exited):
                    cause["exit_code"] = error.code
                elif isinstance(error, Exception):
                    cause["failure"] = ["driver error", fault(error)]
            self.wrote(kind, outcome, **cause)
            del self.ends[before:]
            raise
        self.wrote(kind, outcome)
        return outcome

    def wrote(self, kind: str, outcome: object, **cause: object) -> None:
        events = self.window.went()
        self.sent = self.sent or kind == "became" and bool(events)
        if events or outcome != []:
            self.note(kind, outcome=outcome, events=events, **cause)

    def private(self) -> list[Stop]:
        places = self.search()
        return [Stop("private text in reach", "; ".join(places))] if places else []

    def meet(self, faults: list[Stop]) -> None:
        """Ends the unit if there is a fault; `end` finds the strongest of them."""
        if faults:
            # end() appends the raised stop last. Preserve encounter order
            # so equal-strength faults have the same winner after replay.
            self.ends += faults[:-1]
            raise faults[-1]

    def open(self) -> None:
        if self.stored is not None:
            self.stock()
            self.stored = None  # from here on the program writes there
        self.let_go()  # a driver that was killed may have held something
        if getattr(self.window, "_opening_hook", False):
            # Write "opening" right before the process launches, not before clipboard/record setup.
            ready = self.window.open(lambda: self.note("opening"))
        else:
            self.note("opening")  # from here on the program writes its files, also if the driver dies before it could say "opened"
            ready = self.window.open()
        self.opened, self.sent, facts = True, False, self.facts()
        self.note("opened", ready=ready, facts=facts)
        self.meet(opening_faults(ready, facts, self.start, self.goes_on) + self.private())
        self.window.previews()  # a program that does not count them is played no further

    def see(self) -> tuple[bytes, dict]:
        """What the window shows. If the program of a unit that goes on does not answer, the look is taken once more: the machine may have slept, or
        the window hung for a while. That time is none of the solver's."""
        for more in (self.goes_on, False):
            began = self.clock.monotonic()
            try:
                return self.window.see()
            except Stop as stop:
                if self.goes_on and stop.reason == "no answer from the program":
                    self.nobodys(self.clock.monotonic() - began)
                    if more:
                        continue
                raise

    def look(self) -> bytes:
        picture, moved = self.see()
        if struct.unpack_from(">II", picture, 16) not in (SIZE, ROWED):
            raise Stop("wrong size", "the picture has another size")
        self.meet(self.private())
        self.frame, journal, self.sent = self.kept(self.evidence.frame, picture), self.kept(self.evidence.journal), False
        self.size = journal[0]
        self.note("seen", frame=self.frame, journal=journal, **moved)
        self.shown = {"seen": self.evidence.count, "frame": self.frame, "previews": moved["previews"]}
        return picture

    def let_go(self) -> None:
        """No key or button is down after this, or the run stops: it would act in whatever gets the focus next."""
        self.meet(key_faults(self.did("let go", self.window.neutral)))

    def come_back(self, gone: Exited) -> None:
        """Opens the program again after a clean exit, if the brief asks to close it, and always in a unit that goes on. The exit is the solver's
        only if an input went in and nobody has seen the window since. Whether the program names the press that it closed at stands in `asked`."""
        self.opened = False
        self.note("exit", code=gone.code, **({"asked": bool(self.record and self.record.asked())} if self.goes_on else {}))
        self.meet(exit_faults(gone.code, self.sent, self.reopens, self.goes_on))
        self.open()

    # -- the replies --

    def begin(self) -> list:
        """Opens the program, and answers the first message. The time runs from its picture on."""
        self.open()
        picture, self.began = self.look(), self.clock.monotonic()
        self.until = self.began + self.rest_of_time()
        said = "" if self.back is None else check.marked(MESSAGES, "continued").replace("{note}", self.back or "None.")
        # A reply without a call has its one reminder also over a break: the next one ends the unit.
        return self.tell(f"{said}\n{check.marked(MESSAGES, 'reminder')}" if self.owed else said, picture)

    def over(self) -> None:
        """A unit that has used up one of its limits ends."""
        for name, used in self.used.items():
            if used >= self.task["limits"][name]:
                raise Stop(f"{name} used up")
        self.in_time()

    def tell(self, text: str, picture: bytes | None = None) -> list:
        """The next message: the picture, if there is one, and the text with what is left. A unit with a used-up limit ends here
        instead, and one that a person wants to pause rests here: between two decisions, with every key up."""
        self.proven()
        self.over()
        if self.back_at and self.clock.time() >= self.back_at:
            self.shorten()
        if self.long and (self.rest() or self.talked >= self.lasts):
            raise Stop("paused")
        self.told = self.left()
        said = f"{text}\n{self.told}" if text else self.told
        if self.long and self.lasts - self.talked <= NEAR:
            said += f"\nDecisions left in this conversation: {self.lasts - self.talked}. The work goes on in a new one, with your last note."
        self.note("told", text=said, frame=self.frame if picture else None, seen=self.shown["seen"] if picture else None)
        if picture:
            self.given = {"told": self.evidence.count, **self.shown}
        self.proven()  # this row may be the one that the record has no place for
        return [picture, said] if picture else [said]

    def goes_by(self, way: str, back_at: float | None = None) -> None:
        """This start plays the unit that way. A paid conversation is shorter, and ends once the subscription goes on at `back_at`."""
        self.way, self.back_at = way, back_at
        self.lasts = min(TALK, PAID_TALK) if way == PAID else TALK

    def shorten(self) -> None:
        """This conversation ends as if it had been long: the solver is told of its last decisions, and has the time for a note."""
        self.lasts = min(self.lasts, self.talked + NEAR)

    def hurry(self, quota: dict | None) -> None:
        """What the client says of the quota. One that is as good as used up ends the conversation before it is used up, so that nothing breaks off."""
        self.quota = quota
        if quota:
            self.shorten()

    def spend(self, what: str, reply: dict, ids: list[str], **fields: object) -> None:
        """Counts a decision. A reply that comes after a limit is none. `on` is the last picture that the solver was given before it."""
        self.said = None
        self.over()
        self.decision(what, ids)
        self.talked += 1
        self.note("decision", what=what, reply=reply.get("id"), ids=ids, on=self.given, **fields, **({"way": self.way} if self.goes_on else {}))
        if stop := self.silent_stop():
            raise stop

    CUT_OFF = "Your reply was cut off; nothing was done."
    talked = 0  # the decisions of this conversation

    def decide(self, reply: dict) -> str | None:
        """Takes a whole reply, {"id", "stop_reason", "content"}, and counts it as one decision, whatever it holds. The answer is the
        text for the next message, or None: then its calls wait for `serve` or `drop`, in their order."""
        if self.waiting:
            raise Stop("channel failure", "a reply came before the calls of the last one had their answers")
        what, found = worth(reply, self.ids)
        ids = [one["id"] for one in found]
        if not found:
            self.spend(what, reply, ids)
            if what != "silent":
                return self.CUT_OFF if what == "cut off" else ""
            return check.marked(MESSAGES, "reminder")
        self.ids |= set(ids)  # first, so that the questions know them even if the time is over
        self.spend(what, reply, ids, name=found[0]["name"], given=found[0]["input"])
        self.waiting = [one | {"first": one is found[0]} for one in found]
        self.said = finished(found[0]["name"], found[0]["input"])
        return None

    def ready(self, name: str) -> bool:
        """Whether this call is the next one. One of a reply that is not whole yet, or behind another call, may be it later."""
        if name in self.ids and all(one["id"] != name for one in self.waiting):
            raise Stop("channel failure", "a call came twice")
        return bool(self.waiting) and self.waiting[0]["id"] == name

    def next(self, name: str) -> dict:
        if not self.ready(name):
            raise Stop("channel failure", "a call came out of its order, or of no reply")
        return self.waiting.pop(0)

    def serve(self, name: str) -> tuple[list, bool]:
        """Does the call with this id, if it is the first of its reply, and answers it, and whether it was refused."""
        call, refused = self.next(name), self.refused
        answer = self.call(call["name"], call["input"]) if call["first"] else self.refuse("a reply has one call")
        return answer, self.refused > refused

    def drop(self, name: str, why: str) -> None:
        """A call that somebody else answers, or nobody any more."""
        self.next(name)
        self.refused, self.said = self.refused + 1, None
        self.note("refused", why=why)
        self.proven()
        self.over()

    def refuse(self, why: str) -> list:
        self.refused += 1
        self.note("refused", why=why)
        self.moment("the first surprise")
        return self.tell(f"Nothing was done: {why}.")

    def call(self, name: str, given: object) -> list:
        schema = next((tool["input_schema"] for tool in self.tools if tool["name"] == name), None)
        if schema is None:
            return self.refuse("there is no such tool")
        why = misfit(given, schema, schema.get("$defs", {}), "the input")
        if not why and name == "act":
            why = refusal(given["actions"], self.task["limits"]["actions"] - self.used["actions"])
        if not why and name == "note" and len(given["text"]) > NOTE:
            why = f"a note has at most {NOTE} characters"
        if why:
            return self.refuse(why)
        if name == "act":
            return self.act(given["actions"])
        if name == "note":
            self.note("note", text=given["text"])
            return self.tell("The note is kept.")
        self.look()  # the window that `finish` speaks of has to be there still
        raise Stop("finish", given["statement"])

    def moment(self, name: str) -> None:
        """Keeps the picture of a moment about which the solver is asked later. Each comes once."""
        if name not in self.moments:
            self.moments[name] = self.frame
            self.note("moment", moment=name, frame=self.frame)

    def unseen(self, after: bool) -> bool:
        """Whether a preview has come up that is on no picture of the solver's. `after` an action it gets the time to do so."""
        if after:
            self.clock.sleep(min(SETTLE, max(0.0, self.until - self.clock.monotonic())))
        self.stands()
        return self.window.previews() != self.given["previews"]

    def stands(self) -> None:
        """Waits until the last commit's result stands on the screen, but not for ever, and for each commit once: then the evidence says that
        it did not stand."""
        waited = unhanded = 0.0
        while self.record and (why := self.record.waits()) and self.clock.monotonic() < self.until:
            if waited >= RESULT or why == "not handed" and unhanded >= SOON:
                self.record.forget()
                return
            self.clock.sleep(GLANCE)
            waited, unhanded = waited + GLANCE, unhanded + GLANCE * (why == "not handed")

    def press(self, action: dict) -> str:
        self.proven()  # the row of this action may be the one that the record has no place for
        return self.window.do(action, self.until)

    def act(self, actions: list[dict]) -> list:
        """Does the actions in order, up to the first that is not done for certain, or to a preview that the solver has not seen: that is
        looked for before each action, by the window once more right before its first event, and never in one. After them no key is down."""
        became, before, unseen = [], (self.frame, self.size), False
        try:
            for action in actions:
                if unseen := self.unseen(bool(became)):
                    self.note("left out", actions=actions[len(became):])
                    break
                self.proven()
                self.in_time()
                before_it = self.evidence.count
                try:
                    self.note("input", action=action)
                finally:  # it counts as soon as its row is there, and without a row it was none
                    self.used["actions"] += self.evidence.count > before_it
                if action["do"] == "wait":
                    self.clock.sleep(min(action["ms"] / 1000, max(0.0, self.until - self.clock.monotonic())))
                    self.note("became", outcome=DONE, events=[])
                    became.append(DONE)
                else:
                    became.append(self.did("became", self.press, action))
                if became[-1] != DONE:
                    unseen = became[-1] == NOTHING and self.unseen(False)  # it came up while this one was prepared
                    if unseen and actions[len(became):]:
                        self.note("left out", actions=actions[len(became):])
                    break
            self.let_go()
            picture, closed = self.look(), ""
        except Exited as gone:
            self.come_back(gone)
            picture, closed = self.look(), " The program closed and is open again."
        if self.size > before[1]:  # something new stands in the session
            self.moment("the first turn")
        elif not unseen and (became[-1:] != [DONE] or self.frame == before[0] and {action["do"] for action in actions} - {"wait", "move"}):
            self.moment("the first surprise")
        became += [NOTHING] * (len(actions) - len(became))
        said = "; ".join(f"{number} {outcome}" for number, outcome in enumerate(became, 1)) + "." + closed
        return self.tell(f"{said} {UNSEEN}" if unseen else said, picture)

    # -- the end --

    def played(self, talk: Callable[[], None], ask: Callable[[list], str] | None = None) -> dict:
        """Lets a channel play, which goes on until something is raised, and answers how the unit ended. `ask` hands the solver a
        message that it answers in words, in the same conversation."""
        self.noted = round(getattr(self.clock, "stood", 0.0), 3)  # what the entry before this one lost is not this one's
        if self.dead:
            return self.end(self.dead)
        try:
            self.until = self.clock.monotonic() + PREPARE
            self.note("began", pins=self.pins, unknown=self.unknown, resume_end=self.long, **({"left": self.lacks} if self.goes_on and self.lacks else {}),
                      **({"way": self.way} if self.goes_on else {}),
                      code={path.name: record.sha(path.read_bytes()) for path in sorted(HERE.glob("*.py"))})
            if self.record:
                self.note("record", **self.record.begin(self.evidence.rows))
                self.proven()
            self.meet(self.private())
            talk()
            end = Stop("driver error", "the channel stopped without a reason")
        except Stop as stop:
            end = stop
        except Exited as gone:
            self.opened, end = False, Stop("crash", f"exit code {gone.code}")
        except KeyboardInterrupt:
            end = Stop("interrupted")
        except Exception as error:
            end = Stop("driver error", fault(error))
        return self.end(end, ask)

    def close(self) -> None:
        """Closes the program. One that has to be ended, or that ends with an error, has crashed. Unsaved text is said beside the end."""
        opened, self.opened = self.opened, False
        found = self.window.close()
        self.note("closed", **found)
        self.meet(close_faults(opened, found["code"], found["ended"]))

    def seal(self) -> None:
        """Looks once more for private texts too: now the graphics driver's caches can be read, and what the program wrote as it closed is
        there. No picture comes after this, so a finding is written down and takes no unit's end from it."""
        files, journal = self.kept(self.evidence.files), self.kept(self.evidence.journal)
        try:
            self.found = getattr(self.search, "closed", self.search)()
        except (Exception, KeyboardInterrupt) as error:
            self.found, self.halted = [f"nobody could look: {fault(error)}"], isinstance(error, KeyboardInterrupt)
        self.note("sealed", files=files, journal=journal, private=self.found)

    def put_away(self) -> None:
        """Closes the private record, now that the program has ended and before the questions. Without it no unit rests. If a row of the evidence is
        missing, the record knows of less than happened, and its segment stays open. If the driver before had the unit's end and died, its segment is
        mended and closed too: a unit that has its end has its proof."""
        if self.gap:
            return
        if self.dead and self.goes_on and self.record and self.recorded and not self.forfeit:
            self.note("record", **self.record.begin(self.evidence.rows))
        if self.record and (state := self.record.close(self.used)):
            self.note("record", **state)
        if self.became()["class"] == "paused":
            self.proven()

    def called(self, stop: Stop) -> Stop:
        """Where the unit goes on, a program that ended with an error or does not answer has crashed only if it did so in the start before too, with
        no decision since. Once may be the machine's fault."""
        if not self.goes_on or stop.reason not in PROGRAM:
            return stop
        return Stop("crash" if self.fell and self.used["decisions"] == self.since else "no answer from the program", stop.note)

    def became(self) -> dict:
        """The one end of the unit, as far as it is known now, is the strongest: a stop of the run before all others, a fault of
        anything else before one of the solver, and `finish` last. Text that was unsaved when the driver closed the window takes no
        unit's end from it.

        A unit that goes on ends for ENDS alone, and also if its private record contradicts itself. What else went wrong with such an end stands in
        `beside` and takes nothing from it. Without one the unit rests, and so it does if its end did not get to the disk, or its private record is still
        open (`end`): the next start writes it down. `stops_run` tells a person of it, and a pause goes on all the same."""
        ends = [self.called(one) for at, one in enumerate(self.ends)  # each step after a row that is missing meets that again, and it is said once
                if one.note != self.gap or all(before.note != self.gap for before in self.ends[:at])]
        others = [one for one in ends if one.reason == UNSAVED and (not self.goes_on or one.note.startswith(AT_END))]
        found, beside, pause = [one for one in ends if one not in others] or ends, [], False
        if self.goes_on:
            over = [one for one in found if one.reason in (LASTING if self.gap else OVER) and one not in others
                    or one.reason == "incomplete evidence" and self.forfeit]
            beside, pause = [one for one in found if one not in over] if over else [], not over
            found = over or found
        end = max(found, key=lambda one: (one.stops_run, {"finished": 0, "paused": 0, "solver": 1}.get(one.kind, 2)))
        stops, idle = end.stops_run or self.halted, self.starts if pause and self.used["decisions"] == self.since else 0
        if self.goes_on:
            stops = any(one.stops_run and not (pause and one.reason == "interrupted") or pause and one.reason == "crash" for one in ends) \
                or self.halted and not pause or idle >= STARTS
        return {"unit": self.name, "class": "paused" if pause else end.kind, "reason": end.reason, "stops_run": stops, "note": end.note,
                "also": [[one.reason, one.note] for one in ends if one is not end and one not in beside],
                **({"beside": [[one.reason, one.note] for one in beside]} if beside else {}), **({"starts": idle} if idle else {}),
                **({"quota": self.quota} if pause and self.quota else {}),
                "report": self.report, "used": self.used, "refused": self.refused, "minutes": round(self.seconds() / 60, 3),
                **({"record": self.record.state()} if self.record else {}), **({"private": self.found} if self.found else {})}

    def end(self, stop: Stop, ask: Callable[[list], str] | None = None) -> dict:
        """The end is written down first. Then happens what has to, however the unit ended: no key is down, the program has ended,
        what it left is sealed, and its own files are those of the run. A step that fails does not keep the next one from its turn.
        After the questions the result says what the unit's end is with all that came to it."""
        self.earlier, self.began = self.seconds(), None
        self.ends.append(stop)
        if self.goes_on and self.said is not None and stop.reason != "finish":  # the solver had said it before this went wrong
            self.ends.append(Stop("finish", self.said))
        for step, reason in ((lambda: self.note("end", **self.became()), "damaged evidence"), (self.let_go, "keys still down"),
                             (self.close, "program still runs"), (self.seal, "damaged evidence"), (self.put_away, "driver error"),
                             (self.same, "wrong identity"),
                             (lambda: self.ask(ask), "driver error")):
            try:
                step()
            except Stop as error:
                self.ends.append(error)
            except (Exception, KeyboardInterrupt) as error:
                self.ends.append(Stop(self.ruled(reason, error.__class__), fault(error)))
        end = self.became()
        if self.goes_on and end["class"] != "paused" and not self.gap and not self.forfeit and self.record and self.record.begun and self.record.state() == "open":
            # The unit's end is on the disk, and its proof is not. With a result no later start would touch it, so there is none yet: the next one closes the
            # record and writes the result, as it does where a driver died here.
            return end | {"class": "paused", "reason": "incomplete evidence", "note": f"the private record stays open: {self.record.lost}", "head": None}
        try:
            return self.became() | {"head": self.note("result", **self.became())}
        except Stop as late:  # nobody can trust the evidence, whatever else happened
            self.ends.append(late)
            return self.became() | {"head": None}

    def ask(self, ask: Callable[[list], str] | None) -> None:
        """The neutral questions about the unit's moments, once nothing can be done any more, and after a task the form of the report. The
        answers are written down and go nowhere else. A missing answer changes nothing; only a stop of the run does. They are requests
        too, and with a lost record there are none."""
        end = self.became()
        whole = end["class"] in ("finished", "solver", "product")
        if ask is None or self.halted or self.gap or not whole and end["reason"] != "paused" or self.record and self.record.lost:
            return

        def answer(moment: str, text: str, frame: str | None = None) -> str | None:
            self.note("question", moment=moment, text=text, frame=frame)
            self.until = self.clock.monotonic() + ASK
            try:
                said = ask([self.kept(self.evidence.picture, frame), text] if frame else [text])
            except (Exception, KeyboardInterrupt) as error:
                self.note("no answer", moment=moment, why=fault(error))
                if isinstance(error, Stop) and error.stops_run:
                    raise
                return None
            self.note("answer", moment=moment, text=said)
            return said
        self.report = False if whole and self.task["brief"] else None
        moments = [(name, frame) for name, frame in self.moments.items() if frame]
        for moment, frame in moments + [("the task" if self.task["brief"] else "the entry", None)] * whole:
            if answer(moment, check.marked(MESSAGES, "moment" if frame else "whole") + " " + check.marked(MESSAGES, "questions"), frame) is None:
                return
        text = check.marked(MESSAGES, "report")
        for _ in range(2 * (self.report is not None)):  # the form, and once more if the first answer does not fit
            if (said := answer("the end", text)) is None:
                return
            report, faults = feel.taken(said)
            self.report = report is not None
            self.note("report", report=report, faults=faults)
            if self.report:
                return
            text = check.marked(MESSAGES, "again").replace("{what}", "; ".join(faults[:3]))
