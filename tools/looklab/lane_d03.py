"""ADR-D03 shell (build step A0): the headless check of the tracks' UI on the mounted frame, and one injected fault."""
import re

# The mode mounts the frame once and calls each track's Run once, in track order (app/Entry.cs, D03UiChecks).
CHECKS = (
    ("d03-ui", r"LOOKLAB_D03_UI_PASS tracks=5"),
)
# A track that is not called must fail the count.
FAULTS = (
    ("d03-ui", "d03-track-skipped"),
)


def run(godot, stage, temporary, env, common, godot_run, failure):
    for mode, pattern in CHECKS:
        result = godot_run(godot, stage, temporary, env, ["--headless", *common, mode])
        if sum(re.fullmatch(pattern, line) is not None for line in result.stdout.splitlines()) != 1:
            raise failure("D03 result missing, repeated or wrong counts: " + mode)
    for mode, fault in FAULTS:
        godot_run(godot, stage, temporary, env, ["--headless", *common, mode, fault], expected_failure=fault)
        print("looklab D03: injected fault rejected: " + fault, flush=True)
    print(f"looklab D03: {len(CHECKS)} headless checks and {len(FAULTS)} injected faults passed", flush=True)
