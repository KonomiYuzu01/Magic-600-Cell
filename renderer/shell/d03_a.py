"""ADR-D03, track A (registry and reach): the expectations of the track's scripts (d02_scripts/d03-a-<name>.json).

d02_run.py loads this file and calls register() once, in track order (build step A0). The track adds its expectations
here, as d02_layout.py adds its own, and never edits d02_run.py.
"""
from __future__ import annotations

import re

# The track's scripts and their expectations: {script name: expect(dumps, source, state) -> problems}.
EXPECT: dict = {}
# The track's scripts that run in sample mode (--sample).
IN_SAMPLE_MODE: set = set()


def capture_only(steps: list[str]):
    """A capture-only script's expectation: the steps played are the script's, and the frame's error lamp counts no
    failure. It judges nothing else: the script is played for its pictures (tools/cloud/windows/capture.ps1)."""
    def expect(dumps: list[dict], source: dict, state: str | None) -> list[str]:
        played = [dump.get("do") for dump in dumps]
        problems = [] if played == steps else [f"the steps written were {played}"]
        for dump in dumps:
            errors = dump.get("errors") or {}
            if errors.get("lamp") is not True or errors.get("count") != 0 or errors.get("failures") != 0:
                problems.append(f"step {dump.get('step')}: the error lamp is {errors!r}")
        return problems
    return expect


# Block 3's capture script (the integrator's request, 7 December 2026): the radial editor (A18), a setting shown at
# its live control and the palette's Settings group (A19), and a level's card with its reward line (E7, E8).
MENUS = "d03-a-menus"
MENUS_STEPS = ["start", "wait 2500 ms", "command radial.edit radial.view", "wait 1500 ms", "chord Escape",
               "command settings.show appearance.density", "wait 1501 ms", "chord F1", "text settings", "wait 1200 ms",
               "chord Escape", "command learn.card.open LV8", "wait 2501 ms"]
EXPECT[MENUS] = capture_only(MENUS_STEPS)
IN_SAMPLE_MODE.add(MENUS)


# A23 (ADR-D01.19, .64; D03-L-09): the typed orbit jump as a row. `orbit.jump` is a draft row with no key (CR-D03-24)
# that arms the jump the rail's held key holds: the rail says O and the digits typed beside its label, two digits
# select the working orbit and the jump lets go, Esc lets go with nothing selected, and a pair that names no orbit
# selects nothing. The row takes no argument.
JUMP = "d03-a-jump"
JUMP_ROW = "orbit.jump"
JUMP_STEPS = ["start", "wait 2500 ms", f"command {JUMP_ROW}", "chord 1", "chord 2", f"command {JUMP_ROW}", "chord 0", "chord Escape",
              f"command {JUMP_ROW}", "chord 0", "chord 5", f"command {JUMP_ROW}", "chord 9", "chord 9", f"command {JUMP_ROW} O05"]
# What the rail says of the jump after each step (None while nothing is armed).
JUMP_SAID = [None, None, "O__", "O1_", None, "O__", "O0_", None, "O__", "O0_", None, "O__", "O9_", None, None]
# The working orbit from a step on; before the first of them it is the orbit the sample opens on.
JUMP_ORBIT = {4: "O12", 10: "O05"}
# The step at which the row is refused, and its reason on the frame's line from then on.
JUMP_REFUSED, JUMP_REASON = 14, "it takes no argument: the next two digits name the orbit"


def jump_said(dump: dict) -> list[str]:
    """What the screen says of a typed jump: the lines that read O and two places, of which one at least is blank."""
    return sorted({str(text) for _, text in dump.get("lines") or [] if re.fullmatch(r"O[0-9_]{2}", str(text)) and "_" in str(text)})


def working_orbits(dump: dict) -> list:
    """The ids of the rail's working cells as drawn (one, on a rail that shows)."""
    rail = ((dump.get("d03") or {}).get("d") or {}).get("rail") or []
    return [cell.get("id") for cell in rail if isinstance(cell, dict) and cell.get("working") is True]


def expect_jump(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    steps = [dump.get("do") for dump in dumps]
    if steps != JUMP_STEPS:
        return [f"the steps written were {steps}"]
    opened = working_orbits(dumps[0])
    if len(opened) != 1:
        return [f"the rail opens with the working orbits {opened!r}"]
    problems, orbit = [], opened[0]
    for i, (dump, said) in enumerate(zip(dumps, JUMP_SAID)):
        orbit = JUMP_ORBIT.get(i, orbit)
        if working_orbits(dump) != [orbit]:
            problems.append(f"step {i}: the working orbit is {working_orbits(dump)!r}, not {orbit}")
        if jump_said(dump) != ([said] if said else []):
            problems.append(f"step {i}: the rail says {jump_said(dump)!r} of the jump, not {said!r}")
        refused = any(group == "frame" and JUMP_REASON in str(text) for group, text in dump.get("lines") or [])
        if refused is not (i >= JUMP_REFUSED):
            problems.append(f"step {i}: the frame {'says' if refused else 'does not say'} the row's refusal")
    return problems


EXPECT[JUMP] = expect_jump
IN_SAMPLE_MODE.add(JUMP)


def register(run) -> None:
    """Registers the track's expectations in d02_run's tables (run is the d02_run module); never rebinds them."""
    run.EXPECT.update(EXPECT)
    run.IN_SAMPLE_MODE.update(IN_SAMPLE_MODE)
