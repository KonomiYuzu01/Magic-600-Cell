"""The two halves of every Rust test program that the Linux shards cut by its tests' names (tools/ci/run_headless.py).

It builds the cut programs and asks each for its list of tests, so it is no light check: CI runs it in the full tier.
"""
from __future__ import annotations

import importlib.util
import os
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("run_headless", ROOT / "tools/ci/run_headless.py")
rh = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(rh)


def listed(args: list[str]) -> list[str]:
    """The tests that `cargo test` with `args` would run. Cargo runs in rust/, where its settings name the vendored
    crates."""
    env = dict(os.environ, CARGO_NET_OFFLINE="true")
    env.setdefault("CARGO_BUILD_JOBS", "2")
    done = subprocess.run(["cargo", "test", "--locked", "--offline", *args, "--list"], cwd=ROOT / "rust", env=env,
                          stdout=subprocess.PIPE, text=True, encoding="utf-8", check=True)
    return [line.removesuffix(": test") for line in done.stdout.splitlines() if line.endswith(": test")]


class CutProgramTests(unittest.TestCase):
    def test_the_halves_of_a_cut_program_hold_every_test_once(self):
        cuts: dict[tuple[str, ...], list[list[str]]] = {}
        for shard in rh.rust_shards(None):
            for command in shard["commands"]:
                if "--" in command:
                    cuts.setdefault(tuple(command[:command.index("--")]), []).append(command)
        for program, halves in cuts.items():
            with self.subTest(program=" ".join(program)):
                every = listed([*program, "--"])
                parts = [listed(half) for half in halves]
                self.assertTrue(every)
                self.assertTrue(all(parts), "a filter that matches no test cuts nothing")
                self.assertEqual(sorted(name for part in parts for name in part), sorted(every))


if __name__ == "__main__":
    unittest.main()
