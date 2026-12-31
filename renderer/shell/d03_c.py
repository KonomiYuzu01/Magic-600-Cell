"""ADR-D03, track C (canvas and views): the expectations of the track's scripts (d02_scripts/d03-c-<name>.json).

d02_run.py loads this file and calls register() once, in track order (build step A0). The track adds its expectations
here, as d02_layout.py adds its own, and never edits d02_run.py.
"""
from __future__ import annotations

import json
import math
from pathlib import Path

# The track's scripts and their expectations: {script name: expect(dumps, source, state) -> problems}.
EXPECT: dict = {}
# The track's scripts that run in sample mode (--sample) and those that run on a state's session fixture.
IN_SAMPLE_MODE: set = set()
ON_FIXTURE: set = set()

# The d02_run module register() was given, for its model readers (slot_pieces).
_RUN = None

STICKERS_PER_CELL = 433  # 259,800 sticker slots over 600 cells (ShellPick.Picked.Cell)

# C1 (D03-C-18, D03-C-02): the base puzzle's picks, hover and selection in sample mode, and the strip's anchors.
BASE_PICK = "d03-c-base-pick"
BASE_PICK_STEPS = ["start", "wait 2500 ms", "click 0.02 0.02", "wait 800 ms", "chord E", "wait 800 ms",
                   "click 0.5 0.5", "wait 800 ms", "click 0.02 0.02", "wait 800 ms", "drag -600 -360", "wait 800 ms"]
# The waits after which a sticker is selected, and the one after the centre click, which clears the selection.
SELECTED_AT, CLEARED_AT, HOVER_AT, E_AT = (3, 9, 11), 7, 11, 5
# Sample.Demo.SetTarget's answer when no unfinished position is listed in the strip's orbit (Chrome/Model/Solving.cs).
NO_TARGET = "no unfinished position is listed in this orbit"


def views(dump: dict) -> dict:
    return (dump.get("d03") or {}).get("c_views") or {}


def lines(dump: dict) -> list[str]:
    return [text for _group, text in map(tuple, dump.get("lines") or [])]


# What the anchor layer draws of an anchor (Chrome/Ui/SolvingSurface.cs, AnchorLayer): its glyph, its place, its size.
ANCHOR_DRAWN = {"name", "x", "y", "on_piece"}


def anchor_problems(step: int, dump: dict) -> list[str]:
    """The strip's anchors in Global: at least one is drawn, each inside the view with a finite place and named once.
    Local's anchors are listed and placed the same way; Local frames one cell's turning region, so it may draw none. A
    dump holds only what is on screen (CS, M3): an anchor carries its name (the glyph drawn), its place and whether it
    sits on a piece (drawn larger), and no other field."""
    anchors = views(dump).get("anchors")
    if not isinstance(anchors, dict):
        return [f"step {step}: the dump carries no strip anchors (sample mode off or the model's places unread)"]
    problems = []
    for view in ("Global", "Local"):
        shown = anchors.get(view)
        if shown is None:
            problems.append(f"step {step}: {view} has no anchor layer")
            continue
        if view == "Global" and not shown:
            problems.append(f"step {step}: Global draws none of the strip's anchors")
        names = [anchor.get("name") for anchor in shown]
        if len(set(names)) != len(names):
            problems.append(f"step {step}: {view} draws an anchor twice: {names}")
        for anchor in shown:
            x, y = anchor.get("x"), anchor.get("y")
            if not all(isinstance(v, (int, float)) and math.isfinite(v) and 0 <= v <= 1 for v in (x, y)):
                problems.append(f"step {step}: {view}'s anchor {anchor.get('name')} sits at {x}, {y}, off the view")
            extra = sorted(set(anchor) - ANCHOR_DRAWN)
            if extra:
                problems.append(f"step {step}: {view}'s anchor {anchor.get('name')} carries {extra}, not drawn on screen")
    return problems


def model_slot(orbit: int, position: int) -> int | None:
    """CorePlaces.Slot, in Python: the slot that stands for a position of an orbit (sample data, as in Look Lab): the
    orbit's position-th piece in piece-id order, at its first slot (assets/model.npz's orbit_id and slot_piece). The
    check derives it from the strip's Target and orbit, which the strip shows; no dump carries a slot (CS, M3)."""
    global _ORBIT_FIRST
    if _ORBIT_FIRST is None:
        if _RUN is None:
            return None
        import struct
        import zipfile
        pieces = _RUN.slot_pieces()
        with zipfile.ZipFile(_RUN.ROOT / "assets" / "model.npz") as archive:
            data = archive.read("orbit_id.npy")
        header = struct.unpack("<H", data[8:10])[0]
        count = (len(data) - 10 - header) // 2
        orbit_ids = struct.unpack(f"<{count}h", data[10 + header:])
        first = [-1] * len(orbit_ids)
        for slot, piece in enumerate(pieces):
            if first[piece] < 0:
                first[piece] = slot
        by_orbit: dict = {}
        for piece, orbit_id in enumerate(orbit_ids):
            if orbit_id >= 0:
                by_orbit.setdefault(orbit_id, []).append(piece)
        _ORBIT_FIRST = (by_orbit, first)
    by_orbit, first = _ORBIT_FIRST
    members = by_orbit.get(orbit) or []
    return first[members[position]] if 0 <= position < len(members) else None


_ORBIT_FIRST = None


# What the block layer draws of a block (Chrome/Ui/BlockLayer.cs): its outline round its members' places, or one anchor.
BLOCK_DRAWN = {"block", "outlined", "piece", "x", "y"}


def block_problems(step: int, dump: dict) -> list[str]:
    """C8 (ADR-D03.21): the block map each view draws. Global outlines only the active block and gives every other
    block one anchor; Local outlines the blocks it shows and anchors none. A view may show no member of any block, so
    an empty list passes. Each mark sits inside the view and carries only what is drawn."""
    blocks = views(dump).get("blocks")
    if not isinstance(blocks, dict):
        return [f"step {step}: the dump carries no block map"]
    problems = []
    for view in ("Global", "Local"):
        shown = blocks.get(view)
        if shown is None:
            problems.append(f"step {step}: {view} has no block layer")
            continue
        outlined = {str(mark.get("block")) for mark in shown if mark.get("outlined")}
        anchored = [str(mark.get("block")) for mark in shown if not mark.get("outlined")]
        if view == "Local" and anchored:
            problems.append(f"step {step}: Local anchors a block: {anchored}")
        if view == "Global" and len(outlined) > 1:
            problems.append(f"step {step}: Global outlines more than the active block: {sorted(outlined)}")
        if len(set(anchored)) != len(anchored) or outlined & set(anchored):
            problems.append(f"step {step}: {view} marks a block twice: {anchored}")
        for mark in shown:
            x, y = mark.get("x"), mark.get("y")
            if not all(isinstance(v, (int, float)) and math.isfinite(v) and 0 <= v <= 1 for v in (x, y)):
                problems.append(f"step {step}: {view}'s mark of {mark.get('block')} sits at {x}, {y}, off the view")
            extra = sorted(set(mark) - BLOCK_DRAWN)
            if extra:
                problems.append(f"step {step}: {view}'s mark of {mark.get('block')} carries {extra}, not drawn on screen")
    return problems


# C22 (ADR-D03.23; ADR-D01.69): a block's state marks, as the dump lists them for each place that draws them.
BLOCK_MARKS = ("attained", "protected", "selected")
BLOCK_MARK_DRAWN = {"block", "mark"}
BLOCK_MARK_PLACES = ("Global", "Local", "Library")


def block_mark_problems(step: int, dump: dict) -> list[str]:
    """C22: the state marks beside the blocks of each view and before the Library's block rows. A place lists a mark
    once, of the three kinds only; a view marks only a block its block map draws; the selected mark is on one block
    at most (the active block), which in Global is the outlined one. A place may list none, and the Library's list is
    null while its panel is not shown."""
    marks = views(dump).get("block_marks")
    if not isinstance(marks, dict):
        return [f"step {step}: the dump carries no block marks"]
    blocks = views(dump).get("blocks") if isinstance(views(dump).get("blocks"), dict) else {}
    problems = []
    for place in BLOCK_MARK_PLACES:
        shown = marks.get(place)
        if shown is None:
            if place != "Library":
                problems.append(f"step {step}: {place} has no block marks")
            continue
        pairs = [(str(mark.get("block")), mark.get("mark")) for mark in shown]
        for mark in shown:
            extra = sorted(set(mark) - BLOCK_MARK_DRAWN)
            if extra:
                problems.append(f"step {step}: {place}'s mark of {mark.get('block')} carries {extra}, not drawn on screen")
        unknown = sorted({str(kind) for _, kind in pairs if kind not in BLOCK_MARKS})
        if unknown:
            problems.append(f"step {step}: {place} draws a block mark that is none of the three: {unknown}")
        if len(set(pairs)) != len(pairs):
            problems.append(f"step {step}: {place} draws a block's mark twice: {pairs}")
        selected = sorted({block for block, kind in pairs if kind == "selected"})
        if len(selected) > 1:
            problems.append(f"step {step}: {place} marks more than one block as selected: {selected}")
        if place == "Library":
            continue
        drawn = blocks.get(place) or []
        stray = sorted({block for block, _ in pairs} - {str(mark.get("block")) for mark in drawn})
        if stray:
            problems.append(f"step {step}: {place} marks a block its block map does not draw: {stray}")
        outlined = {str(mark.get("block")) for mark in drawn if mark.get("outlined")}
        if place == "Global" and selected and not set(selected) <= outlined:
            problems.append(f"step {step}: Global's selected mark is not on the block it outlines: {selected}")
    return problems


# What the arrow layer draws of the state arrow (Chrome/Ui/ArrowLayer.cs): its case, its two ends and its mark.
ARROW_DRAWN = {"case", "derived", "head", "mark", "mark_at", "tail"}
# The marks each case may carry (ADR-D03.25).
ARROW_MARKS = {
    "a": {None}, "b": {None}, "c": {"mark.overlap.unsigned", "mark.overlap.toward", "mark.overlap.away"},
    "d": {None, "mark.outside.directed"}, "e": {None, "mark.outside.undirected"}, "f": {None},
}


def arrow_problems(step: int, dump: dict) -> list[str]:
    """C10 (ADR-D03.24, .25): the state arrow each main view draws, judged against the strip's anchors in the same
    dump. The case is the view's own, so Global and Local may differ. An arrow is drawn in (b) and in (d) alone; in (b)
    its tail is the Wanted piece's anchor and its head the Target's; a case that needs both ends placed is given only
    where the view draws both anchors; every place is inside the view; nothing but what is drawn is carried, and no
    length among it (ADR-D03.26)."""
    shown = views(dump)
    arrows = shown.get("arrow")
    if not isinstance(arrows, dict):
        return [f"step {step}: the dump carries no state arrow"]
    problems = []

    def point(value):
        if not isinstance(value, dict) or set(value) != {"x", "y"}:
            return None
        x, y = value["x"], value["y"]
        return (x, y) if all(isinstance(v, (int, float)) and math.isfinite(v) for v in (x, y)) else None

    for view in ("Global", "Local"):
        drawn = arrows.get(view)
        if drawn is None:
            problems.append(f"step {step}: {view} has no arrow layer")
            continue
        extra = sorted(set(drawn) - ARROW_DRAWN)
        if extra:
            problems.append(f"step {step}: {view}'s arrow carries {extra}, not drawn on screen")
        case, mark = drawn.get("case"), drawn.get("mark")
        if case not in ARROW_MARKS:
            problems.append(f"step {step}: {view}'s arrow is in the case {case!r}, not one of (a) to (f)")
            continue
        if mark not in ARROW_MARKS[case]:
            problems.append(f"step {step}: {view}'s arrow in case ({case}) carries the mark {mark}")
        tail, head, mark_at = point(drawn.get("tail")), point(drawn.get("head")), point(drawn.get("mark_at"))
        has_arrow = tail is not None and head is not None
        if (drawn.get("tail") is None) != (drawn.get("head") is None) or (has_arrow and tail == head):
            problems.append(f"step {step}: {view} draws an arrow with one end, or with no length")
        if has_arrow and case not in ("b", "d"):
            problems.append(f"step {step}: {view} draws an arrow in case ({case})")
        if case == "b" and not has_arrow:
            problems.append(f"step {step}: {view} is in case (b) and draws no arrow")
        if (mark is None) != (drawn.get("mark_at") is None):
            problems.append(f"step {step}: {view}'s mark and its place do not go together")
        for name, place in (("tail", tail), ("head", head), ("mark", mark_at)):
            if place is not None and not all(0 <= v <= 1 for v in place):
                problems.append(f"step {step}: {view}'s arrow has its {name} at {place}, off the view")
        anchors = {anchor.get("name"): (anchor.get("x"), anchor.get("y")) for anchor in (shown.get("anchors") or {}).get(view) or []}
        both = "wanted" in anchors and "target" in anchors
        if case in ("b", "c") and not both:
            problems.append(f"step {step}: {view} is in case ({case}) without both the Wanted and the Target anchors")
        if case in ("d", "e") and both:
            problems.append(f"step {step}: {view} is in case ({case}) although it draws both anchors")

        def near(a, b):
            return a is not None and b is not None and all(isinstance(v, (int, float)) for v in b) and math.hypot(a[0] - b[0], a[1] - b[1]) < 1e-6

        if case == "b" and both and has_arrow and not (near(tail, anchors["wanted"]) and near(head, anchors["target"])):
            problems.append(f"step {step}: {view}'s arrow does not run from the Wanted piece's anchor to the Target's")
        if case == "c" and both and not near(mark_at, anchors["target"]):
            problems.append(f"step {step}: {view}'s overlap mark is not at the Target's anchor")
    return problems


def local_anchor_problems(step: int, dump: dict) -> list[str]:
    """Local's anchors, asserted where they must show: Local frames one cell's turning region, so when the strip's
    Target stands for a slot in the framed cell (model_slot of the strip's orbit and Target) and Global draws the
    Target's anchor, Local must draw it too."""
    shown = views(dump)
    orbit, target = shown.get("orbit"), shown.get("target")
    if not isinstance(orbit, int) or not isinstance(target, int):
        return []
    slot = model_slot(orbit, target)
    framed = (dump.get("local_plan") or {}).get("framed", -1)
    anchors = shown.get("anchors") or {}
    in_global = any(anchor.get("name") == "target" for anchor in anchors.get("Global") or [])
    in_local = any(anchor.get("name") == "target" for anchor in anchors.get("Local") or [])
    if slot is not None and slot // STICKERS_PER_CELL == framed and in_global and not in_local:
        return [f"step {step}: Local frames cell {framed}, the Target's cell, but does not draw the Target's anchor"]
    return []


def selection_problems(step: int, dump: dict, pieces: list[int] | None) -> list[str]:
    """A hit names its slot: on the solved base state the sticker sits on its home slot, on the lattice, in Global
    (view 1); its piece is the model's piece of that slot; the outline every view draws marks it as selected; and Local
    frames its cell."""
    selection = (dump.get("pick") or {}).get("selection")
    if selection is None:
        return [f"step {step}: the corner click selected no sticker"]
    problems = []
    slot, sticker = selection.get("slot"), selection.get("sticker")
    if slot is None or slot != sticker or selection.get("lattice") is not True:
        problems.append(f"step {step}: the pick names slot {slot} for sticker {sticker} (lattice "
                        f"{selection.get('lattice')}), not the sticker's home slot on the solved state")
    if selection.get("view") != 1:
        problems.append(f"step {step}: the click in Global selected in view {selection.get('view')}")
    if pieces is not None and isinstance(sticker, int) and 0 <= sticker < len(pieces) \
            and pieces[sticker] != selection.get("piece"):
        problems.append(f"step {step}: sticker {sticker} names piece {selection.get('piece')}, not the model's "
                        f"{pieces[sticker]}")
    if views(dump).get("outline", {}).get("selection") != selection.get("piece"):
        problems.append(f"step {step}: the views' outline marks piece {views(dump).get('outline', {}).get('selection')} "
                        f"as selected, not the picked piece {selection.get('piece')}")
    plan = dump.get("local_plan") or {}
    if isinstance(slot, int) and (plan.get("framed") != slot // STICKERS_PER_CELL or plan.get("by_selection") is not True):
        problems.append(f"step {step}: Local frames cell {plan.get('framed')} (by selection: {plan.get('by_selection')}),"
                        f" not the selected sticker's cell {slot // STICKERS_PER_CELL}")
    return problems


def hover_name(picked: dict) -> str:
    """StatusLine.PickName: the inspector's line on the base terms (PieceInspection.Line, Jumble off)."""
    slot = picked.get("slot")
    return (f"piece {picked.get('piece')} · sticker {picked.get('sticker')} · "
            + (f"cell C{slot // STICKERS_PER_CELL + 1}" if slot is not None else "off lattice"))


def expect_base_pick(dumps: list[dict], source: dict, state: str | None, pieces: list[int] | None = None) -> list[str]:
    """C1 (D03-C-18, D03-C-02), sample mode on the base puzzle. `pieces` is the model's slot_piece (d02_run's
    slot_pieces); the run passes none and the check reads it when the model is present."""
    steps = [dump.get("do") for dump in dumps]
    if steps[:len(BASE_PICK_STEPS)] != BASE_PICK_STEPS:
        return [f"the steps written were {steps}"]
    if pieces is None and _RUN is not None:
        try:
            pieces = _RUN.slot_pieces()
        except (OSError, KeyError):  # the model is not in this checkout: the piece check is skipped, and said so below
            pieces = None
    piece_check = "on" if pieces is not None else "SKIPPED (assets/model.npz unread)"
    problems = []
    if any(dump.get("sample") is not True for dump in dumps):
        problems.append("a step ran outside sample mode")
    if any((dump.get("local_plan") or {}).get("jumble") is not False for dump in dumps[1:]):
        problems.append("Local's plan is not the base puzzle's (Jumble on or missing)")
    for step in range(1, len(BASE_PICK_STEPS), 2):
        problems += anchor_problems(step, dumps[step])
        problems += block_problems(step, dumps[step])
        problems += block_mark_problems(step, dumps[step])
        problems += arrow_problems(step, dumps[step])
    for step in SELECTED_AT:
        problems += selection_problems(step, dumps[step], pieces)
        problems += local_anchor_problems(step, dumps[step])
    # E follows the key map's Set Target on the sample strip: the Target moves (CS minor 9: a refusal alone, such as
    # "no unfinished position is listed in this orbit", does not show that E reached target.current.set and set it). It
    # changes neither the selection nor anything the session holds, and names no Jumble cap.
    before, after = views(dumps[E_AT - 2]), views(dumps[E_AT])
    if after.get("target") is None or after.get("target") == before.get("target"):
        said = " and only refused" if NO_TARGET in lines(dumps[E_AT]) else ""
        problems.append(f"step {E_AT}: E left the strip's Target at {after.get('target')}{said}")
    if (dumps[E_AT].get("pick") or {}).get("selection") != (dumps[E_AT - 2].get("pick") or {}).get("selection"):
        problems.append(f"step {E_AT}: E changed the selection")
    if dumps[E_AT].get("named", -1) != dumps[E_AT - 2].get("named", -1):
        problems.append(f"step {E_AT}: E named a Jumble cap on the base puzzle")
    cleared = dumps[CLEARED_AT]
    if (cleared.get("pick") or {}).get("selection") is not None or views(cleared).get("outline", {}).get("selection") is not None:
        problems.append(f"step {CLEARED_AT}: the click at the opening's centre did not clear the selection and its outline")
    # The pointer at rest on Global after the drag hovers a sticker; the same outline marks it as hovered, and the
    # selection stays.
    rest = dumps[HOVER_AT]
    hover = (rest.get("pick") or {}).get("hover")
    if hover is None:
        problems.append(f"step {HOVER_AT}: the pointer at rest on Global hovers no sticker")
    elif views(rest).get("outline", {}).get("hover") != hover.get("piece"):
        problems.append(f"step {HOVER_AT}: the views' outline marks piece {views(rest).get('outline', {}).get('hover')} "
                        f"as hovered, not the hovered piece {hover.get('piece')}")
    # C5 (D03-F-02 part): both main views' status lines open with the hovered sticker's name, in the inspector's words.
    if hover is not None:
        name = hover_name(hover)
        lines_shown = views(rest).get("status_lines") or {}
        for view in ("Global", "Local"):
            if not str(lines_shown.get(view) or "").startswith(name):
                problems.append(f"step {HOVER_AT}: {view}'s status line reads {lines_shown.get(view)!r}, not the hovered "
                                f"{name!r} first")
    if (rest.get("pick") or {}).get("selection") != (dumps[HOVER_AT - 2].get("pick") or {}).get("selection"):
        problems.append(f"step {HOVER_AT}: the drag changed the selection")
    # No step changes mechanical state: the outline's revision is the opening's throughout.
    revisions = {views(dump).get("outline", {}).get("revision") for dump in dumps[1:]}
    if len(revisions) != 1:
        problems.append(f"the revision moved during the run: {sorted(revisions, key=str)}")
    final = (dumps[-1].get("pick") or {})
    if final.get("stale", 0) != 0 or final.get("dropped", 0) != 0:
        problems.append(f"{final.get('stale')} stale and {final.get('dropped')} dropped picks")
    anchors = (views(dumps[-1]).get("anchors") or {})
    print(f"{BASE_PICK}: {final.get('hits')} hits, {final.get('misses')} misses; model piece check {piece_check}; anchors in Global "
          f"{len(anchors.get('Global') or [])}, in Local {len(anchors.get('Local') or [])}")
    return problems


EXPECT[BASE_PICK] = expect_base_pick
IN_SAMPLE_MODE.add(BASE_PICK)


# C2 (D03-C-12): the strip's anchors in every Global chart, by the chart's own projection.
HOPF_ANCHORS = "d03-c-hopf-anchors"
HOPF_ANCHORS_STEPS = ["start", "wait 2500 ms", "command view.preset.global.hopf_rings", "wait 1500 ms", "drag 160 0",
                      "wait 800 ms", "command view.preset.global.chain", "wait 1500 ms"]
# The wait after each phase and the chart Global draws there.
HOPF_CHARTS = {1: "chain", 3: "rings", 5: "rings", 7: "chain"}


def global_anchor(dump: dict, name: str):
    for anchor in ((views(dump).get("anchors") or {}).get("Global") or []):
        if anchor.get("name") == name:
            return anchor.get("x"), anchor.get("y")
    return None


def expect_hopf_anchors(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """C2: Global draws the strip's anchors on the chain, on the Hopf rings, after a drag turns the rings, and on the
    chain again. The chart moves them: the Target's anchor sits elsewhere on the rings than on the chain, and the drag
    moves it on the rings. Back on the chain they are drawn again (the drag turned the linked camera, so not where they
    first sat). The revision never moves."""
    steps = [dump.get("do") for dump in dumps]
    if steps[:len(HOPF_ANCHORS_STEPS)] != HOPF_ANCHORS_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    if any(dump.get("sample") is not True for dump in dumps):
        problems.append("a step ran outside sample mode")
    for step, chart in HOPF_CHARTS.items():
        drawn = views(dumps[step]).get("chart")
        if drawn != chart:
            problems.append(f"step {step}: Global draws the {drawn}, not the {chart}")
        problems += anchor_problems(step, dumps[step])
        problems += arrow_problems(step, dumps[step])
    at = {step: global_anchor(dumps[step], "target") for step in HOPF_CHARTS}
    if any(place is None for place in at.values()):
        problems.append(f"the Target's anchor is missing in Global at a step: {at}")
    else:
        def moved(a, b) -> bool:
            return abs(a[0] - b[0]) + abs(a[1] - b[1]) > 1e-4
        if not moved(at[1], at[3]):
            problems.append("step 3: the Target's anchor did not follow the rings (it sits where the chain put it)")
        if not moved(at[3], at[5]):
            problems.append("step 5: the drag turned the rings but not the Target's anchor")
    revisions = {views(dump).get("outline", {}).get("revision") for dump in dumps[1:]}
    if len(revisions) != 1:
        problems.append(f"the revision moved during the run: {sorted(revisions, key=str)}")
    print(f"{HOPF_ANCHORS}: Target's anchor in Global {at}")
    return problems


EXPECT[HOPF_ANCHORS] = expect_hopf_anchors
IN_SAMPLE_MODE.add(HOPF_ANCHORS)


# C3 (D03-C-13, D03-P-10 part): status patterns fed by the sample draft through the sample status map.
STATUS = "d03-c-status"
STATUS_STEPS = ["start", "wait 4000 ms", "command operation.phase.append_twist", "command operation.phase.append_twist",
                "wait 1500 ms", "command view.preview.scrub back", "wait 1500 ms", "command operation.preview.cancel",
                "wait 1500 ms"]
STATUS_STAGED, STATUS_PREFIX, STATUS_CANCELLED = 4, 6, 8
SAMPLE_MAP = Path(__file__).resolve().parents[2] / "tools" / "looklab" / "data" / "samples" / "d03" / "status-sample-map.json"


def sample_map() -> dict:
    return json.loads(SAMPLE_MAP.read_text(encoding="utf-8"))


def pattern(dump: dict, name: str) -> dict:
    return ((dump.get("status_patterns") or {}).get("statuses") or {}).get(name) or {}


def expect_status(dumps: list[dict], source: dict, state: str | None, mapping: dict | None = None) -> list[str]:
    """C3: the staged sample draft marks its moves' pieces as the preview pattern, sourced as sample; at a prefix the
    first move's pieces are the unchecked prefix and the preview pattern is empty; after the cancel no pattern is
    sourced as sample. The sample state is the map's, bound through its session fixture."""
    mapping = mapping if mapping is not None else sample_map()
    steps = [dump.get("do") for dump in dumps]
    if steps[:len(STATUS_STEPS)] != STATUS_STEPS:
        return [f"the steps written were {steps}"]
    if state != mapping["state"]:
        return [f"{STATUS} needs the {mapping['state']} session fixture, not {state}"]
    problems = []
    if any(dump.get("sample") is not True for dump in dumps):
        problems.append("a step ran outside sample mode")
    moves = mapping["moves"]
    both = sorted(set(moves[0]) | set(moves[1 % len(moves)]))
    first = sorted(set(moves[0]))

    def shows(step: int, name: str, pieces: list[int]) -> None:
        entry = pattern(dumps[step], name)
        if entry.get("source") != "sample" or entry.get("count") != len(pieces) or entry.get("pieces") != pieces[:32]:
            problems.append(f"step {step}: the {name} pattern shows {entry.get('count')} pieces from "
                            f"{entry.get('source')!r}, not the sample map's {len(pieces)}")

    def empty(step: int, name: str) -> None:
        if pattern(dumps[step], name).get("count", 0) != 0:
            problems.append(f"step {step}: the {name} pattern is not empty")

    shows(STATUS_STAGED, "preview", both)
    empty(STATUS_STAGED, "unchecked_prefix")
    shows(STATUS_PREFIX, "unchecked_prefix", first)
    empty(STATUS_PREFIX, "preview")
    cancelled = (dumps[STATUS_CANCELLED].get("status_patterns") or {}).get("statuses") or {}
    if any((entry or {}).get("source") == "sample" for entry in cancelled.values()):
        problems.append(f"step {STATUS_CANCELLED}: a pattern is still sourced from the sample draft after the cancel")
    for name in ("preview", "unchecked_prefix", "stale"):
        empty(STATUS_CANCELLED, name)
    print(f"{STATUS}: preview {pattern(dumps[STATUS_STAGED], 'preview').get('count')}, unchecked prefix "
          f"{pattern(dumps[STATUS_PREFIX], 'unchecked_prefix').get('count')}")
    return problems


EXPECT[STATUS] = expect_status
IN_SAMPLE_MODE.add(STATUS)
ON_FIXTURE.add(STATUS)


# C4 (D03-F-13, D03-S-16, D03-F-20 part): the frame-wide marks on every free and preview pane's head.
MARKS = "d03-c-marks"
MARKS_STEPS = ["start", "wait 3000 ms", "command view.preview.open", "wait 800 ms", "command explore.set on", "wait 800 ms",
               "command session.practice", "wait 800 ms", "command tuning.open",
               "command token.override.set rail.lock.whole=0.62 0.16 40", "wait 800 ms",
               "command file.document.open census.6cs", "wait 800 ms", "command explore.set off", "wait 800 ms"]
COLOURS = "non-standard colours"
# The frame-wide marks Global must show at each wait (in any order).
MARKS_WANTED = {3: set(), 5: set(), 7: set(), 10: {COLOURS}, 12: {COLOURS}, 14: {COLOURS}}
# What the band above the views must say at each wait: Explore, then the practice copy (the owner's Q1.4).
MARKS_BAND = {3: (False, False), 5: (True, False), 7: (True, True), 10: (True, True), 12: (True, True), 14: (False, True)}


def expect_marks(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """C4: at each wait, Global's frame-wide marks are the ones switched on so far, the band above the views says the
    special states that are on, and every shown free pane's head
    (the preview pane from its opening on) carries exactly those marks, in Global's order and words."""
    steps = [dump.get("do") for dump in dumps]
    if steps[:len(MARKS_STEPS)] != MARKS_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    if any(dump.get("sample") is not True for dump in dumps):
        problems.append("a step ran outside sample mode")
    heads = 0
    for step, wanted in MARKS_WANTED.items():
        shown = views(dumps[step])
        frame = shown.get("frame_marks")
        if frame is None or set(frame) != wanted:
            problems.append(f"step {step}: Global's frame-wide marks are {frame}, not {sorted(wanted)}")
        band = tuple(((dumps[step].get(part) or {}).get(row) or {}).get("band") if row else (dumps[step].get(part) or {}).get("band")
                     for part, row in (("explore", None), ("session", "practice")))
        if band != MARKS_BAND[step]:
            problems.append(f"step {step}: the band says {band} of Explore and the practice copy, not {MARKS_BAND[step]}")
        rows = shown.get("pane_marks") or []
        if "preview" not in [row.get("pane") for row in rows]:
            problems.append(f"step {step}: the preview pane's head is not shown")
        for row in rows:
            heads += 1
            if row.get("words") != frame:
                problems.append(f"step {step}: the {row.get('pane')} pane's head carries {row.get('words')}, not Global's "
                                f"{frame}")
    revisions = {views(dump).get("outline", {}).get("revision") for dump in dumps[1:]}
    if len(revisions) != 1:
        problems.append(f"the revision moved during the run: {sorted(revisions, key=str)}")
    print(f"{MARKS}: {heads} pane heads checked; panes at the end "
          f"{[row.get('pane') for row in views(dumps[-1]).get('pane_marks') or []]}")
    return problems


EXPECT[MARKS] = expect_marks
IN_SAMPLE_MODE.add(MARKS)


# C6 (D03-G-03): the art probe's three layout defects, at 1280 and 2000 wide (GS row 8).
FIT = ("d03-c-fit-1280", "d03-c-fit-2000")
FIT_STEPS = ["start", "wait 4000 ms", "command jumble.cap.name C151", "wait 1503 ms", "command jumble.repair.focus",
             "wait 1005 ms", "text 2", "wait 1806 ms", "command operation.preview.commit", "wait 2000 ms"]
FIT_STAGED, FIT_COMMITTED = 7, 9


def fit_defects(dump: dict) -> list[str]:
    """The recorded defects among one dump's texts that do not fit (d03.c_fit): a view's status line shortened, the
    Preview ready chip's text at its top edge, a History row of a repair shortened."""
    found = []
    for entry in dump.get("d03", {}).get("c_fit") or []:
        group, name, text, fault = (entry.get(key) or "" for key in ("group", "name", "text", "fault"))
        if group.startswith("view:") and name == "Status" and fault == "shortened":
            found.append(f"{group}'s status line is shortened: {text!r}")
        elif text.startswith("Preview ready") and fault.startswith("touches"):
            found.append(f"the Preview ready chip's text touches its top edge ({group})")
        elif text.startswith("Repair") and fault == "shortened":
            found.append(f"{text!r} is shortened in {group}")
    return found


def expect_fit(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """C6: no recorded layout defect at any wait; the preview is staged and then committed."""
    steps = [dump.get("do") for dump in dumps]
    if steps[:len(FIT_STEPS)] != FIT_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    if any("c_fit" not in (dump.get("d03") or {}) for dump in dumps[1:]):
        problems.append("a step wrote no fit list (d03.c_fit)")
    for step, shown in enumerate(dumps):
        if shown.get("do", "").startswith("wait "):
            problems += [f"step {step}: {defect}" for defect in fit_defects(shown)]
    if not (dumps[FIT_STAGED].get("preview") or {}).get("id"):
        problems.append(f"step {FIT_STAGED}: no preview is staged")
    print(f"d03-c-fit: {sum(len((d.get('d03') or {}).get('c_fit') or []) for d in dumps)} texts did not fit over the run")
    return problems


for _script in FIT:
    EXPECT[_script] = expect_fit
    ON_FIXTURE.add(_script)


# The LV3 card's view.residuals (the reduced run's finding): the rail cell opened in place.
RESIDUALS = "d03-c-residuals"
RESIDUALS_STEPS = ["start", "wait 3000 ms", "command view.residuals", "wait 800 ms", "command view.residuals O07",
                   "wait 800 ms", "command view.residuals O99", "wait 800 ms"]
NO_ORBIT = "it needs an orbit from O00 to O34"  # SolvingDemo.SwitchOrbit's words (pinned)


def expect_residuals(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """No argument opens the working orbit's rail cell, which names the orbit first ("O07 · ..."); O07 opens O07's; O99
    is refused with the orbit switch's words and O07's cell stays open. The revision never moves."""
    steps = [dump.get("do") for dump in dumps]
    if steps[:len(RESIDUALS_STEPS)] != RESIDUALS_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    if any(dump.get("sample") is not True for dump in dumps):
        problems.append("a step ran outside sample mode")
    if views(dumps[1]).get("rail_expanded") is not None:
        problems.append("step 1: a rail cell is open before the row ran")
    working = views(dumps[3]).get("orbit")
    for step, orbit in ((3, working), (5, 7), (7, 7)):
        shown = views(dumps[step]).get("rail_expanded")
        if not isinstance(orbit, int) or shown != orbit:
            problems.append(f"step {step}: the rail cell open is {shown}, not orbit {orbit}")
        elif not any(line.startswith(f"O{orbit:02d} · ") for line in lines(dumps[step])):
            problems.append(f"step {step}: orbit O{orbit:02d}'s cell is not on screen")
    if not any(NO_ORBIT in line for line in lines(dumps[7])):
        problems.append(f"step 7: O99 was not refused with {NO_ORBIT!r}")
    revisions = {views(dump).get("outline", {}).get("revision") for dump in dumps[1:]}
    if len(revisions) != 1:
        problems.append(f"the revision moved during the run: {sorted(revisions, key=str)}")
    return problems


EXPECT[RESIDUALS] = expect_residuals
IN_SAMPLE_MODE.add(RESIDUALS)


# C10 (ADR-D03.13; T3-K1; D03-P-25, D03-C-18 part): the click rule. A plain left click picks, Ctrl+click on a grip
# commits one direct twist, and no drag commits: a left drag turns the 3D spin, a right drag the 4D rotation, and a
# Ctrl+left drag pans. The scripts inject their input inside the shell, so they prove the shell's rule and nothing
# about Windows input; the rate of accidental twists per 100 picks is the acceptance run's.
CLICK_RULE = "d03-c-click-rule"
CLICK_RULE_STEPS = ["start", "wait 2500 ms", "command jumble.cap.name C151", "wait 1500 ms", "local click 0.5 0.48",
                    "wait 600 ms", "command grip.select", "command grip.frame.next", "command view.mode.raw",
                    "wait 1400 ms", "grip pick Local", "wait 601 ms", "hold Ctrl", "grip click Local", "wait 1600 ms",
                    "release Ctrl", "drag 120 0 in local", "wait 602 ms", "drag 0 90 in local right", "wait 603 ms",
                    "hold Ctrl", "drag 60 30 in local ctrl", "wait 604 ms", "release Ctrl", "wait 1000 ms"]
CLICK_RULE_BASE = "d03-c-click-rule-base"
CLICK_RULE_BASE_STEPS = ["start", "wait 2500 ms", "click 0.02 0.02", "wait 800 ms", "click 0.5 0.5", "wait 801 ms",
                         "hold Ctrl", "click 0.02 0.02 ctrl", "wait 802 ms", "release Ctrl", "drag 160 0", "wait 803 ms",
                         "drag 0 120 right", "wait 804 ms", "hold Ctrl", "drag 80 40 ctrl", "wait 805 ms",
                         "release Ctrl", "wait 806 ms"]
CLICK_RULE_CAP = 150
# The three drags of each script, by the wait that follows each: what the drag is, the wait before it, and whether it
# turns the camera (the pan does not; it moves the picture).
CLICK_RULE_DRAGS = (("the left drag", "wait 1600 ms", "wait 602 ms", True), ("the right drag", "wait 602 ms", "wait 603 ms", True),
                    ("the Ctrl+left drag", "wait 603 ms", "wait 604 ms", False))
CLICK_RULE_BASE_DRAGS = (("the left drag", "wait 802 ms", "wait 803 ms", True), ("the right drag", "wait 803 ms", "wait 804 ms", True),
                         ("the Ctrl+left drag", "wait 804 ms", "wait 805 ms", False))


def shown_head(dump: dict) -> tuple:
    """The head a dump shows: the revision the shell last bound and its state digest (ShellJumble.Bind)."""
    motion = dump.get("motion") or {}
    return motion.get("state_revision"), motion.get("state_digest")


def picked_piece(dump: dict):
    return ((dump.get("pick") or {}).get("selection") or {}).get("piece")


def drag_problems(dumps: dict, drags: tuple) -> list[str]:
    """Each drag did what its binding says and nothing else: a left and a right drag turn the camera and do not pan; a
    Ctrl+left drag pans and does not turn; no drag's release is a click, so the selection stays."""
    problems = []
    for name, before, after, turns in drags:
        was, now = dumps[before], dumps[after]
        turned = now.get("camera_turns", 0) - was.get("camera_turns", 0)
        panned = views(now).get("pan_steps", 0) - views(was).get("pan_steps", 0)
        if turns and (turned <= 0 or panned != 0):
            problems.append(f"{name} turned the camera by {turned} steps and panned by {panned}; it must turn and not pan")
        if not turns and (panned <= 0 or turned != 0):
            problems.append(f"{name} panned by {panned} steps and turned the camera by {turned}; it must pan and not turn")
        if picked_piece(now) != picked_piece(was):
            problems.append(f"{name} changed the selection: its release was taken as a click")
    return problems


def expect_click_rule(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """The Jumble puzzle, on grip-frame's fixture and cap. The plain click in Local picks a sticker of the cap and
    commits nothing; with the cap gripped, the plain click at the grip's centre picks and commits nothing; the
    Ctrl+click there commits exactly one twist, the grip's J twist, and the shown head follows; after it no drag
    commits or is refused a twist."""
    steps = [dump.get("do") for dump in dumps]
    if steps[:len(CLICK_RULE_STEPS)] != CLICK_RULE_STEPS:
        return [f"the steps written were {steps}"]
    at = {name: dumps[index] for index, name in enumerate(CLICK_RULE_STEPS)}
    waits = [name for name in CLICK_RULE_STEPS if name.startswith("wait ") and name != "wait 2500 ms"]
    if any(not at[name].get("grip") for name in waits):
        return ["the click-rule script is missing a grip checkpoint: it needs the fixture's live Jumble session"]
    problems = []

    def head(name):
        grip = at[name]["grip"]
        return tuple(grip.get(field) for field in ("state_digest", "committed", "refused"))

    opening = head("wait 1500 ms")
    slot = ((at["wait 600 ms"].get("pick") or {}).get("selection") or {}).get("slot")
    if not isinstance(slot, int) or slot // STICKERS_PER_CELL != CLICK_RULE_CAP:
        problems.append(f"the plain click in Local picked slot {slot}, not a sticker of cap {CLICK_RULE_CAP}")
    grip = at["wait 1400 ms"]["grip"]
    if grip.get("cap") != CLICK_RULE_CAP:
        problems.append(f"grip.select gripped cap {grip.get('cap')}, not the picked cap {CLICK_RULE_CAP}")
    if picked_piece(at["wait 601 ms"]) is None:
        problems.append("the plain click at the grip's centre picked nothing")
    for name, what in (("wait 600 ms", "the plain click in Local"), ("wait 1400 ms", "gripping the cap"),
                       ("wait 601 ms", "the plain click at the grip's centre")):
        if head(name) != opening:
            problems.append(f"{what} changed the head: {opening} to {head(name)}")
    # The Ctrl+click: one commit, none refused, the grip's own J twist, and the head the shell shows follows it.
    before, after = at["wait 601 ms"]["grip"], at["wait 1600 ms"]["grip"]
    item = next((row.get("item") for row in grip.get("keys") or [] if row.get("chord") == "KeyJ"), None)
    if after.get("committed") != before.get("committed", -1) + 1 or after.get("refused") != before.get("refused"):
        problems.append(f"Ctrl+click on the grip did not commit exactly one twist: committed {before.get('committed')} to "
                        f"{after.get('committed')}, refused {before.get('refused')} to {after.get('refused')}")
    if (after.get("host") or {}).get("last") != {"cap": CLICK_RULE_CAP, "item": item}:
        problems.append(f"Ctrl+click committed {(after.get('host') or {}).get('last')}, not cap {CLICK_RULE_CAP}'s twist {item}")
    if after.get("state_digest") == before.get("state_digest"):
        problems.append("Ctrl+click on the grip did not move the head")
    if shown_head(at["wait 1600 ms"]) == shown_head(at["wait 601 ms"]) or None in shown_head(at["wait 1600 ms"]):
        problems.append(f"the shown head did not follow the Ctrl+click's twist: {shown_head(at['wait 1600 ms'])}")
    # No drag commits: the grip's head and the shown head are the twist's from there on.
    twisted, shown = head("wait 1600 ms"), shown_head(at["wait 1600 ms"])
    for name in ("wait 602 ms", "wait 603 ms", "wait 604 ms", "wait 1000 ms"):
        if head(name) != twisted or shown_head(at[name]) != shown:
            problems.append(f"at {name!r} the head had moved after a drag: {twisted} to {head(name)}")
    problems += drag_problems(at, CLICK_RULE_DRAGS)
    counts = [head(name)[1] for name in ("wait 1500 ms", "wait 601 ms", "wait 1600 ms", "wait 1000 ms")]
    if all(isinstance(count, int) for count in counts):
        print(f"{CLICK_RULE}: twists committed by the two plain clicks {counts[1] - counts[0]}, by the Ctrl+click "
              f"{counts[2] - counts[1]}, by the three drags {counts[3] - counts[2]}")
    return problems


EXPECT[CLICK_RULE] = expect_click_rule
ON_FIXTURE.add(CLICK_RULE)


def expect_click_rule_base(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """The base puzzle. The corner click picks and the centre click clears; the base puzzle has no grip in this build
    (conflict 1), so the Ctrl+click twists nothing; no drag commits or changes the selection. The head the shell shows,
    and the revision of the outline it sent, are the opening's at every wait."""
    steps = [dump.get("do") for dump in dumps]
    if steps[:len(CLICK_RULE_BASE_STEPS)] != CLICK_RULE_BASE_STEPS:
        return [f"the steps written were {steps}"]
    at = {name: dumps[index] for index, name in enumerate(CLICK_RULE_BASE_STEPS)}
    problems = []
    if any((dump.get("local_plan") or {}).get("jumble") is not False for dump in dumps[1:]):
        problems.append("Local's plan is not the base puzzle's (Jumble on or missing)")
    if any(dump.get("grip") for dump in dumps):
        problems.append("the base puzzle shows a grip: this run is written for a build without one (conflict 1), and its "
                        "Ctrl+click must then be judged as the Jumble run's is")
    if picked_piece(at["wait 800 ms"]) is None:
        problems.append("the plain corner click picked no sticker")
    if picked_piece(at["wait 801 ms"]) is not None:
        problems.append("the plain click at the opening's centre did not clear the selection")
    waits = [name for name in CLICK_RULE_BASE_STEPS if name.startswith("wait ")]
    opening = shown_head(at[waits[0]])
    if not isinstance(opening[0], int) or opening[0] < 0 or not opening[1]:
        problems.append(f"the dump carries no head to judge by: {opening}")
    for index, name in enumerate(waits[1:], 1):
        before = CLICK_RULE_BASE_STEPS[CLICK_RULE_BASE_STEPS.index(name) - 1]
        if shown_head(at[name]) != opening:
            problems.append(f"the head moved by {name!r}, after {before!r}: {opening} to {shown_head(at[name])}")
    revisions = {views(at[name]).get("outline", {}).get("revision") for name in waits}
    if len(revisions) != 1:
        problems.append(f"the revision moved during the run: {sorted(revisions, key=str)}")
    problems += drag_problems(at, CLICK_RULE_BASE_DRAGS)
    print(f"{CLICK_RULE_BASE}: the Ctrl+click with no grip {'picked' if picked_piece(at['wait 802 ms']) is not None else 'picked nothing'}"
          f"; head {opening[0]} throughout: {not any('head moved' in problem for problem in problems)}")
    return problems


EXPECT[CLICK_RULE_BASE] = expect_click_rule_base


# C12 (ADR-D03.18, .19; D03-C-08, C-10 part): the presets by their rows and the pick layer by its own key.
PRESETS = "d03-c-presets"
PRESETS_STEPS = ["start", "wait 2500 ms", "chord 7", "wait 800 ms", "command view.preset.global.hopf_rings", "wait 1500 ms",
                 "command script.layout.orbit_plan", "wait 1501 ms", "command view.local.plan.default",
                 "command view.preset.global.chain", "wait 1502 ms", "chord 6", "wait 801 ms"]
CHAIN, RINGS, DEFAULT_PLAN, STUDY_PLAN = "projection chain", "Hopf rings", "Default", "Orbit study"
# At each wait: Global's preset, Local's preset, and the pick layers of Global and Local.
PRESETS_WANTED = {1: (CHAIN, DEFAULT_PLAN, ["cells", "cells"]), 3: (CHAIN, DEFAULT_PLAN, ["stickers", "cells"]),
                  5: (RINGS, DEFAULT_PLAN, ["stickers", "cells"]), 7: (RINGS, STUDY_PLAN, ["stickers", "cells"]),
                  10: (CHAIN, DEFAULT_PLAN, ["stickers", "cells"]), 12: (CHAIN, DEFAULT_PLAN, ["cells", "cells"])}


def expect_presets(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """C12: at each wait the two presets and the two pick layers are the ones the steps so far ask for: a layer's key
    changes one view's pick layer and no preset, and a preset's row changes one view's preset and no pick layer. Each
    view's border switcher shows its present preset's name, and each status line names its view's pick layer."""
    steps = [dump.get("do") for dump in dumps]
    if steps[:len(PRESETS_STEPS)] != PRESETS_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    if any(dump.get("sample") is not True for dump in dumps):
        problems.append("a step ran outside sample mode")
    for step, (in_global, in_local, picks) in PRESETS_WANTED.items():
        shown = views(dumps[step])
        if (shown.get("global_preset"), shown.get("local_preset")) != (in_global, in_local):
            problems.append(f"step {step}: the presets are {shown.get('global_preset')!r} and {shown.get('local_preset')!r}, "
                            f"not {in_global!r} and {in_local!r}")
        if shown.get("pick_layers") != picks:
            problems.append(f"step {step}: the pick layers are {shown.get('pick_layers')}, not {picks}")
        switchers = shown.get("preset_switchers") or {}
        if (switchers.get("Global"), switchers.get("Local")) != ("preset: " + in_global, "preset: " + in_local):
            problems.append(f"step {step}: the border switchers show {switchers.get('Global')!r} and {switchers.get('Local')!r}")
        words = shown.get("pick_words") or {}
        if (words.get("Global"), words.get("Local")) != ("picks " + picks[0], "picks " + picks[1]):
            problems.append(f"step {step}: the status lines name {words.get('Global')!r} and {words.get('Local')!r}")
    revisions = {views(dump).get("outline", {}).get("revision") for dump in dumps[1:]}
    if len(revisions) != 1:
        problems.append(f"the revision moved during the run: {sorted(revisions, key=str)}")
    print(f"{PRESETS}: {len(PRESETS_WANTED)} waits checked; at the end {views(dumps[-1]).get('preset_switchers')}")
    return problems


EXPECT[PRESETS] = expect_presets
IN_SAMPLE_MODE.add(PRESETS)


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


# Block 4's capture script (the integrator's request, 7 December 2026): the history view and a selected entry (C14),
# the pin (C15), the view presets' radial menu (C12) and the Inspector's View section, where the class opacity
# fields are (C13). What the core draws for them (the arrow, the dimming, the outlines) is not in a chrome-lane
# picture.
VIEWS = "d03-c-views"
VIEWS_STEPS = ["start", "wait 2500 ms", "click DockRail_history_sample", "command view.open history", "click HistoryEntry1",
               "wait 1500 ms", "command view.pin history", "click HistoryEntry3", "wait 1501 ms", "chord F2",
               "command view.preset.radial", "wait 1502 ms", "chord Escape", "click DockRail_inspector", "click ScopeGlobal",
               "wait 2501 ms"]
EXPECT[VIEWS] = capture_only(VIEWS_STEPS)
IN_SAMPLE_MODE.add(VIEWS)


# C17 (ADR-D03.10, .53; T1-Q6 (a)): a panel's content and its activity are two axes. A sample task makes the Tasks
# panel busy, Escape arms its stop, and Cancel beside the tab stops it. The demo states (F12) then go over every
# panel: empty, loading, error, stale, and stale with busy together; Cancel beside the Scripts tab lets that panel's
# busy state go and leaves it stale; the last F12 clears both axes. The dump names each panel that is not ready and
# idle by its content, with "+busy" or "+armed" (RowsC.Dump, "panels").
PANELS = "d03-c-panels"
PANELS_STEPS = ["start", "click DockTab_tasks", "click RunSampleTask", "chord Escape", "click PanelCancel_tasks", "wait 600 ms",
                "chord F12", "chord F12", "chord F12", "chord F12", "wait 601 ms", "chord F12", "wait 602 ms",
                "click PanelCancel_scripts", "wait 603 ms", "chord F12"]
PANELS_DEMO = ((6, "empty"), (7, "loading"), (8, "error"), (9, "stale"), (11, "stale+busy"))


def panels(dump: dict) -> dict:
    return views(dump).get("panels") or {}


def expect_panels(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    steps = [dump.get("do") for dump in dumps]
    if steps[:len(PANELS_STEPS)] != PANELS_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    if any(dump.get("sample") is not True for dump in dumps):
        problems.append("a step ran outside sample mode")
    for step, word in ((2, "ready+busy"), (3, "ready+armed"), (4, None)):
        if panels(dumps[step]).get("tasks") != word:
            problems.append(f"step {step}: the Tasks panel reads {panels(dumps[step]).get('tasks')!r}, not {word!r}")
    for step, word in PANELS_DEMO:
        shown = panels(dumps[step])
        if len(shown) < 2 or set(shown.values()) != {word}:
            problems.append(f"step {step}: the panels read {shown!r}, not {word!r} on each")
    after = panels(dumps[13])
    if after.get("scripts") != "stale" or {word for name, word in after.items() if name != "scripts"} != {"stale+busy"}:
        problems.append(f"step 13: Cancel beside Scripts left {after!r}")
    if panels(dumps[15]):
        problems.append(f"step 15: the last F12 left {panels(dumps[15])!r}")
    for dump in dumps:
        errors = dump.get("errors") or {}
        if errors.get("count") != 0 or errors.get("failures") != 0:
            problems.append(f"step {dump.get('step')}: the error lamp is {errors!r}")
    return problems


EXPECT[PANELS] = expect_panels
IN_SAMPLE_MODE.add(PANELS)


# C18 (ADR-D03.3; T1-Q1 (a)): "Move pane", the keyboard's move of a centre pane to an edge (the draft row pane.move).
# The dump gives the centre's arrangement in one line (RowsC.Dump, "centre"): a split side by side is "[a | b]",
# stacked "[a / b]". The pane drag is a window row of the sitting.
PANES = "d03-c-panes"
PANES_STEPS = ["start", "command view.open history", "command pane.move", "command pane.move left", "command pane.move up:views",
               "command pane.move tab", "command pane.move down:views", "command view.close history", "command pane.move"]
PANES_CENTRES = ["pair", "[pair | history.view]", "[pair / history.view]", "[history.view | pair]", "[pair / history.view]",
                 "[pair / history.view]", "[history.view / pair]", "pair", "pair"]
PANES_SAID = {2: "History view: moved to the bottom edge", 3: "History view: moved to the left edge", 4: "the views: moved to the top edge",
              5: "Move pane: it takes left, right, up or down, and a pane's name after a colon", 6: "the views: moved to the bottom edge",
              8: "Move pane: no other pane is open: the views fill the centre"}


def expect_panes(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    steps = [dump.get("do") for dump in dumps]
    if steps[:len(PANES_STEPS)] != PANES_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    if any(dump.get("sample") is not True for dump in dumps):
        problems.append("a step ran outside sample mode")
    for step, centre in enumerate(PANES_CENTRES):
        if views(dumps[step]).get("centre") != centre:
            problems.append(f"step {step}: the centre is {views(dumps[step]).get('centre')!r}, not {centre!r}")
    for step, said in PANES_SAID.items():
        if not any(said in line for line in lines(dumps[step])):
            problems.append(f"step {step}: the frame does not say {said!r}")
    for dump in dumps:
        errors = dump.get("errors") or {}
        if errors.get("count") != 0 or errors.get("failures") != 0:
            problems.append(f"step {dump.get('step')}: the error lamp is {errors!r}")
    return problems


EXPECT[PANES] = expect_panes
IN_SAMPLE_MODE.add(PANES)


# C19 (ADR-D03.4, .5; T1-Q2 (a), T1-Q3 (a); CR-D03-8): what a layout keeps. The dump's "layouts" object (RowsC.Dump)
# gives the layout in use, whether it is rearranged, the layouts the user saved, how often the user's store was
# written and the session's switch. Each layout keeps its working arrangement; only Save as writes the store; only
# Reset restores a layout's own arrangement; the sample session's Gallery takes effect once with one notice.
LAYOUTS = "d03-c-layouts"
LAYOUTS_STEPS = ["start", "command view.open history", "command work.layout.set layout:script", "command work.layout.set layout:solve",
                 "command workspace.set save:Solve", "command workspace.set save:Blocks", "command work.layout.set layout:solve",
                 "command work.layout.reset", "command work.layout.reset", "command work.layout.set layout:gallery",
                 "command file.layout.export layouts.json", "command file.layout.check layouts.json",
                 "command file.layout.check damaged-layouts.json", "command workspace.set session:off",
                 "command work.layout.set layout:user:Blocks"]
# Each step's layout in use, whether it is rearranged, the saved layouts and the writes of the user's store.
LAYOUTS_KEPT = [("solve", False, [], 0), ("solve", True, [], 0), ("script", False, [], 0), ("solve", True, [], 0), ("solve", True, [], 0),
                ("user:Blocks", False, ["Blocks"], 1), ("solve", True, ["Blocks"], 1), ("solve", False, ["Blocks"], 1),
                ("solve", False, ["Blocks"], 1), ("gallery", True, ["Blocks"], 1), ("gallery", True, ["Blocks"], 1),
                ("gallery", True, ["Blocks"], 1), ("gallery", True, ["Blocks"], 1), ("gallery", True, ["Blocks"], 1),
                ("user:Blocks", False, ["Blocks"], 1)]
LAYOUTS_CENTRES = {0: "pair", 1: "[pair | history.view]", 3: "[pair | history.view]", 5: "[pair | history.view]",
                   6: "[pair | history.view]", 7: "pair", 14: "[pair | history.view]"}
LAYOUTS_SAID = {4: "Solve is a preset's name; a saved layout takes another", 5: "Saved as the layout Blocks",
                8: "Solve is at its preset already", 9: "Gallery: the session's layout is loaded; Reset restores the layout's own",
                10: "Exported 1 layout to layouts.json", 11: "layouts.json: 1 layout, each a legal arrangement",
                12: "damaged-layouts.json is refused whole: Editor over views: the stored arrangement tabs a pane over the Global and Local views",
                13: "Load the session's layout: off; a layout opens at its own arrangement"}


def expect_layouts(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    steps = [dump.get("do") for dump in dumps]
    if steps[:len(LAYOUTS_STEPS)] != LAYOUTS_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    if any(dump.get("sample") is not True for dump in dumps):
        problems.append("a step ran outside sample mode")
    for step, (in_use, rearranged, saved, writes) in enumerate(LAYOUTS_KEPT):
        kept = views(dumps[step]).get("layouts") or {}
        found = (kept.get("in_use"), kept.get("rearranged"), kept.get("saved"), kept.get("writes"))
        if found != (in_use, rearranged, saved, writes):
            problems.append(f"step {step}: the layouts are {found!r}, not {(in_use, rearranged, saved, writes)!r}")
        if kept.get("session") is not (step < 13):
            problems.append(f"step {step}: the session's switch is {kept.get('session')!r}")
    for step, centre in LAYOUTS_CENTRES.items():
        if views(dumps[step]).get("centre") != centre:
            problems.append(f"step {step}: the centre is {views(dumps[step]).get('centre')!r}, not {centre!r}")
    for step, said in LAYOUTS_SAID.items():
        if not any(said in line for line in lines(dumps[step])):
            problems.append(f"step {step}: the frame does not say {said!r}")
    for dump in dumps:
        errors = dump.get("errors") or {}
        if errors.get("count") != 0 or errors.get("failures") != 0:
            problems.append(f"step {dump.get('step')}: the error lamp is {errors!r}")
    return problems


EXPECT[LAYOUTS] = expect_layouts
IN_SAMPLE_MODE.add(LAYOUTS)


# C20 (ADR-D03.6; T1-Q4 (a); D03-F-12): a layout that a program prepares. The dump's "layout_preview" object
# (RowsC.Dump) gives the held preview's id, its name, whether it is stale, the panes it would close and open and
# whether its sheet is open; "pair" is the pair's arrangement and "layout_steps" the layout history's step count with
# the newest step's name. Preparing changes nothing; Apply, by the preview's id, is one named step.
PREVIEW = "d03-c-layout-preview"
PREVIEW_STEPS = ["start", "command view.open history", "command script.layout.stacked", "wait 1500 ms",
                 "command work.layout.set preview:layout.other", "command view.close history",
                 "command work.layout.set preview:layout.stacked", "command script.layout.stacked", "wait 1501 ms",
                 "command work.layout.set preview:layout.stacked", "command layout.undo"]
# Each step from the first wait on: whether a preview is held and whether it is stale; the pair's arrangement. The
# first preview holds the layout it was prepared in, with the history view open: once that view is closed the preview
# is stale (the capture lane's first play, 7 December 2026). The script never opens the preview's sheet, so no dump
# lists the panes the layout would close or open (the outside review's B-8: the lists are the sheet's, and a dump
# holds only what is on screen).
PREVIEW_HELD = {3: False, 4: False, 5: True, 6: True, 8: False}
PREVIEW_PAIRS = {1: "side", 3: "side", 6: "side", 8: "side", 9: "stacked", 10: "side"}
PREVIEW_SAID = {3: "Stacked: a layout is prepared; its chip in the top bar opens it", 4: "no layout preview is named layout.other",
                6: "the layout changed after Stacked was prepared; run layout.stacked again", 9: "Applied the layout Stacked"}
PREVIEW_STEP = "Layout preview: Stacked"


def expect_layout_preview(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    steps = [dump.get("do") for dump in dumps]
    if steps[:len(PREVIEW_STEPS)] != PREVIEW_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    if any(dump.get("sample") is not True for dump in dumps):
        problems.append("a step ran outside sample mode")
    for step in (0, 1, 9, 10):
        if views(dumps[step]).get("layout_preview") is not None:
            problems.append(f"step {step}: a layout preview is held: {views(dumps[step]).get('layout_preview')!r}")
    for step, stale in PREVIEW_HELD.items():
        held = views(dumps[step]).get("layout_preview") or {}
        found = (held.get("id"), held.get("name"), held.get("stale"), held.get("closes"), held.get("opens"), held.get("sheet"))
        if found != ("layout.stacked", "Stacked", stale, None, None, False):
            problems.append(f"step {step}: the layout preview is {found!r}")
    for step, pair in PREVIEW_PAIRS.items():
        if views(dumps[step]).get("pair") != pair:
            problems.append(f"step {step}: the pair is {views(dumps[step]).get('pair')!r}, not {pair!r}")
    for step, said in PREVIEW_SAID.items():
        if not any(said in line for line in lines(dumps[step])):
            problems.append(f"step {step}: the frame does not say {said!r}")
    counts = [list(views(dump).get("layout_steps") or [None, None]) for dump in dumps]
    # Preparing a layout and a refused Apply make no step: the history is the same after the first wait and after
    # the refused Apply, and no step is named after the preview before Apply. (The history view's own open and
    # close are steps of the frame's, recorded when it is laid out.)
    if counts[3][0] is None or counts[4] != counts[3]:
        problems.append(f"steps 3 and 4: the layout history moved: {counts[3]!r} then {counts[4]!r}")
    if any(counts[step][1] == PREVIEW_STEP for step in range(0, 9)):
        problems.append(f"a step is named {PREVIEW_STEP!r} before Apply: {counts[:9]!r}")
    if counts[8][0] is None or counts[9] != [counts[8][0] + 1, PREVIEW_STEP]:
        problems.append(f"step 9: Apply is not one step named {PREVIEW_STEP!r}: {counts[8]!r} then {counts[9]!r}")
    if counts[10][0] != counts[9][0] or counts[10][1] == PREVIEW_STEP:
        problems.append(f"step 10: layout.undo did not step back from the applied layout: {counts[10]!r}")
    # The outside review's U-13 (8 December 2026): the undo withdraws the notice of the layout it left, so "Applied
    # the layout Stacked" never stands over the views side by side.
    if any(PREVIEW_SAID[9] in line for line in lines(dumps[10])):
        problems.append(f"step 10: the frame still says {PREVIEW_SAID[9]!r} after layout.undo")
    for dump in dumps:
        errors = dump.get("errors") or {}
        if errors.get("count") != 0 or errors.get("failures") != 0:
            problems.append(f"step {dump.get('step')}: the error lamp is {errors!r}")
    return problems


EXPECT[PREVIEW] = expect_layout_preview
IN_SAMPLE_MODE.add(PREVIEW)


CHANGE = "d03-c-layout-change"
CHANGE_STEPS = ["start", "chord 3", "chord F", "chord F", "wait 3500 ms", "chord M", "chord M", "wait 2500 ms",
                "command work.layout.set layout:script", "click LabelsToggle", "chord Ctrl+Alt+Z"]
CHANGE_UNDO = "Ctrl+Alt+Z"
# The line the bar shows after each step (none where no line stands), and its parts: kind, what, others, key.
CHANGE_LINES = {
    1: "Layout: Analyse by 3; undo Ctrl+Alt+Z", 2: "Focus: on (+1 more) by F; undo Ctrl+Alt+Z",
    3: "Focus: off (+2 more) by F; undo Ctrl+Alt+Z", 4: "Focus: off (+2 more) by F; undo Ctrl+Alt+Z",
    5: "Maximise: on by M; undo Ctrl+Alt+Z", 6: "Maximise: off (+1 more) by M; undo Ctrl+Alt+Z",
    7: "Maximise: off (+1 more) by M; undo Ctrl+Alt+Z",
    8: "Layout: Script; undo Ctrl+Alt+Z", 9: None, 10: "Labels: off by Ctrl+Alt+Z",
}
CHANGE_PARTS = {1: ("Layout", "Analyse", 0, "3"), 3: ("Focus", "off", 2, "F"), 5: ("Maximise", "on", 0, "M"),
                8: ("Layout", "Script", 0, None), 10: ("Labels", "off", 0, "Ctrl+Alt+Z")}
# The steps whose change marks the two main views, and the steps where no cell carries a mark: before any change,
# after the long wait, after the pointer's own step and after a labels step. (After the shorter wait the marks of
# the step before may or may not have cleared, so that step is not read.)
CHANGE_MARKS_VIEWS = (1, 2, 3, 5, 6, 8)
CHANGE_MARKS_NONE = (0, 4, 9, 10)
CHANGE_VIEWS = ["view:Global", "view:Local"]


def expect_layout_change(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    steps = [dump.get("do") for dump in dumps]
    if steps[:len(CHANGE_STEPS)] != CHANGE_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    if any(dump.get("sample") is not True for dump in dumps):
        problems.append("a step ran outside sample mode")
    told = [views(dump).get("layout_change") for dump in dumps]
    if any(change is None for change in told):
        return problems + ["the frame names no layout change (the dump has no layout_change)"]
    if told[0].get("line") is not None or told[0].get("marked"):
        problems.append(f"step 0: a line or a mark stands before any change: {told[0]!r}")
    for step, line in CHANGE_LINES.items():
        if told[step].get("line") != line:
            problems.append(f"step {step}: the line is {told[step].get('line')!r}, not {line!r}")
    for step, parts in CHANGE_PARTS.items():
        found = (told[step].get("kind"), told[step].get("what"), told[step].get("others"), told[step].get("key"))
        if found != parts:
            problems.append(f"step {step}: the line's parts are {found!r}, not {parts!r}")
    for step in CHANGE_MARKS_VIEWS:
        marked, drawn = told[step].get("marked") or [], told[step].get("drawn") or []
        if any(cell not in marked for cell in CHANGE_VIEWS):
            problems.append(f"step {step}: the two views do not carry the mark: {marked!r}")
        if any(cell not in drawn for cell in CHANGE_VIEWS) or any(cell not in marked for cell in drawn):
            problems.append(f"step {step}: the marks drawn are {drawn!r}, of {marked!r}")
    for step in CHANGE_MARKS_NONE:
        if told[step].get("marked") or told[step].get("drawn"):
            problems.append(f"step {step}: a cell carries the mark: {told[step].get('marked')!r}, drawn {told[step].get('drawn')!r}")
    # A layout switch marks more than the views: the cells of the other layout.
    if len(told[1].get("marked") or []) <= len(CHANGE_VIEWS):
        problems.append(f"step 1: another layout marks only {told[1].get('marked')!r}")
    for dump in dumps:
        errors = dump.get("errors") or {}
        if errors.get("count") != 0 or errors.get("failures") != 0:
            problems.append(f"step {dump.get('step')}: the error lamp is {errors!r}")
    return problems


EXPECT[CHANGE] = expect_layout_change
IN_SAMPLE_MODE.add(CHANGE)


# C24 (ADR-D01.41; D03-C-04): the camera link's mark takes a click. The mark is on both frames; a click on either
# runs the row camera.link with no argument, which toggles the link, and where the mark takes a click its tooltip
# ends with what the click does. The dump has the link (`d03.c_views.linked`) and each frame's marks as drawn
# (`global_marks`, `local_marks`: a chip's words, " | ", its tooltip).
LINK_MARK = "d03-c-link-mark"
LINK_GLOBAL, LINK_LOCAL = "GlobalMark_mark_link", "LocalMark_mark_link"
LINK_STEPS = ["start", "wait 2500 ms", f"click {LINK_GLOBAL}", "wait 500 ms", f"click {LINK_LOCAL}", "wait 500 ms",
              "command camera.link off", "wait 500 ms", f"click {LINK_GLOBAL}", "wait 500 ms"]
# Whether the rotation is linked: at the start, and at the wait after each click and after the row.
LINK_AT = {0: True, 1: True, 3: False, 5: True, 7: False, 9: True}
# What the frame's line says after a change (the link alone), and what a mark's tooltip adds where it takes a click.
LINK_SAID = {True: "Rotation linked: one camera turns Global and Local together.",
             False: "Rotation unlinked: Global and Local each turn with their own camera."}
LINK_CLICK = {True: " Click to unlink.", False: " Click to link."}
LINK_WORDS = {True: "rotation", False: "rotation unlinked"}


def link_marks(dump: dict, place: str) -> list[str]:
    """A frame's marks that name the rotation's link, as the dump writes them."""
    return [mark for mark in dump.get(place) or [] if isinstance(mark, str) and any(said in mark for said in LINK_SAID.values())]


def expect_link_mark(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    steps = [dump.get("do") for dump in dumps]
    if steps != LINK_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    for step, linked in LINK_AT.items():
        dump = dumps[step]
        if views(dump).get("linked") is not linked:
            problems.append(f"step {step}: the rotation's link is {views(dump).get('linked')!r}, not {linked!r}")
        tip = LINK_SAID[linked] + LINK_CLICK[linked]
        for place in ("global_marks", "local_marks"):
            marks = link_marks(dump, place)
            # One mark for the link on each frame: its word (or, with labels off, its word in the tooltip) and the
            # tooltip that ends with what a click does.
            if len(marks) != 1 or not marks[0].endswith(tip) or not (marks[0].startswith(LINK_WORDS[linked] + " | ")
                                                                  or f" | {LINK_WORDS[linked]}: " in marks[0]):
                problems.append(f"step {step}: {place} names the link as {marks!r}")
        # A change is said on the frame's line, without the click's words.
        if step > 1 and not any(group == "frame" and LINK_SAID[linked] in str(text) and "Click to" not in str(text)
                                for group, text in dump.get("lines") or []):
            problems.append(f"step {step}: the frame does not say {LINK_SAID[linked]!r}")
    return problems


EXPECT[LINK_MARK] = expect_link_mark
IN_SAMPLE_MODE.add(LINK_MARK)


# C23 (ADR-D01.36, .45; D03-F-02): each main view's line. The dump has each view's gesture row as shown (each
# gesture's icon and words), how many of them carry a drawn glyph, every gesture on the row's tooltip, and the view's
# zoom as the wheel asked for it with the largest factor the core's limit allows (`d03.c_views.view_lines`).
LINES = "d03-c-view-lines"
LINES_STEPS = ["start", "wait 2500 ms", "wheel 3", "wait 800 ms", "wheel 40 in local", "wait 1200 ms",
               "wheel -80 in local", "wait 1200 ms", "wheel -3", "wait 800 ms"]
# The shell's gestures in a view (D03/ViewLines.cs), in the row's order. The keys stand in the row of key caps.
LINES_POINTER = ["drag: turn view", "right drag: turn in 4D", "wheel: zoom", "Ctrl+drag: pan", "click: select",
                 "right click: menu", "selection drag: reference"]
LINES_CAP, LINES_JOIN, LINES_NOTCH, LINES_MOST = 96, "  \u00b7  ", 1.1, 16
# The factor each view's wheel has asked for at each wait: Global's, then Local's.
LINES_ASKED = {1: (1, 1), 3: (LINES_NOTCH ** 3, 1), 5: (LINES_NOTCH ** 3, LINES_MOST), 7: (LINES_NOTCH ** 3, .5),
               9: (1, .5)}


def gesture_icon(words: str) -> str:
    """The icon of a gesture written as "what the hand does: what it does" (ViewGestures.Of)."""
    act = words.split(":")[0].strip().lower()
    return ("gesture.drag" if act.endswith("drag") else "gesture.click" if act.endswith("click")
            else "gesture.wheel" if act == "wheel" else "bind.key")


def gestures_kept(gestures: list[str], cap: int = LINES_CAP) -> int:
    """How many gestures a row shows: from the first, while their joined words stay under the cap."""
    length = kept = 0
    for words in gestures:
        length += (len(LINES_JOIN) if kept else 0) + len(words)
        if length > cap:
            break
        kept += 1
    return kept


def zoom_times(factor: float) -> str:
    from decimal import ROUND_HALF_UP, Decimal
    shown = Decimal(factor).quantize(Decimal("0.1") if factor >= 10 else Decimal("0.01"), rounding=ROUND_HALF_UP)
    text = format(shown, "f")
    return "\u00d7" + (text.rstrip("0").rstrip(".") if "." in text else text)


def zoom_words(asked: float, limit: float | None) -> str | None:
    """A view's zoom on its line (ViewValues.Zoom): nothing at the opening zoom, the factor alone where the view
    draws what was asked, and both where the limit allows less."""
    drawn = limit if limit is not None and limit < asked else asked
    if abs(asked - 1) < .005 and abs(drawn - 1) < .005:
        return None
    if abs(asked - drawn) < .005:
        return "zoom " + zoom_times(asked)
    return f"zoom {zoom_times(asked)} asked, {zoom_times(drawn)} drawn"


def expect_view_lines(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    steps = [dump.get("do") for dump in dumps]
    if steps != LINES_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    if any(dump.get("sample") is not True for dump in dumps):
        problems.append("a step ran outside sample mode")
    cut = None
    for step, asked_now in LINES_ASKED.items():
        dump = dumps[step]
        lines, status = views(dump).get("view_lines") or {}, views(dump).get("status_lines") or {}
        for view, asked in (("Global", asked_now[0]), ("Local", asked_now[1])):
            line, every = lines.get(view) or {}, LINES_POINTER
            shown = [[gesture_icon(words), words] for words in every[:gestures_kept(every)]]
            if line.get("row") is not True or line.get("shown") != shown:
                problems.append(f"step {step}: {view}'s gesture row shows {line.get('shown')!r} (on screen "
                                f"{line.get('row')!r}), not {shown!r}")
            if line.get("all") != LINES_JOIN.join(every):
                problems.append(f"step {step}: {view}'s row names {line.get('all')!r} on its tooltip, not every gesture")
            # With the icon font each gesture has its glyph; without it the words stand alone.
            if line.get("glyphs") not in (0, len(shown)):
                problems.append(f"step {step}: {view}'s row draws {line.get('glyphs')!r} glyphs for {len(shown)} gestures")
            on_screen = _RUN.texts(dump, "view:" + view) if _RUN is not None else []
            missing = [words for _, words in shown if words not in on_screen]
            if _RUN is not None and missing:
                problems.append(f"step {step}: {view}'s frame does not show {missing!r}")
            said = str(status.get(view) or "")
            carried = [words for words in every if words in said]
            if carried:
                problems.append(f"step {step}: {view}'s status line still carries {carried!r}")
            zoom = line.get("zoom") or {}
            if not isinstance(zoom.get("asked"), (int, float)) or abs(zoom["asked"] - asked) > 1e-6 * asked:
                problems.append(f"step {step}: {view}'s wheel asked for {zoom.get('asked')!r}, not {asked!r}")
                continue
            limit = zoom.get("limit")
            words = zoom_words(zoom["asked"], limit)
            if view == "Local" and step == 5 and isinstance(limit, (int, float)):
                cut = limit < LINES_MOST - .005
            tail = said.split(LINES_JOIN)[-1] if LINES_JOIN in said else ""
            if view == "Global":
                # Global's values are its revision, then its zoom.
                wanted = tail.split("  zoom ")[0] + ("  " + words if words else "")
                if not tail.startswith("revision ") or tail != wanted:
                    problems.append(f"step {step}: Global's status line ends {tail!r}, not with its revision and "
                                    f"{words!r}")
            elif (tail if tail.startswith("zoom ") else None) != words or ("zoom " in said) != (words is not None):
                problems.append(f"step {step}: Local's status line reads {said!r}, not ending with {words!r}")
    if cut is not None:
        print(f"{LINES}: at the largest zoom the core's limit {'cuts' if cut else 'does not cut'} Local's zoom")
    return problems


EXPECT[LINES] = expect_view_lines
IN_SAMPLE_MODE.add(LINES)


def register(run) -> None:
    """Registers the track's expectations in d02_run's tables (run is the d02_run module); never rebinds them."""
    global _RUN
    _RUN = run
    run.EXPECT.update(EXPECT)
    run.IN_SAMPLE_MODE.update(IN_SAMPLE_MODE)
    run.ON_FIXTURE.update(ON_FIXTURE)
