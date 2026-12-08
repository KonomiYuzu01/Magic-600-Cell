"""ADR-D03, track E (learning and the run): the expectations of the track's scripts (d02_scripts/d03-e-<name>.json).

d02_run.py loads this file and calls register() once, in track order (build step A0). The track adds its expectations
here, as d02_layout.py adds its own, and never edits d02_run.py; it adds entries to EXPECT, ON_FIXTURE and
IN_SAMPLE_MODE and never rebinds those names.
"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import glance  # noqa: E402

LEARN = Path(__file__).resolve().parents[2] / "tools" / "looklab" / "data" / "learn"
LADDER_STEPS = ["start", "wait 2000 ms", "command learn.card.open LV3", "command learn.level.try LV3",
                "command learn.level.try LV3", "wait 1500 ms"]
PRACTICE_ON = {"on": True, "global": 1, "local": 1}


def _load(name: str) -> dict:
    return json.loads((LEARN / name).read_text(encoding="utf-8"))


def _lines(dump: dict) -> list[str]:
    return [text for _, text in dump.get("lines", [])]


def expect_ladder(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """E2 in the window (rows D03-L-03, D03-L-06; PV-1): Open card shows the card and opens no fixture; Try runs
    session.practice once, so each view carries one practice mark, opens the level's layout and says its fixture's
    task, and the hidden Learn pane writes no ladder line; a second Try neither marks again nor is refused."""
    steps = [dump["do"] for dump in dumps]
    if steps != LADDER_STEPS:
        return [f"the steps written were {steps}"]
    level = next(row for row in _load("levels.json")["levels"] if row["id"] == "LV3")
    task = next(row for row in _load("fixtures.json")["fixtures"] if row["id"] == level["fixture"])["task"]
    problems = []
    opened, tried, again = dumps[2], dumps[3], dumps[4]
    if (opened.get("d03") or {}).get("learn") != {"card": "LV3", "task": None}:
        problems.append(f"after Open card the ladder reads {(opened.get('d03') or {}).get('learn')!r}")
    if level["card"] not in _lines(opened):
        problems.append("Open card did not show LV3's card")
    if (opened.get("session") or {}).get("practice", {}).get("on"):
        problems.append("Open card made a practice copy")
    # Try opens the level's layout, solve, which has no Learn tab: the ladder writes nothing while hidden (CS Q6).
    if any("learn" in (dump.get("d03") or {}) for dump in (tried, again, dumps[5])):
        problems.append("after Try the ladder wrote its card and task while the Learn pane was not shown")
    if (tried.get("session") or {}).get("practice") != PRACTICE_ON:
        problems.append(f"after Try practice is {(tried.get('session') or {}).get('practice')!r}")
    if task not in _lines(tried):
        problems.append("Try did not say the fixture's task")
    if (again.get("session") or {}).get("practice") != PRACTICE_ON:
        problems.append(f"a second Try changed the practice marks: {(again.get('session') or {}).get('practice')!r}")
    if any("already a practice copy" in text for text in _lines(again)):
        problems.append("a second Try was refused as a practice copy")
    return problems


# E12 (ADR-D03.62; T3-Q10): one whole star cycle, as screens show it. The fixture lv8-star asks a unit to name a Target,
# read the strip, set up, add the star's word, read the check and commit. A screen shows one moment, so the cycle is
# read from the attempt's dumps in order, and each part needs a dump of its own moment:
# - named: the strip's Target cell reads the position (the cell's word, then its value);
# - set up: the setup slot answers for it ("for <position>, the Target");
# - added: the frame says that a word bound to that Target joined Core;
# - filled: the frame says that a setup row set Prepare and Cleanup around Core, with the draft's count of twists;
# - checked: the draft line's chip reads the check in force as passed, on a dump at or after the fill;
# - committed: the last dump, a later one than the check's, says in the frame that the operation was committed, with
#   the same count of twists.
# The setup search may come before or after the add; a row fills only a Core that holds a word. The command finder's
# own lines are not the state's screen and are left out.
CYCLE_FIXTURE = "lv8-star"
CYCLE_PARTS = ("named", "set up", "added", "filled", "checked", "committed")
CYCLE_CHECKED = ("Net \u00b7 passed", "Strict \u00b7 passed")
CYCLE_FILLED = re.compile(r"^Setup row \d+: Prepare and Cleanup set around Core \((\d+) twists in the draft\)$")
FINDER = "overlay:CommandPalette"


def cycle_missing(position: str, dumps: list[dict]) -> list[str]:
    """The parts of one star cycle for the named Target that the dumps do not show, in the cycle's order; none when
    the cycle is whole. A part that cannot be placed after the parts before it is missing, and so is every later one."""
    screens = [[text for group, text in dump.get("lines", []) if group != FINDER] for dump in dumps]

    def first(test, start: int, stop: int | None = None):
        for index in range(start, len(screens) if stop is None else stop):
            found = test(screens[index])
            if found:
                return index, found
        return None, None

    def target(lines: list[str]) -> bool:
        return any((word == "Target" or word.startswith("Target \u00b7 ")) and value == position
                   for word, value in zip(lines, lines[1:]))
    core = re.compile(rf"^Core: .+\(Target {re.escape(position)}, A p\d{{4}}, B p\d{{4}}\) added \(\d+ twists in the draft\)$")
    named, _ = first(target, 0)
    if named is None:
        return list(CYCLE_PARTS)
    setup, _ = first(lambda lines: f"for {position}, the Target" in lines, named)
    added, _ = first(lambda lines: any(core.match(text) for text in lines), named)
    if setup is None or added is None:
        return [part for part, at in (("set up", setup), ("added", added)) if at is None] + list(CYCLE_PARTS[3:])
    filled, count = first(lambda lines: next((match.group(1) for match in map(CYCLE_FILLED.match, lines) if match), None),
                          max(setup, added + 1))
    if filled is None:
        return list(CYCLE_PARTS[3:])
    checked, _ = first(lambda lines: any(text in CYCLE_CHECKED for text in lines), filled)
    if checked is None:
        return list(CYCLE_PARTS[4:])
    done = re.compile(rf"^Committed \S+: operation \({count} twists\) \({count} moves\)$")
    return [] if checked < len(screens) - 1 and any(done.match(text) for text in screens[-1]) else ["committed"]


STAR = "d03-e-star"
STAR_MACRO = "Three-cycle on roles"


def star_position() -> str:
    """The position the star cycle's fixture names, from its task."""
    task = next(row for row in _load("fixtures.json")["fixtures"] if row["id"] == CYCLE_FIXTURE)["task"]
    return re.search(r"\bp\d{4}\b", task).group(0)


def star_steps(position: str) -> list[str]:
    return ["start", "wait 2000 ms", f"command target.current.set {position}", "command setup.search",
            f"command macro.add {STAR_MACRO}", "command setup.row.use 1", "wait 1000 ms", "command operation.execute",
            "wait 1500 ms"]


def expect_star(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """E12 in sample mode: the six parts of one star cycle for the fixture's Target, each on a dump of its own moment.
    Before the commit the cycle lacks only its commit; the word committed is the setup row, the star's four twists
    and the row undone; and no step counts an error."""
    position = star_position()
    steps = [dump.get("do") for dump in dumps]
    if steps != star_steps(position):
        return [f"the steps written were {steps}"]
    problems = []
    missing = cycle_missing(position, dumps)
    if missing:
        problems.append(f"the dumps do not show the cycle's parts: {missing}")
    if cycle_missing(position, dumps[:7]) != ["committed"]:
        problems.append(f"before the commit the cycle lacks {cycle_missing(position, dumps[:7])}, not only its commit")
    if cycle_missing(position, dumps[:2]) != list(CYCLE_PARTS):
        problems.append("the cycle's Target is named before the row that names it")
    filled = next((match for text in _lines(dumps[5]) for match in [CYCLE_FILLED.match(text)] if match), None)
    row = next((re.match(r"^1  len (\d+)  ", text) for text in _lines(dumps[5]) if text.startswith("1  len ")), None)
    if filled is None or row is None or int(filled.group(1)) != 2 * int(row.group(1)) + 4:
        problems.append("after the fill the draft is not row 1, the star's four twists and row 1 undone")
    for index, dump in enumerate(dumps):
        errors = dump.get("errors", {})
        if errors.get("lamp") is not True or errors.get("count") != 0 or errors.get("failures") != 0:
            problems.append(f"step {index}: the error lamp is {errors!r}")
    return problems


# The track's scripts and their expectations: {script name: expect(dumps, source, state) -> problems}.
# E10 (ADR-D03.63): the glance kit's scripts, one for each state of the kit, each with the kit's own expectation.
GLANCE = glance.expectations()
EXPECT: dict = {"d03-e-ladder": expect_ladder, STAR: expect_star, **GLANCE}
IN_SAMPLE_MODE = {"d03-e-ladder", STAR, *GLANCE}
ON_FIXTURE: set = set()


def register(run) -> None:
    """Registers the track's expectations in d02_run's tables (run is the d02_run module)."""
    run.EXPECT.update(EXPECT)
    run.IN_SAMPLE_MODE.update(IN_SAMPLE_MODE)
    run.ON_FIXTURE.update(ON_FIXTURE)
