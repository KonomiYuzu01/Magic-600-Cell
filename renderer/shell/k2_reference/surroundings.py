"""Where a unit's program runs (packet.md, section 3). What no solver may see is not filtered out of what the program shows: it is
not there. The program gets

- a folder of its own, the world, with the unit's copy of the start state and nothing else, under a path that names nobody;
- a whole new environment: what Windows itself needs, home and temporary folders inside the world, and what the start adds;
- and before anybody sees a picture, `Search` looks for every private text that is known, in the command, in the environment and
  in the names and contents of the program's files. One hit ends the run before anything was sent.

Standard library only.
"""
from __future__ import annotations

import os
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import check  # noqa: E402
import fixtures  # noqa: E402
from driver import Stop  # noqa: E402

# The variables that a program gets from the machine. None of them names a person, the computer or a private folder.
KEPT = ("SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "COMSPEC", "PATHEXT", "OS", "NUMBER_OF_PROCESSORS", "PROCESSOR_ARCHITECTURE",
        "PROCESSOR_IDENTIFIER", "PROCESSOR_LEVEL", "PROCESSOR_REVISION", "PROGRAMDATA", "ALLUSERSPROFILE", "PROGRAMFILES",
        "PROGRAMFILES(X86)", "PROGRAMW6432", "COMMONPROGRAMFILES", "COMMONPROGRAMFILES(X86)", "COMMONPROGRAMW6432")
# The variables whose values name the person or the computer.
NAMING = ("USERNAME", "USERDOMAIN", "COMPUTERNAME", "USERPROFILE", "ONEDRIVE")
FOLDERS = ("events", "files", "home/roaming", "home/local", "temp")


def environment(world: Path, added: dict[str, str], machine: dict[str, str] | None = None) -> dict[str, str]:
    """The whole environment of a program in this world."""
    kept = {name.upper(): value for name, value in (os.environ if machine is None else machine).items() if name.upper() in KEPT}
    home, root = world / "home", kept.get("SYSTEMROOT", "")
    return kept | {"PATH": f"{root}\\System32;{root}", "HOME": str(home), "USERPROFILE": str(home), "APPDATA": str(home / "roaming"),
                   "LOCALAPPDATA": str(home / "local"), "TEMP": str(world / "temp"), "TMP": str(world / "temp")} | added


def prepare(world: Path, made: Path, record: dict) -> None:
    """A new world with the unit's own copy of the start state `made`, a task's folder as fixtures.py wrote it."""
    if world.exists() and any(world.iterdir()):
        raise Stop("fixture", "the world is not empty")
    if not made.is_dir() or fixtures.digest(made) != record.get("files_digest"):
        raise Stop("fixture", "the start state is not the one of its record")
    shutil.copytree(made, world, dirs_exist_ok=True)
    for name in FOLDERS:
        (world / name).mkdir(parents=True, exist_ok=True)


def private(listed: Path | None, machine: dict[str, str] | None = None) -> list[str]:
    """The private texts that are known: the names of the person, the computer and their folders, this checkout, and the lines of
    a list that a person keeps outside of every repository: the real name, addresses, other projects."""
    machine = os.environ if machine is None else machine
    texts = [value for name, value in machine.items() if name.upper() in NAMING and value] + [str(Path.home()), str(check.ROOT)]
    texts += [line.strip() for line in listed.read_text(encoding="utf-8").splitlines() if line.strip()] if listed else []
    short = [number for number, text in enumerate(texts, 1) if len(text) < 3]
    if short:
        raise Stop("private text in reach", f"private text {short[0]} is too short to look for")
    return list(dict.fromkeys(texts))


class Search:
    """Looks for private texts in all that the program is given. A finding names the place and the number of the text, and never
    the text. The program's own folder is read once, and the world at every call, because the program writes there."""

    def __init__(self, texts: list[str], world: Path, folder: Path, command: list[str], added: dict[str, str]) -> None:
        self.world, self.forms = world, []
        for number, text in enumerate(texts, 1):
            for form in {text, text.replace("\\", "/"), text.replace("\\", "\\\\")}:
                self.forms += [(number, form.encode(code).lower()) for code in ("utf-8", "utf-16-le")]
        self.first = self.within("the command", "\n".join([*command, str(world)]).encode())
        for name, value in environment(world, added).items():
            self.first += self.within(f"the variable {name}", f"{name}={value}".encode())
        self.first += self.files(folder)

    def within(self, place: str, data: bytes) -> list[str]:
        data = data.lower()
        return [f"{place} holds private text {number}" for number in sorted({one for one, form in self.forms if form in data})]

    def files(self, folder: Path) -> list[str]:
        found = []
        for path in sorted(folder.rglob("*")):
            name = path.relative_to(folder).as_posix()
            named = self.within("a file name", name.encode())
            place = "a file with such a name" if named else name
            try:  # the session's lock is empty, and nobody else can read it while the program runs
                data = path.read_bytes() if path.is_file() and path.name != "lock" else b""
            except OSError:
                named.append(f"{place} cannot be read")
                data = b""
            found += named + self.within(place, data)
        return found

    def __call__(self) -> list[str]:
        return sorted(set(self.first + self.files(self.world)))
