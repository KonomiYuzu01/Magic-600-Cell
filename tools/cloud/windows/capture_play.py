"""Play one d02 script for the Windows capture lane (tools/cloud/windows/capture.ps1), in one of two lanes.

  python -B capture_play.py <renderer/shell> <script> <new out folder> <state> core|chrome

`core` is d02_run.py's own launch. `chrome` is the same launch with Godot's OpenGL renderer in place of D3D12: Godot
then has no rendering device, so the shell says the core did not open and opens the chrome alone, in a real window.
A GitHub-hosted runner has no GPU and its software D3D12 device does not carry the core (the shell exits after about
30 s and plays no script), so the chrome lane is how the lane gets pictures of a played script. A chrome-lane picture
shows no 4D picture, and its run is not evidence of anything but that the chrome opened and the script played.

Exit and output are d02_run.py's: 0 on a pass, 1 on a failure, 2 for a usage error.
"""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

from pathlib import Path


def main(argv: list[str]) -> int:
    if len(argv) != 5 or argv[4] not in ("core", "chrome"):
        print("capture_play: <renderer/shell> <script> <out> <state> core|chrome")
        return 2
    sys.path.insert(0, str(Path(argv[0]).resolve()))
    import d02_run
    import launch

    def chrome(arguments, popen, out_stream):
        def start(command, **options):
            command = list(command)
            at = command.index("--rendering-driver")
            command[at + 1:at + 2] = ["opengl3", "--rendering-method", "gl_compatibility"]
            return popen(command, **options)
        return launch.main(arguments, popen=start, out_stream=out_stream)

    script, out, state, lane = argv[1], Path(argv[2]).resolve(), argv[3], argv[4]
    try:
        code, record = d02_run.run(script, out, None, state, launcher=chrome if lane == "chrome" else launch.main)
    except (ValueError, OSError) as error:
        print(f"d02_run: {error}")
        return 2
    print(f"M600_D02_RUN_{'PASS' if code == 0 else 'FAIL'} script={script} lane={lane} steps={record['steps']} "
          f"mismatches={len(record['mismatches'])}")
    # The first mismatch last: capture.ps1 reads the last line as the scene's reason.
    for problem in reversed(record["mismatches"]):
        print("  " + problem)
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
