"""Play the 1280x720 layout scripts (D02-CU-05 and D02-CU-06, Astra round 1) and check that nothing leaves the window.

  python -B renderer/shell/d02_layout.py --out NEW_FOLDER [--script layout-1280|layout-1280-repair] [--build DIR]

It plays one script of renderer/shell/d02_scripts/ through d02_run.py on wj-ia-300's session fixture
(work/build/d02-fixtures/wj-ia-300, written by build_d02_fixtures.py) and registers the script's expectation there.
layout-1280 (the default, D02-CU-05) runs in sample mode, which holds Research's data: the opening Solve layout, the
Runs peer pane beside the pair, Analyse, Solve again, and the Focus layer editor open in the right dock.
layout-1280-repair (D02-CU-06) runs on the session's own frame, which holds the repair preview (sample mode has none):
the Focus layer editor open, repair row 2 staged beside the pair under it, and the cancel. At each checked step the top
bar, both side docks, the bottom dock, Global, Local and Global's opening lie wholly inside the 1280x720 window;
Global's opening is at least the core's 128 px on each side; and Local is at least 0.2 of the pair. It prints
d02_run's `M600_D02_RUN_PASS` or `M600_D02_RUN_FAIL` line. A run opens a window on the GPU (machine mark W) and keeps
the owner's window rule: never on top, never the foreground. Run one script at a time.
"""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import d02_run  # noqa: E402

WINDOW = (1280, 720)
CORE_MIN_TEXTURE = d02_run.CORE_MIN_TEXTURE
# Each script's checked steps, by the dump's "do", and what each must show besides the frame fitting.
CHECKED = {
    "layout-1280": {
        "wait 4000 ms": "solve",
        "wait 1500 ms": "runs",
        "wait 1501 ms": "analyse",
        "wait 1502 ms": "back",
        "wait 1004 ms": "editor",
    },
    "layout-1280-repair": {
        "wait 4000 ms": "solve",
        "wait 1004 ms": "editor",
        "wait 1806 ms": "staged",
        "wait 1007 ms": "cancelled",
    },
}
SAMPLE_MODE = {"layout-1280"}
INSIDE = ("top_bar", "left_dock", "right_dock", "bottom_dock", "global", "local", "global_opening")


def frame_problems(name: str, frame: dict | None) -> list[str]:
    """The frame of one checked step: every part inside the window, Global's opening at least the core's surface,
    Local at least 0.2 of the pair."""
    if not isinstance(frame, dict) or "window" not in frame:
        return [f"{name}: the step wrote no frame geometry"]
    width, height = frame["window"]
    problems = []
    if (width, height) != WINDOW:
        problems.append(f"{name}: the window is {width:.0f}x{height:.0f}, not {WINDOW[0]}x{WINDOW[1]}")
    for key in ("top_bar", "global", "local", "global_opening"):
        if key not in frame:
            problems.append(f"{name}: the {key.replace('_', ' ')} is not on screen")
    for key in INSIDE:
        if key not in frame:
            continue
        x, y, w, h = frame[key]
        if x < -0.5 or y < -0.5 or x + w > width + 0.5 or y + h > height + 0.5:
            problems.append(f"{name}: the {key.replace('_', ' ')} leaves the {width:.0f}x{height:.0f} window: "
                            f"x {x:.0f} to {x + w:.0f}, y {y:.0f} to {y + h:.0f}")
    if "global_opening" in frame:
        _, _, w, h = frame["global_opening"]
        if w < CORE_MIN_TEXTURE or h < CORE_MIN_TEXTURE:
            problems.append(f"{name}: Global's opening is {w:.0f}x{h:.0f} px, under the core's {CORE_MIN_TEXTURE} px")
    if "global" in frame and "local" in frame:
        share = frame["local"][2] / max(1.0, frame["global"][2] + frame["local"][2])
        if share < 0.2:
            problems.append(f"{name}: Local is {share:.2f} of the pair's width, under ADR-D01's 0.2")
    return problems


def expect(script: str):
    """The expectation of one layout script: its checked steps' frames fit, the research pane shows in Runs and
    Analyse, the right dock's editor is open before and while the repair is staged, and the staged repair's pane is
    drawn and gone after the cancel."""
    checked = CHECKED[script]

    def check(dumps: list[dict], source: dict, state: str | None) -> list[str]:
        by_step = {dump.get("do"): dump for dump in dumps}
        if any(step not in by_step for step in checked):
            return [f"the steps written were {[dump.get('do') for dump in dumps]}"]
        problems = []
        for step, name in checked.items():
            dump = by_step[step]
            frame = dump.get("frame") or {}
            problems += frame_problems(name, dump.get("frame"))
            if name in ("runs", "analyse") and (dump.get("research") or {}).get("pane") is not True:
                problems.append(f"{name}: the research pane is not shown")
            if name in ("editor", "staged") and not frame.get("right_dock", [0, 0, 0, 0])[2] > 48:
                problems.append(f"{name}: the right dock shows no open panel")
            if name == "staged" and not (dump.get("preview") or {}).get("pane"):
                problems.append("staged: no preview pane was drawn beside the pair")
            if name == "cancelled" and (dump.get("preview") or {}).get("pane"):
                problems.append("cancelled: the preview pane stayed")
            if "global_opening" in frame:
                dock = frame.get("right_dock", [0, 0, 0, 0])
                print(f"{script} {name}: Global opening {frame['global_opening'][2]:.0f}x{frame['global_opening'][3]:.0f}, "
                      f"right dock x {dock[0]:.0f} to {dock[0] + dock[2]:.0f}, min {frame.get('min', {}).get('frame')}")
        return problems

    return check


def register() -> None:
    for script in CHECKED:
        d02_run.EXPECT[script] = expect(script)
        d02_run.ON_FIXTURE.add(script)
        if script in SAMPLE_MODE:
            d02_run.IN_SAMPLE_MODE.add(script)


def main(argv: list[str] | None = None) -> int:
    register()
    arguments = list(sys.argv[1:] if argv is None else argv)
    if "--script" not in arguments:
        arguments = ["--script", "layout-1280", *arguments]
    return d02_run.main(arguments)


if __name__ == "__main__":
    sys.exit(main())
