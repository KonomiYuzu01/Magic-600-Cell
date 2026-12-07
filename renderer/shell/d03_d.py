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
D_FIELDS = {"workspace": str, "focus_mode": bool, "pair_maximised": bool, "status": list, "rail": list, "keymap": list,
            "echo": list}
# D-F1, D-F2: the keys of a drawn rail cell and of a drawn key cap; a cap's states as the key map draws them.
RAIL_KEYS = {"id", "group", "status", "solved", "next", "working", "lock"}
CAP_KEYS = {"row", "key", "legend", "state", "changed", "label"}
CAP_STATES = {"bound", "unbound", "held", "out_of_context", "twist", "disclosed", "armed"}
# CS M6 (framework section 0.3): the status patterns' roles and their shape words, as status-patterns.json names them.
PATTERN_SHAPES = {role: entry["shape"] for role, entry in json.loads(
    (ROOT / "tools" / "looklab" / "data" / "design" / "status-patterns.json").read_text(encoding="utf-8"))["patterns"].items()}
VIEWS = ("Global", "Local")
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
        if isinstance(fields["status"], list):
            problems += status_problems(fields["status"], dump.get("status_patterns"))
        if isinstance(fields["rail"], list):
            problems += rail_problems(fields["rail"])
        if isinstance(fields["keymap"], list):
            problems += keymap_problems(fields["keymap"])
        if isinstance(fields["echo"], list) and not all(isinstance(line, str) and line.strip() for line in fields["echo"]):
            problems.append(f"d03.d.echo holds a line that is no text: {fields['echo']!r}")

    return problems


def rail_problems(rail: list) -> list[str]:
    """D-F1: each drawn rail cell has its id, group, status, marks and lock, and either a level from 0 to 1 or the
    track's word; a rail draws 35 cells or none."""
    problems = []
    if rail and len(rail) != 35:
        problems.append(f"d03.d.rail has {len(rail)} cells, not the rail's 35")
    for i, cell in enumerate(rail):
        if not isinstance(cell, dict) or not RAIL_KEYS <= set(cell) or len(set(cell) - RAIL_KEYS) != 1:
            problems.append(f"d03.d.rail[{i}] is {cell!r}")
            continue
        extra = (set(cell) - RAIL_KEYS).pop()
        if extra == "level" and not (isinstance(cell["level"], (int, float)) and 0 <= cell["level"] <= 1):
            problems.append(f"d03.d.rail[{i}]: the level {cell['level']!r}")
        elif extra == "track" and cell["track"] not in ("unknown", "undefined"):
            problems.append(f"d03.d.rail[{i}]: the track {cell['track']!r}")
        elif extra not in ("level", "track"):
            problems.append(f"d03.d.rail[{i}] has {extra!r}, neither a level nor a track")
    return problems


def keymap_problems(caps: list) -> list[str]:
    """D-F2: each drawn key cap has its row, key, legend, state (as the key map draws it), change mark and label."""
    problems = []
    for i, cap in enumerate(caps):
        if not isinstance(cap, dict) or set(cap) != CAP_KEYS:
            problems.append(f"d03.d.keymap[{i}] is {cap!r}")
        elif cap["state"] not in CAP_STATES:
            problems.append(f"d03.d.keymap[{i}]: the state {cap['state']!r}")
    return problems


def on_screen(status_patterns) -> list[tuple[str, str, list[str]]]:
    """CS M6: the status patterns the line's status_patterns object reports drawn: sent, with a shape, and drawn on a
    piece in Global or Local; each as (role, shape word, views)."""
    if not isinstance(status_patterns, dict) or status_patterns.get("sent") is not True:
        return []
    shown = []
    for role, entry in (status_patterns.get("statuses") or {}).items():
        shape = ((entry or {}).get("pattern") or {}).get("shape")
        views = [view for view, key in zip(VIEWS, ("global", "local")) if drawn((entry or {}).get(key))]
        if shape and views:
            shown.append((role, shape, views))
    return shown


def drawn(count) -> bool:
    """A view's count of drawn pieces: a positive integer is drawn; anything else (a missing, negative or non-numeric
    value) is not, and status_problems names the bad value."""
    return isinstance(count, int) and not isinstance(count, bool) and count > 0


def status_problems(status: list, status_patterns) -> list[str]:
    """d03.d.status lists exactly the status patterns on screen, in order, each with its role, the shape word that
    status-patterns.json gives that role, and the views that draw it."""
    problems = []
    if isinstance(status_patterns, dict):
        for role, entry in (status_patterns.get("statuses") or {}).items():
            for key in ("global", "local"):
                value = (entry or {}).get(key, 0)
                if not isinstance(value, int) or isinstance(value, bool) or value < 0:
                    problems.append(f"status_patterns.statuses.{role}.{key} is {value!r}, not a count of pieces")
    listed = []
    for i, entry in enumerate(status):
        if not (isinstance(entry, dict) and set(entry) == {"role", "shape", "views"}):
            problems.append(f"d03.d.status[{i}] is {entry!r}, not {{role, shape, views}}")
            continue
        if PATTERN_SHAPES.get(entry["role"]) != entry["shape"]:
            problems.append(f"d03.d.status[{i}]: the role {entry['role']!r} with the shape {entry['shape']!r} is not "
                            "a status pattern of status-patterns.json")
        if not entry["views"] or any(view not in VIEWS for view in entry["views"]):
            problems.append(f"d03.d.status[{i}]: the views {entry['views']!r}")
        listed.append((entry["role"], entry["shape"], entry["views"]))
    wanted = on_screen(status_patterns)
    if listed != wanted:
        problems.append(f"d03.d.status lists {[r for r, _, _ in listed]}, but the patterns on screen are "
                        f"{[(r, s, v) for r, s, v in wanted]}")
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


DOCUMENT_STEPS = ["start", "wait 3000 ms", "command file.document.open sample-log", "wait 1000 ms",
                  "command file.document.open sweep.6cs", "command file.document.compile", "wait 1500 ms"]
SAMPLE_DOCUMENTS = ["session", "mid.sample-log", "endgame.sample-log", "bad-hash.sample-log", "census.6cs", "sweep.6cs"]
SAMPLE_LOGS = ["mid.sample-log", "endgame.sample-log", "bad-hash.sample-log"]


def expect_documents(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """D3 and D4 in sample mode (gate sitting row 10): the six sample documents come back by the restore, in their
    order, sweep.6cs alone marked changed on disk; the failed log's problem is there from the start; file.document.open
    with "sample-log" opens the searchable list on the three logs; with "sweep.6cs" it activates that tab; a compile of
    it gives it a lamp; every dump keeps D1's shape and the error lamp counts no failure. The caret's state and a drag
    from the rail are the attended row's: no row a script sends moves the caret or drags."""
    if [dump.get("do") for dump in dumps] != DOCUMENT_STEPS:
        return [f"the steps written were {[dump.get('do') for dump in dumps]}"]
    problems = []
    if dumps[0].get("sample") is not True:
        problems.append("the documents script runs outside sample mode")
    for i, dump in enumerate(dumps):
        problems += [f"step {i}: {problem}" for problem in shape(dump)]
        errors = dump.get("errors", {})
        if errors.get("count") != 0 or errors.get("failures") != 0:
            problems.append(f"step {i}: error lamp is {errors!r}")
        docs = dump.get("documents", {})
        tabs = docs.get("tabs", [])
        if [tab.get("id") for tab in tabs] != SAMPLE_DOCUMENTS:
            problems.append(f"step {i}: the documents are {[tab.get('id') for tab in tabs]}")
        disk = [tab.get("id") for tab in tabs if tab.get("diskChanged")]
        if disk != ["sweep.6cs"]:
            problems.append(f"step {i}: the documents marked changed on disk are {disk}")
        if "final hash does not match" not in docs.get("problems", []):
            problems.append(f"step {i}: the failed log's problem is missing: {docs.get('problems')!r}")
    listed = dumps[2].get("documents", {})
    if listed.get("list") is not True or listed.get("list_rows") != SAMPLE_LOGS:
        problems.append(f"step 2: the list is {listed.get('list')!r} with {listed.get('list_rows')!r}")
    if dumps[0].get("documents", {}).get("list") is not False:
        problems.append("step 0: the list is open before it is asked for")
    if dumps[4].get("documents", {}).get("active") != "sweep.6cs":
        problems.append(f"step 4: the active document is {dumps[4].get('documents', {}).get('active')!r}")
    lamp = {tab.get("id"): tab.get("lamp") for tab in dumps[6].get("documents", {}).get("tabs", [])}.get("sweep.6cs")
    if lamp not in ("Clean", "Problems"):
        problems.append(f"step 6: sweep.6cs's lamp after its compile is {lamp!r}")
    return problems


# The track's scripts and their expectations: {script name: expect(dumps, source, state) -> problems}.
EXPECT: dict = {"d03-d-dump": expect_dump, "d03-d-documents": expect_documents}
# The scripts that run in sample mode, and those that need a sample state's session fixture.
IN_SAMPLE_MODE: set = {"d03-d-dump", "d03-d-documents"}
ON_FIXTURE: set = set()


def register(run) -> None:
    """Registers the track's expectations in d02_run's tables (run is the d02_run module); adds, never rebinds."""
    run.EXPECT.update(EXPECT)
    run.IN_SAMPLE_MODE.update(IN_SAMPLE_MODE)
    run.ON_FIXTURE.update(ON_FIXTURE)
