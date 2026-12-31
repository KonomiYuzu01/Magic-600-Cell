"""The program's window on Windows, by the window contract of driver.py: it starts the program, takes pictures of the inside of its
window, sends keys and pointer as a person's keyboard and mouse do, and lets go of all of them.

Nothing is ever taken from the screen. A picture is what the window itself draws, so whatever lies over it or behind it is in no
picture, and without such a picture there is none. If something moved on the way to rest, a row of small pictures of it stands
under the picture. Before each single event the window has to be in front; before each one of the pointer it has to have its size
too, and its exact place has to belong to it. So no event is meant for another program. `went` answers every event that Windows
took, and names one of which nobody knows. The program runs in a job of its own, which ends with the driver in whatever way that
ends.

`Api` holds every call of Windows; the tests put a fake in its place, and so they open no window and send nothing. Standard
library only.
"""
from __future__ import annotations

import contextlib
import ctypes
import json
import os
import re
import struct
import subprocess
import sys
import threading
import time
import zlib
from concurrent.futures import Future
from pathlib import Path
from typing import Callable

sys.path.insert(0, str(Path(__file__).resolve().parent))

import spend  # noqa: E402
from driver import DONE, NOTHING, PART, SIZE, Exited, Stop  # noqa: E402

# Seconds: until the program is ready, until it has closed by itself, for one step of ending it, the longest and the shortest look
# at a window, without a change until it is at rest, from one look to the next, from one event to the next, and between characters.
OPEN, CLOSE, STEP, REST, FIRST, STILL, NEXT, GAP, LETTER = 120, 60, 10, 3, 0.4, 0.2, 0.1, 0.02, 0.002
DRAG = 10  # the moves of one drag
ROW = 4  # the small pictures in a row, and how much smaller each is
US = 0x0409
# The scan codes of a US keyboard, as runs of keys from a first code; 0xE0.. are the extended ones.
RUNS = ((0x01, "Escape 1 2 3 4 5 6 7 8 9 0 Minus Equal Backspace Tab Q W E R T Y U I O P BracketLeft BracketRight Enter Ctrl "
               "A S D F G H J K L Semicolon Apostrophe QuoteLeft Shift Backslash Z X C V B N M Comma Period Slash"),
        (0x38, "Alt Space"), (0x3B, "F1 F2 F3 F4 F5 F6 F7 F8 F9 F10"), (0x57, "F11 F12"), (0xE047, "Home Up PageUp"),
        (0xE04B, "Left"), (0xE04D, "Right"), (0xE04F, "End Down PageDown Insert Delete"))
SCAN = {name: first + number for first, names in RUNS for number, name in enumerate(names.split())}
# What each key with a character gives by itself on a US keyboard.
SIGNS = {name: name for name in SCAN if len(name) == 1} | {
    "Minus": "-", "Equal": "=", "BracketLeft": "[", "BracketRight": "]", "Semicolon": ";", "Apostrophe": "'", "QuoteLeft": "`",
    "Backslash": "\\", "Comma": ",", "Period": ".", "Slash": "/"}
BUTTONS = {"left": (0x0002, 0x0004, 1), "right": (0x0008, 0x0010, 2)}  # the flags for down and up, and the virtual key
POINTER = ("move", "button", "wheel")
CLASS = "Engine"  # of every window that Godot opens: a tooltip of Windows on the title bar is none
CARD = re.compile(r"Using Device #\d+: .*? - (.+?)\s*$", re.M)  # how the program's own log names the card that it draws with


def events(action: dict) -> list[tuple]:
    """An action as the single events of a keyboard and a mouse; places are those of the picture."""
    do = action["do"]
    if do in ("hold", "release"):
        return [("key", action["key"], do == "hold")]
    if do == "press":
        keys = [*action["with"], action["key"]]
        return [("key", key, True) for key in keys] + [("key", key, False) for key in reversed(keys)]
    if do == "type":
        units = struct.iter_unpack("<H", action["text"].encode("utf-16-le"))
        return [("letter", unit, down) for unit, in units for down in (True, False)]
    x, y = action["x"], action["y"]
    if do == "click":
        return [("move", x, y), ("button", action["button"], True), ("button", action["button"], False)]
    if do == "scroll":
        return [("move", x, y)] + [("wheel", -1 if action["by"] > 0 else 1)] * abs(action["by"])
    if do == "drag":
        way = [("move", x + (action["to_x"] - x) * step // DRAG, y + (action["to_y"] - y) * step // DRAG) for step in range(1, DRAG + 1)]
        return [("move", x, y), ("button", "left", True), *way, ("button", "left", False)]
    return [("move", x, y)]


def packed(event: tuple, desktop: tuple[int, int, int, int]) -> bytes:
    """An event as the INPUT structure of 64-bit Windows; a move goes to a point of the screen, on the desktop of all screens."""
    kind = event[0]
    if kind in ("key", "letter"):
        code = event[1] if kind == "letter" else SCAN[event[1]]
        flags = (4 if kind == "letter" else 8 | (code > 0xFF)) | (0 if event[2] else 2)
        return struct.pack("<I4xHHII4xQ8x", 1, 0, code if kind == "letter" else code & 0xFF, flags, 0, 0)
    dx = dy = data = 0
    if kind == "move":
        left, top, width, height = desktop
        # Windows rounds down, so this rounds up.
        dx, dy = (-((first - at) * 65536 // size) for at, first, size in ((event[1], left, width), (event[2], top, height)))
        flags = 0xC001
    elif kind == "wheel":
        flags, data = 0x0800, 120 * event[1] & 0xFFFFFFFF
    else:
        flags = BUTTONS[event[1]][not event[2]]
    return struct.pack("<I4xiiIII4xQ", 0, dx, dy, data, flags, 0, 0)


def png(pixels: bytes, width: int, height: int) -> bytes:
    """Rows of BGRX as an 8-bit RGB PNG with no other chunks than spend.py has a price for."""
    rgb = bytearray(width * height * 3)
    rgb[0::3], rgb[1::3], rgb[2::3] = pixels[2::4], pixels[1::4], pixels[0::4]
    rows = b"".join(b"\0" + rgb[at:at + 3 * width] for at in range(0, len(rgb), 3 * width))
    chunks = ((b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)), (b"IDAT", zlib.compress(rows, 6)), (b"IEND", b""))
    return b"\x89PNG\r\n\x1a\n" + b"".join(
        struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data)) for kind, data in chunks)


def side_by_side(frames: list[bytes]) -> bytes:
    """Up to ROW pictures in one row of pixels, each of every fourth pixel of every fourth line; black where there is none."""
    width, height = SIZE
    views = [memoryview(frame).cast("I") for frame in frames]
    rest = bytes(width * (ROW - len(frames)))  # a pixel has as many bytes as a row has pictures
    return b"".join(part for line in range(0, width * height, ROW * width)
                    for part in (*(view[line:line + width:ROW].tobytes() for view in views), rest))


class Window:
    """`program` answers for each start the command, the whole environment, the folder, and the file in which the program says that
    it is ready.

    A practice copy is a second process of the program in the same job, with a window of the same size and a folder `practice-<n>` of its own
    beside that file. `handle` is the window of the last picture, and `home` the unit's own. Input goes only into the window of the last
    picture: one that came up since then is shown first. A preview that came up since then is too: `seen` is how many that picture had."""

    def __init__(self, program: Callable[[], tuple[list[str], dict, Path, Path]], api=None, clock=time) -> None:
        self.program, self.api, self.clock = program, api or Api(), clock
        self.process, self.handle, self.home, self.down, self.sent = None, None, None, [], []
        self.clicked: list[list] = []  # what the driver did to bring the window to the front, until a look has said it
        self.counted = Path()  # where the program counts its previews
        self.touched, self.shown = 0.0, None  # when the last event went in, and the last picture's pixels
        self.seen = 0
        self.record = None  # the attempt's private record (private_record.py), which hears of each start and each end

    def alive(self) -> None:
        code = self.process.poll()
        if code is not None:
            raise Exited(code)

    def until(self, seconds: float, done: Callable[[], object]) -> object:
        """What `done` answers as soon as that is anything, or at the end."""
        end = self.clock.monotonic() + seconds
        while not (found := done()) and self.clock.monotonic() < end:
            self.clock.sleep(NEXT)
        return found

    _opening_hook = True

    def open(self, before_start: Callable[[], None] | None = None) -> dict:
        if self.process is not None:
            self.close()
        command, environment, folder, ready = self.program()
        self.clean()
        line = self.record and self.record.launch()
        if self.record and not line:
            raise Stop("incomplete evidence", "the private record did not take the start of the program")
        try:
            if before_start is not None:
                before_start()
            self.process = self.api.start(command, environment | line.environment, folder, line.given) if line else \
                self.api.start(command, environment, folder)
        finally:
            if line:
                line.close()  # the program has it now, and nobody else
        self.counted = ready.with_name("previews")

        def there() -> tuple | None:
            self.alive()
            found = self.api.windows()
            try:
                return (found[0], json.loads(ready.read_text(encoding="utf-8"))) if len(found) == 1 else None
            except (OSError, ValueError):
                return None
        found = self.until(OPEN, there)
        if not found:
            raise Stop("no answer from the program", "it did not get ready with one window")
        self.handle = self.home = found[0]
        if self.api.keyboard(self.handle) != US:
            raise Stop("wrong keyboard", "the keyboard is no US one, or the mouse buttons are swapped")
        self.come_forward(self.handle)
        if not self.until(STEP, lambda: self.api.front() == self.handle):
            raise Stop("lost focus", "the window does not come to the front")
        self.touched, self.shown, self.seen, self.held = self.clock.monotonic(), None, 0, 0.0
        return found[1]

    def facts(self) -> dict:
        """What this start shows of itself besides `ready.json`: the graphics card that its log names, and the screen that its window is on."""
        def named() -> re.Match | None:
            with contextlib.suppress(OSError):
                return CARD.search(self.counted.with_name("godot.log").read_text(encoding="utf-8", errors="replace"))
            return None
        card, screen = self.until(STEP, named), self.api.screen(self.home)
        return {"card": card and card[1], "screen": {name: value for name, value in screen.items() if name != "card"}}

    def previews(self) -> int:
        """How many previews the program and its practice copies have put up since this start: the whole lines of their files. Nobody looks
        at what stands in them."""
        try:
            return sum(spend.data(path).count(b"\n") for path in (self.counted, *self.counted.parent.glob("practice-*/previews")))
        except OSError:
            raise Stop("incomplete evidence", "the program does not say when it puts up a preview") from None

    def clean(self, own: bool = False) -> None:
        """Nothing is on the clipboard but what the program itself put there: a paste would show it."""
        if not self.until(STEP, lambda: self.api.empty_clipboard(own)):
            raise Stop("private text in reach", "the clipboard cannot be emptied")

    # -- pictures --

    def come_forward(self, window: int) -> None:
        """The driver's own pointer and click are none of the solver's actions. The next look says them, with their times."""
        self.clicked += self.api.bring_to_front(window)

    def follow(self) -> None:
        """The next picture is that of the program's window in front: the unit's own or a practice copy's. When a copy has closed, the unit's
        own comes to the front again, as a person would click on it."""
        own, front = self.api.windows(), self.api.front()
        if front in own:
            if front not in (self.home, self.handle):
                self.copied(front)
            self.handle = front
        elif self.handle not in own and self.home in own:
            self.handle = self.home
            self.come_forward(self.home)
            self.until(STEP, lambda: self.api.front() == self.home)

    def copied(self, window: int) -> None:
        """Waits until the practice copy takes input, as `open` does for the program. It has to count its previews too."""
        folder = max(self.counted.parent.glob("practice-*"), key=lambda one: int(one.name[9:]), default=None)

        def there() -> bool:
            self.alive()
            return folder is not None and (folder / "ready.json").exists() or not self.api.exists(window)
        if not self.until(OPEN, there):
            raise Stop("no answer from the program", "its practice copy did not get ready")
        if self.api.exists(window) and not (folder / "previews").exists():
            raise Stop("incomplete evidence", "the practice copy does not say when it puts up a preview")

    def shot(self, deadline: float) -> bytes:
        """The picture of the window in front. A practice copy that is closing answers no more and still stands for a moment: that is no fault,
        and the picture is then that of the unit's own window. A copy that stays and does not answer is one."""
        self.alive()
        if self.clock.monotonic() >= deadline:
            raise Stop("no answer from the program", "its window does not stay responsive")
        self.follow()
        if self.handle != self.home:
            copy = self.handle
            try:
                return self.taken(deadline)
            except Stop:
                if not self.until(CLOSE, lambda: self.alive() or not self.api.exists(copy)):
                    raise
            self.follow()
        if self.api.exists(self.handle) and not self.api.answers(self.handle):
            # A solve with a long history is played through when somebody goes back to it, and the window answers nobody until that is done.
            # So it has the time that an opening has, and only then it hangs. The picture says how long that took (`answer`).
            self.until(min(OPEN, deadline - self.clock.monotonic()),
                       lambda: self.process.poll() is not None or not self.api.exists(self.handle) or self.api.answers(self.handle))
            self.held = self.clock.monotonic()
            self.alive()
        if not self.api.exists(self.handle):  # it closed its window, and has to end by itself now
            self.until(CLOSE, lambda: self.process.poll() is not None)
            self.alive()
            raise Stop("no answer from the program", "it closed its window and still runs")
        return self.taken(deadline)

    def taken(self, deadline: float) -> bytes:
        if not self.api.answers(self.handle):
            raise Stop("no answer from the program", "its window does not answer")
        if self.api.size(self.handle) != SIZE:
            raise Stop("wrong size", "the window has another size")
        # PrintWindow is synchronous even if the window hung just after
        # answering. Keep all its GDI resources on the drawing thread.
        result, handle = Future(), self.handle

        def draw() -> None:
            try:
                before = self.clock.perf_counter_ns()
                pixels = self.api.draw(handle, *SIZE)
                result.set_result((pixels, [before, self.clock.perf_counter_ns()]))
            except BaseException as error:
                result.set_exception(error)
        remaining = deadline - self.clock.monotonic()
        if remaining <= 0:
            raise Stop("no answer from the program", "its window does not stay responsive")
        threading.Thread(target=draw, daemon=True).start()
        try:
            pixels, self.capture = result.result(timeout=remaining)
        except TimeoutError:
            self.alive()
            raise Stop("no answer from the program", "its window did not draw in time") from None
        if pixels is None:
            self.alive()
            raise Stop("no answer from the program", "its window does not draw itself")
        return pixels

    def see(self) -> tuple[bytes, dict]:
        """The window at rest, with the row under it, and in seconds after the last input: when the window first looked different
        from the picture before (`answer`), and the moment of each small picture (`row`). `previews` counts those that had come up one
        look before the last, so that the large picture had the time to show them. A new one is a change too. `capture` is when the last of the
        looks was taken, from and to: it shows what the large picture shows. `copy` stands there only if the window is a practice copy's, and `front` only if
        the driver clicked on a title bar since the last look, because Windows did not give the window the front: each event, with its time."""
        began = changed = self.clock.monotonic()
        before = count = self.previews()
        deadline = began + OPEN + REST  # one opening allowance for the whole look, including repeated hangs
        first = self.shot(deadline)
        steps = [(self.clock.monotonic(), first)]  # each look that differs from the one before, and when it was there
        while (now := self.clock.monotonic()) < (start := max(began, self.held)) + REST and now < max(start + FIRST, changed + STILL):
            self.clock.sleep(NEXT)
            before, count, pixels = count, self.previews(), self.shot(deadline)
            if pixels != steps[-1][1] or count != before:
                changed = self.clock.monotonic()
            if pixels != steps[-1][1]:
                steps.append((changed, pixels))
        last = steps[-1][1]
        if last == last[:4] * (len(last) // 4):
            raise Stop("no answer from the program", "its window is empty")
        fresh = [step for step in steps if step[1] != self.shown] if self.shown else []
        way = [step for step in fresh if step[1] != last]
        if len(way) > ROW:
            way = [way[number * (len(way) - 1) // (ROW - 1)] for number in range(ROW)]
        self.shown, self.seen, (width, height) = last, before, SIZE
        if way:
            last, height = last + side_by_side([pixels for _, pixels in way]), height + height // ROW
        times = [round(at - self.touched, 3) for at, _ in [*fresh[:1], *way]]
        clicked, self.clicked = self.clicked, []
        return png(last, width, height), {"answer": times[0] if times else None, "row": times[1:], "previews": before, "capture": self.capture} | (
            {} if self.handle == self.home else {"copy": True}) | ({"front": clicked} if clicked else {})

    # -- input --

    def put(self, event: tuple) -> bool:
        """Hands one event to Windows. While nobody knows whether it went in, its time is None, and its key may be down."""
        self.sent.append([*event, None])
        down = event[0] in ("key", "button") and event[2]
        if down:
            self.down.append(event[1])
        taken = self.api.send(event)
        if taken:
            self.sent[-1][-1], self.touched = round(time.time(), 3), self.clock.monotonic()
        else:
            self.sent.pop()
        if event[0] in ("key", "button") and taken != down and event[1] in self.down:
            self.down.remove(event[1])
        return taken

    def went(self) -> list[list]:
        """The events that went in since the last time that somebody asked, each with its time."""
        sent, self.sent = self.sent, []
        return sent

    def do(self, action: dict, until: float) -> str:
        """Does an action as far as it goes until the moment `until` of the clock. Nothing of it is done if a preview has come up since the
        last picture. That is looked at last of all, after everything that may wait, and never again once the first event is in."""
        self.alive()
        self.clean(True)
        for number, event in enumerate(events(action)):
            before = PART if number else NOTHING
            if self.clock.monotonic() >= until:
                return before
            if (front := self.api.front()) != self.handle:
                # `see` finds out what became of it, or shows the other window of the program first
                if self.process.poll() is not None or not self.api.exists(self.handle) or front in self.api.windows():
                    return before
                raise Stop("lost focus", f"after {number} events of {action['do']}")
            if event[0] == "move":
                target = event[1:]
            if event[0] in POINTER:
                place = self.api.on_screen(self.handle, *target)
                if self.api.size(self.handle) != SIZE or self.api.under(*place) != self.handle \
                        or event[0] != "move" and self.api.pointer() != place:
                    return before
                event = ("move", *place) if event[0] == "move" else event
            if not number and self.previews() != self.seen:
                return NOTHING
            if not self.put(event):
                return before
            self.clock.sleep(LETTER if event[0] == "letter" else GAP)
            if event[0] == "move" and self.api.pointer() != place:
                return PART  # somebody else moves the pointer
        return DONE

    def neutral(self) -> list[str]:
        """Lets go of what this driver holds and of whatever else is down: a driver that was killed may have left it."""
        keys = (*SCAN, *BUTTONS)
        for name in dict.fromkeys([*reversed(self.down), *(name for name in keys if self.api.is_down(name))]):
            self.put(("button" if name in BUTTONS else "key", name, False))
        self.clock.sleep(GAP)
        self.down = [name for name in keys if self.api.is_down(name)]
        return list(self.down)

    def close(self) -> dict:
        """Asks the window to close, as its cross does; the program asks its practice copy itself. What is not gone in its time is ended with
        all that it started."""
        if self.process is None:
            return {"code": None, "ended": False}
        def there() -> bool:
            return self.process.poll() is None or bool(self.api.windows()) or bool(getattr(self.api, "job", None) and self.api.job.processes())
        if self.home and self.process.poll() is None:
            self.api.ask_to_close(self.home)
            self.until(CLOSE, lambda: not there())
        ended = there()
        self.api.end_job()
        self.until(STEP, lambda: self.process.poll() is not None)
        code = self.process.poll()
        if code is None:
            raise Stop("program still runs", f"process {self.process.pid}")
        self.process = self.handle = self.home = None
        if self.record:
            self.record.exit(code)
        return {"code": code, "ended": ended}


# ---- Windows -----------------------------------------------------------------------------------------------------------

class Job:
    """One program that ends with all that it started when the driver ends, in whatever way that happens: the system ends a job when its
    last handle closes, and only the driver has one. Nothing is ever in it but what was started here."""

    def __init__(self) -> None:
        self.process = self.handle = None

    def start(self, command: list[str], **given) -> subprocess.Popen:
        """Starts it as a group of its own, so that a person's Ctrl+C reaches the driver alone."""
        if sys.platform != "win32":
            self.process = subprocess.Popen(command, start_new_session=True, **given)
            return self.process
        handle, number, out = ctypes.c_void_p, ctypes.c_uint, ctypes.c_void_p
        self.system, native = ctypes.WinDLL("kernel32", use_last_error=True), ctypes.WinDLL("ntdll")
        for library, name, result, *arguments in (
                (self.system, "CreateJobObjectW", handle, out, ctypes.c_wchar_p), (self.system, "CloseHandle", number, handle),
                (self.system, "SetInformationJobObject", number, handle, number, out, number),
                (self.system, "QueryInformationJobObject", number, handle, number, out, number, out),
                (self.system, "AssignProcessToJobObject", number, handle, handle),
                (self.system, "TerminateJobObject", number, handle, number), (native, "NtResumeProcess", number, handle)):
            getattr(library, name).restype, getattr(library, name).argtypes = result, arguments
        self.handle = self.system.CreateJobObjectW(None, None)
        limits = bytearray(144)  # JOBOBJECT_EXTENDED_LIMIT_INFORMATION
        struct.pack_into("<I", limits, 16, 0x2000)  # kill on close
        try:
            self.process = subprocess.Popen(command, creationflags=0x204, **given)  # suspended until it is in the job
            process = int(self.process._handle)
            if not self.handle or not self.system.SetInformationJobObject(self.handle, 9, bytes(limits), len(limits)) \
                    or not self.system.AssignProcessToJobObject(self.handle, process) or native.NtResumeProcess(process):
                self.process.kill()
                raise OSError(ctypes.get_last_error(), "the program cannot be put into a job")
        except OSError:
            self.end()
            raise
        return self.process

    def processes(self) -> list[int]:
        """The numbers of all processes that are in the job now."""
        if not self.handle:
            return []
        listed = (ctypes.c_size_t * 1025)()  # JOBOBJECT_BASIC_PROCESS_ID_LIST: two numbers of four bytes, and then the list
        if not self.system.QueryInformationJobObject(self.handle, 3, listed, ctypes.sizeof(listed), None):
            raise OSError(ctypes.get_last_error(), "the job does not name its processes")
        return list(listed[1:1 + (listed[0] >> 32)])

    def end(self) -> None:
        if self.handle:
            self.system.TerminateJobObject(self.handle, 1)
            self.system.CloseHandle(self.handle)
            self.handle = None
            if self.process and self.process.poll() is None:  # should the job not have held it, nobody may wait for it for ever
                with contextlib.suppress(OSError):
                    self.process.kill()
        elif sys.platform != "win32" and self.process and self.process.poll() is None:
            os.killpg(self.process.pid, 9)


class Api:
    """The calls of Windows, each with its types, and nothing that decides."""

    def __init__(self) -> None:
        handle, number, text, out = ctypes.c_void_p, ctypes.c_int, ctypes.c_wchar_p, ctypes.c_void_p
        long = ctypes.c_ssize_t
        types = {
            "user32": {
                "SetThreadDpiAwarenessContext": (handle, handle), "EnumWindows": (number, handle, long),
                "GetWindowThreadProcessId": (number, handle, out), "IsWindow": (number, handle), "IsWindowVisible": (number, handle),
                "GetClientRect": (number, handle, out), "ClientToScreen": (number, handle, out), "GetForegroundWindow": (handle,),
                "SetForegroundWindow": (number, handle),
                "SetWindowPos": (number, handle, handle, number, number, number, number, number), "WindowFromPoint": (handle, ctypes.c_longlong),
                "GetAncestor": (handle, handle, number), "SendInput": (number, number, out, number), "GetCursorPos": (number, out),
                "GetSystemMetrics": (number, number), "GetAsyncKeyState": (ctypes.c_short, number),
                "MapVirtualKeyW": (number, number, number), "MapVirtualKeyExW": (number, number, number, handle), "GetKeyboardLayout": (handle, number),
                "PostMessageW": (number, handle, number, long, long),
                "SendMessageTimeoutW": (long, handle, number, long, long, number, number, out),
                "PrintWindow": (number, handle, handle, number), "GetDC": (handle, handle), "ReleaseDC": (number, handle, handle),
                "OpenClipboard": (number, handle), "EmptyClipboard": (number,), "CloseClipboard": (number,),
                "GetClipboardOwner": (handle,), "CountClipboardFormats": (number,), "GetClassNameW": (number, handle, out, number),
                "MonitorFromWindow": (handle, handle, number), "GetMonitorInfoW": (number, handle, out),
                "EnumDisplaySettingsW": (number, text, ctypes.c_uint, out), "EnumDisplayDevicesW": (number, text, ctypes.c_uint, out, ctypes.c_uint)},
            "shcore": {"GetDpiForMonitor": (long, handle, number, out, out)},
            "gdi32": {
                "CreateCompatibleDC": (handle, handle), "CreateDIBSection": (handle, handle, out, number, out, handle, number),
                "SelectObject": (handle, handle, handle), "DeleteObject": (number, handle), "DeleteDC": (number, handle),
                "GdiFlush": (number,)},
            "dwmapi": {"DwmGetWindowAttribute": (number, handle, number, out, number)}}
        for library, functions in types.items():
            dll = ctypes.WinDLL(library, use_last_error=True)
            for name, (result, *arguments) in functions.items():
                function = getattr(dll, name)
                function.restype, function.argtypes = result, arguments
                setattr(self, name, function)
        self.job = Job()
        self.SetThreadDpiAwarenessContext(-4)  # pixels are pixels, on every screen

    def start(self, command: list[str], environment: dict, folder: Path, given: dict | None = None) -> subprocess.Popen:
        """Starts the program inside a new job. `given` is what it inherits for the private record."""
        self.job = Job()
        return self.job.start(command, env=environment, cwd=folder, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                              stderr=subprocess.DEVNULL, **(given or {}))

    def end_job(self) -> None:
        self.job.end()

    def windows(self) -> list[int]:
        """The visible top windows that the program and all that it started have opened by its own engine."""
        found, own = [], self.job.processes()

        def one(window: int, _: int) -> int:
            hidden = ctypes.c_int()
            self.DwmGetWindowAttribute(window, 14, ctypes.byref(hidden), 4)
            name = ctypes.create_unicode_buffer(16)
            if self.owner(window) in own and self.IsWindowVisible(window) and not hidden.value and self.GetClassNameW(window, name, 16) and name.value == CLASS:
                found.append(window)
            return 1
        self.EnumWindows(ctypes.WINFUNCTYPE(ctypes.c_int, ctypes.c_void_p, ctypes.c_ssize_t)(one), 0)
        return found

    def screen(self, window: int | None = None) -> dict:
        """The screen that this window is on, or the first one: its card, its size in pixels, how often it draws in a second, and its scale."""
        def text(data: bytearray, at: int, size: int) -> str:
            return bytes(data[at:at + 2 * size]).decode("utf-16-le").split("\0")[0]

        def asked(size: int, at: int, form: str, call: Callable) -> bytearray:
            data = bytearray(size)
            struct.pack_into(form, data, at, size)
            if not call((ctypes.c_char * size).from_buffer(data)):
                raise OSError(ctypes.get_last_error(), "Windows does not describe the screen")
            return data
        monitor = self.MonitorFromWindow(window, 1)
        name = text(asked(104, 0, "<I", lambda data: self.GetMonitorInfoW(monitor, data)), 40, 32)
        mode = asked(220, 68, "<H", lambda data: self.EnumDisplaySettingsW(name, 0xFFFFFFFF, data))
        cards = (asked(840, 0, "<I", lambda data, number=number: self.EnumDisplayDevicesW(None, number, data, 0)) for number in range(64))
        card, dpi = next(one for one in cards if text(one, 4, 32) == name), (ctypes.c_uint * 2)()
        self.GetDpiForMonitor(monitor, 0, ctypes.byref(dpi), ctypes.byref(dpi, 4))
        (width, height), hertz = struct.unpack_from("<II", mode, 172), struct.unpack_from("<I", mode, 184)[0]
        return {"card": text(card, 68, 128), "width": width, "height": height, "hertz": hertz, "dpi": dpi[0]}

    def owner(self, window: int | None) -> int:
        pid = ctypes.c_uint()
        self.GetWindowThreadProcessId(window, ctypes.byref(pid))
        return pid.value

    def exists(self, window: int) -> bool:
        return bool(self.IsWindow(window) and self.IsWindowVisible(window))

    def answers(self, window: int) -> bool:
        return bool(self.SendMessageTimeoutW(window, 0, 0, 0, 2, 5000, ctypes.byref(ctypes.c_ssize_t())))

    def size(self, window: int) -> tuple[int, int]:
        box = (ctypes.c_int * 4)()
        self.GetClientRect(window, box)
        return box[2], box[3]

    def front(self) -> int | None:
        return self.GetForegroundWindow()

    def bring_to_front(self, window: int) -> list[list]:
        """Windows gives the front only to a program that had the last key or click. Else the window is laid on top and its title bar is
        clicked, as a person does it; the program gets nothing of a click there. The pointer goes back to where it was. The answer is each
        event that went in, in pixels of the screen, with its time."""
        self.SetForegroundWindow(window)
        if self.front() == window:
            return []
        for place in (-1, -2):  # above all others, and then an ordinary window again: it neither moves nor changes its size
            self.SetWindowPos(window, place, 0, 0, 0, 0, 0x13)
        before, title = self.pointer(), self.on_screen(window, self.size(window)[0] // 2, -12)
        if self.under(*title) != window:
            return []
        return [[*event, round(time.time(), 3)] for event in (("move", *title), ("button", "left", True), ("button", "left", False), ("move", *before))
                if self.send(event)]

    def on_screen(self, window: int, x: int, y: int) -> tuple[int, int]:
        point = (ctypes.c_int * 2)(x, y)
        self.ClientToScreen(window, point)
        return point[0], point[1]

    def pointer(self) -> tuple[int, int]:
        point = (ctypes.c_int * 2)()
        self.GetCursorPos(point)
        return point[0], point[1]

    def under(self, x: int, y: int) -> int | None:
        """The top window that a click at this point of the screen would reach."""
        return self.GetAncestor(self.WindowFromPoint(struct.unpack("<q", struct.pack("<ii", x, y))[0]), 2)

    def send(self, event: tuple) -> bool:
        return self.SendInput(1, packed(event, tuple(map(self.GetSystemMetrics, (76, 77, 78, 79)))), 40) == 1

    def is_down(self, name: str) -> bool:
        key = BUTTONS[name][2] if name in BUTTONS else self.MapVirtualKeyW(SCAN[name], 3)
        return self.GetAsyncKeyState(key) < 0

    def keyboard(self, window: int) -> int:
        """US if each key of the window's keyboard gives what it gives on a US one, else the keyboard's language, or 0; 0 too if left
        and right are swapped on the mouse. Keyboards of other languages have the same keys, as the Chinese ones do; a key that waits for the next
        one, as on US International, is another key. What their input
        method makes of typed letters does not matter here: the driver sends a text as characters."""
        layout = self.GetKeyboardLayout(self.GetWindowThreadProcessId(window, None)) or 0
        if self.GetSystemMetrics(23):
            return 0
        same = all(self.MapVirtualKeyExW(self.MapVirtualKeyExW(SCAN[name], 3, layout), 2, layout) == ord(sign)
                   for name, sign in SIGNS.items())
        return US if same else layout & 0xFFFF if layout & 0xFFFF != US else 0

    def draw(self, window: int, width: int, height: int) -> bytes | None:
        """What the window draws inside its frame, whatever lies over it, as rows of BGRX."""
        screen, bits = self.GetDC(None), ctypes.c_void_p()
        memory = self.CreateCompatibleDC(screen)
        header = struct.pack("<IiiHHIIiiII", 40, width, -height, 1, 32, 0, 0, 0, 0, 0, 0)
        bitmap = self.CreateDIBSection(memory, header, 0, ctypes.byref(bits), None, 0)
        before = self.SelectObject(memory, bitmap)
        try:
            if not bitmap or not self.PrintWindow(window, memory, 3):  # the inside only, with what the graphics card draws
                return None
            self.GdiFlush()
            return ctypes.string_at(bits, 4 * width * height)
        finally:
            self.SelectObject(memory, before)
            self.DeleteObject(bitmap)
            self.DeleteDC(memory)
            self.ReleaseDC(None, screen)

    def ask_to_close(self, window: int) -> None:
        self.PostMessageW(window, 0x10, 0, 0)

    def empty_clipboard(self, own: bool) -> bool:
        """Whether the clipboard is empty now, or, if that may stay, holds what the program put there."""
        owner = self.GetClipboardOwner()
        if not self.CountClipboardFormats() or own and owner and self.owner(owner) in self.job.processes():
            return True
        if self.OpenClipboard(None):
            self.EmptyClipboard()
            self.CloseClipboard()
        return not self.CountClipboardFormats()
