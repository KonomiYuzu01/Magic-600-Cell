"""A small program with a journal, a scripted model, a clock and a log in memory, for tests/test_k2_driver.py. The program and the
model can fail at every point: `faults` maps a call by its name and number ("do 3", "read 1", "open 2", "journal 4", "close 1",
"reply 2") to what happens there, which is an exception to raise or, for the program, one of the words in Program.

The program's puzzle is a count of turns with an undo. It opens nothing and sends nothing. Standard library only.
"""
import copy
import hashlib
import json

import driver

SIZE = [1880, 1080]
IDENTITY = {"build": "b" * 64, "model": "600-cell-Full", "overlay": "none"}
# What the raw dump holds and no solver may see.
PRIVATE = {"run_folder": "C:\\Runs\\run2\\M2\\2\\session", "receipt": "receipt-7f3a", "hidden": ["session.undo", "file.log.import"],
           "passed": "Two commits, a and b, and one layout step."}


class Clock:
    def __init__(self):
        self.now = 0.0

    def monotonic(self):
        return self.now

    def sleep(self, seconds):
        self.now += seconds


class Faulty:
    """Counts its calls and answers the fault that waits for this one, if it is no exception."""

    def __init__(self, faults):
        self.faults, self.calls = faults or {}, []

    def at(self, call):
        self.calls.append(call)
        fault = self.faults.get(f"{call} {self.calls.count(call)}")
        if isinstance(fault, BaseException):
            raise fault
        return fault


class Program(Faulty):
    """Words of a fault at "do": `late` does the action and answers nobody, `lost` does nothing and answers nobody, `torn` writes the
    journal but not the screen and answers nobody. A fault at "read" may also be a dict of fields that the dump then has."""

    def __init__(self, clock, faults=None, document="my notes"):
        super().__init__(faults)
        self.clock, self.document = clock, document
        self.records, self.turns, self.undone, self.torn = [], 0, 0, 0
        self.palette, self.running, self.done = False, False, []
        self.head = self.bound = self.state()

    def state(self):
        return {"revision": len(self.records), "digest": hashlib.sha256(f"{self.turns}".encode()).hexdigest()}

    def open(self):
        self.at("open")
        self.running, self.bound = True, self.head
        return copy.deepcopy(IDENTITY)

    def close(self):
        self.at("close")
        self.running = False

    def journal(self, seen):
        self.at("journal")
        return copy.deepcopy({"head": self.head, "rows": self.records[seen:]})

    def read(self):
        changed = self.at("read") or {}
        return self.dump() | changed

    def dump(self):
        shown = [("frame", "Exit", "enabled"), ("frame", "Undo", "enabled" if self.turns else "disabled"),
                 ("frame", "Pin", "enabled"), ("frame", "Pin", "enabled"),
                 ("view:Global", f"{self.turns} turns made"), ("panel:editor.notes", self.document, "enabled", "focus")]
        if self.palette:
            shown += [("overlay:Palette", "session.undo", "enabled", "selected")]
        raw = {"sample": False, "window": {"foreground": True, "size": SIZE}, "services": {"journal": True, "session": True},
               "bound": self.bound, "lines": [[group, text] for group, text, *_ in shown],
               "states": [[line, word] for line, row in enumerate(shown) for word in row[2:]], **PRIVATE}
        return copy.deepcopy(raw)

    def do(self, action):
        fault = self.at("do")
        self.done.append(action)
        if fault == "lost":
            raise TimeoutError("lost")
        bound = self.bound
        outcome = self.perform(action)
        if fault == "torn":
            self.bound = bound
        if fault in ("late", "torn"):
            raise TimeoutError(fault)
        return outcome

    def perform(self, action):
        do, key, text = action["do"], action.get("key"), action.get("text")
        if (do, key) == ("press", "T"):
            self.commit("turn", 1)
        elif (do, key) == ("press", "Space"):
            self.palette = not self.palette
        elif do == "type":
            self.document += text
        elif do == "wait":
            self.clock.sleep(action["ms"] / 1000)
        elif (do, text) == ("click", "Undo") and self.turns:
            self.commit("undo", -1)
        elif (do, text) == ("click", "Pin"):
            return driver.DOUBLE
        elif (do, text) == ("click", "Exit"):
            self.running = False
            raise driver.Exited(0)
        return driver.DONE

    def commit(self, kind, turns):
        self.turns += turns
        self.records.append({"kind": kind, "receipt": PRIVATE["receipt"]})
        self.head = self.bound = self.state()


class Model(Faulty):
    """Gives its replies in order, and the last one again and again. It keeps what it was sent, as text."""

    def __init__(self, clock, *replies, faults=None, seconds=5):
        super().__init__(faults)
        self.clock, self.replies, self.seconds, self.sent, self.given = clock, replies, seconds, [], 0

    def __call__(self, messages):
        self.sent.append(json.dumps(messages, ensure_ascii=False))
        self.clock.sleep(self.seconds)
        self.at("reply")
        reply = copy.deepcopy(self.replies[min(self.given, len(self.replies) - 1)])
        self.given += 1
        messages.clear()  # what it does to its copy may not matter
        return reply, {"usd": 0.01, "stop": reply.pop("stop", None)}

    def last(self):
        """The last message that it was sent."""
        return json.loads(self.sent[-1])[-1]


def reply(*blocks, why="end_turn", **more):
    return {"id": "msg", "stop_reason": why, "content": list(blocks), **more}


def call(name, given, number=1):
    return {"type": "tool_use", "id": f"toolu_{number}", "name": name, "input": given}


def act(*actions, **more):
    return reply({"type": "text", "text": "I try this."}, call("act", {"actions": list(actions)}), why="tool_use", **more)


def finish(statement="I see one turn."):
    return reply(call("finish", {"statement": statement}), why="tool_use")


def press(key, *held):
    return {"do": "press", "key": key, "with": list(held)}


def click(pane, text):
    return {"do": "click", "pane": pane, "text": text}


TURN, UNDO, EXIT = press("T"), click("frame", "Undo"), click("frame", "Exit")


class Lines(Faulty):
    """A log in memory."""

    def __init__(self, faults=None):
        super().__init__(faults)
        self.rows = []

    def __call__(self, row):
        self.at("log")
        self.rows.append(json.loads(json.dumps(row)))
        return hashlib.sha256(json.dumps(self.rows).encode()).hexdigest()

    def of(self, kind):
        return [row for row in self.rows if row["kind"] == kind]
