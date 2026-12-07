"""ADR-D03, track A (registry and reach): the expectations of the track's scripts (d02_scripts/d03-a-<name>.json).

d02_run.py loads this file and calls register() once, in track order (build step A0). The track adds its expectations
here, as d02_layout.py adds its own, and never edits d02_run.py.
"""
from __future__ import annotations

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


def register(run) -> None:
    """Registers the track's expectations in d02_run's tables (run is the d02_run module); never rebinds them."""
    run.EXPECT.update(EXPECT)
    run.IN_SAMPLE_MODE.update(IN_SAMPLE_MODE)
