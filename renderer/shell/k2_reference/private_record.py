"""The private record of one attempt, an entry or a task: what neither a journal nor the program alone can show of it. It is the driver's
half of what `c600-k2-judge evidence` reads (the README of that crate has the form of the stream and of its ends). play.py makes it only if
the unit's file asks for one, in a folder that lies near nothing that the program or the solver's client gets to.

    <folder>/<run>.<task>.<number>.<part>-<segment>-<32 hex digits>/     `part` is `evidence` or `entry-<number>`, like the evidence's folder
        stream.jsonl     launches and exits, and between them the rows that the program hands over
        choices.jsonl    the driver's own rows, whose form is below
    <the evidence's folder>/ends-<segment>.json     the ends, from what was counted beside the rows and not from the rows

A driver that ends in good order closes its segment, and the next one goes on in it. A segment that was closed has to be there as it was then
for as long as the unit goes on, and one that went on after that has to begin so: without it the record is lost (`gone`). A driver that died
left its segment as it is, open: in a long unit the next driver mends it and goes on in it (`mend`), and any other unit ends there. A record that
something goes wrong with is lost: the unit ends as "incomplete evidence" before its next press and before its next request, and never goes on; one
that had finished by then stays finished, with `lost` in its result. The files of a lost record or of an open segment may end anywhere, also inside of a
line. In a long unit a record is lost only if it contradicts itself. If the disk did not take a row, or the program ended inside of one, the segment
stays open, the unit rests, and the next driver mends it.

A folder whose name begins with `left-` is no segment: its driver ended before the evidence knew of it.

The evidence says in rows of the kind `record` what became of each segment, by `state`:
    began, goes on    segment, starts               how many frames each solve's journal had when the segment began; and `mended`, if the last driver
                                                    had left it open: how many bytes of each file were `cut` off, because they were no whole row, how many
                                                    rows of the driver were `added`, all of which the evidence has, and the `files` as they were then
    kept              segment, counts, solves, files    counts: {looks, deliveries, decisions, presses} of the attempt up to here; solves: their
                                                    folders in the world, in the order of the ends; files: {stream, choices, ends: [bytes, SHA-256]};
                                                    `unseen`: the launches up to here whose end nobody saw, or of which the program could not say how it
                                                    had worked, because it crashed, was killed or never started
    lost              segment, why
    open              segment 0                     another driver was killed, and this one only writes down the unit's end
    open              segment, why                  in a long unit: this driver could not go on with it, and the next one mends it, or goes on from
                                                    its seal if nobody had gone on with it; segment 0 if it could not even begin its own
Only `files` of the last row `kept` proves that a file is whole. The unit's result is `kept` if one segment holds the whole attempt.

The form of choices.jsonl, `c600-k2-choices-1`. A line is one object in canonical JSON (names in order, no spaces, UTF-8, whole numbers only)
and a line feed, 4,096 bytes at most; the file has 4 GiB at most, because the program wrote up to 23 MB an hour in run 1, and a unit of run 2 plays for
more than a day. The first line is the header, and each line after it is a row:
    {"attempt", "build", "fixture", "format", "unit"}    as in the stream of the same segment, but for `format`; `attempt` is the SHA-256 of
                                                         `<run>.<task>.<number>.<part>-<segment>`
    {"body", "n", "prev"}    `n` counts the rows from 1, and `prev` is the SHA-256 of the line before, the header too, without its line feed
Every body has `at` (nanoseconds of the performance counter, which starts again with the machine: compare them inside of one launch only),
`from` ("driver"), `kind`, `launch` (the last launch in the stream, from 1, also after its exit) and `seq` (from 1 in each launch, and
counted apart from the stream's), and these of its kind:
    look       look, frame, previews, row         a picture was taken: its SHA-256, and how many previews had come up by then
    delivery   delivery, look, row                the answer with the picture of this look, the last one, was handed to the channel
    decision   decision, delivery, handed, row    a reply was counted: the last delivery that the solver had for certain, or 0, and the last one
                                                  that was handed over; `delivery` <= `handed`
    press      press, decision, row               an action of this decision, the last one, begins; a wait is one too
    pressed    press, events, outcome             it is over: how many events went in, and `done`, `undone` (nothing went in) or `unknown`.
                                                  It comes before the next press; without it nobody knows
    dropped    decision, actions, row             so many actions of this decision were left out at a preview, and nobody does them later
The first field of the kinds look, delivery, decision and press is its own number: from 1, without a gap, through all segments of the attempt;
only at the end of an open segment may the last one be missing.
`row` is the number `n` of the row in the evidence that says the same: `seen`, `told`, `decision`, `input` or `left out`.

A decision had a picture for certain if the channel says that it carried it: a paid request with it in it had its reply, or the client reports
that the solver got it as the answer to a call. A message that is no such answer needs no word, because the reply answers it. A script
says it as a paid request does (`asked`), of the last picture in the answers that it holds when it decides.

The program gets no name of any file. It inherits the one end of a pipe, and M600_EVIDENCE holds the number of the launch and that of the handle.
It hands over the bodies of its rows, one canonical JSON object a line, and as its last line {"last", "rows", "works"}: what it counted itself.

No row holds anything but whole numbers, digests and the words of its format. Standard library only.
"""
from __future__ import annotations

import hashlib
import json
import os
import re
import secrets
import struct
import subprocess
import sys
import threading
import time
from pathlib import Path
from typing import Callable

sys.path.insert(0, str(Path(__file__).resolve().parent))

from driver import DONE, NOTHING, Before, Stop, fault  # noqa: E402
from record import JOURNAL, Broken, Damaged, sha  # noqa: E402
from spend import ANSWERS, Tail, data as read_whole, replaced, retry_busy  # noqa: E402
from surroundings import far  # noqa: E402

STREAM, CHOICES, ENDS = "c600-k2-evidence-1", "c600-k2-choices-1", "c600-k2-ends-1"
WHOLE, LINE = 4 << 30, 4_096  # the bytes of a file, and of a line with its end
WAIT = 10  # seconds for the last rows of a program that has ended
VARIABLE = "M600_EVIDENCE"
WORKS = ("dispatch", "job")
# All names and words that a row may hold beside numbers and digests: those of the two formats, and nobody's own.
WORDS = frozenset((*WORKS, *"""at from kind launch seq driver host nonce exit code opening epoch genesis closing begin command id work action order
    state end fate running committed completed refused failed cancelled superseded unknown_outcome stop lost look frame previews row delivery
    decision handed press pressed events outcome done undone unknown dropped actions last rows past copy
    research ropen rclose rbegin rfile rend rread rrefused overlay
    counted checked saved located help view density was now layout_press""".split()))
DIGEST = re.compile("[0-9a-f]{64}")
# The copies of a solve that the program keeps in a solve's folder (`renderer/bridge/host/src/lifecycle.rs`).
COPY = re.compile("start|previous|recovery-[0-9a-f]{64}")
OPTION = {"folder": str}  # what the unit's file says of the record
PINS = ("identity", "kernel", "jumble")  # what the judge's `replay` has to be told of the build (facts.py)
LOG_IMPORT = "file.log.import"  # its import is no macro's: it takes up a whole log (task M10)
BACK = ("session.undo", "session.redo")  # take such a log back, and put it back


def foreign(folder: Path, blocks: tuple) -> list[str]:
    """The solves under this folder that are of another model than those of `blocks`, by what their first frame says."""
    root = far(folder)
    found = {path: frames(read_whole(path))[:1] for path in sorted(root.rglob(JOURNAL)) if path.is_file()}
    return [path.parent.relative_to(root).as_posix() for path, first in found.items() if first and first[0][1].get("identity") not in blocks]


def imported(reports: list[Path]) -> list[str]:
    """Every action of these reports of `c600-k2-judge replay` that used a macro from another person's file, or took one in. A unit of a
    formal run that has one is not passed (owner, 26 December 2026). A report that does not say it of each action is no proof."""
    found = []
    for path in reports:
        report = json.loads(path.read_text(encoding="utf-8"))
        rows = [row for row in report.get("entries") or [] if "row" in row]  # the others are openings and recordings
        if report.get("exit") != 0 or len(rows) != report.get("actions") or not all("import" in row and row["import"] in (None, "whole", "parts") for row in rows):
            raise Stop("incomplete evidence", f"{path.name} does not say of each action whether it used an imported macro")
        logs = {row["number"] for row in rows if row["row"] == LOG_IMPORT}
        found += [f"{path.name}, action {row['number']}: {row['row']}" for row in rows
                  if row["import"] and row["number"] not in logs and not (row["row"] in BACK and row.get("target") in logs)]
    if not reports:
        raise Stop("incomplete evidence", "there is no report of a replay")
    return found


def customised(world: Path) -> str | None:
    """The digest of the customisation file that a program in this world finds at its next start, or None without one."""
    file = world / "overlay" / "overlay.json"
    return sha(read_whole(file)) if file.is_file() else None


def apart(folder: Path, others: list[Path]) -> Path:
    """The folder for private records, if it is there, lies in none of the others and holds none of them."""
    place = folder.resolve()
    if not folder.is_absolute() or not place.is_dir() or any(
            place.is_relative_to(one) or one.is_relative_to(place) for one in (other.resolve() for other in others)):
        raise Stop("fixture", "the folder of the private record is not there, or not apart from all others of the unit")
    return place


def canonical(value: dict) -> bytes:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False, allow_nan=False).encode("utf-8")


def fit(fields: dict) -> dict:
    """The fields, if none of them holds a text of anybody."""
    if not all(name in WORDS and (type(value) in (int, type(None)) or type(value) is str and (value in WORDS or DIGEST.fullmatch(value)))
               for name, value in fields.items()):
        raise Damaged("a row of the private record holds more than numbers, digests and its own words")
    return fields


def copy_of(launch: object, parent: int) -> bool:
    """Whether `launch` is a practice copy's launch number made from `parent`: `(parent << 32) | copy_index`."""
    return type(launch) is int and (launch >> 32) == parent and (launch & 0xFFFFFFFF) > 0


def frames(journal: bytes) -> list[tuple[bytes, dict]]:
    """The whole frames of a journal, each as its text and what stands in it."""
    found, at = [], 0
    while len(journal) >= at + 40:
        size, complement = struct.unpack_from("<II", journal, at)
        text = journal[at + 8:at + 8 + size]
        if size ^ complement != 0xFFFFFFFF or hashlib.sha256(text).digest() != journal[at + 8 + size:at + 40 + size]:
            break
        try:
            found.append((text, dict(json.loads(text))))
        except (ValueError, TypeError):
            found.append((text, {}))
        at += size + 40
    return found


def solve(journal: bytes) -> dict:
    """What a solve's journal comes to, up to its last whole frame: this is what a copy of it is held against later."""
    found = {"frames": 0, "genesis": "", "last": "", "length": 0, "session": "", "journal": sha(journal)}
    for text, frame in frames(journal):
        if not found["frames"]:
            found |= {"genesis": sha(text), "last": frame.get("start", ""), "session": frame.get("session", "")}
        if action := frame.get("transaction"):
            found |= {"last": action["post"], "length": found["length"] + 1}
        found["frames"] += 1
    return found


class Chain(Tail):
    """A file of rows that only grows. Here alone a row gets its number and its link to the line before."""

    def __init__(self, path: Path, data: bytes = b"") -> None:
        """A new file, or the one that holds this."""
        super().__init__(path, len(data), Damaged("somebody else wrote to the private record"), sync=False)
        self.whole, self.n = hashlib.sha256(data), data.count(b"\n") - 1
        self.last = sha(data[data.rfind(b"\n", 0, -1) + 1:-1]) if data else ""

    def put(self, body: dict) -> None:
        self.add({"body": body, "n": self.n + 1, "prev": self.last})

    def add(self, row: dict) -> None:
        line = canonical(row) + b"\n"
        if len(line) > LINE or self.size + len(line) > WHOLE:
            raise Broken("the private record has no room for a row")
        self.append(line)
        self.n, self.last = self.n + 1, sha(line[:-1])
        self.whole.update(line)

    def settle(self) -> None:
        """All rows so far are on the disk, also if the power fails now."""
        def sync() -> None:
            with open(self.path, "rb+") as file:
                os.fsync(file.fileno())
        retry_busy(sync)

    def seal(self) -> list:
        """The size and the digest of all that was written here, once it is on the disk."""
        self.settle()
        return [self.size, self.whole.hexdigest()]


def tail(data: bytes, since: int) -> tuple[list[dict], int]:
    """The rows of a chain from this byte on, up to where the last whole one ends. What a death leaves behind that is a part of a row, or zeros where a
    power cut kept the place of a row and not the row. If a whole line stands there, somebody else wrote it or changed the one before."""
    n, before = data.count(b"\n", 0, since) - 1, sha(data[data.rfind(b"\n", 0, since - 1) + 1:since - 1]) if since else ""
    rows, at = [], since
    while (end := data.find(b"\n", at)) >= 0:
        line = data[at:end]
        try:
            row = json.loads(line)
            follows = canonical(row) == line and (n < 0 or (row["n"], row["prev"]) == (n + 1, before))
        except (ValueError, KeyError, TypeError):
            follows = False
        if not follows:
            raise Damaged("a row of the private record does not follow the one before")
        rows += [row["body"]] if n >= 0 else []
        n, before, at = n + 1, sha(line), end + 1
    return rows, at


class Line:
    """The way from one launch of the program to the record: a pipe, whose writing `end` only this launch inherits. It is read to its end
    whatever becomes of the record, so that it never keeps the program waiting. `given` is for subprocess.Popen."""

    def __init__(self, launch: int, hear: Callable[[bytes], None]) -> None:
        read, self.end = os.pipe()
        self.launch, self.ours = launch, True
        if sys.platform == "win32":
            import msvcrt
            handle = msvcrt.get_osfhandle(self.end)
            os.set_handle_inheritable(handle, True)
            self.given = {"startupinfo": subprocess.STARTUPINFO(lpAttributeList={"handle_list": [handle]})}
        else:
            handle, self.given = self.end, {"pass_fds": (self.end,)}
        self.environment = {VARIABLE: f"{launch} {handle}"}

        def reads() -> None:
            with open(read, "rb") as rows:
                while row := rows.readline(LINE):
                    hear(row)
        self.thread = threading.Thread(target=reads, daemon=True)
        self.thread.start()

    def close(self) -> None:
        """Lets go of the driver's own hold on the writing end, so that the line ends with the program."""
        if self.ours:
            self.ours = False
            os.close(self.end)


UNHANDED = "not handed"  # to the screen, as far as the program has said
EXIT = sha(b"app.exit")  # the command by which the program closes, whoever asks for it: a press of the solver, or Windows, which has none


class Results:
    """What the program's rows say of its commits as they come: whether one is under way, or has a result that does not stand on the screen
    yet. The rows that prove a result are those that the judge asks for (`Pending` in the judge's evidence.rs). A copy has commits of its own."""

    def __init__(self) -> None:
        self.busy: set[tuple] = set()  # the dispatches that go on
        self.last: dict[int, dict] = {}  # of each program, the last commit whose result has not stood
        self.asked = False  # whether a press of the solver asked the program itself to close, and nobody else did after that

    def row(self, body: dict) -> None:
        owner, kind, number = body.get("launch"), body.get("kind"), body.get("id")
        if kind == "dispatch" and body.get("row") == EXIT and not owner >> 32:  # that of a practice copy closes the copy
            self.asked = bool(body.get("press"))
        elif kind in ("begin", "end") and body.get("work") == "dispatch":
            (self.busy.add if kind == "begin" else self.busy.discard)((owner, number))
        elif kind == "action":
            self.last[owner] = {"order": body.get("order"), "revision": None, "adopted": False, "frames": set()}
        elif kind == "stop":
            self.last.pop(owner, None)
            self.busy = {one for one in self.busy if one[0] != owner}
        elif one := self.last.get(owner):
            frame = tuple(body.get(name) for name in ("epoch", "id", "row", "frame"))
            if kind == "handed" and body.get("order") == one["order"]:
                one |= {"revision": number, "adopted": False}
            elif kind == "done" and number == one["revision"]:
                one["adopted"] = True
            elif kind == "frame" and one["adopted"] and body.get("order") == one["revision"] and body.get("actions", 0) & 1:
                one["frames"].add(frame)
            elif kind == "delivery" and frame in one["frames"]:
                del self.last[owner]

    def waits(self) -> str | None:
        """What a next action has to wait for, or None. A commit that changes nothing on the screen is never handed to it, so for one that is
        UNHANDED only time tells. That time begins when nothing is under way any more: the row of a commit comes before that of its result."""
        if self.busy:
            return "under way"
        return next((UNHANDED if one["revision"] is None else "not shown" for one in sorted(
            self.last.values(), key=lambda one: one["revision"] is None)), None)

    def forget(self) -> None:
        """Nobody waits for these any longer. A commit that lands after this one is a new one."""
        self.busy, self.last = set(), {}


class Record:
    """The record of the attempt `name`, as one driver keeps it. `evidence` is the folder of the unit's evidence, where the ends lie, apart
    from the rows; `header` holds build, fixture and unit, and `pins` what `replay` has to be told of every solve. The unit tells `begin`,
    `heard` and `close`, and the window `launch` and `exit`. The rows of the program come in a thread of their own."""

    def __init__(self, root: Path, name: str, evidence: Path, header: dict, pins: dict, world: Path, ticks: Callable[[], int] = time.perf_counter_ns) -> None:
        self.root, self.name, self.evidence, self.header, self.pins, self.world, self.ticks = root, name, evidence, header, pins, world, ticks
        self.segment, self.lock, self.lost, self.said, self.begun, self.over = 0, threading.RLock(), None, False, False, False
        self.goes_on, self.passing = False, False  # whether the unit does (`Unit`), and whether that goes past which keeps this driver from its record
        self.stream = self.choices = self.line = self.word = None
        self.copies: dict[int, dict] = {}
        self.copy_seen: set[int] = set()
        self.results = Results()
        self.launches, self.given, self.starts, self.numbers = [], {}, {}, {}
        self.looked, self.frame, self.carried, self.answering, self.received = 0, None, False, False, 0

    def safe(self, step: Callable, *given: object):
        """Whatever goes wrong with a step, the record is lost. The unit asks for that itself (`Unit.proven`): this may be the pipe's thread.
        Where a unit goes on, a disk or a program that did not do its part takes nothing from the record: this segment stays open, as after a
        driver that died, and the next driver mends it. A file that is gone, though rows stood in it, is no such fault: that contradicts them."""
        with self.lock:
            if self.lost is None:
                try:
                    return step(*given)
                except Exception as error:
                    self.lost, self.passing = fault(error), self.goes_on and isinstance(error, OSError) and not isinstance(error, ANSWERS)
        return None

    def unkept(self) -> dict | None:
        """What the evidence has to say once of a record that is lost, or of a segment that stays open."""
        if self.lost is None or self.said:
            return None
        self.said = True
        return {"state": "open" if self.passing else "lost", "segment": self.segment, "why": self.lost}

    def state(self) -> str:
        """For the unit's result: only one whole segment from its first launch to its last is a record of the attempt."""
        return "lost" if self.lost and not self.passing else "kept" if self.over and self.segment == 1 and not self.lost else "open"

    # -- its files --

    def head(self, form: str) -> dict:
        return self.header | {"attempt": sha(f"{self.name}-{self.segment}".encode()), "format": form}

    def files(self, folder: Path, segment: int | None = None) -> dict[str, Path]:
        return {"stream": folder / "stream.jsonl", "choices": folder / "choices.jsonl", "ends": self.evidence / f"ends-{segment or self.segment}.json"}

    def journals(self) -> dict[str, dict]:
        """Every solve that lies in the world now, by its folder. Nobody asks while the program runs. A copy that the program keeps in a
        solve's folder is none: no row tells of its actions, and its first frame is that of the solve that it was made from. Who goes on in
        such a copy has no proof, because no journal goes on with that opening."""
        root = far(self.world)
        folders = [path.parent for path in sorted(root.rglob(JOURNAL)) if path.is_file()]
        return {folder.relative_to(root).as_posix(): solve(read_whole(folder / JOURNAL)) for folder in folders
                if not (COPY.fullmatch(folder.name) and (folder.parent / JOURNAL).is_file())}

    def new(self) -> None:
        # The evidence knows of no segment with this number. A folder that has it was left by a driver that died or met a full disk before it could
        # say so. It is kept, under a name that is no segment's: with two of one number nobody could tell which one counts.
        for left in [*self.root.glob(f"{self.name}-{self.segment}-*")]:
            left.rename(left.with_name(f"left-{left.name}"))
        folder = self.root / f"{self.name}-{self.segment}-{secrets.token_hex(16)}"
        folder.mkdir(mode=0o700)  # for this user alone, and never one that is there already
        self.paths = self.files(folder)
        self.starts = {name: found["frames"] for name, found in self.journals().items()}
        self.stream, self.choices = Chain(self.paths["stream"]), Chain(self.paths["choices"])
        self.stream.add(self.head(STREAM))
        self.choices.add(self.head(CHOICES))
        self.write()

    def sealed(self, segment: int, left: dict, same: bool = True) -> tuple[dict, dict] | None:
        """The files of a segment and what they hold, if they are the `same` as they were `left`. Of one that went on after that only the two
        chains are compared, and only what they had by then. A file that is there and cannot be read just now says nothing, and nothing is lost by it."""
        left = {name: kept for name, kept in left.items() if same or name != "ends"}
        for folder in self.root.glob(f"{self.name}-{segment}-*"):
            paths = {name: path for name, path in self.files(folder, segment).items() if name in left}
            found = {name: read_whole(path) for name, path in paths.items() if path.is_file()}
            then = {name: data if same else data[:left[name][0]] for name, data in found.items()}
            if {name: [len(data), sha(data)] for name, data in then.items()} == left:
                return paths, found
        return None

    def gone(self, was: Before) -> str | None:
        """Why the record is lost, although nobody has written that down yet: a segment that a driver sealed is not there any more as it was."""
        for segment, (left, same) in was.segments.items():
            if not self.sealed(segment, left, same):
                self.segment, self.lost = segment, f"segment {segment} is not there any more as it was sealed"
        return self.lost

    def again(self, left: dict) -> None:
        """Goes on in the last segment."""
        there = self.sealed(self.segment, left)
        if not there or (ends := json.loads(there[1]["ends"]))["header"] != self.head(STREAM):
            raise Damaged(f"segment {self.segment} is not there any more as it was sealed")
        self.paths, self.launches = there[0], ends["launches"]
        self.stream, self.choices = (Chain(there[0][name], there[1][name]) for name in ("stream", "choices"))

    def mend(self, rows: list[dict], was: Before) -> dict:
        """Goes on in the last segment, which the driver before left open: it died, or its disk took no more. A row of the driver that is missing stands in
        the evidence, whose rows come first, and is put there again; a row that the evidence does not have contradicts it. What the program said at last
        and nobody wrote down is gone, and so is what it had counted. The launch gets the end that nobody saw, or is taken back if the program was
        never started. The answer says all that. A driver that dies in here leaves what can be mended in the same way."""
        folders = [*self.root.glob(f"{self.name}-{self.segment}-*")]
        if len(folders) != 1:
            raise Damaged(f"segment {self.segment} is not there any more")
        self.paths = self.files(folders[0])
        data = {name: read_whole(self.paths[name]) for name in ("stream", "choices")}
        ends = json.loads(read_whole(self.paths["ends"]))
        if ends["header"] != self.head(STREAM):
            raise Damaged(f"the ends of segment {self.segment} are those of another one")
        # Since the last driver took over: what it had found there, its own rows of the evidence, and what it had been counting on from.
        at = next(number for number in reversed(range(len(rows))) if rows[number]["kind"] == "record" and rows[number]["state"] in ("began", "goes on"))
        since = was.segments[self.segment][0] if self.segment in was.segments else {}
        found = {name: tail(data[name], since.get(name, [0])[0]) for name in data}
        whole = {name: rest for name, (_, rest) in found.items()}
        stream, choices = found["stream"][0], found["choices"][0]
        began = max(number for number in range(at) if rows[number]["kind"] == "began")
        here = rows[at + 1:]

        launches, number = ends["launches"], max((body["launch"] for body in stream if body["kind"] == "launch"), default=0)
        if number and len(launches) not in (number - 1, number):
            raise Damaged("the ends have other launches than the stream")
        own = [body for body in stream if number and (body["launch"] == number or copy_of(body["launch"], number))]
        if number and sum(body["kind"] == "launch" for body in stream) > sum(row["kind"] == "opening" for row in here):
            if any(body["from"] == "host" for body in own):
                raise Damaged("the program said something before the evidence had it start")
            for _ in own:  # nobody has started the program for this one
                whole["stream"] = data["stream"].rfind(b"\n", 0, whole["stream"] - 1) + 1
            launches, number, own = launches[:number - 1], 0, []

        def cut(name: str) -> None:
            with open(self.paths[name], "rb+") as file:
                file.truncate(whole[name])
        for name in data:
            if whole[name] != len(data[name]):
                retry_busy(lambda name=name: cut(name))
        self.launches = launches
        self.stream, self.choices = (Chain(self.paths[name], data[name][:whole[name]]) for name in ("stream", "choices"))
        given = {"stream": own, "choices": [body for body in choices if body["launch"] == number]}
        self.given = {name: {"rows": len(mine), "last": sha(canonical(mine[-1])) if mine else ""} for name, of in given.items()
                      for mine in [[body for body in of if body["from"] == "driver"]]}
        latest = max((body["at"] for of in given.values() for body in of), default=0)  # nothing that is put there now came before this

        told: list[tuple[str, dict]] = []
        self.numbers = Before(rows[:began], goes_on=self.goes_on).numbers
        for row in here:
            self.saw(row["kind"], row["n"], row, lambda file, kind, **fields: told.append((kind, fields)))
        self.looked, self.frame, self.carried, self.answering, self.received = 0, None, False, False, 0  # as for each driver that begins
        self.numbers = was.numbers
        if [(body["kind"], {name: body[name] for name in body if name not in ("at", "from", "kind", "launch", "seq")}) for body in choices] != told[:len(choices)]:
            raise Damaged("the private record tells of something else than the evidence")
        missing = told[len(choices):]
        if missing and not number:
            raise Damaged("the evidence tells of a program that the private record does not know")
        if number > len(launches):
            launches.append({"nonce": own[0]["nonce"], "overlay": customised(self.world)})
        for kind, fields in missing:
            self.put("choices", kind, at=latest, **fields)
        ended = [body["code"] for body in own if body["kind"] == "exit"]
        if number and not ended:  # the evidence may have the code still: then only the disk did not take this row
            last = max(at_ for at_, row in enumerate(here) if row["kind"] == "opening")
            ended = [*(row["code"] for row in here[last:] if row["kind"] in ("exit", "closed")), None]
            self.put("stream", "exit", at=latest, code=ended[0])
        if number and (launches[-1].get("rows"), launches[-1].get("last")) != (self.stream.n, self.stream.last):
            self.word, self.copies = None, {}
            self.copy_seen = {body["id"] if body["kind"] == "copy" else body["launch"] for body in own if body["kind"] == "copy" or body["launch"] != number}
            launches[-1] |= self.ended(ended[0])
        self.write()
        size = self.paths["ends"].stat().st_size
        return {"cut": {name: len(data[name]) - whole[name] for name in data}, "added": len(missing),
                "files": {"stream": self.stream.seal(), "choices": self.choices.seal(), "ends": [size, sha(read_whole(self.paths["ends"]))]}}

    def write(self) -> list[str]:
        """The ends as they are now, and the folders of the solves in their order. What they count is on the disk before they are."""
        self.stream.settle()
        self.choices.settle()
        if other := foreign(self.world, (self.pins["identity"], self.pins["jumble"])):
            raise Damaged(f"{len(other)} solves are of another model than the program's")
        journals = self.journals()
        replaced(self.paths["ends"], {"format": ENDS, "header": self.head(STREAM), "launches": self.launches, "solves": [
            self.pins | found | {"start": self.starts.get(name, 0)} for name, found in journals.items()]})
        return list(journals)

    # -- what the unit tells --

    def begin(self, rows: list[dict]) -> dict:
        """Goes on with the last segment, and mends it before if it was left open, or begins the first. `rows` is the evidence before this driver.
        The answer is what the evidence has to say of it."""
        was = Before(rows, goes_on=self.goes_on)  # it counts as the unit does, or the two would not agree at the end
        self.numbers, self.segment, self.starts, self.begun = was.numbers, was.segment, was.starts, True
        mended = None
        if was.resumes:
            self.safe(self.again, was.segments[was.segment][0])
        elif self.goes_on and self.segment:
            mended = self.safe(self.mend, rows, was)
        else:
            self.segment += 1
            self.safe(self.new)
            if self.passing:  # it never began, and the next one has its number: this says nothing of the segment before it
                self.segment -= 1
                return self.unkept() | {"segment": 0}
        return self.unkept() or {"state": "goes on" if was.resumes or mended else "began", "segment": self.segment, "starts": self.starts} | (
            {"mended": mended} if mended else {})

    def heard(self, kind: str, n: int, fields: dict) -> dict | None:
        """Hears of each row of the evidence, and answers once that the record is lost. Nothing comes after a unit's result."""
        if self.begun and not self.over:
            self.safe(self.saw, kind, n, fields)
        return self.unkept() if kind != "result" else None

    def saw(self, kind: str, n: int, fields: dict, put: Callable | None = None) -> None:
        """Writes down what the private record has of this row, or hands it to `put`."""
        numbers, live, put = self.numbers, put is None, put or self.put
        if kind == "seen":
            numbers["looks"], self.looked = numbers["looks"] + 1, n
            put("choices", "look", look=numbers["looks"], frame=fields["frame"], previews=fields["previews"], row=n)
        elif kind == "told" and fields["frame"]:
            if fields["seen"] != self.looked:
                raise Damaged("another picture was handed over than the last one that was taken")
            numbers["deliveries"], self.frame, self.carried = numbers["deliveries"] + 1, fields["frame"], not self.answering
            put("choices", "delivery", delivery=numbers["deliveries"], look=numbers["looks"], row=n)
            if live:  # so a power cut takes no more than what came of the solver's next reply
                self.stream.settle()
                self.choices.settle()
        elif kind == "asked":
            self.carried = self.carried or fields["picture"] == self.frame
        elif kind == "client" and fields["report"].get("type") == "user":  # serve.py put each picture's digest in its place
            self.carried = self.carried or f'"data": "{self.frame}"' in json.dumps(fields["report"])
        elif kind == "decision":
            numbers["decisions"], self.answering = numbers["decisions"] + 1, fields["what"] == "call"
            self.received = numbers["deliveries"] if self.carried else self.received
            put("choices", "decision", decision=numbers["decisions"], delivery=self.received, handed=numbers["deliveries"], row=n)
        elif kind == "input":
            numbers["presses"] += 1
            put("choices", "press", press=numbers["presses"], decision=numbers["decisions"], row=n)
        elif kind == "became":
            put("choices", "pressed", press=numbers["presses"], events=len(fields["events"]),
                     outcome={DONE: "done", NOTHING: "undone"}.get(fields["outcome"], "unknown"))
        elif kind == "left out":
            put("choices", "dropped", decision=numbers["decisions"], actions=len(fields["actions"]), row=n)

    def close(self, used: dict) -> dict | None:
        """Closes the segment once the program has ended. `used` is what the unit counted by itself. The answer is for the evidence."""
        if not self.begun:  # a driver that only writes down the end of the unit
            return self.unkept() if self.lost else {"state": "open", "segment": 0}
        self.exit(None)  # of a launch whose end nobody saw
        done = self.safe(self.closed, used)
        self.over = True
        return done or self.unkept()

    def closed(self, used: dict) -> dict:
        if (self.numbers["decisions"], self.numbers["presses"]) != (used["decisions"], used["actions"]):
            raise Damaged("the unit counted other decisions or actions than the private record")
        solves, ends = self.write(), read_whole(self.paths["ends"])
        # From the ends themselves, and in this one place: it does not matter whether the driver died, the program or both, nor who wrote them.
        unseen = [number for number, one in enumerate(self.launches, 1) if one["exit"] is None or None in one["works"].values()]
        return {"state": "kept", "segment": self.segment, "counts": self.numbers, "solves": solves, "unseen": unseen,
                "files": {"stream": self.stream.seal(), "choices": self.choices.seal(), "ends": [len(ends), sha(ends)]}}

    # -- what the window tells --

    def put(self, file: str, kind: str, at: int | None = None, **fields: object) -> None:
        """A row of the driver. It is counted here, before the file has it."""
        given = self.given[file]
        body = fit({"at": self.ticks() if at is None else at, "from": "driver", "kind": kind, "launch": len(self.launches), "seq": given["rows"] + 1, **fields})
        given |= {"rows": given["rows"] + 1, "last": sha(canonical(body))}
        getattr(self, file).put(body)

    def launch(self) -> Line | None:
        """The program is about to start: what it gets for the record, or None if there is no record any more."""
        return self.safe(self.launched)

    def launched(self) -> Line:
        self.given, self.word, self.copies, self.copy_seen = {file: {"rows": 0, "last": ""} for file in ("stream", "choices")}, None, {}, set()
        self.launches.append({"nonce": secrets.token_hex(32), "overlay": customised(self.world)} | self.ended(None))
        self.results = Results()
        self.put("stream", "launch", nonce=self.launches[-1]["nonce"])
        self.write()  # so a driver that dies has said that this launch was
        self.line = Line(len(self.launches), lambda line: self.safe(self.handed, line))
        return self.line

    def handed(self, line: bytes) -> None:
        """A line of the program or its practice copy: a row, or last of all what it counted itself, which goes into the ends."""
        if not line.endswith(b"\n") and len(line) < LINE:
            raise Broken("the program ended in the middle of a row")
        body = json.loads(line)
        if canonical(body) + b"\n" != line:
            raise Damaged("the program handed over something else than a row")
        parent = len(self.launches)
        if set(body) in ({"last", "rows", "works"}, {"last", "launch", "rows", "works"}):
            if type(body.get("works")) is not dict:
                raise Damaged("the program handed over something else than a row")
            fit({name: value for name, value in body.items() if name != "works"} | body["works"])
            owner = body.get("launch", parent)
            if owner == parent:
                if self.word:
                    raise Damaged("the program handed over something else than a row")
                self.word = body
            elif copy_of(owner, parent):
                if owner in self.copies:
                    raise Damaged("the program handed over something else than a row")
                self.copy_seen.add(owner)
                self.copies[owner] = body
            else:
                raise Damaged("the program handed over a row that is not its own")
            return
        owner = body.get("launch")
        if body.get("from") != "host":
            raise Damaged("the program handed over a row that is not its own")
        if owner == parent:
            if self.word:
                raise Damaged("the program handed over something else than a row")
            if body.get("kind") == "copy":
                if not copy_of(body.get("id"), parent):
                    raise Damaged("the program handed over a row that is not its own")
                self.copy_seen.add(body["id"])
        elif copy_of(owner, parent):
            if owner in self.copies:
                raise Damaged("the program handed over something else than a row")
            self.copy_seen.add(owner)
        else:
            raise Damaged("the program handed over a row that is not its own")
        self.stream.put(fit(body))
        self.results.row(body)

    def waits(self) -> str | None:
        """What the program's last commits still wait for (`Results.waits`). A lost record asks for nothing."""
        with self.lock:
            return None if self.lost is not None else self.results.waits()

    def forget(self) -> None:
        with self.lock:
            self.results.forget()

    def asked(self) -> bool:
        """Whether the program that has just ended says that a press of the solver closed it. What it said last may still be on its way."""
        if self.line:
            self.line.thread.join(WAIT)
        with self.lock:
            return self.results.asked

    def ended(self, code: int | None) -> dict:
        """The end of a launch, as far as anybody counted it. A program that was killed has said nothing of itself."""
        empty = {"rows": 0, "last": "", "works": dict.fromkeys(WORKS)}
        word = self.word or empty
        out = {"exit": code, "rows": self.stream.n, "last": self.stream.last, "works": word["works"],
               "producers": {"driver": dict(self.given["stream"]), "host": {name: word[name] for name in ("rows", "last")}}}
        if self.copy_seen:
            out["copies"] = [{"launch": cl, "rows": (w := self.copies.get(cl) or empty)["rows"], "last": w["last"], "works": w["works"]}
                             for cl in sorted(self.copy_seen)]
        return out

    def exit(self, code: int | None) -> None:
        """The program has ended with this code."""
        line, self.line = self.line, None
        if line:
            line.close()
            line.thread.join(WAIT)
            self.safe(self.exited, code, line.thread.is_alive())

    def exited(self, code: int | None, waits: bool) -> None:
        if waits:
            raise Broken("the program has ended, and its line has not")
        self.put("stream", "exit", code=code)
        self.launches[-1] |= self.ended(code)
        self.write()
