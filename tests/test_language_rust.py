"""Run the Rust tests of 600 Cell Script: `cargo test --locked --offline` in rust/ (LP2 plan, section 3).

The workspace uses the standard library and the owner-approved big-integer crates, which are vendored in rust/vendor,
so the run needs no network, and a lockfile that does not match the manifests fails it. The kernel's oracle replay
runs in release in its own check, `tests/test_kernel_oracle.py`, and LP5's KN6 checker crate, `c600-checkers`, runs
in its own check, `tests/test_language_rust_checkers.py`, so that the two land on different Windows shards: on 24
November 2026 the one run of the whole workspace went over its limit, about half of it the checkers' mutation gates.
K2's judge, `c600-k2-judge`, runs in parts of its own since 2 January 2027 (`tests/test_language_rust_judge.py`).

`--part N` runs one of PARTS parts of the other crates (`rust_parts` in tools/ci/run_headless.py deals them out by their
recorded time). CI runs each part as a check of its own; without the option the run holds all of them. On 26 December
2026 that run went over its limit too. When the parts grow long, raise PARTS and the list in tools/ci/run_headless.py.

A missing Rust toolchain fails the check: a test that did not run is no pass (PHS.63). A pass is headless source and
fixture evidence, not Windows/DirectX, input, long-session or performance evidence.
"""
from __future__ import annotations

import argparse
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WORKSPACE = ROOT / "rust"
# Below the CI runner's limit for this check (LONG_CHECK_SECONDS in tools/ci/run_headless.py), so a slow run is
# reported here. The run took 1045 s on the Windows runner on 17 November 2026, 2240 to 2305 s on 20 November 2026
# (one run stopped at the earlier 2300 s limit with every test it reached passing), 1778 s on 23 November 2026 before
# LP5 landed, and over 3500 s with LP5's checkers in it.
TIME_LIMIT_SECONDS = 3500
# This check's packages: the workspace without the checker crate and the judge, which checks of their own run.
CHECKERS = "c600-checkers"
JUDGE = "c600-k2-judge"
APART = frozenset({CHECKERS, JUDGE})
PACKAGES = ["--workspace", *(word for name in sorted(APART) for word in ("--exclude", name))]
PARTS = 3


def version(tool: str) -> str:
    try:
        out = subprocess.run([tool, "--version"], capture_output=True, text=True, timeout=60)
    except (OSError, subprocess.TimeoutExpired) as error:
        return f"{Path(tool).name}: unavailable ({error})"
    return out.stdout.strip() or f"{Path(tool).name}: no version (exit {out.returncode})"


def run(packages: list[str], limit: int = TIME_LIMIT_SECONDS) -> int:
    """`cargo test --locked --offline` over `packages` in rust/, where cargo reads `rust/.cargo/config.toml` (the
    vendored crates); a run over `limit` seconds fails."""
    cargo = shutil.which("cargo")
    if cargo is None:
        print("FAIL: cargo is not on PATH, so the Rust tests did not run")
        return 1
    print(version(cargo))
    print(version(shutil.which("rustc") or "rustc"), flush=True)
    command = [cargo, "test", "--locked", "--offline", "--no-fail-fast", *packages]
    shown = " ".join(["cargo", *command[1:]])
    try:
        code = subprocess.run(command, cwd=WORKSPACE, timeout=limit).returncode
    except subprocess.TimeoutExpired:
        print(f"FAIL: cargo test ran over {limit} s")
        return 1
    if code != 0:
        print(f"FAIL: {shown} exited with {code}")
        return 1
    print(f"PASS: {shown} in rust/")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--part", type=int, choices=range(1, PARTS + 1), help="run this part alone")
    part = parser.parse_args().part
    if part is None:
        return run(PACKAGES)
    sys.path.insert(0, str(ROOT / "tools" / "ci"))
    from run_headless import rust_parts
    parts = rust_parts(PARTS, APART)
    if parts is None or not all(parts):
        print("FAIL: Cargo does not say which crates the Rust workspace has, so no part of its tests ran")
        return 1
    print(f"part {part} of {PARTS}: {' '.join(parts[part - 1])}", flush=True)
    return run([word for name in parts[part - 1] for word in ("-p", name)])


if __name__ == "__main__":
    sys.exit(main())
