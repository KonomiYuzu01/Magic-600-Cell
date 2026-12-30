"""Fault drill for K2's long-unit driver (driver.py, play.py, serve.py, record.py, window.py, private_record.py, spend.py, surroundings.py).

Runs one real ~12-decision long unit on a real folder with in-process fakes for the client, program/window and clock.
A first fault-free run discovers and numbers every external call of the driver automatically.
Every discovered place is then drilled with every applicable fault kind, resumed via play.py until the unit ends,
and checked by six independent invariants reading the files on disk and the fakes' ground-truth logs.
Finally, 300 seeded fault pairs inject a second fault during the taking-up-again of the first.

Usage:
    python -B tests/k2_drill.py                         run the full drill (singles + 300 pairs + scenarios)
    python -B tests/k2_drill.py --list                  print discovered places and counts by kind
    python -B tests/k2_drill.py --case PLACE:FAULT      run one single-fault case
    python -B tests/k2_drill.py --pair P1:F1+P2:F2      run one fault pair (P2:F2 falls in the resume)
    python -B tests/k2_drill.py --scenario NAME         run one targeted edge-case scenario

Standard library only.
"""
from __future__ import annotations

import argparse
import base64
import contextlib
import errno
import functools
import hashlib
import io
import itertools
import json
import os
import queue
import random
import re
import shutil
import struct
import sys
import tempfile
import threading
import time
import traceback
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Callable
from unittest import mock

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
K2 = ROOT / "renderer" / "shell" / "k2_reference"
sys.path[:0] = [str(K2), str(ROOT / "tests")]

import check  # noqa: E402
import driver  # noqa: E402
import facts  # noqa: E402
import fakes  # noqa: E402
import fixtures  # noqa: E402
import play  # noqa: E402
import private_record  # noqa: E402
import record  # noqa: E402
import serve  # noqa: E402
import spend  # noqa: E402
import surroundings  # noqa: E402
import window  # noqa: E402

# Real wall-clock timer kept before any clock patching.
_REAL_MONOTONIC = time.monotonic
_REAL_TIME = time.time
_REAL_STRFTIME = time.strftime
_REAL_GMTIME = time.gmtime
_REAL_OPEN = open
_REAL_IO_OPEN = io.open
_REAL_REPLACE = os.replace
_REAL_FSYNC = os.fsync

# Fixed seed for the 300 fault pairs.
PAIR_SEED = 20261229
PAIR_COUNT = 300

# Secrets checked for absence across all unit files.
FAKE_KEY = "sk-drill-secret-key-9f4a2b"
FAKE_USER = "drilluser99"
FAKE_HOME = f"C:\\Users\\{FAKE_USER}"
PRIVATE_SECRET = "Ada Lovelace"

# Conversation rollover setting for the ~12-decision drill unit (original driver constants are untouched in source).
DRILL_TALK = 6
DRILL_NEAR = 2

# Limits for the small ~12-decision long unit (all timeouts <= 600s fit strictly under 20 min = 1200s).
DRILL_LIMITS = {"decisions": 20, "actions": 100, "minutes": 20}
QUOTA_WAIT_SECONDS = 5 * 3600  # 5-hour quota pause; must add 0 active minutes
MAX_SIM_SECONDS = 100_000.0  # anti-hang guard on simulated clock
MAX_RESUMES = 12  # maximum play.py resumptions before declaring non-termination


class Died(BaseException):
    """Simulated hard process death (SIGKILL / power loss): bypasses except Exception and halts all I/O."""


class HangError(Exception):
    """Raised when simulated time advances past MAX_SIM_SECONDS without the driver terminating."""


# ---- planned ~12-decision unit -----------------------------------------------------------------------------------------

def _press(key: str, *held: str) -> dict:
    return {"do": "press", "key": key, "with": list(held)}


def _click(x: int = 10, y: int = 20, button: str = "left") -> dict:
    return {"do": "click", "x": x, "y": y, "button": button}


def _act(*actions: dict) -> list:
    return ["act", {"actions": list(actions)}]


def _finish(statement: str = "All 12 decisions done.") -> list:
    return ["finish", {"statement": statement}]


# 12 decisions covering every required feature:
#  1. normal key press + picture + journal turn ("the first turn")
#  2. silent reply (triggers reminder)
#  3. two calls in one reply (first executes, second refused -> "the first surprise")
#  4. refused call (out-of-bounds click)
#  5. typed text (also near TALK rollover warning)
#  6. note save + conversation rollover (talked == DRILL_TALK == 6 -> paused)
#  7. drag with held Shift key + picture
#  8. Ctrl+S save + quota rest (rate_limit_event "rejected" + silence -> paused; 5h wait costs 0 min)
#  9. preview (P) followed by Enter (Enter left out with UNSEEN)
# 10. commit preview (Enter)
# 11. wait + key press (L)
# 12. finish
UNIT_TURNS: list[dict[str, Any]] = [
    {"step": 1, "calls": [_act(_press("U"))]},
    {"step": 2, "calls": []},  # silent reply
    {"step": 3, "calls": [_act(_press("R")), _act(_press("F"))]},  # two calls in one reply
    {"step": 4, "calls": [_act(_click(5000, 0))]},  # refused call
    {"step": 5, "calls": [["note", {"text": "Saved progress after 4 turns."}]]},  # save (in baseline texts!)
    {"step": 6, "calls": [_act({"do": "type", "text": "hi"})]},  # typed text + TALK rollover
    {"step": 7, "calls": [_act(
        {"do": "hold", "key": "Shift"},
        {"do": "drag", "x": 20, "y": 30, "to_x": 120, "to_y": 130},
        {"do": "release", "key": "Shift"},
    )]},  # drag with held key
    {"step": 8, "calls": [_act(_press("S", "Ctrl"))], "quota_after": True},  # save + quota rest
    {"step": 9, "calls": [_act(_press("P"), _press("Enter"))]},  # preview + left out
    {"step": 10, "calls": [_act(_press("Enter"))]},  # commit preview
    {"step": 11, "calls": [_act({"do": "wait", "ms": 200}, _press("L"))]},  # wait + key press
    {"step": 12, "calls": [_finish()]},  # end by finish
]

ENTRY_TURN = [_finish("I looked around.")]


# ---- place kinds and fitting fault kinds -------------------------------------------------------------------------------

ALL_PLACE_KINDS = (
    "file_write",
    "file_rename",
    "file_sync",
    "client_send",
    "client_reply",
    "window_send",
    "window_draw",
    "program_start",
    "program_look",
    "program_close",
    "clock",
)

ALL_FAULT_KINDS = (
    "os_error",
    "die_before",
    "die_after",
    "silence",
    "duplicate",
    "truncated",
    "disk_full",
    "disk_busy",
    "signal",
)


@dataclass(frozen=True)
class Place:
    number: int          # dynamic call number in the fault-free baseline run
    kind: str
    op: str
    detail: str
    sitting: int
    site: str = ""       # driver filename:lineno + semantic context for deduplication
    distinct_id: int = 0 # 1-indexed distinct place number (0 if not the representative of its site)


_K2_STR = str(K2).lower()


def _driver_site() -> str:
    """Walk the stack to find the innermost call site inside renderer/shell/k2_reference/."""
    f = sys._getframe(2)
    frames: list[str] = []
    while f is not None and len(frames) < 2:
        fn = f.f_code.co_filename
        if fn.lower().startswith(_K2_STR):
            frames.append(f"{os.path.basename(fn)}:{f.f_lineno}")
        f = f.f_back
    return "<-".join(frames) if frames else "unknown"


def _normalize_detail(kind: str, op: str, detail: str) -> str:
    """Normalize per-instance numbers/hashes in detail so distinct semantic contexts stay distinct."""
    if kind in ("file_write", "file_rename"):
        d = re.sub(r"entry-\d+", "entry-N", detail)
        d = re.sub(r"world-client-\d+", "world-client-N", d)
        d = re.sub(r"world-entry-\d+", "world-entry-N", d)
        d = re.sub(r"log-\d+\.jsonl", "log-N.jsonl", d)
        d = re.sub(r"[0-9a-f]{32,64}", "<hex>", d)
        d = re.sub(r"ends-\d+\.json", "ends-N.json", d)
        return d
    if kind == "file_sync":
        return "fsync"
    if kind == "client_reply":
        return re.sub(r"msg_\d+", "msg_N", detail)
    if kind == "client_send":
        return op
    if kind == "window_draw":
        return "draw"
    if kind == "window_send":
        return op
    if kind == "clock":
        return detail
    return re.sub(r"world-entry-\d+", "world-entry-N", detail)


def faults_for(place: Place) -> tuple[str, ...]:
    """Every fault kind that fits `place`."""
    k = place.kind
    if k == "file_write":
        return ("os_error", "die_before", "die_after", "truncated", "disk_full", "disk_busy")
    if k in ("file_rename", "file_sync"):
        return ("os_error", "die_before", "die_after", "disk_full", "disk_busy")
    if k == "client_send":
        return ("os_error", "die_before", "die_after", "silence")
    if k == "client_reply":
        base = ["os_error", "die_before", "die_after", "silence", "duplicate"]
        if place.op in ("reply_start", "reply_end"):
            base.append("truncated")
        if place.op in ("reply_end", "result", "tool_call", "rate_limit"):
            base.append("signal")
        return tuple(base)
    if k == "window_send":
        return ("os_error", "die_before", "die_after")
    if k == "window_draw":
        return ("os_error", "die_before", "die_after", "silence")
    if k == "program_start":
        return ("os_error", "die_before", "die_after", "silence")
    if k == "program_look":
        if place.op in ("answers", "front", "empty_clipboard"):
            return ("os_error", "die_before", "die_after", "silence")
        if place.op == "search":
            return ("os_error", "die_before", "die_after", "signal")
        return ("os_error", "die_before", "die_after")
    if k == "program_close":
        return ("os_error", "die_before", "die_after", "silence")
    if k == "clock":
        return ("die_before", "die_after")
    return ()


# ---- probe & fault injector --------------------------------------------------------------------------------------------

@dataclass
class FaultSpec:
    place: int
    fault: str
    fired: bool = False
    busy_until: float | None = None


class Probe:
    """Numbers every external call of the driver during discovery, and injects configured faults during drill runs."""

    def __init__(self, root: Path, primary: FaultSpec | None = None, secondary: FaultSpec | None = None) -> None:
        self.root = root
        self.primary = primary
        self.secondary = secondary
        self.places: list[Place] = []
        self.counter = 0
        self.recovery_mode = False
        self.recovery_counter = 0
        self.sitting = 0
        self.dead = False
        self.in_harness = False
        self.clock: DrillClock | None = None
        self.signal_hook: Callable[[], None] | None = None
        self.busy_targets: dict[str, float] = {}  # path key -> busy_until monotonic time

    def start_recovery_counting(self) -> None:
        """Switch to counting places in the taking-up-again phase for fault pairs."""
        self.recovery_mode = True
        self.recovery_counter = 0

    def _active_spec(self) -> tuple[FaultSpec | None, int]:
        if not self.recovery_mode:
            self.counter += 1
            return self.primary, self.counter
        self.recovery_counter += 1
        return self.secondary, self.recovery_counter

    def check_dead(self) -> None:
        if self.dead:
            raise Died("process already dead")

    def enter(self, kind: str, op: str, detail: str = "", *, path_key: str | None = None) -> tuple[str | None, FaultSpec | None]:
        """Record an external call and decide whether a fault fires BEFORE it. Returns (post_fault, spec)."""
        self.check_dead()
        if self.in_harness:
            return None, None
        # Check ongoing disk_busy lock on this path (even on retries!).
        if path_key and path_key in self.busy_targets and self.clock is not None:
            if self.clock.monotonic() < self.busy_targets[path_key]:
                raise PermissionError(errno.EACCES, "The process cannot access the file because it is being used by another process", path_key)
            del self.busy_targets[path_key]

        spec, number = self._active_spec()
        if self.primary is None and not self.recovery_mode:
            site = f"{kind}:{op}:{_driver_site()}:{_normalize_detail(kind, op, detail)}"
            self.places.append(Place(number=number, kind=kind, op=op, detail=detail, sitting=self.sitting, site=site))
        if spec is None or spec.fired or number != spec.place:
            return None, None

        spec.fired = True
        f = spec.fault
        if f == "die_before":
            self.dead = True
            raise Died(f"die_before at {number}:{kind}:{op}")
        if f == "os_error":
            if kind in ("client_send", "client_reply"):
                return "os_error", spec
            raise OSError(errno.EIO, f"injected system error at {number}:{kind}:{op}")
        if f == "disk_full":
            raise OSError(errno.ENOSPC, "No space left on device")
        if f == "disk_busy":
            until = (self.clock.monotonic() if self.clock else 0.0) + 2.5
            if path_key:
                self.busy_targets[path_key] = until
            raise PermissionError(errno.EACCES, "The process cannot access the file because it is being used by another process", path_key or detail)
        if f == "die_after":
            return "die_after", spec
        if f in ("silence", "duplicate", "truncated", "signal"):
            return f, spec
        return None, None

    def after(self, post: str | None) -> None:
        if post == "die_after":
            self.dead = True
            raise Died("die_after")

    @contextlib.contextmanager
    def harness(self):
        prev = self.in_harness
        self.in_harness = True
        try:
            yield
        finally:
            self.in_harness = prev


# ---- fake clock --------------------------------------------------------------------------------------------------------

class DrillClock:
    """Fake clock with zero real sleeps. Instruments sleep/time/monotonic/perf_counter_ns."""

    def __init__(self, probe: Probe) -> None:
        self.probe = probe
        self.now = 0.0
        self.ticks = 0
        self.strftime = _REAL_STRFTIME
        self.gmtime = _REAL_GMTIME

    def monotonic(self) -> float:
        self.probe.check_dead()
        if self.now > MAX_SIM_SECONDS:
            raise HangError(f"simulated clock exceeded {MAX_SIM_SECONDS}s")
        return self.now

    def time(self) -> float:
        self.probe.check_dead()
        return 1_800_000_000.0 + self.now

    def perf_counter_ns(self) -> int:
        self.probe.check_dead()
        self.ticks = max(self.ticks + 1_000, round(self.now * 1e9))
        return self.ticks

    def sleep(self, seconds: float) -> None:
        post, _ = self.probe.enter("clock", "sleep", f"{seconds:.3f}")
        self.now += max(0.0, float(seconds))
        if self.now > MAX_SIM_SECONDS:
            raise HangError(f"simulated clock exceeded {MAX_SIM_SECONDS}s during sleep")
        self.probe.after(post)


# ---- disk hooks --------------------------------------------------------------------------------------------------------

class _TornWriter:
    """Wraps a file object so its first write writes half the bytes and simulates hard process death."""

    def __init__(self, raw, probe: Probe) -> None:
        self._raw = raw
        self._probe = probe
        self._torn = False

    def write(self, data):
        if not self._torn:
            self._torn = True
            half = data[:max(1, len(data) // 2)]
            self._raw.write(half)
            self._raw.flush()
            self._raw.close()
            self._probe.dead = True
            raise Died("truncated write")
        return self._raw.write(data)

    def __enter__(self):
        return self

    def __exit__(self, *args):
        with contextlib.suppress(Exception):
            self._raw.close()
        return False

    def __getattr__(self, name: str):
        return getattr(self._raw, name)


def _norm_key(path: os.PathLike | str | int, roots_str: tuple[str, ...]) -> str | None:
    if isinstance(path, int):
        return None
    raw = os.fspath(path)
    if raw.startswith("\\\\?\\"):
        raw = raw[4:]
    full = os.path.abspath(raw).lower()
    for tag, prefix in enumerate(roots_str):
        if full.startswith(prefix):
            return f"{tag}:{full[len(prefix):].replace(chr(92), '/')}"
    return None


def _make_disk_hooks(probe: Probe, roots: tuple[Path, ...]):
    roots_str = tuple(os.path.abspath(r).lower().rstrip("\\/") + os.sep for r in roots)

    def _is_write_mode(mode: str) -> bool:
        return any(ch in mode for ch in ("w", "a", "x", "+"))

    def hooked_open(file, mode="r", *args, **kwargs):
        probe.check_dead()
        if probe.in_harness or not _is_write_mode(mode):
            return _REAL_OPEN(file, mode, *args, **kwargs)
        key = _norm_key(file, roots_str)
        if key is None or key.endswith(".lock"):
            return _REAL_OPEN(file, mode, *args, **kwargs)
        post, _ = probe.enter("file_write", "open", key, path_key=key)
        f = _REAL_OPEN(file, mode, *args, **kwargs)
        if post == "truncated":
            return _TornWriter(f, probe)
        if post == "die_after":
            f.close()
            probe.after(post)
        return f

    def hooked_io_open(file, mode="r", *args, **kwargs):
        return hooked_open(file, mode, *args, **kwargs)

    def hooked_replace(src, dst):
        probe.check_dead()
        if probe.in_harness:
            return _REAL_REPLACE(src, dst)
        key = _norm_key(dst, roots_str)
        if key is None:
            return _REAL_REPLACE(src, dst)
        post, _ = probe.enter("file_rename", "replace", key, path_key=key)
        _REAL_REPLACE(src, dst)
        probe.after(post)

    def hooked_fsync(fd: int):
        probe.check_dead()
        if probe.in_harness:
            return
        post, _ = probe.enter("file_sync", "fsync", f"fd={fd}", path_key=f"fsync:{fd}")
        if not isinstance(fd, int) or fd < 0:
            raise OSError(errno.EBADF, "bad file descriptor")
        probe.after(post)

    return hooked_open, hooked_io_open, hooked_replace, hooked_fsync


class _InlineThread:
    """Runs Window.taken()'s draw target synchronously in the fake harness (zero OS thread spawn latency)."""

    def __init__(self, target=None, args=(), kwargs=None, daemon=None) -> None:
        self._target = target
        self._args = args
        self._kwargs = kwargs or {}

    def start(self) -> None:
        if self._target is not None:
            self._target(*self._args, **self._kwargs)


# ---- fake host & solve (from test_k2_driver.py, using drill clock) -----------------------------------------------------

def _canon(value: object) -> bytes:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")


class DrillSolve:
    """Real binary journal compatible with record.Evidence.journal() and private_record.solve()."""

    _epochs = itertools.count(1)

    def __init__(self, folder: Path) -> None:
        self.path = folder / "journal"
        self.epoch = next(self._epochs)
        folder.mkdir(parents=True, exist_ok=True)
        if not self.path.exists() or self.path.stat().st_size == 0:
            self.path.write_bytes(b"")
            self.add({"record": "command_session", "epoch": self.epoch, "identity": fakes.FULL,
                      "start": record.sha(b"solved"), "session": folder.name})
        else:
            self.add({"record": "command_epoch", "epoch": self.epoch})
        frames = self.frames()
        self.genesis = record.sha(_canon(frames[0]))
        self.order = sum("transaction" in fr for fr in frames)

    def frames(self) -> list[dict]:
        data = self.path.read_bytes()
        at, found = 0, []
        while at + 8 <= len(data):
            size, comp = struct.unpack_from("<II", data, at)
            if size ^ comp != 0xFFFFFFFF or len(data) < at + size + 40:
                break
            found.append(json.loads(data[at + 8:at + 8 + size]))
            at += size + 40
        return found

    def add(self, frame: dict) -> None:
        text = _canon(frame)
        with _REAL_OPEN(self.path, "ab") as f:
            f.write(struct.pack("<II", len(text), len(text) ^ 0xFFFFFFFF) + text + hashlib.sha256(text).digest())

    def turn(self, name: str) -> dict:
        self.order += 1
        done = {"command": f"{name}#{self.order}", "order": self.order,
                "post": record.sha(f"{name} {self.order}".encode()), "row": "twist.apply"}
        self.add({"record": "command_action", "transaction": done})
        return done


class DrillHost:
    """Program half of the private record, writing synchronously to the Straight line."""

    def __init__(self, write: Callable[[bytes], None], launch: int, clock: DrillClock) -> None:
        self.write = write
        self.launch = launch
        self.clock = clock
        self.works = {"dispatch": 0, "job": 0}
        self.rows = 0
        self.last = ""

    def row(self, kind: str, **fields: object) -> None:
        self.rows += 1
        body = {"at": self.clock.perf_counter_ns(), "from": "host", "kind": kind,
                "launch": self.launch, "seq": self.rows, **fields}
        self.last = record.sha(_canon(body))
        self.write(_canon(body) + b"\n")

    def work(self, kind: str, fate: str, opening: int = 1, actions: tuple = ()) -> None:
        self.works[kind] += 1
        number = {"id": self.works[kind], "work": kind}
        command = record.sha(actions[0]["command"].encode()) if actions else None
        self.row("begin", **number, command=command, opening=opening)
        for one in actions:
            self.row("action", **number, order=one["order"], state=one["post"])
        self.row("end", **number, fate=fate)

    def stop(self) -> None:
        self.row("stop", lost=0)
        self.write(_canon({"last": self.last, "rows": self.rows, "works": self.works}) + b"\n")


class StraightLine:
    """Synchronous in-process replacement for private_record.Line (zero extra threads)."""

    def __init__(self, launch: int, hear: Callable[[bytes], None]) -> None:
        self.launch = launch
        self.write = hear
        self.environment = {private_record.VARIABLE: f"{launch} 99"}
        self.given = {"_drill_line": self}
        self.thread = mock.Mock(is_alive=lambda: False)
        self.closed = False

    def close(self) -> None:
        self.closed = True


# ---- fake Windows API & program (ground-truth event tracker) -----------------------------------------------------------

@functools.lru_cache(maxsize=64)
def _solid_frame(tag: int) -> bytes:
    """Fast cached 1280x720 BGRX buffer whose first 4 bytes encode `tag` (distinct non-uniform pixels)."""
    buf = bytearray(4 * driver.SIZE[0] * driver.SIZE[1])
    struct.pack_into("<I", buf, 0, (tag & 0xFFFFFF) | 0x01000000)
    buf[4] = 0x55
    return bytes(buf)


class DrillApi:
    """Fake window.Api with full probe instrumentation and independent ground-truth event/action log."""

    OURS = 11
    OTHER = 22

    def __init__(self, probe: Probe, clock: DrillClock, *, write_deep_shader: bool = False) -> None:
        self.probe = probe
        self.clock = clock
        self.write_deep_shader = write_deep_shader
        self.exit: int | None = None
        self.focus = self.OTHER
        self.found = [self.OURS]
        self.down: set[str] = set()
        self.place = (0, 0)
        self.pid = 77
        self.shows = fakes.SCREEN | {"card": fakes.CARD}
        self.language = window.US
        self.world: Path | None = None
        self.events_dir: Path | None = None
        self.solve: DrillSolve | None = None
        self.host: DrillHost | None = None
        self.line: StraightLine | None = None
        self.frame_seq = 1
        self.previews_count = 0
        self.committed_previews = 0
        self._silent_answers = False
        self._silent_front = False
        self._silent_clipboard = False
        self._silent_close = False
        self._is_task_world = False
        # Ground-truth logs of what ACTUALLY reached the window in the task world (never cleared on restart!).
        self.task_events: list[tuple] = []
        self.task_starts = 0
        self.all_starts = 0

    def _in_task(self) -> bool:
        return self._is_task_world

    def poll(self) -> int | None:
        self.probe.check_dead()
        return self.exit

    def start(self, command: list[str], environment: dict[str, str], folder: Path, given: dict | None = None):
        post, _ = self.probe.enter("program_start", "start", folder.name)
        self.all_starts += 1
        self.world = folder
        self._is_task_world = folder.name == "world"
        if self._is_task_world:
            self.task_starts += 1
        self.events_dir = Path(environment["M600_EVENTS_DIR"])
        self.exit = None
        self.focus = self.OTHER
        self.down.clear()
        self.previews_count = 0
        self.committed_previews = 0
        self._silent_answers = False
        self._silent_front = False
        self._silent_clipboard = False
        self._silent_close = False
        self.line = (given or {}).get("_drill_line")
        with self.probe.harness():
            self.solve = DrillSolve(folder / "session")
            if self.line is not None:
                self.host = DrillHost(self.line.write, self.line.launch, self.clock)
                self.host.row("opening", opening=1, genesis=self.solve.genesis, epoch=self.solve.epoch)
            else:
                self.host = None
            if post != "silence":
                said = fakes.READY | {"build": environment["M600_BUILD_IDENTITY"]}
                (self.events_dir / "ready.json").write_text(json.dumps(said), encoding="utf-8")
                (self.events_dir / "godot.log").write_text(fakes.LOG.format(fakes.CARD), encoding="utf-8")
                (self.events_dir / "previews").write_bytes(b"")
            if self.write_deep_shader and self._is_task_world:
                # Path just under 260 in world, over 260 when copied to world-entry-N.
                base_len = len(str(folder))
                if base_len < 220:
                    dlen = max(10, 236 - base_len - 14)
                    flen = max(10, 255 - base_len - (13 + dlen) - 2)
                    deep = surroundings.far(folder / "home" / "roaming" / ("d" * dlen) / ("f" * flen))
                    deep.parent.mkdir(parents=True, exist_ok=True)
                    deep.write_bytes(b"shader-cache-bytes")
        self.probe.after(post)
        return self

    def _finish_host(self) -> None:
        if self.host is not None:
            with self.probe.harness():
                self.host.row("closing", opening=1)
                self.host.stop()
            self.host = None
        if self.line is not None:
            self.line.close()
            self.line = None

    def end_job(self) -> None:
        post, _ = self.probe.enter("program_close", "end_job", self.world.name if self.world else "")
        if post == "silence":
            # Program refuses to die even after end_job -> should trigger "program still runs".
            return
        if self.exit is None:
            self._finish_host()
            self.exit = 1
        self.probe.after(post)

    def kill_on_driver_death(self) -> None:
        """Simulates OS terminating the Windows Job Object when the driver process dies."""
        self.host = None
        self.line = None
        self.exit = 1

    def windows(self) -> list[int]:
        post, _ = self.probe.enter("program_look", "windows")
        res = [one for one in self.found if one != self.OURS or self.exit is None]
        self.probe.after(post)
        return res

    def screen(self, handle: int | None = None) -> dict:
        post, _ = self.probe.enter("program_look", "screen")
        res = dict(self.shows)
        self.probe.after(post)
        return res

    def exists(self, handle: int) -> bool:
        self.probe.check_dead()
        return handle in self.found and self.exit is None

    def answers(self, handle: int) -> bool:
        post, _ = self.probe.enter("program_look", "answers")
        if post == "silence":
            self._silent_answers = True
        res = not self._silent_answers
        self.probe.after(post)
        return res

    def size(self, handle: int) -> tuple[int, int]:
        self.probe.check_dead()
        return driver.SIZE

    def front(self) -> int | None:
        post, _ = self.probe.enter("program_look", "front")
        if post == "silence":
            self._silent_front = True
        res = self.OTHER if self._silent_front else self.focus
        self.probe.after(post)
        return res

    def bring_to_front(self, handle: int) -> list[list]:
        post, _ = self.probe.enter("program_look", "bring_to_front")
        if not self._silent_front:
            self.focus = handle
        self.probe.after(post)
        return []

    def on_screen(self, handle: int, x: int, y: int) -> tuple[int, int]:
        self.probe.check_dead()
        return x + 100, y + 50

    def pointer(self) -> tuple[int, int]:
        self.probe.check_dead()
        return self.place

    def under(self, x: int, y: int) -> int | None:
        self.probe.check_dead()
        return self.focus if self.focus in self.found else self.OURS

    def send(self, event: tuple) -> bool:
        post, _ = self.probe.enter("window_send", event[0], str(event))
        if self._in_task():
            self.task_events.append(event)
        kind = event[0]
        if kind == "move":
            self.place = event[1:]
        elif kind in ("key", "button"):
            key, is_down = event[1], event[2]
            if is_down:
                self.down.add(key)
            else:
                self.down.discard(key)
                self._on_key_up(key)
        elif kind == "letter" and not event[2]:
            self.frame_seq += 1
        self.probe.after(post)
        return True

    def _on_key_up(self, key: str) -> None:
        if key in ("Shift", "Ctrl", "Alt", "left", "right"):
            return
        self.frame_seq += 1
        with self.probe.harness():
            if key == "P" and self.events_dir is not None:
                self.previews_count += 1
                with _REAL_OPEN(self.events_dir / "previews", "ab") as f:
                    f.write(b"preview\n")
            elif key == "Enter":
                if self.previews_count > self.committed_previews and self.solve is not None:
                    self.committed_previews = self.previews_count
                    done = self.solve.turn(f"P{self.committed_previews}")
                    if self.host is not None:
                        self.host.work("dispatch", "committed", actions=(done,))
            elif key == "S" and "Ctrl" in self.down and self.world is not None:
                (self.world / "session" / "saved.txt").write_text("saved\n", encoding="utf-8")
                if self.solve is not None:
                    done = self.solve.turn("Ctrl+S")
                    if self.host is not None:
                        self.host.work("dispatch", "committed", actions=(done,))
            elif self.solve is not None:
                label = "+".join(sorted(self.down & {"Shift", "Ctrl", "Alt"}) + [key])
                done = self.solve.turn(label)
                if self.host is not None:
                    self.host.work("dispatch", "committed", actions=(done,))

    def is_down(self, name: str) -> bool:
        self.probe.check_dead()
        return name in self.down

    def keyboard(self, handle: int) -> int:
        post, _ = self.probe.enter("program_look", "keyboard")
        self.probe.after(post)
        return self.language

    def draw(self, handle: int, width: int, height: int) -> bytes | None:
        post, _ = self.probe.enter("window_draw", "draw", f"seq={self.frame_seq}")
        if post == "silence":
            self.clock.now += window.OPEN + window.REST + 1.0
            raise TimeoutError("window draw timed out")
        res = _solid_frame(self.frame_seq)
        self.probe.after(post)
        return res

    def ask_to_close(self, handle: int) -> None:
        post, _ = self.probe.enter("program_close", "ask_to_close", self.world.name if self.world else "")
        if post == "silence":
            self._silent_close = True
            return
        if not self._silent_close and self.exit is None:
            self._finish_host()
            self.exit = 0
        self.probe.after(post)

    def empty_clipboard(self, own: bool) -> bool:
        post, _ = self.probe.enter("program_look", "empty_clipboard", f"own={own}")
        if post == "silence":
            self._silent_clipboard = True
        res = not self._silent_clipboard
        self.probe.after(post)
        return res


# ---- in-process realistic fake client (drives real serve.Talk) ---------------------------------------------------------

class DrillClientState:
    """Shared state across sittings of one unit run so the fake solver picks up at the right step on resume."""

    def __init__(self, evidence_dir: Path, turns: list[dict[str, Any]] | None = None) -> None:
        self.evidence_dir = evidence_dir
        self.turns = turns if turns is not None else UNIT_TURNS
        self.quota_done = False
        self.msg_numbers = itertools.count(1)
        self.rpc_numbers = itertools.count(1)
        # Ground-truth log of every text/prompt handed to the fake client for the task (outside driver memory).
        self.given_task: list[dict[str, Any]] = []
        self.given_entry: list[dict[str, Any]] = []

    def completed_decisions(self) -> int:
        """Read directly from evidence files on disk how many task decisions have already been spent."""
        if not self.evidence_dir.exists():
            return 0
        try:
            rows, _, _ = record.read(self.evidence_dir)
        except Exception:
            return 0
        return driver.Before(rows).used["decisions"]


class _HookedInbox(queue.Queue):
    """Queue driving serve.Talk synchronously via a fake client state machine with zero real sleep."""

    def __init__(self, client_session: _FakeClientSession, clock: DrillClock, probe: Probe) -> None:
        super().__init__()
        self.session = client_session
        self.clock = clock
        self.probe = probe

    def get(self, block: bool = True, timeout: float | None = None):
        self.probe.check_dead()
        while self.empty():
            if not self.session.step():
                break
        try:
            return super().get(block=False)
        except queue.Empty:
            if timeout is not None:
                self.clock.now += timeout
                if self.clock.now > MAX_SIM_SECONDS:
                    raise HangError("client inbox stalled beyond MAX_SIM_SECONDS")
            raise


class _HookedOutbox(queue.Queue):
    """Queue intercepting messages/answers sent from serve.Talk to the fake client."""

    def __init__(self, op: str, on_put: Callable[..., None], inbox: queue.Queue, probe: Probe) -> None:
        super().__init__()
        self.op = op
        self.on_put = on_put
        self.inbox = inbox
        self.probe = probe

    def put(self, item, block: bool = True, timeout: float | None = None) -> None:
        if item is None:
            return
        post, _ = self.probe.enter("client_send", self.op, f"bytes={len(item)}")
        if post == "os_error":
            # Matches real serve.client()'s writes() thread catching OSError and reporting ("gone", ...).
            self.inbox.put(("gone", "the client does not read: OSError"))
            self.on_put(item, silent=True)
            return
        if post == "silence":
            # Client stops answering after receiving this send.
            self.on_put(item, silent=True)
            return
        self.on_put(item, silent=False)
        self.probe.after(post)


class _FakeClientSession:
    """In-process Claude Code fake carrying real MCP + stream-json fields from test_k2_driver.py samples."""

    def __init__(self, state: DrillClientState, tools: list[dict], prompt: str, clock: DrillClock,
                 probe: Probe, request_rest: Callable[[], None]) -> None:
        self.state = state
        self.tools = tools
        self.prompt = prompt
        self.clock = clock
        self.probe = probe
        self.request_rest = request_rest
        self.is_trial = "check a connection" in prompt
        self.is_entry = "Nobody has given you a task" in prompt
        self.inbox = _HookedInbox(self, clock, probe)
        self.messages = _HookedOutbox("user_message", self._on_user_message, self.inbox, probe)
        self.answers = _HookedOutbox("mcp_answer", self._on_mcp_answer, self.inbox, probe)
        self.pending: list[tuple[str, str, Any]] = []  # (op_name, kind, payload)
        self.silent_forever = False
        self.initialized = False
        self.greeted = False
        self.pending_calls: list[dict] = []
        self.current_quota_after = False
        self.step_index = 0 if (self.is_trial or self.is_entry) else state.completed_decisions()
        self.entry_done = False

    def _next_rpc_id(self) -> int:
        return next(self.state.rpc_numbers)

    def _next_msg_num(self) -> int:
        return next(self.state.msg_numbers)

    def _enqueue_handshake(self) -> None:
        meta = {"io.modelcontextprotocol/protocolVersion": serve.MODERN,
                "io.modelcontextprotocol/clientCapabilities": {}}
        self.pending.append(("discover", "asked", {"jsonrpc": "2.0", "id": self._next_rpc_id(),
                                                   "method": "server/discover", "params": {"_meta": meta}}))
        self.pending.append(("tools_list", "asked", {"jsonrpc": "2.0", "id": self._next_rpc_id(),
                                                     "method": "tools/list", "params": {"_meta": meta}}))
        self.pending.append(("init", "report", {
            "type": "system", "subtype": "init",
            "tools": [serve.PREFIX + t["name"] for t in self.tools],
            "mcp_servers": [{"name": serve.SERVER, "status": "connected"}],
            "model": spend.MODEL, "apiKeySource": "none",
        }))
        self.initialized = True

    def _enqueue_reply(self, turn_spec: Any, quota_after: bool = False) -> None:
        whole = fakes.reply(turn_spec, self._next_msg_num(), serve.PREFIX)
        events = list(fakes.stream(whole, spend.MODEL))
        self.pending.append(("reply_start", "stream_batch", (whole, events)))
        self.current_quota_after = quota_after

    def _on_user_message(self, raw: bytes, silent: bool = False) -> None:
        if silent:
            self.silent_forever = True
            return
        msg = json.loads(raw.decode("utf-8"))
        content = msg["message"]["content"]
        if not self.is_trial:
            texts = [b["text"] for b in content if b.get("type") == "text"]
            images = [b["source"]["data"] for b in content if b.get("type") == "image"]
            target = self.state.given_entry if self.is_entry else self.state.given_task
            target.append({"prompt": self.prompt, "kind": "user", "texts": texts, "images": len(images)})
        if not self.initialized:
            self._enqueue_handshake()
        if self.is_trial:
            self._enqueue_reply([["finish", {"statement": "ready"}]])
            return
        if not self.greeted:
            self.greeted = True
            self._enqueue_reply([])  # greeting reply
            return
        # Check if this is a post-end question or report form (exact wording from solver_prompt.md).
        joined = "\n".join(b.get("text", "") for b in content if b.get("type") == "text")
        if "one JSON object" in joined or "That is not the form yet:" in joined:
            self._enqueue_reply({"stop_reason": "end_turn", "content": [{"type": "text", "text": fakes.REPORT}]})
            return
        if "Answer in words, and use no tool." in joined:
            self._enqueue_reply({"stop_reason": "end_turn", "content": [{"type": "text", "text": "It was fine."}]})
            return
        if self.is_entry:
            if not self.entry_done:
                self.entry_done = True
                self._enqueue_reply(ENTRY_TURN)
            else:
                self._enqueue_reply({"stop_reason": "end_turn", "content": [{"type": "text", "text": "It was fine."}]})
            return
        self._enqueue_next_task_turn()

    def _enqueue_next_task_turn(self) -> None:
        if self.step_index < len(self.state.turns):
            spec = self.state.turns[self.step_index]
            self.step_index += 1
            quota_after = bool(spec.get("quota_after")) and not self.state.quota_done
            self._enqueue_reply(spec["calls"], quota_after=quota_after)
        else:
            self._enqueue_reply([_finish()])

    def _on_mcp_answer(self, raw: bytes, silent: bool = False) -> None:
        if silent:
            self.silent_forever = True
            return
        ans = json.loads(raw.decode("utf-8"))
        result = ans.get("result")
        if not isinstance(result, dict) or "content" not in result:
            return  # discover / tools/list
        # Tool result returned by driver.
        blocks = result["content"]
        if not self.is_trial:
            texts = [b["text"] for b in blocks if b.get("type") == "text"]
            images = [b["data"] for b in blocks if b.get("type") == "image"]
            target = self.state.given_entry if self.is_entry else self.state.given_task
            target.append({"prompt": self.prompt, "kind": "tool_result", "texts": texts,
                           "images": len(images), "isError": bool(result.get("isError"))})
        # Emit realistic client "user" report carrying the tool_result (with image data so private_record sees delivery).
        call_id = self._last_answered_call_id or "toolu_unknown"
        self.pending.append(("tool_result", "report", {
            "type": "user",
            "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": call_id, "content": blocks}]},
        }))
        if self.pending_calls:
            nxt = self.pending_calls.pop(0)
            self._last_answered_call_id = nxt["id"]
            self.pending.append(("tool_call", "asked", self._make_tool_call(nxt)))
            return
        if self.is_trial:
            self._enqueue_reply({"stop_reason": "end_turn", "content": [{"type": "text", "text": "Ready."}]})
            return
        if self.current_quota_after:
            self.current_quota_after = False
            self.state.quota_done = True
            self.pending.append(("rate_limit", "report", {
                "type": "rate_limit_event",
                "rate_limit_info": {
                    "status": "rejected",
                    "resetsAt": 1798534800,
                    "rateLimitType": "five_hour",
                    "overageStatus": "rejected",
                    "overageDisabledReason": "out_of_credits",
                    "isUsingOverage": False,
                },
            }))
            self.pending.append(("_stop", "stop_silent", None))
            return
        # If the driver told us "This part is over...", answer with plain text so `asks` drains `turning`.
        if any("This part is over" in b.get("text", "") for b in blocks if b.get("type") == "text"):
            self._enqueue_reply({"stop_reason": "end_turn", "content": [{"type": "text", "text": "Understood."}]})
            return
        if self.is_entry:
            self._enqueue_reply({"stop_reason": "end_turn", "content": [{"type": "text", "text": "Done."}]})
            return
        self._enqueue_next_task_turn()

    _last_answered_call_id: str | None = None

    def _make_tool_call(self, block: dict) -> dict:
        meta = {
            "io.modelcontextprotocol/protocolVersion": serve.MODERN,
            "io.modelcontextprotocol/clientCapabilities": {},
            serve.CALL: block["id"],
        }
        return {
            "jsonrpc": "2.0",
            "id": self._next_rpc_id(),
            "method": "tools/call",
            "params": {"name": block["name"][len(serve.PREFIX):], "arguments": block["input"], "_meta": meta},
        }

    def step(self) -> bool:
        """Advance the fake client by one logical event into `inbox`. Returns True if an item was queued."""
        if self.silent_forever or not self.pending:
            return False
        op, kind, payload = self.pending.pop(0)
        if kind == "stream_batch":
            whole, events = payload
            post_start, _ = self.probe.enter("client_reply", "reply_start", whole["id"])
            if post_start == "os_error":
                self.inbox.put(("gone", "the client's output: OSError"))
                self.silent_forever = True
                return True
            if post_start == "silence":
                self.silent_forever = True
                return False
            if post_start == "truncated":
                # Emit half the stream events without message_stop, then client exits ("gone").
                for ev in events[:max(1, len(events) // 2)]:
                    self.inbox.put(("report", {"type": "stream_event", "event": ev, "parent_tool_use_id": None}))
                self.inbox.put(("gone", "the client has ended"))
                self.silent_forever = True
                return True
            # Queue message_start..message_delta immediately, then hold message_stop for reply_end probe!
            for ev in events[:-1]:
                self.inbox.put(("report", {"type": "stream_event", "event": ev, "parent_tool_use_id": None}))
            self.probe.after(post_start)
            if post_start == "duplicate":
                # Send a second complete copy of the stream after this one finishes.
                self.pending.insert(0, ("reply_end", "stream_end", (whole, events[-1], True)))
            else:
                self.pending.insert(0, ("reply_end", "stream_end", (whole, events[-1], False)))
            return True

        if kind == "stream_end":
            whole, last_ev, dup_reply = payload
            post_end, _ = self.probe.enter("client_reply", "reply_end", f"{whole['id']}:{whole['stop_reason']}")
            if post_end == "os_error":
                self.inbox.put(("gone", "the client's output: OSError"))
                self.silent_forever = True
                return True
            if post_end == "silence":
                self.silent_forever = True
                return False
            if post_end == "truncated":
                # Cut right before message_stop; client drops connection.
                self.inbox.put(("gone", "the client has ended"))
                self.silent_forever = True
                return True
            self.inbox.put(("report", {"type": "stream_event", "event": last_ev, "parent_tool_use_id": None}))
            self.inbox.put(("report", {"type": "assistant", "message": {"id": whole["id"], "model": spend.MODEL, "content": whole["content"]}}))
            if post_end == "signal":
                self.request_rest()
                # Yield an empty poll tick before result arrives so rest() is observed between reply_end and result.
                self.pending.insert(0, ("_delay", "delay", None))
            if whole["stop_reason"] == "tool_use":
                calls = [b for b in whole["content"] if b.get("type") == "tool_use"]
                if calls:
                    first, rest_calls = calls[0], calls[1:]
                    self._last_answered_call_id = first["id"]
                    self.pending_calls = list(rest_calls)
                    self.pending.append(("tool_call", "asked", self._make_tool_call(first)))
            else:
                self.pending.append(("result", "report", {
                    "type": "result", "subtype": "success", "is_error": False, "stop_reason": whole["stop_reason"],
                }))
            if dup_reply or post_end == "duplicate":
                # Replay the exact same reply stream (duplicate message / duplicate call id).
                for ev in fakes.stream(whole, spend.MODEL):
                    self.inbox.put(("report", {"type": "stream_event", "event": ev, "parent_tool_use_id": None}))
            self.probe.after(post_end)
            return True

        if kind == "delay":
            # Return False once so inbox.get raises queue.Empty once, letting Talk.until check port.rest()!
            return False

        if kind == "stop_silent":
            self.silent_forever = True
            return False

        # Handshake RPCs are internal setup; report/tool_call/tool_result/rate_limit/result are probed client_reply places.
        if op in ("discover", "tools_list"):
            self.inbox.put((kind, payload))
            return True

        post, _ = self.probe.enter("client_reply", op, str(payload.get("type") or payload.get("method") or op))
        if post == "os_error":
            self.inbox.put(("gone", "the server's line: OSError" if kind == "asked" else "the client's output: OSError"))
            self.silent_forever = True
            return True
        if post == "silence":
            self.silent_forever = True
            return False
        if post == "signal":
            self.request_rest()
        self.inbox.put((kind, payload))
        if post == "duplicate":
            self.inbox.put((kind, payload))
        self.probe.after(post)
        return True


# ---- template setup (built once and copied per run for speed) ----------------------------------------------------------

_TEMPLATE_DIR: Path | None = None


def _get_template() -> Path:
    global _TEMPLATE_DIR
    if _TEMPLATE_DIR is not None and _TEMPLATE_DIR.is_dir():
        return _TEMPLATE_DIR
    tpl = Path(tempfile.mkdtemp(prefix="k2_drill_tpl_"))
    made = tpl / "made"
    program = tpl / "program"
    login = tpl / "login"
    (made / "EJ4" / "session").mkdir(parents=True, exist_ok=True)
    (made / "EJ4" / "session" / "journal").write_bytes(b"")
    login.mkdir(parents=True, exist_ok=True)
    fakes.product(program)
    (program / play.NAMED).write_text(json.dumps({"run": "trial"}), encoding="utf-8")
    state = {
        "task": "EJ4",
        "named": {},
        "history": 3,
        "practice_fixture": None,
        "files_digest": fixtures.digest(made / "EJ4"),
        "state_digest": "d",
    }
    (made / "EJ4.json").write_text(json.dumps(state), encoding="utf-8")
    (tpl / "private.txt").write_text(PRIVATE_SECRET + "\n", encoding="utf-8")
    _TEMPLATE_DIR = tpl
    return tpl


@dataclass
class SittingSnapshot:
    sitting: int
    counter_after: int
    clock_after: float
    quota_done: bool
    msg_next: int
    rpc_next: int
    task_events: list[tuple]
    given_task: list[dict[str, Any]]
    kept_snapshots: dict[str, bytes]
    prev_paused_active: float | None
    prev_pause_gap: float
    run_dir: Path
    record_root: Path


_SITTING_SNAPSHOTS: dict[int, SittingSnapshot] = {}


def cleanup_snapshots() -> None:
    for snap in list(_SITTING_SNAPSHOTS.values()):
        shutil.rmtree(surroundings.far(snap.run_dir), ignore_errors=True)
        shutil.rmtree(surroundings.far(snap.record_root), ignore_errors=True)
    _SITTING_SNAPSHOTS.clear()


def cleanup_template() -> None:
    global _TEMPLATE_DIR
    cleanup_snapshots()
    if _TEMPLATE_DIR is not None and _TEMPLATE_DIR.exists():
        shutil.rmtree(surroundings.far(_TEMPLATE_DIR), ignore_errors=True)
        _TEMPLATE_DIR = None


# ---- single drill execution (with play.py resumption loop) -------------------------------------------------------------

@dataclass
class RunResult:
    sittings: list[dict[str, Any]] = field(default_factory=list)
    final: dict[str, Any] | None = None
    bare_error: str | None = None
    places: list[Place] = field(default_factory=list)
    fired_primary: bool = False
    fired_secondary: bool = False
    failures: list[str] = field(default_factory=list)
    baseline_texts: list[dict[str, Any]] = field(default_factory=list)


def _snapshot_kept_files(run_dir: Path, unit_dir: Path, record_root: Path) -> dict[str, bytes]:
    """Snapshot all already-finalized/kept files on disk to verify no kept file is ever mutated later."""
    snap: dict[str, bytes] = {}
    for sub in ("program", "made"):
        root = surroundings.far(run_dir / sub)
        if root.is_dir():
            for p in root.rglob("*"):
                if p.is_file():
                    snap[f"{sub}/{p.relative_to(root).as_posix()}"] = p.read_bytes()
    for part in sorted(unit_dir.glob("evidence")) + sorted(unit_dir.glob("entry-*")):
        frames = surroundings.far(part / "frames")
        if frames.is_dir():
            for p in frames.iterdir():
                if p.is_file() and p.suffix == ".png":
                    snap[f"unit/{part.name}/frames/{p.name}"] = p.read_bytes()
        logs = sorted(part.glob("log-*.jsonl"), key=lambda x: int(x.stem.split("-")[1]))
        for log in logs:
            snap[f"unit/{part.name}/{log.name}"] = log.read_bytes()
    return snap


def _copy_dir_contents(src: Path, dst: Path) -> None:
    for item in src.iterdir():
        target = dst / item.name
        if item.is_dir():
            shutil.copytree(surroundings.far(item), surroundings.far(target))
        else:
            shutil.copy2(surroundings.far(item), surroundings.far(target))


def _rewrite_unit_paths(unit_path: Path, new_world: Path, new_rec: Path) -> None:
    cfg = json.loads(unit_path.read_text(encoding="utf-8"))
    cfg["world"] = str(new_world)
    if "record" in cfg:
        cfg["record"]["folder"] = str(new_rec)
    unit_path.write_text(json.dumps(cfg), encoding="utf-8")


def _run_unit(
    primary: FaultSpec | None = None,
    secondary: FaultSpec | None = None,
    baseline_texts: list[dict[str, Any]] | None = None,
    *,
    write_deep_shader: bool = False,
    custom_hook: Callable[[dict[str, Any]], None] | None = None,
    capture_snapshots: bool = False,
) -> RunResult:
    """Execute the full ~12-decision unit (with fault injection and play.py resumes) in a real temp folder."""
    run_dir = Path(tempfile.mkdtemp(prefix="k2_drill_run_"))
    record_root = Path(tempfile.mkdtemp(prefix="k2_drill_rec_"))
    res = RunResult()
    try:
        tpl = _get_template()
        unit_dir = run_dir / "unit"
        worlds_dir = run_dir / "worlds"
        world = worlds_dir / "world"
        spend_ledger = run_dir / "spend" / "ledger.jsonl"
        unit_path = unit_dir / "unit.json"

        # Check if we can start from a clean on-disk sitting snapshot (exact same files, faster for Sitting 2/3 faults!).
        snap: SittingSnapshot | None = None
        if primary is not None and custom_hook is None and not write_deep_shader and _SITTING_SNAPSHOTS:
            for s_num in sorted(_SITTING_SNAPSHOTS, reverse=True):
                cand = _SITTING_SNAPSHOTS[s_num]
                if primary.place > cand.counter_after:
                    snap = cand
                    break

        probe = Probe(run_dir, primary=primary, secondary=secondary)
        clock = DrillClock(probe)
        probe.clock = clock
        api = DrillApi(probe, clock, write_deep_shader=write_deep_shader)
        client_state = DrillClientState(unit_dir / "evidence")

        kept_snapshots: dict[str, bytes] = {}
        prev_paused_active: float | None = None
        prev_pause_gap = 0.0
        start_sitting = 1

        if snap is not None:
            _copy_dir_contents(snap.run_dir, run_dir)
            _copy_dir_contents(snap.record_root, record_root)
            _rewrite_unit_paths(unit_path, world, record_root)
            probe.counter = snap.counter_after
            clock.now = snap.clock_after
            client_state.quota_done = snap.quota_done
            client_state.msg_numbers = itertools.count(snap.msg_next)
            client_state.rpc_numbers = itertools.count(snap.rpc_next)
            api.task_events = list(snap.task_events)
            client_state.given_task = list(snap.given_task)
            kept_snapshots = dict(snap.kept_snapshots)
            prev_paused_active = snap.prev_paused_active
            prev_pause_gap = snap.prev_pause_gap
            start_sitting = snap.sitting + 1
        else:
            unit_dir.mkdir()
            worlds_dir.mkdir()
            config = {
                "unit": "trial/EJ/1",
                "channel": "subscription",
                "long": True,
                "limits": dict(DRILL_LIMITS),
                "start": str(tpl / "made"),
                "world": str(world),
                "program": str(tpl / "program"),
                "command": ["{program}/game.exe", "--log-file", "{events}/godot.log"],
                "environment": {"M600_CHROME": "1"},
                "safe": True,
                "ready": {"session": fakes.READY["session"], "services": ["engine", "journal"]},
                "private": str(tpl / "private.txt"),
                "client": ["claude.exe"],
                "login": str(tpl / "login"),
                "record": {"folder": str(record_root)},
            }
            unit_path.write_text(json.dumps(config), encoding="utf-8")
            # Prepare ledger and program seal cleanly inside harness mode (before drill begins).
            with probe.harness(), \
                    mock.patch.object(spend, "LEDGER", spend_ledger), \
                    mock.patch.object(spend, "time", clock), \
                    mock.patch.object(record, "time", clock), \
                    mock.patch.object(os, "fsync", lambda fd: None):
                spend.Ledger().create()
                play.seal("trial", tpl / "program", api)

        # Hooked serve.client yielding real serve.Talk driven by our in-process fake client.
        rest_requested = False

        def request_rest() -> None:
            nonlocal rest_requested
            rest_requested = True

        @contextlib.contextmanager
        def fake_serve_client(command, environment, folder, tools, prompt, keep, clk=clock):
            # Write prompt.txt, server.json, client.log with retry_busy just as real serve.client does.
            spend.retry_busy(lambda: (folder / "prompt.txt").write_text(prompt, encoding="utf-8", newline="\n"))
            spend.retry_busy(lambda: (folder / "server.json").write_text(json.dumps({"mcpServers": {serve.SERVER: {
                "type": "stdio", "command": sys.executable, "args": ["-B", str(K2 / "relay.py"), "drill"],
                "env": {"K2_RELAY": "00" * 32}}}}), encoding="utf-8"))
            with spend.retry_busy(lambda: open(folder / "client.log", "ab")) as log:
                log.write(b"client started\n")
            sess = _FakeClientSession(client_state, tools, prompt, clock, probe, request_rest)
            talk = serve.Talk(tools, sess.inbox, sess.messages, sess.answers, keep, clock)
            yield talk

        # Wrap surroundings.Search.at so search() is also instrumented (for Ctrl+C / signal in last search!).
        real_search_at = surroundings.Search.at

        def hooked_search_at(self_search, w, cmd, added, given):
            inner = real_search_at(self_search, w, cmd, added, given)

            def wrapped_search():
                post, _ = probe.enter("program_look", "search", w.name)
                if post == "signal":
                    raise KeyboardInterrupt("Ctrl+C in search")
                out = inner()
                probe.after(post)
                return out
            return wrapped_search

        h_open, h_io_open, h_replace, h_fsync = _make_disk_hooks(probe, (run_dir, record_root))
        real_beside = surroundings.beside

        def fake_private(path: Path | None, machine=None):
            lines = path.read_text(encoding="utf-8").splitlines() if path else []
            return list(dict.fromkeys([FAKE_USER, FAKE_HOME, *[l.strip() for l in lines if l.strip()]]))

        def fake_beside(folder: Path):
            return [one for one in real_beside(folder) if str(run_dir) in one]

        kept_mutations: list[str] = []
        pause_active_checks: list[tuple[int, float, float, float]] = []  # (sitting, prev_active, pause_gap, next_active)

        env_extra = {play.KEY: FAKE_KEY, "USERNAME": FAKE_USER, "USERPROFILE": FAKE_HOME}

        patches = [
            mock.patch.object(spend, "LEDGER", spend_ledger),
            mock.patch.object(driver, "TALK", DRILL_TALK),
            mock.patch.object(driver, "NEAR", DRILL_NEAR),
            mock.patch.object(serve, "client", fake_serve_client),
            mock.patch.object(serve, "time", clock),
            mock.patch.object(spend, "time", clock),
            mock.patch.object(record, "time", clock),
            mock.patch.object(window, "time", clock),
            mock.patch.object(window.threading, "Thread", _InlineThread),
            mock.patch.object(private_record, "Line", StraightLine),
            mock.patch.object(private_record.time, "perf_counter_ns", clock.perf_counter_ns),
            mock.patch.object(surroundings, "private", fake_private),
            mock.patch.object(surroundings, "beside", fake_beside),
            mock.patch.object(surroundings.Search, "at", hooked_search_at),
            mock.patch.object(os, "replace", h_replace),
            mock.patch.object(os, "fsync", h_fsync),
            mock.patch.object(io, "open", h_io_open),
            mock.patch("builtins.open", h_open),
            mock.patch.dict(os.environ, env_extra),
        ]

        with contextlib.ExitStack() as stack:
            for p in patches:
                stack.enter_context(p)
            if custom_hook is not None:
                custom_hook({"run_dir": run_dir, "world": world, "unit_path": unit_path,
                             "probe": probe, "clock": clock, "api": api, "client_state": client_state})

            for sitting in range(start_sitting, MAX_RESUMES + 1):
                probe.sitting = sitting
                probe.dead = False
                rest_requested = False

                # Before each resume sitting, verify no previously kept file changed.
                with probe.harness():
                    for kpath, old_bytes in kept_snapshots.items():
                        full = surroundings.far(run_dir / kpath)
                        if not full.exists():
                            kept_mutations.append(f"missing kept file {kpath}")
                        else:
                            now_bytes = full.read_bytes()
                            if now_bytes != old_bytes:
                                kept_mutations.append(f"changed kept file {kpath}")

                # Track active seconds after a pause gap (e.g. 5-hour quota rest).
                began_count_before = 0
                with probe.harness():
                    if (unit_dir / "evidence").exists():
                        try:
                            began_count_before = len(record.read(unit_dir / "evidence")[0])
                        except Exception:
                            began_count_before = 0

                sitting_result: dict[str, Any] | None = None
                try:
                    sitting_result = play.play(unit_path, rest=lambda: rest_requested, api=api, clock=clock)
                    res.sittings.append({"sitting": sitting, "result": sitting_result})
                except Died:
                    # Hard process death: OS kills job object; a person restarts play.py!
                    api.kill_on_driver_death()
                    probe.dead = False
                    res.sittings.append({"sitting": sitting, "died": True})
                    # If this sitting began after a pause before dying, check its own `began` active time and clear pause tracker!
                    if prev_paused_active is not None:
                        with probe.harness():
                            if (unit_dir / "evidence").exists():
                                try:
                                    ev_rows = record.read(unit_dir / "evidence")[0]
                                    new_began = next((r for r in ev_rows[began_count_before:] if r["kind"] == "began"), None)
                                    if new_began is not None:
                                        pause_active_checks.append((sitting, prev_paused_active, prev_pause_gap, new_began["active"]))
                                except Exception:
                                    pass
                        prev_paused_active = None
                        prev_pause_gap = 0.0
                    # If secondary fault is configured and primary just fired, switch to recovery counting!
                    if secondary is not None and primary is not None and primary.fired and not probe.recovery_mode:
                        probe.start_recovery_counting()
                    # Advance simulated wall clock during restart gap (e.g. 30s) to verify death cost doesn't depend on delay.
                    clock.now += 30.0
                    continue
                except (driver.Stop, spend.Failure, record.Damaged, OSError) as stop:
                    # Same handling as play.main(): refusal/stop/disk error before unit began.
                    sitting_result = {
                        "class": "not begun",
                        "reason": stop.reason if isinstance(stop, driver.Stop) else driver.fault(stop),
                        "note": stop.note if isinstance(stop, driver.Stop) else "",
                        "stops_run": getattr(stop, "stops_run", True),
                    }
                    res.sittings.append({"sitting": sitting, "result": sitting_result})
                except HangError as herr:
                    res.bare_error = f"HangError: {herr}"
                    break
                except BaseException as exc:
                    res.bare_error = f"{type(exc).__name__}: {exc}\n{''.join(traceback.format_tb(exc.__traceback__)[-3:])}"
                    break

                # Record active time check if we resumed after a pause!
                if prev_paused_active is not None:
                    with probe.harness():
                        if (unit_dir / "evidence").exists():
                            try:
                                ev_rows = record.read(unit_dir / "evidence")[0]
                                new_began = next((r for r in ev_rows[began_count_before:] if r["kind"] == "began"), None)
                                if new_began is not None:
                                    pause_active_checks.append((sitting, prev_paused_active, prev_pause_gap, new_began["active"]))
                            except Exception:
                                pass
                    prev_paused_active = None
                    prev_pause_gap = 0.0

                # Update kept-file snapshots for completed logs & frames.
                with probe.harness():
                    kept_snapshots |= _snapshot_kept_files(run_dir, unit_dir, record_root)

                assert sitting_result is not None
                if sitting_result.get("class") == "paused":
                    # Advance simulated clock during the pause (5 hours on quota rest, 60s otherwise) -> must cost 0 minutes!
                    gap = QUOTA_WAIT_SECONDS if sitting_result.get("reason") == "no reply" else 60.0
                    with probe.harness():
                        if (unit_dir / "evidence").exists():
                            try:
                                ev_rows = record.read(unit_dir / "evidence")[0]
                                if ev_rows and ev_rows[-1]["kind"] == "result":
                                    prev_paused_active = ev_rows[-1]["active"]
                                    prev_pause_gap = gap
                            except Exception:
                                pass
                    if secondary is not None and primary is not None and primary.fired and not probe.recovery_mode:
                        probe.start_recovery_counting()
                    clock.now += gap
                    if capture_snapshots:
                        with probe.harness():
                            s_run = Path(tempfile.mkdtemp(prefix=f"k2_drill_s{sitting}_run_"))
                            s_rec = Path(tempfile.mkdtemp(prefix=f"k2_drill_s{sitting}_rec_"))
                            _copy_dir_contents(run_dir, s_run)
                            _copy_dir_contents(record_root, s_rec)
                            _SITTING_SNAPSHOTS[sitting] = SittingSnapshot(
                                sitting=sitting,
                                counter_after=probe.counter,
                                clock_after=clock.now,
                                quota_done=client_state.quota_done,
                                msg_next=next(client_state.msg_numbers),
                                rpc_next=next(client_state.rpc_numbers),
                                task_events=list(api.task_events),
                                given_task=list(client_state.given_task),
                                kept_snapshots=dict(kept_snapshots),
                                prev_paused_active=prev_paused_active,
                                prev_pause_gap=prev_pause_gap,
                                run_dir=s_run,
                                record_root=s_rec,
                            )
                    continue

                # Terminal outcome reached!
                res.final = sitting_result
                break

        res.places = list(probe.places)
        res.fired_primary = bool(primary.fired) if primary is not None else True
        res.fired_secondary = bool(secondary.fired) if secondary is not None else True
        res.baseline_texts = list(client_state.given_task)

        # ---- Run the 6 independent invariant checks (reading files on disk & fake ground truth) ----
        if primary is not None and not res.fired_primary:
            res.failures.append(f"fault_not_fired: primary {primary.place}:{primary.fault} never reached its place")
        if secondary is not None and not res.fired_secondary:
            res.failures.append(f"fault_not_fired: secondary {secondary.place}:{secondary.fault} never reached its place")

        ctx = {
            "run_dir": run_dir,
            "unit_dir": unit_dir,
            "world": world,
            "record_root": record_root,
            "spend_ledger": spend_ledger,
            "api": api,
            "client_state": client_state,
            "res": res,
            "kept_mutations": kept_mutations,
            "pause_active_checks": pause_active_checks,
            "baseline_texts": baseline_texts,
            "primary": primary,
            "secondary": secondary,
        }
        for checker in (
            check_ended,
            check_actions,
            check_counts,
            check_record,
            check_model_texts,
            check_no_leaks,
        ):
            msg = checker(ctx)
            if msg:
                res.failures.append(f"{checker.__name__}: {msg}")
        return res
    finally:
        shutil.rmtree(surroundings.far(run_dir), ignore_errors=True)
        shutil.rmtree(surroundings.far(record_root), ignore_errors=True)


# ---- the 6 invariant check functions (each named in its failure message) -----------------------------------------------

def check_ended(ctx: dict[str, Any]) -> str | None:
    """1. Unit ended by finish or a named stop; no hang; no bare Python error."""
    res: RunResult = ctx["res"]
    unit_dir: Path = ctx["unit_dir"]
    primary: FaultSpec | None = ctx["primary"]
    secondary: FaultSpec | None = ctx["secondary"]
    if res.bare_error:
        return f"bare Python error: {res.bare_error.splitlines()[0]}"
    if res.final is None:
        return f"unit did not reach a terminal end after {len(res.sittings)} sittings (last={res.sittings[-1] if res.sittings else None})"
    final = res.final
    if final.get("class") == "paused":
        return f"unit remained paused: {final}"
    reason = final.get("reason")
    faults_active = {s.fault for s in (primary, secondary) if s is not None}
    # A transient disk_busy ("used by another program" for 2.5s) alone must NEVER kill or abort the unit!
    if faults_active == {"disk_busy"} and reason != "finish":
        return f"transient disk_busy aborted unit with {final.get('class')}:{reason} ({final.get('note', '')})"
    if final.get("class") == "not begun":
        if re.match(r"^(AttributeError|TypeError|KeyError|ValueError|IndexError|RuntimeError|ZeroDivisionError|NameError)\b", str(reason)):
            return f"bare Python error wrapped as not begun: {reason}"
        return None
    if reason not in driver.REASONS:
        return f"unknown stop reason {reason!r}"
    # driver error is only acceptable when an injected os_error hit a non-disk API call.
    if reason == "driver error" and "os_error" not in faults_active:
        return f"driver error: {final.get('note')}"
    # Verify on disk (not trusting driver's return value alone).
    # Note: if an entry stopped the run (stops_run=True), play.both() returns that entry's result
    # without opening or appending to the task's evidence/ folder (which still holds the prior pause).
    entry_stopped = False
    if final.get("stops_run") and "entry" not in final:
        for entry_dir in sorted(unit_dir.glob("entry-*"), key=lambda p: int(p.name.split("-")[1]), reverse=True):
            if any(entry_dir.glob("log-*.jsonl")):
                try:
                    erows, _, _ = record.read(entry_dir)
                except Exception:
                    break
                if erows and erows[-1]["kind"] == "result" and erows[-1].get("stops_run"):
                    entry_stopped = True
                    if erows[-1]["reason"] not in driver.REASONS:
                        return f"disk entry result has unknown reason {erows[-1]['reason']!r}"
                break
    ev_dir = unit_dir / "evidence"
    if not entry_stopped and ev_dir.exists() and any(ev_dir.glob("log-*.jsonl")):
        try:
            rows, _, _ = record.read(ev_dir)
        except Exception as exc:
            return f"evidence unreadable on disk: {exc}"
        if rows and rows[-1]["kind"] == "result":
            disk_reason = rows[-1]["reason"]
            if disk_reason not in driver.REASONS:
                return f"disk result has unknown reason {disk_reason!r}"
            if disk_reason == "driver error" and "os_error" not in faults_active:
                return f"disk result is driver error: {rows[-1].get('note')}"
            if rows[-1]["class"] == "paused":
                return f"disk result is still paused: {rows[-1]}"
    return None


def _reconstruct_window_actions(events: list[tuple]) -> list[tuple]:
    """Reconstruct logical non-wait actions that reached the fake window from its raw event stream."""
    # Each action's window events are recorded in order in api.task_events.
    return list(events)


def check_actions(ctx: dict[str, Any]) -> str | None:
    """2. No action reached the window twice; none recorded as done is missing; unknown fate is recorded & told."""
    unit_dir: Path = ctx["unit_dir"]
    api: DrillApi = ctx["api"]
    ev_dir = unit_dir / "evidence"
    if not ev_dir.exists() or not any(ev_dir.glob("log-*.jsonl")):
        if api.task_events:
            return f"window received {len(api.task_events)} events without any evidence log"
        return None
    try:
        rows, _, _ = record.read(ev_dir)
    except Exception:
        return None  # check_record reports damaged evidence

    # Check every recorded input/became pair and collect expected events of done actions.
    done_non_wait_events: list[tuple] = []
    seen_done_actions: list[tuple[int, dict]] = []
    i = 0
    while i < len(rows):
        row = rows[i]
        if row["kind"] == "input":
            action = row["action"]
            # Find the matching became row before next input/began/end.
            became = None
            for j in range(i + 1, len(rows)):
                if rows[j]["kind"] == "became":
                    became = rows[j]
                    break
                if rows[j]["kind"] in ("input", "began"):
                    break
            if became is None or became.get("outcome") is None:
                # Fate is unknown: if a later sitting began, its `began` row MUST record unknown == row["n"].
                later_began = next((r for r in rows[i + 1:] if r["kind"] == "began"), None)
                if later_began is not None and later_began.get("unknown") != row["n"]:
                    return f"input row {row['n']} has unknown fate but next began has unknown={later_began.get('unknown')}"
            elif became["outcome"] == driver.DONE:
                if action["do"] != "wait":
                    ev_list = window.events(action)
                    done_non_wait_events.extend(ev_list)
                    seen_done_actions.append((row["n"], action))
            elif became["outcome"] == driver.PART:
                # Model must be told "perhaps done, perhaps only in part" in the next told row (if any).
                next_told = next((r for r in rows[i + 1:] if r["kind"] == "told"), None)
                if next_told is not None and driver.PART not in next_told["text"]:
                    return f"partial action at row {row['n']} not reported as unknown in told row {next_told['n']}"
        i += 1

    # Verify every event of every recorded DONE action actually reached the window (subsequence match in order).
    actual = list(api.task_events)
    pos = 0
    for ev in done_non_wait_events:
        # Match event ignoring screen offset on move (on_screen adds +100, +50 in DrillApi).
        expected = ("move", ev[1] + 100, ev[2] + 50) if ev[0] == "move" else ev
        found = False
        while pos < len(actual):
            if actual[pos] == expected:
                pos += 1
                found = True
                break
            pos += 1
        if not found:
            return f"recorded DONE action event {expected} never reached the window (actual count={len(actual)})"

    # Verify no unique single-use key/text action reached the window twice!
    # In our 12-decision unit, each key press (U, R, Ctrl+S, P, Enter-commit, L) and drag is planned at most once.
    key_ups = [ev[1] for ev in actual if ev[0] == "key" and not ev[2] and ev[1] in ("U", "R", "F", "S", "P", "L")]
    for k in ("U", "R", "F", "S", "P", "L"):
        if key_ups.count(k) > 1:
            return f"action key {k!r} reached the window {key_ups.count(k)} times (duplicate execution)"
    return None


def check_counts(ctx: dict[str, Any]) -> str | None:
    """3. Decisions, actions and minutes match the record on disk; no limit passed by >1; quota wait costs 0 min."""
    unit_dir: Path = ctx["unit_dir"]
    pause_active_checks: list[tuple[int, float, float, float]] = ctx["pause_active_checks"]

    for sitting, prev_active, gap, next_active in pause_active_checks:
        if abs(next_active - prev_active) > 0.002:
            return f"pause of {gap}s before sitting {sitting} changed active time from {prev_active} to {next_active}"

    ev_dir = unit_dir / "evidence"
    if not ev_dir.exists() or not any(ev_dir.glob("log-*.jsonl")):
        return None
    try:
        rows, _, _ = record.read(ev_dir)
    except Exception:
        return None
    if not rows:
        return None

    was = driver.Before(rows)
    disk_decisions = was.used["decisions"]
    disk_actions = was.used["actions"]

    # No limit passed by more than one step.
    if disk_decisions > DRILL_LIMITS["decisions"] + 1:
        return f"decisions {disk_decisions} exceeded limit {DRILL_LIMITS['decisions']} by more than 1"
    if disk_actions > DRILL_LIMITS["actions"] + 1:
        return f"actions {disk_actions} exceeded limit {DRILL_LIMITS['actions']} by more than 1"
    last_active = rows[-1].get("active", 0.0)
    if last_active > DRILL_LIMITS["minutes"] * 60 + driver.ACTION + 60:
        return f"active seconds {last_active} exceeded limit {DRILL_LIMITS['minutes'] * 60} by more than one step"

    if rows[-1]["kind"] == "result":
        r = rows[-1]
        if r["used"]["decisions"] != disk_decisions:
            return f"result decisions {r['used']['decisions']} != recomputed {disk_decisions}"
        if r["used"]["actions"] != disk_actions:
            return f"result actions {r['used']['actions']} != recomputed {disk_actions}"
        expected_min = round(r["active"] / 60, 3)
        if abs(r["minutes"] - expected_min) > 0.002:
            return f"result minutes {r['minutes']} != active/60 {expected_min}"
    return None


def check_record(ctx: dict[str, Any]) -> str | None:
    """4. Record chain is whole and record.py's own check accepts it; no kept file was changed."""
    unit_dir: Path = ctx["unit_dir"]
    spend_ledger: Path = ctx["spend_ledger"]
    kept_mutations: list[str] = ctx["kept_mutations"]

    if kept_mutations:
        return "; ".join(kept_mutations[:3])

    # Check every evidence folder on disk with record.read(folder, head).
    parts = [p for p in [unit_dir / "evidence", *sorted(unit_dir.glob("entry-*"))] if p.exists() and any(p.glob("log-*.jsonl"))]
    for part in parts:
        try:
            rows, head, torn = record.read(part)
        except record.Damaged as exc:
            # A disk_full/os_error/truncated fault directly on the log or mark can legitimately stop with damaged evidence,
            # but record.read() without head should ALWAYS accept valid prefix + torn tail!
            return f"record.read({part.name}) rejected log: {exc}"
        if rows and rows[-1]["kind"] == "result":
            disk_head = rows[-1].get("head")
            if disk_head:
                try:
                    record.read(part, disk_head)
                except record.Damaged as exc:
                    return f"record.read({part.name}, head) failed: {exc}"
            # Also verify frames referenced by rows exist and match SHA-256.
            try:
                record.pictures(part, rows)
            except record.Damaged as exc:
                return f"record.pictures({part.name}) failed: {exc}"

    # Verify spend ledger itself is still readable (unless a fault directly corrupted ledger/head and stopped with damaged evidence).
    res: RunResult = ctx["res"]
    final_reason = (res.final or {}).get("reason", "")
    if spend_ledger.exists():
        with mock.patch.object(spend, "LEDGER", spend_ledger):
            try:
                spend.Ledger().status(readonly=True)
            except spend.Damaged as exc:
                if "damaged" not in str(final_reason):
                    return f"spend ledger damaged ({exc}) but unit ended with {final_reason!r}"
    return None


_LEFT_RE = re.compile(r"Left: \d+ decisions, \d+ actions, \d+ minutes\.")
_CONV_RE = re.compile(r"\nDecisions left in this conversation: \d+\. The work goes on in a new one, with your last note\.")
_CONT_PREFIX = check.marked(driver.MESSAGES, "continued").split("{note}")[0]


def _normalize_model_text(text: str) -> str:
    """Strip legitimate interruption/counter variations from a model-facing message."""
    t = _CONV_RE.sub("", text)
    t = _LEFT_RE.sub("Left: <D> decisions, <A> actions, <M> minutes.", t)
    if t.startswith(_CONT_PREFIX):
        # Continued opening after a pause/crash: normalize to the standard opening placeholder.
        _, _, rest = t.partition("Left: ")
        return "CONTINUED\nLeft: " + rest if rest else "CONTINUED"
    return t


def check_model_texts(ctx: dict[str, Any]) -> str | None:
    """5. The model was never given text differing from the fault-free unit, except sentences about the interruption."""
    client_state: DrillClientState = ctx["client_state"]
    baseline_texts: list[dict[str, Any]] | None = ctx["baseline_texts"]
    if not baseline_texts:
        return None  # baseline run itself

    base_prompts = {m["prompt"] for m in baseline_texts}
    base_norm = {_normalize_model_text(t) for m in baseline_texts for t in m["texts"]}
    # Allowed extra interruption sentences defined by driver.py.
    allowed_fragments = (
        "CONTINUED",
        driver.Unit.CUT_OFF,
        driver.PART,
        "The program closed and is open again.",
        "This part is over, and nothing more has to be done.",
        "Nothing was done.",
    )

    for entry in client_state.given_task:
        if entry["prompt"] not in base_prompts:
            return "model received a task prompt that differs from the fault-free unit"
        for text in entry["texts"]:
            # Never leak Python tracebacks or internal stop notes to the model.
            if "Traceback" in text or "injected system error" in text or "No space left" in text:
                return f"internal error leaked into model text: {text[:120]!r}"
            norm = _normalize_model_text(text)
            if norm in base_norm:
                continue
            if any(frag in norm for frag in allowed_fragments):
                continue
            # Also allow partial/not-done action summaries ("1 done; 2 not done." etc.) when interrupted mid-list.
            first_line = norm.split("\n", 1)[0]
            if re.fullmatch(r"(?:\d+ (?:done|not done|perhaps done, perhaps only in part)(?:; )?)+\.(?: " + re.escape(driver.UNSEEN) + r")?", first_line):
                continue
            return f"unexpected model text not in fault-free unit: {text[:140]!r}"
    return None


def check_no_leaks(ctx: dict[str, Any]) -> str | None:
    """6. Nothing of a key, a home folder or a user name stands in any file of the unit."""
    run_dir: Path = ctx["run_dir"]
    record_root: Path = ctx["record_root"]
    secrets_to_check: list[tuple[str, str]] = [
        ("fake API key", FAKE_KEY),
        ("fake home folder", FAKE_HOME),
        ("fake user name", FAKE_USER),
        ("private secret", PRIVATE_SECRET),
    ]
    real_home = str(Path.home())
    real_user = os.environ.get("USERNAME") or os.environ.get("USER") or ""
    # Always check real home/user in evidence, entries, private records, spend ledger (driver outputs);
    # unit.json itself holds temp dir paths which may live under %TEMP%.
    real_patterns: list[tuple[str, bytes]] = []
    for label, text in (("real home folder", real_home), ("real user name", real_user)):
        if text and len(text) >= 3:
            for form in {text, text.replace("\\", "/"), json.dumps(text)[1:-1]}:
                for enc in ("utf-8", "utf-16-le"):
                    real_patterns.append((label, form.encode(enc).lower()))

    patterns: list[tuple[str, bytes]] = []
    for label, text in secrets_to_check:
        for form in {text, text.replace("\\", "/"), json.dumps(text)[1:-1]}:
            for enc in ("utf-8", "utf-16-le"):
                patterns.append((label, form.encode(enc).lower()))

    for base_root in (run_dir, record_root):
        root = surroundings.far(base_root)
        for p in root.rglob("*"):
            if not p.is_file():
                continue
            rel = p.relative_to(root).as_posix()
            if rel == "private.txt":
                continue  # input secret list itself
            try:
                data = p.read_bytes()
            except OSError:
                continue
            low = data.lower()
            for label, pat in patterns:
                if pat in low:
                    return f"{label} found in file {rel}"
            # Check real home/username in every driver-written output file (evidence, entry, private_record, spend).
            if base_root is record_root or rel.startswith(("unit/evidence/", "unit/entry-", "spend/")):
                for label, pat in real_patterns:
                    if pat in low:
                        return f"{label} found in file {rel}"
    return None


# ---- targeted scenarios for the 5 known issues -------------------------------------------------------------------------

def run_scenario(name: str, baseline_texts: list[dict[str, Any]] | None = None) -> RunResult:
    """Run one named edge-case scenario."""
    if name == "rejected_120s":
        return _scenario_rejected_120s()
    if name == "signal_silent_result":
        return _scenario_signal_silent_result(baseline_texts)
    if name == "death_opening_launch":
        return _scenario_death_opening_launch(baseline_texts)
    if name == "ctrlc_last_search":
        return _scenario_ctrlc_last_search(baseline_texts)
    if name == "old_unit_260":
        return _scenario_old_unit_260(baseline_texts)
    raise ValueError(f"unknown scenario {name!r}")


def _scenario_rejected_120s() -> RunResult:
    """Known #1: a reply streaming for >120s after a 'rejected' rate_limit_event should not be cut off."""
    res = RunResult(fired_primary=True, fired_secondary=True)
    run_dir = Path(tempfile.mkdtemp(prefix="k2_drill_scen_"))
    try:
        probe = Probe(run_dir)
        clock = DrillClock(probe)
        probe.clock = clock
        world = run_dir / "world"
        program = fakes.Program(world, clock)
        ev = record.Evidence(run_dir / "evidence", world, run_dir / "units" / "u.json")
        view = check.solver_view(next(t for t in check.load_long()["tasks"] if t["id"] == "EJ"))
        view["limits"] = dict(DRILL_LIMITS)
        start_state = {"named": {}, "history": 3, "practice_fixture": None,
                       "ready": {"build": fakes.READY["build"], "session": fakes.READY["session"], "services": ["engine", "journal"]}}
        unit = driver.Unit("trial/EJ/1", view, "cards", start_state, program, ev, long=True, clock=clock)
        box, msgs, answers = queue.Queue(), queue.Queue(), queue.Queue()
        talk = serve.Talk(unit.tools, box, msgs, answers, unit.note, clock)
        talk.proven = True

        # Build a reply whose stream deltas arrive every 30s over 150s AFTER a 'rejected' quota notice!
        whole = fakes.reply([_finish("done after slow stream")], 1, serve.PREFIX)
        events = list(fakes.stream(whole, spend.MODEL))
        # Schedule: message_start + block_start, then rate_limit_event(rejected), then 5 ticks of 30s each with deltas, then stop + tool_call!
        schedule: list[tuple[float, tuple]] = [
            (0.0, ("report", {"type": "stream_event", "event": events[0]})),
            (1.0, ("report", {"type": "stream_event", "event": events[1]})),
            (2.0, ("report", {"type": "rate_limit_event", "rate_limit_info": {
                "status": "rejected", "resetsAt": 1798534800, "rateLimitType": "five_hour",
                "overageStatus": "rejected", "overageDisabledReason": "out_of_credits", "isUsingOverage": False}})),
        ]
        t = 32.0
        for ev_item in events[2:-1]:
            schedule.append((t, ("report", {"type": "stream_event", "event": ev_item})))
            t += 30.0
        # Ensure total time after rejected notice is > 120s (PATIENCE).
        t = max(t, 150.0)
        schedule.append((t, ("report", {"type": "stream_event", "event": events[-1]})))
        call_block = next(b for b in whole["content"] if b["type"] == "tool_use")
        schedule.append((t + 0.5, ("asked", {
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": "finish", "arguments": call_block["input"], "_meta": {serve.CALL: call_block["id"]}}})))

        idx = 0
        real_get = box.get

        def timed_get(timeout=0.2):
            nonlocal idx
            if idx < len(schedule) and clock.now >= schedule[idx][0]:
                item = schedule[idx][1]
                idx += 1
                return item
            clock.now += timeout
            if idx < len(schedule) and clock.now >= schedule[idx][0]:
                item = schedule[idx][1]
                idx += 1
                return item
            raise queue.Empty

        with mock.patch.object(box, "get", timed_get), mock.patch.object(record.os, "fsync"), \
                mock.patch.object(spend.os, "fsync"), mock.patch.object(spend, "time", clock), \
                mock.patch.object(record, "time", clock):
            result = unit.played(lambda: (unit.begin(), talk.until(unit)))
        res.final = result
        if result["reason"] != "finish":
            res.failures.append(f"check_ended: streaming reply after rejected notice was cut at {clock.now:.1f}s ({result['reason']}: {result['note']})")
    finally:
        shutil.rmtree(surroundings.far(run_dir), ignore_errors=True)
    return res


def _scenario_signal_silent_result(baseline_texts: list[dict[str, Any]] | None) -> RunResult:
    """Known #2: a rest signal between a silent reply's message_stop and the client's 'result'."""
    res = RunResult(fired_primary=True, fired_secondary=True)
    run_dir = Path(tempfile.mkdtemp(prefix="k2_drill_scen_"))
    try:
        probe = Probe(run_dir)
        clock = DrillClock(probe)
        probe.clock = clock
        world = run_dir / "world"
        program = fakes.Program(world, clock)
        ev = record.Evidence(run_dir / "evidence", world, run_dir / "units" / "u.json")
        view = check.solver_view(next(t for t in check.load_long()["tasks"] if t["id"] == "EJ"))
        view["limits"] = {"decisions": 2, "actions": 20, "minutes": 20}
        start_state = {"named": {}, "history": 3, "practice_fixture": None,
                       "ready": {"build": fakes.READY["build"], "session": fakes.READY["session"], "services": ["engine", "journal"]}}
        rest_flag = False
        unit = driver.Unit("trial/EJ/1", view, "cards", start_state, program, ev, long=True, rest=lambda: rest_flag, clock=clock)
        box, msgs, answers = queue.Queue(), queue.Queue(), queue.Queue()
        talk = serve.Talk(unit.tools, box, msgs, answers, unit.note, clock)
        talk.proven = True

        # Decision 1: act(press U) -> creates moment "the first turn".
        w1 = fakes.reply([_act(_press("U"))], 1, serve.PREFIX)
        c1 = next(b for b in w1["content"] if b["type"] == "tool_use")
        # Decision 2: silent reply (uses up the last decision limit=2!), signal arrives BEFORE client's "result"!
        w2 = fakes.reply([], 2, serve.PREFIX)
        # Question reply for "the first turn" moment.
        w3 = fakes.reply({"stop_reason": "end_turn", "content": [{"type": "text", "text": "Looked fine."}]}, 3, serve.PREFIX)

        stage = [0]
        queue_items: list[Any] = [
            *[("report", {"type": "stream_event", "event": e}) for e in fakes.stream(w1, spend.MODEL)],
            ("asked", {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                       "params": {"name": "act", "arguments": c1["input"], "_meta": {serve.CALL: c1["id"]}}}),
            *[("report", {"type": "stream_event", "event": e}) for e in fakes.stream(w2, spend.MODEL)],
            "SIGNAL_AND_GAP",
            ("report", {"type": "result", "subtype": "success", "is_error": False, "stop_reason": "end_turn"}),
        ]

        def scripted_get(timeout=0.2):
            nonlocal rest_flag
            if queue_items:
                nxt = queue_items.pop(0)
                if nxt == "SIGNAL_AND_GAP":
                    rest_flag = True
                    clock.now += timeout
                    raise queue.Empty
                return nxt
            if not msgs.empty():
                msgs.get_nowait()
                for e in fakes.stream(w3, spend.MODEL):
                    queue_items.append(("report", {"type": "stream_event", "event": e}))
                queue_items.append(("report", {"type": "result", "subtype": "success", "is_error": False, "stop_reason": "end_turn"}))
                return queue_items.pop(0)
            clock.now += timeout
            if clock.now > 300:
                raise HangError("timed out in signal_silent_result")
            raise queue.Empty

        def asks(message: list) -> str:
            words = serve.Words(unit.in_time, unit.ids)
            if talk.turning:
                talk.until(words)
                words.said.clear()
            talk.say(message)
            talk.until(words)
            return "\n".join(words.said)

        with mock.patch.object(box, "get", scripted_get), mock.patch.object(record.os, "fsync"), \
                mock.patch.object(spend.os, "fsync"), mock.patch.object(spend, "time", clock), \
                mock.patch.object(record, "time", clock):
            result = unit.played(lambda: (unit.begin(), talk.until(unit)), asks)
        res.final = result
        rows = record.read(run_dir / "evidence")[0]
        no_answers = [r for r in rows if r["kind"] == "no answer"]
        # With decisions=2 used up on the silent reply, over() must end with "decisions used up", NOT "paused",
        # and talk.turning must be False so questions do not fail with "the client ended the turn"!
        if result["reason"] != "decisions used up":
            res.failures.append(f"check_ended: signal before result bypassed over()/result (got reason={result['reason']!r}, class={result['class']!r})")
        if no_answers:
            res.failures.append(f"check_record: post-end question failed with stray result: {no_answers[0]['why']}")
    finally:
        shutil.rmtree(surroundings.far(run_dir), ignore_errors=True)
    return res


def _scenario_death_opening_launch(baseline_texts: list[dict[str, Any]] | None) -> RunResult:
    """Known #3: driver dies between note('opening') and api.start() while paused world files are tampered."""
    res = RunResult(fired_primary=True, fired_secondary=True)
    run_dir = Path(tempfile.mkdtemp(prefix="k2_drill_scen_"))
    record_root = Path(tempfile.mkdtemp(prefix="k2_drill_srec_"))
    try:
        tpl = _get_template()
        for name in ("made", "program", "login", "private.txt"):
            src, dst = tpl / name, run_dir / name
            shutil.copytree(src, dst) if src.is_dir() else shutil.copy2(src, dst)
        unit_dir = run_dir / "unit"
        unit_dir.mkdir()
        worlds_dir = run_dir / "worlds"
        worlds_dir.mkdir()
        world = worlds_dir / "world"
        spend_ledger = run_dir / "spend" / "ledger.jsonl"
        config = {
            "unit": "trial/EJ/1", "channel": "subscription", "long": True, "limits": dict(DRILL_LIMITS),
            "start": str(run_dir / "made"), "world": str(world), "program": str(run_dir / "program"),
            "command": ["{program}/game.exe", "--log-file", "{events}/godot.log"], "environment": {"M600_CHROME": "1"},
            "safe": True, "ready": {"session": fakes.READY["session"], "services": ["engine", "journal"]},
            "private": str(run_dir / "private.txt"), "client": ["claude.exe"], "login": str(run_dir / "login"),
            "record": {"folder": str(record_root)},
        }
        unit_path = unit_dir / "unit.json"
        unit_path.write_text(json.dumps(config), encoding="utf-8")
        probe = Probe(run_dir)
        clock = DrillClock(probe)
        probe.clock = clock
        api = DrillApi(probe, clock)
        client_state = DrillClientState(unit_dir / "evidence")
        with probe.harness(), mock.patch.object(spend, "LEDGER", spend_ledger), \
                mock.patch.object(spend, "time", clock), mock.patch.object(os, "fsync", lambda fd: None):
            spend.Ledger().create()
            play.seal("trial", run_dir / "program", api)

        rest_flag = False
        real_beside = surroundings.beside

        @contextlib.contextmanager
        def fake_client(command, environment, folder, tools, prompt, keep, clk=clock):
            (folder / "prompt.txt").write_text(prompt, encoding="utf-8", newline="\n")
            sess = _FakeClientSession(client_state, tools, prompt, clock, probe, lambda: None)
            yield serve.Talk(tools, sess.inbox, sess.messages, sess.answers, keep, clock)

        # Sitting 1: pause after 1 decision (world is sealed!).
        # Sitting 2: die inside empty_clipboard(False) in task-2's Window.open() (after entry-2 started, so all_starts == 3).
        # Then tamper with world/session/tampered.txt -> Sitting 3 MUST detect tampering since program never launched!
        die_on_task_open = [False]
        died_in_open = [False]
        real_empty_clip = api.empty_clipboard

        def hooked_clip(own: bool) -> bool:
            if die_on_task_open[0] and not own and api.all_starts >= 3:
                die_on_task_open[0] = False
                died_in_open[0] = True
                probe.dead = True
                raise Died("died in Window.open before api.start")
            return real_empty_clip(own)

        api.empty_clipboard = hooked_clip
        with mock.patch.object(spend, "LEDGER", spend_ledger), \
                mock.patch.object(driver, "TALK", 1), mock.patch.object(driver, "NEAR", 0), \
                mock.patch.object(serve, "client", fake_client), mock.patch.object(serve, "time", clock), \
                mock.patch.object(spend, "time", clock), mock.patch.object(record, "time", clock), \
                mock.patch.object(window, "time", clock), mock.patch.object(window.threading, "Thread", _InlineThread), \
                mock.patch.object(private_record, "Line", StraightLine), \
                mock.patch.object(private_record.time, "perf_counter_ns", clock.perf_counter_ns), \
                mock.patch.object(surroundings, "private", lambda p, m=None: [PRIVATE_SECRET]), \
                mock.patch.object(surroundings, "beside", lambda f: [o for o in real_beside(f) if str(run_dir) in o]), \
                mock.patch.object(os, "fsync", lambda fd: None):
            r1 = play.play(unit_path, rest=lambda: rest_flag, api=api, clock=clock)
            assert r1["class"] == "paused", r1
            die_on_task_open[0] = True
            try:
                play.play(unit_path, rest=lambda: False, api=api, clock=clock)
            except Died:
                probe.dead = False
                api.kill_on_driver_death()
            if not died_in_open[0]:
                res.failures.append("fault_not_fired: death before launch did not trigger")
                return res
            (world / "session" / "tampered.txt").write_text("tampered during pause\n", encoding="utf-8")
            try:
                r3 = play.play(unit_path, rest=lambda: False, api=api, clock=clock)
                res.final = r3
                res.failures.append(f"check_record: tampering after death before launch was skipped (unit continued to {r3['reason']!r})")
            except driver.Stop as stop:
                res.final = {"class": "not begun", "reason": stop.reason, "note": stop.note, "stops_run": stop.stops_run}
                if stop.reason != "damaged evidence":
                    res.failures.append(f"check_record: expected damaged evidence, got {stop.reason}: {stop.note}")
    finally:
        shutil.rmtree(surroundings.far(run_dir), ignore_errors=True)
        shutil.rmtree(surroundings.far(record_root), ignore_errors=True)
    return res


def _scenario_ctrlc_last_search(baseline_texts: list[dict[str, Any]] | None) -> RunResult:
    """Known #4: Ctrl+C (KeyboardInterrupt) inside the last search of Unit.seal()."""
    res = RunResult(fired_primary=True, fired_secondary=True)
    run_dir = Path(tempfile.mkdtemp(prefix="k2_drill_scen_"))
    try:
        probe = Probe(run_dir)
        clock = DrillClock(probe)
        probe.clock = clock
        world = run_dir / "world"
        program = fakes.Program(world, clock)
        ev = record.Evidence(run_dir / "evidence", world, run_dir / "units" / "u.json")
        view = check.solver_view(next(t for t in check.load_long()["tasks"] if t["id"] == "EJ"))
        view["limits"] = dict(DRILL_LIMITS)
        start_state = {"named": {}, "history": 3, "practice_fixture": None,
                       "ready": {"build": fakes.READY["build"], "session": fakes.READY["session"], "services": ["engine", "journal"]}}

        calls = [0]

        def search_fn():
            calls[0] += 1
            # 1: began, 2: open, 3: begin look, 4: finish look, 5: seal() last search!
            if not program.running and calls[0] >= 4:
                raise KeyboardInterrupt("Ctrl+C in last search")
            return []

        unit = driver.Unit("trial/EJ/1", view, "cards", start_state, program, ev, search=search_fn, long=True, clock=clock)
        with mock.patch.object(record.os, "fsync"), mock.patch.object(spend.os, "fsync"), \
                mock.patch.object(spend, "time", clock), mock.patch.object(record, "time", clock):
            def talk():
                unit.begin()
                w = fakes.reply([_finish("done")], 1)
                unit.decide(w)
                unit.serve(w["content"][-1]["id"])
            result = unit.played(talk)
        res.final = result
        rows = record.read(run_dir / "evidence")[0]
        sealed_rows = [r for r in rows if r["kind"] == "sealed"]
        if result["reason"] != "finish" or not sealed_rows:
            res.failures.append(f"check_ended: Ctrl+C in seal()'s search broke unit end (reason={result['reason']!r}, sealed={len(sealed_rows)})")
    finally:
        shutil.rmtree(surroundings.far(run_dir), ignore_errors=True)
    return res


def _scenario_old_unit_260(baseline_texts: list[dict[str, Any]] | None) -> RunResult:
    """Known #5: an old unit whose world has paths longer than 260 characters (including a deep solve/shader)."""
    res = RunResult(fired_primary=True, fired_secondary=True)
    run_dir = Path(tempfile.mkdtemp(prefix="k2_drill_scen_"))
    record_root = Path(tempfile.mkdtemp(prefix="k2_drill_srec_"))
    try:
        tpl = _get_template()
        for name in ("made", "program", "login", "private.txt"):
            src, dst = tpl / name, run_dir / name
            shutil.copytree(src, dst) if src.is_dir() else shutil.copy2(src, dst)
        unit_dir = run_dir / "unit"
        unit_dir.mkdir()
        worlds_dir = run_dir / "worlds"
        worlds_dir.mkdir()
        world = worlds_dir / "world"
        spend_ledger = run_dir / "spend" / "ledger.jsonl"
        config = {
            "unit": "trial/EJ/1", "channel": "subscription", "long": True, "limits": dict(DRILL_LIMITS),
            "start": str(run_dir / "made"), "world": str(world), "program": str(run_dir / "program"),
            "command": ["{program}/game.exe", "--log-file", "{events}/godot.log"], "environment": {"M600_CHROME": "1"},
            "safe": True, "ready": {"session": fakes.READY["session"], "services": ["engine", "journal"]},
            "private": str(run_dir / "private.txt"), "client": ["claude.exe"], "login": str(run_dir / "login"),
            "record": {"folder": str(record_root)},
        }
        unit_path = unit_dir / "unit.json"
        unit_path.write_text(json.dumps(config), encoding="utf-8")
        probe = Probe(run_dir)
        clock = DrillClock(probe)
        probe.clock = clock
        api = DrillApi(probe, clock, write_deep_shader=True)
        client_state = DrillClientState(unit_dir / "evidence", turns=[
            {"step": 1, "calls": [_act(_press("U"))]},
            {"step": 2, "calls": [_finish("done with deep paths")]},
        ])
        with probe.harness(), mock.patch.object(spend, "LEDGER", spend_ledger), \
                mock.patch.object(spend, "time", clock), mock.patch.object(os, "fsync", lambda fd: None):
            spend.Ledger().create()
            play.seal("trial", run_dir / "program", api)

        real_beside = surroundings.beside

        @contextlib.contextmanager
        def fake_client(command, environment, folder, tools, prompt, keep, clk=clock):
            (folder / "prompt.txt").write_text(prompt, encoding="utf-8", newline="\n")
            sess = _FakeClientSession(client_state, tools, prompt, clock, probe, lambda: None)
            yield serve.Talk(tools, sess.inbox, sess.messages, sess.answers, keep, clock)

        deep_rel = f"solves/{'d' * 110}/{'e' * 110}"
        created_deep = [False]
        real_close = api.ask_to_close

        def hooked_close(handle: int) -> None:
            if api._is_task_world and not created_deep[0] and api.world is not None:
                created_deep[0] = True
                deep_dir = surroundings.far(api.world / deep_rel)
                deep_dir.mkdir(parents=True, exist_ok=True)
                (deep_dir / "journal").write_bytes(
                    fakes.frame(record="command_session", identity=fakes.FULL, session="deep", start="0" * 64)
                )
            real_close(handle)

        api.ask_to_close = hooked_close

        with mock.patch.object(spend, "LEDGER", spend_ledger), \
                mock.patch.object(driver, "TALK", 1), mock.patch.object(driver, "NEAR", 0), \
                mock.patch.object(serve, "client", fake_client), mock.patch.object(serve, "time", clock), \
                mock.patch.object(spend, "time", clock), mock.patch.object(record, "time", clock), \
                mock.patch.object(window, "time", clock), mock.patch.object(window.threading, "Thread", _InlineThread), \
                mock.patch.object(private_record, "Line", StraightLine), \
                mock.patch.object(private_record.time, "perf_counter_ns", clock.perf_counter_ns), \
                mock.patch.object(surroundings, "private", lambda p, m=None: [PRIVATE_SECRET]), \
                mock.patch.object(surroundings, "beside", lambda f: [o for o in real_beside(f) if str(run_dir) in o]), \
                mock.patch.object(os, "fsync", lambda fd: None):
            r1 = play.play(unit_path, rest=lambda: False, api=api, clock=clock)
            r2 = play.play(unit_path, rest=lambda: False, api=api, clock=clock)
        res.final = r2
        if r2["reason"] != "finish" or r2.get("record") != "kept":
            res.failures.append(f"check_record: old unit with >260 char paths failed (reason={r2.get('reason')!r}, record={r2.get('record')!r})")
        ends_path = unit_dir / "evidence" / "ends-1.json"
        if ends_path.exists():
            ends_data = json.loads(ends_path.read_bytes())
            sessions = {s.get("session") for s in ends_data.get("solves", [])}
            if "deep" not in sessions:
                res.failures.append(f"check_record: private_record.journals() silently missed >260-char solve (found sessions={sorted(sessions)})")
    finally:
        shutil.rmtree(surroundings.far(run_dir), ignore_errors=True)
        shutil.rmtree(surroundings.far(record_root), ignore_errors=True)
    return res


SCENARIOS = (
    "rejected_120s",
    "signal_silent_result",
    "death_opening_launch",
    "ctrlc_last_search",
    "old_unit_260",
)


# ---- discovery, pairs, CI subset, and runner ---------------------------------------------------------------------------

def discover() -> tuple[list[Place], list[Place], list[dict[str, Any]], RunResult]:
    """Run the clean unit once to discover all dynamic external calls, deduplicated distinct places, and baseline texts."""
    cleanup_snapshots()
    base = _run_unit(capture_snapshots=True)
    if base.failures:
        raise RuntimeError(f"clean baseline failed: {base.failures}")
    if (base.final or {}).get("reason") != "finish":
        raise RuntimeError(f"clean baseline did not finish: {base.final}")
    distinct: list[Place] = []
    seen_sites: set[str] = set()
    for p in base.places:
        if p.site not in seen_sites:
            seen_sites.add(p.site)
            distinct.append(Place(number=p.number, kind=p.kind, op=p.op, detail=p.detail,
                                  sitting=p.sitting, site=p.site, distinct_id=len(distinct) + 1))
    return base.places, distinct, base.baseline_texts, base


def _discover_recovery_places(p1: int, f1: str, baseline_texts: list[dict[str, Any]]) -> list[Place]:
    """Find the places that occur during the taking-up-again sitting after fault (p1, f1)."""
    rec_places: list[Place] = []

    def capture_recovery(ctx: dict[str, Any]) -> None:
        probe: Probe = ctx["probe"]
        real_enter = probe.enter

        def rec_enter(kind: str, op: str, detail: str = "", *, path_key: str | None = None):
            if probe.recovery_mode and not probe.in_harness:
                rec_places.append(Place(number=probe.recovery_counter + 1, kind=kind, op=op, detail=detail, sitting=probe.sitting))
            return real_enter(kind, op, detail, path_key=path_key)

        probe.enter = rec_enter

    _run_unit(primary=FaultSpec(p1, f1), secondary=FaultSpec(10**9, "die_before"),
              baseline_texts=baseline_texts, custom_hook=capture_recovery)
    return rec_places


def build_pairs(places: list[Place], baseline_texts: list[dict[str, Any]], count: int = PAIR_COUNT, seed: int = PAIR_SEED) -> list[tuple[int, str, int, str]]:
    """Choose `count` deterministic fault pairs where the second fault falls into the taking-up-again of the first."""
    rng = random.Random(seed)
    # Primary faults that reliably trigger a pause/death followed by taking up again with play.py.
    # Include Sitting 1, 2, and 3 recoverable places; prefer Sitting 2/3 anchors so snapshots keep the drill fast
    # while still covering Sitting-1 crash recovery too.
    by_sitting: dict[int, list[tuple[int, str]]] = {1: [], 2: [], 3: []}
    for p in places:
        for f in faults_for(p):
            if f in ("die_before", "die_after"):
                by_sitting[p.sitting].append((p.number, f))
            elif f == "silence" and p.kind in ("client_send", "client_reply"):
                by_sitting[p.sitting].append((p.number, f))
            elif f == "truncated" and p.kind == "client_reply":
                by_sitting[p.sitting].append((p.number, f))
            elif f == "signal" and p.kind == "client_reply":
                by_sitting[p.sitting].append((p.number, f))

    anchor_pool: list[tuple[int, str]] = []
    for s, want in ((1, 3), (2, 5), (3, 7)):
        pool = by_sitting.get(s, [])
        if pool:
            anchor_pool.extend(rng.sample(pool, min(want, len(pool))))

    anchor_rec: list[tuple[int, str, list[Place]]] = []
    for p1, f1 in anchor_pool:
        rec = _discover_recovery_places(p1, f1, baseline_texts)
        if rec:
            anchor_rec.append((p1, f1, rec))

    pairs: list[tuple[int, str, int, str]] = []
    seen: set[tuple[int, str, int, str]] = set()
    guard = 0
    while len(pairs) < count and guard < count * 50:
        guard += 1
        p1, f1, rec = rng.choice(anchor_rec)
        p2_obj = rng.choice(rec)
        f2_choices = faults_for(p2_obj)
        if not f2_choices:
            continue
        f2 = rng.choice(f2_choices)
        pair = (p1, f1, p2_obj.number, f2)
        if pair not in seen:
            seen.add(pair)
            pairs.append(pair)
    return pairs


def ci_selection(all_places: list[Place], distinct_places: list[Place] | None = None) -> list[tuple[int, str]]:
    """Fixed deterministic choice holding every kind of place and every kind of fault at least once (<60s CI).
    Prefers Sitting-3 places so each case starts from the Sitting-2 on-disk snapshot for speed while still
    exercising the real driver, real record, and real folder."""
    preferred_fault = {
        "file_write": "disk_busy",
        "file_rename": "disk_full",
        "file_sync": "die_after",
        "client_send": "silence",
        "client_reply": "truncated",
        "window_send": "die_before",
        "window_draw": "silence",
        "program_start": "os_error",
        "program_look": "signal",
        "program_close": "silence",
        "clock": "die_before",
    }
    # Prefer Sitting 3 (fastest via Sitting-2 snapshot), then Sitting 2, then Sitting 1.
    ordered = sorted(all_places, key=lambda p: (-p.sitting, p.number))
    selected: list[tuple[int, str]] = []
    seen: set[tuple[int, str]] = set()
    for kind in ALL_PLACE_KINDS:
        fault = preferred_fault[kind]
        cand = next((p for p in ordered if p.kind == kind and fault in faults_for(p)), None)
        if cand is None:
            cand = next((p for p in ordered if p.kind == kind and faults_for(p)), None)
            if cand is not None:
                fault = faults_for(cand)[0]
        if cand is not None and (cand.number, fault) not in seen:
            seen.add((cand.number, fault))
            selected.append((cand.number, fault))
    covered_faults = {f for _, f in selected}
    for fault in ALL_FAULT_KINDS:
        if fault not in covered_faults:
            cand = next((p for p in ordered if fault in faults_for(p) and (p.number, fault) not in seen), None)
            if cand is not None:
                seen.add((cand.number, fault))
                selected.append((cand.number, fault))
                covered_faults.add(fault)
    return selected


def run_single(place_num: int, fault: str, baseline_texts: list[dict[str, Any]]) -> RunResult:
    return _run_unit(primary=FaultSpec(place_num, fault), baseline_texts=baseline_texts)


def run_pair(p1: int, f1: str, p2: int, f2: str, baseline_texts: list[dict[str, Any]]) -> RunResult:
    return _run_unit(primary=FaultSpec(p1, f1), secondary=FaultSpec(p2, f2), baseline_texts=baseline_texts)


def _format_failure(label: str, fault: str, msg: str, cmd: str) -> str:
    return f"{label} | {fault} | {msg} | {cmd}"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Fault drill for K2's long-unit driver.")
    parser.add_argument("--list", action="store_true", help="list all discovered places and counts by kind")
    parser.add_argument("--case", metavar="PLACE:FAULT", help="run one single-fault case")
    parser.add_argument("--pair", metavar="P1:F1+P2:F2", help="run one fault pair")
    parser.add_argument("--scenario", choices=SCENARIOS, help="run one targeted scenario")
    parser.add_argument("--no-pairs", action="store_true", help="skip the 300 pairs")
    parser.add_argument("--only-pairs", action="store_true", help="run only the 300 pairs")
    parser.add_argument("--all-calls", action="store_true", help="drill every raw dynamic call instead of deduplicated distinct places")
    parser.add_argument("--shard", metavar="K/N", help="run shard K of N (1-indexed) of cases")
    args = parser.parse_args(argv)

    t0 = _REAL_MONOTONIC()
    try:
        all_places, distinct_places, baseline_texts, base = discover()
        places = all_places if args.all_calls else distinct_places
        if args.list:
            raw_counts = {k: sum(p.kind == k for p in all_places) for k in ALL_PLACE_KINDS}
            dist_counts = {k: sum(p.kind == k for p in distinct_places) for k in ALL_PLACE_KINDS}
            single_cases = sum(len(faults_for(p)) for p in distinct_places)
            print(f"Discovered {len(all_places)} raw calls -> {len(distinct_places)} distinct places ({single_cases} single-fault cases) in {_REAL_MONOTONIC() - t0:.2f}s:")
            for k in ALL_PLACE_KINDS:
                print(f"  {k:<15} distinct={dist_counts[k]:<4} raw={raw_counts[k]}")
            return 0

        if args.case:
            p_str, f = args.case.split(":", 1)
            r = run_single(int(p_str), f, baseline_texts)
            for msg in r.failures:
                print(_format_failure(f"place {p_str}", f, msg, f"python -B tests/k2_drill.py --case {p_str}:{f}"))
            print(f"case {p_str}:{f}: {'PASS' if not r.failures else 'FAIL'} ({_REAL_MONOTONIC() - t0:.2f}s)")
            return 1 if r.failures else 0

        if args.pair:
            a, b = args.pair.split("+", 1)
            p1, f1 = a.split(":", 1)
            p2, f2 = b.split(":", 1)
            r = run_pair(int(p1), f1, int(p2), f2, baseline_texts)
            for msg in r.failures:
                print(_format_failure(f"pair {p1}+{p2}", f"{f1}+{f2}", msg, f"python -B tests/k2_drill.py --pair {args.pair}"))
            print(f"pair {args.pair}: {'PASS' if not r.failures else 'FAIL'} ({_REAL_MONOTONIC() - t0:.2f}s)")
            return 1 if r.failures else 0

        if args.scenario:
            r = run_scenario(args.scenario, baseline_texts)
            for msg in r.failures:
                print(_format_failure(f"scenario {args.scenario}", args.scenario, msg, f"python -B tests/k2_drill.py --scenario {args.scenario}"))
            print(f"scenario {args.scenario}: {'PASS' if not r.failures else 'FAIL'} ({_REAL_MONOTONIC() - t0:.2f}s)")
            return 1 if r.failures else 0

        total_cases = 0
        total_failures = 0
        shard_k, shard_n = (1, 1)
        if args.shard:
            sk, sn = args.shard.split("/", 1)
            shard_k, shard_n = int(sk), int(sn)

        work_items: list[tuple[str, Any]] = []
        if not args.only_pairs:
            for p in places:
                for f in faults_for(p):
                    work_items.append(("single", (p, f)))
            for sc in SCENARIOS:
                work_items.append(("scenario", sc))

        if not args.no_pairs:
            # Build 300 pairs from the Sitting-1/Sitting-2 places so the second fault falls into the taking up again.
            pairs = build_pairs(all_places, baseline_texts, PAIR_COUNT, PAIR_SEED)
            for pair in pairs:
                work_items.append(("pair", pair))

        selected_items = [item for idx, item in enumerate(work_items) if idx % shard_n == shard_k - 1]
        for kind, payload in selected_items:
            total_cases += 1
            if kind == "single":
                p, f = payload
                r = run_single(p.number, f, baseline_texts)
                if r.failures:
                    total_failures += 1
                    print(_format_failure(
                        f"place {p.number} ({p.kind}:{p.op} {p.detail})", f, r.failures[0],
                        f"python -B tests/k2_drill.py --case {p.number}:{f}",
                    ), flush=True)
            elif kind == "scenario":
                sc = payload
                r = run_scenario(sc, baseline_texts)
                if r.failures:
                    total_failures += 1
                    print(_format_failure(
                        f"scenario {sc}", sc, r.failures[0],
                        f"python -B tests/k2_drill.py --scenario {sc}",
                    ), flush=True)
            else:
                p1, f1, p2, f2 = payload
                r = run_pair(p1, f1, p2, f2, baseline_texts)
                if r.failures:
                    total_failures += 1
                    print(_format_failure(
                        f"pair {p1}+{p2}", f"{f1}+{f2}", r.failures[0],
                        f"python -B tests/k2_drill.py --pair {p1}:{f1}+{p2}:{f2}",
                    ), flush=True)

        elapsed = _REAL_MONOTONIC() - t0
        counts = {k: sum(p.kind == k for p in places) for k in ALL_PLACE_KINDS}
        raw_counts = {k: sum(p.kind == k for p in all_places) for k in ALL_PLACE_KINDS}
        print(f"Summary: {len(places)} distinct places ({len(all_places)} raw calls), {total_cases} cases, {total_failures} failed, {elapsed:.2f}s")
        print(f"Distinct by kind: {counts}")
        print(f"Raw by kind: {raw_counts}")
        return 1 if total_failures else 0
    finally:
        cleanup_template()


if __name__ == "__main__":
    sys.exit(main())
