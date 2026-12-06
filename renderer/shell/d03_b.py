"""ADR-D03, track B (the preview and session model): the expectations of the track's scripts (d02_scripts/d03-b-<name>.json).

d02_run.py loads this file and calls register() once, in track order (build step A0). The track adds its expectations
here, as d02_layout.py adds its own, and never edits d02_run.py. Empty until the track's first script.
"""
from __future__ import annotations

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
# What the dump's d03 object holds of the staged macro (RowsB.Dump): Library macros are the solver's own records.
PREVIEW_STAGED = {"statement": f"preview {PREVIEW_MACRO}", "source": "library", "status": "ready", "reason": None,
                  "provenance": ["library"], "author": "Own", "frame": "ScriptFrame", "moves": 4}


def expect_preview(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """The macro is staged with a release, the Library as its chain, the solver's own class and frame, and evaluated
    effects; the scrub goes one twist back to a prefix of the same preview; the commit takes that prefix, rechecked as
    its own preview, as one History entry of three twists named for the macro; no step counts an error."""
    steps = [dump.get("do") for dump in dumps]
    if steps != PREVIEW_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    previews = [dump.get("d03", {}).get("sample_preview") for dump in dumps]
    if previews[0] is not None or previews[1] is not None:
        problems.append(f"a preview was staged before the command: {previews[:2]}")
    staged = previews[2] or {}
    for key, value in PREVIEW_STAGED.items():
        if staged.get(key) != value:
            problems.append(f"step 2: the preview's {key} is {staged.get(key)!r}, not {value!r}")
    if not isinstance(staged.get("release"), int) or staged.get("release", 0) <= 0:
        problems.append(f"step 2: the preview carries no release number: {staged.get('release')!r}")
    if not staged.get("moved"):
        problems.append("step 2: the preview's effects were not evaluated")
    if (staged.get("scrub"), staged.get("at_prefix")) != (4, False):
        problems.append(f"step 2: the scrub is {staged.get('scrub')}, at a prefix {staged.get('at_prefix')}")
    if previews[3] != staged:
        problems.append("step 3: the preview changed while nothing was asked")
    scrubbed = previews[4] or {}
    if (scrubbed.get("scrub"), scrubbed.get("at_prefix")) != (3, True):
        problems.append(f"step 4: the scrub is {scrubbed.get('scrub')}, at a prefix {scrubbed.get('at_prefix')}")
    if (scrubbed.get("id"), scrubbed.get("release")) != (staged.get("id"), staged.get("release")):
        problems.append("step 4: the scrub staged another preview")
    for index in (6, 7):
        if previews[index] is not None:
            problems.append(f"step {index}: a preview is still pending after the commit: {previews[index]}")
    commits = [dump.get("d03", {}).get("sample_last_commit") for dump in dumps]
    expected = {"origin": "macro", "name": PREVIEW_MACRO, "moves": 3,
                "statement": f"commit {PREVIEW_MACRO} |> prefix(3)"}
    committed = commits[6] or {}
    if {key: committed.get(key) for key in expected} != expected:
        problems.append(f"step 6: the last commit is {committed}, not the prefix of {PREVIEW_MACRO}")
    if commits[5] == commits[6]:
        problems.append("step 6: the commit wrote no History entry")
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
