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
JUMP_REFUSED, JUMP_REASON = 14, "run it with no argument, then type the orbit's two digits"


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


# A20 (ADR-D01.2; D03-P-02): rows that load a theme and a layout file. `theme.select` with a family's id selects that
# family, as one step of the layout history, and an id that names no family is refused. `file.layout.apply` is a
# draft row with no key (CR-D03-25): the file is checked whole, its layouts become saved layouts, the frame shows the
# first of them, and the layout history gains the one step "Layout file". A file that fails loads nothing.
FILES = "d03-a-files"
FILES_STEPS = ["start", "command theme.select paper", "command theme.select graphite", "command theme.select slate",
               "command file.layout.check sample-layouts.json", "command file.layout.apply sample-layouts.json", "command layout.undo",
               "command file.layout.apply damaged-layouts.json", "command file.layout.apply none.json",
               "command work.layout.set layout:user:Plain"]
# The theme family in use after each step (None: the family the sample opens in).
FILES_THEME = [None, "paper"] + ["graphite"] * 8
# After each step: the layout in use, the saved layouts and the writes of the user's store.
FILES_LOADED = ["Wide views", "Plain"]
FILES_KEPT = [("solve", [], 0)] * 5 + [("user:Wide views", FILES_LOADED, 2)] + [("solve", FILES_LOADED, 2)] * 3 + [("user:Plain", FILES_LOADED, 2)]
# The layout history after each step from the second theme on: its step count past that step's, and the name of the
# step it stands at. The load is one step; its undo stands at the theme's step again; a refusal makes none.
FILES_THEME_STEP, FILES_STEP = "Appearance: theme graphite", "Layout file"
FILES_HISTORY = {2: (0, FILES_THEME_STEP), 3: (0, FILES_THEME_STEP), 4: (0, FILES_THEME_STEP), 5: (1, FILES_STEP), 6: (1, FILES_THEME_STEP),
                 7: (1, FILES_THEME_STEP), 8: (1, FILES_THEME_STEP), 9: (1, "Workspace: Plain")}
FILES_SAID = {3: "no theme family is named slate; the families are graphite, paper",
              4: "sample-layouts.json: 2 layouts, each a legal arrangement",
              5: "Loaded 2 layouts from sample-layouts.json; showing Wide views",
              7: "damaged-layouts.json is refused whole: Editor over views: the stored arrangement tabs a pane over the Global and Local views",
              8: "no file is named none.json"}


def expect_files(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    steps = [dump.get("do") for dump in dumps]
    if steps != FILES_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    if any(dump.get("sample") is not True for dump in dumps):
        problems.append("a step ran outside sample mode")
    opened = ((dumps[0].get("d03") or {}).get("a") or {}).get("theme")
    if opened not in ("graphite", "paper"):
        problems.append(f"the sample opens in the theme family {opened!r}")
    history = [list(((dump.get("d03") or {}).get("c_views") or {}).get("layout_steps") or [None, None]) for dump in dumps]
    base = history[2][0]
    # Graphite after paper is always a change, so it is always one step.
    if not isinstance(base, int) or history[1][0] != base - 1 or history[2][1] != FILES_THEME_STEP:
        problems.append(f"the layout history is {history[1]!r} after paper and {history[2]!r} after graphite")
        base = None
    for step, (dump, theme, (in_use, saved, writes)) in enumerate(zip(dumps, FILES_THEME, FILES_KEPT)):
        found = ((dump.get("d03") or {}).get("a") or {}).get("theme")
        if found != (theme or opened):
            problems.append(f"step {step}: the theme family is {found!r}, not {theme or opened!r}")
        kept = ((dump.get("d03") or {}).get("c_views") or {}).get("layouts") or {}
        shown = (kept.get("in_use"), kept.get("saved"), kept.get("writes"))
        if shown != (in_use, saved, writes):
            problems.append(f"step {step}: the layouts are {shown!r}, not {(in_use, saved, writes)!r}")
        if in_use.startswith("user:") and kept.get("rearranged") is not False:
            problems.append(f"step {step}: the loaded layout {in_use} reads as rearranged")
        if base is not None and step in FILES_HISTORY:
            more, name = FILES_HISTORY[step]
            if history[step] != [base + more, name]:
                problems.append(f"step {step}: the layout history is {history[step]!r}, not {[base + more, name]!r}")
        if step in FILES_SAID and not any(FILES_SAID[step] in str(text) for _, text in dump.get("lines") or []):
            problems.append(f"step {step}: the frame does not say {FILES_SAID[step]!r}")
        errors = dump.get("errors") or {}
        if errors.get("count") != 0 or errors.get("failures") != 0:
            problems.append(f"step {step}: the error lamp is {errors!r}")
    return problems


EXPECT[FILES] = expect_files
IN_SAMPLE_MODE.add(FILES)


# A21 (ADR-D01.7; D03-P-13): a shortened label's full text in the status line. The line above the views is a label
# that shortens. A refusal far longer than the window is wide is drawn shortened there, and while the pointer is on
# it the routed view's status line shows the whole line; it goes when the pointer leaves, and comes back with the
# pointer. The dump's lines hold each label's whole text under its group, so the status line's copy is the line of
# a view's group. That a label which fits writes nothing is the Look Lab check's and the console test's.
FULL = "d03-a-full-text"
FULL_FILE = ("a-layout-file-whose-name-is-much-longer-than-the-line-above-the-views-can-show-at-any-width-this-script-is-played-at-"
             "so-that-the-line-is-drawn-shortened-and-its-full-text-is-what-the-status-line-of-the-routed-view-shows-while-the-pointer-"
             "is-on-it-and-only-then-as-the-design-system-says-of-every-text-slot-that-has-no-fixed-width-and-shortens-what-does-not-fit-"
             "and-keeps-the-whole-text-for-the-pointer.json")
FULL_STEPS = ["start", f"command file.layout.check {FULL_FILE}", "hover FrameNotice", "hover OrbitRail",
              f"command file.layout.check {FULL_FILE}", "hover FrameNotice"]
FULL_REFUSAL = "no file is named " + FULL_FILE
# After each step: whether the line above the views says the refusal, and whether a view's status line shows it whole.
FULL_SAID = [False, True, True, True, True, True]
FULL_SHOWN = [False, False, True, False, False, True]


def expect_full_text(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    steps = [dump.get("do") for dump in dumps]
    if steps != FULL_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    for step, (dump, said, shown) in enumerate(zip(dumps, FULL_SAID, FULL_SHOWN)):
        lines = [(str(group), str(text)) for group, text in dump.get("lines") or []]
        notices = sorted({text for group, text in lines if group == "frame" and FULL_REFUSAL in text})
        if len(notices) != (1 if said else 0):
            problems.append(f"step {step}: the frame's line says the refusal in {len(notices)} lines")
            continue
        views = sorted(group for group, text in lines if group.startswith("view:") and FULL_REFUSAL in text)
        if shown and (len(views) != 1 or (views[0], notices[0]) not in lines):
            problems.append(f"step {step}: the views whose status line shows the full text are {views!r}, not one with the whole line")
        if not shown and views:
            problems.append(f"step {step}: {views!r} shows the frame's line in its status line")
    return problems


EXPECT[FULL] = expect_full_text
IN_SAMPLE_MODE.add(FULL)


def register(run) -> None:
    """Registers the track's expectations in d02_run's tables (run is the d02_run module); never rebinds them."""
    run.EXPECT.update(EXPECT)
    run.IN_SAMPLE_MODE.update(IN_SAMPLE_MODE)
