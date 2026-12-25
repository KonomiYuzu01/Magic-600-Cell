"""The driver of K2's solver-agent runs: it plays one unit, one task once with a fresh solver (packet.md, sections 2 to 6).

`play` holds the loop. What it needs from outside comes in as small interfaces, and this file opens no window, network or process.

The window, which step 2 builds. `seconds` bounds each call; one that takes longer raises `TimeoutError`. `Exited` says that the
program's process has ended, also if it did so before the call; without an input of the solver before it that is a crash. `Stop`
with a reason of REASONS says what else ends the unit.
- `open(seconds)` starts the program on the unit's own session folder, the first time and after each exit, with an empty clipboard
  and with the manifest's `practice_fixture`, where it has one, as what a practice copy is opened from. It answers the identity:
  a dict that equals the manifest's, with the id of the session as `session`.
- `read(seconds)` waits until the frame has settled and answers the dump that screen.py describes and checks. It raises
  `Stop("lost isolation")` if the program's list of files shows another folder than the unit's own.
- `do(action, version, seconds)` gives one input, once. The action is one of tools.json without `wait`, made exact on the dump of
  that `version`: a `click` has the number of a `row` in place of pane and text, and any other with a pane has points in the
  window's pixels, `x` and `y` and for a drag `to_x` and `to_y`, in place of the pane. If the newest dump has another version,
  the adapter sends nothing and answers "changed". Before each event of the input, the first one too, it checks that the
  process runs and that the program's window has the system's focus; if not, it lets go of every key and button, sends nothing
  more and answers "lost". A drag presses, moves and lets go; the control under the press keeps it, whatever comes above its
  way. Otherwise the answer is "done": RECEIPT holds this `outcome` and the `version` that it was given. After a
  `TimeoutError` or "lost" nobody knows how much arrived, and the driver never repeats it.
- `neutral(seconds)` lets go of every key and button that the adapter has pressed and answers those that are still down: `[]`. It
  works at any time, also after the program has ended.
- `close(seconds)` ends the program and answers CLOSED, once the process has really ended, and at once if it had before: its exit
  code, and whether it had `ended` before it was asked.

The rest:
- `journal(seen, count, seconds)` reads the durable journal and answers JOURNAL: the records after the first `seen` up to record
  number `count`, or up to its end if `count` is None or beyond it, and the position that it has read up to, in the form of the
  dump's. Receipts, frame rows and transactions are among the records. A record with a receipt has it as `receipt`, 8 characters
  or more. The one that confirms a save which the user asked for has the bare name of the file as `saved`; a file that the
  program writes for itself has none.
- `channel(name, messages, seconds)` sends one request for the unit `name` and answers (reply, booked) as `spend.send` does. It
  raises `spend.NoReply` only when the connection lost the request or its reply for certain, or when `seconds` are over, with
  `sent` set if the request may cost something. Whatever else it raises ends the run, because nobody knows then what is booked.
- `log(row)` appends one row and answers its digest (`Log`). Whatever it raises is damaged evidence. `clock` has `monotonic` and
  `sleep`, as the module `time` has.
- The caller keeps each result in the run's own record, a second `Log`. `read_log` proves a unit's log by the digest from there.

How an action is bound: its target has to be the same on the screen that the solver gave it for and on the one of this moment. For
a pointer that is the control under it with its pane, role, text, box and states, for a key the topmost pane and what has the
focus or is selected there. Within a list the screen after the action before is the one that counts: the driver looks once
between two actions, and `do` refuses every later version. If the target is another one, nothing is sent, the list ends, and
the solver gets the new screen.

A paid channel puts `name`, `messages` and TOOLS into a body and calls `spend.send`, and nothing else. A subscription channel fits
too: another program owns that conversation and calls the two tools on a small local server. The server's handler turns each call
into a reply with one `tool_use` block, puts it into a queue and waits. `channel` gives the waiting handler the user messages that
it has not passed on yet, as the tool's answer, and takes the next reply from the queue. A turn that ended without a call is a
reply with `end_turn`, and the reminder is the next user message. Such a channel books {"usd": 0, "stop": None, "scope": None}.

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
from collections import Counter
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
# Provisional until the measured unit (packet.md, section 4).
TEXT = 1_000  # characters in one `type`
LOST = 3  # requests in a row without a reply that a unit survives
PACE = 30  # seconds before the request after a lost one, and as many more for each further one
ANSWER = 60  # seconds in which the program has to answer, and which the cleaning up has after the unit's own time
TRIES = 3  # looks at a screen that is not where the journal is

RECEIPT = {"outcome": {"done", "changed", "lost"}, "version": int}
CLOSED = {"code": int, "ended": bool}
JOURNAL = {"journal": screen.POSITION, "rows": [dict]}
BOOKED = {"usd": (int, float), "stop": (str, screen.NONE), "scope": ({"unit", "run"}, screen.NONE)}
CALL = {"id": str, "name": str, "input": dict}
# What the start state says about itself. `named`, `history` and `practice_fixture`, which only a task with a practice copy has, are
# the fields of the fixture generator's record (fixtures.py). Names of one binding stand there with " and " between them.
MANIFEST = {"identity": dict, "size": [int], "services": [str], "history": int, "named": dict}
LISTED = "in the program's list"  # what the task says of a binding that names files

# What became of an action. The last four are refused and counted.
DONE, CHANGED, DOUBLE = "done", "the window changed first, so it was not done", "more than once in its pane"
HIDDEN, NAME, FILE, WAY = REFUSED = ("not on the screen", "it gives an inner name that the window does not show",
                                     "it gives a file that neither the goal names nor you saved",
                                     "it gives a path, a digest or the name of a unit")

# How a unit can end: its class (packet.md, section 7) and whether the whole run stops with it (section 6). The class of a unit
# that did not finish is a first one, until somebody has looked at it.
REASONS = {
    "finish": ("finished", False),
    "decisions used up": ("solver", False), "actions used up": ("solver", False), "minutes used up": ("solver", False),
    "two replies without a call": ("solver", False), "the solver closed the program": ("solver", False),
    "crash": ("product", False), "no answer from the program": ("product", False), "unclear commit": ("product", False),
    "refusal by the model": ("infrastructure", False), "no reply": ("infrastructure", False),
    "unusable reply": ("infrastructure", False), "unit stopped by the ledger": ("infrastructure", False),
    "unit cap reached": ("infrastructure", False),
    "unknown key": ("infrastructure", False), "lost focus": ("infrastructure", False), "wrong size": ("infrastructure", False),
    "missing service": ("infrastructure", False), "lost isolation": ("infrastructure", False),
    "incomplete evidence": ("infrastructure", False),
    "boundary breach": ("infrastructure", True), "sample data": ("infrastructure", True), "wrong identity": ("infrastructure", True),
    "damaged evidence": ("infrastructure", True), "budget refused": ("infrastructure", True),
    "run stopped by the ledger": ("infrastructure", True), "channel failure": ("infrastructure", True),
    "keys still down": ("infrastructure", True), "program still runs": ("infrastructure", True),
    "interrupted": ("infrastructure", True),
    "leaked private data": ("driver", True), "driver error": ("driver", False), "fixture": ("fixture", False),
}

TABLE = check.Table()
COMMANDS = re.compile(r"(?<![\w.])(?:%s)(?!\w|\.\w)" % "|".join(
    sorted(map(re.escape, TABLE.rows.keys() | TABLE.drafts), key=len, reverse=True)))
# What no text for a solver may hold, and so no solver may type: a path from a root, a drive or a home, or up; a digest; the name of
# a unit. "a: text", "file: text" and names with a slash inside are none of these.
PRIVATE = re.compile("|".join((
    solve_test.ROOTED.pattern,
    r"(?<!\w)[A-Za-z]:[^\s\\/:]*(?:[\\/]|\.[A-Za-z])",  # a drive without its root
    r"(?<![\w\\/:.])[\\/][^\\/\s]{2,}(?:[\\/]|\.\w)",  # a root without its drive; the \n of a program is none
    r"(?i:(?<!\w)file:\S)", r"(?<!\.)\.\.[\\/]", r"~[\\/]", r"[0-9a-fA-F]{64}", r"[a-z0-9-]+/M\d+/\d")))

# What a key writes into a field, without and with Shift, on a US keyboard.
SIGNS = {"Space": "  ", "Minus": "-_", "Equal": "=+", "Comma": ",<", "Period": ".>", "Slash": "/?", "Backslash": "\\|",
         "Semicolon": ";:", "Apostrophe": "'\"", "BracketLeft": "[{", "BracketRight": "]}", "QuoteLeft": "`~",
         **{chr(code): chr(code).lower() + chr(code) for code in range(65, 91)},
         **{digit: digit + sign for digit, sign in zip("0123456789", ")!@#$%^&*(")}}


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
    """A log: a new file that is only appended to. Each line holds the digest of the line before in `before`."""

    def __init__(self, path: Path) -> None:
        self.path, self.size, self.before = path, 0, ""
        path.touch(exist_ok=False)

    def __call__(self, row: dict) -> str:
        line = (json.dumps({"before": self.before, **row}) + "\n").encode("ascii")
        if self.path.stat().st_size != self.size:
            raise Stop("damaged evidence", "somebody else wrote to the log")
        with open(self.path, "ab") as file:
            file.write(line)
            file.flush()
            os.fsync(file.fileno())
        self.size, self.before = self.size + len(line), hashlib.sha256(line).hexdigest()
        return self.before


def read_log(path: Path, digest: str | None) -> tuple[list[dict], str]:
    """The rows of a unit's log, and whether it is "complete" or "interrupted". `digest` is the `log` of the unit's result as the
    run's own record holds it. Only with it is a log complete: from its one first row to its one end, with nothing changed. A log
    without a digest in the run's record is one whose driver died, and it proves nothing about its end."""
    rows, before = [], ""
    try:
        for line in path.read_bytes().splitlines(keepends=True):
            rows.append(json.loads(line))
            if rows[-1]["before"] != before or not line.endswith(b"\n"):
                raise ValueError(f"line {len(rows)} does not follow the one before")
            before = hashlib.sha256(line).hexdigest()
        kinds = [row["kind"] for row in rows]
        if digest is not None and before != digest:
            raise ValueError("its last line is not the one in the run's record")
        if kinds.count("unit") != 1 or kinds[0] != "unit" or "end" in kinds[:-1] or digest is not None and kinds[-1] != "end":
            raise ValueError("it has not one first row and one end")
    except (ValueError, KeyError, TypeError) as error:
        raise Stop("damaged evidence", str(error)) from None
    return rows, "interrupted" if digest is None else "complete"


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


def wrong(action: dict, held: list[str]) -> str | None:
    """Why this action is not allowed on any screen, or None. `held` is kept up to date with the keys that are down after it."""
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
    if PRIVATE.search(text):
        return "gives a path, a digest or the name of a unit"
    if not all(0 <= action[name] <= 1 for name in ("x", "y", "to_x", "to_y") if name in action):
        return "points outside its pane"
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
    return "a held key is not released in the list" if held else None


def written(action: dict, held: list[str], clipboard: str) -> str:
    """The characters that an action puts into the field with the focus."""
    if action["do"] == "type":
        return action["text"]
    if action["do"] not in ("press", "hold"):
        return ""
    key, down = action["key"], {*held, *action.get("with", ())}
    if key == "V" and "Ctrl" in down or key == "Insert" and "Shift" in down:
        return clipboard
    return "" if down & {"Ctrl", "Alt"} else SIGNS.get(key, ("", ""))["Shift" in down]


def marks(text: str) -> Counter:
    """The inner names and the private texts in a text."""
    return Counter(COMMANDS.findall(text)) + Counter(one[0] for one in PRIVATE.finditer(text))


def inner_names(rows: list[dict], but: int | None = None) -> set[str]:
    """The inner names that the rows show, without the row `but`."""
    return set(COMMANDS.findall("\n".join(row["text"] for number, row in enumerate(rows) if number != but)))


def unfit(value: str, field: dict, files: set[str], whole: bool = True) -> str | None:
    """Why a field may not hold this value, or not yet if it is not the `whole` one, or None. An inner name has to be one that the
    field may keep (`known`), or one that another row shows now (`beside`)."""
    over = marks(value) - field["known"]
    if any(map(PRIVATE.search, over)) or field["kind"] == "save" and set(value) & set("/\\:"):
        return WAY
    if set(over) - field["beside"]:
        return NAME
    if field["kind"] == "open" and value and not (value in files if whole else any(one.startswith(value) for one in files)):
        return FILE
    return None


def spot(shown: dict, label: str, x: float, y: float) -> tuple[list[int], list[dict]] | None:
    """A point of a pane whose sides are 1 long: its pixel, always one of the pane's own, and the controls under it. None if there
    is no such pane, or if another one covers the point."""
    if label not in shown["panes"]:
        return None
    left, top, right, bottom = shown["panes"][label]
    at = [left + min(int(x * (right - left)), right - left - 1), top + min(int(y * (bottom - top)), bottom - top - 1)]

    def under(box: list[int]) -> bool:
        return box[0] <= at[0] < box[2] and box[1] <= at[1] < box[3]
    if next(name for name, box in shown["panes"].items() if under(box)) != label:
        return None
    return at, [row for row in shown["rows"] if row["pane"] == label and row["role"] != "text" and under(row["box"])]


def stage(shown: dict) -> tuple[str, list[dict]]:
    """Where a key goes: the topmost pane, and what has the focus or is selected in the pane with the focus."""
    top = next(iter(shown["panes"]))
    pane = next((row["pane"] for row in shown["rows"] if "focus" in row["states"]), top)
    return top, [row for row in shown["rows"] if row["pane"] == pane and {"focus", "selected"} & set(row["states"])]


def bound(action: dict, seen: dict, now: dict) -> tuple[str | None, dict, list[dict]]:
    """One action, given for the screen `seen`, on the one of this moment: why it has no target or another one, or None, what the
    window gets, and the controls that a pointer uses."""
    if action["do"] == "click":
        under = [row for row in seen["rows"] if (row["pane"], row["text"]) == (action["pane"], action["text"])]
        under = [row for row in under if row["role"] != "text"] or under  # a control before a text that says the same
        if len(under) != 1:
            return DOUBLE if under else HIDDEN, action, []
        if now["rows"].count(under[0]) != 1:
            return CHANGED, action, []
        return None, {"do": "click", "button": action["button"], "row": now["rows"].index(under[0])}, under
    if "pane" not in action:
        return None if stage(seen) == stage(now) else CHANGED, action, []
    ends = [(action.get("x", 0.5), action.get("y", 0.5)), *([(action["to_x"], action["to_y"])] if action["do"] == "drag" else [])]
    then, there = ([spot(one, action["pane"], *end) for end in ends] for one in (seen, now))
    if None in then:
        return HIDDEN, action, []
    if then != there:
        return CHANGED, action, []
    pixels = zip(("x", "y", "to_x", "to_y"), (pixel for at, _ in there for pixel in at))
    return None, {name: value for name, value in action.items() if name != "pane"} | dict(pixels), \
        there[0][1] if action["do"] != "scroll" else []


def aim(action: dict, seen: dict, now: dict, files: set[str], held: list[str]) -> tuple[str | None, dict]:
    """Why an action is not done, or None, and what the window gets. `files` are the names of files that the unit may give."""
    why, sent, used = bound(action, seen, now)
    if why:
        return why, action
    rows, fields, key = now["rows"], now["fields"], action.get("key")
    focus = next((number for number, row in enumerate(rows) if "focus" in row["states"]), None)
    new = written(action, held, now["clipboard"])
    if new:
        field = next((field for field in fields if field["row"] == focus), None)
        why = unfit(new, {"kind": "text", "known": Counter(), "beside": field["beside"] if field else inner_names(rows)}, files)
        if field and not why:
            why = unfit(field["value"][:field["start"]] + new + field["value"][field["end"]:], field, files, whole=False)
        if why:
            return why, action
    if key in ("Enter", "Space") and action["do"] != "release":
        used = [{"pane": next(iter(now["panes"])), "role": "text"} if focus is None else rows[focus]]
    chosen = {row["text"] for row in used if row["role"] == "file"}
    # Enter, and a button, submit all fields of their pane, and without a name in them the files that are selected there.
    if used and (key == "Enter" or any(row["role"] == "button" for row in used)):
        given = [field for field in fields if rows[field["row"]]["pane"] == used[0]["pane"]]
        why = next(filter(None, (unfit(field["value"], field, files) for field in given)), None)
        if why:
            return why, action
        if not any(field["kind"] == "open" and field["value"] for field in given):
            chosen |= {row["text"] for row in rows if row["pane"] == used[0]["pane"] and row["role"] == "file"
                       and {"focus", "selected"} & set(row["states"])}
    return FILE if chosen - files else None, sent


# ---- what goes out -----------------------------------------------------------------------------------------------------

def texts(value: object):
    """Every text in a JSON value."""
    if isinstance(value, str):
        yield value
    elif isinstance(value, dict):
        yield from texts([*value, *value.values()])
    elif isinstance(value, list):
        for one in value:
            yield from texts(one)


def opening(task: dict, cards: str, manifest: dict) -> tuple[str, set[str]]:
    """The prompt with its three places filled, and the files that the task names. The names of the start state stand on lines of
    their own under the brief."""
    where = screen.unlike({name: manifest.get(name) for name in MANIFEST}, MANIFEST, "manifest")
    view, named = check.solver_view(task), manifest.get("named")
    wanted, files = view.get("named", {}), set()
    if where or not manifest["services"] or not isinstance(manifest["identity"].get("session"), str) or set(named) != set(wanted) \
            or isinstance(manifest.get("practice_fixture"), str) != ("practice copy" in view["brief"]):
        raise Stop("fixture", where or "the start state does not say what it has to")
    brief = view["brief"] + ("\n" if named else "")
    for name, what in wanted.items():
        text = named[name]
        if not (isinstance(text, str) and text.isprintable() and 0 < len(text) <= TEXT):
            raise Stop("fixture", f"{name} has no name that a person can read")
        if LISTED in what:
            parts = text.split(" and ")
            if len(set(parts)) != {"a": 1, "two": 2}.get(what.split()[0], max(2, len(parts))):
                raise Stop("fixture", f"{name} is not {what}")
            files.update(parts)
        brief += f"{name}: {text}\n"
    places = {"{brief}": brief, "{cards of your level}": cards or "No prior lessons", "{n}": str(manifest["history"])}
    prompt = re.sub("|".join(map(re.escape, places)), lambda place: places[place[0]], check.marked(MESSAGES, "prompt"))
    if COMMANDS.search(prompt):  # nothing is on the screen yet
        raise Stop("leaked private data", "the prompt holds an inner name")
    return prompt, files


# ---- one unit ----------------------------------------------------------------------------------------------------------

class Unit:
    """One unit while it is played. Every method either comes back or ends the unit with an exception."""

    def __init__(self, name, task, cards, manifest, window, channel, journal, log, clock) -> None:
        self.name, self.task, self.cards, self.manifest = name, task, cards, manifest
        self.window, self.channel, self.journal, self.log, self.clock = window, channel, journal, log, clock
        self.began = clock.monotonic()
        self.deadline = float("inf")
        self.started = self.gone = False  # the window may be open; the program's process was seen to end
        self.closed: dict | None = None  # what `close` answered
        self.ends: list[Stop] = []  # why the unit ends, where something else may still fail before it does
        self.used = {"decisions": 0, "actions": 0}
        self.refused = 0  # lists and actions that the solver may not have
        self.silent = 0  # replies without a call in a row
        self.usd, self.unbooked = 0.0, 0  # what the replies cost, and the requests whose cost only the ledger knows
        self.said: list = []  # every part that the driver wrote
        self.messages: list[str] = []  # each as the JSON text that it was first sent as
        self.told: dict | None = None  # the limits that the solver was given last
        self.rows: list | None = None  # the screen that the solver has seen last
        self.seen: dict | None = None  # the whole of that dump, until the unit has done something
        self.sent = False  # the unit has given an input since then
        self.held: list[str] = []
        self.fields: dict = {}  # for each field `known` and `beside` (unfit) at the last look
        self.files: set[str] = set()  # those that the task names, and those that the solver saved
        self.position: dict = {"count": 0}  # how far the journal was read
        self.receipts: set[str] = set()
        self.facts: dict | None = None  # the state on screen and the practice copy, as they were logged last

    def note(self, kind: str, **fields) -> str:
        try:
            return self.log({"kind": kind, "at": round(self.clock.monotonic() - self.began, 3), **fields})
        except Exception as error:
            raise error if isinstance(error, Stop) else Stop("damaged evidence", f"a row of the log: {error!r}") from None

    def run(self) -> None:
        canonical = json.dumps(self.manifest, sort_keys=True, separators=(",", ":")).encode("utf-8")
        self.note("unit", unit=self.name, task=self.task["id"], manifest=self.manifest,
                  manifest_digest=hashlib.sha256(canonical).hexdigest(), tools=TOOLS)
        paid = spend.UNIT.fullmatch(self.name)
        if not paid or paid[1] != self.task["id"]:
            raise Stop("driver error", "the unit's name and its task are not one")
        prompt, self.files = opening(self.task, self.cards, self.manifest)
        self.open()
        self.deadline = self.clock.monotonic() + 60 * self.task["limits"]["minutes"]
        self.say(prompt, self.observation([]))
        while True:
            self.turn()

    def seconds(self, most: float = ANSWER) -> float:
        """How long the next step may take: `most`, or what is left of the unit's time."""
        return max(0.0, min(most, self.deadline - self.clock.monotonic()))

    def in_time(self) -> None:
        if self.clock.monotonic() >= self.deadline:
            raise Stop("minutes used up")

    def left(self) -> dict:
        limits = self.task["limits"]
        return {name: limits[name] - used for name, used in self.used.items()} | {"minutes": int(self.seconds(float("inf"))) // 60}

    # -- the window and the journal --

    def open(self) -> None:
        self.started, self.gone = True, False
        identity = self.window.open(self.seconds())
        self.note("open", identity=identity)
        if identity != self.manifest["identity"]:
            raise Stop("wrong identity")
        self.rows = None

    def read_journal(self, count: int | None = None) -> None:
        """Reads the journal on, up to record `count` or to its end, into the log. A file that a receipt confirms as saved is the
        solver's from then on; the records that the start state brought confirm none."""
        seen = self.position["count"]
        found = self.journal(seen, count, self.seconds())
        if screen.unlike(found, JOURNAL, "journal") or screen.bad(found["journal"]) or not all(map(self.sound, found["rows"])) \
                or found["journal"]["count"] != seen + len(found["rows"]):
            raise Stop("damaged evidence", "the journal, or a receipt in it, has another form")
        if found["journal"] != self.position:
            self.note("journal", **found)
        self.receipts.update(row["receipt"] for row in found["rows"] if "receipt" in row)
        if "digest" in self.position:
            self.files.update(row["saved"] for row in found["rows"] if "saved" in row)
        self.position = found["journal"]

    @staticmethod
    def sound(row: dict) -> bool:
        """Whether a record's receipt, if it has one, can be one. Only a receipt confirms a save."""
        receipt = row.get("receipt")
        if "receipt" in row and not (isinstance(receipt, str) and len(receipt) >= 8):
            return False
        return "saved" not in row or bool(receipt and row["saved"]) and isinstance(row["saved"], str)

    def look(self, reason: str = "damaged evidence") -> dict:
        """The window as it is now, under its public names. The journal is read up to exactly the place that the screen shows, and
        has to be at the same one; if the two never agree, `reason` ends the unit."""
        for _ in range(TRIES):
            raw = self.window.read(self.seconds())
            why = screen.fault(raw, self.manifest)
            if why:
                raise Stop(*why)
            place = raw["private"]["journal"]
            if place["count"] >= self.position["count"]:
                self.read_journal(place["count"])
                if place == self.position:
                    break
        else:
            raise Stop(reason, "the screen and the journal are not at the same place")
        facts = {name: raw["private"][name] for name in ("state", "practice")}
        if facts != self.facts:
            self.note("state", **facts)
            self.facts = facts
        shown = screen.public(raw, self.files)
        for field in shown["fields"]:
            # It may keep what it held at the last look, and what came in while another row showed it. What stands in a document
            # when it is opened is the program's.
            inside = marks(field["value"])
            known, beside = self.fields.get(field["name"], (inside if field["kind"] == "document" else Counter(), ()))
            field["known"] = inside & (known | Counter({name: inside[name] for name in beside}))
            field["beside"] = inner_names(shown["rows"], field["row"])
            self.fields[field["name"]] = field["known"], field["beside"]
        return shown

    def one(self, action: dict) -> str:
        """Does one action at most once, and answers what became of it."""
        if action["do"] == "wait":
            self.clock.sleep(self.seconds(action["ms"] / 1000))
            self.seen = None
            return DONE
        now = self.look()
        why, sent = aim(action, self.seen or now, now, self.files, self.held)
        if why:
            return why
        self.in_time()
        self.seen, self.sent = None, True
        try:
            receipt = self.window.do(sent, now["version"], self.seconds())
        except TimeoutError:
            return self.unclear()
        if screen.unlike(receipt, RECEIPT, "receipt") or receipt["version"] != now["version"]:
            raise Stop("damaged evidence", f"the receipt of an input is {receipt!r}")
        return {"done": DONE, "changed": CHANGED}.get(receipt["outcome"]) or self.unclear()

    def unclear(self) -> str:
        """After an input of which nobody knows how much arrived: the journal says what the program did, and the screen has to come
        to the same place. The input itself is never sent again."""
        before = self.facts["state"]
        try:
            self.read_journal()
            self.look("unclear commit")
        except TimeoutError:
            raise Stop("unclear commit", "the journal or the screen does not answer") from None
        return "it is not certain that all of it arrived, and the puzzle's state is " + (
            "the same" if self.facts["state"] == before else "a new one")

    def act(self, actions: list[dict], outcomes: list[str]) -> None:
        """Does the actions in order, up to the first that is not done. After them no key is down."""
        for action in actions:
            self.in_time()
            self.used["actions"] += 1
            self.note("action", action=action)
            if action["do"] == "hold":  # before it is sent: from then on the key may be down
                self.held.append(action["key"])
            outcome = self.one(action)
            if action["do"] == "release":
                self.held.remove(action["key"])
            self.note("outcome", outcome=outcome)
            outcomes.append(outcome)
            if outcome != DONE:
                self.refused += outcome in REFUSED
                break
        self.let_go()

    def let_go(self) -> None:
        """No key or button is down after this, or the run stops: it would act in whatever gets the focus next."""
        down = self.window.neutral(self.seconds())
        if down != []:
            raise Stop("keys still down", repr(down))
        self.held = []

    def come_back(self, gone: Exited) -> None:
        """Opens the program again after a clean exit that an input of the solver brought, if the brief asks to close it."""
        self.gone = True
        self.note("exit", code=gone.code)
        self.let_go()
        if gone.code or not self.sent:
            raise Stop("crash", f"exit code {gone.code}")
        if "close the program" not in self.task["brief"]:
            raise Stop("the solver closed the program")
        self.open()

    def close(self) -> None:
        found = self.window.close(self.seconds())
        if screen.unlike(found, CLOSED, "close"):
            raise Stop("program still runs", f"it answers {found!r}")
        self.closed = found

    def seal(self) -> None:
        self.note("closed", found=self.closed)
        self.read_journal()

    def shut(self) -> list[Stop]:
        """What has to happen at the end, however the unit ended, in a time of its own: no key is down, the program has ended, and
        the journal's last records are in the log. It answers what went wrong: a step that does not confirm its part counts as
        not done."""
        found = []
        self.deadline = self.clock.monotonic() + ANSWER
        for step, reason in ((self.let_go, "keys still down"), (self.close, "program still runs"),
                             (self.seal, "damaged evidence")) if self.started else ():
            try:
                step()
            except (Exception, KeyboardInterrupt) as error:
                if isinstance(error, Stop) and error.reason != reason:
                    found.append(error)
                found.append(Stop(reason, repr(error)))
        if self.closed and not self.gone and (self.closed["code"] or self.closed["ended"]):
            found.append(Stop("crash", f"at the end: {self.closed}"))
        return found

    # -- the conversation --

    def guard(self) -> None:
        """The one look at everything that the driver wrote, right before it goes out: no path, digest, unit or receipt does,
        wherever it stands. What the solver itself wrote goes back as it is, and tells it nothing new."""
        for one in texts(self.said):
            if PRIVATE.search(one) or any(receipt in one for receipt in self.receipts):
                raise Stop("leaked private data", "a text for the solver holds a path, a digest, a unit or a receipt")

    def say(self, *parts: object, calls: list[dict] | None = None, bad: bool = False) -> None:
        """Adds the parts, each a text or a JSON value, or the one part as the answer to every call. Each call gets one, because
        the API takes no conversation in which one has none."""
        self.said += parts
        self.told = next((part["left"] for part in parts if isinstance(part, dict)), self.told)
        said = [part if isinstance(part, str) else screen.dumps(part) for part in parts]
        blocks = [{"type": "text", "text": one} for one in said] if calls is None else \
            [{"type": "tool_result", "tool_use_id": call["id"], "content": said[0], "is_error": bad} for call in calls]
        message = {"role": "user", "content": blocks}
        self.note("said", message=message)
        self.messages.append(screen.dumps(message))

    def observation(self, outcomes: list[str]) -> dict:
        self.seen, self.sent = self.look(), False
        before, self.rows = self.rows, screen.rows(self.seen)
        return {"outcomes": outcomes, "left": self.left(), **screen.observation(before, self.rows)}

    def nothing_done(self, why: str) -> dict:
        return {"refused": f"{why}; nothing was done", "left": self.left()}

    def ask(self) -> dict:
        """The next reply. A request that was lost for certain is followed by a new one, later. Each request ends with the limits
        that hold when it is sent; what was said before stays as it is. What a reply cost, and what the ledger stops, counts
        before anybody logs or reads the reply."""
        for lost in range(1, LOST + 2):
            if self.told != self.left():
                self.say({"left": self.left()})
            self.guard()
            messages = [json.loads(message) for message in self.messages]
            self.in_time()
            try:
                reply, booked = self.channel(self.name, messages, self.seconds(float("inf")))
            except spend.NoReply as error:
                self.unbooked += error.sent
                self.note("no reply", error=repr(error), sent=error.sent)
                if lost <= LOST:
                    self.clock.sleep(self.seconds(PACE * lost))
                continue
            except spend.Refused as error:
                self.unbooked += error.sent
                raise Stop("unit cap reached" if isinstance(error, spend.UnitCap) else "budget refused", str(error)) from None
            except (Exception, KeyboardInterrupt) as error:
                self.unbooked += 1
                raise error if isinstance(error, KeyboardInterrupt) else Stop("channel failure", repr(error)) from None
            self.used["decisions"] += 1
            if screen.unlike(booked, BOOKED, "booked") or (booked["stop"] is None) != (booked["scope"] is None):
                self.unbooked += 1
                self.ends.append(Stop("channel failure", "nobody knows what the reply cost, or what it stops"))
            else:
                self.usd += booked["usd"]
                if booked["scope"]:
                    self.ends.append(Stop(f"{booked['scope']} stopped by the ledger", booked["stop"]))
            self.note("reply", reply=reply, booked=booked)
            if self.ends:
                raise self.ends.pop()
            return reply if isinstance(reply, dict) else {}
        raise Stop("no reply", f"{LOST + 1} requests in a row")

    def turn(self) -> None:
        """One decision."""
        for name, left in self.left().items():
            if name in self.used and left <= 0:
                raise Stop(f"{name} used up")
        reply = self.ask()
        self.in_time()
        why, content = reply.get("stop_reason"), reply.get("content")
        silent, self.silent = self.silent, 0
        # These three are thrown away, and nobody looks at what they hold.
        if why == "refusal":
            raise Stop("refusal by the model")
        if why == "schema_enforcement_failed":  # the next request has the same messages and the new limits
            return
        if why in ("max_tokens", "model_context_window_exceeded"):
            return self.say(self.nothing_done("your reply was cut off"))
        if not isinstance(content, list) or not all(isinstance(one, dict) and isinstance(one.get("type"), str) for one in content):
            raise Stop("unusable reply", f"{why} without content")
        calls = [block for block in content if block["type"] == "tool_use"]
        if why not in ("tool_use", "end_turn") or (why == "tool_use") != bool(calls) or \
                screen.unlike([{name: call.get(name) for name in CALL} for call in calls], [CALL], "calls"):
            raise Stop("unusable reply", f"{why} with {len(calls)} calls")
        bad = self.unfit(calls) if calls else None
        if calls and not bad and calls[0]["name"] == "finish":
            self.look()  # the window that it speaks of has to be there still, and the right one
            raise Stop("finish", calls[0]["input"]["statement"])
        if content:
            self.messages.append(screen.dumps({"role": "assistant", "content": content}))
        if not calls:
            self.silent = silent + 1
            if self.silent == 2:
                raise Stop("two replies without a call")
            return self.say(check.marked(MESSAGES, "reminder"))
        if bad:
            self.refused += 1
            return self.say(self.nothing_done(bad), calls=calls, bad=True)
        outcomes: list[str] = []
        try:
            self.act(calls[0]["input"]["actions"], outcomes)
            seen = self.observation(outcomes)
        except Exited as gone:
            self.come_back(gone)
            seen = self.observation([*outcomes, "the program closed and is open again"])
        self.say(seen, calls=calls)

    def unfit(self, calls: list[dict]) -> str | None:
        """Why nothing of the reply's calls is done, or None."""
        if len(calls) > 1:
            return "a reply has one call"
        name, given = calls[0]["name"], calls[0]["input"]
        if name not in SCHEMAS:
            return "there is no such tool"
        return misfit(given, SCHEMAS[name], SCHEMAS[name].get("$defs", {}), "the input") or (
            refusal(given["actions"], self.left()["actions"]) if name == "act" else None)

    def ended(self, ends: list[Stop], log: bool = True) -> dict:
        """The one end of the unit: the first of its strongest, where a stop of the run is stronger than one of the unit, and
        that is stronger than `finish`."""
        end = max(ends, key=lambda one: (one.stops_run, one.reason != "finish"))
        result = {"unit": self.name, "class": end.kind, "reason": end.reason, "stops_run": end.stops_run, "note": end.note,
                  "also": [[one.reason, one.note] for one in ends if one is not end], "used": self.used, "refused": self.refused,
                  "usd": round(self.usd, 9), "unbooked": self.unbooked}
        return result | {"log": self.note("end", **result) if log else None}


def play(name: str, task: dict, cards: str, manifest: dict, window, channel, journal, log, clock=time) -> dict:
    """Plays the unit `name` (`<run>/<task>/<number>`) and answers how it ended: one class and one reason. `cards` is the text of
    cards.py. `manifest` holds the fields of MANIFEST and whatever else the log should hold."""
    unit = Unit(name, task, cards, manifest, window, channel, journal, log, clock)
    try:
        unit.run()
    except Stop as stop:
        end = stop
    except Exited as gone:
        unit.gone, end = True, Stop("crash", f"exit code {gone.code}")
    except TimeoutError as error:
        end = Stop("minutes used up" if clock.monotonic() >= unit.deadline else "no answer from the program", repr(error))
    except KeyboardInterrupt:
        end = Stop("interrupted")
    except Exception as error:
        end = Stop("driver error", repr(error))
    ends = [*unit.ends, end, *unit.shut()]
    try:
        return unit.ended(ends)
    except Stop as late:  # the log itself is damaged, and so the unit has no other end
        return unit.ended([*ends, late], log=False)
