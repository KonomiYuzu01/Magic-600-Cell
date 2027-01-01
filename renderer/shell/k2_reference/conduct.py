"""Plays the units of a run one after the other on this machine, and goes on by itself after every pause (packet.md, section 12).

    python -B renderer/shell/k2_reference/conduct.py RUN            plays, until all units have their end or a person asks for a rest
    python -B renderer/shell/k2_reference/conduct.py RUN rest       asks for that rest, from another window; Ctrl+C in this one does the same
    python -B renderer/shell/k2_reference/conduct.py RUN state      says in one line how it stands

RUN is a folder with `run.json`: the name of the `run`, its `units` in their order (each the path in here of a folder with its `unit.json`), and `carry`, whether a
long unit may go on over the API while the subscription's quota is used up. The caps of that stand in spend.py, and the key in the environment alone.

Each start of a unit is a process of its own (play.py), and this one keeps nothing that the next would need: which units are over, how far one is and
what the quota says stands in the evidence and in the client's notices. So it can be killed at any moment, a wait included, and the same command goes on.

What comes after a start says `after`, from its answer and the clock:

    the unit has its end                    the next unit; its verdict is the checker's
    the quota is used up, or nearly         a wait, if it begins anew within SOON, if the unit has to stay on the subscription, or if the paid way is
                                            shut; else the paid way until then, and back
    the paid way ends                       the subscription, if it goes on again; else the paid way, as long as it is open
    any other pause                         the same once more, later and later (PAUSES), and a person is told, and still it goes on
    a start that can never come to anything a person has to look, and nothing is started

Standard library only.
"""
from __future__ import annotations

import ctypes
import json
import signal
import subprocess
import sys
import time
from pathlib import Path
from typing import Callable, NamedTuple

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import check  # noqa: E402
import play  # noqa: E402
import serve  # noqa: E402
import spend  # noqa: E402
from driver import PAID, STARTS, Stop, fault  # noqa: E402

OWN = "subscription"
SOON = 60 * 60  # seconds: a quota that begins anew within this time is waited for, and costs nothing
LATER = 60  # seconds after that moment: two clocks never agree
BLIND = 15 * 60  # the wait where nobody knows the moment, or where it is past and the quota is still used up
FARTHEST = 8 * 24 * 3600  # no window of the quota is longer than a week: a moment beyond that is no moment
PAUSES = (0, 5, 30, 120, 300, 900)  # seconds before the next start, by how many in a row have brought no decision
SURROUNDINGS = ("infrastructure", "driver")  # the classes of an end that neither the solver nor the program has brought about
TRIES = 3  # so many paid starts in a row without a decision, and the unit waits for the subscription instead
ROOM = 6 * spend.USD  # what a cap has to have left for a paid start: the bound of a request in the middle of a conversation, and some decisions
PLAN = {"again": dict, "run": str, "units": list, "carry": bool}  # `again`: for a unit that its surroundings ended the one that was laid out after it (start.py)
STATE = "state.txt"


class Next(NamedTuple):
    """What comes next: "play" or "wait" and then play, both `at` this moment and this `way`, "over", or "person"."""
    do: str
    way: str = OWN
    at: float = 0.0
    back_at: float | None = None  # when a paid start has to go back
    why: str = ""  # one line for the person, if this is worth one


def after(answer: dict | None, way: str, back_at: float | None, now: float, idle: int, single: bool, shut: str | None) -> Next:
    """What comes after this answer of play.py, or after a driver that died without one. `idle` is how many starts in a row brought no decision, this
    one included, `single` whether the unit has one conversation, and `shut` why the paid way is, or None."""
    answer = answer or {"class": "paused", "reason": "driver died", "note": "", "stops_run": idle >= STARTS}
    kind, reason, quota = answer["class"], answer["reason"], answer.get("quota")
    if kind not in ("paused", "not begun"):
        return Next("over", why=f"ended: {reason}" + (", which is no doing of the solver or the program" if kind in SURROUNDINGS else ""))
    if kind == "not begun" and not quota and not answer.get("again"):
        return Next("person", why=f"cannot begin: {reason}")
    if way != PAID and quota:
        known = quota["resets"] and now < quota["resets"] <= now + FARTHEST
        due = quota["resets"] + LATER if known else now + BLIND
        if single or shut or due - now <= SOON:
            return Next("wait", OWN, due, None, f"{serve.when(quota)}; waits" + (f", because {shut}" if shut and not single and due - now > SOON else ""))
        return Next("play", PAID, now, due, f"{serve.when(quota)}; goes on over the API until then")
    if way == PAID:
        if back_at is None or now >= back_at:
            return Next("play", OWN, now, None, "goes on with the subscription")
        if shut or idle >= TRIES:
            return Next("wait", OWN, back_at, None, f"the paid way is closed ({shut or reason}); waits for the subscription")
    told, note = idle >= STARTS or answer.get("stops_run"), str(answer.get("note") or "")[:200]
    return Next("play", way, now + PAUSES[min(idle, len(PAUSES) - 1)], back_at, f"NEEDS YOU: {reason}{note and f' ({note})'}; it goes on trying" if told else "")


def closed(unit: str, carry: bool) -> str | None:
    """Why no request of this unit may be paid now, or None."""
    if not carry:
        return "this run has no paid way"
    if not play.keyed():
        return f"there is no {play.KEY} in the environment"
    try:
        left, _, stopped = spend.Ledger().room(unit)
    except (spend.Refused, OSError, KeyError) as error:
        return f"the ledger cannot be read: {fault(error)}"
    return f"the ledger has stopped it: {stopped}" if stopped else f"the cap is reached, USD {left / spend.USD:.2f} is left" if left < ROOM else None


def spent(unit: str) -> str:
    """What this unit has cost so far, for the person's line alone."""
    try:
        return f", USD {spend.Ledger().room(unit)[1] / spend.USD:.2f} so far"
    except (spend.Refused, OSError, KeyError):
        return ""


def lines(folder: Path) -> list[bytes]:
    """The lines of the unit's last log, without the rest of one that is being written."""
    logs = sorted(folder.glob("evidence/log-*.jsonl"), key=lambda path: int(path.stem[4:]))
    return logs[-1].read_bytes().split(b"\n")[:-1] if logs else []


def result(folder: Path) -> dict | None:
    """The unit's end, if it has one."""
    rows = lines(folder)
    last = json.loads(rows[-1]) if rows else {}
    return last if last.get("kind") == "result" and last["class"] != "paused" else None


def left(folder: Path) -> str:
    """What the solver was told last of its limits."""
    for row in reversed(lines(folder)):
        if b'"kind": "told"' in row and b"Left: " in row:
            return "Left: " + json.loads(row)["text"].rpartition("Left: ")[2].partition("\n")[0]
    return "nothing played yet"


def started(path: Path, way: str, back_at: float | None) -> dict | None:
    """One start of play.py in a process of its own, and its answer. None if it was killed before it had one."""
    given = [way, *([str(back_at)] if back_at else [])] if way == PAID else []
    done = subprocess.run([sys.executable, "-E", "-s", "-B", str(HERE / "play.py"), str(path), *given], stdout=subprocess.PIPE, stdin=subprocess.DEVNULL)
    try:
        return json.loads(done.stdout)
    except ValueError:
        return None


def awake(on: bool) -> None:
    """Keeps the machine and its screen from sleeping by themselves while this process plays. Nothing of the machine's settings is changed."""
    if sys.platform == "win32":
        ctypes.windll.kernel32.SetThreadExecutionState(0x80000003 if on else 0x80000000)


class Conductor:
    def __init__(self, folder: Path, start: Callable = started, clock=time, say: Callable[[str], None] | None = None) -> None:
        self.folder, self.start, self.clock, self.asked, self.said = folder, start, clock, False, None
        self.tells = say or (lambda line: print(line, flush=True))
        plan = {"again": {}} | check.load(folder / "run.json")
        if {name: type(value) for name, value in plan.items()} != PLAN or not plan["units"] or len({*plan["units"]}) != len(plan["units"]) or not all(
                isinstance(name, str) and not Path(name).anchor and ".." not in Path(name).parts and (folder / name / "unit.json").is_file() for name in plan["units"]):
            raise Stop("fixture", "run.json does not hold the run, its units and `carry`")
        self.units, self.carry, self.again = plan["units"], plan["carry"], plan["again"]
        for name in self.units:
            if check.load(folder / name / "unit.json")["unit"].partition("/")[0] != plan["run"]:
                raise Stop("fixture", f"{name} is no unit of {plan['run']}")

    def rests(self, *_: object) -> None:
        self.asked = True

    @property
    def resting(self) -> bool:
        return self.asked or (self.folder / play.REST).exists()

    def say(self, unit: str, text: str) -> None:
        """One line to the person, and the same into a file. Nobody is told the same twice."""
        number = self.units.index(unit) + 1
        line = f"{unit.partition('/')[0]} ({number} of {len(self.units)}): {text}"
        if line != self.said:
            self.said = line
            self.tells(f"{time.strftime('%H:%M', time.localtime(self.clock.time()))}  {line}")
            try:
                spend.replaced(self.folder / STATE, {"unit": unit, "line": line, "at": round(self.clock.time())})
            except OSError:
                pass

    def waits(self, at: float) -> bool:
        """Waits for this moment by the clock on the wall, which goes on while the machine sleeps. False if a person wants a rest."""
        while not self.resting and (rest := at - self.clock.time()) > 0:
            self.clock.sleep(min(rest, 1.0))
        return not self.resting

    def unit(self, name: str) -> str:
        """Plays one unit to its end: "over", "person" or "rest"."""
        path = self.folder / name / "unit.json"
        config = check.load(path)
        way, back_at, idle = OWN, None, 0
        while not self.resting:
            if way == PAID and self.clock.time() >= back_at:  # the wait for this start went on past it: a short one at the edge, or a closed lid
                way, back_at = OWN, None
                self.say(name, "goes on with the subscription")
            self.say(name, f"plays over the API{spent(config['unit'])}" if way == PAID else "plays")
            answer = self.start(path, way, back_at)
            idle = 0 if answer and "used" in answer and "starts" not in answer else answer["starts"] if answer and "starts" in answer else idle + 1
            step = after(answer, way, back_at, self.clock.time(), idle, not config["long"], closed(config["unit"], self.carry) if config["long"] else None)
            if step.why:
                self.say(name, step.why)
            if step.do in ("over", "person"):
                return step.do
            way, back_at = step.way, step.back_at
            if not self.waits(step.at):
                break
        return "rest"

    def play(self) -> str:
        """Plays all units that have no end yet: "over", "person" or "rest"."""
        for name in self.units:
            if result(self.folder / name):
                continue
            if (how := self.unit(name)) != "over":
                self.say(name, f"rests. {left(self.folder / name)}" if how == "rest" else self.said.partition(": ")[2])
                return how
            end = result(self.folder / name)
            if end and end["stops_run"] and [reason for reason, _ in end.get("beside", ())] != ["driver died"]:  # a death after a long unit's own end is over
                self.say(name, f"NEEDS YOU: {end['reason']} stops the run")
                return "person"
        self.tells(f"The run is over: {len(self.units)} units have their end. The checker says which of them passed.")
        ended = [name for name in self.units if (result(self.folder / name) or {}).get("class") in SURROUNDINGS]
        if twice := [f"{name.partition('/')[0]} (again as {self.again[name].partition('/')[0]})" for name in ended if name in self.again]:
            self.tells(f"Ended by the surroundings, and played again: {', '.join(twice)}. Both stay on the record.")
        if open_ := [name.partition("/")[0] for name in ended if name not in self.again]:
            self.tells(f"NEEDS YOU: neither the solver nor the program ended {', '.join(open_)}. Whether such a unit is played again, under a new number, is yours to say.")
        return "over"


def state(folder: Path) -> str:
    """How the run stands, in one line."""
    units = check.load(folder / "run.json")["units"]
    over = sum(result(folder / name) is not None for name in units)
    try:
        last = check.load(folder / STATE)
    except FileNotFoundError:
        return f"{over} of {len(units)} units are over; not started yet"
    return f"{over} of {len(units)} units are over; {time.strftime('%H:%M', time.localtime(last['at']))} {last['line']} | {left(folder / last['unit'])}"


def main(argv: list[str]) -> int:
    folder = Path(argv[0]).resolve()
    if argv[1:] == ["state"]:
        print(state(folder))
        return 0
    if argv[1:] == ["rest"]:
        for one in (folder, *(folder / name for name in check.load(folder / "run.json")["units"])):
            (one / play.REST).touch()
        print("it rests after the next decision")
        return 0
    if argv[1:]:
        print(__doc__.partition("\n\n")[2].partition("\n\n")[0])
        return 2
    try:
        run = Conductor(folder)
    except (Stop, OSError, ValueError) as error:
        print(f"cannot begin: {fault(error)}")
        return 2
    for one in (folder, *(folder / name for name in run.units)):  # the same command goes on after a rest
        (one / play.REST).unlink(missing_ok=True)
    signal.signal(signal.SIGINT, run.rests)
    if hasattr(signal, "SIGBREAK"):
        signal.signal(signal.SIGBREAK, run.rests)
    awake(True)
    try:
        return {"over": 0, "rest": 0, "person": 2}[run.play()]
    finally:
        awake(False)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
