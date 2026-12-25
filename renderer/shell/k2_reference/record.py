"""The evidence of a unit: what the driver writes down while it plays, for somebody who was not there (packet.md, section 5).

    log-1.jsonl, log-2.jsonl ...   one for each time that the driver began, with rows that are only ever appended
    frames/<sha256>.png            every picture that the driver took

Each row holds the SHA-256 of the line before it, across the files too, so nothing can be changed, put in or left out without the
rows after it saying so. What a cut-off write left stays where it is, and the first row of the next file names it. The folder
lies where neither the program nor the solver gets to. It says what happened and judges nothing: that is the checker's work.

Standard library only.
"""
from __future__ import annotations

import hashlib
import itertools
import json
import os
import struct
import time
from pathlib import Path

# The session's journal, whose records are frames: the length, its complement, the text and the text's digest (journal.rs).
JOURNAL = "journal"


class Damaged(Exception):
    """The evidence cannot be written, or it does not hold together. Nobody goes on before a person has looked at it."""


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def whole(journal: bytes, at: int = 0) -> int:
    """Where the last whole record of a journal ends, from the end of one at `at` on."""
    while len(journal) >= at + 8:
        size, complement = struct.unpack_from("<II", journal, at)
        if size ^ complement != 0xFFFFFFFF or len(journal) < at + size + 40:
            break
        at += size + 40
    return at


def read(folder: Path, head: str | None = None) -> tuple[list[dict], str, list]:
    """The rows of all logs in order, the digest of the last whole line, and what cut-off writes left after it. `head` is that
    digest as the unit's result gave it: only with it is it certain that no row is missing at the end, and only then are the
    pictures read too."""
    rows, before, torn = [], "", []
    for number in itertools.count(1):
        path = folder / f"log-{number}.jsonl"
        if not path.exists():
            break
        *lines, rest = path.read_bytes().split(b"\n")
        for line in lines:
            try:
                row = json.loads(line)
                follows = (row["before"], row["n"], row.get("torn", [])) == (before, len(rows) + 1, torn)
            except (ValueError, KeyError, TypeError, AttributeError):
                follows = False
            if not follows:
                raise Damaged(f"{path.name}: row {len(rows) + 1} does not follow the one before")
            rows.append(row)
            before, torn = sha(line + b"\n"), []
        torn += [[len(rest), sha(rest)]] if rest else []
    if head is not None:
        if before != head or torn:
            raise Damaged("the last row is not the one that the unit's result names")
        for name in {row["frame"] for row in rows if row.get("frame")}:
            path = folder / "frames" / f"{name}.png"
            if not path.exists() or sha(path.read_bytes()) != name:
                raise Damaged(f"the picture {name} is missing or another one")
    return rows, before, torn


class Evidence:
    """The evidence of one unit while the driver writes it. `rows` is what stood there when this driver began. `world` is the folder
    in which the program runs, with its session in `session`."""

    def __init__(self, folder: Path, world: Path) -> None:
        (folder / "frames").mkdir(parents=True, exist_ok=True)
        self.folder, self.world, self.size = folder, world, 0
        self.rows, self.before, self.torn = read(folder)
        self.count = len(self.rows)
        self.path = next(path for number in itertools.count(1) if not (path := folder / f"log-{number}.jsonl").exists())
        self.grown = next((row["journal"] for row in reversed(self.rows) if row.get("journal")), [0, sha(b"")])

    def put(self, kind: str, **fields: object) -> str:
        """Appends a row, and answers its digest once it is on the disk."""
        row = {"before": self.before, "n": self.count + 1, "at": round(time.time(), 3), "kind": kind, **fields}
        try:
            line = json.dumps(row | ({"torn": self.torn} if self.torn else {}), allow_nan=False).encode("ascii") + b"\n"
            with open(self.path, "ab" if self.size else "xb") as file:
                if file.tell() != self.size:
                    raise Damaged("somebody else wrote to the log")
                file.write(line)
                file.flush()
                os.fsync(file.fileno())
        except (OSError, TypeError, ValueError) as error:
            raise Damaged(f"the log cannot be written: {error!r}") from error
        self.size, self.count, self.before, self.torn = self.size + len(line), self.count + 1, sha(line), []
        return self.before

    def frame(self, picture: bytes) -> str:
        """Keeps a picture under its digest."""
        name = sha(picture)
        path = self.folder / "frames" / f"{name}.png"
        if not path.exists():
            part = path.with_suffix(".part")
            with open(part, "wb") as file:
                file.write(picture)
                file.flush()
                os.fsync(file.fileno())
            os.replace(part, path)
        return name

    def journal(self) -> list:
        """How far the session's journal goes, to the end of its last whole record, and the digest of that. A journal only grows:
        what it held at the last look has to be its beginning still."""
        path = self.world / "session" / JOURNAL
        data = path.read_bytes() if path.exists() else b""
        at, digest = self.grown[0], hashlib.sha256(data[:self.grown[0]])
        if digest.hexdigest() != self.grown[1]:
            raise Damaged("the session's journal does not begin as it did")
        end = whole(data, at)
        digest.update(data[at:end])  # a long unit's journal is large, so every byte is read once
        self.grown = [end, digest.hexdigest()]
        return self.grown

    def files(self) -> dict[str, list]:
        """The size and the digest of every file that the program had or left. It has ended by then."""
        found = {}
        for path in sorted(one for one in self.world.rglob("*") if one.is_file()):
            data = path.read_bytes()
            found[path.relative_to(self.world).as_posix()] = [len(data), sha(data)]
        return found
