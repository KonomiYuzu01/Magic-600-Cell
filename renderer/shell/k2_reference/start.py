"""The one command of a run on its own machine (packet.md, section 14), in the folder that pack.py made. HOW.txt there says what a person has to know.

    go | go check | go signin | go state | go rest | go again UNIT | go judge

The first `go` lays the run out: it holds each file against `packed.json`, makes this machine's ledger if it has none, and makes the units, whose paths are
this machine's. Then it says what the machine lacks (ready.py), and goes no further until a person has put that right. Then it opens the program once without a
solver, which shows whether it runs here and with which graphics card, and seals it with that card and the screen as it is now. Only then `run.json` is written,
and no unit can begin before that; a start that was killed before it begins anew where it was, and throws away only what it had made itself. Each later one leaves
all this as it is, says what the machine lacks, and plays (conduct.py).

    run/run.json            the run, for conduct.py
    run/M4-1/unit ...       a unit: its file and its evidence; beside it the world, the private record and, for a long one, its start state
    login                   the run's own sign-in of Claude Code, empty at first
    private.txt             the person's private texts, empty at first

Standard library only.
"""
from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import check  # noqa: E402
import conduct  # noqa: E402
import driver  # noqa: E402
import facts  # noqa: E402
import judge_runs  # noqa: E402
import play  # noqa: E402
import ready  # noqa: E402
import spend  # noqa: E402
import surroundings  # noqa: E402
import unit  # noqa: E402
from driver import Exited, Stop, fault  # noqa: E402

PLACE = check.ROOT.parent  # the folder that was packed: the driver's checkout lies in it as `driver`
PACKED = check.ROOT / "packed.json"
PARTS = ("python", "driver", "program", "starts", "client", "judge")
JUDGE = Path("judge", "c600-k2-judge.exe")


def arrived(place: Path, packed: dict) -> None:
    """Every file is as it was packed, and the program has no other one. Only what the seal writes may be there beside them."""
    wanted, found = packed["files"], {}
    for part in PARTS:
        if any(path.is_file() for path in (place / part).rglob("*")):
            found |= {f"{part}/{name}": now for name, now in surroundings.contents(place / part).items()}
    found.pop(f"program/{play.NAMED}", None)
    other = sorted(name for name, now in wanted.items() if name.partition("/")[0] in PARTS and found.get(name) != now)
    other += sorted(name for name in found if name.startswith("program/") and name not in wanted)
    if other:
        raise Stop("fixture", f"{len(other)} files are not as they were packed, the first is {other[0]}. Copy the whole folder again")


def lay(place: Path, packed: dict) -> Path:
    """The run's folder, made by the first start. No unit can begin in it before `settle` has written run.json."""
    run = place / "run"
    if any((run / plan).is_file() for plan in ready.PLANS):
        return run
    arrived(place, packed)
    if run.exists():
        shutil.rmtree(run)
    run.mkdir()
    (place / "login").mkdir(exist_ok=True)
    if not (place / "private.txt").exists():
        (place / "private.txt").write_text("", encoding="utf-8")
    if not spend.LEDGER.exists() and not spend.LEDGER.with_name("head.json").exists():
        spend.Ledger().create()
    units = []
    for one in packed["units"]:
        units.append(made(place, packed["run"], **one))
    spend.replaced(run / ready.LAID, {"run": packed["run"], "units": units, "carry": packed["carry"]})
    return run


def made(place: Path, name: str, task: str, number: int, safe: bool) -> str:
    """Lays out one unit of the run with this name, and answers how run.json calls it."""
    folder = f"{task}-{number}"
    unit.make(task, place / "program", place / "run" / folder, channel="subscription", name=f"{name}/{task}/{number}", start=place / "starts",
              safe=safe, private=place / "private.txt", client=[str(place / "client" / "claude.exe")], login=str(place / "login"),
              words=None if name in spend.FORMAL else "run2")
    return f"{folder}/unit"


def again(place: Path, run: Path, which: str) -> str:
    """A short unit that its surroundings ended, and neither its solver nor the program, gets another one of its task, with a new number and right behind it.
    Both stay on the record."""
    plan = check.load(run / "run.json")
    units = [name.partition("/")[0] for name in plan["units"]]
    end = conduct.result(run / which / "unit") if which in units else None
    task = which.partition("-")[0]
    if not end or end["class"] not in conduct.SURROUNDINGS or task in check.LONG_IDS:
        raise Stop("fixture", f"{which} is no short unit of this run that its surroundings ended")
    number = 1 + max(int(one.rpartition("-")[2]) for one in units if one.startswith(f"{task}-"))
    if (run / f"{task}-{number}").exists():  # a start that was killed had begun it, and nobody has played in it: run.json does not name it
        shutil.rmtree(run / f"{task}-{number}")
    safe = check.load(run / which / "unit" / "unit.json")["safe"]
    new = made(place, plan["run"], task, number, safe)
    plan["units"].insert(units.index(which) + 1, new)
    spend.replaced(run / "run.json", plan | {"again": plan.get("again", {}) | {plan["units"][units.index(which)]: new}})
    return f"{task}-{number}"


def tried(run: Path, api=None, clock=time) -> str:
    """Opens the program once as the first unit will, in a world of its own and without a solver, and answers the card that it draws with, as its own log names
    it. What this machine does not give the program, a library, a driver, a keyboard or the front of the screen, shows here and costs no unit."""
    place, name = run / "try", check.load(run / ready.LAID)["units"][0]
    if place.exists():
        shutil.rmtree(place)
    place.mkdir()
    config, task, state = play.read(run / name / "unit.json")
    config = {field: value for field, value in config.items() if field != "record"} | {"channel": "script", "long": False, "world": str(place / "world")}
    parts = play.Parts(place / "unit.json", config, task, state, api, clock)
    surroundings.prepare(parts.world, parts.start / parts.start_id, state)
    seat = parts.unit(check.solver_view(task), parts.world, parts.evidence("evidence", parts.world)).window
    try:
        said = seat.open()
        shown = seat.facts()
        seat.see()
        end = seat.close()
    except Exited as error:
        raise Stop("crash", f"the program ended by itself with code {error.code}") from None
    finally:
        seat.close()
    if end["ended"] or end["code"]:
        raise Stop("crash", f"the program did not close in good order, with code {end['code']}")
    for stop in driver.unready(said, parts.known["ready"]):
        raise stop
    if other := [one for one in play.SHOWN if shown["screen"][one] != parts.known["shows"]["screen"][one]]:
        raise Stop("wrong size", f"the program stands on another screen than the main one ({', '.join(other)}): leave one screen alone plugged in")
    if not shown["card"]:
        raise Stop("incomplete evidence", "the program's log does not name its graphics card")
    shutil.rmtree(place)
    return shown["card"]


def settle(place: Path, packed: dict, run: Path, api=None, clock=time) -> None:
    """Seals the program as it runs on this machine, and the judge that belongs to it, once, and lets the units begin."""
    if (run / "run.json").is_file():
        return
    name = packed["run"]
    facts.judge(place / JUDGE, facts.read(place / "program"))  # before the program is opened
    with spend.locked(spend.LEDGER.with_name("driver"), 0):  # another `go` may be at it
        done = spend.Ledger().marked(f"{name}.program")[0]
        card = None if done else tried(run, api, clock)
    if done:  # by a start that was killed right after it
        play.sealed(name, place / "program")
    elif name in spend.FORMAL and ready.CARD not in card:
        raise Stop("fixture", f"the program draws with {card} and not with the {ready.CARD}. In Settings, System, Display, Graphics add the program's .exe in "
                              "program\\engine, set it to \"High performance\", and give the same command again")
    else:
        play.seal(name, place / "program", api, card, place / JUDGE)
    spend.replaced(run / "run.json", check.load(run / ready.LAID))


def lacks(run: Path) -> bool:
    """Says what a person has to do or to look at, and answers whether the run cannot begin before that."""
    said = ready.judged(ready.machine(run))
    for word, line in said:
        if word != ready.OK:
            print(f"{word:<7}{line}")
    return any(word == ready.CHANGE for word, _ in said)


def judged(place: Path, run: Path) -> bool:
    """Says of each unit that has its end whether it passed, and answers whether all of the run did."""
    whole, plan = True, check.load(run / "run.json")
    sealed, judge = play.listing(plan["run"])[1], place / JUDGE
    if facts.judge(judge, sealed["facts"]) != sealed["judge"]:
        raise Stop("wrong identity", "the judge is not the one that was sealed with the program")
    try:
        judge_runs.fits(judge, place / "program", sealed["facts"])
    except Stop as stop:
        print(f"The judge does not work on this machine, and this says nothing of the units: {stop.note}. Their verdicts are made from the whole folder, at home.")
        return False
    for name in plan["units"]:
        task, over = name.partition("-")[0], conduct.result(run / name)
        if over is None:
            passed, line = False, "has no end yet"
        elif task not in judge_runs.JUDGED:
            passed, line = False, f"ended: {over['reason']}; its verdict is made from the whole folder, at home"
        else:
            passed, line = judge_runs.verdict(run / name, task, str(judge), None)
        if over and over["class"] in conduct.SURROUNDINGS:
            later = plan.get("again", {}).get(name)
            line += " - ended by the surroundings" + (f", played again as {later.partition('/')[0]}" if later else "")
        whole &= passed
        print(f"{name.partition('/')[0]}: {line}")
    return whole


def main(argv: list[str], place: Path = PLACE) -> int:
    asked = argv[0] if argv else ""
    if len(argv) != (2 if asked == "again" else min(len(argv), 1)) or asked not in ("", "check", "signin", "state", "rest", "again", "judge"):
        print("go | go check | go signin | go state | go rest | go again UNIT | go judge")
        return 2
    try:
        if asked == "signin":
            (place / "login").mkdir(exist_ok=True)
            environment = {name: value for name, value in os.environ.items() if name != play.KEY} | {"CLAUDE_CONFIG_DIR": str(place / "login")}
            return subprocess.call([str(place / "client" / "claude.exe")], env=environment, cwd=place / "login")
        if asked in ("state", "rest", "again", "judge") and not (place / "run" / "run.json").is_file():
            print("nothing has begun yet")
            return 1
        if asked in ("state", "rest"):
            return conduct.main([str(place / "run"), asked])
        if asked == "again":
            print(f"{again(place, place / 'run', argv[1])} is laid out, and is the next to play")
            return 0
        if not (place / "run" / "run.json").is_file():
            print("The first start: every file is checked and the units are laid out. That takes some minutes.", flush=True)
        packed = check.load(PACKED)
        run = lay(place, packed)
        if asked == "judge":
            return 0 if judged(place, run) else 1
        if lacks(run):
            print("\nNot ready. Put right what says CHANGE, and give the same command again.")
            return 2
        if asked == "check":
            print("\nReady.")
            return 0
        if not (run / "run.json").is_file():
            print("The program opens once by itself and closes again, to see whether it runs here. Leave the keyboard and the mouse alone until then.", flush=True)
        settle(place, packed, run)
    except (Stop, OSError, ValueError, KeyError, spend.Refused) as error:
        print(f"cannot begin: {fault(error)}")
        return 2
    return conduct.main([str(run)])


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
