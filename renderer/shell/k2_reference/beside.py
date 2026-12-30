"""What the rehearsal (rehearse.py) holds a step beside the solve against. A practice copy is another process, with a window, a journal
and rows of its own. A research session is held by the solve's own process, and its rows name it. Whatever a step is told by has to come
from its own place and from its own time, and the solve stays as it was left until somebody goes back to it. Standard library only.
"""
from __future__ import annotations

import hashlib
from pathlib import Path

import private_record
import record

COPY, RESEARCH = "practice", "research"  # a step's `in`
OPENS, STAYS, BACK = "opens", "stays", "back"
OPEN = "research.open"  # the host's row for the opening of a research session
IMPORT, CHECK, REPORT, AGAIN = "research.archive.import", "research.check.run", "research.check.report", "research.run.reproduce"
FILES = {IMPORT: ("manifest", "members"), CHECK: ("certificate", "inputs")}  # the arguments that name what a command reads
GOOD = {CHECK: "a pass", REPORT: "a pass", AGAIN: "the same answer"}  # what the first number of their ends says
SOLVE = "session"
LAYOUT = "workspace"  # the kind of a journal's entry that moves panes and nothing of the solve


class Wrong(Exception):
    """Why a step failed."""


def sha(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def hosts(rows: list[dict]) -> list[dict]:
    return [row["body"] for row in rows if row["body"].get("from") == "host"]


def owner(body: dict) -> int:
    return body.get("launch") or 0


def of(bodies: list[dict], launch: int | None) -> list[dict]:
    """The rows of one practice copy, or those of the solve's own process: never both."""
    return [body for body in bodies if (owner(body) == launch if launch else not owner(body) >> 32)]


def places(steps: list[dict]) -> dict[str, tuple[str, str]]:
    """Where each step is played, and whether it opens that place, stays there or leaves it for the solve."""
    found, at = {}, ""
    for step in steps:
        now = step.get("in", "")
        found[step["id"]] = (now, STAYS if now == at else OPENS) if now else (at, BACK) if at else ("", "")
        at = now
    return found


def at_work(rows: list[dict]) -> bool:
    """Whether anybody began something in these rows and has not told its end: a job, a research command, a copy that comes or goes."""
    bodies = hosts(rows)
    told = {(owner(b), b["kind"], b.get("opening"), b.get("id")) for b in bodies if b["kind"] in ("rend", "rclose")}
    jobs = {(owner(b), b["kind"], b.get("id")) for b in bodies if b.get("work") == "job"}
    kinds = {(owner(b), b["kind"]) for b in bodies}
    return (any(kind == "begin" and (who, "end", number) not in jobs for who, kind, number in jobs)
            or any(b["kind"] == "rbegin" and (owner(b), "rend", b["opening"], b["id"]) not in told
                   and (owner(b), "rclose", b["opening"], None) not in told for b in bodies)
            or any(b["kind"] == "copy" and (b["id"], "opening") not in kinds for b in bodies)
            or any(kind == "closing" and who >> 32 and (who, "stop") not in kinds for who, kind in kinds))


def last_end(rows: list[dict]) -> int:
    """When the last of what goes on beside the window ended in these rows: an older picture cannot show it."""
    return max((b["at"] for b in hosts(rows) if b["kind"] in ("rend", "rclose") or b["kind"] == "end" and b.get("work") == "job"
                or b["kind"] in ("opening", "stop") and owner(b) >> 32), default=0)


def left(world: Path) -> dict:
    """What has to be the same of the solve while somebody works beside it: its state and all its entries, but for those of the layout,
    which are written a moment after the panes moved."""
    journal = world / SOLVE / record.JOURNAL
    if not journal.is_file():
        return {}
    data = journal.read_bytes()
    entries = [private_record.sha(text) for text, frame in private_record.frames(data) if frame.get("transaction", {}).get("kind", LAYOUT) != LAYOUT]
    return {name: value for name, value in private_record.solve(data).items() if name in ("genesis", "session", "last")} | {"entries": entries}


def journals(world: Path) -> dict[str, dict]:
    """What the solve's journal and those of its practice copies come to, by the names of their folders."""
    return {folder.name: private_record.solve((folder / record.JOURNAL).read_bytes()) for folder in sorted(world.glob(SOLVE + "*"))
            if (folder / record.JOURNAL).is_file()}


class Beside:
    """Follows a script through the places beside the solve."""

    def __init__(self, world: Path, operands: dict | None = None) -> None:
        self.world, self.operands = world, operands or {}
        self.launch = 0  # the copy's process
        self.genesis = ""  # the first frame of its journal
        self.opening = 0  # the research session
        self.check: dict = {}  # the run that the check made, and when it began and ended
        self.left: dict = {}  # the solve when it was left
        self.looks: list[dict] = []  # the pictures of the steps so far

    def folder(self) -> str:
        """The copy's folder: the one whose journal begins with the frame that the copy itself told."""
        return next((name for name, found in journals(self.world).items() if name != SOLVE and found["genesis"] == self.genesis), "")

    def ready(self, place: str, turn: str, seen: list[dict]) -> str | None:
        """Why nothing may be pressed now: the window that was seen last is not the one that the step is about."""
        copy = place == COPY and turn != OPENS
        if (bool(seen) and seen[-1].get("copy") is True) != copy:
            return "the practice copy is not the window in front" if copy else "a practice copy stands in front of the solve"
        return None

    def before(self, turn: str) -> None:
        if turn == OPENS:
            self.left = left(self.world)

    def after(self, place: str, turn: str, step: dict, rows: list[dict], first: int, since: int, seen: list[dict]) -> str:
        """Holds a step that was played against the record; the answer says what it was held against, or nothing where its command has still
        to be looked for among the rows of `launch`. `rows` are all that there are, `first` is the first one of the step and `since` the
        moment of the picture before it: a row that came late belongs to the step before."""
        every = hosts(rows)
        fresh = [b for b in hosts(rows[first:]) if b.get("at", 0) >= since]
        self.looks += seen
        if place and left(self.world) != self.left:
            raise Wrong("the solve did not stay as it was left")
        if place == COPY:
            return self.copied(turn, every, fresh, seen)
        if any(owner(b) >> 32 for b in fresh):
            raise Wrong("a practice copy wrote rows in a step that is not its own")
        if place == RESEARCH:
            return self.researched(turn, step, every, fresh)
        return ""

    # -- the practice copy --

    def copied(self, turn: str, every: list[dict], fresh: list[dict], seen: list[dict]) -> str:
        if turn == OPENS:
            told = [b["id"] for b in of(fresh, None) if b["kind"] == "copy"]
            if len(told) != 1:
                raise Wrong(f"the program told of {len(told)} new practice copies")
            self.launch = told[0]
            self.genesis = next((b["genesis"] for b in of(every, self.launch) if b["kind"] == "opening"), "")
            if not self.genesis or not self.folder():
                raise Wrong("the practice copy opened no session of its own")
        kinds = [b["kind"] for b in of(every, self.launch)]
        if any(owner(b) >> 32 and owner(b) != self.launch for b in fresh):
            raise Wrong("another practice copy wrote rows")
        if turn != OPENS and any(b["kind"] in ("press", "dispatch", "action", "copy") for b in of(fresh, None)):
            raise Wrong("the solve's own window took a part in a step of its practice copy")
        if turn == BACK:
            stops = [b for b in of(fresh, self.launch) if b["kind"] == "stop"]
            if not stops or "closing" not in kinds:
                raise Wrong("the practice copy did not say that it closed")
            if stops[-1].get("lost") != 0:
                raise Wrong("the practice copy lost rows")
            if seen and seen[-1].get("copy"):
                raise Wrong("the practice copy still stands in front")
            return "the practice copy closed, and the solve stands in front as it was left"
        if "closing" in kinds or "stop" in kinds:
            raise Wrong("the practice copy has ended")
        if not seen or not all(one.get("copy") is True for one in (seen[-1:] if turn == OPENS else seen)):
            raise Wrong("the practice copy is not the window in front")
        return ""

    def entered(self, rows: list[dict], first: int, before: dict, after: dict) -> None:
        """The entries that the copy told in a step are those that its journal got."""
        told = [(b["order"], b["state"]) for b in of(hosts(rows[first:]), self.launch) if b["kind"] == "action"]
        if len(told) != after["length"] - before["length"] or told and told[-1] != (after["length"], after["last"]):
            raise Wrong("the practice copy's journal does not hold what the copy told")

    def drawn(self, rows: list[dict], first: int) -> int:
        """When a whole preview that the copy told in the step first stood in a frame of it that went onto the screen, or 0."""
        fresh = of(hosts(rows[first:]), self.launch)
        told = {b["id"] for b in fresh if b["kind"] == "previews"}
        went = {(b["epoch"], b["id"], b["row"], b["frame"]) for b in fresh if b["kind"] == "delivery"}
        return min((b["at"] for b in fresh if b["kind"] == "frame" and b.get("previews") in told and (b["epoch"], b["id"], b["row"], b["frame"]) in went), default=0)

    # -- the research session --

    def named(self, step: dict) -> set[str]:
        """The digests of the files that the step's operands name, as they lie in the solve's folder."""
        paths = []
        for name in FILES[step["command"]]:
            value = self.operands[step["arguments"][name]["operand"]]["value"]
            paths += value.values() if isinstance(value, dict) else value if isinstance(value, list) else [value]
        try:
            return {record.sha((self.world / "files" / path).read_bytes()) for path in paths}
        except OSError:
            raise Wrong("a file that the step names is not there") from None

    def ended(self, fresh: list[dict], every: list[dict], row: str, wanted: str = "completed") -> tuple[dict, dict]:
        """The newest command of this kind that was begun in the step, and its end, which has to be the wanted one."""
        begun = [b for b in fresh if b["kind"] == "rbegin" and b["opening"] == self.opening and b["row"] == sha(row)]
        if not begun:
            raise Wrong(f"the research session began no {row}")
        end = next((b for b in every if b["kind"] == "rend" and (b["opening"], b["id"]) == (self.opening, begun[-1]["id"])), None)
        if end is None:
            raise Wrong(f"the research session told no end of {row}")
        if end["fate"] != wanted:
            raise Wrong(f"{row} ended as {end['fate']}")
        return begun[-1], end

    def researched(self, turn: str, step: dict, every: list[dict], fresh: list[dict]) -> str:
        command, outcome = step.get("command"), (step.get("expect") or {}).get("outcome", "done")
        if turn == OPENS:
            told = [b["opening"] for b in fresh if b["kind"] == "ropen"]
            if len(told) != 1:
                raise Wrong(f"the program told of {len(told)} new research sessions")
            self.opening = told[0]
            self.ended(fresh, every, OPEN)
        closed = any(b["kind"] == "rclose" and b["opening"] == self.opening for b in every)
        if turn == BACK:
            if not closed:
                raise Wrong("the research session was not closed")
            return "the research session closed, and the solve stands as it was left"
        if closed:
            raise Wrong("the research session has closed")
        if turn == OPENS:
            return "a research session opened beside the solve"
        if command is None:  # something to look at while the check runs
            began, ended = self.check.get("began", 0), self.check.get("ended", 0)
            if not any(began <= one["capture"][0] and one["capture"][1] <= ended for one in self.looks if one.get("capture")):
                raise Wrong("no picture was taken while the check ran")
            return ""
        begun, end = self.ended(fresh, every, command, "completed" if outcome == "done" else outcome)
        if outcome != "done":
            return f"the research session told {command} as {outcome}"
        if command in GOOD and end["order"] != 1:
            raise Wrong(f"{command} did not end in {GOOD[command]}")
        files = {b["state"] for b in every if b["kind"] == "rfile" and (b["opening"], b["id"]) == (self.opening, begun["id"])}
        if command in FILES and files != self.named(step):
            raise Wrong(f"{command} did not read the files that the step names")
        if command == CHECK:
            self.check = {"run": end["last"], "began": begun["at"], "ended": end["at"]}
        elif command in GOOD and end["last"] != self.check.get("run"):
            raise Wrong(f"{command} is about another run")
        elif command not in GOOD and not end["actions"]:
            raise Wrong(f"{command} found nothing")
        if command == REPORT and not any(b["kind"] == "rread" and b["opening"] == self.opening and b["row"] == sha(REPORT)
                                         and (b["last"], b["look"]) == (end["last"], 0) for b in fresh):
            raise Wrong("the window did not show the report")
        return f"the research session completed {command}"
