"""ADR-D03, track B (the preview and session model): the expectations of the track's scripts (d02_scripts/d03-b-<name>.json).

d02_run.py loads this file and calls register() once, in track order (build step A0). The track adds its expectations
here, as d02_layout.py adds its own, and never edits d02_run.py. Empty until the track's first script.
"""
from __future__ import annotations

import re

# The track's scripts and their expectations: {script name: expect(dumps, source, state) -> problems}.
EXPECT: dict = {}
# The track's scripts that run on a session fixture, and those that run in sample mode (d02_run's tables).
ON_FIXTURE: set = set()
IN_SAMPLE_MODE: set = set()


# B3, gate row 3 (D03-P-14, D03-P-19 part, D03-P-22, D03-P-06 part): a Library macro's preview in sample mode on the
# base puzzle, its scrub and its prefix commit. The sample preview pane shows the sample rule's effects; drawn pose: K2
# (the host's preview builds Jumble repairs only, so part 1 draws no base-puzzle pose; integrator's ruling on B3).
PREVIEW_MACRO = "Three-cycle A"
PREVIEW_STEPS = ["start", "wait 2000 ms", f"command operation.preview macro:{PREVIEW_MACRO}", "wait 1500 ms",
                 "command view.preview.scrub back", "wait 1000 ms", "command operation.preview.commit", "wait 1500 ms"]
# What the dump's d03 object holds of the staged macro: only what the sample preview pane and the commit bar draw
# (RowsB.Dump; a dump holds only what is on screen). Its release, its chain and its author class are not drawn in
# sample mode, so the console tests check them, not this script.
PREVIEW_STAGED = {"statement": f"preview {PREVIEW_MACRO}", "source": "library", "status": "ready", "reason": None,
                  "moves": 4, "scrub": 4}
PREVIEW_FIELDS = {"id", "statement", "source", "status", "reason", "moves", "scrub"}
# The frame's status line after the commit (LabDemo's commit), as the dump's screen text reads it.
PREVIEW_COMMITTED = re.compile(rf"Committed t-\d{{4}}: {re.escape(PREVIEW_MACRO)} "
                               r"\(3 moves, a prefix rechecked as its own preview\)")


def expect_preview(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """The pane and the commit bar show the Library macro's ready preview, four twists with the scrub at the end; the
    scrub goes one twist back on the same preview; the commit takes that prefix, rechecked as its own preview, and the
    frame says so; no field outside the drawn ones is dumped; no step counts an error."""
    steps = [dump.get("do") for dump in dumps]
    if steps != PREVIEW_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    previews = [dump.get("d03", {}).get("sample_preview") for dump in dumps]
    for index, preview in enumerate(previews):
        if preview is not None and set(preview) != PREVIEW_FIELDS:
            problems.append(f"step {index}: the dump holds {sorted(set(preview) - PREVIEW_FIELDS)} beyond what is drawn")
    if previews[0] is not None or previews[1] is not None:
        problems.append(f"a preview was staged before the command: {previews[:2]}")
    staged = previews[2] or {}
    for key, value in PREVIEW_STAGED.items():
        if staged.get(key) != value:
            problems.append(f"step 2: the preview's {key} is {staged.get(key)!r}, not {value!r}")
    if previews[3] != staged:
        problems.append("step 3: the preview changed while nothing was asked")
    scrubbed = previews[4] or {}
    if scrubbed.get("scrub") != 3 or scrubbed.get("moves") != 4:
        problems.append(f"step 4: the scrub is {scrubbed.get('scrub')} of {scrubbed.get('moves')}, not 3 of 4")
    if scrubbed.get("id") != staged.get("id"):
        problems.append("step 4: the scrub staged another preview")
    for index in (6, 7):
        if previews[index] is not None:
            problems.append(f"step {index}: a preview is still pending after the commit: {previews[index]}")
    said = [text for dump in dumps[6:] for group, text in dump.get("lines", []) if group == "frame"]
    if not any(PREVIEW_COMMITTED.fullmatch(text) for text in said):
        problems.append(f"steps 6 and 7: the frame does not say the prefix was committed: {said!r}")
    for index, dump in enumerate(dumps):
        errors = dump.get("errors", {})
        if errors.get("lamp") is not True or errors.get("count") != 0 or errors.get("failures") != 0:
            problems.append(f"step {index}: the error lamp is {errors!r}")
    return problems


EXPECT["d03-b-preview"] = expect_preview
IN_SAMPLE_MODE.add("d03-b-preview")


def register(run) -> None:
    """Registers the track's expectations in d02_run's tables (run is the d02_run module)."""
    run.EXPECT.update(EXPECT)
    run.ON_FIXTURE.update(ON_FIXTURE)
    run.IN_SAMPLE_MODE.update(IN_SAMPLE_MODE)
