"""A small program with a journal, a scripted model, a clock and a log in memory, for tests/test_k2_driver.py. The program keeps the
window's contract of driver.py and gives the evidence that it asks for. Program and model can fail at every point: `faults` maps
a call by its name and number ("do 3", "read 1", "open 2", "journal 4", "neutral 1", "close 1", "reply 2") to what happens there,
which is an exception to raise or, for the program, one of the words in Program.

The program's puzzle is a count of turns with an undo. It opens nothing and sends nothing. Standard library only.
"""
import copy
import hashlib
import json

import driver
import spend

SIZE = [1880, 1080]
IDENTITY = {"build": "b" * 64, "model": "600-cell-Full", "overlay": "none", "session": "session-5c1e"}
SERVICES = ["engine", "journal", "session store"]
FILES = ["first log", "second log"]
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


class Program(Faulty):
    """Words of a fault at "do": `late` does the action and answers nobody, `lost` does nothing and answers nobody, `torn` writes the
    journal but not the screen and answers nobody, `away` finds another window in front, `moved` finds another version. A fault
    at "read" may also be a function that edits the dump, and one at "neutral" or "close" a value that is answered."""

    def __init__(self, clock, faults=None, document="my notes"):
        super().__init__(clock, faults)
        self.document, self.records, self.turns = document, [], 0
        self.palette, self.running, self.chooser, self.made, self.version = False, False, None, [], 1
        self.events, self.down = [], []  # what the system was given, and the keys that are down in it
        self.head = self.bound = self.state()

    def state(self):
        return {"revision": len(self.records), "digest": hashlib.sha256(f"{self.turns}".encode()).hexdigest()}

    def open(self, seconds):
        self.running = True
        self.at("open", seconds)
        self.bound, self.chooser = self.head, None
        return copy.deepcopy(IDENTITY)

    def close(self, seconds):
        answer = self.at("close", seconds)
        self.running = False
        return 0 if answer is None else answer

    def neutral(self):
        answer = self.at("neutral")
        self.down = []
        return answer or []

    def journal(self, seen):
        self.at("journal")
        return copy.deepcopy({"head": self.head, "rows": self.records[seen:]})

    def read(self, seconds):
        change = self.at("read", seconds)
        raw = self.dump()
        if change:
            change(raw)
        return raw

    def dump(self):
        """Three panes beside each other, and the file chooser or the palette on top of the empty lower half."""
        panes = [("Program", 0), ("Global view", 1), ("Notes", 2)]
        shown = [("Program", "Exit", "enabled"), ("Program", "Open", "enabled"), ("Program", "Save", "enabled"),
                 ("Program", "Undo", "enabled" if self.turns else "disabled"), ("Program", "Pin", "enabled"), ("Program", "Pin", "enabled"),
                 ("Global view", f"{self.turns} turns made"),
                 ("Notes", self.document, "enabled", *(() if self.chooser else ("focus",)))]
        fields = [{"row": 7, "kind": "text", "value": self.document, "start": len(self.document), "end": len(self.document)}]
        if self.palette:
            shown.append(("Palette", "session.undo", "enabled", "selected"))
        if self.chooser:
            kind, name = self.chooser
            fields.append({"row": len(shown), "kind": kind, "value": name, "start": len(name), "end": len(name)})
            shown += [("Files", name, "enabled", "focus"), *(("Files", file, "enabled") for file in [*FILES, *self.made])]
        tops = [name for name in ("Palette", "Files") if any(row[0] == name for row in shown)]
        boxes = {name: [600 * column, 0, 600 * column + 600, 500] for name, column in panes}
        boxes |= {name: [100 + 700 * number, 520, 700 + 700 * number, 1000] for number, name in enumerate(tops)}
        rows, height = [], dict.fromkeys(boxes, 0)
        for name, text, *states in shown:
            left, top = boxes[name][0] + 10, boxes[name][1] + 10 + height[name]
            height[name] += 30
            rows.append({"pane": list(boxes).index(name), "text": text, "control": bool(states), "states": states,
                         "file": name == "Files" and "focus" not in states, "box": [left, top, left + 200, top + 20]})
        return copy.deepcopy({
            "format": "m600-k2-dump/1", "version": self.version, "rows": rows,
            "panes": [{"label": name, "box": box} for name, box in boxes.items()],
            "private": {"settled": True, "sample": False, "foreground": True, "size": SIZE, "services": dict.fromkeys(SERVICES, True),
                        "session": IDENTITY["session"], "bound": self.bound, "made": self.made, "fields": fields}})

    def do(self, action, version, seconds):
        fault = self.at("do", seconds)
        answer = {"outcome": "done", "version": version, "foreground": fault != "away"}
        if fault == "away" or fault == "moved" or version != self.version:
            return answer | {"outcome": "changed"}
        if fault == "lost":
            self.clock.sleep(seconds)
            raise TimeoutError("lost")
        self.events.append(action)
        self.version += 1
        bound = self.bound
        if action["do"] == "hold":
            self.down.append(action["key"])
        if action["do"] == "release":
            self.down.remove(action["key"])
        self.perform(action)
        if fault == "torn":
            self.bound = bound
        if fault in ("late", "torn"):
            self.clock.sleep(seconds)
            raise TimeoutError(fault)
        return answer

    def perform(self, action):
        do, key = action["do"], action.get("key")
        text = self.dump()["rows"][action["row"]]["text"] if do == "click" else action.get("text")
        if (do, key) == ("press", "T") and action["with"] != ["Ctrl"]:
            self.commit("turn", 1)
        elif (do, key) == ("press", "Space"):
            self.palette = not self.palette
        elif (do, key) == ("press", "Escape"):
            self.chooser = None
        elif (do, key) == ("press", "Enter") and self.chooser:
            self.made += [self.chooser[1]] if self.chooser[0] == "save" else []
            self.chooser = None
        elif do == "type" and self.chooser:
            self.chooser = (self.chooser[0], self.chooser[1] + text)
        elif do in ("type", "press") and not self.chooser:
            self.document += driver.written(action, self.down)
        elif do == "click" and text in ("Open", "Save"):
            self.chooser = (text.lower(), "")
        elif (do, text) == ("click", "Undo") and self.turns:
            self.commit("undo", -1)
        elif (do, text) == ("click", "Exit"):
            self.running, self.chooser = False, None
            raise driver.Exited(0)

    def commit(self, kind, turns):
        self.turns += turns
        self.records.append({"kind": kind, "receipt": RECEIPT})
        self.head = self.bound = self.state()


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
        if self.seconds > seconds:
            raise spend.NoReply("too slow")
        self.at("reply")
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
