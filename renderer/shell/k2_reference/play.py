"""Plays one unit, or goes on with a paused one, as its file says: first the entry, the free time without a task on a copy of the same
session, and then the task. When a long unit goes on, the entry comes again.

    python -B renderer/shell/k2_reference/play.py seal RUN PROGRAM
    python -B renderer/shell/k2_reference/play.py UNIT.json
    python -B renderer/shell/k2_reference/play.py imported REPORT...

`seal` comes once before the first unit of a run: it writes down every file of the program's folder with its size and digest, beside
the ledger, which holds the digest of this list from then on. The folder is compared with the list before the first start of a unit, and
after the entry and the task have closed the program. A file that is changed, new or gone stops the run. The seal also holds what the
program is by its own files (facts.py), and the graphics card and the screen of this machine, which the person reads in the answer. Every
start is held against all of it before its first picture. The formal runs are `run1` with its later part `run1b`, and `run2`, and the seal says whether it is one of them;
no other name begins with "run". The program's folder gets the file `run.json` with the name, so that no unit plays another run's program.

`imported` reads the reports of `c600-k2-judge replay` for a unit's solves and names each action that used a macro from another person's file:
a unit of a formal run that has one is not passed. It ends with 0 only if every action says that it has none.

The file lies in the unit's own folder, outside of every checkout and of the program's reach. The evidence (`entry-1` and `evidence`)
go beside it, and the entry's world and the client's folders beside the unit's world, whose path names nobody. The ledger of spend.py has
to be there for every unit, because it holds the marks of the evidence. The file holds:

    unit          the name, <run>/<task>/<number>
    channel       "paid" (M3 alone, with ANTHROPIC_API_KEY in the environment) or "subscription"
    long          whether the unit may be paused: Ctrl+C asks for it, and a second one does not wait for the next decision
    start         the folder that fixtures.py wrote
    world         the folder in which the program runs, empty before the unit begins
    program       the program's folder: one product build, the engine, and in `overlay` the run's customisations if it has any
    command       how the program starts, with a file of its own folder first and with `{events}/godot.log` for its log, and in `environment`
                  what it needs besides what surroundings.py and this file (`Parts.unit`) give it. No path in it leads out of the folders below
    safe          whether the program starts in safe mode, and else with the run's customisations
    ready         what the program has to say of itself: session and services. Its build is the seal's
    private       the list of the person's private texts (surroundings.py)
    client        the command of Claude Code, and in `login` the folder with the sign-in made for these runs (subscription). It lies
                  outside of the person's home folder, whose path names the person: the client's environment holds the path
    words         for a trial alone, if it has it: "run2" gives it that run's words and limits, and else it has those of run 1 (check.py, of_run)
    limits        for a trial alone, if it has it: its own limits
    record        for a unit with a private record (private_record.py), which every unit of a formal run has: its `folder`, which is there
                  already and lies apart from the unit's folder, from the one that holds the world, and from program, start, login and
                  this checkout. What c600-k2-judge has to be told of the build comes from the seal. The result says in `record` whether
                  it was `kept`; a unit that loses it ends, also if a sealed part of it is gone when the unit wants to go on, and after
                  an entry that lost it no task begins. For a long unit it is lost only if it contradicts itself

`{world}`, `{program}` and `{events}` stand in command and environment for the folders; each start of the program has a new folder
{events}, into which the program writes `ready.json` (driver.READY) once it takes input. The program's window opens on this
desktop and gets real input: nobody uses the machine while a unit plays.

A long unit ends for four reasons alone (driver.ENDS). Everything else is a pause ("class": "paused"), and the same command goes on with it. The file
`starts.json` beside the unit's file counts the starts in a row that brought no new decision (`starts` in the answer): from the fifth on a person has
to look, and also after a fault that would stop a run of short units (`stops_run`). The unit can still go on. What went wrong beside an end stands in
`beside`.

Exit 0 if the unit finished or rests, 1 if it ended otherwise or a private record that it has is not whole, 2 if the run stops with it or a person
has to look.
Standard library only.
"""
from __future__ import annotations

import itertools
import json
import os
import re
import shutil
import signal
import sys
import time
from pathlib import Path
from typing import Callable

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import cards  # noqa: E402
import check  # noqa: E402
import facts  # noqa: E402
import fixtures  # noqa: E402
import paid  # noqa: E402
import private_record  # noqa: E402
import record  # noqa: E402
import serve  # noqa: E402
import spend  # noqa: E402
import surroundings  # noqa: E402
import window  # noqa: E402
from driver import ENTRY, LASTING, PROGRAM, STARTS, UNPROVEN, Before, Ended, Steady, Stop, Unit, bereft, fault  # noqa: E402

KEY = "ANTHROPIC_API_KEY"
PAID = "M3"  # the one task that costs money (owner, 28 December 2026)
SEAL = "m600-k2-program/2"  # the format of the list of a program's files
NAMED = "run.json"  # in the program's folder: the run that it belongs to
SHOWN = ("width", "height", "dpi")  # of the screen, what has to stay as it was sealed; how often it draws a laptop changes by itself
FIELDS = {"unit": str, "channel": str, "long": bool, "start": str, "world": str, "program": str, "command": list,
          "environment": dict, "safe": bool, "ready": dict, "private": str, "client": list, "login": str}
LOG = "{events}/godot.log"
REST = "rest"  # a file of this name beside the unit's file asks a long unit for a pause, as Ctrl+C does
OURS = ("M600_UNIT", "M600_EVENTS_DIR", "M600_SESSION_DIR", "M600_OVERLAY_DIR", "M600_SAFE_MODE", "M600_BUILD_IDENTITY")  # nobody else sets these
OUT = re.compile(r"[a-z]:|[\\/]|(.*[\\/])?\.\.([\\/]|$)", re.I)  # how a path begins that leaves the unit's folders, or steps out of them
# What keeps the client from any tool, connector or page of its own, from asking for ours one by one, and from cutting off an answer
# with a picture; and then from telling the solver of the machine, the date, notes and memories. The names stand in the client's file;
# what they do is not shown yet, and none was found there for the account's address (packet.md, section 2).
CLIENT = {"ENABLE_TOOL_SEARCH": "false", "ENABLE_CLAUDEAI_MCP_SERVERS": "false", "MAX_MCP_OUTPUT_TOKENS": "200000"} | {
    f"CLAUDE_CODE_DISABLE_{name}": "1" for name in (
        "ARTIFACT", "NONSTREAMING_FALLBACK", "ENVIRONMENT_INFO", "CURRENT_DATE", "CLAUDE_MDS", "AUTO_MEMORY", "ORG_MEMORY",
        "GIT_INSTRUCTIONS", "BUNDLED_SKILLS", "POLICY_SKILLS")}


def keyed() -> bool:
    """Whether there is a key that can pay for a request. Nobody says more of it."""
    return paid.usable(os.environ.get(KEY, ""))


def read(path: Path, way: str | None = None) -> tuple[dict, dict, dict]:
    """The unit's file, its task and the record of its start state, if they hold what they have to. `way` is how this start of a long unit plays it, if
    not as its file says: over the API, while the subscription's quota is used up."""
    config = check.load(path)
    kept = config.get("record")
    allowed = FIELDS | {name: kind for name, kind in (("record", dict), ("limits", dict), ("words", str)) if name in config}
    if {name: type(value) for name, value in config.items()} != allowed \
            or kept is not None and {name: type(value) for name, value in kept.items()} != private_record.OPTION \
            or config["channel"] not in ("paid", "subscription", "script") or not (named := spend.UNIT.fullmatch(config["unit"])):
        raise Stop("fixture", "the unit's file does not hold what it has to")
    is_rehearse = config["unit"].startswith("rehearse/")
    if (config["channel"] == "script") != is_rehearse or config["channel"] == "script" and config["long"]:
        raise Stop("fixture", "channel script is only for short rehearse/<task>/<n> units")
    run = named_run(config["unit"])
    if run in spend.FORMAL and not kept:
        raise Stop("fixture", "a unit of a formal run has a private record: its file has to name the folder in `record`")
    is_long = named[1] in check.LONG_IDS
    if run in spend.PART_OF and not is_long:
        raise Stop("fixture", f"{run} is the later part of {spend.PART_OF[run]} and has its long units only")
    if is_long and config["channel"] != "subscription":
        raise Stop("fixture", f"{named[1]} uses the subscription channel only; paid is refused")
    if way not in (None, config["channel"], paid.PAID) or way == paid.PAID != config["channel"] and (not is_long or run in spend.NEVER_CARRIED):
        raise Stop("fixture", f"{config['unit']} is not played that way")
    if config["channel"] == "paid" and named[1] != PAID:
        raise Stop("fixture", f"{named[1]} uses the subscription channel: {PAID} alone is paid")
    if config["long"] != is_long:
        raise Stop("fixture", f"`long` must be {'true' if is_long else 'false'} for {named[1]}")
    if {name: type(value) for name, value in config["ready"].items()} != {"session": str, "services": list}:
        raise Stop("fixture", "`ready` holds the session and the services, and the build is the seal's")
    whole = spend.PART_OF.get(run, run)
    words = whole if whole in check.LONG_RUNS else config.get("words", "run1")
    if words not in check.LONG_RUNS or "words" in config and run in spend.FORMAL:
        raise Stop("fixture", "`words` names the formal run whose words and limits a trial has, and a unit of such a run has its own")
    file = (HERE / ("long_units.json" if is_long else "tasks.json")).read_bytes()
    pool = check.load_long(run=words) if is_long else check.of_run(json.loads(file), words)
    task = next((task for task in pool["tasks"] if task["id"] == named[1]), None)
    if task is None or not all(Path(config[name]).is_absolute() for name in ("start", "world", "program")):
        raise Stop("fixture", "there is no such task, or a folder has no whole path")
    task = task | {"text": {"tasks": pool["version"], "tasks_digest": record.sha(file)}}  # which words the solver gets, for the judge, who knows the same file
    if any((Path(config["start"]) / name).exists() for one in fixtures.EJ_HIDDEN for name in (one, f"{one}.json")):
        raise Stop("fixture", "the folder of the start state holds a hidden one too: a unit gets a folder without it (unit.py)")
    if "limits" in config:
        if run in spend.FORMAL:
            raise Stop("fixture", "only a trial unit may give limits of its own")
        given_limits = config["limits"]
        if list(given_limits) != ["decisions", "actions", "minutes"] or not all(type(n) is int and n > 0 for n in given_limits.values()):
            raise Stop("fixture", "trial limits must give positive whole decisions, actions and minutes")
        task = task | {"limits": given_limits}
    others = is_long and run in spend.FORMAL and whole != pool.get("run")  # the limits in the file are those of the other formal run
    open_fields = [name for name, value in task["limits"].items() if value is None or others]
    if whole == "run1" and "orbits" in task and task["orbits"] is None:
        open_fields.append("orbits")
    if open_fields:
        raise Stop("fixture", f"{task['id']} cannot start: open {', '.join(open_fields)} must be decided by the owner")
    if not config["command"] or not str(config["command"][0]).startswith("{program}/") or ".." in Path(config["command"][0]).parts:
        raise Stop("fixture", "the command does not start a file of the program's folder")
    given = {name.upper(): str(value) for name, value in config["environment"].items()}
    led = [*map(str, config["command"][1:]), *(value for name, value in given.items() if name.startswith("M600_"))]
    if LOG not in config["command"] or given.keys() & {*OURS, private_record.VARIABLE} or any(map(OUT.match, led)):
        raise Stop("fixture", f"the command does not write {LOG}, a path leads out of the unit's folders, or the environment sets one of {', '.join(OURS)}")
    if paid.PAID in (config["channel"], way) and not keyed():
        raise Stop("fixture", f"{KEY} is not set, or it is not one line of printable ASCII characters without spaces and quotation marks")
    if config["channel"] == "subscription":
        surroundings.signed(Path(config["login"]))
    if kept:
        reached = [path.parent, Path(config["world"]).parent, check.ROOT, *(Path(config[name]) for name in ("program", "start", "login") if config[name])]
        kept["folder"] = str(private_record.apart(Path(kept["folder"]), reached))
    start_id = task.get("start", task["id"])
    state = check.load(Path(config["start"]) / f"{start_id}.json")
    if state.get("task") != start_id:
        raise Stop("fixture", "the record of the start state is not for this task")
    practice = state.get("practice_fixture")  # the program opens it inside the unit's own copy, and it has to be part of that
    if practice and not (practice.startswith(f"{start_id}/") and ".." not in Path(practice).parts
                         and (Path(config["start"]) / practice).is_file()):
        raise Stop("fixture", "the practice copy does not lie in the start state")
    return config, task, state


def named_run(name: str) -> str:
    try:
        return spend.run_of(name)
    except spend.Refused:
        raise Stop("fixture", f"this is no name of a run: the formal ones are {', '.join(spend.FORMAL)}, and no other begins with 'run'") from None


def seal(run: str, program: Path, api=None, card: str | None = None, judge: Path | None = None) -> dict:
    """Writes down once for a run what files its program has, what it is, and on which card and screen it runs. Until the mark is there too,
    nothing is sealed, and it can be done again. `card` is the one that the program draws with, if somebody has tried it (start.py): in a laptop the
    screen can hang on another one. Without that it is the screen's. `judge` is the one that says what the units are worth: with another kernel nothing is sealed."""
    if not spend.UNIT.fullmatch(f"{run}/M1/1") or not program.is_absolute():
        raise Stop("fixture", "this is no name of a run, or the folder has no whole path")
    named_run(run)
    place, mark = (spend.LEDGER.with_name(folder) / name for folder, name in (("programs", f"{run}.json"), ("units", f"{run}.program.json")))
    with spend.locked(spend.LEDGER.with_name("driver"), 0):
        spend.Ledger().carry()
        if mark.exists():
            raise Stop("fixture", "the program of this run is sealed already")
        files, name = surroundings.contents(program), program / NAMED
        if name.exists() and check.load(name) != {"run": run}:
            raise Stop("fixture", f"this program's folder belongs to {check.load(name).get('run')}")
        found, screen = facts.read(program), (api or window.Api()).screen()
        own = {"judge": facts.judge(judge, found)} if judge else {}
        if not name.exists():
            spend.replaced(name, {"run": run})
            files = surroundings.contents(program)
        listed = {"format": SEAL, "run": run, "formal": run in spend.FORMAL, "card": card or screen["card"],
                  "screen": {name: value for name, value in screen.items() if name != "card"}, "facts": found, "files": files, **own}
        for folder in (place.parent, mark.parent):
            folder.mkdir(exist_ok=True)
        spend.replaced(place, listed)
        spend.replaced(mark, {"rows": 1, "head": record.sha(place.read_bytes())})
        spend.Ledger().carry()
    return {"class": "sealed", **{name: listed[name] for name in ("run", "formal", "card", "screen", "facts")}, **own, "files": len(files),
            "digest": record.sha(place.read_bytes()), "stops_run": False}


def listing(run: str) -> tuple[str, dict]:
    """The digest of the run's list, and the list."""
    rows, digest = spend.Ledger().marked(f"{run}.program")
    if not rows:
        raise Stop("fixture", "nobody has sealed the program of this run")
    data = spend.data(spend.LEDGER.with_name("programs") / f"{run}.json")
    if rows != 1 or record.sha(data) != digest:
        raise Stop("damaged evidence", "the list of the program's files is not the one that was sealed")
    whole = json.loads(data)
    if (whole["format"], whole["run"], whole["formal"]) != (SEAL, run, run in spend.FORMAL):
        raise Stop("damaged evidence", f"the list is no seal of {run}")
    return digest, whole


def sealed(run: str, program: Path) -> str:
    """The digest of the run's list, if the program's folder holds exactly the files that stand in it and is by them what the list says
    that it is."""
    digest, whole = listing(run)
    listed = whole["files"]
    try:
        found = surroundings.contents(program)
        if other := sorted(name for name in {*listed, *found} if listed.get(name) != found.get(name)):
            raise Stop("wrong identity", f"files of the program that are not as they were sealed: {len(other)}, the first is {other[0]}")
        now = facts.read(program)
    except Stop as error:  # a link, or nothing at all: that was not so when it was sealed
        raise Stop("wrong identity", error.note) from None
    if other := [name for name in whole["facts"] if now[name] != whole["facts"][name]]:
        raise Stop("wrong identity", f"this checkout reads something else in the program than at the seal: {', '.join(other)}")
    return digest


class Parts:
    """The parts of one unit, each with a world, a window and an evidence of its own: the entries, and the task."""

    def __init__(self, path: Path, config: dict, task: dict, state: dict, api, clock, way: str | None = None, back_at: float | None = None) -> None:
        self.way, self.back_at = way or config["channel"], back_at
        self.folder, self.config, self.task, self.state, self.api = path.parent, config, task, state, api
        self.clock = Steady(clock) if config["long"] else clock
        self.start, self.world, self.program = (Path(config[name]) for name in ("start", "world", "program"))
        texts = [*surroundings.private(Path(config["private"])), str(self.start)]  # nothing of the start state but the unit's copy
        texts += [config["record"]["folder"]] if "record" in config else []
        self.start_id = task.get("start", task["id"])
        self.search = surroundings.Search(texts, self.program, {
            "the start state's record": (self.start / f"{self.start_id}.json").read_text(encoding="utf-8")})
        self.run = config["unit"].partition("/")[0]
        if config["channel"] == "script":
            self.ledger, self.is_ = None, facts.read(self.program)
            digest = record.sha(json.dumps(surroundings.contents(self.program), sort_keys=True).encode())
            screen = (self.api or window.Api()).screen()
            listed = {"formal": False, "card": screen["card"], "screen": {k: v for k, v in screen.items() if k != "card"}}
        else:
            self.ledger = spend.Ledger()
            digest, listed = listing(self.run)  # what the folder holds is compared before the first start
            self.is_ = listed["facts"]
            now = (self.api or window.Api()).screen()
            if other := [name for name in SHOWN if now[name] != listed["screen"][name]]:  # before anything begins, so that no unit is lost by it
                raise Stop("wrong size", f"the screen is not as it was sealed: {', '.join(other)}")
        if not config["safe"] and self.is_["overlay"] is None:
            raise Stop("fixture", "the program's folder has no overlay, and the unit is not in safe mode")
        if other := private_record.foreign(self.start / self.start_id, (self.is_["identity"], self.is_["jumble"])):
            raise Stop("fixture", f"the start state is of another model than the program: {other[0]}")
        self.known = {name: state.get(name) for name in ("named", "history", "practice_fixture", "state_digest", "files_digest")} | {
            "ready": config["ready"] | {"build": self.is_["build"]}, "program": digest, "formal": listed["formal"], "text": task["text"],
            "shows": {"card": listed["card"], "screen": {name: listed["screen"][name] for name in SHOWN},
                      "overlay": "safe mode" if config["safe"] else self.is_["overlay"]}}

    def named(self, part: str) -> str:
        """The name of the part's mark beside the ledger."""
        return f"{self.config['unit'].replace('/', '.')}.{part}"

    def begun(self, part: str) -> bool:
        return (self.folder / part).exists() or (self.ledger is not None and self.ledger.marked(self.named(part))[0] > 0)

    def evidence(self, part: str, world: Path) -> record.Evidence:
        if self.ledger is None:
            return record.Evidence(self.folder / part, world, self.folder / f"{part}.mark.json", (0, ""))
        name = self.named(part)
        found = record.Evidence(self.folder / part, world, spend.LEDGER.with_name("units") / f"{name}.json", self.ledger.marked(name))
        if self.config["long"] and found.unmarked:  # the last row of a driver may have been its result, after which no other moves the mark on
            found.settle()
            self.ledger.carry()
        return found

    def recorder(self, world: Path, evidence: record.Evidence) -> private_record.Record | None:
        """The private record of the attempt with this evidence, if the unit's file asks for one."""
        kept = self.config.get("record")
        return private_record.Record(Path(kept["folder"]), self.named(evidence.folder.name), evidence.folder, {
            "build": self.known["program"], "fixture": self.state["files_digest"], "unit": self.config["unit"]},
            {name: self.is_[name] for name in private_record.PINS}, world) if kept else None

    def unit(self, task: dict, world: Path, evidence: record.Evidence, back: str | None = None, long: bool = False, rest=bool) -> Unit:
        customised = None

        def filled(events: Path) -> tuple[list[str], dict[str, str]]:
            def fill(text: str) -> str:
                return text.replace("{world}", str(world)).replace("{program}", str(self.program)).replace("{events}", str(events))
            # A unit's window has one size, writes ready.json and previews, opens the folder `files` beside that of its session, and closes
            # without a question (renderer/shell/README.md).
            given = {"M600_UNIT": "1", "M600_EVENTS_DIR": str(events), "M600_SESSION_DIR": str(world / "session"), "M600_OVERLAY_DIR": str(world / facts.OVERLAY),
                     "M600_BUILD_IDENTITY": self.is_["build"]} | ({"M600_SAFE_MODE": "1"} if self.config["safe"] else {})
            return [fill(text) for text in self.config["command"]], {name: fill(text) for name, text in self.config["environment"].items()} | given

        def started() -> tuple[list[str], dict[str, str], Path, Path]:
            nonlocal customised
            events = next(one for number in itertools.count(1) if not (one := world / "events" / str(number)).exists())
            events.mkdir(parents=True)
            customised = private_record.customised(world)
            command, added = filled(events)
            return command, surroundings.environment(world, added), world, events / "ready.json"

        def shown() -> dict:
            """An overlay that the program could not use it has laid aside, and it runs without one. `overlay` is what the run was given; the
            solver may have changed it since, so `customised` is the digest of the file that this start found."""
            aside = any((world / facts.OVERLAY).glob("overlay.set-aside-*"))
            return seat.facts() | {"overlay": "laid aside" if aside else self.known["shows"]["overlay"], "customised": None if self.config["safe"] else customised}
        seat = window.Window(started, self.api, self.clock)
        seat.record = self.recorder(world, evidence)
        unit = Unit(self.config["unit"], task, cards.known(self.task), self.known, seat, evidence, long=long, rest=rest, clock=self.clock,
                    allow_restart=self.config["channel"] == "script", channel=self.config["channel"], recorder=seat.record,
                    goes_on=self.config["long"])
        unit.back = unit.back if back is None else back
        if self.config["long"]:
            unit.goes_by(self.way, self.back_at)

        def same_unsealed() -> None:
            if record.sha(json.dumps(surroundings.contents(self.program), sort_keys=True).encode()) != self.known["program"]:
                raise Stop("wrong identity", "files of the program changed during rehearsal")
        unit.same, unit.facts = (same_unsealed if self.ledger is None else lambda: sealed(self.run, self.program)), shown
        unit.search = self.search.at(world, *filled(world / "events"), {"the prompt": unit.prompt, "the note": unit.back or ""})
        return unit


def readable(report: object) -> object:
    """A report without what only the API can read: a signature, and thinking that it keeps to itself. A short private text may stand in so
    many random letters by chance."""
    if isinstance(report, dict):
        sealed = {"signature"} | ({"data"} if report.get("type") == "redacted_thinking" else set())
        return {name: readable(value) for name, value in report.items() if name not in sealed}
    return [readable(one) for one in report] if isinstance(report, list) else report


def channel(parts: Parts, tools: list[dict]) -> Callable[[Unit], dict]:
    """What plays a part. The subscription's client has shown before that, without anything of the unit, that it is the right one. Each
    conversation, the trial included, has a new folder that names nobody and has nothing to tell, whatever the client left in an earlier
    one; no private text may stand in its environment or in what it reports."""
    if parts.way == paid.PAID:
        return lambda unit: paid.play(unit, paid.channel(unit, os.environ[KEY]))

    def clean(given: dict[str, str]) -> None:
        if places := parts.search.texts(given):
            raise Stop("private text in reach", "; ".join(places))

    def place() -> tuple[list[str], dict[str, str], Path]:
        folder = next(one for number in itertools.count(1) if not (one := parts.world.with_name(f"{parts.world.name}-client-{number}")).exists())
        environment = surroundings.environment(folder, CLIENT | {"CLAUDE_CONFIG_DIR": parts.config["login"]})
        clean({f"the client's variable {name}": f"{name}={value}" for name, value in environment.items()})
        if found := surroundings.beside(folder):
            raise Stop("fixture", f"the client would read {Path(found[0]).name} by itself")
        for name in ("home/roaming", "home/local", "temp"):
            (folder / name).mkdir(parents=True)
        return parts.config["client"], environment, folder
    first, *places = place(), place(), place()  # for the trial, the entry and the task: nothing can fail here once a part has begun
    trial = serve.prove(*first, tools, single=not parts.config["long"])
    clean({"the client's report": json.dumps(readable(trial), ensure_ascii=False)})
    return lambda unit: serve.play(unit, *places.pop(0), trial)


def reasons(end: dict) -> set[str]:
    return {end["reason"], *(one for one, _ in [*end["also"], *end.get("beside", ())])}


class Tally:
    """How many starts in a row a long unit has had without a new decision, this one included, and whether the program failed the last one. A start
    that was killed, or that rested before the task began, leaves no row of itself in the evidence, so each counts itself here before it does anything
    else. If this file cannot be read or written, nobody knows how many there were, and that is as many as a person is told of."""

    def __init__(self, folder: Path) -> None:
        self.path, self.unit = folder / "starts.json", None
        self.decisions, self.starts, self.fell = 0, 1, False
        try:
            kept = json.loads(spend.data(self.path))
            self.decisions, self.starts, self.fell = int(kept["decisions"]), int(kept["starts"]) + 1, bool(kept["fell"])
        except FileNotFoundError:
            pass
        except (OSError, ValueError, KeyError, TypeError):
            self.decisions, self.starts = None, STARTS
        self.write(False)

    def write(self, fell: bool) -> None:
        try:
            spend.replaced(self.path, {"decisions": self.decisions, "starts": self.starts, "fell": fell})
        except OSError:
            self.starts = max(self.starts, STARTS)

    def of(self, unit: Unit) -> None:
        """This unit is started now. It says in its evidence itself what stands here."""
        self.unit = unit
        if unit.since != self.decisions:
            self.decisions, self.starts = unit.since, self.starts if self.decisions is None else 1
            self.write(False)
        unit.starts, unit.fell = self.starts, self.fell

    def told(self, result: dict) -> dict:
        """The answer of this start, with a word to the person if there were too many of them for nothing."""
        self.write(result["class"] == "paused" and bool(reasons(result) & {*PROGRAM}))
        if result["class"] != "paused" or self.unit and self.unit.used["decisions"] != self.unit.since:
            return result
        return result | {"starts": self.starts, "stops_run": result["stops_run"] or self.starts >= STARTS}


def both(path: Path, config: dict, task: dict, state: dict, rest, api, clock, tally: Tally | None, way: str | None = None, back_at: float | None = None) -> dict:
    """The entry and then the task. A unit that was killed in between, or in one of them, gets its end; a long one goes on, if nothing that
    any of its evidence tells of keeps it from that. All of this is asked before a client starts. An entry has its evidence folder, and so its
    number, before anything is copied for it: what a driver that died left half copied stays as it is, and the next entry has another number."""
    parts, long = Parts(path, config, task, state, api, clock, way, back_at), config["long"]
    whole = parts.unit(check.solver_view(task), parts.world, parts.evidence("evidence", parts.world), long=long, rest=rest)
    if tally:
        tally.of(whole)
    whole.stock()
    asked, played = set(), False  # the moments about which an entry was asked already, and whether there was one
    for number in itertools.count(1):
        part, place = f"entry-{number}", parts.world.with_name(f"{parts.world.name}-entry-{number}")
        if not parts.begun(part):
            if place.exists():  # a former driver made the world first, and died
                continue
            break
        kept = parts.evidence(part, place)
        was = Before(kept.rows)
        if not was.rows:
            continue
        played, end = True, parts.unit(ENTRY, place, kept).played(None) if was.died else was.rows[-1]
        asked |= {row["moment"] for row in was.rows if row["kind"] == "answer"}
        stopped = end["stops_run"] and not (long and not reasons(end) & LASTING)
        if not was.died and (stopped or was.lost):
            raise Ended("incomplete evidence", "the unit has ended")
        if stopped and long:
            return end
        if whole.dead:
            continue
        if was.lost or not long:
            whole.dead = Stop("driver died", "in the entry or right after it") if not long else Stop("incomplete evidence", f"{part}: {UNPROVEN}")
        elif why := bereft(was, parts.recorder(place, kept)):
            whole.dead = Stop("incomplete evidence", f"{part}: {why}")
        whole.forfeit = whole.forfeit or bool(whole.dead)
    if whole.dead:
        return whole.played(None)
    whole.same()
    plays = channel(parts, whole.tools)  # a client that fails in its trial earns no row in the evidence (`play`)
    if number == 1:
        surroundings.empty(parts.world)  # from the first entry's number on, whatever is there is the copy of a driver that died
    kept = parts.evidence(part, place)
    if whole.evidence.rows:
        shutil.copytree(surroundings.far(parts.world), surroundings.far(place))
    else:
        made = parts.start / parts.start_id, state, None if config["safe"] else parts.program / facts.OVERLAY
        if not played:  # before any entry is played, the unit's world is whole, and nobody has played in it since
            surroundings.prepare(parts.world, *made, again=number > 1)
        surroundings.prepare(place, *made)
    trial = parts.unit(ENTRY, place, kept, whole.back)
    trial.starts, trial.fell = whole.starts, whole.fell  # it is the first that this start does with the program
    first = plays(trial)
    lost, open_ = (first.get("record") == state for state in ("lost", "open"))
    if long and first["class"] == "paused":
        return first
    if long and not lost and not reasons(first) & LASTING and (first["stops_run"] or open_):
        # The entry has its end, and something beside it keeps the task from beginning. That is a pause of the unit too: the next start plays another entry.
        reason, note = first.get("beside", [["incomplete evidence", "the private record of the entry stays open"]])[0]
        return first | {"class": "paused", "reason": reason, "note": note}
    if first["stops_run"]:
        return first
    if lost:  # nobody could prove the unit, however its entry ended
        return first | {"class": "infrastructure", "reason": "incomplete evidence", "note": UNPROVEN, "also": [
            *first["also"], *[[first["reason"], first["note"]]] * (first["reason"] != "incomplete evidence")]}
    asked |= {row["moment"] for row in record.read(path.parent / part)[0] if row["kind"] == "answer"}
    whole.moments |= dict.fromkeys(asked)
    return plays(whole) | {"entry": first}


def play(path: Path, rest=bool, api=None, clock=time, way: str | None = None, back_at: float | None = None) -> dict:
    """Plays a unit as far as it goes. One driver at a time plays on a machine, and the ledger holds the last row of all evidence. A long unit may go
    another `way` than its file says, over the API until `back_at` (seconds since 1970), when the subscription goes on."""
    given = read(path, way)
    if given[0]["channel"] == "script":
        import rehearse
        return rehearse.play_unit(path, api=api, clock=clock)
    with spend.locked(spend.LEDGER.with_name("driver"), 0):
        tally = Tally(path.parent) if given[0]["long"] else None
        try:
            spend.Ledger().carry()
            result = both(path, *given, rest, api, clock, tally, way, back_at)
        except (Stop, OSError, spend.Refused) as error:
            if not tally or isinstance(error, spend.Damaged) or isinstance(error, Stop) and not error.passing:
                raise
            stop = error if isinstance(error, Stop) else Stop("incomplete evidence", fault(error))
            result = {"unit": given[0]["unit"], "class": "paused", "reason": stop.reason, "note": stop.note, "also": [], "stops_run": stop.stops_run,
                      **({"quota": stop.quota} if stop.quota else {})}
        try:
            spend.Ledger().carry()
        except (spend.Refused, OSError) as error:
            if tally and not isinstance(error, spend.Damaged):  # the next start does it before anything else, also if this one was the last
                result |= {"ledger": fault(error), "stops_run": result["stops_run"] or result["class"] != "paused"}
            else:
                result |= {"class": "infrastructure", "reason": "damaged evidence", "stops_run": True, "note": fault(error),
                           "also": [*result["also"], [result["reason"], result["note"]]]}
        return tally.told(result) if tally else result


def refused(error: BaseException) -> dict:
    """The answer to a start that came to nothing. `again` says that the next one may do better: what kept this one passes by itself."""
    quota = getattr(error, "quota", None)
    return {"class": "not begun", "reason": fault(error), "stops_run": getattr(error, "stops_run", True),
            "again": isinstance(error, OSError) or isinstance(error, Stop) and error.passing and not error.stops_run, **({"quota": quota} if quota else {})}


def main(argv: list[str]) -> int:
    asked = False

    def rest(*_: object) -> None:
        # Both signals request the same safe boundary. Never interrupt a
        # decision, an input or the seal of the evidence.
        nonlocal asked
        asked = True
    try:
        if argv[0] == "imported":
            found = private_record.imported([Path(name) for name in argv[1:]])
            print("\n".join(found) or "no action used an imported macro")
            return int(bool(found))
        if argv[0] == "seal":
            result = seal(argv[1], Path(argv[2]))
        else:
            path, *more = Path(argv[0]).resolve(), *argv[1:]
            way, back_at = (more[0] if more else None), (float(more[1]) if len(more) > 1 else None)
            if check.load(path).get("long"):
                signal.signal(signal.SIGINT, rest)
                if hasattr(signal, "SIGBREAK"):  # Windows sends only this one to a process that another one started in a group of its own
                    signal.signal(signal.SIGBREAK, rest)
            result = play(path, lambda: asked or path.with_name(REST).exists(), way=way, back_at=back_at)
    except Exception as error:
        result = refused(error)
    print(json.dumps(result, indent=1))
    whole = result["class"] == "paused" or all(part.get("record", "kept") == "kept" for part in (result, result.get("entry", {})))
    return 2 if result["stops_run"] else 0 if whole and result["class"] in ("finished", "paused", "sealed") else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
