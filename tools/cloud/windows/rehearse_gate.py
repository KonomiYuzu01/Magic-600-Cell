"""The D03 sitting's gate parts, rehearsed on a GitHub-hosted runner (.github/workflows/d03-sitting-rehearsal.yml).

  python -B rehearse_gate.py gate <renderer/shell/gate_d02.py arguments>
  python -B rehearse_gate.py pm <tools/perf/d02/presentmon_run.py arguments>

The owner's sitting (tools/perf/d03/sitting.py) runs each gate part through gate_d02.py and then the PresentMon route
(presentmon_run.py run, then presentmon_gate.py), and ADR-D02's R5 reruns through the PresentMon route. This runs the
same tools in-process, unchanged, so that each of their steps runs once on Windows before the sitting, with two
stand-ins for what the runner lacks:

- The runner has no GPU, and its software D3D12 device does not carry the core: the shell exits after about 30 s and
  plays no script (tools/cloud/windows/capture.ps1). Both modes start the shell on the capture lane's chrome lane
  (capture_play.py): launch.main with Godot's OpenGL renderer in place of D3D12, so the shell opens the chrome alone in
  a real window, without the core, and the row's script plays there.
- `pm` also stands in for nvidia-smi, which the runner lacks: the driver query answers one GPU named as a stand-in,
  and the clock log starts nothing and records why. PresentMon is the real pinned 2.6.0.0, which the workflow installs;
  presentmon_run.py's own check is run unwrapped by the workflow.

Nothing here is evidence of anything but that each step started, ran to its end and wrote its records, or why it
stopped: a chrome-lane run has no 4D picture, its frames are a software device's, and a stand-in GPU is no GPU. Exit
codes and output are the wrapped tool's. Runs only on a GitHub-hosted runner.
"""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

import os
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
SHELL = ROOT / "renderer" / "shell"
D02 = ROOT / "tools" / "perf" / "d02"
C9 = ROOT / "tools" / "perf" / "c9"
STAND_IN_SMI = Path("nvidia-smi-rehearsal-stand-in.exe")
STAND_IN_GPU = {"name": "rehearsal stand-in: the runner has no GPU", "driver_version": "0", "pci_bus_id": "-",
                "memory_total_mib": "0"}


def chrome_lane(launch) -> None:
    """launch.main, as gate_d02's launcher calls it, on the chrome lane: capture_play.py's swap of the renderer."""
    real = launch.main

    def main(arguments, popen=None, out_stream=print, **kwargs):
        def start(command, **options):
            command = list(command)
            at = command.index("--rendering-driver")
            command[at + 1:at + 2] = ["opengl3", "--rendering-method", "gl_compatibility"]
            return popen(command, **options)
        return real(arguments, popen=start, out_stream=out_stream, **kwargs)
    launch.main = main


def stand_in_nvidia_smi(gate_conditions) -> None:
    """nvidia-smi's two uses in a PresentMon run: the driver query at the run's start and the clock log."""
    gate_conditions.nvidia_smi = lambda which=None, environ=None: STAND_IN_SMI
    gate_conditions.driver = lambda executable, run=None: {"gpus": [dict(STAND_IN_GPU)]}

    class ClockLog(gate_conditions.ClockLog):
        def start(self):
            self.error = "rehearsal on a runner without nvidia-smi: no clock log was started"
            return False
    gate_conditions.ClockLog = ClockLog


def main(argv: list[str]) -> int:
    if os.environ.get("GITHUB_ACTIONS") != "true" or os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        print("rehearse_gate: only on a GitHub-hosted runner")
        return 2
    if not argv or argv[0] not in ("gate", "pm"):
        print("rehearse_gate: gate <gate_d02.py arguments> | pm <presentmon_run.py arguments>")
        return 2
    for folder in (C9, D02, SHELL):
        sys.path.insert(0, str(folder))
    import launch
    chrome_lane(launch)
    if argv[0] == "gate":
        import gate_d02
        return gate_d02.main(argv[1:])
    import gate_conditions
    stand_in_nvidia_smi(gate_conditions)
    import presentmon_run
    return presentmon_run.main(argv[1:])


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
