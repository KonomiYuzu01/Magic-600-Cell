"""One unit of K2's runs: a task that a solver plays once, through pictures of the program's window, with keyboard and pointer
(packet.md, sections 2 to 6).

`Unit` is the one port of both channels: paid.py and serve.py hand it a model's replies, and it answers what the solver is told
next. It counts, keeps the limits, writes down each step before and after it happens (record.py) and says at the end why the
unit ended. It reads no text and no control of the program, and it filters nothing. What no solver may see is kept away by the
place in which the program runs (surroundings.py), and `search` looks for private texts there after every opening, before
anybody gets a picture.

Nothing is done twice here. An input of which nobody knows whether it arrived ends its list, and the solver looks at the next
picture and decides. That holds for a driver that died as well: the next one finds the input in the evidence and leaves it.

A `long` unit may be paused between two decisions, or cut off, and goes on later on the same session, in a new conversation that
gets the prompt, a picture and the solver's own last note. All that the next driver needs stands in the evidence.

`window` is window.Window, or a fake in the tests. Its methods may raise `Stop`, and `Exited` when the program has ended:

    open() -> dict       starts the program on the unit's session, and answers what the program says of itself (READY)
    see() -> bytes       the inside of the window at rest, as an RGB PNG of SIZE
    do(action) -> str    does one action of tools.json: DONE, NOTHING or, if nobody knows, PART; it raises `Exited` only as long
                         as it has sent nothing
    neutral() -> list    lets go of all keys and buttons, and names those that are down all the same
    close() -> dict      closes the program: its exit `code`, and whether it had to be `ended`

Standard library only.
"""
from __future__ import annotations

import json
import re
import struct
import sys
import time
import unicodedata
from pathlib import Path
from typing import Callable

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import check  # noqa: E402
import record  # noqa: E402

SIZE = (1280, 720)
WITHIN = {"x": SIZE[0], "to_x": SIZE[0], "y": SIZE[1], "to_y": SIZE[1]}
TOOLS = {tool["name"]: tool for tool in check.load(HERE / "tools.json")}
MESSAGES = (HERE / "solver_prompt.md").read_text(encoding="utf-8")
ACTIONS, TEXT, NOTE = 8, 1_000, 8_000  # actions in a list, characters in one text, characters in a note
DONE, NOTHING, PART = "done", "not done", "perhaps done, perhaps only in part"
LISTED = "in the program's list"
# What the program says of itself once it takes input. A unit's start says what it has to be.
READY = {"build": str, "session": str, "epoch": int, "sample": bool, "services": list}

# How a unit can end: its class (packet.md, section 7) and whether the whole run stops with it (section 6). The class of a unit
# that did not finish is a first one, until somebody has looked at it.
REASONS = {
    "finish": ("finished", False), "paused": ("paused", False),
    "decisions used up": ("solver", False), "actions used up": ("solver", False), "minutes used up": ("solver", False),
    "two replies without a call": ("solver", False), "the solver closed the program": ("solver", False),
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
    "driver error": ("driver", False), "fixture": ("fixture", False),
}
# After these a long unit goes on another time, if nothing else went wrong.
PAUSES = ("paused", "interrupted", "lost focus", "no reply")


class Stop(Exception):
    """Ends the unit for one of REASONS. The note is for the evidence and never for the solver."""

    def __init__(self, reason: str, note: str = "") -> None:
        super().__init__(reason, note)
        self.reason, self.note = reason, note
        self.kind, self.stops_run = REASONS[reason]


class Exited(Exception):
    """The program's process has ended with this exit code."""

    def __init__(self, code: int) -> None:
        super().__init__(code)
        self.code = code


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


def opening(task: dict, cards: str, start: dict) -> str:
    """The prompt with its three places filled. The names of the start state stand on lines of their own under the brief."""
    named, wanted, brief = start.get("named"), task.get("named", {}), task["brief"]
    if not isinstance(named, dict) or set(named) != set(wanted) or type(start.get("history")) is not int \
            or bool(start.get("practice_fixture")) != ("practice copy" in brief):
        raise Stop("fixture", "the start state does not say what it has to")
    brief += "\n" if named else ""
    for name, what in wanted.items():
        text = named[name]
        if not isinstance(text, str) or not text.isprintable() or not 0 < len(text) <= TEXT:
            raise Stop("fixture", f"{name} has no name that a person can read")
        if LISTED in what:  # bare names of files, each once, and as many as the task says
            files = text.split(" and ")
            if len(files) != {"a": 1, "two": 2}.get(what.split()[0], max(2, len(files))) or len(set(files)) != len(files) \
                    or any(not file or file != file.strip() or re.search(r'[\\/:*?"<>|]', file) for file in files):
                raise Stop("fixture", f"{name} is not {what}")
        brief += f"{name}: {text}\n"
    places = {"{brief}": brief, "{cards of your level}": cards or "No prior lessons", "{n}": str(start["history"])}
    return re.sub("|".join(map(re.escape, places)), lambda place: places[place[0]], check.marked(MESSAGES, "prompt"))


def unready(ready: object, wanted: dict) -> tuple[str, str] | None:
    """Why the program that says this of itself is not the one that the unit needs, or None."""
    if not isinstance(ready, dict) or {name: type(value) for name, value in ready.items()} != READY:
        return "incomplete evidence", "the program does not say what it is"
    if ready["sample"]:
        return "sample data", "the program shows sample data"
    if (ready["build"], ready["session"]) != (wanted["build"], wanted["session"]):
        return "wrong identity", f"{ready['build']} on {ready['session']}"
    missing = sorted(set(wanted["services"]) - set(ready["services"]))
    return ("missing service", ", ".join(missing)) if missing else None


# ---- the unit ----------------------------------------------------------------------------------------------------------

class Unit:
    """A unit named `name` (`<run>/<task>/<number>`). `task` is what `check.solver_view` answers, `cards` the text of cards.py and
    `start` the start state: `named`, `history` and `practice_fixture` of fixtures.py's record, and in `ready` what the program
    has to say of itself. `search` answers where a private text stands, and `rest` whether a person wants a pause."""

    def __init__(self, name: str, task: dict, cards: str, start: dict, window, evidence: record.Evidence,
                 search: Callable[[], list[str]] = list, long: bool = False, rest: Callable[[], bool] = bool, clock=time) -> None:
        self.name, self.task, self.start, self.window, self.evidence = name, task, start, window, evidence
        self.search, self.long, self.rest, self.clock = search, long, rest, clock
        self.prompt = opening(task, cards, start)
        self.tools = [tool for tool in TOOLS.values() if long or tool["name"] != "note"]
        self.pins = {"unit": name, "long": long, "limits": task["limits"], **{
            what: record.sha(json.dumps(value, sort_keys=True).encode())
            for what, value in (("prompt", self.prompt), ("tools", self.tools), ("start", start))}}
        rows = evidence.rows
        self.used = {"decisions": sum(row["kind"] == "decision" for row in rows),
                     "actions": sum(row["kind"] == "input" for row in rows)}
        self.refused = sum(row["kind"] == "refused" for row in rows)
        self.earlier, self.began = rows[-1]["active"] if rows else 0.0, None
        self.memo = next((row["text"] for row in reversed(rows) if row["kind"] == "note"), "")
        self.quiet, self.sent, self.started, self.opened = 0, False, False, False
        self.told, self.frame, self.ends = "", None, []
        self.unknown = self.earlier_input(rows) if rows else None

    def earlier_input(self, rows: list[dict]) -> int | None:
        """Checks that the unit may go on after these rows, and answers the row of an input of which nobody knows whether it
        arrived."""
        if not self.long:
            raise Stop("incomplete evidence", "the unit began before, and it is none that may be paused")
        if any(row["kind"] == "end" for row in rows):
            raise Stop("incomplete evidence", "the unit has ended")
        if rows[0].get("pins") != self.pins:
            raise Stop("damaged evidence", "it is not the unit that began")
        self.kept(self.evidence.journal)
        if rows[-1]["kind"] == "paused" and self.kept(self.evidence.files) != \
                next(row["files"] for row in reversed(rows) if row["kind"] == "sealed"):
            raise Stop("damaged evidence", "somebody changed the program's files during the pause")
        last = next((row for row in reversed(rows) if row["kind"] in ("input", "became")), None)
        return last["n"] if last and last["kind"] == "input" else None

    # -- the evidence --

    def kept(self, step: Callable, *given: object, **fields: object):
        try:
            return step(*given, **fields)
        except (record.Damaged, OSError) as error:
            raise Stop("damaged evidence", str(error)) from None

    def note(self, kind: str, **fields: object) -> str:
        return self.kept(self.evidence.put, kind, active=round(self.seconds(), 3), **fields)

    # -- the limits --

    def seconds(self) -> float:
        """The unit's active time: from each conversation's first picture on, without the pauses."""
        return self.earlier + (self.clock.monotonic() - self.began if self.began is not None else 0.0)

    def rest_of_time(self) -> float:
        return self.task["limits"]["minutes"] * 60 - self.seconds()

    def in_time(self) -> None:
        if self.rest_of_time() <= 0:
            raise Stop("minutes used up")

    def left(self) -> str:
        """The solver's limits as they are now."""
        return "Left: {decisions} decisions, {actions} actions, {minutes} minutes.".format(
            minutes=max(0, int(self.rest_of_time() // 60)),
            **{name: self.task["limits"][name] - used for name, used in self.used.items()})

    # -- the program --

    def open(self) -> None:
        self.sent, self.started = False, True
        ready = self.window.open()
        self.opened = True
        self.note("opened", ready=ready)
        why, places = unready(ready, self.start["ready"]), self.search()
        if why:
            raise Stop(*why)
        if places:
            raise Stop("private text in reach", "; ".join(places))

    def look(self) -> bytes:
        picture = self.window.see()
        if picture[16:24] != struct.pack(">II", *SIZE):
            raise Stop("wrong size", "the picture has another size")
        self.frame = self.kept(self.evidence.frame, picture)
        self.note("seen", frame=self.frame, journal=self.kept(self.evidence.journal))
        return picture

    def let_go(self) -> None:
        """No key or button is down after this, or the run stops: it would act in whatever gets the focus next."""
        down = self.window.neutral()
        if down:
            raise Stop("keys still down", ", ".join(down))

    def come_back(self, gone: Exited) -> None:
        """Opens the program again after a clean exit that the solver's input brought, if the brief asks to close it."""
        self.opened = False
        self.note("exit", code=gone.code)
        self.let_go()
        if gone.code or not self.sent:
            raise Stop("crash", f"exit code {gone.code}")
        if "close the program" not in self.task["brief"]:
            raise Stop("the solver closed the program")
        self.open()

    # -- the replies --

    def begin(self) -> tuple[str, list]:
        """Opens the program, and answers the prompt and the first message."""
        self.note("began", pins=self.pins, unknown=self.unknown,
                  code={path.name: record.sha(path.read_bytes()) for path in sorted(HERE.glob("*.py"))})
        self.open()
        picture, self.began = self.look(), self.clock.monotonic()
        earlier = check.marked(MESSAGES, "continued").replace("{note}", self.memo or "None.") if self.evidence.rows else ""
        return self.prompt, self.tell(earlier, picture)

    def over(self) -> None:
        """A unit that has used up one of its limits ends."""
        for name, used in self.used.items():
            if used >= self.task["limits"][name]:
                raise Stop(f"{name} used up")
        self.in_time()

    def tell(self, text: str, picture: bytes | None = None) -> list:
        """The next message: the picture, if there is one, and the text with what is left. A unit with a used-up limit ends here
        instead, and one that a person wants to pause rests here: between two decisions, with every key up."""
        self.over()
        if self.long and self.rest():
            raise Stop("paused")
        self.told = self.left()
        said = f"{text}\n{self.told}" if text else self.told
        self.note("told", text=said, frame=self.frame if picture else None)
        return [picture, said] if picture else [said]

    def spend(self, what: str, **fields: object) -> None:
        """Counts a decision. A reply that comes too late is none."""
        self.in_time()
        self.used["decisions"] += 1
        self.quiet = self.quiet + 1 if what == "silent" else 0
        self.note("decision", what=what, **fields)

    def silent(self) -> list:
        """A reply without a call."""
        self.spend("silent")
        if self.quiet == 2:
            raise Stop("two replies without a call")
        return self.tell(check.marked(MESSAGES, "reminder"))

    def cut(self) -> list:
        """A reply that reached its length, whatever it asked for."""
        self.spend("cut off")
        return self.tell("Your reply was cut off; nothing was done.")

    def refuse(self, why: str) -> list:
        self.refused += 1
        self.note("refused", why=why)
        return self.tell(f"Nothing was done: {why}.")

    def call(self, name: str, given: object) -> list:
        """A reply with one call."""
        self.spend("call", name=name, given=given)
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
            self.memo = given["text"]
            self.note("note", text=self.memo)
            return self.tell("The note is kept.")
        self.look()  # the window that `finish` speaks of has to be there still
        raise Stop("finish", given["statement"])

    def act(self, actions: list[dict]) -> list:
        """Does the actions in order, up to the first that is not done for certain. After them no key is down."""
        became = []
        try:
            for action in actions:
                self.in_time()
                self.used["actions"] += 1
                self.note("input", action=action)
                if action["do"] == "wait":
                    self.clock.sleep(min(action["ms"] / 1000, max(0.0, self.rest_of_time())))
                    outcome = DONE
                else:
                    outcome = self.window.do(action)
                    self.sent = self.sent or outcome != NOTHING
                self.note("became", outcome=outcome)
                became.append(outcome)
                if outcome != DONE:
                    break
            self.let_go()
            picture, closed = self.look(), ""
        except Exited as gone:
            self.come_back(gone)
            picture, closed = self.look(), " The program closed and is open again."
        became += [NOTHING] * (len(actions) - len(became))
        return self.tell("; ".join(f"{number} {outcome}" for number, outcome in enumerate(became, 1)) + "." + closed, picture)

    # -- the end --

    def played(self, talk: Callable[[], None]) -> dict:
        """Lets a channel play, which goes on until something is raised, and answers how the unit ended."""
        try:
            talk()
            end = Stop("driver error", "the channel stopped without a reason")
        except Stop as stop:
            end = stop
        except Exited as gone:
            self.opened, end = False, Stop("crash", f"exit code {gone.code}")
        except KeyboardInterrupt:
            end = Stop("interrupted")
        except Exception as error:
            end = Stop("driver error", repr(error))
        return self.end(end)

    def close(self) -> None:
        """Closes the program. One that has to be ended, or that ends with an error, has crashed."""
        opened, self.opened = self.opened, False
        found = self.window.close()
        self.note("closed", **found)
        if opened and (found["code"] or found["ended"]):
            raise Stop("crash", f"at the end: {found}")

    def seal(self) -> None:
        self.note("sealed", files=self.kept(self.evidence.files), journal=self.kept(self.evidence.journal))

    def end(self, stop: Stop) -> dict:
        """What has to happen however the unit ended: no key is down, the program has ended, and what it left is sealed. A step
        that fails does not keep the next one from its turn. The one end of the unit is then the first of its strongest: a stop
        of the run before all others, a fault of anything else before one of the solver, and `finish` last."""
        ends = [*self.ends, stop]
        for step, reason in ((self.let_go, "keys still down"), (self.close, "program still runs"),
                             (self.seal, "damaged evidence")) if self.started else ():
            try:
                step()
            except Stop as error:
                ends.append(error)
            except (Exception, KeyboardInterrupt) as error:
                ends.append(Stop(reason, repr(error)))
        end = max(ends, key=lambda one: (one.stops_run, {"finished": 0, "paused": 0, "solver": 1}.get(one.kind, 2)))
        pause = self.long and len(ends) == 1 and end.reason in PAUSES
        result = {"unit": self.name, "class": "paused" if pause else end.kind, "reason": end.reason,
                  "stops_run": end.stops_run and not pause, "note": end.note,
                  "also": [[one.reason, one.note] for one in ends if one is not end],
                  "used": self.used, "refused": self.refused, "minutes": round(self.seconds() / 60, 3)}
        try:
            return result | {"head": self.note("paused" if pause else "end", **result)}
        except Stop as late:  # nobody can trust the evidence, whatever else happened
            return result | {"class": late.kind, "reason": late.reason, "stops_run": True, "note": late.note, "head": None,
                             "also": [*result["also"], [end.reason, end.note]]}
