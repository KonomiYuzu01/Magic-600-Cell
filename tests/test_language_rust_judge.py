"""Run the Rust tests of K2's judge: `cargo test --locked --offline -p c600-k2-judge` in rust/, in parts.

`tests/test_language_rust.py` runs the crates beside it. On 2 January 2027 this crate alone went over that check's limit
of 3,500 s on the Windows runner with every test passing, since no part there cuts a crate. So it runs here, and
`--part N` runs one of PARTS parts of its test programs: `crate_parts` in tools/ci/run_headless.py takes them from Cargo's
own list, so that a new program runs without being named, and deals them out by their recorded time. CI runs each part as a
check of its own on another runner; without the option the run holds all of them. When the parts grow long, raise PARTS and
the lists in tools/ci/run_headless.py. A missing Rust toolchain fails the check (PHS.63). A pass is headless source and
fixture evidence, not Windows/DirectX, input, long-session or performance evidence.
"""
from __future__ import annotations

import argparse
import sys
import time

from test_language_rust import JUDGE, ROOT, run

# Below the CI runner's limit for this check (LONG_CHECK_SECONDS in tools/ci/run_headless.py).
TIME_LIMIT_SECONDS = 3500
PARTS = 3


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--part", type=int, choices=range(1, PARTS + 1), help="run this part alone")
    part = parser.parse_args().part
    commands = [["-p", JUDGE]]
    if part is not None:
        sys.path.insert(0, str(ROOT / "tools" / "ci"))
        from run_headless import WINDOWS_JUDGE_SECONDS, crate_parts
        parts = crate_parts(JUDGE, PARTS, WINDOWS_JUDGE_SECONDS)
        if parts is None or not all(parts):
            print("FAIL: Cargo does not say which test programs the judge has, so no part of its tests ran")
            return 1
        commands = parts[part - 1]
    end = time.monotonic() + TIME_LIMIT_SECONDS
    return max(run(command, max(1, int(end - time.monotonic()))) for command in commands)


if __name__ == "__main__":
    sys.exit(main())
