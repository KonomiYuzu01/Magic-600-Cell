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
# D15 (ADR-D03.23): the key of the instrument a rail cell draws in the place of its group glyph, the five
# orientation groups and the role of each one's glyph (Chrome/Model/InstrumentPlaceholders.cs).
RAIL_GLYPH = "glyph"
ORIENTATION_GROUPS = ("trivial", "C2", "C5", "D5", "A5")


def orientation_glyph(group) -> str | None:
    """The role of an orientation group's glyph; None for a group that has none."""
    return "orientation.glyph." + group.lower() if group in ORIENTATION_GROUPS else None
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
    track's word; a rail draws 35 cells or none. D15: a cell may also name the instrument drawn in the place of its
    group glyph, which is then its own group's orientation glyph, and a rail draws the instruments on every cell or
    on none."""
    problems = []
    if rail and len(rail) != 35:
        problems.append(f"d03.d.rail has {len(rail)} cells, not the rail's 35")
    with_glyph = [i for i, cell in enumerate(rail) if isinstance(cell, dict) and RAIL_GLYPH in cell]
    if with_glyph and len(with_glyph) != len(rail):
        problems.append(f"d03.d.rail names an instrument on {len(with_glyph)} of its {len(rail)} cells")
    for i, cell in enumerate(rail):
        if not isinstance(cell, dict) or not RAIL_KEYS <= set(cell) or len(set(cell) - RAIL_KEYS - {RAIL_GLYPH}) != 1:
            problems.append(f"d03.d.rail[{i}] is {cell!r}")
            continue
        if RAIL_GLYPH in cell and cell[RAIL_GLYPH] != orientation_glyph(cell["group"]):
            problems.append(f"d03.d.rail[{i}]: the instrument {cell[RAIL_GLYPH]!r} on a cell of group {cell['group']!r}")
        extra = (set(cell) - RAIL_KEYS - {RAIL_GLYPH}).pop()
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


# D9 (ADR-D03.39, .44; T4-Q3 (1); D03-E-12): Compile is Ctrl+B, and every document row is offered in every mode.
COMPILE_KEY = "d03-d-compile-key"
COMPILE_KEY_STEPS = ["start", "wait 3000 ms", "command file.document.open session", "chord Ctrl+B",
                     "command file.document.open sweep.6cs", "chord Ctrl+B", "wait 1000 ms"]
# The key's notice after a compile (KeyNotice.Line): the key, the row's label and the lamp's word.
COMPILE_NOTICE = "Ctrl+B \u00b7 Compile document \u00b7 compiled "
LAMP_WORDS = {"Clean": "clean", "Problems": "with problems"}
DOCUMENT_ROWS = "d03-d-document-rows"
# The rows in the script's order, each with its argument and its label in the command table.
ROWS = (("file.document.new", "log", "New document"), ("file.document.open", "census.6cs", "Open document"),
        ("file.document.save", None, "Save document"), ("file.document.save_as", "copy.6cs", "Save document as"),
        ("file.document.compile", None, "Compile document"), ("file.document.close", None, "Close document"))
# K2 P3: outside sample mode the rows are the open session's. Each step of the script with what the frame says after it, by the
# row's label for a refusal, and whether the log that the first row makes is open then. None: the compile's job may still run.
# The console test K2P3TheRowsScriptSaysWhatTheSessionSays runs the same steps against the same words.
MADE_LOG = "untitled-1"
DOCUMENT_ROWS_SAID = (
    ("wait 3000 ms", None, False),
    ("command file.document.new log", "opened Untitled log 1", True),
    ("command file.document.open census.6cs", "Open document: " "`census.6cs` is not a file of an open folder", True),
    ("command file.document.save", "Save document: " "never saved \u00b7 use Save as", True),
    ("command file.document.save_as copy.6cs", "Save document as: " "the destination names another kind of document", True),
    ("command file.document.compile", None, True),
    ("wait 1000 ms", "compiled clean", True),
    ("command file.document.close", "Close document: " "unsaved changes \u00b7 save or discard before closing", True),
    ("command file.document.close discard", "closed Untitled log 1", False))
DOCUMENT_ROWS_STEPS = ["start"] + [do for do, _said, _open in DOCUMENT_ROWS_SAID]


def frame_lines(dump: dict) -> list[str]:
    return [text for group, text in map(tuple, dump.get("lines") or []) if group == "frame"]


def lamps(dump: dict) -> dict:
    return {tab.get("id"): tab.get("lamp") for tab in (dump.get("documents") or {}).get("tabs", [])}


def lamp_problems(i: int, dump: dict) -> list[str]:
    errors = dump.get("errors", {})
    return [] if errors.get("count") == 0 and errors.get("failures") == 0 else [f"step {i}: error lamp is {errors!r}"]


# The frame has one notice line (ChromeFrame.Say; ADR-D01.24), and a dump holds what is on the screen. In sample mode
# the sample session's task says its end on that line too, ten seconds after the chrome is built (SampleInspect: a
# clock of 0.2 s, fifty ticks), which is where a script's later steps fall. A step's own line that the task's end
# replaced before the step's dump is on no screen. The capture of 8 December 2026 showed it on the log comparison's
# step 16: the run that passed read the task's end 0.4 s before the step's line, and the run that failed read it
# after. The task ends once in a run, so its end may stand in the place of one step's line and no more.
SAMPLE_TASK_END = "Task ok: orbit census (sample)"


def said_problems(dumps: list[dict], said: dict[int, str]) -> list[str]:
    """The steps whose frame does not say the step's line. One step of a run is passed over where the frame reads
    the sample task's end in its place; a second one is a problem like any other."""
    problems, taken = [], False
    for i, line in sorted(said.items()):
        lines = frame_lines(dumps[i])
        if any(line in text for text in lines):
            continue
        if not taken and SAMPLE_TASK_END in lines:
            taken = True
            continue
        problems.append(f"step {i}: the frame does not say {line!r}: {lines!r}")
    return problems


def expect_compile_key(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """D9 in sample mode (ADR-D03.39): Ctrl+B is the compile row's key. On the Session tab nothing compiles: the
    Session tab stays active and no document's lamp changes. On sweep.6cs the key compiles the script: the tab's lamp
    goes from not compiled to clean or to problems, and the key's notice says the lamp's word. Whether the key's
    refusal on the Session tab is said is the shell's router's matter (a key whose row is refused is the session's),
    so it is not judged here."""
    if [dump.get("do") for dump in dumps] != COMPILE_KEY_STEPS:
        return [f"the steps written were {[dump.get('do') for dump in dumps]}"]
    problems = []
    if dumps[0].get("sample") is not True:
        problems.append("the compile key's script runs outside sample mode")
    for i, dump in enumerate(dumps):
        problems += lamp_problems(i, dump)
    active = [(dump.get("documents") or {}).get("active") for dump in dumps]
    if active[2] != "session" or active[3] != "session":
        problems.append(f"steps 2 and 3: the active document is {active[2]!r}, then {active[3]!r}")
    if lamps(dumps[3]) != lamps(dumps[2]):
        problems.append(f"step 3: Ctrl+B on the Session tab changed a lamp: {lamps(dumps[2])!r} to {lamps(dumps[3])!r}")
    if active[4] != "sweep.6cs" or lamps(dumps[4]).get("sweep.6cs") != "NotCompiled":
        problems.append(f"step 4: the active document is {active[4]!r} with the lamp {lamps(dumps[4]).get('sweep.6cs')!r}")
    lamp = lamps(dumps[6]).get("sweep.6cs")
    if lamp not in LAMP_WORDS:
        problems.append(f"step 6: sweep.6cs's lamp after Ctrl+B is {lamp!r}")
    elif not any(COMPILE_NOTICE + LAMP_WORDS[lamp] in line for dump in dumps[5:] for line in frame_lines(dump)):
        problems.append(f"steps 5 and 6: the key's notice is not said: {[frame_lines(dump) for dump in dumps[5:]]!r}")
    if active[6] != "sweep.6cs":
        problems.append(f"step 6: the active document is {active[6]!r}")
    return problems


def expect_document_rows(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """D9 outside sample mode (ADR-D03.44, .2; K2 P3): each of the table's six document rows is offered and does what the
    open session does, or says the session's own reason with the row's label. The log that the first row makes is the one
    document beside the session until the last row closes it, and its lamp is lit by its compile alone."""
    if [dump.get("do") for dump in dumps] != DOCUMENT_ROWS_STEPS:
        return [f"the steps written were {[dump.get('do') for dump in dumps]}"]
    problems = []
    if dumps[0].get("sample") is True:
        problems.append("the document rows' script runs in sample mode")
    for i, dump in enumerate(dumps):
        problems += lamp_problems(i, dump)
    compiled = DOCUMENT_ROWS_STEPS.index("wait 1000 ms")
    for i, (do, said, is_open) in enumerate(DOCUMENT_ROWS_SAID, start=1):
        if said is not None and not any(said in line for line in frame_lines(dumps[i])):
            problems.append(f"step {i}: after {do!r} the frame does not say {said!r}: {frame_lines(dumps[i])!r}")
        # The compile's own step may show the lamp before its answer or after it.
        lit = ["Clean"] if i >= compiled else ["NotCompiled", "Clean"] if i == compiled - 1 else ["NotCompiled"]
        found = lamps(dumps[i])
        if not (found in [{"session": None, MADE_LOG: lamp} for lamp in lit] if is_open else found == {"session": None}):
            problems.append(f"step {i}: after {do!r} the documents are {found!r}")
    return problems


# D10 (ADR-D03.40; ADR-D01.82; T4-Q4 (1); D03-E-17): the import of a checked log is confirmed on a bar across its pane.
IMPORT = "d03-d-import"
IMPORTED = "endgame.sample-log"
IMPORT_STEPS = ["start", "wait 3000 ms", f"command file.document.open {IMPORTED}", "command file.log.import",
                "command file.log.import confirm", "click text Cancel", "command file.log.import",
                "command file.document.open mid.sample-log", f"command file.document.open {IMPORTED}",
                "command file.log.import", "click text Confirm", "command file.document.open bad-hash.sample-log",
                "command file.log.import", "wait 500 ms"]
# The steps after which the question is open on the log, and the step whose press imports it.
IMPORT_ASKED = (3, 4, 6, 9)
IMPORT_DONE = 10
# The bar's question (LogImport.Question) and what the frame says at a step (LogImport's lines; the shell's refusal).
IMPORT_QUESTION = "Import this log as the session?"
IMPORT_SAID = {
    3: f"Import {IMPORTED}? Confirm on the log's pane",
    4: "Confirm is the solver's own action: press Confirm on the log's pane",
    5: f"Import cancelled: {IMPORTED}",
    10: f"Imported {IMPORTED}: 3 moves \u00b7 01:23:45; the layout, the view and the preferences are as they were",
    12: "Import a checked log: the file check did not pass: final hash does not match",
}
# The layout the frame shows, as track D's fields name it: an import changes none of them.
LAYOUT_FIELDS = ("workspace", "focus_mode", "pair_maximised")


def expect_import(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """D10 in sample mode (ADR-D03.40, .41): file.log.import asks on a bar across the checked log's pane, and the
    bar's question is on screen while it is asked. A confirm that is not the bar's press imports nothing and leaves
    the question open; Cancel closes it; showing another document closes it. The bar's Confirm imports the log and
    closes the question, and the layout the frame shows is the one before it. A log whose check failed is refused
    with its gate's words and is never asked about."""
    if [dump.get("do") for dump in dumps] != IMPORT_STEPS:
        return [f"the steps written were {[dump.get('do') for dump in dumps]}"]
    problems = []
    if dumps[0].get("sample") is not True:
        problems.append("the import's script runs outside sample mode")
    for i, dump in enumerate(dumps):
        problems += lamp_problems(i, dump)
        docs = dump.get("documents") or {}
        asked = IMPORTED if i in IMPORT_ASKED else None
        if docs.get("import") != asked or docs.get("import_bar") is not (asked is not None):
            problems.append(f"step {i}: the import asks about {docs.get('import')!r} with its bar "
                            f"{'shown' if docs.get('import_bar') else 'hidden'}, expected {asked!r}")
        shown = any(line == IMPORT_QUESTION for _group, line in map(tuple, dump.get("lines") or []))
        if shown is not (asked is not None):
            problems.append(f"step {i}: the bar's question is {'on' if shown else 'not on'} screen")
        done = IMPORTED if i >= IMPORT_DONE else None
        if docs.get("imported") != done:
            problems.append(f"step {i}: the log imported is {docs.get('imported')!r}, expected {done!r}")
    problems += said_problems(dumps, IMPORT_SAID)
    before, after = ((dumps[i].get("d03") or {}).get("d") or {} for i in (IMPORT_DONE - 1, IMPORT_DONE))
    if [before.get(key) for key in LAYOUT_FIELDS] != [after.get(key) for key in LAYOUT_FIELDS]:
        problems.append(f"step {IMPORT_DONE}: the import changed the layout the frame shows")
    if lamps(dumps[IMPORT_DONE]) != lamps(dumps[IMPORT_DONE - 1]):
        problems.append(f"step {IMPORT_DONE}: the import changed a document's lamp")
    return problems


# D11 (ADR-D03.41; CR-D03-9): "Use this log's layout", the draft row file.log.layout, in sample mode. The dump's
# "c_views" object (RowsC.Dump) gives the pair's arrangement, the centre's panes and the layout history's step count
# with the newest step's name.
LOG_LAYOUT = "d03-d-log-layout"
LAYOUT_LOG = "with-layout.sample-log"
LOG_LAYOUT_STEPS = ["start", "wait 3000 ms", "command file.document.open mid.sample-log", "command file.log.layout",
                    "command file.document.open other-model.sample-log", "command file.log.layout",
                    f"command file.document.open {LAYOUT_LOG}", "command file.log.layout stacked", "wait 500 ms",
                    "command file.log.layout", "command file.log.layout", "command layout.undo", "wait 501 ms"]
# The step whose row applies the layout, the pair's arrangement after each step, and the document shown.
LOG_LAYOUT_DONE = 9
LOG_LAYOUT_PAIRS = ["side"] * 9 + ["stacked", "stacked", "side", "side"]
LOG_LAYOUT_SHOWN = {1: "session", 3: "mid.sample-log", 5: "other-model.sample-log", 7: LAYOUT_LOG, 9: LAYOUT_LOG,
                    10: LAYOUT_LOG, 12: LAYOUT_LOG}
LOG_LAYOUT_CENTRE = f"[pair | document:{LAYOUT_LOG}]"
LOG_LAYOUT_STEP = f"Layout of {LAYOUT_LOG}"
# What the frame says (LogLayout's reasons after the row's label; its line when the layout is used).
LOG_LAYOUT_SAID = {
    3: "Use this log's layout: this log carries no layout",
    5: "Use this log's layout: the log does not pass model_match: model identity does not match",
    7: "Use this log's layout: it takes no argument: it uses the layout of the log shown",
    9: f"Using the layout of {LAYOUT_LOG}; the view and the preferences are as they were",
    10: "Use this log's layout: the layout is arranged so already",
}


def expect_log_layout(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """D11 in sample mode (ADR-D03.41): the row is refused on a log with no layout, on a log that fails model_match
    and with an argument, and nothing moves. On the log that passes model_match it stacks the two main views as one
    step of the layout history named after the log; the log's pane stays, the layout in use keeps its tab and no
    log is imported. Run again it is refused, and layout.undo takes the layout back."""
    if [dump.get("do") for dump in dumps] != LOG_LAYOUT_STEPS:
        return [f"the steps written were {[dump.get('do') for dump in dumps]}"]
    problems = []
    if dumps[0].get("sample") is not True:
        problems.append("the log layout's script runs outside sample mode")
    views = [(dump.get("d03") or {}).get("c_views") or {} for dump in dumps]
    for i, dump in enumerate(dumps):
        problems += lamp_problems(i, dump)
        if views[i].get("pair") != LOG_LAYOUT_PAIRS[i]:
            problems.append(f"step {i}: the pair is {views[i].get('pair')!r}, not {LOG_LAYOUT_PAIRS[i]!r}")
        docs = dump.get("documents") or {}
        if docs.get("imported") is not None or docs.get("import") is not None:
            problems.append(f"step {i}: an import is asked or made: {docs.get('import')!r}, {docs.get('imported')!r}")
        if i in LOG_LAYOUT_SHOWN and docs.get("active") != LOG_LAYOUT_SHOWN[i]:
            problems.append(f"step {i}: the document shown is {docs.get('active')!r}, not {LOG_LAYOUT_SHOWN[i]!r}")
    problems += said_problems(dumps, LOG_LAYOUT_SAID)
    done = LOG_LAYOUT_DONE
    # The log's pane stays at the right of the views, before the row, after it and after layout.undo.
    for i in (done - 1, done, done + 1, done + 2):
        if views[i].get("centre") != LOG_LAYOUT_CENTRE:
            problems.append(f"step {i}: the centre is {views[i].get('centre')!r}, not {LOG_LAYOUT_CENTRE!r}")
    counts = [list(view.get("layout_steps") or [None, None]) for view in views]
    if any(count[1] == LOG_LAYOUT_STEP for count in counts[:done]):
        problems.append(f"a step is named {LOG_LAYOUT_STEP!r} before the row ran: {counts[:done]!r}")
    if counts[done - 1][0] is None or counts[done] != [counts[done - 1][0] + 1, LOG_LAYOUT_STEP]:
        problems.append(f"step {done}: the layout is not one step named {LOG_LAYOUT_STEP!r}: "
                        f"{counts[done - 1]!r} then {counts[done]!r}")
    if counts[done + 1] != counts[done]:
        problems.append(f"step {done + 1}: the refused row moved the layout history: {counts[done + 1]!r}")
    if counts[done + 2][0] != counts[done][0] or counts[done + 2][1] == LOG_LAYOUT_STEP:
        problems.append(f"step {done + 2}: layout.undo did not step back from the log's layout: {counts[done + 2]!r}")
    before, after = ((dumps[i].get("d03") or {}).get("d") or {} for i in (done - 1, done))
    if [before.get(key) for key in LAYOUT_FIELDS] != [after.get(key) for key in LAYOUT_FIELDS]:
        problems.append(f"step {done}: the row changed the layout in use, focus mode or the maximised pair")
    return problems


# D12 (ADR-D03.42): comparing two logs, in sample mode.
LOG_COMPARE = "d03-d-log-compare"
COMPARE_MID, COMPARE_END, COMPARE_SAME = "mid.sample-log", "endgame.sample-log", "with-layout.sample-log"
LOG_COMPARE_STEPS = ["start", "wait 3000 ms", f"command file.document.open {COMPARE_MID}", "command file.log.compare",
                     "command file.log.compare bad-hash.sample-log", f"command file.log.compare {COMPARE_MID}",
                     f"command file.log.compare {COMPARE_END}", f"command file.log.compare {COMPARE_END}",
                     f"command file.log.compare left:{COMPARE_END}", "command layout.undo", "command layout.undo",
                     f"command file.log.compare up:{COMPARE_END}", "click CompareClose",
                     f"command file.log.compare {COMPARE_END}", "command file.document.open census.6cs",
                     f"command file.document.open {COMPARE_SAME}", f"command file.log.compare {COMPARE_MID}",
                     "command file.log.compare", "wait 500 ms"]
# After each step: the log compared with the log shown (none where no comparison shows) and the centre's panes.
_ALONE, _RIGHT = f"[pair | document:{COMPARE_MID}]", f"[pair | [document:{COMPARE_MID} | document:{COMPARE_END}]]"
LOG_COMPARE_WITH = {6: COMPARE_END, 7: COMPARE_END, 8: COMPARE_END, 9: COMPARE_END, 11: COMPARE_END, 13: COMPARE_END,
                    16: COMPARE_MID}
LOG_COMPARE_CENTRE = {2: _ALONE, 3: _ALONE, 4: _ALONE, 5: _ALONE, 6: _RIGHT, 7: _RIGHT,
                      8: f"[pair | [document:{COMPARE_END} | document:{COMPARE_MID}]]", 9: _RIGHT, 10: _ALONE,
                      11: f"[pair | [document:{COMPARE_END} / document:{COMPARE_MID}]]", 12: _ALONE, 13: _RIGHT,
                      14: "[pair | document:census.6cs]", 15: f"[pair | document:{COMPARE_SAME}]",
                      16: f"[pair | [document:{COMPARE_SAME} | document:{COMPARE_MID}]]",
                      17: f"[pair | document:{COMPARE_SAME}]", 18: f"[pair | document:{COMPARE_SAME}]"}
LOG_COMPARE_STEP = f"Compare {COMPARE_MID} with {COMPARE_END}"
# The steps that add one layout-history step: {step: (the step it follows in the history, its name)}. Step 11
# follows step 5, since the two layout.undo steps before it took the history back there. Then the steps that leave
# the history as it was.
LOG_COMPARE_ADDS = {6: (5, LOG_COMPARE_STEP), 8: (7, LOG_COMPARE_STEP), 11: (5, LOG_COMPARE_STEP),
                    12: (11, "Close the comparison"), 13: (12, LOG_COMPARE_STEP),
                    16: (15, f"Compare {COMPARE_SAME} with {COMPARE_MID}"), 17: (16, "Close the comparison")}
LOG_COMPARE_KEEPS = (3, 4, 5, 7)
# What the frame says (LogCompare's reasons after the row's label; its line when two logs are compared).
LOG_COMPARE_SAID = {
    3: "Compare with log: it takes the name of another open log",
    4: "Compare with log: a comparison needs two checked logs: bad-hash.sample-log is not checked: "
       "final hash does not match",
    5: "Compare with log: a log is not compared with itself",
    6: f"Compared {COMPARE_MID} and {COMPARE_END}: saved state different, history different",
    7: "Compare with log: the two logs are compared there already",
    12: "The comparison is closed",
    16: f"Compared {COMPARE_SAME} and {COMPARE_MID}: saved state not known, history equal",
    17: "The comparison is closed",
}
_STATE_DIFFERS = re.compile(r"\ASaved state: different in (\d+) orbits?, (\d+) slots?; 1 orbit unknown\Z")
_ORBIT_LINE = re.compile(r"\AO\d\d: (?:(\d+) slots?: \d+(?:, \d+){0,5}(?: and \d+ more)?|unknown, not compared)\Z")


def compare_line_problems(i: int, lines: list, first: str, second: str) -> list[str]:
    """The result of the mid log against the endgame log: the two logs, the saved-state level with its counts, the
    history level with the last shared entry, the two lengths, then one line for each differing or unknown orbit."""
    head = [f"{first} and {second}", None, "History: different; the last shared entry is 2, C02 R02",
            f"{COMPARE_MID}: 2 entries; {COMPARE_END}: 3 entries" if first == COMPARE_MID
            else f"{COMPARE_END}: 3 entries; {COMPARE_MID}: 2 entries"]
    state = _STATE_DIFFERS.match(lines[1]) if len(lines) > 1 and isinstance(lines[1], str) else None
    if len(lines) < 5 or state is None or [lines[0]] + lines[2:4] != [head[0]] + head[2:]:
        return [f"step {i}: the comparison reads {lines[:5]!r}"]
    orbits = [_ORBIT_LINE.match(line) if isinstance(line, str) else None for line in lines[4:]]
    if any(orbit is None for orbit in orbits):
        return [f"step {i}: an orbit's line reads {[l for l, o in zip(lines[4:], orbits) if o is None][:3]!r}"]
    differing = [int(orbit.group(1)) for orbit in orbits if orbit.group(1)]
    problems = []
    if len(differing) != int(state.group(1)) or sum(differing) != int(state.group(2)) or len(orbits) != len(differing) + 1:
        problems.append(f"step {i}: the saved-state line counts {state.group(1)} orbits and {state.group(2)} slots, "
                        f"and the orbits' lines give {len(differing)} orbits and {sum(differing)} slots, with "
                        f"{len(orbits) - len(differing)} unknown")
    if lines[4:] != sorted(lines[4:]):
        problems.append(f"step {i}: the orbits' lines are not in orbit-id order")
    return problems


def expect_log_compare(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """D12 in sample mode (ADR-D03.42): the row is refused with no other log, with a log whose check failed and with
    the log itself, and nothing moves. With another checked log the two lie side by side as one named step of the
    layout history, and the compared pane's block reads each level and each differing orbit; run again it is
    refused; an edge word moves the compared log as one more step; layout.undo takes the steps back. Close on the
    block, the row with no argument and showing another document end the comparison. No import is asked or made."""
    if [dump.get("do") for dump in dumps] != LOG_COMPARE_STEPS:
        return [f"the steps written were {[dump.get('do') for dump in dumps]}"]
    problems = []
    if dumps[0].get("sample") is not True:
        problems.append("the log comparison's script runs outside sample mode")
    views = [(dump.get("d03") or {}).get("c_views") or {} for dump in dumps]
    for i, dump in enumerate(dumps):
        problems += lamp_problems(i, dump)
        docs = dump.get("documents") or {}
        if docs.get("imported") is not None or docs.get("import") is not None:
            problems.append(f"step {i}: an import is asked or made: {docs.get('import')!r}, {docs.get('imported')!r}")
        wanted = LOG_COMPARE_WITH.get(i)
        lines = list(docs.get("compare") or [])
        if docs.get("compared") != wanted or docs.get("compare_box") is not (wanted is not None) or bool(lines) != (wanted is not None):
            problems.append(f"step {i}: the log compared is {docs.get('compared')!r} with its block "
                            f"{'shown' if docs.get('compare_box') else 'hidden'} and {len(lines)} lines, expected {wanted!r}")
        elif wanted == COMPARE_END:
            problems += compare_line_problems(i, lines, COMPARE_MID, COMPARE_END)
            screen = [text for _group, text in map(tuple, dump.get("lines") or [])]
            if any(line not in screen for line in lines[:4]):
                problems.append(f"step {i}: the block's levels are not on screen: {lines[:4]!r}")
        elif wanted == COMPARE_MID:
            if lines[:3] != [f"{COMPARE_SAME} and {COMPARE_MID}", "Saved state: not known; 1 orbit unknown",
                             "History: equal, 2 entries"] or len(lines) != 4 or not lines[3].endswith(": unknown, not compared"):
                problems.append(f"step {i}: two logs of one saved state read {lines!r}")
        if i in LOG_COMPARE_CENTRE and views[i].get("centre") != LOG_COMPARE_CENTRE[i]:
            problems.append(f"step {i}: the centre is {views[i].get('centre')!r}, not {LOG_COMPARE_CENTRE[i]!r}")
    problems += said_problems(dumps, LOG_COMPARE_SAID)
    counts = [list(view.get("layout_steps") or [None, None]) for view in views]
    for i, (after, name) in LOG_COMPARE_ADDS.items():
        if counts[after][0] is None or counts[i] != [counts[after][0] + 1, name]:
            problems.append(f"step {i}: it is not one layout step named {name!r} after step {after}: "
                            f"{counts[after]!r} then {counts[i]!r}")
    for i in LOG_COMPARE_KEEPS:
        if counts[i] != counts[i - 1]:
            problems.append(f"step {i}: a refused row moved the layout history: {counts[i - 1]!r} then {counts[i]!r}")
    return problems


# D13 (ADR-D03.38; ADR-D01.59): the notebook column in sample mode, in the sample panel census.notebook. The dump's
# "lines" give the words of the slot's panel that shows it: the panel's title, each cell's name, each Run and each
# result. A cell's text is in an editor, which the lines do not read.
NOTEBOOK = "d03-d-notebook"
NOTEBOOK_PANEL = "census.notebook"
NOTEBOOK_TITLE = "Census notebook"
NOTEBOOK_CELLS = ["orbits", "fibres"]
NOTEBOOK_STEPS = ["start", "wait 3000 ms", f"command panel.mount {NOTEBOOK_PANEL}", "click NotebookRun_fibres", "wait 1500 ms",
                  "click NotebookEdit_fibres", "text x", "wait 1500 ms", "chord Ctrl+Enter", "wait 1500 ms",
                  f"command panel.unmount {NOTEBOOK_PANEL}"]
NOTEBOOK_MOUNTED = range(2, 10)
NOTEBOOK_RAN = "= 12"
NOTEBOOK_EDITED = NOTEBOOK_RAN + " \u00b7 edited since this run"
# The results the panel shows after a step: none before a run; the run's; the same result with its note once the cell
# is typed in, and still so a wait later, since an edit runs nothing; the run's again after the run key in the cell.
NOTEBOOK_RESULTS = {2: [], 4: [NOTEBOOK_RAN], 5: [NOTEBOOK_RAN], 6: [NOTEBOOK_EDITED], 7: [NOTEBOOK_EDITED], 9: [NOTEBOOK_RAN]}


def notebook_lines(dump: dict) -> list[str] | None:
    """The words of the panel that shows the notebook: the lines of the one group its title is in, or None."""
    lines = [tuple(line) for line in dump.get("lines") or []]
    groups = {group for group, line in lines if line == NOTEBOOK_TITLE}
    return [line for group, line in lines if group in groups] if len(groups) == 1 else None


def expect_notebook(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """D13 in sample mode (ADR-D03.38): the notebook column shows only while its panel is mounted, with the module's
    cells in its order and Run on each. A cell's run shows its result under it. Typing in the cell runs nothing: no
    run waits, and the result of the run before stays and says that the cell was edited since. The run key in the
    cell runs it again, so the typed cell kept the focus."""
    if [dump.get("do") for dump in dumps] != NOTEBOOK_STEPS:
        return [f"the steps written were {[dump.get('do') for dump in dumps]}"]
    problems = []
    if dumps[0].get("sample") is not True:
        problems.append("the notebook's script runs outside sample mode")
    for i, dump in enumerate(dumps):
        lines = notebook_lines(dump)
        if (lines is not None) is not (i in NOTEBOOK_MOUNTED):
            problems.append(f"step {i}: the notebook's panel is {'shown' if lines is not None else 'not shown'}")
        if lines is None:
            continue
        cells = [line for line in lines if line in NOTEBOOK_CELLS]
        if cells != NOTEBOOK_CELLS or lines.count("Run") != len(NOTEBOOK_CELLS):
            problems.append(f"step {i}: the column's cells are {cells!r} with {lines.count('Run')} Run buttons")
        if i in NOTEBOOK_RESULTS:
            results = [line for line in lines if line.startswith("= ")]
            if results != NOTEBOOK_RESULTS[i]:
                problems.append(f"step {i}: the results under the cells are {results!r}, expected {NOTEBOOK_RESULTS[i]!r}")
            if "pending" in lines:
                problems.append(f"step {i}: a run waits")
    return problems


# D14 (ADR-D01.82; ADR-D01.10; D03-E-16): a checked log as the view of its saved state, in sample mode. The dump's
# "documents.view" is the view of the log shown where its block shows: the scrub's position in the log's history,
# whether that is the saved state, and the view's words. A position before the last entry is a preview.
LOG_VIEW = "d03-d-log-view"
VIEW_LOG = "mid.sample-log"
VIEW_BAD = "bad-hash.sample-log"
LOG_VIEW_STEPS = ["start", "wait 3000 ms", f"command file.document.open {VIEW_LOG}", "click LogViewBack", "click LogViewBack",
                  "click LogViewBack", "command file.document.open census.6cs", f"command file.document.open {VIEW_LOG}",
                  "click LogViewForward", "click LogViewForward", "click LogViewForward",
                  f"command file.document.open {VIEW_BAD}", "command file.document.open session"]
VIEW_COUNT = 2
# The scrub's position after a step, where the view shows: Back stops at the log's start; the scrub stays where it
# was while another document is shown; Forward stops at the saved state. At every other step there is no view.
LOG_VIEW_AT = {2: 2, 3: 1, 4: 0, 5: 0, 7: 0, 8: 1, 9: 2, 10: 2}
VIEW_NOT_DRAWN = "Sample data: the saved state is drawn here once the core draws a second state."
VIEW_NO_REPLAY = "Sample data: the state at this entry is drawn here once the core replays a log."
VIEW_PREVIEWS = {1: ["Preview \u00b7 after entry 1 of 2", "Entry 1: C01 R01", VIEW_NO_REPLAY],
                 0: ["Preview \u00b7 before entry 1 of 2", "The log's start, before C01 R01", VIEW_NO_REPLAY]}
VIEW_SAVED = ["Saved state \u00b7 after entry 2 of 2", "2 moves, 00:12:34"]
_VIEW_ORBITS = re.compile(r"\AOrbits: (\d+) of (\d+) exactly solved, 1 unknown\Z")
_VIEW_PART = r"\d+ (?:not home|in the wrong buffer|misoriented|with an unknown frame)"
_VIEW_ORBIT = re.compile(rf"\AO(\d\d): (?:unknown|{_VIEW_PART}(?:, {_VIEW_PART})*)\Z")


def saved_line_problems(i: int, lines: list) -> list[str]:
    """The saved state's words: the position, what the log says of it, how many orbits are exactly solved with the
    one unknown orbit counted apart, each other orbit once in orbit-id order, and the sample's sentence last."""
    if lines[:2] != VIEW_SAVED or len(lines) < 4 or lines[-1] != VIEW_NOT_DRAWN:
        return [f"step {i}: the saved state reads {lines!r}"]
    counted, orbits = _VIEW_ORBITS.match(lines[2]), [_VIEW_ORBIT.match(line) for line in lines[3:-1]]
    if not counted or not all(orbits):
        return [f"step {i}: the saved state's orbits read {lines[2:-1]!r}"]
    problems = []
    ids = [int(orbit.group(1)) for orbit in orbits]
    if ids != sorted(set(ids)) or len(ids) != int(counted.group(2)) - int(counted.group(1)):
        problems.append(f"step {i}: the orbits listed are {ids!r} with {lines[2]!r}")
    if sum(line.endswith(": unknown") for line in lines[3:-1]) != 1:
        problems.append(f"step {i}: the unknown orbit is not listed once as unknown: {lines[3:-1]!r}")
    return problems


def expect_log_view(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """D14 in sample mode (ADR-D01.82): the checked log's pane is the view of its saved state, with the chip "saved".
    Back steps through the log's entries as a preview and stops at the log's start; the scrub stays where it was
    while another document is shown; Forward comes back to the saved state and stops there. A script, a log whose
    check failed and the session have no view. The view's words are on screen. No import is asked or made and the
    session's history is as it was."""
    if [dump.get("do") for dump in dumps] != LOG_VIEW_STEPS:
        return [f"the steps written were {[dump.get('do') for dump in dumps]}"]
    problems = []
    if dumps[0].get("sample") is not True:
        problems.append("the log view's script runs outside sample mode")
    history = (dumps[0].get("research") or {}).get("history_entries")
    for i, dump in enumerate(dumps):
        problems += lamp_problems(i, dump)
        docs = dump.get("documents") or {}
        if docs.get("imported") is not None or docs.get("import") is not None:
            problems.append(f"step {i}: an import is asked or made: {docs.get('import')!r}, {docs.get('imported')!r}")
        if (dump.get("research") or {}).get("history_entries") != history:
            problems.append(f"step {i}: the session's history moved: {(dump.get('research') or {}).get('history_entries')!r}, not {history!r}")
        view, at = docs.get("view"), LOG_VIEW_AT.get(i)
        if at is None:
            if view is not None:
                problems.append(f"step {i}: {docs.get('active')!r} has a view: {view!r}")
            continue
        if not isinstance(view, dict) or view.get("log") != VIEW_LOG or view.get("count") != VIEW_COUNT \
                or view.get("position") != at or view.get("saved") is not (at == VIEW_COUNT):
            problems.append(f"step {i}: the view is {view!r}, expected {VIEW_LOG} at {at} of {VIEW_COUNT}")
            continue
        lines = list(view.get("lines") or [])
        if at == VIEW_COUNT:
            problems += saved_line_problems(i, lines)
        elif lines != VIEW_PREVIEWS[at]:
            problems.append(f"step {i}: the preview reads {lines!r}, expected {VIEW_PREVIEWS[at]!r}")
        screen = [tuple(line) for line in dump.get("lines") or []]
        missing = [line for line in lines if line not in [text for _group, text in screen]]
        if missing:
            problems.append(f"step {i}: the view's words are not on screen: {missing!r}")
        if (f"binding:document:{VIEW_LOG}", "saved") not in screen:
            problems.append(f"step {i}: the log's pane does not carry the chip \"saved\"")
    return problems


# The track's scripts and their expectations: {script name: expect(dumps, source, state) -> problems}.
EXPECT: dict = {"d03-d-dump": expect_dump, "d03-d-documents": expect_documents, COMPILE_KEY: expect_compile_key,
                DOCUMENT_ROWS: expect_document_rows, IMPORT: expect_import, LOG_LAYOUT: expect_log_layout,
                LOG_COMPARE: expect_log_compare, NOTEBOOK: expect_notebook, LOG_VIEW: expect_log_view}
# The scripts that run in sample mode, and those that need a sample state's session fixture.
IN_SAMPLE_MODE: set = {"d03-d-dump", "d03-d-documents", COMPILE_KEY, IMPORT, LOG_LAYOUT, LOG_COMPARE, NOTEBOOK, LOG_VIEW}
ON_FIXTURE: set = set()



# D15 (ADR-D03.23; D03-C-15 (part), D03-S-12): the placed instruments in sample mode. The rail's cells name their
# orientation glyphs in the dump (d03.d.rail). A set-kind glyph is drawn, so the dump's "lines" carry its words: the
# kind's word and the placeholder's letter. The kind's word stays at the end of the row.
INSTRUMENTS = "d03-d-instruments"
INSTRUMENTS_BRANCH = "Sets"
# C22 (ADR-D03.23; ADR-D01.69): the block marks. Selecting the sample's block in the Library makes it the active block;
# selecting the sample's first macro again gives the selection back.
INSTRUMENTS_BLOCK, INSTRUMENTS_MACRO = "Corner block", "Three-cycle A"
INSTRUMENTS_STEPS = ["start", "wait 3000 ms", "command macro.base.open", f"command library.branch.toggle {INSTRUMENTS_BRANCH}",
                     f"command library.branch.toggle {INSTRUMENTS_BRANCH}", f"command macro.select {INSTRUMENTS_BLOCK}",
                     f"command macro.select {INSTRUMENTS_MACRO}"]
# The step at which the block is selected, and the one at which it no longer is.
INSTRUMENTS_SELECTED, INSTRUMENTS_UNSELECTED = 5, 6
INSTRUMENTS_SELECTED_MARK = {"block": INSTRUMENTS_BLOCK, "mark": "selected"}
# The step at which the Sets branch is open, and those at which the Library shows with it folded.
INSTRUMENTS_OPEN, INSTRUMENTS_FOLDED = 3, (2, 4)
# The sample Library's sets (Chrome/Model/Library.cs): each row's name and its kind's word.
INSTRUMENTS_SETS = [("Not at Home in O07", "Query set"), ("Corner block pieces", "Piece set"),
                    ("Home of the corner block", "Position set")]
INSTRUMENTS_MARK = re.compile(r".+ \((?:sign|placeholder glyph [A-Z0-9]+)\)")


def set_mark(word: str, letter: str | None = None) -> str:
    """A mark's words on screen: a sign, or the letter of a value that has none."""
    return f"{word} (sign)" if letter is None else f"{word} (placeholder glyph {letter})"


def block_mark_lists(dump: dict) -> dict:
    """The dump's block marks (d03.c_views.block_marks): for Global, Local and the Library, the marks each draws."""
    marks = (((dump.get("d03") or {}).get("c_views") or {}).get("block_marks"))
    return marks if isinstance(marks, dict) else {}


def selected_block_problems(i: int, dump: dict, said: list[str], marks: list[str]) -> list[str]:
    """C22 at the step that selects the sample's block: its Library row shows the selected mark alone, before its
    name, and each view that draws the block shows the same mark beside it."""
    problems = []
    lists = block_mark_lists(dump)
    if lists.get("Library") != [INSTRUMENTS_SELECTED_MARK]:
        problems.append(f"step {i}: the Library's block marks are {lists.get('Library')!r}, not the selected block's one")
    word = set_mark("selected", "S")
    if marks != [word]:
        problems.append(f"step {i}: the placeholder glyphs on screen read {marks!r}, not the selected mark alone")
    elif INSTRUMENTS_BLOCK not in said[said.index(word) + 1:said.index(word) + 3]:
        problems.append(f"step {i}: the selected mark does not stand before {INSTRUMENTS_BLOCK}: {said[said.index(word):said.index(word) + 3]!r}")
    blocks = ((dump.get("d03") or {}).get("c_views") or {}).get("blocks") or {}
    for view in ("Global", "Local"):
        drawn = {str(mark.get("block")) for mark in blocks.get(view) or []}
        shown = lists.get(view)
        if not isinstance(shown, list):
            problems.append(f"step {i}: {view} lists no block marks")
        elif (INSTRUMENTS_SELECTED_MARK in shown) is not (INSTRUMENTS_BLOCK in drawn):
            problems.append(f"step {i}: {view} draws {sorted(drawn)} and marks {shown!r}: the selected block's mark does "
                            "not follow its outline")
    return problems


def expect_instruments(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """D15 in sample mode (ADR-D03.23): at every step the rail shows and each of its 35 cells names its own group's
    orientation glyph. With the Sets branch open, each of the sample's three set rows begins with its set-kind
    glyph, then its name, and ends with its kind's word; no other row carries a glyph. With the branch folded no
    glyph shows. No step counts an error. C22: until the sample's block is selected no block mark shows anywhere;
    selected, its Library row and each view that draws it show the selected mark; with the selection given back the
    mark is gone."""
    steps = [dump.get("do") for dump in dumps]
    if steps != INSTRUMENTS_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    if dumps[0].get("sample") is not True:
        problems.append("the instruments script runs outside sample mode")
    for i, dump in enumerate(dumps):
        errors = dump.get("errors", {})
        if errors.get("count") != 0 or errors.get("failures") != 0:
            problems.append(f"step {i}: the error lamp is {errors!r}")
        rail = ((dump.get("d03") or {}).get("d") or {}).get("rail")
        if not isinstance(rail, list) or len(rail) != 35:
            problems.append(f"step {i}: the rail does not show its 35 cells")
        else:
            found = rail_problems(rail)
            problems += [f"step {i}: {problem}" for problem in found]
            bare = [cell.get("id") for cell in rail if isinstance(cell, dict) and RAIL_GLYPH not in cell]
            if bare and not found:
                problems.append(f"step {i}: the rail's cells {bare[:6]} draw no orientation glyph")
        said = [line[1] for line in dump.get("lines") or []]
        marks = [line for line in said if INSTRUMENTS_MARK.fullmatch(line)]
        library = dump.get("library") or {}
        if i in INSTRUMENTS_FOLDED or i == INSTRUMENTS_OPEN:
            if library.get("left_dock") != "library" or library.get("panel") is not True:
                problems.append(f"step {i}: the left dock shows {library.get('left_dock')!r}, not the Library panel")
            if (INSTRUMENTS_BRANCH in library.get("open", [])) is not (i == INSTRUMENTS_OPEN):
                problems.append(f"step {i}: the {INSTRUMENTS_BRANCH} branch is {'folded' if i == INSTRUMENTS_OPEN else 'open'}")
        if i == INSTRUMENTS_SELECTED:
            problems += selected_block_problems(i, dump, said, marks)
            continue
        lists = block_mark_lists(dump)
        if any(lists.get(place) for place in ("Global", "Local", "Library")) or not all(place in lists for place in ("Global", "Local", "Library")):
            problems.append(f"step {i}: with no block in a state the block marks read {lists!r}")
        if i != INSTRUMENTS_OPEN:
            if marks:
                problems.append(f"step {i}: a set-kind glyph shows with no set row: {marks!r}")
            continue
        if marks != [set_mark(word) for _, word in INSTRUMENTS_SETS]:
            problems.append(f"step {i}: the set-kind glyphs read {marks!r}")
            continue
        for name, word in INSTRUMENTS_SETS:
            at = said.index(set_mark(word))
            row = said[at + 1:at + 4]
            if name not in row or word not in row or row.index(name) > row.index(word):
                problems.append(f"step {i}: the row of {name} reads {said[at:at + 4]!r}, not its glyph, its name and then {word!r}")
    return problems


EXPECT[INSTRUMENTS] = expect_instruments
IN_SAMPLE_MODE.add(INSTRUMENTS)


# D16 (ADR-D01.79, revision 6's R-3; D03-E-13; CR-D03-20): the choice between the two versions of a document whose
# file changed on disk since the last exit, the draft row file.document.disk, in sample mode. The dump's
# "documents.disk" object is the choice the pane of the document shown offers, where its bar shows: the document, the
# version the pane shows (keep: the contents at exit; file: the file on disk), the bar's line, and the lengths of the
# two versions and of the pane's text. It is null where no bar shows.
RESTORE = "d03-d-restore"
RESTORE_CHANGED, RESTORE_OTHER = "sweep.6cs", "census.6cs"
RESTORE_STEPS = ["start", "wait 3000 ms", f"command file.document.open {RESTORE_OTHER}", "command file.document.disk keep",
                 f"command file.document.open {RESTORE_CHANGED}", "command file.document.disk", "command file.document.save",
                 "click text Show file on disk", "click text Show exit contents", f"command file.document.open {RESTORE_OTHER}",
                 f"command file.document.open {RESTORE_CHANGED}", "click text Keep exit contents", "command file.document.disk keep",
                 "command file.document.save", "wait 500 ms"]
# The version the pane shows after each step at which the bar shows, the step whose press keeps the contents at exit,
# and the step whose Save writes them.
RESTORE_SHOWS = {4: "keep", 5: "keep", 6: "keep", 7: "file", 8: "keep", 10: "keep"}
RESTORE_KEPT, RESTORE_SAVED = 11, 13
# The document shown after each step.
RESTORE_ACTIVE = ["session"] * 2 + [RESTORE_OTHER] * 2 + [RESTORE_CHANGED] * 5 + [RESTORE_OTHER] + [RESTORE_CHANGED] * 5
# The bar's words (DiskChoice): its line with the version shown, and its three buttons with the first one's two faces.
RESTORE_NOTICE = "Changed on disk since the last exit"
RESTORE_LINE = {"keep": RESTORE_NOTICE + " \u00b7 showing the contents at exit", "file": RESTORE_NOTICE + " \u00b7 showing the file on disk"}
RESTORE_SHOW = {"keep": "Show file on disk", "file": "Show exit contents"}
RESTORE_BUTTONS = ("Keep exit contents", "Use file on disk")
# What the frame says (a refusal is the row's label, then the reason; a row that ran says DiskChoice's line).
RESTORE_NOT_CHANGED = "Choose document version: its file has not changed on disk since the exit"
RESTORE_SAID = {
    3: RESTORE_NOT_CHANGED,
    5: "Choose document version: choose show, keep or file",
    6: "Save document: its file changed on disk since the exit \u00b7 choose a version first",
    7: f"showing the file on disk \u00b7 {RESTORE_CHANGED}",
    8: f"showing the contents at exit \u00b7 {RESTORE_CHANGED}",
    11: f"kept the contents at exit \u00b7 {RESTORE_CHANGED} is not written until Save",
    12: RESTORE_NOT_CHANGED,
    13: f"saved {RESTORE_CHANGED}",
}


def expect_restore(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """D16 in sample mode (ADR-D01.79, revision 6's R-3): the six sample documents come back by the restore, and
    sweep.6cs alone is marked changed on disk, until its version is chosen. The row is refused on a document whose
    file did not change. On sweep.6cs the pane holds the bar, and only while that document is shown: its line names
    the version in the pane, and the pane's text is that version, the file on disk being one character longer than
    the contents at exit. The row without a word and Save are refused while both versions are kept, and neither
    changes a document. Keep exit contents closes the bar: the mark goes, the tab reads unsaved, and the row is
    refused from then on; Save then writes the kept contents and the tab reads saved. No other tab ever reads
    unsaved or marked, and no document's lamp changes."""
    if [dump.get("do") for dump in dumps] != RESTORE_STEPS:
        return [f"the steps written were {[dump.get('do') for dump in dumps]}"]
    problems = []
    if dumps[0].get("sample") is not True:
        problems.append("the restore's script runs outside sample mode")
    for i, dump in enumerate(dumps):
        problems += lamp_problems(i, dump)
        docs = dump.get("documents") or {}
        tabs = docs.get("tabs") or []
        if [tab.get("id") for tab in tabs] != SAMPLE_DOCUMENTS:
            problems.append(f"step {i}: the documents are {[tab.get('id') for tab in tabs]}")
        if docs.get("active") != RESTORE_ACTIVE[i]:
            problems.append(f"step {i}: the document shown is {docs.get('active')!r}, expected {RESTORE_ACTIVE[i]!r}")
        marked = [tab.get("id") for tab in tabs if tab.get("diskChanged")]
        if marked != ([RESTORE_CHANGED] if i < RESTORE_KEPT else []):
            problems.append(f"step {i}: the documents marked changed on disk are {marked}")
        dirty = [tab.get("id") for tab in tabs if tab.get("dirty")]
        if dirty != ([RESTORE_CHANGED] if RESTORE_KEPT <= i < RESTORE_SAVED else []):
            problems.append(f"step {i}: the documents that read unsaved are {dirty}")
        if lamps(dump) != lamps(dumps[0]):
            problems.append(f"step {i}: a document's lamp changed")
        words = [line for _group, line in map(tuple, dump.get("lines") or [])]
        disk, shows = docs.get("disk"), RESTORE_SHOWS.get(i)
        if shows is None:
            if disk is not None:
                problems.append(f"step {i}: the pane offers a choice where none is open: {disk!r}")
            on_screen = [word for word in (*RESTORE_LINE.values(), *RESTORE_SHOW.values(), *RESTORE_BUTTONS) if word in words]
            if on_screen:
                problems.append(f"step {i}: the bar's words are on screen with no choice open: {on_screen}")
            continue
        if not isinstance(disk, dict) or disk.get("document") != RESTORE_CHANGED or disk.get("shows") != shows:
            problems.append(f"step {i}: the choice is {disk!r}, expected {RESTORE_CHANGED} showing {shows!r}")
            continue
        if disk.get("line") != RESTORE_LINE[shows]:
            problems.append(f"step {i}: the bar's line is {disk.get('line')!r}")
        kept, file, pane = (disk.get(key) for key in ("kept_chars", "file_chars", "pane_chars"))
        if not all(isinstance(n, int) and not isinstance(n, bool) for n in (kept, file, pane)) or file != kept + 1:
            problems.append(f"step {i}: the two versions are {kept!r} and {file!r} characters long")
        elif pane != (file if shows == "file" else kept):
            problems.append(f"step {i}: the pane's text is {pane} characters long while it shows {shows!r}")
        for word in (RESTORE_LINE[shows], RESTORE_SHOW[shows], *RESTORE_BUTTONS):
            if words.count(word) != 1:
                problems.append(f"step {i}: {word!r} is on screen {words.count(word)} times")
        other = "file" if shows == "keep" else "keep"
        for word in (RESTORE_LINE[other], RESTORE_SHOW[other]):
            if word in words:
                problems.append(f"step {i}: {word!r} is on screen while the pane shows {shows!r}")
    problems += said_problems(dumps, RESTORE_SAID)
    return problems


EXPECT[RESTORE] = expect_restore
IN_SAMPLE_MODE.add(RESTORE)


# D18 (ADR-D01.58; D03-E-07): a drag out of a view into the editor. The dump's `d03.d_view_drag` object holds the
# drag as the shell follows it: how many started, the reference the last one carried, whether a press waits for its
# three pixels, whether a drag waits for its release, and whether the window has a drag in hand.
VIEW_DRAG = "d03-d-view-drag"
VIEW_DRAG_STEPS = ["start", "wait 2500 ms", "click 0.02 0.02", "wait 800 ms", "pointer move at 0.02 0.02", "wait 801 ms",
                   "pointer press", "pointer move at 0.06 0.06", "command work.layout.set layout:script", "wait 1500 ms",
                   "pointer move to Code", "wait 400 ms", "pointer release", "wait 802 ms", "drag 160 0", "wait 803 ms",
                   "click 0.02 0.02", "wait 804 ms"]
VIEW_DRAG_KEYS = {"started", "last", "armed", "carrying", "dragging"}
# The steps by what the drag is at each: nothing yet, the press armed, the drag in hand, and after the drop.
_PRESSED, _STARTED, _DROPPED = 6, 7, 12
VIEW_DRAG_SELECTED, VIEW_DRAG_HOVERED, VIEW_DRAG_LAYOUT, VIEW_DRAG_TURNED = 3, 5, 9, 15
VIEW_DRAG_PANE = "editor"


def view_drag(dump: dict):
    return (dump.get("d03") or {}).get("d_view_drag")


def reference_lines(dump: dict, reference: str) -> list[str]:
    """The screen's lines that hold the reference beside other text: the editor's text in view. The small label a
    drag carries at the pointer is the reference alone, and is no such line."""
    return [words for _group, words in map(tuple, dump.get("lines") or []) if reference in words and words != reference]


def expect_view_drag(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """D18 in sample mode on the base puzzle. The corner click selects a sticker and the pointer at rest there hovers
    a sticker of the same piece. The press arms the drag and starts none; the move past three pixels starts one
    drag, which carries the reference of the sticker under the pointer, and the window has it in hand until the
    release. From the press to the release the camera does not turn or pan and the selection stays. The Script
    layout shows the editor; before the release no text on screen holds the reference beside other words, and
    after it the editor's text in view holds it once. The left drag from the opening's centre then turns the camera
    and starts no reference drag, and its release is no click. The error lamp counts no failure."""
    if [dump.get("do") for dump in dumps] != VIEW_DRAG_STEPS:
        return [f"the steps written were {[dump.get('do') for dump in dumps]}"]
    problems = []
    if dumps[0].get("sample") is not True:
        problems.append("the view drag's script runs outside sample mode")
    drags = [view_drag(dump) for dump in dumps]
    for i, (dump, drag) in enumerate(zip(dumps, drags)):
        errors = dump.get("errors", {})
        if errors.get("count") != 0 or errors.get("failures") != 0:
            problems.append(f"step {i}: error lamp is {errors!r}")
        if not isinstance(drag, dict) or set(drag) != VIEW_DRAG_KEYS:
            problems.append(f"step {i}: the drag's fields are {drag!r}, expected {sorted(VIEW_DRAG_KEYS)}")
    if any("the drag's fields" in problem for problem in problems):
        return problems
    selection = (dumps[VIEW_DRAG_SELECTED].get("pick") or {}).get("selection")
    hover = (dumps[VIEW_DRAG_HOVERED].get("pick") or {}).get("hover")
    if selection is None:
        return problems + [f"step {VIEW_DRAG_SELECTED}: the corner click selected no sticker"]
    if hover is None or hover.get("piece") != selection.get("piece"):
        return problems + [f"step {VIEW_DRAG_HOVERED}: the pointer at rest on the corner hovers {hover!r}, not a sticker of the "
                           f"selected piece {selection.get('piece')}"]
    reference = f"sticker({hover.get('sticker')})"
    for i, drag in enumerate(drags):
        started = 0 if i < _STARTED else 1
        expected = {"started": started, "last": reference if started else None, "armed": i == _PRESSED,
                    "carrying": _STARTED <= i < _DROPPED, "dragging": _STARTED <= i < _DROPPED}
        if drag != expected:
            problems.append(f"step {i} ({VIEW_DRAG_STEPS[i]}): the drag is {drag}, expected {expected}")
    # From the press to the release: the camera is still, nothing pans and the selection stays.
    rest = dumps[VIEW_DRAG_HOVERED]
    for i in range(_PRESSED, _DROPPED + 1):
        dump = dumps[i]
        turned = dump.get("camera_turns", 0) - rest.get("camera_turns", 0)
        panned = ((dump.get("d03") or {}).get("c_views") or {}).get("pan_steps", 0) - ((rest.get("d03") or {}).get("c_views") or {}).get("pan_steps", 0)
        if turned != 0 or panned != 0:
            problems.append(f"step {i} ({VIEW_DRAG_STEPS[i]}): the reference drag turned the camera by {turned} steps and panned by {panned}")
        if (dump.get("pick") or {}).get("selection") != selection:
            problems.append(f"step {i} ({VIEW_DRAG_STEPS[i]}): the selection changed during the reference drag")
    # The Script layout shows the editor, and the pointer found its text.
    for i in range(VIEW_DRAG_LAYOUT, len(dumps)):
        centre = ((dumps[i].get("d03") or {}).get("c_views") or {}).get("centre")
        if VIEW_DRAG_PANE not in str(centre):
            problems.append(f"step {i}: the centre is {centre!r}, with no {VIEW_DRAG_PANE} pane")
    # The reference reaches the editor at the release, once.
    for i, dump in enumerate(dumps):
        held = reference_lines(dump, reference)
        if i < _DROPPED and held:
            problems.append(f"step {i}: a text on screen holds {reference} before the drop: {held!r}")
        if i >= _DROPPED and (len(held) != 1 or held[0].count(reference) != 1):
            problems.append(f"step {i}: after the drop {len(held)} texts in view hold {reference}"
                            + (f", the first {held[0].count(reference)} times" if held else ""))
    # The drag from the opening's centre is the camera's, and its release is no click.
    before, after = dumps[VIEW_DRAG_TURNED - 2], dumps[VIEW_DRAG_TURNED]
    if after.get("camera_turns", 0) - before.get("camera_turns", 0) <= 0:
        problems.append(f"step {VIEW_DRAG_TURNED}: the left drag from the opening's centre did not turn the camera")
    if (after.get("pick") or {}).get("selection") != (before.get("pick") or {}).get("selection"):
        problems.append(f"step {VIEW_DRAG_TURNED}: the camera drag's release was taken as a click")
    last = (dumps[-1].get("pick") or {}).get("selection")
    print(f"{VIEW_DRAG}: carried {reference} (selected sticker {selection.get('sticker')}, piece {selection.get('piece')}); "
          f"the corner click in the Script layout {'picked sticker ' + str(last.get('sticker')) if last else 'picked nothing'}")
    return problems


EXPECT[VIEW_DRAG] = expect_view_drag
IN_SAMPLE_MODE.add(VIEW_DRAG)


def register(run) -> None:
    """Registers the track's expectations in d02_run's tables (run is the d02_run module); adds, never rebinds."""
    run.EXPECT.update(EXPECT)
    run.IN_SAMPLE_MODE.update(IN_SAMPLE_MODE)
    run.ON_FIXTURE.update(ON_FIXTURE)
