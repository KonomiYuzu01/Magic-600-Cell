"""Drive the product shell's own keyboard, pointer and Escape through the window's frame, without a window.

  python -B renderer/shell/frame_check.py [--godot <exe>] [--build DIR]

It builds the shell (build_shell.py; that build goes afterwards) or takes a build of it, starts it under Godot's
--headless with the frame and no core, no host and no session, and plays the scripts below through the shell's own
input. What each step must leave on the screen stands beside the step. It opens no window and needs no GPU: it shows
which part of the frame gets a key or a press, and nothing of the picture, of Windows or of Direct3D.

It prints M600_FRAME_CHECK_PASS, or M600_FRAME_CHECK_FAIL with every step that went another way. Exit 0 on a pass, else 1.
"""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

import argparse
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

import build_shell

FIRST = "Choose a view first"  # what a view's key says while no view is chosen
OFF, BAND = "Explore state off", "Explore: commits are paused"
ON = {"command": "explore.set", "argument": "on"}
CAPS, ROW = "reset the view", "choose Global"  # of the row of key caps: while Global is chosen, and always
RESTS = "as it was"  # both views stand where they stood before the step


def has(*words):
    return ("has", words)


def lacks(*words):
    return ("lacks", words)


def panel(name, there=True):
    return ("panel", (name, there))


# (script, the shell's own settings, steps of (what the driver does, what must hold after it)).
FRAME = [
    # What the steps below must not find is there while no view is chosen.
    ({"chord": "J"}, [has(FIRST)]),
    ({"chord": "F2"}, [has(CAPS)]),
    ({"chord": "J"}, [lacks(FIRST)]),
    # The band lies over the views and moves nothing; its button leaves the keys with the view, before and after its release.
    (ON, [has(BAND), RESTS]),
    ({"pointer": "move", "to": "LeaveExplore"}, []),
    ({"pointer": "press"}, []),
    ({"chord": "J"}, [lacks(FIRST), has(BAND)]),
    ({"pointer": "release"}, [has(OFF), lacks(BAND), RESTS]),
    ({"chord": "J"}, [lacks(FIRST)]),
    # Reached by key, the button is what Enter presses, and the view has the keys again.
    (ON, [has(BAND)]),
    ({"chord": "Shift+Tab"}, [has(BAND), lacks(CAPS)]),
    ({"chord": "Enter"}, [has(OFF), lacks(BAND)]),
    ({"chord": "J"}, [lacks(FIRST)]),
    # The row of key caps comes back with the end of what lay over the frame.
    ({"chord": "Space"}, [lacks(ROW)]),
    ({"chord": "Escape"}, [has(ROW)]),
    ({"chord": "F2"}, [has(CAPS)]),
    # A drawer that is closed or pinned gives the keys back.
    ({"click_control": "DockRail_library"}, [panel("library"), RESTS]),
    ({"click_control": "DrawerClose"}, [panel("library", False), RESTS]),
    ({"chord": "J"}, [lacks(FIRST)]),
    ({"click_control": "DockRail_library"}, [panel("library")]),
    ({"click_control": "MacrosFilter"}, []),
    ({"text": "a"}, []),
    ({"chord": "Escape"}, [panel("library")]),
    ({"chord": "J"}, [lacks(FIRST), panel("library")]),
    ({"chord": "Escape"}, [panel("library", False)]),
    ({"chord": "J"}, [lacks(FIRST)]),
    # A click in a view closes the drawer and chooses the view.
    ({"click_control": "DockRail_library"}, [panel("library")]),
    ({"pointer": "move", "to": "LocalFrame"}, [panel("library")]),
    ({"pointer": "press"}, [panel("library", False)]),
    ({"pointer": "release"}, []),
    ({"chord": "J"}, [lacks(FIRST)]),
    # One drawer at a time: the one that gave way does not come back by itself.
    ({"click_control": "DockRail_history"}, [panel("history"), panel("library", False)]),
    ({"chord": "Escape"}, [panel("history", False), panel("library", False)]),
    ({"chord": "J"}, [lacks(FIRST)]),
    ({"click_control": "LabelsToggle"}, [panel("history", False), panel("library", False)]),
    ({"click_control": "DockRail_library"}, [panel("library")]),
    ({"click_control": "DrawerPin"}, [panel("library")]),
    ({"chord": "J"}, [lacks(FIRST), panel("library")]),
    # A pinned panel stands beside the views again once the drawer of its side is closed.
    ({"click_control": "DockRail_scripts"}, [panel("scripts"), panel("library", False)]),
    ({"chord": "Escape"}, [panel("scripts", False), panel("library")]),
    ({"click_control": "DrawerPin"}, [panel("library")]),
    ({"chord": "Escape"}, [panel("library", False)]),
    # So does one that was not the side's open panel before it was opened as a drawer and pinned there.
    ({"click_control": "DockRail_scripts"}, [panel("scripts")]),
    ({"click_control": "DrawerPin"}, [panel("scripts")]),
    ({"click_control": "DockRail_library"}, [panel("library"), panel("scripts", False)]),
    ({"chord": "Escape"}, [panel("library", False), panel("scripts")]),
]
PREVIEW = [
    ({"command": "operation.preview", "argument": "macro:Three-cycle A"}, [has("Preview #1")]),
    ({"click_control": "DockRail_tuning"}, [panel("tuning")]),
    # The drawer lies over the preview, so it goes first.
    ({"chord": "Escape"}, [panel("tuning", False), has("Preview #1")]),
    ({"chord": "Escape"}, [lacks("Preview #1"), has("There is no preview")]),
]
RUNS = [("frame", {}, FRAME), ("preview", {"M600_SAMPLE": "1", "M600_PUZZLE": "jumble-off"}, PREVIEW)]


def play(godot: str, project: Path, folder: Path, name: str, settings: dict, steps: list) -> list[dict]:
    """The shell's own record of the screen after each step (D02Driver), the start first."""
    out = folder / name
    (out / "data").mkdir(parents=True)
    script = {"format": "magic600-d02-script/1", "name": name, "resolution": "1280x720", "steps": [step for step, _ in steps]}
    (out / "script.json").write_text(json.dumps(script), encoding="utf-8")
    env = {key: value for key, value in os.environ.items() if not key.startswith("M600_")}
    env |= {"M600_CHROME": "1", "M600_D02": "1", "M600_EVENTS_DIR": str(out), "M600_D02_SCRIPT": str(out / "script.json"),
            "APPDATA": str(out / "data"), "LOCALAPPDATA": str(out / "data"), **settings}
    with open(out / "log.txt", "wb") as log:
        subprocess.run([godot, "--headless", "--path", str(project)], env=env, stdout=log, stderr=subprocess.STDOUT, timeout=300)
    screens = out / "d02-screen.jsonl"
    return [json.loads(line) for line in screens.read_text(encoding="utf-8").splitlines()] if screens.is_file() else []


def problems(name: str, steps: list, dumps: list[dict]) -> list[str]:
    if len(dumps) != len(steps) + 1:
        return [f"{name}: the shell wrote {len(dumps)} screens for {len(steps)} steps and the start"]
    found = []
    for at, (_, wanted) in enumerate(steps, 1):
        before, now = dumps[at - 1], dumps[at]
        where, texts = f"{name} {at} ({now['do']}): ", [text for _, text in now["lines"]]
        if "(not" in now["do"]:
            found.append(where + "the step found nothing to act on")
        for want in wanted:
            if want == RESTS:
                found += [where + f"no place of {view} is known" for view in ("global", "local") if not (before["frame"].get(view) and now["frame"].get(view))]
                moved = [view for view in ("global", "local") if before["frame"].get(view) != now["frame"].get(view)]
                found += [where + f"{view} went from {before['frame'].get(view)} to {now['frame'].get(view)}" for view in moved]
            elif want[0] == "panel":
                panel_name, there = want[1]
                if any(group == "panel:" + panel_name for group, _ in now["lines"]) != there:
                    found.append(where + f"the panel {panel_name} is {'not ' if there else ''}on the screen")
            else:
                for word in want[1]:
                    if any(word in text for text in texts) != (want[0] == "has"):
                        found.append(where + f"the screen {'lacks' if want[0] == 'has' else 'has'} {word!r}")
    return found


def check(godot: str | None, build: Path | None) -> list[str]:
    executable, _ = build_shell.prepare_host.locate_without_launch(godot)
    made = build or build_shell.build(godot)
    try:
        with tempfile.TemporaryDirectory(prefix="m600-frame-", ignore_cleanup_errors=True) as folder:
            found = []
            for name, settings, steps in RUNS:
                found += problems(name, steps, play(str(executable.with_name(build_shell.prepare_host.GODOT_CONSOLE)), made / "project", Path(folder), name, settings, steps))
            return found
    finally:
        if build is None:
            shutil.rmtree(made, ignore_errors=True)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--godot", help="the pinned Godot 4.7.2 .NET executable, if not the winget install")
    parser.add_argument("--build", type=Path, help="a build of build_shell.py, in place of a new one")
    args = parser.parse_args(argv)
    try:
        found = check(args.godot, args.build)
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        found = [str(error)]
    for line in found:
        print(line)
    print("M600_FRAME_CHECK_" + (f"FAIL {len(found)}" if found else f"PASS steps={sum(len(steps) for _, _, steps in RUNS)}"))
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
