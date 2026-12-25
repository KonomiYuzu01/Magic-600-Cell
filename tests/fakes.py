"""Two small programs with a journal, a scripted model, a clock and a log in memory, for tests/test_k2_driver.py. The programs keep the
window's contract of driver.py and give the evidence that it asks for. `Program` is a count of turns with an undo, an editor and a
file chooser; `Scripted` is built from a reference script and takes only what the script does. Program and model can fail at every
point: `faults` maps a call by its name and number ("do 3", "read 1", "open 2", "journal 4", "neutral 1", "close 1", "reply 2") to
what happens there, which is an exception to raise or, for a program, one of the words in Window.

Nothing here opens or sends anything. Standard library only.
"""
import copy
import hashlib
import json
import re

import check
import driver
import spend

SIZE = [1880, 1080]
IDENTITY = {"build": "b" * 64, "model": "600-cell-Full", "overlay": "none", "session": "session-5c1e"}
SERVICES = ["engine", "journal", "session store"]
FILES = ["first log", "second log", "old log"]  # the last one is named by no goal
# What the program knows, the driver may log, and no solver may see.
RECEIPT, HIDDEN_IDS = "receipt-7f3a", ["session.undo", "file.log.import"]
PATH = "C:\\Runs\\run2\\M2\\2\\session"


class Clock:
    def __init__(self):
        self.now = 0.0

    def monotonic(self):
        return self.now

    def sleep(self, seconds):
        self.now += seconds


class Faulty:
    """Counts its calls and answers the fault that waits for this one, if it is no exception. A time-out takes its time."""

    def __init__(self, clock, faults):
        self.clock, self.faults, self.calls = clock, faults or {}, []

    def at(self, call, seconds=0):
        self.calls.append(call)
        fault = self.faults.get(f"{call} {self.calls.count(call)}")
        if isinstance(fault, TimeoutError):
            self.clock.sleep(seconds)
        if isinstance(fault, driver.Exited):
            self.running = False
        if isinstance(fault, BaseException):
            raise fault
        return fault


class Field:
    """A text with a selection, as an editor keeps it."""

    def __init__(self, kind, value=""):
        self.kind, self.value, self.start, self.end = kind, value, len(value), len(value)

    def put(self, text):
        self.value = self.value[:self.start] + text + self.value[self.end:]
        self.start = self.end = self.start + len(text)

    def edit(self, action, held, clipboard):
        """Does what an input does in a text field, and answers what the clipboard holds then."""
        key, down = action.get("key"), {*held, *action.get("with", ())}
        if "Ctrl" in down and key == "A":
            self.start, self.end = 0, len(self.value)
        elif "Ctrl" in down and key in ("C", "X"):
            clipboard = self.value[self.start:self.end]
            if key == "X":
                self.put("")
        elif key in ("Backspace", "Delete"):
            if self.start == self.end:
                self.start, self.end = (max(0, self.start - 1), self.end) if key == "Backspace" else (self.start, self.end + 1)
            self.put("")
        elif key in ("Left", "Home"):
            self.start = 0 if key == "Home" else max(0, self.start - 1)
            self.end = self.end if "Shift" in down else self.start
        else:
            self.put(driver.written(action, held, clipboard))
        return clipboard


class Window(Faulty):
    """The contract that both programs keep. Words of a fault at "do": `late` does the action and answers nobody, `silent` does
    nothing and answers nobody, `torn` writes the journal but not the screen and answers nobody, `away` finds another window in
    front from then on, `flicker` for a moment, `half` finds it after half of a text, `moved` finds another version. A fault at
    "read" may also be a function that edits the dump, and one at "neutral" or "close" a value that is answered."""

    def __init__(self, clock, faults=None):
        super().__init__(clock, faults)
        self.records, self.running, self.away, self.practice, self.version = [], False, False, None, 1
        self.events, self.down, self.clipboard = [], [], ""  # what the system was given, and the keys that are down in it
        self.turns = 0
        self.shows()

    def shows(self):
        """The screen comes to where the journal is."""
        self.screen = {"state": {"revision": len(self.records), "digest": hashlib.sha256(str(self.turns).encode()).hexdigest()},
                       "journal": self.position(len(self.records))}

    def position(self, count):
        last = json.dumps(self.records[count - 1]) if count else ""
        return {"count": count, "digest": hashlib.sha256(last.encode()).hexdigest()}

    def commit(self, kind, turns=0, **more):
        self.turns += turns
        self.records.append({"kind": kind, "receipt": RECEIPT, **more})
        self.shows()

    def open(self, seconds):
        self.running = True
        self.at("open", seconds)
        self.shows()
        self.fresh()
        return copy.deepcopy(IDENTITY)

    def close(self, seconds):
        answer = self.at("close", seconds)
        found = {"code": 0, "ended": not self.running}
        self.running = False
        return found if answer is None else answer

    def neutral(self, seconds):
        answer = self.at("neutral", seconds)
        self.down = []
        return answer or []

    def journal(self, seen, count, seconds):
        self.at("journal", seconds)
        end = len(self.records) if count is None else min(count, len(self.records))
        return copy.deepcopy({"journal": self.position(end), "rows": self.records[seen:end]})

    def read(self, seconds):
        change = self.at("read", seconds)
        raw = self.dump()
        if change:
            change(raw)
        return raw

    def frame(self, panes, shown, fields):
        """A dump: `panes` are (label, document, box), the topmost first, `shown` (label, role, text, state, ...), and `fields` a
        Field for each row number."""
        rows, height, labels = [], {}, [label for label, _, _ in panes]
        for label, role, text, *states in shown:
            left, top = panes[labels.index(label)][2][:2]
            top += 10 + height.get(label, 0)
            height[label] = height.get(label, 0) + 30
            rows.append({"pane": labels.index(label), "role": role, "text": text, "states": states,
                         "box": [left + 10, top, left + 210, top + 20]})
        return copy.deepcopy({
            "format": "m600-k2-dump/2", "version": self.version, "rows": rows,
            "panes": [{"label": label, "document": document, "box": box} for label, document, box in panes],
            "private": {"settled": True, "sample": False, "foreground": not self.away, "size": SIZE,
                        "services": dict.fromkeys(SERVICES, True), "session": IDENTITY["session"], "practice": self.practice,
                        "clipboard": self.clipboard, **self.screen,
                        "fields": [{"row": row, "kind": field.kind, "value": field.value, "start": field.start, "end": field.end}
                                   for row, field in fields.items()]}})

    def do(self, action, version, seconds):
        fault = self.at("do", seconds)
        if fault == "moved":
            self.version += 1
        if version != self.version:
            return {"outcome": "changed", "version": version}
        self.away = fault == "away"
        if fault == "silent":
            self.clock.sleep(seconds)
            raise TimeoutError("silent")
        if fault not in ("away", "flicker"):
            self.events.append(action)
            self.version += 1
            screen = self.screen
            if action["do"] == "hold":
                self.down.append(action["key"])
            if action["do"] == "release":
                self.down.remove(action["key"])
            half = {"text": action["text"][:len(action["text"]) // 2]} if fault == "half" and "text" in action else {}
            self.perform(action | half)
            if fault == "torn":
                self.screen = screen
            if fault in ("late", "torn"):
                self.clock.sleep(seconds)
                raise TimeoutError(fault)
        if fault in ("away", "flicker", "half"):
            self.down = []
            return {"outcome": "lost", "version": version}
        return {"outcome": "done", "version": version}

    def target(self, action):
        """The name of the pane and the row under a click."""
        raw = self.dump()
        under = [row for row in raw["rows"] if row["role"] != "text" and row["box"][0] <= action["x"] < row["box"][2]
                 and row["box"][1] <= action["y"] < row["box"][3]] if "x" in action else [raw["rows"][action["row"]]]
        return (raw["panes"][under[0]["pane"]]["label"], under[0]) if under else (None, {"text": None, "role": None})


class Program(Window):
    def __init__(self, clock, faults=None, document="my notes"):
        self.notes = Field("document", document)
        self.made, self.opened = [], []
        super().__init__(clock, faults)
        self.fresh()

    def fresh(self):
        self.palette, self.chooser, self.picked = False, None, None

    def dump(self):
        """Three panes beside each other, and the file chooser or the palette on top of the empty lower half."""
        shown = [("Program", "button", "Exit", "enabled"), ("Program", "button", "Open", "enabled"),
                 ("Program", "button", "Save", "enabled"), ("Program", "button", "Undo", "enabled" if self.turns else "disabled"),
                 ("Program", "item", "Pin", "enabled"), ("Program", "item", "Pin", "enabled"),
                 ("Global view", "text", f"{self.turns} turns made"),
                 ("Notes", "field", self.notes.value, "enabled", *(() if self.chooser else ("focus",)))]
        fields = {7: self.notes}
        panes = [(name, None, [600 * column, 0, 600 * column + 600, 500]) for column, name in enumerate(("Program", "Global view", "Notes"))]
        if self.palette:
            panes.insert(0, ("Palette", None, [100, 520, 700, 1000]))
            shown.append(("Palette", "item", "session.undo", "enabled", "selected"))
        if self.chooser:
            panes.insert(0, ("Files", None, [800, 520, 1400, 1000]))
            fields[len(shown)] = self.chooser
            shown += [("Files", "field", self.chooser.value, "enabled", "focus"),
                      *(("Files", "file", name, "enabled", *(["selected"] if number == self.picked else []))
                        for number, name in enumerate([*FILES, *self.made])), ("Files", "button", "OK", "enabled")]
        return self.frame(panes, shown, fields)

    def perform(self, action):
        do, key = action["do"], action.get("key") if action["do"] == "press" else None
        _, row = self.target(action) if do in ("click", "click_at") else (None, {"text": None, "role": None})
        text = row["text"]
        if row["role"] == "file" and self.chooser.kind == "open":
            self.opened.append(text)
            self.chooser = None
        elif text in ("Open", "Save"):
            self.chooser, self.picked = Field(text.lower()), None
        elif text == "Undo" and self.turns:
            self.commit("undo", -1)
        elif text == "Exit":
            self.running = False
            raise driver.Exited(0)
        elif self.chooser and (text == "OK" or key == "Enter"):
            if self.chooser.kind == "open":
                self.opened.append(self.chooser.value or [*FILES, *self.made][self.picked or 0])
            else:
                self.made.append(self.chooser.value)
                self.commit("save", saved=self.chooser.value)
            self.chooser = None
        elif self.chooser and key == "Down":
            self.picked = 0 if self.picked is None else self.picked + 1
        elif key == "T" and "Ctrl" not in action["with"]:
            self.commit("turn", 1)
        elif key == "Space":
            self.palette = not self.palette
        elif key == "Escape":
            self.chooser = None
        elif key == "Enter" and self.palette:  # it puts the name into the text, as a completion does
            self.notes.put(" session.undo")
            self.palette = False
        elif key == "F5":  # a file that the program writes for itself, with a receipt that confirms no save
            self.made.append("scratch")
            self.commit("autosave")
        elif do in ("type", "press"):
            self.clipboard = (self.chooser or self.notes).edit(action, self.down, self.clipboard)


# ---- a window from a reference script ----------------------------------------------------------------------------------

def named(task, script):
    """What the fixture generator writes for the names of a task; what is not decided yet gets a name of its own."""
    found = {}
    for number, (name, spec) in enumerate(script["operands"].items()):
        key, value = check.called(name, spec), spec["value"]
        if key in task.get("named", {}) and not name.endswith(".home"):
            found.setdefault(key, []).extend(value if isinstance(value, list) else [f"p{number:04}" if value is None else str(value)])
    return {key: " and ".join(texts) for key, texts in found.items()}


class Scripted(Window):
    """For each step of a script there is one button, a form for what the step gives, and a question where it asks for a yes. A step
    with a key, a text or a free turn of a view takes that. `strays` are the inputs that it did not wait for."""

    def __init__(self, clock, task, script, faults=None):
        self.names, self.operands = named(task, script), script["operands"]
        self.listed = [name for key, what in task.get("named", {}).items() if driver.LISTED in what
                       for name in self.names[key].split(" and ")]
        self.strays, self.saved, self.number, self.document, self.title = [], {}, 0, None, None
        self.form, self.asking = None, False
        table, closes = driver.TABLE.rows, "close the program" in task["brief"]
        self.steps = []
        for step in script["steps"]:
            command, does = step.get("command"), step.get("act", "")
            if does.startswith("start ") or command == "app.exit" and not closes:
                continue  # the driver opens the program, and where the goal does not say so, only the runner closes it
            label = (table[command]["label"] if command in table else command and "Do it") or does or "The editor"
            text = self.operands[step["type"]]["value"] if "type" in step else None
            self.steps.append({"command": command, "label": label, "key": step.get("key"), "text": text,
                               "asks": step.get("answer") == "confirm",
                               "gives": [] if step.get("key") else [one for one in (
                                   self.given(command, spec["operand"]) for spec in step.get("arguments", {}).values() if "operand" in spec)
                                   if one]})
        super().__init__(clock, faults)

    def given(self, command, name):
        """The kind of the field for an operand, and its texts. A digest is on no screen: the program has to give it by a row."""
        spec = self.operands[name]
        value = self.names.get(check.called(name, spec), "p1") if spec["value"] is None else spec["value"]
        texts = [str(one) for one in (value.values() if isinstance(value, dict) else value if isinstance(value, list) else [value])]
        if re.fullmatch("[0-9a-f]{64}", texts[0]):
            return None
        if spec["type"] == "FileRef":
            return "save" if command.endswith(("save_as", "export")) else "open", texts
        return ("file", texts) if set(texts) <= set(self.listed) else ("text", [", ".join(texts)])

    def moves(self, step):
        """What a solver does for a step."""
        if step["text"] is not None:
            return [one for line in step["text"].splitlines() for one in [*([typed(line)] if line else []), press("Enter")]]
        *held, key = (step["key"] or "").split("+")
        first = press(key, *held) if key else {"do": "drag", "pane": "Global view", "x": 0.4, "y": 0.5, "to_x": 1, "to_y": 1} \
            if step["command"] == "camera.rotate" else {"do": "scroll", "pane": "Global view", "by": 2} \
            if step["command"] == "camera.zoom" else click("Program", step["label"])
        fields = [one for kind, texts in step["gives"] for one in (
            [click("Form", text) for text in texts] if kind == "file" else [typed(texts[0]), press("Tab")])]
        return [first, *fields, *([click("Form", "OK")] if fields else []), *([click("Question", "Yes")] if step["asks"] else [])]

    def fresh(self):
        self.form, self.asking = None, False

    def dump(self):
        step = self.steps[0] if self.steps else {"label": "Nothing to do", "text": None}
        panes = [("Program", None, [0, 0, 600, 500]), ("Global view", None, [600, 0, 1200, 500])]
        shown, fields = [("Program", "button", step["label"], "enabled"), ("Global view", "text", "a view")], {}
        if self.document:
            panes.append((f"Script {self.number}", self.title, [1200, 0, 1800, 500]))
            fields[len(shown)] = self.document
            shown.append((f"Script {self.number}", "field", self.document.value.split("\n")[-1], "enabled",
                          *([] if self.form or self.asking else ["focus"])))
        if step["text"]:  # an editor's help shows the names that its reader may need
            panes.append(("Help", None, [0, 520, 600, 1000]))
            shown += [("Help", "text", name) for name in driver.COMMANDS.findall(step["text"])]
        if self.form:
            panes.insert(0, ("Form", None, [700, 520, 1300, 1000]))
            for number, field in enumerate(self.form):
                fields[len(shown)] = field
                shown.append(("Form", "field", field.value, "enabled", *(["focus"] if number == self.focus else [])))
            shown += [("Form", "file", name, "enabled", *(["selected"] if name in self.picked else []))
                      for name in [*self.listed, *self.saved, "a file of nobody"]]
            shown.append(("Form", "button", "OK", "enabled"))
        if self.asking:
            panes.insert(0, ("Question", None, [1310, 520, 1800, 1000]))
            shown.append(("Question", "button", "Yes", "enabled"))
        return self.frame(panes, shown, fields)

    def perform(self, action):
        step, do = self.steps[0] if self.steps else None, action["do"]
        pane, row = self.target(action) if do == "click" else (None, {"text": None, "role": None})
        keys = "+".join([*action.get("with", ()), action.get("key", "")])
        if self.asking:
            return self.done(step) if pane == "Question" else self.strays.append(action)
        if self.form:
            if row["role"] == "file":
                self.picked.append(row["text"])
            elif keys == "Tab":
                self.focus = (self.focus + 1) % len(self.form)
            elif row["text"] == "OK":
                values = [field.value for field in self.form if field.kind != "text" or field.value] + self.picked
                if sorted(values) != sorted(text for _, texts in step["gives"] for text in texts):
                    self.strays.append(values)
                self.form, self.asking = None, step["asks"]
                return None if self.asking else self.done(step)
            else:
                self.form[self.focus].edit(action, self.down, self.clipboard)
            return None
        if step and step["text"] is not None:
            self.document.put("\n" if keys == "Enter" else action["text"])
            return self.done(step) if self.document.value == step["text"] else None
        wanted = {"camera.rotate": "drag", "camera.zoom": "scroll"}.get(step and step["command"], "press" if step and step["key"] else "click")
        if not step or do != wanted or step["key"] and keys != step["key"] or do == "click" and pane != "Program":
            return self.strays.append(action)
        if step["gives"]:
            self.form = [Field("text" if kind == "file" else kind) for kind, _ in step["gives"]]
            self.focus, self.picked = 0, []
            return None
        self.asking = step["asks"]
        return None if self.asking else self.done(step)

    def done(self, step):
        """The step's effect, as far as the driver can see it."""
        self.steps.pop(0)
        self.fresh()
        command, more = step["command"], {}
        value = step["gives"][0][1][0] if step["gives"] else None
        if command in ("file.document.new", "file.document.open"):
            self.number += 1
            self.document, self.title = Field("document", self.saved.get(value, "") if value else ""), value
        elif command == "file.document.close":
            self.document = None
        elif step["gives"] and step["gives"][0][0] == "save":
            self.saved[value] = self.document.value if self.document else "a log with session.undo in it"
            self.title, more = value, {"saved": value}
        elif command == "session.practice":
            self.practice = {"session": "practice-1", "history": 1}
        self.commit(command or "act", 1, **more)
        if command == "app.exit":
            self.running, self.document = False, None
            raise driver.Exited(0)


# ---- the model, and what it says ---------------------------------------------------------------------------------------

class Model(Faulty):
    """Gives its replies in order, and the last one again and again. It keeps what it was sent, as text, and when. A reply that
    takes longer than it may is lost."""

    def __init__(self, clock, *replies, faults=None, seconds=5):
        super().__init__(clock, faults)
        self.replies, self.seconds, self.sent, self.times, self.names, self.given = replies, seconds, [], [], [], 0

    def __call__(self, name, messages, seconds):
        self.sent.append(json.dumps(messages, ensure_ascii=False))
        self.times.append(self.clock.now)
        self.names.append(name)
        self.clock.sleep(min(self.seconds, seconds))
        try:
            if self.seconds > seconds:
                raise spend.NoReply("too slow")
            self.at("reply")
        except spend.NoReply as lost:
            lost.sent = True
            raise
        reply = copy.deepcopy(self.replies[min(self.given, len(self.replies) - 1)])
        self.given += 1
        messages.clear()  # what it does to its copy may not matter
        stop, scope = reply.pop("stop", (None, None))
        return reply, {"usd": 0.01, "stop": stop, "scope": scope}

    def last(self):
        """The last message that it was sent."""
        return json.loads(self.sent[-1])[-1]


def reply(*blocks, why="end_turn", **more):
    return {"id": "msg", "stop_reason": why, "content": list(blocks), **more}


def call(name, given, number=1):
    return {"type": "tool_use", "id": f"toolu_{number}", "name": name, "input": given}


def act(*actions, **more):
    return reply({"type": "text", "text": "I try this."}, call("act", {"actions": list(actions)}), why="tool_use", **more)


def finish(statement="I see one turn.", **more):
    return reply(call("finish", {"statement": statement}), why="tool_use", **more)


def press(key, *held):
    return {"do": "press", "key": key, "with": list(held)}


def typed(text):
    return {"do": "type", "text": text}


def click(pane, text, button="left"):
    return {"do": "click", "button": button, "pane": pane, "text": text}


TURN, UNDO, EXIT = press("T"), click("Program", "Undo"), click("Program", "Exit")
HOLD, RELEASE = ({"do": do, "key": "Shift"} for do in ("hold", "release"))


class Lines(Faulty):
    """A log in memory."""

    def __init__(self, faults=None):
        super().__init__(Clock(), faults)
        self.rows = []

    def __call__(self, row):
        self.at("log")
        self.rows.append(json.loads(json.dumps(row)))
        return hashlib.sha256(json.dumps(self.rows).encode()).hexdigest()

    def of(self, kind):
        return [row for row in self.rows if row["kind"] == kind]
