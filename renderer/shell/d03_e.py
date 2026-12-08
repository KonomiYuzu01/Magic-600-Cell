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
    session.practice once, so each view carries one practice mark, opens the level's layout and shows its fixture's
    task on the frame's task line (the outside review's T-11: the notice's one line cut it), and the hidden Learn pane
    writes no ladder line; a second Try neither marks again nor is refused."""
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
# - added: the frame says that the star's Template, bound to that Target, joined Core, and on the same dump the draft
#   line's Core cell reads the Template's four twists and nothing else;
# - filled: the frame says that a setup row set Prepare and Cleanup around Core, with the draft's count of twists, and
#   the draft line reads that draft: the same Core, a Prepare and a Cleanup of one length, the count in all;
# - checked: the draft line's chip reads the check in force as passed, on a dump at or after the fill;
# - committed: a later dump than the check's, and the last dump too, say in the frame that the operation was
#   committed, with the same count of twists; every dump from the fill to the first that says so, where it shows the
#   draft, reads the draft the row filled; and no row typed since the dump before it is another than the commit's.
# The setup search may come before or after the add; a row fills only a Core that holds a word. The command finder's
# own lines are not the state's screen and are left out.
# The outside review of 8 December 2026 (B-14): the add was any word whose name ended in the roles, and the commit was
# tied to the fill by its count alone, so a wrong word of the same count passed. What the rule still cannot see: keys
# or clicks after the last dump before the commit that change the draft and keep its count. The commit's line names
# no word, so a unit that edits the draft there is not caught.
# The read of that fix (8 December 2026) found two ways it failed a whole cycle. A dump taken while another panel
# covers the draft line shows no draft, and read as a changed one: such a dump is passed over, and what the draft
# was under the panel joins what the rule cannot see. And the finder runs an abbreviated row: with no whole id
# typed, it lists the rows whose id begins with the typed word (PaletteModel.Find), so a typed word the commit's id
# begins with is taken as the commit's. Where other ids begin with it too, the list's order (pins and recency) is on
# no screen, and the word is still taken as the commit's.
CYCLE_FIXTURE = "lv8-star"
CYCLE_PARTS = ("named", "set up", "added", "filled", "checked", "committed")
CYCLE_CHECKED = ("Net · passed", "Strict · passed")
CYCLE_FILLED = re.compile(r"^Setup row \d+: Prepare and Cleanup set around Core \((\d+) twists in the draft\)$")
FINDER = "overlay:CommandPalette"
STAR_MACRO = "Three-cycle on roles"
# The star Template's word as the draft line's Core cell reads it (Library.cs: the Target's cell turned, Buffer A's,
# the Target's turned back, Buffer B's), and a phase cell of the draft line (DraftLine: the phase's name, two spaces,
# its twists joined by "; " or the word "empty"; the active phase's cell begins with a mark).
STAR_WORD = re.compile(r"^twist\(cell (\d+), axis 1, \+1\); twist\(cell \d+, axis 2, -1\); "
                       r"twist\(cell \1, axis 1, -1\); twist\(cell \d+, axis 2, \+1\)$")
DRAFT_CELL = re.compile(r"^(?:▸ )?(Prepare|Core|Cleanup)  (.+)$")
COMMIT_ROW = "operation.execute"
TYPED_ROW = re.compile(r"^>\s*([A-Za-z0-9_.]+)")


def draft_cells(lines: list[str]) -> dict[str, list[str]] | None:
    """The draft as a screen's draft line reads it: each phase's twists. None where the screen does not show the
    three cells with their twists (in Direct the cells read their names alone)."""
    cells: dict[str, list[str]] = {}
    for text in lines:
        match = DRAFT_CELL.match(text)
        if match:
            cells.setdefault(match.group(1), [] if match.group(2) == "empty" else match.group(2).split("; "))
    return cells if len(cells) == 3 else None


def cycle_missing(position: str, dumps: list[dict]) -> list[str]:
    """The parts of one star cycle for the named Target that the dumps do not show, in the cycle's order; none when
    the cycle is whole. A part that cannot be placed after the parts before it is missing, and so is every later one."""
    screens = [[text for group, text in dump.get("lines", []) if group != FINDER] for dump in dumps]
    drafts = [draft_cells(lines) for lines in screens]

    def first(test, start: int):
        for index in range(start, len(screens)):
            found = test(index)
            if found is not None and found is not False:
                return index, found
        return None, None

    def target(index: int) -> bool:
        lines = screens[index]
        return any((word == "Target" or word.startswith("Target · ")) and value == position
                   for word, value in zip(lines, lines[1:]))
    core = re.compile(rf"^Core: {re.escape(STAR_MACRO)}\(Target {re.escape(position)}, A p\d{{4}}, B p\d{{4}}\) "
                      r"added \(\d+ twists in the draft\)$")

    def joined(index: int) -> bool:
        cells = drafts[index]
        return (any(core.match(text) for text in screens[index]) and cells is not None
                and STAR_WORD.match("; ".join(cells["Core"])) is not None)
    named, _ = first(target, 0)
    if named is None:
        return list(CYCLE_PARTS)
    setup, _ = first(lambda index: f"for {position}, the Target" in screens[index], named)
    added, _ = first(joined, named)
    if setup is None or added is None:
        return [part for part, at in (("set up", setup), ("added", added)) if at is None] + list(CYCLE_PARTS[3:])

    def fill(index: int) -> str | None:
        count = next((match.group(1) for match in map(CYCLE_FILLED.match, screens[index]) if match), None)
        cells = drafts[index]
        if count is None or cells is None or cells["Core"] != drafts[added]["Core"]:
            return None
        around = 0 < len(cells["Prepare"]) == len(cells["Cleanup"])
        return count if around and int(count) == sum(len(twists) for twists in cells.values()) else None
    filled, count = first(fill, max(setup, added + 1))
    if filled is None:
        return list(CYCLE_PARTS[3:])
    checked, _ = first(lambda index: any(text in CYCLE_CHECKED for text in screens[index]), filled)
    if checked is None:
        return list(CYCLE_PARTS[4:])
    done = re.compile(rf"^Committed \S+: operation \({count} twists\) \({count} moves\)$")

    def says(index: int) -> bool:
        return any(done.match(text) for text in screens[index])
    commit, _ = first(says, checked + 1)
    if commit is None or not says(len(screens) - 1):
        return ["committed"]
    kept = all(drafts[index] in (None, drafts[filled]) for index in range(filled, commit))
    typed = [str(step.get("text", "")).strip() for step in dumps[commit].get("since") or []
             if isinstance(step, dict) and step.get("kind") == "text"]
    rows = [match.group(1) for match in map(TYPED_ROW.match, typed) if match]
    return [] if kept and all(COMMIT_ROW.startswith(row) for row in rows) else ["committed"]


STAR = "d03-e-star"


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


# E11 (D03-L-06; PV-4): the fixtures' build marks, held on the product. In sample mode each row that blocks a fixture
# is answered as a build gap, in the words the driver counts as one, and the row of the fixture that E11 built is
# carried out: the named orbit's lock line reads "none" until that row and the fixture's predicate after it.
FIXTURES = "d03-e-fixtures"
FIXTURE_BUILT = "lv4-protect"
LOCK_ROW = "protection.orbit.set"
BUILD_GAP = re.compile(r"not in this build yet|a draft row: this build does not carry it out yet")
ROOT = Path(__file__).resolve().parents[2]
TABLE = ROOT / "docs" / "progress" / "1.0" / "command-table.json"
DESIGN = ROOT / "tools" / "looklab" / "data" / "design"


def blocking_rows() -> list[str]:
    """The rows that block a fixture, in the file's order, each once."""
    rows: list[str] = []
    for row in _load("fixtures.json")["fixtures"]:
        if row.get("blocked") and row["blocked"] not in rows:
            rows.append(row["blocked"])
    return rows


def built_lock() -> tuple[str, str]:
    """The orbit the built lock fixture names, and the screen line its predicate reads."""
    row = next(row for row in _load("fixtures.json")["fixtures"] if row["id"] == FIXTURE_BUILT)
    return re.search(r"\bO\d\d\b", row["task"]).group(0), row["answer"]["value"]["screen"]


# B15 (ADR-D01.11; D03-P-21): LV7's fixture is built since sample mode carries out macro.save. The script saves under
# the name the fixture's predicate reads: first with no preview, which is refused for want of one, then after it
# previews a Library record alone. The name is on no screen until the save.
MACRO_BUILT = "lv7-macro"
SAVE_ROW = "macro.save"
PREVIEW_ROW = "operation.preview"
PREVIEW_OF = "macro:Three-cycle A"
NO_PREVIEW = "there is no preview to save"


def built_macro() -> str:
    """The name the built save fixture's predicate reads on the screen."""
    row = next(row for row in _load("fixtures.json")["fixtures"] if row["id"] == MACRO_BUILT)
    return row["answer"]["value"]["screen"]


# C25 (LV1; D03-C-17): LV1's fixture is built since sample mode carries out object.locate. The script runs the row with
# no argument, which is refused for its form, and then with the piece the fixture's task names. It then runs the
# shell's two camera rows: Global to twice its opening zoom, Local one notch out, the centre row on a picture that
# was never moved (refused), and both zooms back, so the last picture is the opening's.
LOCATE_BUILT = "lv1-locate"
LOCATE_ROW, ZOOM_ROW, CENTER_ROW = "object.locate", "camera.zoom", "camera.center"
LOCATE_FORM = "it takes a piece such as pc0012 or a position such as p0012 of the working orbit"
NOT_PANNED = "Global's picture is in the middle of its pane already"
ZOOM_STEP = 1.1
ZOOMS = (("2", "Global", 2.0), ("local:out", "Local", 1 / ZOOM_STEP), (None, None, None), ("1", "Global", 1.0),
         ("local:1", "Local", 1.0))


def built_locate() -> tuple[str, str]:
    """The piece the built locate fixture's task names, and the position its answer reads."""
    row = next(row for row in _load("fixtures.json")["fixtures"] if row["id"] == LOCATE_BUILT)
    return re.search(r"\bpc\d{4}\b", row["task"]).group(0), row["answer"]["value"]


def fixtures_steps() -> list[dict]:
    """The script's steps, from the fixtures' file: each blocking row with no argument, then the lock row, then the
    save row with no preview, a preview, and the save row again; then the locate row with no argument and with the
    built fixture's piece, and the camera rows (ZOOMS, the centre row where it names no zoom)."""
    name = built_macro()
    return [{"wait_ms": 1500}, *({"command": row} for row in blocking_rows()),
            {"command": LOCK_ROW, "argument": built_lock()[0]}, {"wait_ms": 500},
            {"command": SAVE_ROW, "argument": name}, {"command": PREVIEW_ROW, "argument": PREVIEW_OF},
            {"command": SAVE_ROW, "argument": name}, {"wait_ms": 500},
            {"command": LOCATE_ROW}, {"command": LOCATE_ROW, "argument": built_locate()[0]},
            *({"command": ZOOM_ROW, "argument": zoom} if zoom else {"command": CENTER_ROW} for zoom, _, _ in ZOOMS),
            {"wait_ms": 500}]


def row_labels() -> dict[str, str]:
    """Each row's label as the status line says it: the table's, or command-labels.json's word where it has one."""
    relabel = json.loads((DESIGN / "command-labels.json").read_text(encoding="utf-8"))["labels"]
    table = json.loads(TABLE.read_text(encoding="utf-8"))["commands"]
    return {row["id"]: relabel.get(row["id"], row["label"]) for row in table}


def expect_fixtures(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """E11 in sample mode: every row that blocks a fixture is refused as a build gap and locks nothing, and the lock
    row of the built fixture makes the fixture's predicate true on the screen and in the rail's cells. B15: the save
    row is refused while there is no preview, and after a preview it puts the fixture's name on the screen. C25: the
    locate row is refused for its form with no argument, and with the fixture's piece the dump names the piece as the
    located object at the place the fixture's answer reads; the camera rows move each view's zoom and the centre
    row is refused while no picture is moved. `source`
    is d02_run's data and holds no script, so the script's steps are read from its file in d02_scripts/, the one
    place this script is played from (see glance.played)."""
    steps = fixtures_steps()
    if glance.played(FIXTURES) != steps:
        return ["the script's steps are not the fixtures' rows: " + json.dumps(steps)]
    if len(dumps) != len(steps) + 1:
        return [f"{len(dumps)} dumps for {len(steps)} steps"]
    orbit, line = built_lock()
    labels = row_labels()

    def screen(dump: dict) -> list[str]:
        return [part for group, text in dump.get("lines", []) if group != glance.FINDER for part in str(text).splitlines()]

    def cell(dump: dict) -> dict:
        rail = ((dump.get("d03") or {}).get("d") or {}).get("rail") or []
        return next((c for c in rail if isinstance(c, dict) and c.get("id") == orbit), {})

    def said(dump: dict) -> list[str]:
        return [text for group, text in dump.get("lines", []) if group == "frame"]
    # The steps by their dumps: step 1 waits, the blocking rows follow, then the lock row and its wait, then the save
    # row with no preview, the preview, the save row and the last wait.
    lock_at = len(blocking_rows()) + 2
    refused_at, save_at = lock_at + 2, lock_at + 4
    problems = []
    for at in range(2, lock_at):
        row = steps[at - 1]["command"]
        if not any(text.startswith(labels[row] + ": ") and BUILD_GAP.search(text) for text in said(dumps[at])):
            problems.append(f"step {at}: {row} is not refused as a build gap: build its fixture, or name "
                            f"the row that blocks it now")
    for at, dump in enumerate(dumps[:lock_at]):
        if line in screen(dump) or f"{orbit} lock: none" not in screen(dump) or cell(dump).get("lock") is not None:
            problems.append(f"step {at}: {orbit} does not read as unlocked before its lock row")
    for at in range(lock_at, len(dumps)):
        if line not in screen(dumps[at]) or cell(dumps[at]).get("lock") != "whole orbit":
            problems.append(f"step {at}: after {LOCK_ROW} {orbit} the screen does not say {line!r}")
    name = built_macro()
    for at, dump in enumerate(dumps[:save_at]):
        if name in screen(dump):
            problems.append(f"step {at}: {name!r} is on the screen before {SAVE_ROW} saves it")
    if f"{labels[SAVE_ROW]}: {NO_PREVIEW}" not in said(dumps[refused_at]):
        problems.append(f"step {refused_at}: {SAVE_ROW} with no preview is not refused for want of one")
    for at in range(save_at, len(dumps)):
        if name not in screen(dumps[at]):
            problems.append(f"step {at}: after {SAVE_ROW} the screen does not show {name!r}")
    # C25: the locate row with no argument, then with the piece; then the camera rows, one dump each.
    piece, place = built_locate()
    form_at, locate_at = save_at + 2, save_at + 3

    def views(dump: dict) -> dict:
        return (dump.get("d03") or {}).get("c_views") or {}
    for at, dump in enumerate(dumps[:locate_at]):
        if views(dump).get("located") is not None:
            problems.append(f"step {at}: an object is located before {LOCATE_ROW} names one")
    if f"{labels[LOCATE_ROW]}: {LOCATE_FORM}" not in said(dumps[form_at]):
        problems.append(f"step {form_at}: {LOCATE_ROW} with no argument is not refused for its form")
    if not any(text.startswith(f"Located: {piece} of ") and f" is at {place}" in text for text in said(dumps[locate_at])):
        problems.append(f"step {locate_at}: {LOCATE_ROW} {piece} does not say where the piece is")
    for at in range(locate_at, len(dumps)):
        located = views(dumps[at]).get("located") or {}
        if (located.get("object"), located.get("at")) != (piece, place):
            problems.append(f"step {at}: after {LOCATE_ROW} {piece} the dump does not name it as located at {place}")
    zoom = {"Global": 1.0, "Local": 1.0}
    for at, (asked, view, factor) in enumerate(ZOOMS, locate_at + 1):
        if asked is None:
            if f"{labels[CENTER_ROW]}: {NOT_PANNED}" not in said(dumps[at]) or views(dumps[at]).get("panned") != []:
                problems.append(f"step {at}: {CENTER_ROW} on a picture that was never moved is not refused")
        else:
            zoom[view] = factor
        read = views(dumps[at]).get("zoom") or {}
        if any(not isinstance(read.get(name), (int, float)) or abs(read[name] - want) > 1e-6 for name, want in zoom.items()):
            problems.append(f"step {at}: the views' zoom reads {read}, not {zoom}")
    return problems


def glance_expectations(load=glance.expectations, scripts: Path = glance.SCRIPTS) -> dict:
    """The glance scripts' expectations. A kit that does not load must not take the driver down with it (the read
    of block 7, its minor 3): each committed glance script then fails and says why, and every other script of the
    driver still runs."""
    try:
        return load()
    except (OSError, ValueError, LookupError, TypeError, AttributeError) as error:
        why = f"the glance kit does not load: {error}"

        def failing(dumps: list[dict], source: dict, state: dict) -> list[str]:
            return [why]

        return {path.stem: failing for path in sorted(scripts.glob(glance.PREFIX + "*.json"))}


# The track's scripts and their expectations: {script name: expect(dumps, source, state) -> problems}.
# E10 (ADR-D03.63): the glance kit's scripts, one for each state of the kit, each with the kit's own expectation.
GLANCE = glance_expectations()
EXPECT: dict = {"d03-e-ladder": expect_ladder, STAR: expect_star, FIXTURES: expect_fixtures, **GLANCE}
IN_SAMPLE_MODE = {"d03-e-ladder", STAR, FIXTURES, *GLANCE}
ON_FIXTURE: set = set()


def register(run) -> None:
    """Registers the track's expectations in d02_run's tables (run is the d02_run module)."""
    run.EXPECT.update(EXPECT)
    run.IN_SAMPLE_MODE.update(IN_SAMPLE_MODE)
    run.ON_FIXTURE.update(ON_FIXTURE)
