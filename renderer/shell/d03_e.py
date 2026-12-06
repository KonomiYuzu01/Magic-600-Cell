"""ADR-D03, track E (learning and the run): the expectations of the track's scripts (d02_scripts/d03-e-<name>.json).

d02_run.py loads this file and calls register() once, in track order (build step A0). The track adds its expectations
here, as d02_layout.py adds its own, and never edits d02_run.py; it adds entries to EXPECT, ON_FIXTURE and
IN_SAMPLE_MODE and never rebinds those names.
"""
from __future__ import annotations

import json
from pathlib import Path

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
    session.practice once, so each view carries one practice mark, opens the level's fixture and says its task; a
    second Try neither marks again nor is refused."""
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
    if (tried.get("d03") or {}).get("learn") != {"card": "LV3", "task": "LV3"}:
        problems.append(f"after Try the ladder reads {(tried.get('d03') or {}).get('learn')!r}")
    if (tried.get("session") or {}).get("practice") != PRACTICE_ON:
        problems.append(f"after Try practice is {(tried.get('session') or {}).get('practice')!r}")
    if task not in _lines(tried):
        problems.append("Try did not say the fixture's task")
    if (again.get("session") or {}).get("practice") != PRACTICE_ON:
        problems.append(f"a second Try changed the practice marks: {(again.get('session') or {}).get('practice')!r}")
    if any("already a practice copy" in text for text in _lines(again)):
        problems.append("a second Try was refused as a practice copy")
    return problems


# The track's scripts and their expectations: {script name: expect(dumps, source, state) -> problems}.
EXPECT: dict = {"d03-e-ladder": expect_ladder}
# d03-e-ladder needs sample mode (session.practice runs only there), but tests/test_renderer_shell.py's D02Host pin
# asserts d02_run.IN_SAMPLE_MODE exactly, so an entry here would fail that shared test. Until the integrator widens the
# pin, the script is played in sample mode by solve_test.py's check unit (play's sample flag) and stays out of the set.
IN_SAMPLE_MODE: set = set()
ON_FIXTURE: set = set()


def register(run) -> None:
    """Registers the track's expectations in d02_run's tables (run is the d02_run module)."""
    run.EXPECT.update(EXPECT)
    run.IN_SAMPLE_MODE.update(IN_SAMPLE_MODE)
    run.ON_FIXTURE.update(ON_FIXTURE)
