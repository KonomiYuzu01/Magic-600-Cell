"""The fault drill for the driver of K2's long units: driver.py, play.py, serve.py, record.py, private_record.py, spend.py,
surroundings.py and window.py, the real ones, on a real folder. Only the client, the program with its Windows, and the clock are fakes.

One small unit of 12 decisions and three sittings is played without a fault first. Every call of the driver to the outside gets a number
there: that is a place. Then the same unit is played once for each place and each fault that fits it, with this one fault, and taken up again
as a person does it with play.py, until it ends. At last PAIRS pairs, whose second fault falls into the taking up.

After each run `Run` holds what happened, told twice: by the files that lie on the disk in the end, and by the fakes, which wrote down for
themselves what they saw. The checks at the end of this file hold the one against the other. MAY_END is the one table of
how a unit may end: by its `finish`, or by one of three other ends that a named case has to name. All else is a pause, after which the unit goes on.

    python -B tests/k2_drill.py                   everything: singles, named cases, pairs; one line for each fault that is found
    python -B tests/k2_drill.py --shard 1/2       the first of two halves, for two processes
    python -B tests/k2_drill.py --list [WORD]     the places and how many cases they make; with a word, each case whose place has it
    python -B tests/k2_drill.py --case 812:die_after | --pair 17 | --named reminder     one case alone; --rows shows its evidence
    python -B tests/k2_drill.py --carry [...]     the same unit with a quota that ends in its middle: conduct.py, the real one, starts play.py, and the
                                                  unit goes on over the API and back (`Wire`); its places are those that only this way has

Two places count as one for a fault if the driver does the same at both and leaves the same behind (`same`). Standard library only.
"""
from __future__ import annotations

import argparse
import base64
import contextlib
import copy
import errno
import functools
import hashlib
import io
import itertools
import json
import math
import os
import queue
import random
import re
import shutil
import struct
import sys
import tempfile
import time
import zlib
from collections import Counter
from dataclasses import dataclass, field
from pathlib import Path
from types import SimpleNamespace
from typing import Any, Callable, Iterator
from unittest import mock

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
K2 = ROOT / "renderer" / "shell" / "k2_reference"
sys.path[:0] = [str(K2), str(ROOT / "tests")]

import cards  # noqa: E402
import check  # noqa: E402
import conduct  # noqa: E402
import driver  # noqa: E402
import fakes  # noqa: E402
import fixtures  # noqa: E402
import paid  # noqa: E402
import play  # noqa: E402
import private_record  # noqa: E402
import record  # noqa: E402
import serve  # noqa: E402
import spend  # noqa: E402
import surroundings  # noqa: E402
import window  # noqa: E402

REAL = SimpleNamespace(open=io.open, replace=os.replace, put=record.Evidence.put, at=surroundings.Search.at, png=window.png,
                       copy=getattr(getattr(shutil, "_winapi", None), "CopyFile2", None), monotonic=time.monotonic, sleep=time.sleep)
SEED, PAIRS = 20261229, 300
KEY, USER, SECRET = "sk-drill-secret-key-9f4a2b", "drilluser99", "Ada Lovelace"  # none of them may stand in any file of the unit
HOME = f"C:\\Users\\{USER}"
TALK, NEAR = 6, 2  # the decisions of a conversation here, so that the unit changes it once
LIMITS = {"decisions": 20, "actions": 100, "minutes": 20}
QUOTA_WAIT, MOST_TIME, MOST_STARTS = 5 * 3600, 200_000.0, 9
# With --carry: the decisions of a conversation over the API, and the seconds of a reply there, until the quota begins anew, and up to which the real
# conduct.py waits instead. So one paid conversation ends because it is long, and the next one because the subscription goes on.
PAID_TALK, THINKS, ANEW, SOON = 4, 15, 170, 20


class Died(BaseException):
    """The driver's process ends here, and nothing of it runs any more."""


class Hangs(BaseException):
    """The clock ran on beyond any limit, and the driver still waits."""


# ---- the unit ----------------------------------------------------------------------------------------------------------

def act(*actions: dict) -> list:
    return ["act", {"actions": list(actions)}]


def press(key: str, *held: str) -> dict:
    return {"do": "press", "key": key, "with": list(held)}


HOLD, RELEASE = {"do": "hold", "key": "Shift"}, {"do": "release", "key": "Shift"}
DRAG, TYPE = {"do": "drag", "x": 20, "y": 30, "to_x": 120, "to_y": 130}, {"do": "type", "text": "hi"}
MOVE, CLICK = {"do": "move", "x": 5, "y": 6}, {"do": "click", "x": 10, "y": 20, "button": "left"}
SCROLL, WAIT = {"do": "scroll", "x": 30, "y": 40, "by": 2}, {"do": "wait", "ms": 200}
FINISH = ["finish", {"statement": "All of it is done."}]

# What the solver does at each decision. It looks up in "Left:" which one it is, so a decision that is lost or counted twice shows. `why` is the
# reason that it has to be told for each call of which nothing is done.
TURNS: list[dict] = [
    {"calls": [act(press("U"))]},                                                  # a turn
    {"calls": []},                                                                 # a reply without a call
    {"calls": [act(press("R")), act(press("F"))], "why": {1: "a reply has one call"}},
    {"calls": [act(CLICK | {"x": 5000})], "why": {0: "action 1 has a place outside the picture"}},
    {"calls": [["note", {"text": "Four turns in, all is well."}]]},
    {"calls": [act(TYPE)]},                                                        # the last of this conversation
    {"calls": [act(HOLD, DRAG, RELEASE)]},
    {"calls": [act(press("S", "Ctrl"))], "quota_after": True},                      # a save, and then the quota is used up
    {"calls": [act(press("P"), press("Enter"))]},                                  # a preview, before which the second key is left out
    {"calls": [act(press("Enter"))]},                                              # its commit
    {"calls": [act(WAIT, MOVE, CLICK, SCROLL, press("L"))]},
    {"calls": [FINISH]},
]
ENTRY = [{"calls": [["finish", {"statement": "I looked around."}]]}]
CARRIED = [{name: how for name, how in turn.items() if name != "quota_after"} | ({"quota_after": True} if number == 1 else {}) for number, turn in enumerate(TURNS)]


def at(x: int, y: int) -> tuple:
    return ("move", x + 100, y + 50)  # where the fake window stands on its screen


def keys(*names: str) -> list[tuple]:
    return [("key", name, True) for name in names] + [("key", name, False) for name in reversed(names)]


# Three keys at which the fake program closes: with which code, and by which press of the solver, or 0 where it closes by itself, as it does when
# Windows or a person asks its window to.
CLOSES = {"Q": (0, 7), "W": (driver.UNSAVED_EXIT, 7), "X": (0, 0), "Y": (driver.UNSAVED_EXIT, 0)}

# The events of each action, written down by hand and not asked of window.events.
EVENTS = {json.dumps(action, sort_keys=True): events for action, events in (
    *((press(name), keys(name)) for name in ("U", "R", "F", "P", "Enter", "L", *CLOSES)), (press("S", "Ctrl"), keys("Ctrl", "S")),
    (HOLD, [("key", "Shift", True)]), (RELEASE, [("key", "Shift", False)]), (WAIT, []), (MOVE, [at(5, 6)]),
    (TYPE, [("letter", 104, True), ("letter", 104, False), ("letter", 105, True), ("letter", 105, False)]),
    (CLICK, [at(10, 20), ("button", "left", True), ("button", "left", False)]), (SCROLL, [at(30, 40), ("wheel", -1), ("wheel", -1)]),
    (DRAG, [at(20, 30), ("button", "left", True), *(at(20 + 10 * step, 30 + 10 * step) for step in range(1, 11)), ("button", "left", False)]))}


def events_of(action: dict) -> list[tuple]:
    return EVENTS[json.dumps(action, sort_keys=True)]


# ---- the places and the faults -----------------------------------------------------------------------------------------

@dataclass(frozen=True)
class Place:
    """One call to the outside: which (`kind`, `op`, `target`), and what the driver was doing: in which `sitting` and `part`, and `inside` of
    writing which row of the evidence or after which (`phase`). `nth` counts the calls that are alike in all that."""
    number: int
    kind: str
    op: str
    target: str
    sitting: int
    part: str
    phase: str
    inside: bool
    nth: int
    site: str
    at: float = 0.0  # when, by the clock here

    def __str__(self) -> str:
        return f"{self.number} ({self.part}, sitting {self.sitting}, {'in' if self.inside else 'after'} {self.phase!r}: {self.op} {self.target})"


KINDS = ("file_write", "file_read", "file_copy", "file_rename", "file_sync", "client_start", "client_send", "client_reply", "window_send",
         "window_draw", "program_start", "program_look", "program_close", "clock", "api")
FAULTS = ("die_after", "truncated", "os_error", "disk_full", "disk_busy", "silence", "duplicate", "signal", "lost", "crash", "late")
CHANGES = ("file_write", "file_copy", "file_rename", "client_start", "client_send", "window_send", "program_start", "program_close")
MORE = ("quota", "near", "busy", "poor")  # with --carry: the quota is used up, or nearly; the API has no room, or the account has no money
API = {"connect": ("os_error", "silence"), "request": ("die_after", "os_error", "silence", "busy", "poor"), "answer": ("os_error", "silence", "late"),
       "read": ("die_after", "truncated", "os_error")}


PLAYS = ("told", "reply", "decision", "input", "became", "left", "let", "seen", "refused", "moment", "note")  # the rows between the first picture and the end


def same(place: Place, fault: str) -> tuple | None:
    """The name under which places count as one for this fault, or None if it does not fit there. Each merging has its reason:

    die_after   A death leaves behind what is on the disk, in the window and at the client. So only the calls that change one of these are
                places for it, and in the task every row, event and message is one; the death just before a call is the one after the call before
                it. A look, a picture, a read, a clock and a word of the client change nothing until a row says it. As one count: the moves of a
                drag after its first; what comes before the first picture and after the end in the second conversation and the third; an entry's
                calls in each entry; a fresh file that nobody has put into its place, for it is written again; the rows `client`, which no later
                driver reads; the mark that names a row which is there, whatever row it is; and the mark before a row and a row of the private
                record, each for each kind of row, because the next driver mends them by what the evidence says.
    truncated   What was written before is as after a death; what is left of a row is healed by its kind. So once for each file, part and sitting, and in a
                log for each kind of row. Each reply of the client is cut off in its middle, and one of each kind before its last event.
    os_error    The system refuses this file for LASTS seconds, longer than the driver tries again. What follows is the driver's own doing, which
                depends on the kind of row that it is about, at the evidence's own log on the row, and at a read on the line of code that wanted
                the file. A call that is no file's fails once.
    disk_full   As long, half of what is written to this file gets there, and then the system says no. No code asks which error it is.
    disk_busy   The call is made again until it goes, and answers the same. So once for each line of code that makes it and each file.
    silence, signal   What the driver waits for is the same after the same row in the same conversation.
    lost        Each event of the task, a drag's moves as above.
    duplicate   It ends the unit or changes nothing: once for each kind of word after each row.
    crash, late What the driver sees next decides: once for each kind of look, picture, event or wait after each kind of row.
    quota, near The client says it in place of a word, or before it: at each of its words.
    at the API  A death at each request and each answer, because each costs money; all else at the first and at a later one of a conversation."""
    kind, target, task, about = place.kind, place.target, place.part == "task", place.phase.partition(" ")[0]
    if kind == "api":
        return (place.part, place.sitting, place.op, place.nth if fault == "die_after" else min(place.nth, 2)) if fault in API[place.op] else None
    if fault in MORE:
        return (place.part, place.sitting, place.phase, place.op) if kind == "client_reply" and fault in ("quota", "near") else None
    where = (place.part, 0 if not task else place.sitting if about in PLAYS else min(place.sitting, 2))
    call, fresh = (kind, place.op, target), target.endswith("(new)")
    each = (*where, place.phase, place.inside, *call, min(place.nth, 2) if target == "move" else place.nth)
    if fault == "die_after":
        if kind not in CHANGES or place.op == "open rb+":
            return None
        if target == "choices" or target == "mark" and place.nth == 1 and place.inside:
            return (place.part, about, target)
        if fresh or target in ("frame", "mark") or place.inside and about == "client" or place.part == "start":
            return (*(where if not fresh else ()), *call)
        return each
    if fault == "truncated":
        if kind == "file_write" and place.op != "open rb+" or kind == "file_copy":
            return (*(where if not fresh else ()), kind, target) if target != "log" else (place.part, about, kind, target)
        return (each if place.op == "begin" else (place.part, *call, place.phase)) if kind == "client_reply" and place.op in ("begin", "end") else None
    if fault == "os_error":
        if kind == "file_read":
            return (place.part, about if task else "", target, place.site)
        if target == "log":
            return (place.part, place.phase if task else about, *call)
        if kind == "clock" or "mark" in target or "(new)" in target or kind == "file_sync":
            return None if kind == "clock" else (place.part, *call)
        return (place.part, about if task else "", *call[:2 if kind == "window_send" else 3])
    if fault == "disk_full":  # only a write can leave half of it
        return (place.part, target, place.site) if kind == "file_write" and place.op != "open rb+" else None
    if fault == "disk_busy":
        return (kind, target, place.site) if kind.startswith("file_") else None
    if fault == "silence":
        if kind == "client_reply":
            return (*where, place.phase, *call)
        return (place.part, about, *call[:2]) if kind in ("client_start", "window_draw", "program_start", "program_close") \
            or place.op in ("windows", "answers", "front", "empty clipboard") else None
    if fault == "signal":
        return (*where, place.phase, *call) if kind == "client_reply" and place.part != "start" else None
    if fault == "duplicate":
        return (place.part, place.phase, *call) if kind == "client_reply" else None
    if fault == "lost":
        return each if kind == "window_send" else None
    if fault == "crash":
        return (place.part, about, *call[:2]) if kind in ("window_send", "window_draw", "program_look", "clock") else None
    return (place.part, about, place.site) if fault == "late" and kind == "clock" else None


@dataclass
class Fault:
    """What goes wrong, and where: at the place with this `number`, at the first that `where` says yes to, or, for the second of a pair, at the
    `nth` different place of the taking up, with the `pick`ed one of the faults that fit it."""
    kind: str = ""
    number: int = 0
    where: Callable[[Place], bool] | None = None
    nth: int = 0
    pick: int = 0
    lasts: float = 0  # how many seconds, if not as long as such a fault lasts otherwise
    place: Place | None = None  # where it fell

    def __str__(self) -> str:
        return f"{self.kind} at {self.place}" if self.place else f"{self.kind or 'the second fault'} never reached its place"


HELPERS = ("retry_busy", "data", "write_fresh", "replaced", "append", "cut", "write")  # of spend.py
LASTS, BUSY = 20.0, 2.5  # seconds that a disk is broken or full, and that another program holds a file; the driver tries for 5


class Probe:
    """Sees every call to the outside, and lets the faults fall."""

    def __init__(self, faults: list[Fault], clock: Clock) -> None:
        self.faults, self.clock, self.places, self.keep = faults, clock, [], False
        self.number, self.sitting, self.folder, self.phase, self.inside = 0, 0, "", "the start", False
        self.dead, self.quiet, self.alike, self.met, self.doing, self.opened = False, 0, Counter(), set(), "", ""
        self.refused: dict[str, tuple[float, type[OSError]]] = {}  # until when the system refuses a file, and with which error
        self.full: dict[str, float] = {}  # until when there is no room for more in it
        self.lasts = 0.0  # of the last fault that fell
        self.ill = "", 0.0  # what the API answers to every request, and until when

    def begin(self) -> None:
        self.sitting, self.folder, self.phase, self.inside, self.dead = self.sitting + 1, "", "the start", False, False

    @property
    def part(self) -> str:
        return "task" if self.folder == "evidence" else "entry" if self.folder else "start"

    def alive(self) -> None:
        if self.dead:
            raise Died

    def die(self) -> None:
        self.dead = True
        raise Died

    @contextlib.contextmanager
    def unseen(self) -> Iterator[None]:
        """What the drill itself does is no place."""
        self.quiet += 1
        try:
            yield
        finally:
            self.quiet -= 1

    def row(self, folder: str, kind: str, fields: dict) -> None:
        """The driver writes this row now."""
        more = ""
        if kind == "input":
            more = self.doing = " ".join(str(fields["action"][name]) for name in ("do", "key") if name in fields["action"])
        elif kind == "became":
            more = self.doing
        elif kind == "decision":
            more = fields.get("name") or fields["what"]
        elif kind == "client":
            more = str(fields["report"].get("type"))
        elif kind == "reply":
            more = "with a call" if any(block["type"] == "tool_use" for block in fields["reply"]["content"]) else "without a call"
        elif kind == "record":
            more = fields["state"]
        elif kind == "told":
            more = "with a picture" if fields["frame"] else "in words"
        self.folder, self.phase, self.inside = folder, f"{kind} {more}".strip(), True

    def at(self, kind: str, op: str, target: str = "", path: str | None = None) -> str | None:
        """A call to the outside. It raises what goes wrong before or in place of the call, and answers what the fake has to do itself."""
        self.alive()
        if self.quiet:
            return None
        if path in self.refused:
            until, error = self.refused[path]
            if self.clock.now < until:
                raise error(errno.EACCES if error is PermissionError else errno.EIO, "the system refuses it", path)
            del self.refused[path]
        self.number += 1
        alike = (self.sitting, self.part, self.phase, self.inside, kind, op, target)
        self.alike[alike] += 1
        frame, site = sys._getframe(1), ""
        while frame and not site:
            name = Path(frame.f_code.co_filename)  # the line that wanted it, and not the helpers that all calls to the disk go through
            site = f"{name.name}:{frame.f_lineno}" if name.parent == K2 and frame.f_code.co_name not in HELPERS else ""
            frame = frame.f_back
        place = Place(self.number, kind, op, target, self.sitting, self.part, self.phase, self.inside, self.alike[alike], site, self.clock.now)
        if self.keep:
            self.places.append(place)
        fault = next((one for one in self.faults if not one.place and self.falls(one, place)), None)
        if fault is None:
            return "disk_full" if kind == "file_write" and op != "open rb+" and self.clock.now < self.full.get(path, 0) else None
        fault.place, self.lasts = place, fault.lasts
        if kind.startswith("file_") and fault.kind in ("disk_busy", "os_error"):
            error = PermissionError if fault.kind == "disk_busy" else OSError
            self.refused[path] = self.clock.now + (fault.lasts or (BUSY if fault.kind == "disk_busy" else LASTS)), error
            raise error(errno.EACCES if error is PermissionError else errno.EIO, "the system refuses it", path)
        if fault.kind == "disk_full":
            self.full[path] = self.clock.now + (fault.lasts or LASTS)
        if fault.kind in ("busy", "poor"):
            self.ill = fault.kind, self.clock.now + fault.lasts
        if fault.kind == "os_error" and not kind.startswith("client_"):
            raise OSError(errno.EIO, "the system says no")
        return fault.kind

    def falls(self, fault: Fault, place: Place) -> bool:
        if fault.number:
            return fault.number == place.number
        if fault.where:
            return fault.where(place)
        if not self.faults[0].place or self.faults[0].place.sitting == place.sitting:
            return False
        fits = [kind for kind in FAULTS if same(place, kind)]
        name = (place.part, place.phase, place.inside, place.kind, place.op, place.target)
        if not fits or name in self.met:
            return False
        self.met.add(name)
        fault.kind = fits[fault.pick % len(fits)]
        return len(self.met) == fault.nth


class Clock:
    """Time passes only while somebody sleeps or waits."""
    strftime, gmtime = staticmethod(time.strftime), staticmethod(time.gmtime)

    def __init__(self) -> None:
        self.now, self.ticks, self.probe = 0.0, 0, None

    def monotonic(self) -> float:
        self.probe.alive()
        return self.now

    def time(self) -> float:
        self.probe.alive()
        return 1_800_000_000.0 + self.now  # Run.began

    def perf_counter_ns(self) -> int:
        self.probe.alive()
        self.ticks = max(self.ticks + 1_000, round(self.now * 1e9))
        return self.ticks

    off: float | None = None  # when the machine goes off while nothing but conduct.py runs

    def pass_(self, seconds: float) -> None:
        self.now += max(0.0, seconds)
        if self.off is not None and self.now >= self.off and self.probe.quiet:
            self.off = None
            raise Died
        if self.now > MOST_TIME:
            raise Hangs

    def sleep(self, seconds: float) -> None:
        fault = self.probe.at("clock", "sleep")
        if fault == "crash":
            self.probe.crash()
        self.pass_(seconds + (3600 if fault == "late" else 0))


# ---- the disk ----------------------------------------------------------------------------------------------------------

FILES = [(re.compile(form), name) for form, name in (
    (r"unit/(evidence|entry-\d+)/log-\d+\.jsonl", "log"), (r"unit/[^/]+/frames/.*", "frame"), (r"unit/[^/]+/ends-\d+\..*", "ends"),
    (r"unit/unit\.json", "the unit's file"), (r"unit/starts\..*", "the starts"), (r"spend/units/[^/]*\.program\..*|spend/programs/.*", "seal"), (r"spend/units/.*", "mark"),
    (r"spend/ledger\.jsonl", "ledger"), (r"spend/head\..*", "head"), (r"rec/.*/stream\.jsonl", "stream"), (r"rec/.*/choices\.jsonl", "choices"),
    (r"worlds/[^/]*-client-\d+/(.*)", None), (r"worlds/.*/journal", "journal"), (r"worlds/.*/(ready\.json|previews|godot\.log)", None),
    (r"worlds/.*", "a file of the world"), (r"unit/strays/.*", "stray"), (r"program/.*", "a file of the program"), (r"made/.*", "the start state"), (r".*", "other"))]


@functools.lru_cache(maxsize=256)
def digest_of(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


class Torn:
    """A file of which only half of the first write gets to the disk, or whose writer dies once all is written."""

    def __init__(self, file, fault: str, probe: Probe) -> None:
        self.file, self.fault, self.probe = file, fault, probe

    def write(self, data) -> int:
        if self.fault == "die_after":
            return self.file.write(data)
        self.file.write(data[:max(1, len(data) // 2)])
        self.file.flush()
        if self.fault == "truncated":
            self.file.close()
            self.probe.die()
        raise OSError(errno.ENOSPC, "the disk is full")

    def __enter__(self):
        return self

    def __exit__(self, *_: object) -> None:
        self.file.close()
        if self.fault == "die_after" and not self.probe.dead:
            self.probe.die()

    def __getattr__(self, name: str):
        return getattr(self.file, name)


def really(step: Callable, *given, **more):
    """A call to the disk that is there. Another program may hold a new file for a moment, as a virus scanner does. The driver waits for that by
    the drill's clock, on which its five seconds are over at once, so here they are waited for in truth."""
    until = REAL.monotonic() + spend.BUSY_SECONDS
    while True:
        try:
            return step(*given, **more)
        except PermissionError:
            if REAL.monotonic() >= until:
                raise
            REAL.sleep(0.01)


def disk(probe: Probe, roots: list[Path]) -> list:
    """The patches under which every file below these folders is a place. Locks are none: the system frees them itself."""
    starts = [os.path.normcase(os.path.abspath(root)) + os.sep for root in roots]

    @functools.lru_cache(maxsize=None)
    def named(path: str) -> str | None:
        full = os.path.normcase(os.path.abspath(path.removeprefix("\\\\?\\")))
        for start in starts:
            if full.startswith(start):
                place = full[len(start):].replace("\\", "/")
                if place.endswith((".lock", "/lock")):
                    return None
                found, name = next((match, name) for form, name in FILES if (match := form.fullmatch(place)))
                return (name or found[1]) + (" (new)" if place.endswith((".new", ".part")) else "")
        return None

    def opened(file, mode="r", *more, **given):
        probe.alive()
        name = None if probe.quiet or isinstance(file, int) else named(os.fspath(file))
        if name is None:
            return really(REAL.open, file, mode, *more, **given)
        writes = set(mode) & set("wax+")
        probe.opened = name if writes else probe.opened
        fault = probe.at("file_write" if writes else "file_read", f"open {mode}" if "+" in mode else "write" if writes else "read", name, os.fspath(file))
        real = really(REAL.open, file, mode, *more, **given)
        return Torn(real, fault, probe) if fault else real

    def replaced(of, to):
        name = named(os.fspath(to))
        fault = name and probe.at("file_rename", "put in place", name, os.fspath(to))
        really(REAL.replace, of, to)
        if fault:
            probe.die()

    def synced(number: int) -> None:
        probe.at("file_sync", "sync", probe.opened, f"sync {probe.opened}")

    def copied(of, to, *more):
        name = named(os.fspath(to))
        fault = name and probe.at("file_copy", "copy", name, os.fspath(to))
        if fault == "truncated":
            with REAL.open(of, "rb") as file, REAL.open(to, "wb") as half:
                half.write(file.read()[:3])
            probe.die()
        really(REAL.copy, of, to, *more)
        if fault:
            probe.die()
    return [mock.patch("builtins.open", opened), mock.patch.object(io, "open", opened), mock.patch.object(os, "replace", replaced),
            mock.patch.object(os, "fsync", synced)] + ([mock.patch.object(shutil._winapi, "CopyFile2", copied)] if REAL.copy else [])


# ---- the program -------------------------------------------------------------------------------------------------------

def canon(value: object) -> bytes:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")


class Host:
    """The program's session: its journal, and its half of the private record."""

    def __init__(self, folder: Path, line: Line | None, number: int, clock: Clock) -> None:
        self.path, self.line, self.clock = folder / "journal", line, clock
        self.rows, self.last, self.works = 0, "", {"dispatch": 0, "job": 0}
        folder.mkdir(parents=True, exist_ok=True)
        found = [frame for _, frame in private_record.frames(self.path.read_bytes())] if self.path.exists() else []
        self.order = sum("transaction" in frame for frame in found)
        first = {"record": "command_session", "epoch": number, "identity": fakes.FULL, "start": record.sha(b"solved"), "session": "s"}
        self.write({"record": "command_epoch", "epoch": number} if found else first)
        self.row("opening", opening=1, genesis=record.sha(canon(found[0] if found else first)), epoch=number)

    def write(self, frame: dict) -> None:
        with open(self.path, "ab") as file:
            file.write(fakes.frame(**frame))

    def row(self, kind: str, **fields: object) -> None:
        if self.line:
            self.rows += 1
            body = canon({"at": self.clock.perf_counter_ns(), "from": "host", "kind": kind, "launch": self.line.launch, "seq": self.rows, **fields})
            self.last = record.sha(body)
            self.line.hear(body + b"\n")

    def turn(self, name: str) -> None:
        self.order += 1
        command, post = f"{name}#{self.order}", record.sha(f"{name} {self.order}".encode())
        self.write({"record": "command_action", "transaction": {"command": command, "order": self.order, "post": post, "row": "twist.apply"}})
        self.works["dispatch"] += 1
        number = {"id": self.works["dispatch"], "work": "dispatch"}
        self.row("begin", **number, command=record.sha(command.encode()), opening=1)
        self.row("action", **number, order=self.order, state=post)
        self.row("end", **number, fate="committed")

    def stop(self, by: int = 0) -> None:
        """The program closes: at a press of the solver, whose number it names, or `by` nobody that it knows of."""
        self.works["dispatch"] += 1
        number, exits = {"id": self.works["dispatch"], "work": "dispatch"}, record.sha(b"app.exit")
        self.row("begin", **number, command=record.sha(b"an exit"), opening=1)
        self.row("dispatch", id=number["id"], press=by, events=0, row=exits, previews=0, look=0, decision=0)
        self.row("end", **number, fate="completed")
        self.row("closing", opening=1)
        self.row("stop", lost=0)
        if self.line:
            self.line.hear(canon({"last": self.last, "rows": self.rows, "works": self.works}) + b"\n")


class Line:
    """private_record.Line without its pipe and its thread: what the program hands over is there at once."""

    def __init__(self, launch: int, hear: Callable[[bytes], None]) -> None:
        self.launch, self.hear, self.environment, self.given = launch, hear, {private_record.VARIABLE: f"{launch} 99"}, {"line": self}
        self.thread = SimpleNamespace(join=lambda seconds: None, is_alive=lambda: False)

    def close(self) -> None:
        pass


@functools.lru_cache(maxsize=16)
def pixels(tag: int) -> bytes:
    """A picture whose first pixel says which one it is."""
    return struct.pack("<I", tag | 0x01000000) + b"\x55" + bytes(4 * driver.SIZE[0] * driver.SIZE[1] - 5)


DRAWN: dict[bytes, bytes] = {}


def png(data: bytes, width: int, height: int) -> bytes:
    """window.png, once for each picture."""
    name = hashlib.sha256(data).digest() + bytes([height % 251])
    if name not in DRAWN:
        DRAWN[name] = REAL.png(data, width, height)
    return DRAWN[name]


@functools.lru_cache(maxsize=None)
def tag_of(picture: bytes) -> int:
    """Which picture this is, by its first pixel."""
    red, green, blue = zlib.decompressobj().decompress(picture[picture.index(b"IDAT") + 4:], 4)[1:]
    return red << 16 | green << 8 | blue


class Windows:
    """window.Api, with one window of the program. It keeps for itself every event that went in: `run.seen`."""
    OURS, OTHER = 11, 22

    def __init__(self, run: Run) -> None:
        self.run, self.probe, self.clock, self.pid = run, run.probe, run.clock, 77
        self.probe.crash = self.crash
        self.exit, self.focus, self.down, self.place, self.world, self.host = 1, self.OTHER, set(), (0, 0), None, None
        self.tag, self.starts, self.up, self.committed = 1, 0, 0, 0
        self.silent: dict[str, float] = {}  # which calls it does not answer, and until when

    def at(self, kind: str, op: str, target: str = "") -> bool:
        """A call of the driver. It answers whether the program is silent there, from now on until its next start, or as long as the fault lasts."""
        fault = self.probe.at(kind, op, target)
        if fault == "crash":
            self.crash()
        elif fault == "silence":
            self.silent[op] = self.clock.now + (self.probe.lasts or math.inf)
        elif fault == "die_after":
            self.dying = True
        return self.clock.now < self.silent.get(op, 0)

    dying = False

    def gone(self, answer=None):
        """The end of a call: the driver dies here, if it was to die after it."""
        if self.dying:
            self.dying = False
            self.probe.die()
        return answer

    def crash(self) -> None:
        """The program dies, and has said nothing."""
        self.exit, self.host = (3221225477 if self.exit is None else self.exit), None

    def poll(self) -> int | None:
        self.probe.alive()
        return self.exit

    def start(self, command: list[str], environment: dict[str, str], folder: Path, given: dict | None = None):
        silent = self.at("program_start", "start")
        with self.probe.unseen():
            self.world, self.exit, self.focus, self.up, self.committed, self.silent = folder, None, self.OTHER, 0, 0, {}
            self.starts, self.tag, self.events = self.starts + 1, self.tag + 1, Path(environment["M600_EVENTS_DIR"])
            self.run.saw("start", folder.name)
            line = (given or {}).get("line")
            if line:
                keep = line.hear
                line.hear = lambda data: (self.run.saw("host", data), keep(data))
            self.host = Host(folder / "session", line, self.starts, self.clock)
            if not silent:
                (self.events / "ready.json").write_text(json.dumps(fakes.READY | {"build": environment["M600_BUILD_IDENTITY"]}), encoding="utf-8")
                (self.events / "godot.log").write_text(fakes.LOG.format(fakes.CARD), encoding="utf-8")
                (self.events / "previews").write_bytes(b"")
            for name in self.run.leaves:
                path = surroundings.far(folder / name)
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(fakes.frame(record="command_session", identity=fakes.FULL, session="deep", start="0" * 64))
        return self.gone(self)

    def ends(self, code: int, by: int = 0) -> None:
        if self.exit is None:
            with self.probe.unseen():
                self.host.stop(by)
            self.exit, self.host = code, None

    def killed(self) -> None:
        """The system ends the job of a driver that died. The keys stay as they are. What else hung is over until the next start."""
        self.silent = {}
        self.exit, self.host, self.focus = 1 if self.exit is None else self.exit, None, self.OTHER

    def end_job(self) -> None:
        if not self.at("program_close", "end the job"):
            self.exit, self.host = 1 if self.exit is None else self.exit, None
        self.gone()

    def ask_to_close(self, handle: int) -> None:
        if not self.at("program_close", "ask to close"):
            self.ends(0)
        self.gone()

    def windows(self) -> list[int]:
        return [] if self.at("program_look", "windows") or self.exit is not None else [self.OURS]

    def screen(self, handle: int | None = None) -> dict:
        self.at("program_look", "screen")
        return fakes.SCREEN | {"card": fakes.CARD}

    def exists(self, handle: int) -> bool:
        self.probe.alive()
        return handle == self.OURS and self.exit is None

    def answers(self, handle: int) -> bool:
        return not self.at("program_look", "answers") and self.exit is None

    def size(self, handle: int) -> tuple[int, int]:
        return driver.SIZE

    def front(self) -> int | None:
        silent = self.at("program_look", "front")
        return self.OTHER if silent or self.exit is not None else self.focus

    def bring_to_front(self, handle: int) -> list[list]:
        self.at("program_look", "bring to front")
        self.focus = handle
        return []

    def on_screen(self, handle: int, x: int, y: int) -> tuple[int, int]:
        return x + 100, y + 50

    def pointer(self) -> tuple[int, int]:
        return self.place

    def under(self, x: int, y: int) -> int | None:
        return self.OURS if self.exit is None else self.OTHER

    def is_down(self, name: str) -> bool:
        self.probe.alive()
        return name in self.down

    def keyboard(self, handle: int) -> int:
        self.at("program_look", "keyboard")
        return window.US

    def empty_clipboard(self, own: bool) -> bool:
        return not self.at("program_look", "empty clipboard")

    def draw(self, handle: int, width: int, height: int) -> bytes | None:
        if self.at("window_draw", "draw"):
            self.clock.pass_(window.OPEN + window.REST + 1)  # a call that hangs, and not one look at the clock meanwhile
            raise TimeoutError
        return pixels(self.tag) if self.exit is None else None

    def send(self, event: tuple) -> bool:
        fault = self.probe.at("window_send", "send", " ".join(map(str, event[:2])) if event[0] != "move" else "move")
        if fault == "lost":
            return False
        if fault == "crash":
            self.crash()
        self.run.saw("event", event)
        if event[0] == "move":
            self.place = event[1:]
        elif event[0] in ("key", "button"):
            (self.down.add if event[2] else self.down.discard)(event[1])
        if event[0] in ("key", "letter") and not event[2] and self.exit is None:
            self.does(event[1])
        if fault == "die_after":
            self.probe.die()
        return True

    def does(self, key: str | int) -> None:
        """What the program makes of a key that was let go."""
        self.tag += 1
        if type(key) is int or key in ("Shift", "Ctrl"):
            return
        if key in CLOSES:
            self.ends(*CLOSES[key])
            return
        with self.probe.unseen():
            if key == "P":
                self.up += 1
                with open(self.events / "previews", "ab") as file:
                    file.write(b"preview\n")
            elif key != "Enter":
                self.host.turn(key)
            elif self.up > self.committed:
                self.committed = self.up
                self.host.turn("the preview")


# ---- the client --------------------------------------------------------------------------------------------------------

class Box(queue.Queue):
    """A queue of serve.py. What the driver puts into `messages` or `answers` is with the client at once, and an empty `inbox` asks the client for
    its next word. A client without one lets the time pass."""
    client, op = None, ""

    def put(self, item, block=True, timeout=None) -> None:
        if not self.op:
            return super().put(item)
        if item is None:
            return None
        fault = self.client.run.probe.at("client_send", self.op)
        if fault == "os_error":
            self.client.gone()
        else:
            self.client.hears(self.op, json.loads(item))
        if fault == "die_after":
            self.client.run.probe.die()

    def get(self, block=True, timeout=None):
        self.client.run.probe.alive()
        while self.empty() and self.client.speaks():
            pass
        try:
            return super().get(block=False)
        except queue.Empty:
            self.client.run.clock.pass_(timeout)
            raise


class Client:
    """Claude Code and the solver behind it, with the fields that the real client sends. It keeps for itself each message that it got and each
    whole reply that it gave: `run.seen`."""

    def __init__(self, run: Run, boxes: list[Box], folder: Path) -> None:
        self.run, (self.inbox, messages, answers) = run, boxes
        self.inbox.client = messages.client = answers.client = self
        messages.op, answers.op = "message", "answer"
        with run.probe.unseen():
            self.prompt = (folder / "prompt.txt").read_text(encoding="utf-8")
        self.trial = "check a connection" in self.prompt
        self.entry = "Nobody has given you a task" in self.prompt
        self.words: list[tuple] = []  # what it is going to say: the kind of the word, and how
        self.calls, self.call, self.after, self.shown, self.silent, self.wait, self.waited = [], None, {}, False, False, None, False
        self.whole = {"calls": []}

    def ask(self, method: str, **params: object) -> tuple:
        meta = {"io.modelcontextprotocol/protocolVersion": serve.MODERN, "io.modelcontextprotocol/clientCapabilities": {}}
        return "asked", {"jsonrpc": "2.0", "id": self.run.count("asked"), "method": method,
                         "params": params | {"_meta": meta | params.pop("_meta", {})}}

    def gone(self) -> None:
        """It has ended, and says nothing more."""
        self.inbox.put(("gone", "the client has ended"))
        self.silent = True

    def hears(self, op: str, message: dict) -> None:
        """A message, or the answer to a request."""
        if op == "message":
            blocks = message["message"]["content"]
            pictures = [block["source"]["data"] for block in blocks if block["type"] == "image"]
        else:
            blocks = message.get("result", {}).get("content")
            if blocks is None:
                return  # to its own questions about the server
            pictures = [block["data"] for block in blocks if block["type"] == "image"]
        said = "\n".join(block["text"] for block in blocks if block["type"] == "text")
        self.run.saw("given", {"prompt": self.prompt, "how": op, "text": said, "refused": bool(message.get("result", {}).get("isError")),
                               "tag": self.run.api.tag, "pictures": pictures}, self.trial)
        if op == "answer":
            self.words.append(("tool result", ("report", {"type": "user", "message": {"role": "user", "content": [
                {"type": "tool_result", "tool_use_id": self.call, "content": blocks}]}})))
            if self.calls:
                self.next_call()
                return
        elif not self.shown:
            self.shown = True
            self.words += [("", self.ask("server/discover")), ("", self.ask("tools/list")), ("init", ("report", {
                "type": "system", "subtype": "init", "tools": [serve.PREFIX + name for name in self.tools()],
                "mcp_servers": [{"name": serve.SERVER, "status": "connected"}], "model": spend.MODEL, "apiKeySource": "none"}))]
        after, self.after = self.after, {}
        if after.get("quota_after") and not self.run.state.quota_was:
            self.run.state.quota_was = True
            self.run.state.full = self.run.clock.now + (ANEW if self.run.carry else QUOTA_WAIT)
            self.words += [("quota", self.quota("rejected")), ("", None)]  # and then nothing more
            return
        if self.run.carry and self.run.clock.now < self.run.state.full:
            self.words += [("", self.quota("rejected")), ("", None)] if not self.run.state.near else [("", self.quota("allowed_warning"))]
            if not self.run.state.near:
                return
        self.replies(said)

    def tools(self) -> list[str]:
        return ["act", "finish"] if self.entry else ["act", "finish", "note"]

    def quota(self, status: str) -> tuple:
        anew = math.ceil(self.run.clock.time() - self.run.clock.now + self.run.state.full)
        return "report", {"type": "rate_limit_event", "rate_limit_info": {
            "status": status, "resetsAt": anew, "rateLimitType": "five_hour", "overageStatus": "rejected", "overageDisabledReason": "out_of_credits",
            "isUsingOverage": False, "unifiedWindows": {"five_hour": {"utilization": 1.0 if status == "rejected" else 0.96, "resetsAt": anew, "status": status},
                                                        "seven_day": {"utilization": 0.3, "resetsAt": anew + 400_000, "status": "allowed"}}}}

    def replies(self, said: str) -> None:
        """The solver's next reply."""
        if self.trial:
            turn, step = {"calls": [] if self.call else [["finish", {"statement": "ready"}]]}, None
        else:
            turn, step = self.run.turn(said, self.entry)
        whole = fakes.reply(turn["calls"], self.run.count("replies"), serve.PREFIX)
        self.after = turn
        events = [("report", {"type": "stream_event", "event": event, "parent_tool_use_id": None}) for event in fakes.stream(whole, spend.MODEL)]
        self.words += [("", turn["think"])] if "think" in turn else []
        for _ in range(turn.get("thinks", 0)):  # it thinks for so many half minutes, and says so after each
            self.words += [("", 30), ("", ("report", {"type": "system", "subtype": "thinking_tokens", "estimated_tokens": 900}))]
        self.words += [("sleep", turn["sleep"])] if "sleep" in turn else []
        self.words.append(("begin", events[:len(events) // 2]))
        self.words += [("quota", self.quota("rejected"))] if "slow" in turn else []
        for event in events[len(events) // 2:-1]:
            self.words += [("", turn["slow"])] if "slow" in turn else []
            self.words.append(("", event))
        self.words.append(("end", [events[-1], ("report", {"type": "assistant", "message": {
            "id": whole["id"], "model": spend.MODEL, "content": whole["content"]}})]))
        self.whole = {"id": whole["id"], "step": step, "calls": [[block["id"], block["name"][len(serve.PREFIX):], block["input"]]
                                                                 for block in whole["content"] if block["type"] == "tool_use"], "content": whole["content"]}
        if whole["stop_reason"] == "tool_use":
            self.calls = [block for block in whole["content"] if block["type"] == "tool_use"]
            self.next_call()
        else:
            self.words += [("", turn["late"])] if "late" in turn else []
            self.words.append(("result", ("report", {"type": "result", "subtype": "success", "is_error": False, "stop_reason": "end_turn"})))

    def next_call(self) -> None:
        block = self.calls.pop(0)
        self.words.append(("call", self.ask("tools/call", name=block["name"][len(serve.PREFIX):], arguments=block["input"],
                                            _meta={serve.CALL: block["id"]})))
        self.coming = block["id"]

    def speaks(self) -> bool:
        """Says the next word into the inbox. False if it has none now."""
        if self.silent or not self.words:
            return False
        op, how = self.words[0]
        if how is None:
            return False
        if op == "sleep":  # not the solver: the whole machine, and the driver with it
            self.words.pop(0)
            self.run.clock.pass_(how)
            return False
        if isinstance(how, (int, float)):  # so many seconds without a word
            self.wait = self.run.clock.now + how if self.wait is None else self.wait
            if self.run.clock.now < self.wait:
                return False
            self.wait = None
            self.words.pop(0)
            return True
        fault = self.run.probe.at("client_reply", op, ("with a call" if self.whole["calls"] else "in words") * (op in ("begin", "end"))) if op and not self.waited else None
        if fault in ("quota", "near"):
            self.run.state.full, self.run.state.near = self.run.clock.now + ANEW, fault == "near"
            self.inbox.put(self.quota("rejected" if fault == "quota" else "allowed_warning"))
            self.silent = fault == "quota"
            if self.silent:
                return True
        self.waited = fault == "signal"  # a person asks for a rest, and the client says nothing for a moment
        if self.waited:
            self.run.rests = True
            return False
        self.words.pop(0)
        said = how if isinstance(how, list) else [how]
        if fault == "silence":
            self.silent = True
            return False
        if fault in ("os_error", "truncated"):
            for one in said[:len(said) // 2] if fault == "truncated" and op == "begin" else ():
                self.inbox.put(one)
            self.gone()
            return True
        if op == "call":
            self.call = self.coming
        if op == "end":
            self.run.saw("reply", self.whole, self.trial)
        if fault == "duplicate" and op == "begin":  # its stream broke off, and the client began anew: that has other names
            said = json.loads(json.dumps(said).replace("msg_", "msg_0").replace("toolu_", "toolu_0")) + said
        elif fault == "duplicate":
            said = said + [("report", {"type": "stream_event", "event": event, "parent_tool_use_id": None}) for event in fakes.stream(
                {"id": self.whole["id"], "stop_reason": "tool_use" if self.whole["calls"] else "end_turn", "content": self.whole["content"]}, spend.MODEL)
            ] if op == "end" else said + said
        for one in said:
            self.inbox.put(one)
        return True


class Job:
    """window.Job for the client: the real `serve.client` starts it, with a box where each queue is."""

    def __init__(self, run: Run) -> None:
        self.run = run

    def start(self, command: list[str], cwd: Path, **given: object) -> SimpleNamespace:
        fault = self.run.probe.at("client_start", "start the client")
        if fault == "os_error":
            raise OSError(errno.EIO, "the client cannot be started")
        client = Client(self.run, self.run.boxes[-3:], cwd)
        client.silent = fault == "silence"
        if fault == "die_after":
            self.run.probe.die()
        return SimpleNamespace(stdin=io.BytesIO(), stdout=io.BytesIO(), wait=lambda timeout: 0)

    def end(self) -> None:
        pass


class Wire:
    """http.client.HTTPSConnection to the API, and the same solver behind it: it knows of its work what the request holds, and no more. What reached the
    API costs something, whether its answer comes back or not: `run.state.billed`."""

    def __init__(self, run: Run) -> None:
        self.run, self.sock, self.heard, self.cached = run, self, {}, {}

    def __call__(self, host: str, timeout: float) -> Wire:
        assert host == "api.anthropic.com"
        self.settimeout(timeout)
        return self

    def settimeout(self, seconds: float) -> None:
        self.patience = seconds

    def close(self) -> None:
        pass

    def at(self, op: str) -> str | None:
        fault = self.run.probe.at("api", op)
        if fault == "silence":
            self.run.clock.pass_(self.patience)
            raise TimeoutError("timed out")
        if fault == "late":  # the lid was closed for an hour, and the connection is gone
            self.run.clock.pass_(3600)
            raise ConnectionResetError("reset")
        return fault

    def connect(self) -> None:
        self.at("connect")

    def request(self, method: str, path: str, body: bytes, headers: dict) -> None:
        assert (method, path, headers["x-api-key"]) == ("POST", "/v1/messages", KEY)
        fault, asked = self.at("request"), json.loads(body)
        ill, until = self.run.probe.ill
        self.run.state.requests += 1
        if fault in ("busy", "poor") or self.run.clock.now < until:
            self.status, self.data = (529, b'{"type": "error", "error": {"type": "overloaded_error", "message": "Overloaded"}}') if ill == "busy" else (
                400, b'{"type": "error", "error": {"type": "invalid_request_error", "message": "Your credit balance is too low."}}')
        else:
            self.status, self.data = 200, json.dumps(self.replies(asked)).encode()
        self.length = len(self.data)
        if fault == "die_after":
            self.run.probe.die()

    def replies(self, asked: dict) -> dict:
        name, entry = spend.conversation(asked), "Nobody has given you a task" in asked["system"][0]["text"]
        for message in asked["messages"][self.heard.get(name, 0):]:
            for block in message["content"] if message["role"] == "user" else ():
                if block["type"] == "tool_result":
                    self.hears(asked, "answer", block["content"], block["is_error"])
            self.hears(asked, "message", [block for block in message["content"] if block["type"] != "tool_result"] if message["role"] == "user" else [], False)
        self.heard[name] = len(asked["messages"])
        said = "\n".join(block["text"] for outer in asked["messages"][-1]["content"] for block in outer.get("content") or [outer] if block["type"] == "text")
        turn, step = self.run.turn(said, entry)
        self.run.clock.pass_(turn.get("sleep", 0))
        whole = fakes.reply(turn["calls"], self.run.count("replies"))
        now = fakes.tokens(asked, 1_500)
        read = min(self.cached.get(name, 0), now)
        self.cached[name] = now
        self.run.state.billed += 200 * read + 5_000 * (now - read) + 20_000 * 1_500
        self.run.saw("reply", {"id": whole["id"], "step": step, "way": paid.PAID, "content": whole["content"], "calls": [
            [block["id"], block["name"], block["input"]] for block in whole["content"] if block["type"] == "tool_use"]})
        return whole | {"type": "message", "role": "assistant", "model": asked["model"], "usage": {
            "input_tokens": 0, "cache_creation_input_tokens": now - read, "cache_read_input_tokens": read, "output_tokens": 1_500,
            "cache_creation": {"ephemeral_5m_input_tokens": now - read, "ephemeral_1h_input_tokens": 0}}}

    def hears(self, asked: dict, how: str, blocks: list, refused: bool) -> None:
        if blocks:
            self.run.saw("given", {"prompt": asked["system"][0]["text"], "how": how, "text": "\n".join(block["text"] for block in blocks if block["type"] == "text"),
                                   "refused": refused, "tag": self.run.api.tag, "pictures": [block["source"]["data"] for block in blocks if block["type"] == "image"]})

    def getresponse(self) -> Wire:
        self.run.clock.pass_(THINKS)
        self.at("answer")
        return self

    def isclosed(self) -> bool:
        return not self.data

    def read1(self, most: int) -> bytes:
        fault = self.at("read")
        if fault == "die_after":
            self.run.probe.die()
        part, self.data = self.data[:most] if fault != "truncated" else b"", b""
        self.length -= len(part)
        return part


# ---- one run -----------------------------------------------------------------------------------------------------------

@functools.lru_cache(maxsize=1)
def made() -> Path:
    """What each unit starts from: the start state, the program, the sign-in and the list of private texts. No run may change it."""
    folder = fresh()
    (folder / "made" / "EJ4" / "session").mkdir(parents=True)
    (folder / "made" / "EJ4" / "session" / "journal").write_bytes(b"")
    (folder / "login").mkdir()
    fakes.product(folder / "program")
    (folder / "program" / play.NAMED).write_text(json.dumps({"run": "trial"}), encoding="utf-8")
    (folder / "made" / "EJ4.json").write_text(json.dumps({"task": "EJ4", "named": {}, "history": 3, "practice_fixture": None, "state_digest": "d",
                                                          "files_digest": fixtures.digest(folder / "made" / "EJ4")}), encoding="utf-8")
    (folder / "private.txt").write_text(SECRET + "\n", encoding="utf-8")
    return folder


def fresh() -> Path:
    """A new folder by its whole name. The system may give a short one (`RUNNER~1`), and the private record asks for the whole one: a file that is
    written by another name than that of its folder here would be no place."""
    return Path(tempfile.mkdtemp(prefix="k2-drill-")).resolve()


def away(*folders: Path) -> None:
    for folder in folders:
        shutil.rmtree(surroundings.far(folder), ignore_errors=True)


@dataclass
class Sitting:
    """One start of play.py: its answer, or that the driver died, what the fakes saw meanwhile, and which rows of each evidence came."""
    answer: dict | None = None
    died: bool = False
    seen: list[tuple] = field(default_factory=list)
    rows: dict[str, tuple[int, int]] = field(default_factory=dict)
    left: list[str] = field(default_factory=list)  # keys that are still down, and a program that still runs
    way: str = conduct.OWN
    back_at: float | None = None
    began: float = 0.0  # when it began, in seconds since 1970, and by the clock here when its answer was there
    over: float = 0.0


@dataclass
class State:
    """All that a run knows beside its folder, so that another run can go on from here."""
    sittings: list[Sitting] = field(default_factory=list)
    files: dict[str, tuple] = field(default_factory=dict)  # how each file looked after the last sitting, and what stood in it
    counts: Counter = field(default_factory=Counter)
    quota_was: bool = False
    full: float = 0.0  # until when the quota is used up, or if `near`, nearly
    near: bool = False
    billed: int = 0  # what the API has earned so far, in nano-dollars, and with how many requests
    requests: int = 0
    now: float = 0.0
    number: int = 0
    tag: int = 1
    starts: int = 0


@dataclass
class Saved:
    folder: Path
    state: State


class Run:
    """The unit, once, with these faults. `leaves` are files that the program leaves in its world, `may` which of the ends of MAY_END it may have
    beside its `finish`, `plant` is a fault that somebody put into the driver, for the tests of the checks, and `between` is called after each sitting."""

    def __init__(self, *faults: Fault, turns: list[dict] | None = None, limits: dict | None = None, since: Saved | None = None, talk: tuple = (TALK, NEAR),
                 leaves: tuple[str, ...] = (), may: str = "", plant: Callable | None = None, between: Callable[[Run], None] | None = None, keep: bool = False,
                 save: dict[int, Saved] | None = None, carry: bool = False, key: str = KEY, off: float | None = None) -> None:
        self.carry, self.key, self.said = carry, key, []  # `said` is what conduct.py tells the person
        self.faults, self.turns, self.limits, self.talk, self.leaves = list(faults), turns or (CARRIED if carry else TURNS), limits or LIMITS, talk, leaves
        self.state, self.save, self.between = copy.deepcopy(since.state) if since else State(), save, between
        self.rests, self.boxes, self.error, self.bare, self.may = False, [], None, [], may
        self.damaged: list[str] = []
        self.folder = fresh()
        self.unit, self.world = self.folder / "unit", self.folder / "worlds" / "world"
        self.clock, self.began = Clock(), 1_800_000_000.0
        self.clock.off = off
        self.probe = self.clock.probe = Probe(self.faults, self.clock)
        self.api = Windows(self)
        self.probe.keep = keep
        self.clock.now, self.probe.number, self.probe.sitting = self.state.now, self.state.number, len(self.state.sittings)
        self.api.tag, self.api.starts = self.state.tag, self.state.starts
        self.rows: dict[str, list[dict]] = {}
        try:
            with contextlib.ExitStack() as patches:
                for patch in self.patches():
                    patches.enter_context(patch)
                self.prepare(since)
                for patch in plant(self) if plant else ():
                    patches.enter_context(patch)
                self.plays()
                self.found = self.checked()
        finally:
            away(self.folder)

    def patches(self) -> list:
        base, clock, run = made(), self.clock, self
        beside = surroundings.beside

        def put(evidence, kind, **fields):
            run.probe.row(evidence.folder.name, kind, fields)
            try:
                return REAL.put(evidence, kind, **fields)
            finally:
                run.probe.inside = False

        def search(looks, world, command, added, given):
            real = REAL.at(looks, world, command, added, given)

            def looked(look=real):
                if run.probe.at("program_look", "search") == "interrupt":
                    raise KeyboardInterrupt
                return look()
            looked.closed = lambda: looked(real.closed)
            return looked

        def box():
            run.boxes.append(Box())
            return run.boxes[-1]
        door = lambda authkey: contextlib.nullcontext(SimpleNamespace(address="drill"))  # noqa: E731
        thread = lambda target, args=(), daemon=True: SimpleNamespace(start=lambda: target(*args) if target.__name__ == "draw" else None)  # noqa: E731
        spent = self.folder / "spend" / "ledger.jsonl"
        return [mock.patch.object(spend, "LEDGER", spent), *(mock.patch.object(one, "time", clock) for one in (serve, spend, record, window)),
                mock.patch.object(driver, "TALK", self.talk[0]), mock.patch.object(driver, "NEAR", self.talk[1]),
                mock.patch.object(serve, "queue", SimpleNamespace(Queue=box, Empty=queue.Empty)), mock.patch.object(serve, "Listener", door),
                mock.patch.object(serve, "Job", lambda: Job(run)), mock.patch.object(serve, "threading", SimpleNamespace(Thread=thread)),
                mock.patch.object(window, "threading", SimpleNamespace(Thread=thread)), mock.patch.object(window, "png", png),
                mock.patch.object(private_record, "Line", Line), mock.patch.object(private_record.time, "perf_counter_ns", clock.perf_counter_ns),
                mock.patch.object(record.Evidence, "put", put), mock.patch.object(surroundings.Search, "at", search),
                mock.patch.object(surroundings, "private", lambda listed, machine=None: [USER, HOME, SECRET]),
                mock.patch.object(surroundings, "beside", lambda folder: [one for one in beside(folder) if str(run.folder) in one]),
                mock.patch.object(paid, "channel", functools.partial(paid.channel, connect=Wire(self))), mock.patch.object(driver, "PAID_TALK", PAID_TALK),
                mock.patch.object(conduct, "SOON", SOON), mock.patch.object(conduct, "LATER", 1),
                mock.patch.dict(os.environ, {play.KEY: self.key, "USERNAME": USER, "USERPROFILE": HOME}), *disk(self.probe, [self.folder, base])]

    def prepare(self, since: Saved | None) -> None:
        with self.probe.unseen():
            if since:
                shutil.copytree(surroundings.far(since.folder), surroundings.far(self.folder), dirs_exist_ok=True)
            else:
                for name in ("unit", "worlds", "rec"):
                    (self.folder / name).mkdir()
                spend.Ledger().create()
                play.seal("trial", made() / "program", self.api)
            base = made()
            (self.unit / "unit.json").write_text(json.dumps({
                "unit": "trial/EJ/1", "channel": "subscription", "long": True, "limits": self.limits, "start": str(base / "made"), "world": str(self.world),
                "program": str(base / "program"), "command": ["{program}/game.exe", "--log-file", "{events}/godot.log"], "environment": {"M600_CHROME": "1"},
                "safe": True, "ready": {"session": fakes.READY["session"], "services": ["engine", "journal"]}, "private": str(base / "private.txt"),
                "client": ["claude.exe"], "login": str(base / "login"), "record": {"folder": str(self.folder / "rec")}}), encoding="utf-8")
            if self.carry:
                (self.folder / "run.json").write_text(json.dumps({"run": "trial", "units": ["unit"], "carry": True}), encoding="utf-8")

    def count(self, what: str) -> int:
        self.state.counts[what] += 1
        return self.state.counts[what]

    def saw(self, what: str, how: object, trial: bool = False) -> None:
        self.state.sittings[-1].seen.append((what, "trial" if trial else self.probe.folder, how))

    def turn(self, said: str, entry: bool) -> tuple[dict, int | None]:
        """What the solver does after these words, and which decision that is: "Left:" says it. None after a question."""
        if left := re.search(r"Left: (\d+) decisions", said):
            turns, limit = (ENTRY, ENTRY_LIMITS) if entry else (self.turns, self.limits)
            step = limit["decisions"] - int(left[1])
            return turns[step] if step < len(turns) else {"calls": [FINISH]}, step
        return {"calls": {"stop_reason": "end_turn", "content": [{"type": "text", "text": fakes.REPORT}]} if "one JSON object" in said else []}, None

    def sits(self, way: str | None = None, back_at: float | None = None) -> Sitting:
        """One start of play.py, until it answers or dies."""
        sitting = Sitting(way=way or conduct.OWN, back_at=back_at, began=self.clock.time())
        self.state.sittings.append(sitting)
        self.probe.begin()
        self.rests = False
        try:
            sitting.answer = play.play(self.unit / "unit.json", lambda: self.rests, self.api, self.clock, way, back_at)
        except Died:
            sitting.died = True
        except Hangs:
            self.error = "it hangs"
            return sitting
        except Exception as error:  # as play.main says it
            sitting.answer = play.refused(error) | {"named": error.reason if isinstance(error, driver.Stop) else type(error).__name__}
            if not isinstance(error, (driver.Stop, record.Damaged, spend.Failure, OSError)):
                self.bare.append(sitting.answer["reason"])
        self.probe.dead = False
        sitting.left = [f"{name} is down" for name in sorted(self.api.down)] + ["the program runs"] * (self.api.exit is None)
        with self.probe.unseen():
            self.api.killed()
            self.look()
            self.clock.pass_(1 if self.carry else QUOTA_WAIT if sitting.answer and "quota" in sitting.answer.get("note", "") else 60)
            self.state.now, self.state.number, self.state.tag, self.state.starts = self.clock.now, self.probe.number, self.api.tag, self.api.starts
            sitting.over = self.clock.now
            if self.save is not None:
                folder = fresh()
                shutil.copytree(surroundings.far(self.folder), surroundings.far(folder), dirs_exist_ok=True)
                self.save[len(self.state.sittings)] = Saved(folder, copy.deepcopy(self.state))
            if self.between:
                self.between(self)
        return sitting

    def plays(self) -> None:
        """Starts play.py again and again, as a person does it who reads its answer: after a death, a pause and a start that was refused, until it
        answers with the unit's end, or two starts one after the other are refused, nothing has come of them, and no fault fell into the second."""
        before = None
        while len(self.state.sittings) < MOST_STARTS and not self.carry:
            sitting = self.sits()
            if self.error:
                return
            now = {part: len(rows) for part, rows in self.rows.items()}, sitting.answer and sitting.answer["reason"]
            fell = any(fault.place and fault.place.sitting == len(self.state.sittings) for fault in self.faults)
            if not sitting.died and sitting.answer["class"] != "paused" and (sitting.answer["class"] != "not begun" or now == before and not fell):
                return
            before = now
        if self.carry:
            self.conducted()
        else:
            self.error = f"it has no end after {MOST_STARTS} starts"

    def conducted(self) -> None:
        """conduct.py starts play.py. After every second death it is gone too, as if the machine had been, and somebody starts it again. What it does
        itself is no place: it writes nothing that the unit needs. In a run that goes on from another one it hears the answers that this one had."""
        had = list(self.state.sittings)

        def start(path: Path, way: str, back_at: float | None) -> dict | None:
            if had:
                one = had.pop(0)
                self.clock.now = one.over
                return one.answer
            if len(self.state.sittings) >= 2 * MOST_STARTS:
                self.error = f"it has no end after {2 * MOST_STARTS} starts"
                raise Hangs
            quiet, self.probe.quiet = self.probe.quiet, 0
            sitting = self.sits(way, back_at)
            self.probe.quiet = quiet
            if self.error:
                raise Hangs
            if sitting.died and self.probe.number % 2:
                raise Died
            return sitting.answer
        with self.probe.unseen(), contextlib.suppress(Hangs):
            while True:
                try:
                    how = conduct.Conductor(self.folder, start, self.clock, self.said.append).play()
                    if how != "over":
                        self.error = f"conduct.py stops with {how!r}: {self.said[-1:]}"
                    return
                except Died:
                    self.probe.dead = False
                    self.clock.pass_(60)
        self.error = self.error or "it hangs"

    # -- what lies on the disk --

    @property
    def files(self) -> dict[str, bytes]:
        """Every file that lay there after the last sitting."""
        return {name: data for name, (_, data) in self.state.files.items()}

    def taken_back(self, name: str, whole: bytes) -> bytes:
        """The stream of a dead driver without its last row, if that is a `launch` of the driver, and the next driver's `record` row names exactly those
        bytes as cut. The program was never started then: the driver died before `opening`, and `proven` holds launches against openings."""
        start = whole.rfind(b"\n", 0, -1) + 1
        body, part = json.loads(whole[start:])["body"], name.split("/")[1].rsplit("-", 2)[0].split(".")[-1]
        with contextlib.suppress(record.Damaged, OSError, IndexError):
            cut = [row["mended"]["cut"]["stream"] for row in record.read(self.unit / part)[0] if row["kind"] == "record" and row.get("mended")]
            if (body["from"], body["kind"]) == ("driver", "launch") and len(whole) - start in cut:
                return whole[:start]
        return whole

    def look(self) -> None:
        """Reads after a sitting what is new on the disk, and holds what was kept before against what is there now."""
        found, before = {}, self.state.files

        def walk(folder: str, name: str) -> None:
            with os.scandir(folder) as entries:
                for entry in entries:
                    if entry.is_dir():
                        walk(entry.path, f"{name}{entry.name}/")
                    elif entry.name != "lock":
                        looks = entry.stat()
                        looks, there = (looks.st_size, looks.st_mtime_ns), before.get(name + entry.name)
                        found[name + entry.name] = there if there and there[0] == looks else (looks, Path(entry.path).read_bytes())
        walk(str(surroundings.far(self.folder)), "")
        self.state.files = found
        for name, (_, data) in before.items():
            now = found.get(name, (None, None))[1]
            if now is None and name.startswith("rec/"):  # a segment that the evidence never came to know of is kept under a name that is no segment's
                now = found.get(f"rec/left-{name[4:]}", (None, None))[1]
            if re.fullmatch(r"unit/.*/(log-\d+\.jsonl|frames/.*\.png)|rec/.*\.jsonl|spend/ledger\.jsonl", name) and now is not data:
                # A row that a death cut off is completed or taken away by the next driver, and a log may also get the one row that was being written.
                whole = data if name.endswith(".png") else data[:data.rfind(b"\n") + 1]
                if now is not None and name.endswith("/stream.jsonl") and not now.startswith(whole):
                    whole = self.taken_back(name, whole)
                if now is None and whole:
                    self.damaged.append(f"{name} was kept and is gone")
                elif whole and now is not None and (not now.startswith(whole) or name.startswith("unit/") and now[len(whole):].count(b"\n") > 1):
                    self.damaged.append(f"{name} was kept and is another one now")
        sitting = self.state.sittings[-1]
        for part in sorted({name.split("/")[1] for name in found if re.match(r"unit/.*/", name)}):
            had = max((one.rows[part][1] for one in self.state.sittings if part in one.rows), default=0)
            try:
                self.rows[part] = record.read(self.unit / part)[0]
            except record.Damaged as error:
                self.damaged.append(f"{part}: {error}")
            for frame in {row["frame"] for row in self.rows.get(part, ()) if row.get("frame")}:
                if digest_of(found.get(f"unit/{part}/frames/{frame}.png", (None, b""))[1]) != frame:
                    self.damaged.append(f"{part}: the picture {frame} is missing or another one")
            rows = self.rows.get(part, ())
            while had < len(rows) and rows[had]["at"] < sitting.began - 0.01:  # an earlier driver was writing this row when it broke off, and this one put it back
                whose = next(one for one in reversed(self.state.sittings[:-1]) if one.began <= rows[had]["at"] + 0.01)  # not always the one before
                whose.rows[part] = whose.rows[part][0] if part in whose.rows else had, had + 1
                had += 1
            sitting.rows[part] = had, len(rows)

    def checked(self) -> list[str]:
        """What does not hold, each with the name of its check."""
        found = [f"the fault never fell: {fault}" for fault in self.faults if not fault.place]
        with self.probe.unseen():
            for one in CHECKS:
                try:
                    found += [f"{one.__name__}: {what}" for what in itertools.islice(one(self), 3)]
                except Exception as error:  # a check that cannot read what is there has found something too
                    found.append(f"{one.__name__}: it cannot be checked: {driver.fault(error)}")
        return found

    @staticmethod
    def seen(what: str, sitting: Sitting, part: str) -> list:
        """What the fakes saw in a sitting while the driver played this part."""
        return [how for kind, where, how in sitting.seen if kind == what and where == part]

    def slices(self, part: str) -> Iterator[tuple[int, Sitting, list[dict], bool]]:
        """Each sitting in which anything of this part happened: its number, what the fakes saw, its rows, and whether it was cut off: its driver
        died, or could not write down a row, after which it writes none."""
        for number, sitting in enumerate(self.state.sittings, 1):
            of, to = sitting.rows.get(part, (0, 0))
            if to > of or any(where == part for _, where, _ in sitting.seen):
                rows = self.rows[part][of:to]
                yield number, sitting, rows, sitting.died or not rows or rows[-1]["kind"] != "result"

    def end(self) -> str:
        """The reason of the unit's end, as play.py told it at last."""
        answer = self.state.sittings[-1].answer or {"reason": "nothing"}
        return answer.get("named", answer["reason"])


# ---- how a unit may end ------------------------------------------------------------------------------------------------

# The one rule for a unit of 100 hours, written down here and not asked of driver.ENDS: these four end it, and nothing else does. What the client, the
# network, the disk, the clock, the program or the machine do, and what kills the driver, is a pause, and the next start goes on. So no fault that the
# drill makes at a place may end the unit without `finish`. A named case that uses up a limit says itself which of the other ends it may have (`Run.may`).
MAY_END = {"its own finish": ("finish",), "a used-up limit": ("decisions used up", "actions used up", "minutes used up"),
           "evidence that contradicts itself": ("damaged evidence", "Damaged", "incomplete evidence"),  # the last one is a private record's
           "another program or start state": ("wrong identity", "sample data")}
MOST_IDLE = 5  # so many starts in a row without a new decision, and a person is told
QUIET = {"finish", "decisions used up", "actions used up", "minutes used up", "paused", "no reply", "lost focus", "interrupted", "no answer from the program",
         "incomplete evidence", "driver error", "wrong size", "wrong keyboard"}  # after these none is


def excused(run: Run, reason: str) -> bool:
    return reason in MAY_END.get(run.may, ())


# ---- the checks --------------------------------------------------------------------------------------------------------

# What the solver has to be told, letter by letter, as the packet has it; the longer texts stand in solver_prompt.md.
OVER = "This part is over, and nothing more has to be done."
UNSEEN = "What is not done was left out, because the program has put something up that you have not seen yet."
DONE, NOTHING, PART = "done", "not done", "perhaps done, perhaps only in part"
ENTRY_LIMITS = {"decisions": 12, "actions": 80, "minutes": 10}


@functools.lru_cache(maxsize=None)
def words(name: str) -> str:
    return (K2 / "solver_prompt.md").read_text(encoding="utf-8").split(f"<!-- {name}:start -->\n")[1].split(f"\n<!-- {name}:end -->")[0]


def ended(run: Run) -> Iterator[str]:
    """The unit came to `finish`, or the case names another of the four ends in MAY_END. Nothing hangs, and no error of Python comes out bare. Each
    start before the last one was killed, was refused, or was a pause, and a pause tells a person if it has to."""
    if run.error:
        yield run.error
    yield from (f"an error of Python came out: {what}" for what in run.bare)
    if run.error == "it hangs":  # nobody looked at what this start has left
        return
    answer = run.state.sittings[-1].answer or {}
    if (reason := run.end()) != "finish" and not excused(run, reason):
        yield f"the unit ended with {reason!r}: {answer}"
    idle = 0  # starts in a row without a new decision of the task
    for number, sitting in enumerate(run.state.sittings, 1):
        idle, answer = idle + 1, sitting.answer or {"class": ""}
        if any(at_ == number for at_, _, _ in in_play(run, "evidence")):
            idle = 0
        if answer["class"] == "paused":
            met = {answer["reason"], *(reason for reason, _ in answer["also"])}
            if answer["stops_run"] != (idle >= MOST_IDLE or not met <= QUIET):
                yield f"sitting {number}: {idle} starts in a row did nothing, it rests for {sorted(met)}, and a person is {'' if answer['stops_run'] else 'not '}told"
        elif number < len(run.state.sittings) and not sitting.died and answer["class"] != "not begun":
            yield f"sitting {number} ended the unit, and it was started again"


def answers(run: Run) -> Iterator[str]:
    """What play.py answered is what stands in the evidence, and if it had a window, no key is down afterwards and no program runs."""
    for number, sitting in enumerate(run.state.sittings, 1):
        # A disk that is broken may still be so at the next start, where conduct.py does not wait for a minute.
        answer, fell = sitting.answer, any(fault.place and (fault.place.sitting == number or run.carry and fault.place.kind.startswith("file_")
                                                            and fault.place.sitting < number and sitting.began < run.began + fault.place.at + LASTS) for fault in run.faults)
        if sitting.died:
            continue
        met = {answer["reason"], *(reason for reason, _ in [*answer.get("also", ()), *answer.get("beside", ())])} if answer else set()
        if sitting.left and any(what == "start" for what, _, _ in sitting.seen) and not (fell and met & {"program still runs", "keys still down"} and answer["stops_run"]):
            yield f"sitting {number}: afterwards {', '.join(sitting.left)}"
        if answer is None or answer["class"] == "not begun" or "head" not in answer:
            if not fell and not (answer and excused(run, answer.get("named", answer["reason"]))) and not (  # the client's trial met the used-up quota
                    run.carry and answer and answer["class"] == "paused" and answer.get("quota") and sitting.began < run.began + run.state.full):
                yield f"sitting {number} did not begin: {answer}"
            continue
        # The part that this sitting played last. `found` alone begins nothing: it says what lay there before the entry, and if that fails the task does not begin.
        part = max((part for part, (of, to) in sitting.rows.items() if any(row["kind"] != "found" for row in run.rows[part][of:to])),
                   key=lambda part: (part == "evidence", len(part), part), default=None)
        if part is None:
            if answer["head"] is not None:
                yield f"sitting {number} was told as {answer['reason']!r}, and nothing says so"
            continue
        last = run.rows[part][sitting.rows[part][1] - 1]
        if answer["head"] is None:  # then it is no end yet, and the next start goes on or writes it down
            if not fell or answer["class"] != "paused" or "incomplete evidence" not in met:
                yield f"sitting {number}: nobody could write down the end {answer['reason']}"
        elif last["kind"] != "result":
            yield f"sitting {number} ended with {answer['reason']}, and {part} has no result of it"
        elif any(last[name] != answer[name] for name in ("reason", "note", "used", *("class", "stops_run") * (part == "evidence" and "ledger" not in answer))) and not (
                fell and part != "evidence" and answer["class"] == "paused"):  # an entry that ended, and something beside it that keeps the task from beginning
            yield f"sitting {number} was told as {answer['class']} with {answer['reason']!r}, and {part} says {last['class']} with {last['reason']!r}"


def in_play(run: Run, part: str) -> list[tuple[int, dict, dict]]:
    """Each whole reply of the solver on the disk that was a decision: its sitting, its row, and what the client says of it. One that came after the
    end of a sitting, before the questions, was none: nobody has done anything of it, and the solver is asked anew."""
    said = {reply["id"]: reply for sitting in run.state.sittings for reply in run.seen("reply", sitting, part)}
    found = {row["reply"]["id"]: (number, row, said[row["reply"]["id"]]) for number, _, rows, _ in run.slices(part)
             for row in itertools.takewhile(lambda row: row["kind"] != "end", rows) if row["kind"] == "reply" and said.get(row["reply"]["id"], {}).get("step") is not None}
    return list(found.values())  # one that the client said twice is one


def decisions(run: Run) -> Iterator[str]:
    """Each reply of the solver is one decision, in its order, and is lost by nothing and done by no second one."""
    for part in run.rows:
        found, turns = in_play(run, part), run.turns if part == "evidence" else ENTRY
        steps = [reply["step"] for _, _, reply in found]
        if steps != list(range(len(steps))):
            yield f"{part}: the solver's replies were its decisions {steps}"
        if run.end() == "finish" and part == "evidence" and len(steps) != len(turns):  # nobody has to say `finish` twice
            yield f"the solver planned {len(turns)} decisions and made {len(steps)}"
        rows = run.rows[part]
        done = [row for row in rows if row["kind"] == "decision"]
        for name, often in Counter(row["reply"] for row in done).items():
            if often > 1:
                yield f"{part}: the reply {name} was {often} decisions"
        known = {row["reply"]["id"]: (row, reply) for _, row, reply in found}
        for row in done:
            if row["reply"] not in known:
                yield f"{part}: decision {row['n']} is of no reply of the solver"
                continue
            calls = known[row["reply"]][1]["calls"]
            if row["ids"] != [one[0] for one in calls] or calls and [row["name"], row["given"]] != calls[0][1:]:
                yield f"{part}: decision {row['n']} is not what the solver said"
        used = {"decisions": len(steps), "actions": sum(row["kind"] == "input" for row in rows)}
        limits = run.limits if part == "evidence" else ENTRY_LIMITS
        for row in rows[-1:]:
            if row["kind"] == "result":  # a reply that came after a limit is none
                none = row["reason"].endswith("used up")
                if row["used"]["actions"] != used["actions"] or not used["decisions"] - none <= row["used"]["decisions"] <= used["decisions"]:
                    yield f"{part}: it counted {row['used']}, and there were {used}"
        yield from (f"{part}: {used[name]} {name} of {limits[name]}" for name in used if used[name] > limits[name])


def actions(run: Run) -> Iterator[str]:
    """Each event that went into the window stands in its row, once, and is what the solver asked for; nothing that it asked for is missing
    without a word. An action whose fate nobody knows is named to the next driver."""
    for part in run.rows:
        replies = {reply["id"]: reply for sitting in run.state.sittings for reply in run.seen("reply", sitting, part)}
        turns, open_ = run.turns if part == "evidence" else ENTRY, None  # the last input whose fate no row says
        for number, sitting, rows, cut in run.slices(part):
            where, went, at_, asked, left, done = f"{part}, sitting {number}", run.seen("event", sitting, part), 0, None, [], []
            for row in rows:
                kind = row["kind"]
                if kind == "began" and row["unknown"] != open_:
                    yield f"{where}: the action without a fate is row {open_}, and the driver knows of {row['unknown']}"
                elif kind == "decision":
                    said = replies.get(row["reply"], {"calls": [], "step": None})
                    whys = turns[said["step"]].get("why", {}) if said["step"] is not None and said["step"] < len(turns) else {}
                    left = list(said["calls"][0][2]["actions"]) if said["calls"] and said["calls"][0][1] == "act" and 0 not in whys else []
                    done, asked = [], None
                elif kind == "input":
                    if not left or row["action"] != left[0]:
                        yield f"{where}: row {row['n']} does {row['action']}, and the solver had asked for {left[:1]}"
                    asked, left, open_ = row["action"], left[1:], row["n"]
                elif kind == "left out":
                    if row["actions"] != left or not done or done[-1] != press("P"):
                        yield f"{where}: row {row['n']} leaves out {row['actions']} after {done}"
                    left = []
                elif kind in ("became", "let go"):
                    sure = []
                    for *event, moment in row["events"]:
                        if went[at_:at_ + 1] == [tuple(event)]:
                            at_ += 1
                            sure.append(tuple(event))
                        elif moment is not None:
                            yield f"{where}: row {row['n']} says {event}, and the window got {went[at_:at_ + 1]}"
                    if kind == "let go":
                        if any(event[0] not in ("key", "button") or event[2] for event in sure):
                            yield f"{where}: row {row['n']} let go with {sure}"
                        continue
                    if asked is None:
                        yield f"{where}: row {row['n']} tells of an action that nobody asked for"
                        continue
                    whole = events_of(asked)
                    if sure != whole[:len(sure)]:
                        yield f"{where}: row {row['n']} is {asked}, and into the window went {sure}"
                    if row["outcome"] is not None:
                        open_ = None
                        if row["outcome"] != (DONE if sure == whole else PART if sure else NOTHING):
                            yield f"{where}: row {row['n']} calls {sure} {row['outcome']!r}"
                        done.append(asked if row["outcome"] == DONE else row["outcome"])
                        left = left if row["outcome"] == DONE else []
                    asked = None
                elif kind == "told" and left:
                    yield f"{where}: the solver goes on at row {row['n']}, and nobody did {left}"
            if rest := went[at_:]:
                whole = events_of(asked) if asked else []
                same_ = next((count for count, (one, other) in enumerate(zip(rest, whole)) if one != other), min(len(rest), len(whole)))
                if not cut or any(event[0] not in ("key", "button") or event[2] for event in rest[same_:]):
                    yield f"{where}: no row tells of {rest}"


def minutes(run: Run) -> Iterator[str]:
    """The time of the unit runs from the first picture of a conversation to its end, a break costs nothing, and a death one minute. Time in which the
    machine slept or a look got no answer is none, and a row says how much it was."""
    base = 0.0
    for number, _, rows, cut in run.slices("evidence"):
        first = next((at_ for at_, row in enumerate(rows) if row["kind"] == "told"), None)
        end, lost = next((row["at"] for row in rows if row["kind"] in ("end", "closed")), math.inf), 0.0
        for at_, row in enumerate(rows):
            least = most = base
            if first is not None and at_ >= first:
                lost += row.get("stood", 0.0) * (at_ > first and row["at"] <= end)
                look = next(row["at"] for row in reversed(rows[:first]) if row["kind"] == "seen")
                least, most = (base + min(row["at"], end) - start - lost for start in (rows[first]["at"], look))
            if not least - 0.05 <= row["active"] <= most + 0.05:
                yield f"sitting {number}: row {row['n']} says {row['active']} seconds, and there were {least:.3f}"
                return
        if rows:
            base = rows[-1]["active"] + 60 * (cut and first is not None and end == math.inf)


@functools.lru_cache(maxsize=None)
def prompt_of(part: str) -> str:
    """The prompt of a part, put together here from solver_prompt.md and the task."""
    task = next(task for task in check.load_long()["tasks"] if task["id"] == "EJ")
    known = cards.known(task) or "No prior lessons"
    if part != "evidence":
        return words("entry").replace("{cards of your level}", known)
    return words("prompt").replace("{brief}", task["brief"]).replace("{cards of your level}", known).replace("{n}", "3")


def texts(run: Run) -> Iterator[str]:
    """Each word that the solver got is the one that belongs there: worked out here from what happened, and compared letter by letter. So are the
    pictures: each is the one of its row, and shows the window as it was then."""
    task = run.rows.get("evidence", [])
    for part in run.rows:
        whole, turns = part == "evidence", run.turns if part == "evidence" else ENTRY
        limits, made_ = run.limits if whole else ENTRY_LIMITS, in_play(run, part)
        replies = {row["reply"]["id"]: reply for _, row, reply in made_}
        actions_, owed = 0, False
        for number, sitting, rows, cut in run.slices(part):
            where, given = f"{part}, sitting {number}", run.seen("given", sitting, part)
            before = task[:sitting.rows.get("evidence", (0, 0))[0]]
            decided, talked, opened, reply, call, outcomes, late = sum(at_ < number for at_, _, _ in made_), 0, False, None, 0, [], ""
            want: list[tuple] = [("message", words("greeting"), None, False)] * any(row["kind"] == "trial" for row in rows)
            lasts, near = (min(run.talk[0], PAID_TALK) if sitting.way == paid.PAID else run.talk[0]), run.talk[1]
            for row in rows:
                kind = row["kind"]
                # The quota is as good as used up, or the subscription goes on: the conversation has its last decisions.
                if kind == "client" and max((one["utilization"] for one in row["report"].get("rate_limit_info", {}).get("unifiedWindows", {}).values()), default=0) > 0.9 or (
                        kind == "told" and sitting.back_at and row["at"] >= sitting.back_at):
                    lasts = min(lasts, talked + near)
                if kind == "reply" and row["reply"]["id"] in replies:
                    owed = not replies[row["reply"]["id"]]["calls"]
                elif kind == "decision":
                    decided, talked, reply, call, outcomes, late = decided + 1, talked + 1, replies.get(row["reply"]), 0, [], ""
                elif kind == "input":
                    actions_ += 1
                elif kind == "became":
                    outcomes.append(row["outcome"])
                elif kind == "left out":
                    late = " " + UNSEEN
                elif kind == "exit":
                    late = " The program closed and is open again."
                elif kind == "question":
                    name = row["moment"]
                    text = words("report") if name == "the end" else words("moment" if row["frame"] else "whole") + " " + words("questions")
                    want.append(("message", text, row["frame"], False))
                elif kind == "told":
                    how, refused = "answer", False
                    if not opened:
                        note = next((one["text"] for one in reversed(before) if one["kind"] == "note"), "None.")
                        text, how = words("continued").replace("{note}", note) if before else "", "message"
                        text += "\n" + words("reminder") if owed else ""
                    elif sitting.way == paid.PAID and (reply is None or call >= max(1, len(reply["calls"]))):  # the limits changed before the request left
                        text, how = "", "message"
                    elif reply is None:
                        text = "nothing, for there was no reply"
                    elif not reply["calls"]:
                        text, how, call = words("reminder"), "message", call + 1
                    else:
                        _, name, asked = reply["calls"][min(call, len(reply["calls"]) - 1)]
                        why = turns[reply["step"]].get("why", {}).get(call) if reply["step"] < len(turns) else None
                        refused = why is not None
                        if refused:
                            text = f"Nothing was done: {why}."
                        elif name == "note":
                            text = "The note is kept."
                        else:
                            said = outcomes + [NOTHING] * (len(asked.get("actions", ())) - len(outcomes))
                            text = "; ".join(f"{at_} {one}" for at_, one in enumerate(said, 1)) + "." + late
                        call += 1
                    picture = not opened or how == "answer" and not refused and reply is not None and name == "act"
                    opened, owed = True, False
                    minutes_ = max(0, math.ceil((limits["minutes"] * 60 - row["active"]) / 60) - 1)
                    text += "\n" * bool(text) + f"Left: {limits['decisions'] - decided} decisions, {limits['actions'] - actions_} actions, {minutes_} minutes."
                    if whole and lasts - talked <= near:
                        text += f"\nDecisions left in this conversation: {lasts - talked}. The work goes on in a new one, with your last note."
                    if text != row["text"]:
                        yield f"{where}: row {row['n']} tells the solver {row['text']!r} and not {text!r}"
                    if bool(row["frame"]) != picture:
                        yield f"{where}: row {row['n']} has {'a' if row['frame'] else 'no'} picture"
                    want.append((how, text, row["frame"], refused))
            asks = sum(row["kind"] == "question" for row in rows)
            told = [one for at_, one in enumerate(given) if one["text"] != OVER or at_ < len(want) - asks]
            got = [(one["how"], one["text"], hashlib.sha256(base64.b64decode(one["pictures"][0])).hexdigest() if one["pictures"] else None,
                    one["refused"]) for one in told]
            # The row stands before its message leaves. After a death, a broken client or a private record that the disk did not take, the last one never did.
            lost = cut or any(row["kind"] in ("no answer", "no reply", "no request") or row["kind"] == "record" and "why" in row for row in rows) or any(
                fault.kind == "os_error" and fault.place and (fault.place.kind, fault.place.sitting) == ("client_send", number) for fault in run.faults)
            if lost and sitting.way == paid.PAID:  # each request that came to nothing may have had new limits in it
                lost = sum(row["kind"] in ("told", "question") for row in itertools.takewhile(lambda row: row["kind"] != "reply", reversed(rows)))
            if got != want[:len(got)] or len(want) - len(got) > lost:
                other = next((pair for pair in itertools.zip_longest(got, want) if pair[0] != pair[1]), None)
                yield f"{where}: the solver got {other[0]!r}, and it should be {other[1]!r}" if other else f"{where}: the solver got other words"
            for one, (_, text, _, _) in zip(told, want):
                if one["prompt"] != prompt_of(part):
                    yield f"{where}: another prompt"
                if one["pictures"] and "Left:" in text and tag_of(base64.b64decode(one["pictures"][0])) != one["tag"]:
                    yield f"{where}: the picture with {text!r} is not the window as it was then"


def questions(run: Run) -> Iterator[str]:
    """Each moment is asked about once, when a conversation ends well enough; each answer stands there as the solver gave it."""
    asked: set[str] = set()
    for part in sorted(run.rows, key=lambda name: (name == "evidence", len(name), name)):
        there: dict[str, str] = {}
        for number, sitting, rows, cut in run.slices(part):
            where, end = f"{part}, sitting {number}", next((row for row in rows if row["kind"] == "end"), None)
            said, called = {row["moment"]: row["text"] for row in rows if row["kind"] == "answer"}, [row["moment"] for row in rows if row["kind"] == "question"]
            there |= {row["moment"]: row["frame"] for row in rows if row["kind"] == "moment"}
            if twice := [name for name in called if name in asked and name != "the end" or called.count(name) > 1]:
                yield f"{where}: asked again about {twice}"
            result = rows[-1] if rows else None
            held = any(row["kind"] in ("trial", "asked") for row in rows)  # a part that only got its end had no conversation in this sitting
            if end and held and not cut and result["reason"] in ("finish", "paused") and not any(
                    row["kind"] in ("no answer", "no reply") for row in rows) and not (
                    any(fault.kind == "interrupt" for fault in run.faults) or any(row["kind"] == "record" and "why" in row for row in rows)):
                due = [name for name in there if name not in asked]
                if result["reason"] == "finish":
                    due += ["the task", "the end"] if part == "evidence" else ["the entry"]
                if called != due:
                    yield f"{where}: asked about {called} and not {due}"
            if any(text != (fakes.REPORT if name == "the end" else "I look.") for name, text in said.items()):
                yield f"{where}: an answer is not the solver's"
            asked |= set(said) - {"the entry"}


def chained(files: dict[str, bytes], part: str) -> tuple[list[dict], str, bool]:
    """The rows of a part as they stand in its logs, the digest of the last whole line, and whether a cut-off one comes after it. Each row names
    the one before it and what was cut off between them, and has the next number: read here without record.py."""
    rows, before, torn = [], "", []
    for number in itertools.count(1):
        if (data := files.get(f"unit/{part}/log-{number}.jsonl")) is None:
            return rows, before, bool(torn)
        *lines, rest = data.split(b"\n")
        for line in lines:
            row = json.loads(line)
            if (row["before"], row["n"], row.get("torn", [])) != (before, len(rows) + 1, torn):
                raise ValueError(f"row {len(rows) + 1} of {part} does not follow the one before")
            rows, before, torn = [*rows, row], hashlib.sha256(line + b"\n").hexdigest(), []
        torn += [[len(rest), hashlib.sha256(rest).hexdigest()]] if rest else []


def evidence(run: Run) -> Iterator[str]:
    """The evidence holds together to its last row, whose digest is the one that play.py answered, that the mark holds and the ledger too. Nothing
    that was kept has changed."""
    yield from run.damaged
    files, last, held = run.files, run.state.sittings[-1], {}
    for line in files["spend/ledger.jsonl"].split(b"\n")[:-1]:
        held |= json.loads(line).get("marks", {})
    # Whether the disk did not take the last mark or the ledger's line, and the answer says so.
    broken = "ledger" in (last.answer or {}) and any(fault.place and fault.place.sitting == len(run.state.sittings) for fault in run.faults)
    for part, rows in run.rows.items():
        found, head, torn = chained(files, part)
        name, answer = f"trial.EJ.1.{part}", last.answer or {}
        if found != rows:
            yield f"{part}: record.py reads other rows than there are"
        # c600-k2-judge proves nothing of a unit with a log that is empty or ends inside of a row, or with a row that names such an end.
        if run.end() == "finish":
            yield from (f"{path} is empty or ends inside of a row" for path, data in files.items()
                        if re.fullmatch(rf"unit/{part}/log-\d+\.jsonl", path) and not data.endswith(b"\n"))
            yield from (f"{part}: row {row['n']} names a row that nobody can read" for row in rows if "torn" in row)
        if part == "evidence" and answer.get("head") and len(set(last.rows.get(part, (0, 0)))) == 2 and (answer["head"] != head or torn):
            yield f"{part}: its last row is not the one that play.py named"
        mark = json.loads(files.get(f"spend/units/{name}.json", b'{"rows": 0, "head": ""}'))
        died = next((sitting.died for sitting in reversed(run.state.sittings) if sitting.rows.get(part, (0, 0))[1] > sitting.rows.get(part, (0, 0))[0]), False)
        if (mark["rows"], mark["head"]) != (len(rows), head) and not ((died or broken) and len(rows) - mark["rows"] == 1):
            yield f"{part}: the mark names row {mark['rows']} of {len(rows)}"
        elif held.get(name, [0, ""]) != [mark["rows"], mark["head"]] and not broken:
            yield f"{part}: the ledger does not hold row {mark['rows']}"
        for row in rows:  # what a break has sealed is what lies there now, or what the later rows of it began with
            if row["kind"] == "record" and row["state"] == "kept":
                for file, (size, digest) in row["files"].items():
                    if file != "ends" and not any(hashlib.sha256(data[:size]).hexdigest() == digest for path, data in files.items()
                                                  if re.fullmatch(rf"rec/{re.escape(name)}-{row['segment']}-\w+/{file}\.jsonl", path)):
                        yield f"{part}: row {row['n']} sealed another {file}"


KEPT = {"seen": "look", "told": "delivery", "decision": "decision", "input": "press", "became": "pressed", "left out": "dropped"}


def proven(run: Run, rows: list[dict]) -> Iterator[str]:
    """What c600-k2-judge asks of the record of a unit that came to its end, before it looks at a single action: one segment that was closed, whose files are
    those that the last row about it names, whose ends count each launch to the row, and an end of each launch. Only of a launch at a death, at a
    crash or at a fault of the disk may the end be missing, and then this last row names it, and no other."""
    if (state := run.state.sittings[-1].answer.get("record")) != "kept":
        yield f"the unit is finished, and its private record is {state!r}"
        return
    files = run.files
    folder = next(path.rpartition("/")[0] for path in files if path.startswith("rec/trial.EJ.1.evidence-1-") and path.endswith("/stream.jsonl"))
    last = next(row for row in reversed(rows) if row["kind"] == "record" and row["state"] == "kept")
    seal, unseen = last["files"], last["unseen"]
    ends = json.loads(files["unit/evidence/ends-1.json"])
    for name, path in (("stream", f"{folder}/stream.jsonl"), ("choices", f"{folder}/choices.jsonl"), ("ends", "unit/evidence/ends-1.json")):
        if seal[name] != [len(files[path]), digest_of(files[path])]:
            yield f"{path} is not what the last row of the record names"
    said = [json.loads(line).get("body") for line in files[f"{folder}/stream.jsonl"].split(b"\n")[1:-1]]
    numbers = [body["launch"] for body in said if body["kind"] == "launch"]
    if numbers != list(range(1, len(ends["launches"]) + 1)) or len(numbers) != sum(row["kind"] == "opening" for row in rows):
        yield f"the stream has the launches {numbers}, the ends {len(ends['launches'])}, and the evidence {sum(row['kind'] == 'opening' for row in rows)}"
    for number, launch in enumerate(ends["launches"], 1):
        own = [body for body in said if body["launch"] == number]
        if own[-1]["kind"] != "exit" or own[-1]["code"] != launch["exit"] or any(one["at"] > two["at"] for one, two in zip(own, own[1:]) if one["from"] == two["from"]):
            yield f"launch {number} has another end in the stream than in the ends"
        missing = launch["exit"] is None or None in launch["works"].values()
        if missing != (number in unseen):
            yield f"nobody says that the end of launch {number} is missing" if missing else f"launch {number} has its end, and a row says that it is missing"
        for who, count in (("driver", launch["producers"]["driver"]), ("host", launch["producers"]["host"])):
            mine = [body for body in own if body["from"] == who]
            if (who == "driver" or number not in unseen) and (count["rows"], count["last"]) != ((mine[-1]["seq"], digest_of(canon(mine[-1]))) if mine else (0, "")):
                yield f"the ends count other rows of the {who} in launch {number}"


def private(run: Run) -> Iterator[str]:
    """The private record's files are chains without a gap; its rows of the driver are those of the evidence, and its rows of the program are
    those that the program handed over. A row may be missing only at a death, and only the last one."""
    files = run.files
    for part, rows in run.rows.items():
        heard = [(number, data, sitting.died) for number, sitting in enumerate(run.state.sittings, 1) for data in run.seen("host", sitting, part)]
        kept, streams = [], []
        # A driver that died before its row said that a segment began has left a folder with the first lines at most, and the next one made another.
        folders = sorted({int(path.split("/")[1].split("-")[-2]): path.rpartition("/")[0] for path in sorted(
            files, key=lambda path: files[path].count(b"\n")) if path.startswith(f"rec/trial.EJ.1.{part}-") and path.endswith("/stream.jsonl")}.items())
        if len(folders) > 1 or [number for number, _ in folders] != list(range(1, len(folders) + 1)):
            yield f"{part}: its private record has the segments {[number for number, _ in folders]}"
        if part == "evidence" and run.end() == "finish":
            yield from proven(run, rows)
        for segment, folder in folders:
            for file, into in (("stream", streams), ("choices", kept)):
                before = ""
                data = files.get(f"{folder}/{file}.jsonl", b"")
                for n, line in enumerate(data.split(b"\n")[:-1]):
                    row = json.loads(line)
                    if n and (row["prev"], row["n"]) != (before, n):
                        yield f"{part}, segment {segment}, {file}.jsonl: row {n} does not follow the one before"
                    before = hashlib.sha256(line).hexdigest()
                    into += [row["body"]] if n else []
        want, tail = [], []
        for number, _, slice_, cut in run.slices(part):
            sitting_rows = [(KEPT[row["kind"]], row["n"]) for row in slice_ if row["kind"] in KEPT and (row["kind"] != "told" or row["frame"])]
            want.append((sitting_rows, cut))
        got = [(body["kind"], body.get("row")) for body in kept if body["kind"] in KEPT.values()]
        at_ = 0
        for number, (some, cut) in enumerate(want, 1):
            for count, (kind, n) in enumerate(some):
                if at_ < len(got) and got[at_][0] == kind and got[at_][1] in (n, None):
                    at_ += 1
                elif not (cut and count == len(some) - 1 and number == len(want)):  # what one driver could not write down any more the next one has
                    if not any(row["kind"] == "record" and "why" in row for row in rows):
                        yield f"{part}: the private record has no {kind} of row {n}"
                    return
        if at_ < len(got):
            yield f"{part}: the private record tells of {got[at_:][:3]}, and the evidence does not"
        said = [body for body in streams if body["from"] == "host"]
        told = [(json.loads(data), died) for _, data, died in heard if b'"works"' not in data]
        at_ = 0
        for body, died in told:
            if at_ < len(said) and said[at_] == body:
                at_ += 1
            elif not died and not any(row["kind"] == "record" and "why" in row for row in rows):
                yield f"{part}: the private record lacks what the program said: {body['kind']} {body['seq']}"
                return
        if at_ < len(said):
            yield f"{part}: the private record holds {said[at_]}, and the program did not say it"


def starts(run: Run) -> Iterator[str]:
    """Each start of the program has its row before it, and none comes after the end of its part."""
    for part in run.rows:
        for number, sitting, rows, cut in run.slices(part):
            opened, began = sum(row["kind"] == "opening" for row in rows), len(run.seen("start", sitting, part))
            if not began <= opened <= began + 1 or began < opened and not any(
                    fault.place and fault.place.sitting == number for fault in run.faults):
                yield f"{part}, sitting {number}: the program started {began} times, and {opened} rows say so"


def leaks(run: Run) -> Iterator[str]:
    """No key, no private text and no path of this computer stands in what is kept or told."""
    texts_ = [text.encode(code) for text in (KEY, USER, SECRET) for code in ("utf-8", "utf-16-le")]
    here = [text.encode() for path in (run.folder, Path.home()) for text in {str(path), path.as_posix(), json.dumps(str(path))[1:-1]}]
    for name, data in run.files.items():
        if not name.endswith(".png"):
            if any(text in data for text in texts_):
                yield f"{name} holds a private text"
            if re.match(r"unit/.*/|rec/", name) and any(text in data for text in here):
                yield f"{name} holds a path of this computer"
    for sitting in run.state.sittings:
        said = json.dumps([sitting.answer, [how for what, _, how in sitting.seen if what == "given"]], ensure_ascii=False).encode()
        if any(text in said for text in texts_ + here):
            yield "an answer or a message holds a private text"


def ways(run: Run) -> Iterator[str]:
    """Each decision names the way that it came, which is the one that conduct.py had chosen. A request over the API costs no more than the ledger
    holds for it, even if nobody heard the answer, and none leaves while the subscription would have answered."""
    rows = [json.loads(line) for line in run.files["spend/ledger.jsonl"].split(b"\n")[:-1]]
    held = {row["id"]: row["nano"] for row in rows if row["kind"] == "reserve"}
    for row in rows:
        if row["kind"] in ("settle", "unsent"):
            held[row["id"]] = row.get("nano", 0)
    if run.state.billed > sum(held.values()):
        yield f"the API earned {run.state.billed} nano-dollars, and the ledger knows of {sum(held.values())}"
    if not run.carry and (held or run.state.requests):
        yield f"{run.state.requests} requests were paid for that nobody had allowed"
    for part in run.rows:
        for number, sitting, slice_, cut in run.slices(part):
            came = {reply["id"]: reply.get("way", conduct.OWN) for reply in run.seen("reply", sitting, part)}
            if other := [row["n"] for row in slice_ if row["kind"] == "began" and row["way"] != sitting.way
                         or row["kind"] == "decision" and not row["way"] == came.get(row["reply"], row["way"]) == sitting.way]:
                yield f"{part}, sitting {number}: the rows {other} name another way than {sitting.way}"
            if sitting.way == paid.PAID and sitting.began >= sitting.back_at:
                yield f"{part}, sitting {number}: it began over the API, and the subscription had gone on before"


CHECKS = [ended, answers, decisions, actions, minutes, texts, questions, evidence, private, starts, ways, leaks]


# ---- the cases ---------------------------------------------------------------------------------------------------------

class Drill:
    """The run without a fault, its places, the cases that they make, and what the unit was after each of its first sittings, so that a case may
    begin with the sitting of its fault."""

    def __init__(self, carry: bool = False) -> None:
        self.saved: dict[int, Saved] = {}
        self.carry, self.base = carry, Run(keep=True, save=self.saved, carry=carry)
        ways_ = [sitting.way for sitting in self.base.state.sittings]
        if self.base.found or ways_ != ([conduct.OWN, paid.PAID, paid.PAID, conduct.OWN] if carry else [conduct.OWN] * 3):
            raise SystemExit(f"the unit without a fault is not whole, {ways_}:\n" + "\n".join(self.base.found))
        self.places = self.base.probe.places
        self.cases: list[tuple[Place, str]] = []
        for fault in (*FAULTS, *MORE) if carry else FAULTS:
            first: dict[tuple, Place] = {}
            for place in self.places:
                if (name := same(place, fault)) is not None and (not carry or self.only(place, fault)):
                    first.setdefault(name, place)
            self.cases += [(place, fault) for place in first.values()]
        self.cases.sort(key=lambda case: case[0].number)

    def only(self, place: Place, fault: str) -> bool:
        """Whether this is a place that the way over the API alone has: a request and what is written of it, the ledger, the first and the last words
        of a conversation that goes another way than the one before, and each end of the quota."""
        by_api, about = self.base.state.sittings[place.sitting - 1].way == paid.PAID, place.phase.partition(" ")[0]
        return fault in ("quota", "near") or by_api and (place.kind == "api" or place.target in ("ledger", "head") or about in ("sent", "asked") or (
            about in ("reply", "decision", "began", "end", "result") and fault in ("die_after", "os_error", "truncated")))

    def counted(self) -> str:
        return f"{len(self.places)} calls to the outside, {len({place.number for place, _ in self.cases})} of them places that stand for all"

    def close(self) -> None:
        away(*(saved.folder for saved in self.saved.values()))

    def run(self, *faults: Fault, sitting: int = 1, **more: Any) -> Run:
        return Run(*faults, since=self.saved.get(sitting - 1), carry=self.carry, **more)

    def single(self, place: Place, kind: str) -> Run:
        return self.run(Fault(kind, place.number), sitting=place.sitting)

    def pair(self, index: int) -> Run:
        """The pair with this number. Its first fault is one after which the unit has to go on, and the second falls at a place of the taking up. Which
        places there are is only known then: if there are fewer than the drawn number, it is drawn anew among those that there are."""
        dice = random.Random(SEED + index)
        breaks = [case for case in self.cases if case[1] in ("die_after", "truncated", "silence", "signal", "os_error", "disk_full", "crash")]
        while True:
            (place, kind), nth, pick = dice.choice(breaks), dice.randint(1, 200), dice.randrange(1000)
            for _ in range(2):
                run = self.run(Fault(kind, place.number), Fault(nth=nth, pick=pick), sitting=place.sitting)
                if run.faults[1].place or not run.probe.met:
                    break
                nth = (nth - 1) % len(run.probe.met) + 1
            if run.faults[1].place:
                return run


# ---- named cases: what a fault at one place does not show --------------------------------------------------------------

def expects(run: Run, end: str = "finish", sittings: int = 0) -> Run:
    """Finds fault with a run that ended otherwise, or after another number of sittings."""
    if run.end() != end:
        run.found.append(f"expected: the end {end!r}, and it was {run.end()!r}")
    if sittings and len(run.state.sittings) != sittings:
        run.found.append(f"expected: {sittings} sittings, and there were {len(run.state.sittings)}")
    return run


def but(run: Run, words: str, holds: object) -> Run:
    """Finds fault with a run for which something more does not hold."""
    if not holds:
        run.found.append(f"expected: {words}")
    return run


def told(run: Run, number: int) -> tuple:
    """What a person reads of this sitting: the class, the reason and whether somebody has to look."""
    answer = run.state.sittings[number - 1].answer or {}
    return answer.get("class"), answer.get("reason"), answer.get("stops_run")


def lost(run: Run) -> float:
    """The seconds that rows of the task call none of the unit's."""
    return sum(row.get("stood", 0) for row in run.rows["evidence"])


def turned(at_: int, **more: object) -> list[dict]:
    return [turn | more if number == at_ else turn for number, turn in enumerate(TURNS)]


def when(part: str, sitting: int, kind: str, target: str = "", phase: str = "", nth: int = 1) -> Callable[[Place], bool]:
    """The place in this sitting with this kind or call, file and row."""
    return lambda place: (place.part, place.sitting, place.nth) == (part, sitting, nth) and kind in (place.kind, place.op) \
        and target in ("", place.target) and phase in ("", place.phase)


def changed(run: Run, file: str) -> None:
    path = next(run.folder / name for name in sorted(run.files) if re.fullmatch(file, name))
    data = path.read_bytes()
    path.write_bytes(data[:-9] + bytes([data[-9] ^ 1]) + data[-8:] if len(data) > 9 else data + b"x")


def tampered(drill: Drill, file: str, *faults: Fault, after: int = 1, end: bool = False, **more: Any) -> Run:
    """Somebody changes a file during a break. The unit must not go on as if nothing had happened."""
    def change(run: Run) -> None:
        if len(run.state.sittings) == after:
            changed(run, file)
    run = drill.run(*faults, between=change, **more)
    run.found = [f"nobody saw that {file} was changed"] if run.end() == "finish" else [
        what for what in run.found if what.startswith("the fault never fell")]
    return run


def meddles(run: Run, does: Callable[[], None]) -> list:
    """Somebody does this while the entry of the second start is played, and so after the driver has looked at the task's folder."""
    real = driver.Unit.played

    def played(unit, talk, *more):
        if unit.task is driver.ENTRY and unit.evidence.count == 0 and len(run.state.sittings) == 2:
            with run.probe.unseen():
                does()
        return real(unit, talk, *more)
    return [mock.patch.object(driver.Unit, "played", played)]


PLAN, CACHE, STRAY = "files/plan.6cs", "home/local/DXCache/a.bin", ("session/desktop.ini", b"[.ShellClassInfo]")


def strayed(drill: Drill, *faults: Fault, sittings: int = 3, rows: int = 1, during: bool = False, **more: Any) -> Run:
    """A file turns up in the program's folder in the first break, or `during` the entry of the second start. Nobody has changed anything of the unit,
    so it goes on. The file lies beside the evidence from then on, a row names it, and neither the program nor a copy of the folder gets it."""
    def put(run: Run) -> None:
        (run.world / STRAY[0]).write_bytes(STRAY[1])

    run = drill.run(*faults, **more, **({"plant": lambda run: meddles(run, lambda: put(run))} if during else {
        "between": lambda run: len(run.state.sittings) == 1 and put(run)}))
    named = [row["aside"] for row in run.rows["evidence"] if row["kind"] == "found"]
    but(run, f"{rows} rows that name the file", named == [{STRAY[0]: [len(STRAY[1]), digest_of(STRAY[1])]}] * rows)
    but(run, "the file beside the evidence", STRAY[1] in [data for name, data in run.files.items() if re.fullmatch(r"unit/strays/\d+/" + STRAY[0], name)])
    but(run, "no such file in a world", not [name for name in run.files if name.startswith("worlds/") and name.endswith("desktop.ini")])
    return expects(run, sittings=sittings)


def cached(run: Run) -> Run:
    """A cache of the graphics driver was another one after the break. The unit goes on, and a row says so."""
    found = [row for row in run.rows["evidence"] if row["kind"] == "found"]
    return but(expects(run, sittings=3), "one row that names the cache", [(row["other"], row["gone"], "aside" in row) for row in found] in ([([CACHE], [], False)], [([], [CACHE], False)]))


def beside(run: Run, reason: str, ended_: bool = False, stops: bool = False) -> Run:
    """The unit has its `finish` in the sitting in which this went wrong after it, and says it in a field of its own."""
    answer, closed = run.state.sittings[-1].answer, [row for row in run.rows["evidence"] if row["kind"] == "closed"]
    but(run, f"{reason!r} beside the end", [one for one, _ in answer.get("beside", ())][:1] == [reason] and not answer["also"] and answer["stops_run"] == stops)
    return expects(but(run, "a program that had to be ended", stops or closed[-1]["ended"] == ended_), sittings=3)


def quiet(run: Run) -> Run:
    """A client was silent for 600 seconds: a pause that tells nobody."""
    return but(expects(run, sittings=4), "a pause for 'no reply'", told(run, 1) == ("paused", "no reply", False))


def unproven(run: Run) -> bool:
    """The first sitting is a pause for a disk that did not do its part, which tells nobody, and it is said once."""
    answer = run.state.sittings[0].answer
    return told(run, 1) == ("paused", "incomplete evidence", False) and len(answer["also"]) <= 1


def bounded(run: Run) -> Run:
    """So many starts did nothing. The last of them tells a person, and so does the next one, but the unit goes on."""
    says = [told(run, number)[2] for number in range(1, MOST_IDLE + 2)]
    return but(expects(run, sittings=MOST_IDLE + 4), "a person who is told from the fifth start on", says == [False] * (MOST_IDLE - 1) + [True] * 2)


def reopened(run: Run, asked: bool = False) -> Run:
    """The program closed, whoever `asked` for it. It is open again in the same conversation, and the solver was told."""
    rows = run.rows["evidence"]
    said, words = [row for row in rows if row["kind"] == "exit"], [row["text"] for row in rows if row["kind"] == "told"]
    return but(expects(run, sittings=3), "an exit, by whom, and a solver who is told", len(said) == 1 and said[0].get("asked") is asked and sum(
        "The program closed and is open again." in text for text in words) == 1)


def left(run: Run) -> Run:
    """A row did not get to the disk. The next driver says so, and goes on from the last whole one: the action was never sent, and nobody says that it was."""
    began = [row for row in run.rows["evidence"] if row["kind"] == "began"]
    last = next(row["n"] for row in reversed(run.rows["evidence"][:began[1]["n"] - 1]) if row["kind"] != "found")  # that row tells of files, not of the last one
    but(run, "a driver that says what the last one left", began[1].get("left", "").split(";")[0] == f"after row {last}")
    but(run, "a pause that tells nobody and says once why", unproven(run))
    return expects(but(run, "no row of the action", all(row["kind"] != "input" or row["action"] != press("R") for row in run.rows["evidence"])), sittings=3)


def slept(run: Run, seconds: float) -> Run:
    """The unit went on in the same conversation, and this time is lost and not the solver's."""
    used = run.state.sittings[-1].answer["minutes"]
    return but(expects(run, sittings=3), f"{seconds} seconds that are none of the unit's", seconds <= lost(run) < seconds + 20 and used < 3)


DEATH = functools.partial(Fault, "die_after", where=when("task", 1, "write", "log", "input press R"))
SILENT = when("task", 1, "result", nth=2)  # the end of the turn whose reply had no call

NAMED: dict[str, Callable[[Drill], Run]] = {
    # time: 600 seconds for a client that stands still in a turn, 120 for what it owes the unit, and a slow solver is no silence
    "slow-reply-after-the-quota": lambda drill: expects(drill.run(turns=turned(2, slow=100), limits=LIMITS | {"minutes": 60}), sittings=3),
    "a-long-thought": lambda drill: expects(drill.run(turns=turned(3, think=590), limits=LIMITS | {"minutes": 60}), sittings=3),
    "a-late-result": lambda drill: expects(drill.run(turns=turned(1, late=590), limits=LIMITS | {"minutes": 60}), sittings=3),
    "a-turn-of-three-hours": lambda drill: but(expects(run := drill.run(turns=turned(3, thinks=360), limits=LIMITS | {"minutes": 300}), sittings=3),
                                               "three hours that are the solver's", lost(run) == 0 and run.state.sittings[-1].answer["minutes"] > 180),
    "a-turn-that-takes-longer-than-the-unit-has": lambda drill: expects(drill.run(turns=turned(3, thinks=360), may="a used-up limit"), "minutes used up"),
    "a-client-that-is-silent-near-the-end-of-the-time": lambda drill: slept(drill.run(turns=turned(3, think=590), limits=LIMITS | {"minutes": 8}), 590),
    "no-result-after-a-silent-reply": lambda drill: expects(drill.run(Fault("silence", where=SILENT)), sittings=3),
    "a-rest-after-a-silent-reply": lambda drill: expects(drill.run(Fault("signal", where=SILENT)), sittings=3),
    "a-new-conversation-after-a-silent-reply": lambda drill: expects(drill.run(talk=(2, 1))),
    # the limits
    "finish-is-the-last-decision": lambda drill: expects(drill.run(limits=LIMITS | {"decisions": 12})),
    "one-decision-too-few": lambda drill: expects(drill.run(limits=LIMITS | {"decisions": 11}, may="a used-up limit"), "decisions used up"),
    "one-action-is-left": lambda drill: expects(drill.run(limits=LIMITS | {"actions": 15})),
    "the-last-action": lambda drill: expects(drill.run(limits=LIMITS | {"actions": 14}, may="a used-up limit"), "actions used up"),
    "a-death-at-the-last-action": lambda drill: expects(drill.run(Fault("die_after", where=when("task", 3, "write", "log", "input press L")), limits=LIMITS | {
        "actions": 14}, may="a used-up limit"), "actions used up"),
    "three-deaths-in-four-minutes": lambda drill: expects(drill.run(*(Fault("die_after", where=when(
        "task", number, "write", "log", "decision act")) for number in (1, 2, 3)), limits=LIMITS | {"minutes": 4})),
    "three-deaths-in-three-minutes": lambda drill: expects(drill.run(*(Fault("die_after", where=when("task", number, "write", "log", "decision act")) for number in (
        1, 2, 3)), limits=LIMITS | {"minutes": 3}, may="a used-up limit"), "minutes used up"),
    # `finish` is the solver's end from the moment that its reply is on the disk, whatever happens after it
    "a-death-after-finish-with-the-last-decision": lambda drill: expects(drill.run(Fault("die_after", where=when("task", 3, "write", "log", "decision finish")), limits=LIMITS | {
        "decisions": 12}), sittings=4),
    "a-death-between-the-reply-and-the-decision": lambda drill: expects(drill.run(Fault("die_after", where=when(
        "task", 3, "write", "log", "reply with a call", nth=4)), limits=LIMITS | {"decisions": 12}), sittings=4),
    "a-client-that-is-silent-after-finish": lambda drill: beside(drill.run(Fault("silence", where=when("task", 3, "call", phase="client assistant", nth=4))), "no reply"),
    "a-crash-in-the-last-look": lambda drill: beside(drill.run(Fault("crash", where=when("task", 3, "windows", phase="client assistant"))), "no answer from the program"),
    "a-program-that-hangs-while-it-closes": lambda drill: beside(drill.run(Fault("silence", where=when("task", 3, "ask to close"))), "no answer from the program", ended_=True),
    "a-program-that-nobody-can-end": lambda drill: beside(drill.run(Fault("silence", where=when("task", 3, "ask to close")), Fault("silence", where=when(
        "task", 3, "end the job"))), "program still runs", stops=True),
    # a client that says nothing: 600 seconds wherever it falls silent, and then a pause; the reminder is not lost with it
    "a-client-that-shows-no-tools": lambda drill: quiet(drill.run(Fault("silence", where=when("task", 1, "init")))),
    "a-client-that-does-not-make-the-call": lambda drill: quiet(drill.run(Fault("silence", where=when("task", 1, "call", phase="client assistant")))),
    "a-client-that-is-silent-in-its-trial": lambda drill: quiet(drill.run(Fault("silence", where=when("start", 1, "init")))),
    "a-silent-client-after-a-silent-reply": lambda drill: expects(drill.run(Fault("silence", where=SILENT), Fault("silence", where=when("task", 2, "init"))), sittings=4),
    "silent-clients-in-a-row": lambda drill: bounded(drill.run(*(Fault("silence", where=when("start", number, "start the client")) for number in range(1, MOST_IDLE + 2)))),
    # the disk: half a row that is written again in time, one that is not, and all of that at the private record
    "half-a-row-and-then-room-again": lambda drill: expects(drill.run(Fault("disk_full", where=when("task", 1, "write", "log", "input press R"), lasts=2)), sittings=3),
    "half-a-row-and-no-room": lambda drill: left(drill.run(Fault("disk_full", where=when("task", 1, "write", "log", "input press R")))),
    "a-row-that-is-there-and-not-safe": lambda drill: left(drill.run(Fault("os_error", where=when("task", 1, "sync", "log", "input press R")))),
    "half-a-private-row-and-then-room-again": lambda drill: expects(drill.run(Fault("disk_full", where=when("task", 1, "write", "choices", "input press R"), lasts=2)), sittings=3),
    "half-a-private-row-and-no-room": lambda drill: but(expects(run := drill.run(Fault("disk_full", where=when("task", 1, "write", "choices", "input press R"))), sittings=3),
                                                        "a segment that stays open", run.state.sittings[0].answer["record"] == "open" and unproven(run)),
    "no-disk-for-the-ledger-after-the-end": lambda drill: but(expects(run := drill.run(Fault("os_error", where=when(
        "task", 3, "write", "head (new)", "result"))), sittings=3), "a person who is told of the ledger", told(run, 3) == ("finished", "finish", True)),
    "no-disk-for-the-last-row": lambda drill: expects(drill.run(Fault("os_error", where=when("task", 3, "write", "log", "result"))), sittings=4),
    # time that is nobody's: the machine sleeps, or the window hangs
    "an-hour-of-sleep-while-the-solver-thinks": lambda drill: slept(drill.run(turns=turned(3, sleep=3600)), 3600),
    "an-hour-of-sleep-in-a-look": lambda drill: slept(drill.run(Fault("late", where=when("task", 1, "sleep", phase="became press U"))), 3600),
    "a-window-that-hangs-for-two-minutes": lambda drill: slept(drill.run(Fault("silence", where=when("task", 1, "answers", phase="became press U"), lasts=130)), 120),
    "a-picture-that-hangs-once": lambda drill: slept(drill.run(Fault("silence", where=when("task", 1, "draw", phase="became press U"), lasts=1)), 120),
    "a-window-that-hangs-for-good": lambda drill: but(expects(run := drill.run(Fault("silence", where=when("task", 1, "answers", phase="became press U"))), sittings=4),
                                                      "a pause that tells nobody", told(run, 1) == ("paused", "no answer from the program", False)),
    "a-program-that-is-dead-at-the-next-start-too": lambda drill: but(expects(run := drill.run(Fault("crash", where=when("task", 1, "draw", phase="became press U")), Fault(
        "crash", where=when("entry", 2, "draw", nth=1))), sittings=5), "a crash at the second start alone", (told(run, 1), told(run, 2)) == (
            ("paused", "no answer from the program", False), ("paused", "crash", True))),
    # after a start that broke off comes another one that breaks off: a row of the first is put back by the third, the log of the task holds `found` alone
    # of a sitting whose entry failed, and the end that a dead driver had not written down gets its row later
    "a-death-and-then-an-entry-that-breaks-off": lambda drill: expects(drill.run(DEATH(), Fault("os_error", where=when("entry", 2, "sync", "choices"))), sittings=4),
    "a-row-that-the-third-start-puts-back": lambda drill: expects(drill.run(Fault("os_error", where=when("task", 1, "sync", "log", "became press R")), Fault(
        "os_error", where=when("start", 2, "read", "ledger"))), sittings=4),
    "an-end-that-is-written-down-late": lambda drill: expects(drill.run(Fault("die_after", where=when("task", 3, "write", "log", "seen", nth=5)), Fault(
        "disk_busy", where=when("start", 4, "sync", "mark (new)"))), sittings=4),
    # a program that closes in the middle of a unit: by itself, or at a press of the solver
    "a-program-that-closes-by-itself": lambda drill: reopened(drill.run(turns=turned(0, calls=[act(press("X"))]))),
    "a-program-that-closes-by-itself-over-a-text": lambda drill: reopened(drill.run(turns=turned(0, calls=[act(press("Y"))]))),
    "a-solver-that-closes-the-program": lambda drill: reopened(drill.run(turns=turned(0, calls=[act(press("Q"))])), asked=True),
    "a-solver-that-closes-over-a-text": lambda drill: reopened(drill.run(turns=turned(0, calls=[act(press("W"))])), asked=True),
    "a-solver-that-closes-the-program-and-a-death": lambda drill: expects(drill.run(Fault("die_after", where=when("task", 1, "write", "log", "exit")), turns=turned(
        0, calls=[act(press("Q"))]))),
    "a-solver-that-closes-over-a-text-and-a-death": lambda drill: expects(drill.run(Fault("die_after", where=when("task", 1, "write", "log", "exit")), turns=turned(
        0, calls=[act(press("W"))]))),
    "a-program-that-closes-by-itself-and-a-death": lambda drill: expects(drill.run(Fault("die_after", where=when("task", 1, "write", "log", "exit")), turns=turned(0, calls=[
        act(press("X"))]))),
    # what somebody changes during a break
    "a-changed-world": lambda drill: tampered(drill, r"worlds/world/session/journal"),
    "a-changed-picture": lambda drill: tampered(drill, r"unit/evidence/frames/.*"),
    "a-changed-row": lambda drill: tampered(drill, r"unit/evidence/log-1\.jsonl"),
    "a-changed-mark": lambda drill: tampered(drill, r"spend/units/trial\.EJ\.1\.evidence\.json"),
    "a-changed-ledger": lambda drill: tampered(drill, r"spend/ledger\.jsonl"),
    "a-changed-private-record": lambda drill: tampered(drill, r"rec/trial\.EJ\.1\.evidence-1-\w+/stream\.jsonl"),
    "a-changed-world-and-a-death-before-the-start": lambda drill: tampered(drill, r"worlds/world/session/journal", Fault(
        "die_after", where=when("task", 2, "write", "stream")), after=2),
    # what else
    # the program's folder in a break: what was in it is compared after each pause, also after one without a seal, and what turned up in it is laid aside
    "a-changed-file": lambda drill: tampered(drill, f"worlds/world/{PLAN}", leaves=(PLAN,)),
    "a-changed-file-after-a-death": lambda drill: tampered(drill, f"worlds/world/{PLAN}", DEATH(), Fault("silence", where=when("task", 2, "init")), after=2, leaves=(PLAN,)),
    "a-changed-file-after-two-deaths": lambda drill: tampered(drill, f"worlds/world/{PLAN}", DEATH(), Fault("die_after", where=when(
        "entry", 2, "write", "log", "began")), after=2, leaves=(PLAN,)),
    "a-changed-file-while-the-entry-is-played": lambda drill: tampered(drill, f"worlds/world/{PLAN}", after=0, leaves=(PLAN,), plant=lambda run: meddles(
        run, lambda: changed(run, f"worlds/world/{PLAN}"))),
    "a-death-and-nothing-was-changed": lambda drill: but(expects(run := drill.run(DEATH(), leaves=(PLAN,)), sittings=3), "one row of what lay there", [
        (row["other"], row["gone"], "aside" in row) for row in run.rows["evidence"] if row["kind"] == "found"] == [([], [], False)]),
    "a-file-that-turned-up": lambda drill: strayed(drill),
    "a-file-that-turned-up-while-the-entry-was-played": lambda drill: strayed(drill, during=True),
    "a-file-that-turned-up-and-a-death": lambda drill: strayed(drill, Fault("die_after", where=when("task", 2, "write", "log", "found")), sittings=4, rows=2),
    "a-file-that-turned-up-and-nobody-can-move": lambda drill: strayed(drill, Fault("os_error", where=when("task", 2, "write", "stray", "found")), sittings=4, rows=2),
    "a-cache-that-changed": lambda drill: cached(drill.run(leaves=(CACHE,), between=lambda run: len(run.state.sittings) == 1 and changed(run, f"worlds/world/{CACHE}"))),
    "a-cache-that-is-gone": lambda drill: cached(drill.run(leaves=(CACHE,), between=lambda run: len(run.state.sittings) == 1 and (run.world / CACHE).unlink())),
    "ctrl-c-in-the-last-look": lambda drill: halted(drill.run(Fault("interrupt", where=when("task", 3, "search", phase="closed")))),
    "long-paths": lambda drill: expects(drill.run(leaves=(f"session/{'d' * 120}/{'e' * 120}/journal", f"home/{'f' * 200}/{'g' * 90}"))),
    # what the logs of the first drill showed, by its own numbers
    "934-ledger-write": lambda drill: expects(drill.run(Fault("os_error", where=when("task", 1, "write", "ledger"))), sittings=3),
    "934-ledger-full": lambda drill: expects(drill.run(Fault("disk_full", where=when("task", 1, "write", "ledger"))), sittings=3),
    "935-ledger-sync": lambda drill: expects(drill.run(Fault("os_error", where=when("task", 1, "sync", "ledger"))), sittings=3),
    "936-head-full": lambda drill: expects(drill.run(Fault("disk_full", where=when("task", 1, "write", "head (new)"))), sittings=3),
    "938-head-in-place": lambda drill: expects(drill.run(Fault("os_error", where=when("task", 1, "put in place", "head"))), sittings=3),
    "1272+809-death-then-ledger": lambda drill: expects(drill.run(DEATH(), Fault("os_error", where=when("task", 2, "write", "ledger")))),
    "1110+762-death-then-ledger-full": lambda drill: expects(drill.run(DEATH(), Fault("disk_full", where=when("task", 2, "write", "ledger")))),
    "1110+892-death-then-head": lambda drill: expects(drill.run(DEATH(), Fault("os_error", where=when("task", 2, "put in place", "head")))),
    "1272+1374-death-then-an-action-without-a-row": lambda drill: expects(drill.run(DEATH(), Fault("os_error", where=lambda place: when(
        "task", 2, "write", "log")(place) and place.inside and place.phase.startswith("input")))),
    "1110+1306-death-then-no-answer-of-windows": lambda drill: expects(drill.run(DEATH(), Fault("os_error", where=when("task", 2, "front")))),
    "1386+942-death-then-a-busy-disk": lambda drill: expects(drill.run(DEATH(), Fault("disk_busy", where=when("task", 2, "read", "previews")))),
}


def went(run: Run, *ways_: str, requests: int | None = None, says: str = "") -> Run:
    """The unit went these ways, one after the other, with so many requests over the API, and the person read this."""
    found = [way for way, _ in itertools.groupby(sitting.way for sitting in run.state.sittings)]
    but(run, f"the ways {ways_}, and they were {found}", found == [*ways_])
    but(run, f"{requests} requests, and there were {run.state.requests}", requests in (None, run.state.requests))
    return expects(but(run, f"a person who reads {says!r}, and there was {run.said}", any(says in line for line in run.said)))


API_ILL = lambda kind, lasts: Fault(kind, where=lambda place: place.kind == "api" and place.op == "request" and place.part == "task", lasts=lasts)  # noqa: E731
OWN, API_WAY = conduct.OWN, paid.PAID

# With --carry: what conduct.py does where the way over the API is not open, or the quota says something else.
CARRIED_NAMED: dict[str, Callable[[Drill], Run]] = {
    "no-key": lambda drill: went(drill.run(key=""), OWN, requests=0, says="no ANTHROPIC_API_KEY"),
    "the-account-is-empty": lambda drill: went(drill.run(API_ILL("poor", 9e5)), OWN, API_WAY, OWN, says="waits for the subscription"),
    "the-api-has-no-room-for-an-hour": lambda drill: went(drill.run(API_ILL("busy", 3600)), OWN, API_WAY, OWN),
    "the-cap-of-the-unit": lambda drill: went(drill.run(plant=lambda run: [mock.patch.dict(spend.UNIT_CAPS, {"EJ": conduct.ROOM + 10 ** 8})]), OWN, API_WAY, OWN, says="the cap is reached"),
    "no-room-from-the-beginning": lambda drill: went(drill.run(plant=lambda run: [mock.patch.dict(spend.UNIT_CAPS, {"EJ": conduct.ROOM - 1})]), OWN, requests=0, says="the cap is reached"),
    "the-quota-ends-twice": lambda drill: went(drill.run(Fault("quota", where=when("task", 4, "begin"))), OWN, API_WAY, OWN, API_WAY),
    "a-quota-that-ends-in-the-trial": lambda drill: went(drill.run(Fault("quota", where=when("start", 1, "begin"))), OWN, API_WAY, OWN),
    "a-quota-that-ends-in-an-entry": lambda drill: went(drill.run(Fault("quota", where=when("entry", 1, "begin"))), OWN, API_WAY, OWN),
    "the-machine-goes-off-while-it-waits": lambda drill: went(drill.run(key="", off=40.0), OWN, requests=0),
    "a-lid-closed-for-a-night-during-a-request": lambda drill: went(drill.run(turns=[turn | ({"sleep": 9 * 3600} if number == 4 else {}) for number, turn in enumerate(CARRIED)]),
                                                                   OWN, API_WAY, OWN),
}


def halted(run: Run) -> Run:
    """Somebody broke off the last look for private texts of a unit that had said `finish`: that is its end, and the run stops."""
    if not run.state.sittings[-1].answer["stops_run"] or any(row["kind"] == "question" for row in run.rows["evidence"][-3:]):
        run.found.append("the run goes on after Ctrl+C, or the solver was asked")
    return expects(run)


# ---- the command line --------------------------------------------------------------------------------------------------

def show(run: Run) -> None:
    for number, sitting in enumerate(run.state.sittings, 1):
        print(f"sitting {number}: {'the driver died' if sitting.died else sitting.answer}")
        for part, (of, to) in sitting.rows.items():
            for row in run.rows[part][of:to]:
                if row["kind"] != "client":
                    print(f"  {part} {json.dumps({name: value for name, value in row.items() if name not in ('before', 'code', 'pins', 'files', 'reports')})[:300]}")


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.partition("\n")[0])
    parser.add_argument("--shard", default="1/1")
    parser.add_argument("--after", type=int, default=0, help="leaves out so many cases at the start of the share, for one that broke off")
    parser.add_argument("--carry", action="store_true")
    parser.add_argument("--list", nargs="?", const="")
    parser.add_argument("--case")
    parser.add_argument("--pair", type=int)
    parser.add_argument("--named")
    parser.add_argument("--fault", help="only the single cases of these faults, with commas between them")
    parser.add_argument("--rows", action="store_true")
    given = parser.parse_args(argv)
    began, drill = time.monotonic(), Drill(given.carry)
    try:
        if given.list is not None:
            for place, fault in drill.cases if given.list else ():
                if given.list in str(place) or given.list == fault:
                    print(f"--case {place.number}:{fault}  {place}  {place.site}")
            print(f"{drill.counted()}, {len(drill.cases)} single cases: "
                  + ", ".join(f"{fault} {number}" for fault, number in Counter(fault for _, fault in drill.cases).items()))
            return 0
        part, whole = map(int, given.shard.split("/"))
        jobs: list[tuple[str, Callable[[], Run]]] = [
            *((f"--case {place.number}:{fault}", functools.partial(drill.single, place, fault)) for place, fault in drill.cases),
            *((f"--named {name}", functools.partial(make, drill)) for name, make in (CARRIED_NAMED if given.carry else NAMED).items()),
            *((f"--pair {index}", functools.partial(drill.pair, index)) for index in range(PAIRS * (not given.carry)))]
        if given.fault:
            kinds = given.fault.split(",")
            if unknown := {*kinds} - {*FAULTS, *MORE}:
                raise SystemExit(f"there is no {', '.join(sorted(unknown))}")
            jobs = [(f"--case {place.number}:{fault}", functools.partial(drill.single, place, fault)) for place, fault in drill.cases if fault in kinds][part - 1::whole]
        elif given.case:
            number, _, fault = given.case.partition(":")
            jobs = [(f"--case {given.case}", functools.partial(drill.single, drill.places[int(number) - 1], fault))]
        elif given.pair is not None or given.named:
            asked = {f"--named {name}" for name in given.named.split(",")} if given.named else {f"--pair {given.pair}"}
            jobs = [job for job in jobs if job[0] in asked]
            if len(jobs) != len(asked):  # a name that nobody knows would have no failure to show
                raise SystemExit(f"there is no {', '.join(sorted(asked - {name for name, _ in jobs}))}")
        else:
            jobs = jobs[part - 1::whole][given.after:]
        failed, ends, count, last = 0, Counter(), Counter(), time.monotonic()
        for name, job in jobs:
            run = job()
            count[name.split()[0]] += 1
            ends[run.end()] += 1
            failed += bool(run.found)
            if run.found:
                print(f"{name}: {'; '.join(map(str, run.faults))}: " + " | ".join(what[:400] for what in run.found), flush=True)
            if given.rows:
                show(run)
            if REAL.monotonic() - last > 60:
                last = REAL.monotonic()
                print(f"... {sum(count.values())} of {len(jobs)}, {failed} failed", flush=True)
        kinds = {"--case": "single cases", "--named": "named cases", "--pair": "pairs"}
        print(f"{drill.counted()}; " + ", ".join(f"{number} {kinds[name]}" for name, number in count.items())
              + f"; {failed} failed; {time.monotonic() - began:.0f} s; ends: {dict(ends)}")
        return bool(failed)
    finally:
        drill.close()
        away(made())


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
