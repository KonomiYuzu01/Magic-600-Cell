"""Run the tests of C9's foreign bridge half and the shell's native host library: `cargo test --locked --offline
--workspace` in renderer/bridge (c600-render-ffi, and its member host/, c600-shell-host).

`--part N` runs one of PARTS even parts of the tests, by name: the sorted names are dealt out in turn, so tests that
belong together, which often take as long as each other, go to different parts, and what one group of tests grows by all
parts share. (Until 26 December 2026 a part was a list of test programs, and three times one of them outgrew its time.)
Together the parts are the whole run, which is what the script does without the option. CI runs each part as a check of
its own, on another runner. When all parts grow long, raise PARTS and the lists in tools/ci/run_headless.py.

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
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CRATE = ROOT / "renderer" / "bridge"
# About 500 s of it is the build. One part went over 1100 s on a slow runner on 26 December 2026, with every test passing,
# and one took 1931 s on 2 January 2027, so the limit leaves room for that and half as much again.
TIME_LIMIT_SECONDS = 3500
PARTS = 5


def version(tool: str) -> str:
    try:
        out = subprocess.run([tool, "--version"], capture_output=True, text=True, timeout=60)
    except (OSError, subprocess.TimeoutExpired) as error:
        return f"{Path(tool).name}: unavailable ({error})"
    return out.stdout.strip() or f"{Path(tool).name}: no version (exit {out.returncode})"


def names_of(listing: str) -> list[str]:
    """The tests that the programs listed with `--list --format terse`, each name once: two programs may share one. A
    documentation test has spaces in its name, which rustdoc cuts apart; the first part runs those by themselves."""
    names = {line.removesuffix(": test") for line in listing.splitlines() if line.endswith(": test")}
    return sorted(name for name in names if " " not in name)


def of_part(names: list[str], part: int) -> list[str]:
    return names[part - 1::PARTS]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--part", type=int, choices=range(1, PARTS + 1), help="run this part alone")
    part = parser.parse_args().part
    cargo = shutil.which("cargo")
    if cargo is None:
        print("FAIL: cargo is not on PATH, so the bridge's foreign half was not tested")
        return 1
    print(version(cargo), flush=True)
    # Cargo reads .cargo/config.toml from the directory it runs in, so the run starts in the crate.
    test = [cargo, "test", "--locked", "--offline", "--workspace"]
    what = "cargo test --locked --offline --workspace in renderer/bridge" + (f", part {part} of {PARTS}" if part else "")
    end = time.monotonic() + TIME_LIMIT_SECONDS
    try:
        words: list[str] = []
        if part:
            # The build is the longer half of this call. The names are those of the programs that run next.
            listed = subprocess.run([*test, "--", "--list", "--format", "terse"], cwd=CRATE, stdout=subprocess.PIPE,
                                    encoding="utf-8", timeout=TIME_LIMIT_SECONDS)
            names = names_of(listed.stdout)
            if listed.returncode != 0 or len(names) < PARTS:
                print(f"FAIL: the list of the tests ({what}) exited with {listed.returncode}, {len(names)} names")
                return 1
            mine = of_part(names, part)
            print(f"{len(mine)} of {len(names)} tests", flush=True)
            words = ["--", "--exact", *mine]
        # Every program runs, so that one failure does not hide another.
        code = 0
        for run in [["--doc"], words] if part == 1 else [words]:
            left = max(1, end - time.monotonic())
            code = subprocess.run([*test, "--no-fail-fast", *run], cwd=CRATE, timeout=left).returncode or code
    except subprocess.TimeoutExpired:
        print(f"FAIL: cargo test ran over {TIME_LIMIT_SECONDS} s ({what})")
        return 1
    if code != 0:
        print(f"FAIL: {what} exited with {code}")
        return 1
    print(f"PASS: {what}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
