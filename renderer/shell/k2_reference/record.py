"""The evidence of a unit: what the driver writes down while it plays, for somebody who was not there (packet.md, section 5).

    log-1.jsonl, log-2.jsonl ...   one for each time that the driver began, and another one where one gets long, with rows that are only ever appended
    frames/<sha256>.png            every picture that the driver took

Each row holds the SHA-256 of the line before it, across the files too, so nothing can be changed, put in or left out without the
rows after it saying so. The folder lies where neither the program nor the solver gets to. It says what happened and judges nothing: that
is the checker's work.

The number of rows and the digest of the last one stand in a second place too, the unit's mark beside the spending ledger, which is
written after each row and which every later line of the ledger holds (spend.py). Only with it is it certain that no row is missing
at the end. After a crash between the two writes the evidence is one row longer, and that row counts.

Before a row is written the mark holds the whole of it, as `next`. So nobody has to guess what a write said that a power cut broke off: the next
driver completes the row if it tells of something that had happened, and takes it away if it only said what was to come (ANNOUNCES), because
nothing comes before its row is on the disk (`heal`). What is cut off and has no such mark is of an older driver: it stays, and the next row names it.

Standard library only.
"""
from __future__ import annotations

import contextlib
import hashlib
import itertools
import json
import os
import re
import struct
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import spend  # noqa: E402

# The session's journal, whose records are frames: the length, its complement, the text and the text's digest (journal.rs).
JOURNAL = "journal"
HELD = re.compile(r"/(DXCache|D3DSCache)/", re.I)  # the graphics driver's own caches, which it keeps to itself until the program closes


LOG = 32 << 20  # the bytes of one log: whoever reads it takes 64 MiB at most, and one start of a unit that plays for days has more than that
# The rows that say what comes next, or that the next driver writes anew. If the last write was one of these, it was never done.
ANNOUNCES = {"began", "record", "found", "opening", "input", "told", "question", "sent", "asked", "end", "sealed", "result"}


class Damaged(Exception):
    """The evidence cannot be written, or it does not hold together. Nobody goes on before a person has looked at it."""


class Broken(OSError):
    """The disk or the program did not do its part, and nothing contradicts itself: whoever goes on may try again."""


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
        *lines, rest = spend.data(path).split(b"\n")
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
        pictures(folder, rows)
    return rows, before, torn


def heal(folder: Path, mark: Path) -> None:
    """Makes the last log end with a whole row, by what the mark says of the row that was being written. If anything else stands there, nothing is
    changed: `read` and the mark say what is wrong. Whoever dies in here leaves what the next one can heal in the same way."""
    if not mark.exists():
        return
    try:
        line = json.loads(spend.data(mark))["next"].encode("ascii")
        row = json.loads(line)
        kind, before = row["kind"], row["before"]
    except (ValueError, KeyError, TypeError, AttributeError):  # no row was being written, or the mark itself is damaged, and that is said later
        return
    logs = [*itertools.takewhile(Path.exists, (folder / f"log-{number}.jsonl" for number in itertools.count(1)))]
    there = [spend.data(path) for path in logs[-2:]]
    whole_ = there[-1][:there[-1].rfind(b"\n") + 1] if there else b""
    rest, last = there[-1][len(whole_):] if there else b"", whole_ or (there[0] if len(there) > 1 else b"")
    end = last[last.rfind(b"\n", 0, -1) + 1:]
    done = end == line  # the row is whole, and at most the zeros behind it are too many
    if done and rest.strip(b"\0") or not done and (
            (sha(end) if end else "") != before or not line.startswith(rest.rstrip(b"\0")) or len(rest) > len(line)):
        return  # this is not what was left of the row. A power cut may leave the place of a row with nothing but zeros in it
    given = b"" if done or kind in ANNOUNCES else line
    if not (rest or given or there and not whole_):
        return
    path = logs[-1] if logs else folder / "log-1.jsonl"
    if not whole_ and not given:  # whoever reads an empty log has to think that a row was lost
        spend.retry_busy(path.unlink)
        return

    def write() -> None:
        with open(path, "rb+" if logs else "xb") as file:
            file.seek(len(whole_))
            file.write(given)
            file.truncate()
            file.flush()
            os.fsync(file.fileno())
    spend.retry_busy(write)


def pictures(folder: Path, rows: list[dict]) -> None:
    """Every picture that a row names is there and unchanged."""
    for name in {row["frame"] for row in rows if row.get("frame")}:
        path = folder / "frames" / f"{name}.png"
        if not path.exists() or sha(spend.data(path)) != name:
            raise Damaged(f"the picture {name} is missing or another one")


class Evidence(spend.Tail):
    """The evidence of one unit while the driver writes it. `rows` is what stood there when this driver began, checked against the
    file `mark` and against what the ledger `held` of it. `world` is the folder in which the program runs, with its session in
    `session`."""

    def __init__(self, folder: Path, world: Path, mark: Path, held: list = (0, "")) -> None:
        (folder / "frames").mkdir(parents=True, exist_ok=True)
        mark.parent.mkdir(parents=True, exist_ok=True)
        self.folder, self.world, self.mark = folder, world, mark
        heal(folder, mark)
        self.rows, self.before, self.torn = read(folder)
        self.count = len(self.rows)
        try:
            last = json.loads(spend.data(mark)) if mark.exists() else {"rows": 0, "head": ""}
            heads = [*(row["before"] for row in self.rows), self.before]  # after so many rows
            fits = self.count - last["rows"] in (0, 1) and heads[last["rows"]] == last["head"] \
                and held[0] <= last["rows"] and heads[held[0]] == held[1]
        except (ValueError, KeyError, TypeError, IndexError):
            fits = False
        if not fits:
            raise Damaged("the rows are not those that the unit's mark names")
        self.unmarked = self.count != last["rows"]
        pictures(folder, self.rows)
        self.another()
        self.grown = next((row["journal"] for row in reversed(self.rows) if row.get("journal")), [0, sha(b"")])

    def another(self) -> None:
        """The rows go into a new log from here on."""
        super().__init__(next(path for number in itertools.count(1) if not (path := self.folder / f"log-{number}.jsonl").exists()), 0,
                         Damaged("somebody else wrote to the log"))

    def put(self, kind: str, **fields: object) -> str:
        """Appends a row, and answers its digest once it is on the disk. If the disk does not take it in time, there is no such row. The mark alone
        may stay one row behind, as after a death: the row counts, and the mark is moved on with the next one."""
        row = {"before": self.before, "n": self.count + 1, "at": round(time.time(), 3), "kind": kind, **fields}
        line = json.dumps(row | ({"torn": self.torn} if self.torn else {}), allow_nan=False).encode("ascii") + b"\n"
        if self.size and self.size + len(line) > LOG:
            self.another()
        spend.replaced(self.mark, {"rows": self.count, "head": self.before, "next": line.decode("ascii")})
        self.append(line)
        self.count, self.before, self.torn, self.unmarked = self.count + 1, sha(line), [], True
        with contextlib.suppress(OSError):
            self.settle()
        return self.before

    def settle(self) -> None:
        """Moves the mark on to the last row, if it is not there yet. So at most one whole row is ahead of it, however often a driver dies
        between the two. A reader alone changes nothing."""
        if self.unmarked:
            spend.replaced(self.mark, {"rows": self.count, "head": self.before})
            self.unmarked = False

    def frame(self, picture: bytes) -> str:
        """Keeps a picture under its digest."""
        name = sha(picture)
        path = self.folder / "frames" / f"{name}.png"
        if not path.exists():
            part = path.with_suffix(".part")

            def write_part() -> None:
                with open(part, "wb") as file:
                    file.write(picture)
                    file.flush()
                    os.fsync(file.fileno())
            spend.retry_busy(write_part)
            spend.retry_busy(lambda: os.replace(part, path))
        return name

    def picture(self, name: str) -> bytes:
        return spend.data(self.folder / "frames" / f"{name}.png")

    def journal(self) -> list:
        """How far the session's journal goes, to the end of its last whole record, and the digest of that. A journal only grows:
        what it held at the last look has to be its beginning still."""
        from surroundings import far
        path = far(self.world / "session" / JOURNAL)
        data = spend.data(path) if path.exists() else b""
        at, digest = self.grown[0], hashlib.sha256(data[:self.grown[0]])
        if digest.hexdigest() != self.grown[1]:
            raise Damaged("the session's journal does not begin as it did")
        end = whole(data, at)
        digest.update(data[at:end])  # a long unit's journal is large, so every byte is read once
        self.grown = [end, digest.hexdigest()]
        return self.grown

    def files(self) -> dict[str, list]:
        """The size and the digest of every file that the program had or left. It has ended by then."""
        from surroundings import far

        def failed(error: OSError) -> None:
            raise Broken("a folder of the program could not be read") from error
        found, root = {}, far(self.world)
        for folder, _, names in spend.retry_busy(lambda: [*os.walk(root, onerror=failed)]):
            for name in names:
                path = Path(folder) / name
                data = spend.data(path)
                found[path.relative_to(root).as_posix()] = [len(data), sha(data)]
        return dict(sorted(found.items()))

    def aside(self, names: list[str]) -> None:
        """Moves files out of the program's folder into a new one beside the evidence, `strays/<number>`. Each is whole there before it is gone here."""
        from surroundings import far
        root = next(path for number in itertools.count(1) if not (path := self.folder.with_name("strays") / str(number)).exists())
        for name in names:
            of, to = far(self.world / name), far(root / name)
            to.parent.mkdir(parents=True, exist_ok=True)
            data = spend.data(of)

            def write(to=to, data=data) -> None:
                with open(to, "wb") as file:
                    file.write(data)
                    file.flush()
                    os.fsync(file.fileno())
            spend.retry_busy(write)
            spend.retry_busy(of.unlink)
