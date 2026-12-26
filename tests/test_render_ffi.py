"""Run the tests of C9's foreign bridge half and the shell's native host library: `cargo test --locked --offline
--workspace` in renderer/bridge (c600-render-ffi, and its member host/, c600-shell-host).

`--part NAME` runs the long test programs that PARTS names for it, and `--part rest` everything else: the libraries, the
programs, every other test program that `cargo metadata` lists, and the documentation tests. Together the parts are the
whole run, which is what the script does without the option. CI runs each part as a check of its own, on another runner.

The crate holds the C function table of the S-A2 core's ABI and its implementation of c600-render's CoreAbi. It is
not a member of the language workspace (rust/), because CT-RPI-01 keeps every member free of unsafe code and foreign
declarations, so `tests/test_language_rust.py` does not run it. Its tests drive the table through a C shim over the
fake core, check every function's signature against renderer/core/include/sa2_interop.h, and run c600-render's host
scenarios again through the table. The host library's tests drive its C interface over the same shim. The run uses
the vendored crates in rust/vendor (renderer/bridge/.cargo/config.toml), so it needs no network, and a lockfile that
does not match the manifests fails it. A missing Rust toolchain
fails the check: a test that did not run is no pass (PHS.63). A pass is headless source and fixture evidence, not
Windows/DirectX, input, long-session or performance evidence.
"""
from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CRATE = ROOT / "renderer" / "bridge"
TIME_LIMIT_SECONDS = 1100
# The parts with their long test programs, which open and copy whole sessions once per step that can fail.
# The flows are the editor's programs and the host's longest readings, which grow with each part of the window.
PARTS = {
    "independent_audit": ("independent_audit",),
    "lifecycle": ("lifecycle",),
    "writes": ("overlay", "preview_commit"),
    "flows": ("filter_answers", "flow", "k2_fixtures", "mixed_answers", "own_view", "preview_answers", "reads", "record",
              "research", "research_answers", "tool"),
}
REST = "rest"


def version(tool: str) -> str:
    try:
        out = subprocess.run([tool, "--version"], capture_output=True, text=True, timeout=60)
    except (OSError, subprocess.TimeoutExpired) as error:
        return f"{Path(tool).name}: unavailable ({error})"
    return out.stdout.strip() or f"{Path(tool).name}: no version (exit {out.returncode})"


def test_programs(metadata: dict) -> list[str]:
    """The names of the workspace's test programs, each once."""
    targets = (target for package in metadata["packages"] for target in package["targets"])
    return sorted({target["name"] for target in targets if "test" in target["kind"]})


def commands(part: str | None, programs: list[str]) -> list[list[str]]:
    """What `cargo test --workspace` gets for `part`, one list per run; no part is the whole run."""
    if part is None:
        return [[]]
    long = [name for names in PARTS.values() for name in names]
    missing = [name for name in long if name not in programs]
    if missing:
        raise ValueError(f"no test program {', '.join(missing)} in renderer/bridge")
    if part != REST:
        return [[word for name in PARTS[part] for word in ("--test", name)]]
    others = [word for name in programs if name not in long for word in ("--test", name)]
    return [["--lib", "--bins", "--examples", *others], ["--doc"]]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--part", choices=(*PARTS, REST), help="run this part alone")
    part = parser.parse_args().part
    cargo = shutil.which("cargo")
    if cargo is None:
        print("FAIL: cargo is not on PATH, so the bridge's foreign half was not tested")
        return 1
    print(version(cargo), flush=True)
    # Cargo reads .cargo/config.toml from the directory it runs in, so the run starts in the crate.
    listed = subprocess.run([cargo, "metadata", "--locked", "--offline", "--no-deps", "--format-version", "1"], cwd=CRATE,
                            stdout=subprocess.PIPE, timeout=120)
    if listed.returncode != 0:
        print(f"FAIL: cargo metadata in renderer/bridge exited with {listed.returncode}")
        return 1
    what = "cargo test --locked --offline --workspace in renderer/bridge" + (f", part {part}" if part else "")
    end = time.monotonic() + TIME_LIMIT_SECONDS
    failed = False
    # Every run of a part is made, so that one failure does not hide another.
    for words in commands(part, test_programs(json.loads(listed.stdout))):
        command = [cargo, "test", "--locked", "--offline", "--workspace", *words]
        try:
            code = subprocess.run(command, cwd=CRATE, timeout=max(1, end - time.monotonic())).returncode
        except subprocess.TimeoutExpired:
            print(f"FAIL: cargo test ran over {TIME_LIMIT_SECONDS} s ({what})")
            return 1
        if code != 0:
            print(f"FAIL: {what} exited with {code}")
            failed = True
    if failed:
        return 1
    print(f"PASS: {what}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
