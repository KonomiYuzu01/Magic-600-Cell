"""ADR-D03 shell (build step A0): the headless check of the tracks' UI on the mounted frame, and one injected fault."""
import re

# The mode mounts the frame once and calls each track's Run once, in track order (app/Entry.cs, D03UiChecks).
CHECKS = (
    ("d03-ui", r"LOOKLAB_D03_UI_PASS tracks=5"),
)
# ADR-D03.16 (C14): the Look Lab check of the history outline runs inside the d03-ui mode (track C) and prints its
# result once: the History entries it saw and the pieces the selected entry's outline marked, which is at least one.
ALSO = {
    "d03-ui": (r"LOOKLAB_D03_HISTORY_OUTLINE entries=[1-9]\d* outlined=[1-9]\d*",
               # K2 gap package 7b: the draft's field, its preview key and the narrow preview (app/Live/K2DraftUi.cs).
               r"LOOKLAB_K2_DRAFT_UI_PASS"),
}
# A track that is not called must fail the count; a host that lets hover select a History entry must fail the
# outline's check.
FAULTS = (
    ("d03-ui", "d03-track-skipped"),
    ("d03-ui", "d03-history-hover"),
)


def run(godot, stage, temporary, env, common, godot_run, failure):
    for mode, pattern in CHECKS:
        result = godot_run(godot, stage, temporary, env, ["--headless", *common, mode])
        if sum(re.fullmatch(pattern, line) is not None for line in result.stdout.splitlines()) != 1:
            raise failure("D03 result missing, repeated or wrong counts: " + mode)
        for also in ALSO.get(mode, ()):
            if sum(re.fullmatch(also, line) is not None for line in result.stdout.splitlines()) != 1:
                raise failure("D03 result missing, repeated or wrong counts: " + mode + " " + also.split(" ")[0])
    for mode, fault in FAULTS:
        godot_run(godot, stage, temporary, env, ["--headless", *common, mode, fault], expected_failure=fault)
        print("looklab D03: injected fault rejected: " + fault, flush=True)
    print(f"looklab D03: {len(CHECKS) + sum(len(also) for also in ALSO.values())} headless checks and {len(FAULTS)} injected faults passed", flush=True)
