"""The program's window on Windows, by the window contract of driver.py: it starts the program, takes pictures of the inside of its
window, sends keys and pointer as a person's keyboard and mouse do, and lets go of all of them.

Nothing is ever taken from the screen. A picture is what the window itself draws, so whatever lies over it or behind it is in no
picture, and without such a picture there is none. Before each single event the window has to be in front and the place has to
belong to it, so no event is meant for another program. The program runs in a job of its own, which ends with the driver in
whatever way that ends.

`Api` holds every call of Windows; the tests put a fake in its place, and so they open no window and send nothing. Standard
library only.
"""
from __future__ import annotations

import ctypes
import json
import struct
import subprocess
import sys
import time
import zlib
from pathlib import Path
from typing import Callable

sys.path.insert(0, str(Path(__file__).resolve().parent))

from driver import DONE, NOTHING, PART, SIZE, Exited, Stop  # noqa: E402

# Seconds: until the program is ready, until it has closed by itself, for one step of ending it, until a window may be at rest,
# from the last input to the first picture, from one picture to the next, from one event to the next, and between characters.
OPEN, CLOSE, STEP, REST, FIRST, NEXT, GAP, LETTER = 120, 60, 10, 3, 0.4, 0.2, 0.02, 0.002
DRAG = 10  # the moves of one drag
US = 0x0409
# The scan codes of a US keyboard, as runs of keys from a first code; 0xE0.. are the extended ones.
RUNS = ((0x01, "Escape 1 2 3 4 5 6 7 8 9 0 Minus Equal Backspace Tab Q W E R T Y U I O P BracketLeft BracketRight Enter Ctrl "
               "A S D F G H J K L Semicolon Apostrophe QuoteLeft Shift Backslash Z X C V B N M Comma Period Slash"),
        (0x38, "Alt Space"), (0x3B, "F1 F2 F3 F4 F5 F6 F7 F8 F9 F10"), (0x57, "F11 F12"), (0xE047, "Home Up PageUp"),
        (0xE04B, "Left"), (0xE04D, "Right"), (0xE04F, "End Down PageDown Insert Delete"))
SCAN = {name: first + number for first, names in RUNS for number, name in enumerate(names.split())}
BUTTONS = {"left": (0x0002, 0x0004, 1), "right": (0x0008, 0x0010, 2)}  # the flags for down and up, and the virtual key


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


class Window:
    """`program` answers for each start the command, the whole environment, the folder, and the file in which the program says that
    it is ready."""

    def __init__(self, program: Callable[[], tuple[list[str], dict, Path, Path]], api=None, clock=time) -> None:
        self.program, self.api, self.clock = program, api or Api(), clock
        self.process, self.handle, self.down = None, None, []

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

    def open(self) -> dict:
        if self.process is not None:
            self.close()
        self.down = [name for name in ("Shift", "Ctrl", "Alt", *BUTTONS) if self.api.is_down(name)]  # a killed driver's
        if self.neutral():
            raise Stop("keys still down", ", ".join(self.down))
        command, environment, folder, ready = self.program()
        self.clean()
        self.process = self.api.start(command, environment, folder)

        def there() -> tuple | None:
            self.alive()
            found = self.api.windows(self.process.pid)
            try:
                return (found[0], json.loads(ready.read_text(encoding="utf-8"))) if len(found) == 1 else None
            except (OSError, ValueError):
                return None
        found = self.until(OPEN, there)
        if not found:
            raise Stop("no answer from the program", "it did not get ready with one window")
        self.handle = found[0]
        if self.api.keyboard(self.handle) != US:
            raise Stop("wrong keyboard", "the keyboard is no US one, or the mouse buttons are swapped")
        self.api.bring_to_front(self.handle)
        if not self.until(STEP, lambda: self.api.front() == self.handle):
            raise Stop("lost focus", "the window does not come to the front")
        return found[1]

    def clean(self, pid: int | None = None) -> None:
        """Nothing is on the clipboard but what the program itself put there: a paste would show it."""
        if not self.until(STEP, lambda: self.api.empty_clipboard(pid)):
            raise Stop("private text in reach", "the clipboard cannot be emptied")

    # -- pictures --

    def shot(self) -> bytes:
        self.alive()
        if not self.api.exists(self.handle):  # it closed its window, and has to end by itself now
            self.until(CLOSE, lambda: self.process.poll() is not None)
            self.alive()
            raise Stop("no answer from the program", "it closed its window and still runs")
        if not self.api.answers(self.handle):
            raise Stop("no answer from the program", "its window does not answer")
        if self.api.size(self.handle) != SIZE:
            raise Stop("wrong size", "the window has another size")
        pixels = self.api.draw(self.handle, *SIZE)
        if pixels is None:
            self.alive()
            raise Stop("no answer from the program", "its window does not draw itself")
        return pixels

    def see(self) -> bytes:
        self.clock.sleep(FIRST)
        end, last, before = self.clock.monotonic() + REST, self.shot(), None
        while last != before and self.clock.monotonic() < end:
            self.clock.sleep(NEXT)
            last, before = self.shot(), last
        if last == last[:4] * (len(last) // 4):
            raise Stop("no answer from the program", "its window is empty")
        return png(last, *SIZE)

    # -- input --

    def do(self, action: dict) -> str:
        self.alive()
        self.clean(self.process.pid)
        sent = 0
        for event in events(action):
            before = PART if sent else NOTHING
            if self.api.front() != self.handle:
                if self.process.poll() is not None or not self.api.exists(self.handle):  # `see` finds out what became of it
                    return before
                raise Stop("lost focus", f"after {sent} events of {action['do']}")
            if event[0] == "move":
                event = ("move", *self.api.on_screen(self.handle, *event[1:]))
                if self.api.under(*event[1:]) != self.handle:
                    return before
            elif event[0] == "wheel" or event[0] == "button" and event[2]:
                if self.api.under(*self.api.pointer()) != self.handle:
                    return before
            if event[0] in ("key", "button") and event[2]:  # before it is sent: from then on it may be down
                self.down.append(event[1])
            if not self.api.send(event):
                return before
            if event[0] in ("key", "button") and not event[2]:
                self.down.remove(event[1])
            sent += 1
            self.clock.sleep(LETTER if event[0] == "letter" else GAP)
            if event[0] == "move" and max(abs(there - to) for there, to in zip(self.api.pointer(), event[1:])) > 1:
                return PART  # somebody else moves the pointer
        return DONE

    def neutral(self) -> list[str]:
        for name in reversed(self.down):
            self.api.send(("button" if name in BUTTONS else "key", name, False))
        self.clock.sleep(GAP)
        self.down = [name for name in self.down if self.api.is_down(name)]
        return list(self.down)

    def close(self) -> dict:
        """Asks the window to close, as its cross does. A program that is not gone in its time is ended with all that it started."""
        if self.process is None:
            return {"code": None, "ended": False}
        if self.handle and self.process.poll() is None:
            self.api.ask_to_close(self.handle)
            self.until(CLOSE, lambda: self.process.poll() is not None)
        ended = self.process.poll() is None
        self.api.end_job()
        self.until(STEP, lambda: self.process.poll() is not None)
        code = self.process.poll()
        if code is None:
            raise Stop("program still runs", f"process {self.process.pid}")
        self.process = self.handle = None
        return {"code": code, "ended": ended}


# ---- Windows -----------------------------------------------------------------------------------------------------------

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
                "SetForegroundWindow": (number, handle), "WindowFromPoint": (handle, ctypes.c_longlong),
                "GetAncestor": (handle, handle, number), "SendInput": (number, number, out, number), "GetCursorPos": (number, out),
                "GetSystemMetrics": (number, number), "GetAsyncKeyState": (ctypes.c_short, number),
                "MapVirtualKeyW": (number, number, number), "GetKeyboardLayout": (handle, number),
                "PostMessageW": (number, handle, number, long, long),
                "SendMessageTimeoutW": (long, handle, number, long, long, number, number, out),
                "PrintWindow": (number, handle, handle, number), "GetDC": (handle, handle), "ReleaseDC": (number, handle, handle),
                "OpenClipboard": (number, handle), "EmptyClipboard": (number,), "CloseClipboard": (number,),
                "GetClipboardOwner": (handle,), "CountClipboardFormats": (number,)},
            "gdi32": {
                "CreateCompatibleDC": (handle, handle), "CreateDIBSection": (handle, handle, out, number, out, handle, number),
                "SelectObject": (handle, handle, handle), "DeleteObject": (number, handle), "DeleteDC": (number, handle),
                "GdiFlush": (number,)},
            "kernel32": {
                "CreateJobObjectW": (handle, out, text), "SetInformationJobObject": (number, handle, number, out, number),
                "AssignProcessToJobObject": (number, handle, handle), "TerminateJobObject": (number, handle, number),
                "CloseHandle": (number, handle)},
            "dwmapi": {"DwmGetWindowAttribute": (number, handle, number, out, number)},
            "ntdll": {"NtResumeProcess": (number, handle)}}
        for library, functions in types.items():
            dll = ctypes.WinDLL(library, use_last_error=True)
            for name, (result, *arguments) in functions.items():
                function = getattr(dll, name)
                function.restype, function.argtypes = result, arguments
                setattr(self, name, function)
        self.job = None
        self.SetThreadDpiAwarenessContext(-4)  # pixels are pixels, on every screen

    def start(self, command: list[str], environment: dict, folder: Path) -> subprocess.Popen:
        """Starts the program inside a new job, which ends all of it when its last handle closes: ours. It is a group of its own
        too, so that a person's Ctrl+C reaches the driver alone."""
        self.job = self.CreateJobObjectW(None, None)
        limits = bytearray(144)  # JOBOBJECT_EXTENDED_LIMIT_INFORMATION
        struct.pack_into("<I", limits, 16, 0x2000)  # kill on close
        process = subprocess.Popen(command, env=environment, cwd=folder, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                   stderr=subprocess.DEVNULL, creationflags=0x204)  # suspended until it is in the job
        if not self.job or not self.SetInformationJobObject(self.job, 9, bytes(limits), len(limits)) \
                or not self.AssignProcessToJobObject(self.job, int(process._handle)) \
                or self.NtResumeProcess(int(process._handle)):
            process.kill()
            raise OSError(ctypes.get_last_error(), "the program cannot be put into a job")
        return process

    def end_job(self) -> None:
        if self.job:
            self.TerminateJobObject(self.job, 1)
            self.CloseHandle(self.job)
            self.job = None

    def windows(self, pid: int) -> list[int]:
        """The visible top windows of a process."""
        found = []

        def one(window: int, _: int) -> int:
            hidden = ctypes.c_int()
            self.DwmGetWindowAttribute(window, 14, ctypes.byref(hidden), 4)
            if self.owner(window) == pid and self.IsWindowVisible(window) and not hidden.value:
                found.append(window)
            return 1
        self.EnumWindows(ctypes.WINFUNCTYPE(ctypes.c_int, ctypes.c_void_p, ctypes.c_ssize_t)(one), 0)
        return found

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

    def bring_to_front(self, window: int) -> None:
        self.SetForegroundWindow(window)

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
        """The language of the window's keyboard, or 0 if left and right are swapped on the mouse."""
        layout = self.GetKeyboardLayout(self.GetWindowThreadProcessId(window, None)) or 0
        return 0 if self.GetSystemMetrics(23) else layout & 0xFFFF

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

    def empty_clipboard(self, pid: int | None) -> bool:
        """Whether the clipboard is empty now, or holds what this process put there."""
        owner = self.GetClipboardOwner()
        if not self.CountClipboardFormats() or pid and owner and self.owner(owner) == pid:
            return True
        if self.OpenClipboard(None):
            self.EmptyClipboard()
            self.CloseClipboard()
        return not self.CountClipboardFormats()
