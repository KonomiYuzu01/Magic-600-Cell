"""ADR-D03, track D (dumps, documents and editor inputs): the expectations of the track's scripts (d02_scripts/d03-d-<name>.json).

d02_run.py loads this file and calls register() once, in track order (build step A0). The track adds its expectations
here, as d02_layout.py adds its own, and never edits d02_run.py; register() adds to d02_run's tables and never
rebinds them.

D1 (D03-T-08), the text dumps of every surface: `shape(dump)` checks one dump line's shape on synthetic dumps, and the
`d03-d-dump` script (gate sitting row 9) dumps each layout once in sample mode. A dump holds only what is on screen:
the screen's lines in their groups (ScreenText, with item lists, trees, the code editor's lines in view and button
tooltips) and, in the d03 object, track D's fields naming the layout shown. It never holds the samples behind a slot,
a defect list or source.
"""
from __future__ import annotations

import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
# The workspaces in their order (tools/looklab/data/design/workspaces.json), each one layout of the frame.
WORKSPACES = tuple(w["id"] for w in json.loads(
    (ROOT / "tools" / "looklab" / "data" / "design" / "workspaces.json").read_text(encoding="utf-8"))["workspaces"])
# ScreenText's groups: the frame, a view, a dock panel, an overlay, the key map, the rail and a free view's binding chip.
GROUP = re.compile(r"frame|keymap|rail|(view|panel|overlay|binding):\S.*")
# Track D's fields in the d03 object, and the keys a dump never holds there: what lies behind the screen.
D_FIELDS = {"workspace": str, "focus_mode": bool, "pair_maximised": bool}
BEHIND = frozenset({"samples", "sample_rows", "defects", "defect", "faults", "fault", "plant", "planted", "sealed",
                    "source", "sources", "expected", "answer", "answers"})

DUMP_STEPS = ["start", "wait 3000 ms"] + [step for w in WORKSPACES for step in (f"command workspace.set layout:{w}", "wait 1500 ms")]


def hidden_keys(value, path: str = "d03") -> list[str]:
    """The paths of keys under the d03 object that name what lies behind the screen."""
    found = []
    if isinstance(value, dict):
        for key, inner in value.items():
            if str(key).lower() in BEHIND:
                found.append(f"{path}.{key}")
            found += hidden_keys(inner, f"{path}.{key}")
    elif isinstance(value, list):
        for i, inner in enumerate(value):
            found += hidden_keys(inner, f"{path}[{i}]")
    return found


def shape(dump: dict) -> list[str]:
    """One dump line's shape (D1): its lines are [group, text] pairs in ScreenText's groups, each text shown words
    with no trailing space; its d03 object is an object, track D's fields are typed, and no key there names a sample,
    a defect or source."""
    problems = []
    lines = dump.get("lines")
    if not isinstance(lines, list):
        return ["the dump has no lines"]
    for i, line in enumerate(lines):
        if not (isinstance(line, list) and len(line) == 2 and all(isinstance(part, str) for part in line)):
            problems.append(f"line {i} is not a [group, text] pair: {line!r}")
            continue
        group, text = line
        if not GROUP.fullmatch(group):
            problems.append(f"line {i} has the group {group!r}")
        if not text.strip() or text != text.rstrip():
            problems.append(f"line {i} in {group} is blank or ends in a space: {text!r}")
    d03 = dump.get("d03")
    if not isinstance(d03, dict):
        return problems + ["the dump has no d03 object"]
    problems += [f"the dump holds {path}, which is not on screen" for path in hidden_keys(d03)]
    fields = d03.get("d")
    if fields is None:
        # Review minor 3: RowsD writes its fields only once ShellJumble's D02Driver has handed it the frame.
        problems.append("track D's fields are missing: RowsD.Frame is not set (D02Driver sets it when a scripted run starts)")
    elif not isinstance(fields, dict) or set(fields) != set(D_FIELDS):
        problems.append(f"track D's fields are {fields!r}, expected {sorted(D_FIELDS)}")
    else:
        for key, kind in D_FIELDS.items():
            if type(fields[key]) is not kind:
                problems.append(f"d03.d.{key} is {fields[key]!r}, not a {kind.__name__}")
        if fields["workspace"] not in WORKSPACES:
            problems.append(f"d03.d.workspace is {fields['workspace']!r}, no workspace of workspaces.json")
    return problems


def expect_dump(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """D1 in sample mode (gate sitting row 9): one dump of each layout. Every dump has D1's shape; after each layout's
    wait, track D's fields name that workspace and the screen reads some words in a view or panel; the error lamp
    counts no failure."""
    if [dump.get("do") for dump in dumps] != DUMP_STEPS:
        return [f"the steps written were {[dump.get('do') for dump in dumps]}"]
    problems = []
    if dumps[0].get("sample") is not True:
        problems.append("the dump script runs outside sample mode")
    for i, dump in enumerate(dumps):
        problems += [f"step {i}: {problem}" for problem in shape(dump)]
        errors = dump.get("errors", {})
        if errors.get("count") != 0 or errors.get("failures") != 0:
            problems.append(f"step {i}: error lamp is {errors!r}")
    for k, workspace in enumerate(WORKSPACES):
        i = 3 + 2 * k
        shown = ((dumps[i].get("d03") or {}).get("d") or {}).get("workspace")
        if shown != workspace:
            problems.append(f"step {i}: the frame shows the workspace {shown!r}, expected {workspace!r}")
        if not any(isinstance(line, list) and line and str(line[0]).startswith(("view:", "panel:"))
                   for line in dumps[i].get("lines", [])):
            problems.append(f"step {i}: the {workspace} layout reads no words in a view or a panel")
    return problems


# The track's scripts and their expectations: {script name: expect(dumps, source, state) -> problems}.
EXPECT: dict = {"d03-d-dump": expect_dump}
# The scripts that run in sample mode, and those that need a sample state's session fixture.
IN_SAMPLE_MODE: set = {"d03-d-dump"}
ON_FIXTURE: set = set()


def register(run) -> None:
    """Registers the track's expectations in d02_run's tables (run is the d02_run module); adds, never rebinds."""
    run.EXPECT.update(EXPECT)
    run.IN_SAMPLE_MODE.update(IN_SAMPLE_MODE)
    run.ON_FIXTURE.update(ON_FIXTURE)
