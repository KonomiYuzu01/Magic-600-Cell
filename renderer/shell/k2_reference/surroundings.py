"""Where a unit's program runs (packet.md, section 3). What no solver may see is not filtered out of what the program shows: it is
not there. The program gets

- a folder of its own, the world, with the unit's copy of the start state and nothing else, under a path that names nobody; its
  files all have one and the same time, so that no list of them says when they were made;
- a whole new environment: what Windows itself needs, home and temporary folders inside the world, and what the start adds;
- and before every picture `Search` looks for each private text that is known, in what goes into a prompt, in the command, in the
  environment and in the names and contents of the program's files. One hit ends the run before the picture was sent.

`Search` reads a file of the world again when its size, its times or its place on the disk have changed. A program that changed a file and
gave it back all of these would not be seen, nor a file that came and went between two looks, nor a text inside packed data. What nobody
can read while the program runs is read once it has closed, and the driver writes down what stood there.

Standard library only.
"""
from __future__ import annotations

import ctypes
import json
import os
import re
import shutil
import sys
from pathlib import Path
from typing import Callable

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import check  # noqa: E402
import fixtures  # noqa: E402
import spend  # noqa: E402
from driver import Stop  # noqa: E402
from record import HELD, sha  # noqa: E402

# The variables that a program gets from the machine. None of them names a person, the computer or a private folder.
KEPT = ("SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "COMSPEC", "PATHEXT", "OS", "NUMBER_OF_PROCESSORS", "PROCESSOR_ARCHITECTURE",
        "PROCESSOR_IDENTIFIER", "PROCESSOR_LEVEL", "PROCESSOR_REVISION", "PROGRAMDATA", "ALLUSERSPROFILE", "PROGRAMFILES",
        "PROGRAMFILES(X86)", "PROGRAMW6432", "COMMONPROGRAMFILES", "COMMONPROGRAMFILES(X86)", "COMMONPROGRAMW6432")
# The variables whose values name the person or the computer.
NAMING = ("USERNAME", "USERDOMAIN", "COMPUTERNAME", "USERPROFILE", "ONEDRIVE")
FOLDERS = ("events", "files", "home/roaming", "home/local", "temp")
TIME = 1_767_225_600  # of every file at the start: 1 January 2026, in seconds since 1970
SETTINGS = ("settings.json", "settings.local.json", "CLAUDE.md")  # with one of these a sign-in changes what the client does
# What a client looks for in its working folder and in all folders above it, and tells the solver of by itself.
BESIDE = ("CLAUDE.md", "CLAUDE.local.md", "AGENTS.md", ".claude", ".mcp.json", ".git")


def environment(world: Path, added: dict[str, str], machine: dict[str, str] | None = None) -> dict[str, str]:
    """The whole environment of a program in this world."""
    kept = {name.upper(): value for name, value in (os.environ if machine is None else machine).items() if name.upper() in KEPT}
    home, root = world / "home", kept.get("SYSTEMROOT", "")
    return kept | {"PATH": f"{root}\\System32;{root}", "HOME": str(home), "USERPROFILE": str(home), "APPDATA": str(home / "roaming"),
                   "LOCALAPPDATA": str(home / "local"), "TEMP": str(world / "temp"), "TMP": str(world / "temp")} | added


def far(path: Path) -> Path:
    """The same path in the form that has no limit of 260 characters on Windows. The engine names its kept shaders so long that they reach it
    in a world, and pass it in the world of an entry; the program writes and reads them there, and Python does not without this form."""
    if os.name != "nt":
        return path
    full = os.path.abspath(path)
    if full.startswith(("\\\\?\\", "\\\\.\\")):
        return Path(full)
    return Path("\\\\?\\UNC\\" + full[2:] if full.startswith("\\\\") else "\\\\?\\" + full)


def empty(world: Path) -> None:
    """Nobody's files stand where a world is going to be."""
    if world.exists() and any(world.iterdir()):
        raise Stop("fixture", "the world is not empty")


def prepare(world: Path, made: Path, record: dict, overlay: Path | None = None, again: bool = False) -> None:
    """A new world with the unit's own copy of the start state `made`, a task's folder as fixtures.py wrote it, and of the run's
    customisations `overlay`. The program opens the folder `files` by itself, because it lies beside that of its session. `again`: a driver that
    died had begun this very copy, and nobody has played in it. Then all of it is copied once more over what there is, if that holds no other file."""
    fworld = far(world)
    copies = [(far(made), fworld), *([(far(overlay), fworld / "overlay")] if overlay else [])]
    if not again:
        empty(world)
    elif {path for path in fworld.rglob("*") if path.is_file()} - {to / path.relative_to(of) for of, to in copies for path in of.rglob("*")}:
        raise Stop("fixture", "the world is not empty")
    if not made.is_dir() or fixtures.digest(made) != record.get("files_digest"):
        raise Stop("fixture", "the start state is not the one of its record")
    for of, to in copies:
        shutil.copytree(of, to, dirs_exist_ok=True)
    for name in FOLDERS:
        (fworld / name).mkdir(parents=True, exist_ok=True)
    for path in (*fworld.rglob("*"), fworld):
        stamp(path)


def stamp(path: Path) -> None:
    """Gives a file or a folder the one time, for its change and, where a system keeps that, for its making."""
    target = far(path)
    os.utime(target, (TIME, TIME))
    if sys.platform != "win32":
        return
    kernel, moment = ctypes.WinDLL("kernel32", use_last_error=True), ctypes.c_ulonglong((TIME + 11_644_473_600) * 10_000_000)
    kernel.CreateFileW.restype = ctypes.c_void_p
    handle = ctypes.c_void_p(kernel.CreateFileW(str(target), 0x100, 7, None, 3, 0x02000000, None))  # only for the times, and folders too
    try:
        if not kernel.SetFileTime(handle, ctypes.byref(moment), None, None):
            raise OSError(ctypes.get_last_error(), f"the time of {path.name} cannot be set")
    finally:
        kernel.CloseHandle(handle)


def contents(program: Path) -> dict[str, list]:
    """The size and the digest of every file in the program's folder. There may be no link in it, because what one leads to lies elsewhere."""
    found, root = {}, far(program)
    for path in sorted(root.rglob("*")):
        name = path.relative_to(root).as_posix()
        if path.is_symlink() or path.is_junction():
            raise Stop("fixture", f"{name} in the program's folder is a link")
        if path.is_file():
            data = spend.data(path)
            found[name] = [len(data), sha(data)]
    if not found:
        raise Stop("fixture", "the program's folder holds no file")
    return found


def beside(folder: Path) -> list[str]:
    """What a client that works in this folder would find there or above it."""
    return [str(place / name) for place in (folder, *folder.parents) for name in BESIDE if (place / name).exists()]


def signed(folder: Path) -> None:
    """The folder with the sign-in for these runs holds no setting and no text of a person."""
    if not folder.is_dir():
        raise Stop("fixture", "the sign-in's folder is not there")
    if found := [name for name in SETTINGS if (folder / name).exists()]:
        raise Stop("fixture", f"the sign-in's folder holds {', '.join(found)}")


def private(listed: Path | None, machine: dict[str, str] | None = None) -> list[str]:
    """The private texts that are known: the names of the person, the computer and their folders, this checkout, and the lines of
    a list that a person keeps outside of every repository: the real name, addresses, other projects. A name of the machine with one or two
    letters stands by chance everywhere, and nobody can change it for a run: it is looked for as a part of its folder alone."""
    machine = os.environ if machine is None else machine
    texts = [value for name, value in machine.items() if name.upper() in NAMING and len(value) > 2] + [str(Path.home()), str(check.ROOT)]
    texts += [line.strip() for line in listed.read_text(encoding="utf-8-sig").splitlines() if line.strip()] if listed else []  # an editor may begin it with a mark
    short = [number for number, text in enumerate(texts, 1) if len(text) < 3]
    if short:
        raise Stop("private text in reach", f"private text {short[0]} is too short to look for")
    return list(dict.fromkeys(texts))


class Search:
    """Looks for private texts in all that a unit is given. A finding names the place and the number of the text, and never the text.
    `given` holds what goes into a prompt; `folder` is the program's own and is read once. A short name counts only where it stands
    by itself: a computer's name of four letters is a part of many ordinary words. Inside of a longer word it stands by itself at a digit
    and at a capital behind a small letter. Not so a name of three letters or of hexadecimal digits alone, which packed data and digests
    hold by chance. In small letters joined to others no short name is found."""

    SHORT = 8

    def __init__(self, texts: list[str], folder: Path, given: dict[str, str]) -> None:
        self.forms = []
        for number, text in enumerate(texts, 1):
            for form in {text, text.replace("\\", "/"), *(json.dumps(text, ensure_ascii=one)[1:-1] for one in (True, False))}:
                self.forms += [(number, form.encode(code).lower()) for code in ("utf-8", "utf-16-le")]
        self.first = self.texts(given) + self.files(folder, {})

    def at(self, world: Path, command: list[str], added: dict[str, str], given: dict[str, str]) -> Callable[[], list[str]]:
        """The search for one start of a unit: the world is looked at in every call, and in it what is new since the last one. `closed` of it is the
        look at a world whose program has ended: then nobody else holds a cache, and one that cannot be read is said too."""
        first = self.first + self.texts({"the command": "\n".join([*command, str(world)]), **given, **{
            f"the variable {name}": f"{name}={value}" for name, value in environment(world, added).items()}})
        seen: dict[str, tuple] = {}

        def looks(closed: bool = False) -> list[str]:
            return sorted({*first, *self.files(world, seen, closed)})
        looks.closed = lambda: looks(True)
        return looks

    def within(self, place: str, data: bytes) -> list[str]:
        low = data.lower()
        return [f"{place} holds private text {number}" for number in sorted({one for one, form in self.forms if self.stands(form, data, low)})]

    @classmethod
    def stands(cls, form: bytes, data: bytes, low: bytes) -> bool:
        """Whether this form, in small letters, stands in `data`, of which `low` is the same in small letters."""
        step = 2 if b"\0" in form else 1  # bytes of a letter
        inside = len(form) > 3 * step and not re.fullmatch(rb"[0-9a-f\0]+", form)

        def joined(one: bytes, other: bytes, beside: bytes) -> bool:
            """Whether two letters are of one word. `beside` is the one that is not the name's."""
            return beside[:1].isalnum() and beside[1:] in (b"", b"\0") and not (
                inside and (one[:1].isdigit() != other[:1].isdigit() or one[:1].islower() and other[:1].isupper()))
        at = low.find(form)
        while at >= 0 and len(form) < cls.SHORT * step:
            end = at + len(form)
            before, after = data[max(at - step, 0):at], data[end:end + step]
            if not joined(before, data[at:at + step], before) and not joined(data[end - step:end], after, after):
                break
            at = low.find(form, at + 1)
        return at >= 0

    def texts(self, given: dict[str, str]) -> list[str]:
        return [found for place, text in given.items() for found in self.within(place, text.encode(errors="backslashreplace"))]

    def files(self, folder: Path, seen: dict[str, tuple], closed: bool = True) -> list[str]:
        """What stands in the files of a folder. `seen` keeps for each how it looked and what was found in it. Until its program has `closed` a cache
        that cannot be read is only looked at again next time."""
        found, folder = [], far(folder)
        for path in sorted(folder.rglob("*")):
            name = path.relative_to(folder).as_posix()
            try:
                now = path.stat()  # before it is read: a later change is another look
                look = (now.st_size, now.st_mtime_ns, now.st_ctime_ns, now.st_ino)
                if name not in seen or seen[name][0] != look:
                    named = self.within("a file name", name.encode())
                    place = "a file with such a name" if named else name
                    # The session's lock is empty, and nobody else can read it while the program runs; the caches it holds that long too.
                    read = path.read_bytes if HELD.search(name) else lambda path=path: spend.data(path)
                    data = read() if path.is_file() and path.name != "lock" else b""
                    seen[name] = look, named + self.within(place, data)
                found += seen[name][1]
            except FileNotFoundError:  # it is gone again
                continue
            except OSError:
                if not closed and HELD.search(name) and not self.within("", name.encode()):
                    continue
                found.append(f"{'a file' if self.within('', name.encode()) else name} cannot be read")
        return found
