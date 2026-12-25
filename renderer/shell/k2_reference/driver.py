"""The driver of K2's solver-agent runs: it plays one unit, one task once with a fresh solver (packet.md, sections 2 to 6).

`play` holds the loop. What it needs from outside comes in as small interfaces, and this file opens no window, network or process.

The window, which step 2 builds. `seconds` bounds each call; one that takes longer raises `TimeoutError`. `Exited` says that the
program's process has ended, and `Stop` with a reason of REASONS says what else ends the unit.
- `open(seconds)` starts the program on the unit's own session folder, the first time and after each exit, with an empty
  clipboard, and answers its identity: a dict that equals the manifest's, with the id of the open session as `session`.
- `read(seconds)` waits until the frame has settled and answers the dump that screen.py describes and checks.
- `do(action, version, seconds)` gives one input, once. The action is one of tools.json without `wait`; its `pane` is the number of
  a pane in the dump of that `version`, and a `click` has the number of a `row` in place of pane and text. At the moment of
  input the adapter looks again: is the program's window in the foreground, and is the dump still that version? If not, it
  sends nothing. It answers RECEIPT: `outcome` is "done" or "changed" (nothing was sent), `version` the one that it was given,
  `foreground` what it saw. After a `TimeoutError` nobody knows whether the input arrived, and the driver never repeats it.
- `neutral()` lets go of every key and button that the adapter has pressed and answers those that are still down: `[]`. It works
  at any time, also after the program has ended.
- `close(seconds)` ends the program and answers the exit code, once the process has really ended, and at once if it had before.

The rest:
- `journal(seen)` reads the durable journal and answers JOURNAL: the head's digest and revision, and the records after the first
  `seen`, with receipts (as `receipt`, 8 characters or more), frame rows and transactions among them.
- `channel(name, messages, seconds)` sends one request for the unit `name` and answers (reply, booked) as `spend.send` does. It
  raises `spend.NoReply` only when the connection lost the request or its reply for certain, or when `seconds` are over. Whatever
  else it raises ends the run, because nobody knows then what is booked.
- `log(row)` appends one row and answers its digest (`Log`). `clock` has `monotonic` and `sleep`, as the module `time` has.
- The caller keeps each result in the run's own record, a second `Log`. `read_log` proves a unit's log by the digest from there.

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
ANSWER = 60  # seconds in which the program has to answer
TRIES = 3  # looks at a window that changes before the input is sent

RECEIPT = {"outcome": {"done", "changed"}, "version": int, "foreground": bool}
JOURNAL = {"head": screen.BOUND, "rows": [dict]}
BOOKED = {"usd": (int, float), "stop": (str, type(None)), "scope": ({"unit", "run"}, type(None))}
# What the start state says about itself. `named` and `files` are assumed to be the fixture generator's record: a text, or a list
# of texts, for each name of the task, and the bare names of the files that the program's list shows.
MANIFEST = {"identity": dict, "size": [int], "services": [str], "history": int, "named": dict, "files": [str]}

# What became of an action. The last four are refused and counted.
DONE, CHANGED, DOUBLE = "done", "the window changed first, so it was not done", "more than once in its pane"
HIDDEN, NAME, FILE, WAY = REFUSED = ("not on the screen", "it gives an inner name that the window does not show",
                                     "it gives a file that neither the goal names nor you made", "it gives a path")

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
PATH = re.compile(solve_test.ROOTED.pattern + r"|\.\.[\\/]|~[\\/]|\bfile:")
DIGEST = re.compile(r"[0-9a-fA-F]{64}")
INNER = re.compile(r"\w[.:_]\w")  # in the label of a pane

# What a key writes into a field, without and with Shift, on a US keyboard; and the keys that only edit.
SIGNS = {"Space": "  ", "Minus": "-_", "Equal": "=+", "Comma": ",<", "Period": ".>", "Slash": "/?", "Backslash": "\\|",
         "Semicolon": ";:", "Apostrophe": "'\"", "BracketLeft": "[{", "BracketRight": "]}", "QuoteLeft": "`~",
         **{chr(code): chr(code).lower() + chr(code) for code in range(65, 91)},
         **{digit: digit + sign for digit, sign in zip("0123456789", ")!@#$%^&*(")}}
EDITING = {"Backspace", "Delete", "Left", "Right", "Up", "Down", "Home", "End", "Escape", "Shift", "Ctrl", "Alt"}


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
    if PATH.search(text):
        return "gives a path"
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


def written(action: dict, held: list[str]) -> str:
    """The characters that an action puts into the field with the focus."""
    if action["do"] == "type":
        return action["text"]
    down = {*held, *action.get("with", ())}
    if action["do"] not in ("press", "hold") or down & {"Ctrl", "Alt"}:
        return ""
    return SIGNS.get(action["key"], ("", ""))["Shift" in down]


def aim(action: dict, raw: dict, files: set[str], held: list[str]) -> tuple[str | None, dict]:
    """One action against the screen as it is now: why it is not done, or None, and what the window gets. `files` are the names
    that the unit may give."""
    rows, panes = raw["rows"], raw["panes"]
    if "pane" in action:
        at = next((number for number, pane in enumerate(panes) if pane["label"] == action["pane"]), None)
        if at is None:
            return HIDDEN, action
        if action["do"] == "click":
            hits = [number for number, row in enumerate(rows) if row["pane"] == at and row["text"] == action["text"]]
            if len(hits) != 1:
                return DOUBLE if hits else HIDDEN, action
            action = {"do": "click", "button": action["button"], "row": hits[0]}
        else:
            left, top, right, bottom = panes[at]["box"]
            x, y = left + action.get("x", 0.5) * (right - left), top + action.get("y", 0.5) * (bottom - top)
            if any(box[0] <= x < box[2] and box[1] <= y < box[3] for box in (pane["box"] for pane in panes[:at])):
                return HIDDEN, action
            action = action | {"pane": at}
    fields, new = raw["private"]["fields"], written(action, held)
    if new:
        field = next((one for one in fields if "focus" in rows[one["row"]]["states"]),
                     {"value": "", "start": 0, "end": 0, "kind": "text"})
        before = field["value"]
        after = before[:field["start"]] + new + before[field["end"]:]
        if set(COMMANDS.findall(f"{new}\n{after}")) - set(COMMANDS.findall("\n".join([before, *(row["text"] for row in rows)]))):
            return NAME, action
        if PATH.search(after) and not PATH.search(before) or field["kind"] != "text" and set(after) & set("/\\:"):
            return WAY, action
        if field["kind"] == "open" and not any(name.startswith(after) for name in files):
            return FILE, action
    elif action["do"] not in ("scroll", "release") and action.get("key") not in EDITING:
        if any(field["kind"] == "open" and field["value"] not in {"", *files} for field in fields):
            return FILE, action
    return None, action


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


def opening(task: dict, cards: str, manifest: dict) -> str:
    """The prompt with its three places filled. The names of the start state stand on lines of their own under the brief."""
    where = screen.unlike({name: manifest.get(name) for name in MANIFEST}, MANIFEST, "manifest")
    view, named = check.solver_view(task), manifest.get("named")
    wanted = view.get("named", {})
    if where or not manifest["services"] or not isinstance(manifest["identity"].get("session"), str) or set(named) != set(wanted):
        raise Stop("fixture", where or "the start state does not say what it has to")
    brief = view["brief"] + ("\n" if named else "")
    for name, what in wanted.items():
        parts = named[name] if isinstance(named[name], list) else [named[name]]
        if not parts or not all(isinstance(part, str) and part.isprintable() and 0 < len(part) <= 200 for part in parts):
            raise Stop("fixture", f"{name} has no name that a person can read")
        if "in the program's list" in what and not set(parts) <= set(manifest["files"]):
            raise Stop("fixture", f"{name} is not in the program's list")
        brief += f"{name}: {', '.join(parts)}\n"
    places = {"{brief}": brief, "{cards of your level}": cards or "No prior lessons", "{n}": str(manifest["history"])}
    prompt = re.sub("|".join(map(re.escape, places)), lambda place: places[place[0]], check.marked(MESSAGES, "prompt"))
    if COMMANDS.search(prompt):  # nothing is on the screen yet
        raise Stop("leaked private data", "the prompt holds an inner name")
    return prompt


# ---- one unit ----------------------------------------------------------------------------------------------------------

class Unit:
    """One unit while it is played. Every method either comes back or ends the unit with an exception."""

    def __init__(self, name, task, cards, manifest, window, channel, journal, log, clock) -> None:
        self.name, self.task, self.cards, self.manifest = name, task, cards, manifest
        self.window, self.channel, self.journal, self.log, self.clock = window, channel, journal, log, clock
        self.began = clock.monotonic()
        self.deadline = float("inf")
        self.started = False  # the window may be open
        self.code: int | None = None  # the program's exit code, once it has ended for good
        self.used = {"decisions": 0, "actions": 0}
        self.refused = 0  # lists and actions that the solver may not have
        self.silent = 0  # replies without a call in a row
        self.usd, self.unbooked = 0.0, 0  # what the replies cost, and the requests whose cost only the ledger knows
        self.messages: list[str] = []  # each as the JSON text that it was first sent as
        self.told: dict | None = None  # the limits that the solver was given last
        self.rows: list | None = None  # the screen that the solver has seen last
        self.held: list[str] = []
        self.head: dict | None = None  # the journal's
        self.records, self.receipts = 0, set()

    def note(self, kind: str, **fields) -> str:
        return self.log({"kind": kind, "at": round(self.clock.monotonic() - self.began, 3), **fields})

    def run(self) -> None:
        canonical = json.dumps(self.manifest, sort_keys=True, separators=(",", ":")).encode("utf-8")
        self.note("unit", unit=self.name, task=self.task["id"], manifest=self.manifest,
                  manifest_digest=hashlib.sha256(canonical).hexdigest(), tools=TOOLS)
        paid = spend.UNIT.fullmatch(self.name)
        if not paid or paid[1] != self.task["id"]:
            raise Stop("driver error", "the unit's name and its task are not one")
        prompt = opening(self.task, self.cards, self.manifest)
        self.guard(prompt)
        self.open()
        self.deadline = self.clock.monotonic() + 60 * self.task["limits"]["minutes"]
        self.read_journal()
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
        self.started = True
        identity = self.window.open(self.seconds())
        self.note("open", identity=identity)
        if identity != self.manifest["identity"]:
            raise Stop("wrong identity")
        self.rows = None

    def read(self, seconds: float | None = None) -> dict:
        raw = self.window.read(self.seconds() if seconds is None else seconds)
        why = screen.fault(raw, self.manifest)
        if why:
            raise Stop(*why)
        return raw

    def read_journal(self) -> dict:
        found = self.journal(self.records)
        where = screen.unlike(found, JOURNAL, "journal")
        if where or screen.bad_bound(found["head"]):
            raise Stop("incomplete evidence", f"{where or 'journal.head'} is missing or has another form")
        if found["rows"] or found["head"] != self.head:
            self.note("journal", head=found["head"], rows=found["rows"])
        self.receipts.update(str(row["receipt"]) for row in found["rows"] if len(str(row.get("receipt", ""))) >= 8)
        self.records, self.head = self.records + len(found["rows"]), found["head"]
        return self.head

    def one(self, action: dict) -> str:
        """Does one action at most once, and answers what became of it. What it is held against is the screen of this moment."""
        if action["do"] == "wait":
            self.clock.sleep(self.seconds(action["ms"] / 1000))
            return DONE
        for _ in range(TRIES):
            raw = self.read()
            why, sent = aim(action, raw, screen.files(raw, self.manifest), self.held)
            if why:
                return why
            before = self.read_journal()
            self.in_time()
            try:
                receipt = self.window.do(sent, raw["version"], self.seconds())
            except TimeoutError:
                return self.unclear(before)
            if screen.unlike(receipt, RECEIPT, "receipt") or receipt["version"] != raw["version"]:
                raise Stop("incomplete evidence", f"the receipt of an input is {receipt!r}")
            if not receipt["foreground"]:
                raise Stop("lost focus", "at the moment of input")
            if receipt["outcome"] == "done":
                self.read_journal()
                return DONE
        return CHANGED

    def unclear(self, before: dict) -> str:
        """After a time-out: the journal says whether the action took effect, and the screen has to say the same. The action
        itself is never sent again."""
        try:
            head, bound = self.read_journal(), self.read(ANSWER)["private"]["bound"]
        except TimeoutError:
            raise Stop("unclear commit", "the journal or the screen does not answer") from None
        if bound != head:
            raise Stop("unclear commit", f"the journal is at {head}, the screen at {bound}")
        return "no answer in time, and the puzzle's state is " + ("the same" if head == before else "a new one")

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
        self.read_journal()

    def let_go(self) -> None:
        """No key or button is down after this, or the run stops: it would act in whatever gets the focus next."""
        down = self.window.neutral()
        if down != []:
            raise Stop("keys still down", repr(down))
        self.held = []

    def come_back(self, gone: Exited) -> None:
        """Opens the program again after a clean exit, if the brief asks the solver to close it."""
        self.let_go()
        self.read_journal()
        self.note("exit", code=gone.code)
        if gone.code:
            raise Stop("crash", f"exit code {gone.code}")
        if "close the program" not in self.task["brief"]:
            raise Stop("the solver closed the program")
        self.open()
        self.read_journal()

    def close(self) -> None:
        try:
            code = self.window.close(ANSWER)
        except Exited as gone:
            code = gone.code
        if type(code) is not int:
            raise Stop("program still runs", f"its exit code is {code!r}")
        self.code = code

    def seal(self) -> None:
        self.note("closed", code=self.code)
        self.read_journal()

    def shut(self) -> list[Stop]:
        """What has to happen at the end, however the unit ended: no key is down, the program has ended, and the journal's last
        records are in the log. It answers what went wrong: a step that does not confirm its part counts as not done."""
        found = []
        for step, reason in ((self.let_go, "keys still down"), (self.close, "program still runs"),
                             (self.seal, "damaged evidence")) if self.started else ():
            try:
                step()
            except (Exception, KeyboardInterrupt) as error:
                if isinstance(error, Stop) and error.reason != reason:
                    found.append(error)
                found.append(Stop(reason, repr(error)))
        return [*found, Stop("crash", f"exit code {self.code}")] if self.code else found

    # -- the conversation --

    def guard(self, value: object) -> None:
        """The last look at what goes out: no path, digest or receipt does, wherever in the message it stands."""
        for one in texts(value):
            if PATH.search(one) or DIGEST.search(one) or any(receipt in one for receipt in self.receipts):
                raise Stop("leaked private data", "a text for the solver holds a path, a digest or a receipt")

    def say(self, *parts: object, calls: list[dict] | None = None, bad: bool = False) -> None:
        """Sends the parts, each a text or a JSON value, or the one part as the answer to every call. Each call gets one, because
        the API takes no conversation in which one has none."""
        self.guard(list(parts))
        self.told = next((part["left"] for part in parts if isinstance(part, dict)), self.told)
        said = [part if isinstance(part, str) else screen.dumps(part) for part in parts]
        blocks = [{"type": "text", "text": one} for one in said] if calls is None else \
            [{"type": "tool_result", "tool_use_id": call["id"], "content": said[0], "is_error": bad} for call in calls]
        message = {"role": "user", "content": blocks}
        self.note("said", message=message)
        self.messages.append(screen.dumps(message))

    def observation(self, outcomes: list[str]) -> dict:
        rows = screen.rows(self.read())
        if any(INNER.search(row[0]) for row in rows):
            raise Stop("leaked private data", "a pane's label is an inner name")
        seen, self.rows = self.rows, rows
        return {"outcomes": outcomes, "left": self.left(), **screen.observation(seen, rows)}

    def nothing_done(self, why: str) -> dict:
        return {"refused": f"{why}; nothing was done", "left": self.left()}

    def ask(self) -> tuple[dict, dict]:
        """The next reply. A request that was lost for certain is followed by a new one, later. Each request ends with the limits
        that hold when it is sent; what was said before stays as it is."""
        for lost in range(1, LOST + 2):
            self.in_time()
            if self.told != self.left():
                self.say({"left": self.left()})
            try:
                reply, booked = self.channel(self.name, [json.loads(message) for message in self.messages], self.seconds(float("inf")))
            except spend.NoReply as error:
                self.unbooked += 1
                self.note("no reply", error=repr(error))
                if lost <= LOST:
                    self.clock.sleep(self.seconds(PACE * lost))
                continue
            except spend.Refused as error:
                self.unbooked += error.sent
                raise Stop("unit cap reached" if isinstance(error, spend.UnitCap) else "budget refused", str(error)) from None
            except Exception as error:
                self.unbooked += 1
                raise Stop("channel failure", repr(error)) from None
            self.note("reply", reply=reply, booked=booked)
            if screen.unlike(booked, BOOKED, "booked") or (booked["stop"] is None) != (booked["scope"] is None):
                self.unbooked += 1
                raise Stop("channel failure", "nobody knows what the reply cost, or what it stops")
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
        if booked["scope"]:  # before anything that the reply says
            raise Stop(f"{booked['scope']} stopped by the ledger", booked["stop"])
        self.in_time()
        why, content = reply["stop_reason"], reply["content"]
        calls = [block for block in content if block["type"] == "tool_use"]
        self.silent = self.silent + 1 if why == "end_turn" and not calls else 0
        if why == "refusal":
            raise Stop("refusal by the model")
        if why == "schema_enforcement_failed":  # thrown away: the next request has the same messages and the new limits
            return
        if why in ("max_tokens", "model_context_window_exceeded"):  # not kept: its last block may be half a block
            return self.say(self.nothing_done("your reply was cut off"))
        if why not in ("tool_use", "end_turn") or (why == "tool_use") != bool(calls):
            raise Stop("unusable reply", f"{why} with {len(calls)} calls")
        bad = self.unfit(calls) if calls else None
        if calls and not bad and calls[0]["name"] == "finish":
            raise Stop("finish", calls[0]["input"]["statement"])
        if content:
            self.messages.append(screen.dumps({"role": "assistant", "content": content}))
        if self.silent == 2:
            raise Stop("two replies without a call")
        if not calls:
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
        end = Stop("crash", f"exit code {gone.code}")
    except TimeoutError as error:
        end = Stop("minutes used up" if clock.monotonic() >= unit.deadline else "no answer from the program", repr(error))
    except KeyboardInterrupt:
        end = Stop("interrupted")
    except Exception as error:
        end = Stop("driver error", repr(error))
    ends = [end, *unit.shut()]
    try:
        return unit.ended(ends)
    except Stop as late:  # the log itself is damaged, and so the unit has no other end
        return unit.ended([*ends, late], log=False)
