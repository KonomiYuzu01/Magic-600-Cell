"""Tests for the check selection of tools/ci/run_headless.py."""
from __future__ import annotations

import contextlib
import importlib.util
import io
import json
import os
import random
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools" / "ci"))
import run_headless as rh  # noqa: E402
import transcripts  # noqa: E402


def git(root, *args):
    return subprocess.run(["git", "-c", "core.autocrlf=false", "-c", "user.name=t", "-c", "user.email=t@example.invalid",
                           *args], cwd=root, check=True, capture_output=True, text=True).stdout.strip()


class SelectChecksTests(unittest.TestCase):
    def mode(self, changed, literals=frozenset()):
        return rh.select_checks(changed, set(literals))

    def test_documentation_markdown_runs_the_light_checks(self):
        mode, _, checks = self.mode(["docs/wiki/log.md", "docs/wiki/decisions/x.md",
                                     "docs/development-guide/AGENT_BRIEFING.md", "docs/progress/1.0/plan.md"])
        self.assertEqual(mode, "docs-only")
        self.assertIs(checks, rh.LIGHT_CHECKS)

    def test_no_diff_and_ci_changes_run_every_check(self):
        for changed in (None, [], ["tools/ci/run_headless.py"], ["docs/wiki/log.md", ".github/workflows/x.yml"]):
            with self.subTest(changed=changed):
                mode, _, checks = self.mode(changed)
                self.assertEqual(mode, "full")
                self.assertIs(checks, rh.CHECKS)

    def test_anything_else_runs_every_check_but_heavy_ones_outside_its_area(self):
        light = [c for c in rh.CHECKS if c[0] not in rh.HEAVY_AREAS]
        for changed in (["docs/wiki/data.json"], ["docs/README.md"], ["README.md"], ["AGENTS.md"],
                        ["docs/progress/status.json"], ["docs/wiki"], ["docs/wikix/a.md"], ["renderer/shell/x.cs"]):
            with self.subTest(changed=changed):
                mode, reason, checks = self.mode(changed)
                self.assertEqual(mode, "pr")
                self.assertEqual(checks, light)
                heavy = [check for check in rh.CHECKS if check[0] in rh.HEAVY_AREAS]
                self.assertIn(f"{len(heavy)} heavy check(s)", reason)

    def test_heavy_checks_follow_their_area(self):
        def heavy(changed):
            return {c[0] for c in self.mode(changed)[2] if c[0] in rh.HEAVY_AREAS}
        ffi, core, looklab = "tests/test_render_ffi.py", "renderer/core/check_core.py", "tools/looklab/check.py"
        path_b, build = "tests/test_path_b_import.py", "tests/test_language_package_build.py"
        k2 = "tests/test_k2_fixtures.py"
        rust = {"tests/test_language_rust.py", ffi, path_b, build, k2}
        rust |= {p for p in rh.HEAVY_AREAS if "rust_" in p or "command_route" in p}
        cuts = "tests/test_ci_rust_cuts.py"
        rust.remove(cuts)
        player = "tests/test_stage3_player.py"
        j1 = set(rh.HEAVY_AREAS) - {"tests/test_language_rust.py", "tests/test_language_rust_checkers.py",
                                    "tests/test_language_rust_judge.py", ffi, core, looklab, path_b, build, k2, cuts, player}
        self.assertEqual(heavy(["rust/c600-kernel/src/lib.rs"]), rust)
        self.assertEqual(heavy(["rust/c600-checkers/tests/kn6_s14.rs"]), rust | {cuts})
        self.assertEqual(heavy(["research/jumbling/differential/x.py"]), j1)
        # The importer compiles core.py and session.py in, and the shell's host imports with it.
        self.assertEqual(heavy(["docs/wiki/log.md", "core.py"]), j1 | {ffi, path_b})
        self.assertEqual(heavy(["assets/census.json"]), j1 | {ffi, core, looklab, path_b, k2})
        # The path B driver also follows the 0.4 engine's session modules and the frozen reader.
        self.assertEqual(heavy(["session.py"]), {ffi, path_b})
        self.assertEqual(heavy(["docs/architecture/1.0/language/format-packet/check_vectors.py"]), {path_b})
        self.assertEqual(heavy(["research/jumbling/fixtures/wj-S4.json"]), j1 | {ffi, core, k2})
        self.assertEqual(heavy(["tests/test_jumbling_x1_witness.py"]), {"tests/test_jumbling_x1_witness.py"})
        self.assertEqual(heavy(["docs/progress/1.0/jumbling-midstage.md"]), {"tests/test_jumbling_word_check.py"})
        self.assertEqual(heavy(["rusty/a.rs", "core.pyx"]), set())
        # The renderer's two native halves and LookLab follow their own trees and the inputs they read.
        self.assertEqual(heavy(["renderer/bridge/host/src/lib.rs"]), {ffi, k2, player})
        self.assertEqual(heavy(["tools/stage3/sample_arguments.json"]), {ffi, player})
        self.assertEqual(heavy(["renderer/core/include/sa2_interop.h"]), {ffi, core})
        self.assertEqual(heavy(["renderer/core/src/interop.cpp"]), {core})
        self.assertEqual(heavy(["work/experiments/renderer-wj/ref_x.json"]), {core})
        self.assertEqual(heavy(["work/experiments/renderer-sb/cameras.json"]), {core, looklab})
        self.assertEqual(heavy(["tools/tastelab/page/geometry.js"]), {looklab})
        # The command table is also compiled into crates that renderer/bridge builds.
        self.assertEqual(heavy(["docs/progress/1.0/command-table.json"]), {looklab, k2, ffi, player})
        self.assertEqual(heavy(["renderer/shell/k2_reference/fixtures.py"]), {k2})
        self.assertEqual(heavy(["tools/looklab/data/design/command-labels.json"]), {looklab, k2, ffi})
        self.assertEqual(heavy(["renderer/shell/x.cs", "tools/looklabx/a.py", "renderer/corex/a.cpp"]), set())

    def test_heavy_checks_are_listed_and_not_light(self):
        listed = {check[0] for check in rh.CHECKS}
        light = {check[0] for check in rh.LIGHT_CHECKS}
        for path in rh.HEAVY_AREAS:
            with self.subTest(path=path):
                self.assertIn(path, listed)
                self.assertNotIn(path, light)
        # The slowest checks of the run on main are heavy.
        for path in ("tests/test_jumbling_store_j1.py", "tests/test_jumbling_j1_replay.py",
                     "tests/test_jumbling_x1_witness.py", "tests/test_language_rust.py",
                     "tests/test_language_rust_checkers.py", "tests/test_language_rust_judge.py"):
            self.assertIn(path, rh.HEAVY_AREAS)

    def test_markdown_that_a_full_check_reads_runs_the_pull_request_checks(self):
        for path in ("docs/progress/1.0/jumbling-midstage.md", "docs/progress/1.0/packets/renderer/README.md",
                     "docs/progress/1.0/inventory/notes.md", "docs/progress/1.0/dispositions/d.md"):
            with self.subTest(path=path):
                self.assertEqual(self.mode(["docs/wiki/log.md", path])[0], "pr")

    def test_a_path_named_in_a_full_check_runs_the_pull_request_checks(self):
        self.assertEqual(self.mode(["docs/progress/1.0/new.md"], {"docs/progress/1.0/new.md"})[0], "pr")
        self.assertEqual(self.mode(["docs/progress/1.0/x/y.md"], {"docs/progress/1.0/x"})[0], "pr")
        # A literal that only shares a prefix with the path does not count.
        self.assertEqual(self.mode(["docs/progress/1.0/xy.md"], {"docs/progress/1.0/x"})[0], "docs-only")

    def test_light_checks_are_listed_checks(self):
        self.assertTrue(all(check in rh.CHECKS for check in rh.LIGHT_CHECKS))
        self.assertIn(["tests/test_ci_headless.py"], rh.LIGHT_CHECKS)

    def test_the_frozen_format_packet_is_checked_on_documentation_changes(self):
        # Every pin mismatch is fatal (FP.1), and the packet pins Markdown in the documentation trees.
        packet = json.loads((ROOT / "docs/architecture/1.0/language/format-packet/candidate.json").read_bytes())
        self.assertTrue([item["path"] for item in packet["inputs"] if item["path"].startswith(rh.DOCS_ONLY_TREES)])
        self.assertIn(["docs/architecture/1.0/language/format-packet/check_vectors.py"], rh.LIGHT_CHECKS)
        for check in rh.LANGUAGE_DOCS_CHECKS:
            self.assertTrue((ROOT / check[0]).is_file(), check)

    def test_repository_literals_name_the_audited_readers(self):
        literals = rh.full_check_literals()
        self.assertIn("docs/progress/1.0/jumbling-midstage.md", literals)
        self.assertIn("docs/progress/1.0/packets/renderer", literals)
        self.assertFalse(any(literal.startswith("docs/wiki") for literal in literals), literals)


class ShardTests(unittest.TestCase):
    def test_shards_partition_the_checks_in_list_order(self):
        for count in (1, 2, 5, 7):
            with self.subTest(count=count):
                parts = rh.shards(rh.CHECKS, count)
                self.assertEqual(len(parts), count)
                flat = [check for part in parts for check in part]
                self.assertEqual(sorted(map(" ".join, flat)), sorted(map(" ".join, rh.CHECKS)))
                position = {" ".join(check): n for n, check in enumerate(rh.CHECKS)}
                for part in parts:
                    self.assertEqual([position[" ".join(c)] for c in part],
                                     sorted(position[" ".join(c)] for c in part))
                self.assertEqual(parts, rh.shards(rh.CHECKS, count))

    def test_full_shards_are_balanced(self):
        weight = lambda part: sum(map(rh.seconds_of, part))
        parts = rh.shards(rh.CHECKS, rh.FULL_SHARDS)
        total = sum(weight(part) for part in parts)
        longest = max(rh.SECONDS.values())
        self.assertLessEqual(max(weight(part) for part in parts), max(longest, total / rh.FULL_SHARDS) + longest)
        # The three longest checks land in different shards.
        heavy = sorted(rh.SECONDS, key=rh.SECONDS.get)[-3:]
        homes = {n for n, part in enumerate(parts) for c in part if " ".join(c) in heavy}
        self.assertEqual(len(homes), 3)

    def test_a_long_check_has_its_own_limit(self):
        self.assertEqual(rh.time_limit(["tests/test_core.py"]), rh.TIME_LIMIT_SECONDS)
        listed = {check[0] for check in rh.CHECKS}
        for path, limit in rh.LONG_CHECK_SECONDS.items():
            with self.subTest(path=path):
                self.assertIn(path, listed)
                self.assertGreater(limit, rh.TIME_LIMIT_SECONDS)
                self.assertEqual(rh.time_limit([path]), limit)
                # The check stops itself first, so a slow run is reported by the check, and its measured
                # time is below both limits.
                text = (ROOT / path).read_text(encoding="utf-8")
                own = int(re.search(r"^TIME_LIMIT_SECONDS = (\d+)$", text, re.M).group(1))
                self.assertLess(own, limit)
                for check in rh.CHECKS:
                    if check[0] == path:
                        self.assertGreater(rh.seconds_of(check, 0), 0)
                        self.assertLess(rh.seconds_of(check), own)

    def test_looklab_runs_first_in_its_shard(self):
        # LookLab's check fails if the checkout changes while it runs, so it comes first in the list and so first in
        # its shard, before the cargo checks and the renderer core's build, which write into the checkout.
        looklab = ["tools/looklab/check.py"]
        self.assertEqual(rh.CHECKS[0], looklab)
        for count in (1, 2, rh.FULL_SHARDS, 7):
            with self.subTest(count=count):
                homes = [part for part in rh.shards(rh.CHECKS, count) if looklab in part]
                self.assertEqual([part[0] for part in homes], [looklab])

    def test_more_shards_than_checks_leave_empty_shards(self):
        parts = rh.shards([["tests/a.py"], ["tests/b.py"]], 3)
        self.assertEqual(sum(map(len, parts)), 2)
        self.assertIn([], parts)

    def test_shard_counts_and_parsing(self):
        self.assertEqual(rh.shard_count("full"), rh.FULL_SHARDS)
        self.assertEqual(rh.shard_count("pr"), rh.FULL_SHARDS)
        self.assertEqual(rh.shard_count("docs-only"), 1)
        self.assertEqual(rh.parse_shard("2/5"), (2, 5))
        for text in ("0/5", "6/5", "5", "a/b", "1/0", "-1/2"):
            with self.subTest(text=text), self.assertRaises(Exception):
                rh.parse_shard(text)

    def run_script(self, *args, base=""):
        env = dict(os.environ, RUN_HEADLESS_BASE=base, RUN_HEADLESS_TIER="")
        return subprocess.run([sys.executable, str(ROOT / "tools/ci/run_headless.py"), *args], cwd=ROOT, env=env,
                              capture_output=True, text=True)

    def test_plan_github_without_a_base_is_a_full_plan(self):
        result = self.run_script("--plan-github")
        self.assertEqual(result.returncode, 0, result.stderr)
        comparisons = [c[0][len("tests/test_jumbling_rust_"):-3] for c in rh.CHECKS
                       if c[0].startswith("tests/test_jumbling_rust_")]
        self.assertEqual(len(comparisons), 6)
        expected_rust_shards = json.dumps(rh.rust_shards(None))
        self.assertEqual(result.stdout.splitlines(),
                         ["mode=full", f"count={rh.FULL_SHARDS}",
                          "shards=" + json.dumps(list(range(1, rh.FULL_SHARDS + 1))),
                          "rust=true", "packages=--workspace",
                          "rust_shards=" + expected_rust_shards,
                          "j1=" + json.dumps(comparisons)])
        self.assertIn("Mode: full", result.stderr)
        self.assertNotIn("Deferred", result.stderr)

    def test_a_shard_plan_and_a_mode_mismatch(self):
        result = self.run_script("--plan", "--shard", f"1/{rh.FULL_SHARDS}", "--expect-mode", "full")
        self.assertEqual(result.returncode, 0, result.stderr)
        listed = result.stdout.splitlines()[2:]
        self.assertEqual(listed, [" ".join(c) for c in rh.shards(rh.CHECKS, rh.FULL_SHARDS)[0]])
        mismatch = self.run_script("--plan", "--expect-mode", "docs-only")
        self.assertEqual(mismatch.returncode, 2)
        self.assertIn("the plan chose docs-only mode", mismatch.stderr)


class ChangedFilesTests(unittest.TestCase):
    def test_paths_from_the_merge_base(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            git(root, "init", "-q", "-b", "main")
            (root / "a.md").write_text("a\n", encoding="utf-8")
            git(root, "add", "a.md")
            git(root, "commit", "-q", "-m", "base")
            base = git(root, "rev-parse", "HEAD")
            git(root, "checkout", "-q", "-b", "topic")
            (root / "docs").mkdir()
            (root / "docs" / "b c.md").write_text("b\n", encoding="utf-8")
            git(root, "mv", "a.md", "d.md")
            git(root, "add", "-A")
            git(root, "commit", "-q", "-m", "topic")
            self.assertEqual(sorted(rh.changed_files(base, root)), ["a.md", "d.md", "docs/b c.md"])
            self.assertEqual(rh.changed_files("HEAD", root), None)
            self.assertIsNone(rh.changed_files("no-such-commit", root))
            self.assertIsNone(rh.changed_files("", root))


class FastTierTests(unittest.TestCase):
    """The fast tier (owner, 26 November 2026): pr mode defers the checks recorded over the budget."""

    def plan(self, changed):
        return rh.plan(changed, set())

    def test_pr_mode_defers_the_selected_checks_over_the_budget(self):
        changed = ["rust/c600-kernel/src/lib.rs", "core.py"]
        _, _, selected = rh.select_checks(changed, set())
        mode, reason, checks, deferred = self.plan(changed)
        self.assertEqual(mode, "pr")
        self.assertTrue(deferred)
        self.assertIn(f"{len(deferred)} check(s) over {rh.FAST_BUDGET_SECONDS} s deferred to the full tier", reason)
        # The two parts split the path selection and keep its order.
        self.assertEqual(sorted(checks + deferred), sorted(selected))
        self.assertEqual(checks, [c for c in selected if c not in deferred])
        for check in deferred:
            self.assertGreater(rh.seconds_of(check, 0), rh.FAST_BUDGET_SECONDS)
        for check in checks:
            if check[0] not in rh.PER_CHANGE_CHECKS:
                self.assertLessEqual(rh.seconds_of(check, 0), rh.FAST_BUDGET_SECONDS)
        # The whole-workspace cargo checks and the slowest J1 checks wait for the full tier.
        for path in ("tests/test_language_rust_checkers.py", "tests/test_jumbling_store_j1.py",
                     "tests/test_jumbling_rust_candidate.py"):
            self.assertIn([path], deferred)
        for part in ("1", "2", "3"):
            self.assertIn(["tests/test_language_rust.py", "--part", part], deferred)
            self.assertIn(["tests/test_language_rust_judge.py", "--part", part], deferred)

    def test_packaging_changes_run_the_packaging_suite_in_the_fast_tier(self):
        # LP6-18: the language inventory and the build-record checker run on a packaging or Rust change.
        for changed in (["tools/release/language_package.py"], ["rust/Cargo.lock"], ["rust/c600-migrate/src/lib.rs"]):
            with self.subTest(changed=changed):
                mode, _, checks, deferred = self.plan(changed)
                self.assertEqual(mode, "pr")
                self.assertIn(["tests/test_language_package.py"], checks)
                self.assertNotIn(["tests/test_language_package.py"], deferred)

    def test_deferral_follows_the_recorded_time(self):
        budget = rh.FAST_BUDGET_SECONDS
        with mock.patch.dict(rh.SECONDS, {"tests/test_oracle.py": budget + 1, "tests/test_v02.py": budget}):
            _, _, checks, deferred = self.plan(["renderer/shell/x.cs"])
        self.assertIn(["tests/test_oracle.py"], deferred)
        self.assertNotIn(["tests/test_oracle.py"], checks)
        self.assertIn(["tests/test_v02.py"], checks)
        self.assertNotIn(["tests/test_v02.py"], deferred)
        # A check with no recorded time stays in the fast tier.
        unrecorded = [c for c in rh.select_checks(["renderer/shell/x.cs"], set())[2] if c[0] not in rh.SECONDS]
        self.assertTrue(unrecorded)
        self.assertTrue(all(check in checks for check in unrecorded))

    def test_per_change_checks_stay_however_long_they_take(self):
        listed = {check[0] for check in rh.CHECKS}
        self.assertLessEqual(rh.PER_CHANGE_CHECKS, listed)
        slow = {path: 10 * rh.FAST_BUDGET_SECONDS for path in rh.PER_CHANGE_CHECKS}
        with mock.patch.dict(rh.SECONDS, slow):
            _, _, checks, deferred = self.plan(["session.py", "renderer/bridge/host/src/lib.rs"])
        self.assertEqual([c for c in deferred if c[0] in rh.PER_CHANGE_CHECKS], [])
        self.assertEqual([c for c in rh.CHECKS if c[0] in rh.PER_CHANGE_CHECKS and c not in checks], [])
        for path in ("tests/test_core.py", "tests/test_reference_maps.py", "tests/test_crash.py",
                     "tests/test_engine_lifecycle.py", "tests/test_agent_rules_sync.py", "tests/test_codex_review.py",
                     "tests/test_stop_gate.py", "tests/test_bootstrap.py", "tests/test_wiki_lint.py",
                     "tests/test_workbench.py"):
            self.assertIn(path, rh.PER_CHANGE_CHECKS)

    def test_the_full_and_light_runs_defer_nothing(self):
        for changed in (None, ["tools/ci/run_headless.py", "rust/Cargo.lock"]):
            mode, _, checks, deferred = self.plan(changed)
            self.assertEqual((mode, deferred), ("full", []))
            self.assertIs(checks, rh.CHECKS)
        mode, _, checks, deferred = self.plan(["docs/wiki/log.md"])
        self.assertEqual((mode, deferred), ("docs-only", []))
        self.assertIs(checks, rh.LIGHT_CHECKS)

    def test_a_python_change_runs_the_checks_outside_the_heavy_areas_within_the_budget(self):
        # server.py is outside every heavy area (session.py is in the path B driver's).
        mode, _, checks, deferred = self.plan(["server.py"])
        self.assertEqual(mode, "pr")
        light = [c for c in rh.CHECKS if c[0] not in rh.HEAVY_AREAS]
        self.assertEqual(deferred, [c for c in light if rh.seconds_of(c, 0) > rh.FAST_BUDGET_SECONDS])
        self.assertEqual(checks, [c for c in light if c not in deferred])

    def test_the_measured_times_move_two_checks_across_the_budget(self):
        # The medians of the full runs on main of 27 to 30 November 2026: the source-route replay (LP3, 244 s) is the
        # one check outside the heavy areas that waits for the full tier, and the jumbling command route (88 s) runs in
        # the fast tier when its area changes.
        self.assertEqual(self.plan(["session.py"])[3], [["tests/test_lp3_source_route.py"]])
        _, _, checks, deferred = self.plan(["research/jumbling/differential/x.py"])
        self.assertIn(["tests/test_jumbling_command_route.py"], checks)
        self.assertIn(["tests/test_lp3_source_route.py"], deferred)
        # The renderer core's self-test and the bridge tests fit the budget, LookLab's core check does not (estimates
        # for the core and LookLab until a CI run measures them).
        _, _, checks, deferred = self.plan(["assets/manifest.json"])
        self.assertIn(["renderer/core/check_core.py"], checks)
        for part in ("1", "2", "3", "4", "5"):
            self.assertIn(["tests/test_render_ffi.py", "--part", part], checks)
        self.assertIn(["tools/looklab/check.py"], deferred)


class BridgePartsTests(unittest.TestCase):
    """The bridge's tests run in parts: together they are the whole run. In a pull request each has a shard of its own;
    a full run, which nobody waits for, may put two on one shard, where the second finds the build of the first."""

    def setUp(self):
        spec = importlib.util.spec_from_file_location("render_ffi", rh.ROOT / "tests/test_render_ffi.py")
        self.ffi = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.ffi)

    def test_every_part_is_a_check_with_a_time_and_a_pull_request_gives_it_a_shard(self):
        listed = [check for check in rh.CHECKS if check[0] == "tests/test_render_ffi.py"]
        self.assertEqual(sorted(check[1:] for check in listed),
                         [["--part", str(part)] for part in range(1, self.ffi.PARTS + 1)])
        for check in listed:
            self.assertIn(" ".join(check), rh.SECONDS)
            self.assertLess(1.5 * rh.seconds_of(check), self.ffi.TIME_LIMIT_SECONDS)
            self.assertLess(self.ffi.TIME_LIMIT_SECONDS, rh.LONG_CHECK_SECONDS[check[0]])
        changed = rh.plan(["renderer/bridge/host/src/lib.rs"], set())[2]
        homes = [part for part in rh.shards(changed, rh.FULL_SHARDS) if any(check in part for check in listed)]
        self.assertEqual(len(homes), len(listed))
        whole = [check for part in rh.shards(rh.CHECKS, rh.FULL_SHARDS) for check in part if check in listed]
        self.assertEqual(sorted(whole), sorted(listed))

    def test_the_parts_hold_every_test_once_and_are_even(self):
        names = [f"openings::step_{n:02}" for n in range(37)] + [f"a_{n}" for n in range(50)]
        listing = "".join(f"{name}: test\n" for name in reversed(names)) + "one: benchmark\n\n36 tests, 1 benchmark\n"
        # A name that two programs share is listed twice and stands once: the part that has it runs both.
        # A documentation test is not dealt out: the first part runs them all.
        listed = self.ffi.names_of(listing + "a_1: test\nhost/src/lib.rs - Host (line 3): test\n")
        self.assertEqual(listed, sorted(names))
        parts = [self.ffi.of_part(listed, part) for part in range(1, self.ffi.PARTS + 1)]
        self.assertEqual(sorted(name for part in parts for name in part), sorted(names))
        self.assertLessEqual(max(map(len, parts)) - min(map(len, parts)), 1)
        # Tests that belong together stand beside each other in the list and go to different parts.
        steps = [sum(name.startswith("openings::") for name in part) for part in parts]
        self.assertLessEqual(max(steps) - min(steps), 1)


class LanguagePartsTests(unittest.TestCase):
    """The tests of the Rust workspace run in parts by crate, and the judge's by its programs: together with the checker
    crate's own check, all of it."""

    def setUp(self):
        spec = importlib.util.spec_from_file_location("language_rust", rh.ROOT / "tests/test_language_rust.py")
        self.rust = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.rust)
        self.without = self.rust.APART
        with mock.patch.dict(sys.modules, {"test_language_rust": self.rust}):
            spec = importlib.util.spec_from_file_location("rust_judge", rh.ROOT / "tests/test_language_rust_judge.py")
            self.judge = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(self.judge)

    def test_every_part_is_a_check_with_a_time_and_a_shard_of_its_own(self):
        for path, script in (("tests/test_language_rust.py", self.rust), ("tests/test_language_rust_judge.py", self.judge)):
            listed = [check for check in rh.CHECKS if check[0] == path]
            self.assertEqual([check[1:] for check in listed],
                             [["--part", str(part)] for part in range(1, script.PARTS + 1)])
            for check in listed:
                self.assertIn(" ".join(check), rh.SECONDS)
                # A part that takes twice its recorded time still ends before its limit.
                self.assertLess(2 * rh.seconds_of(check), script.TIME_LIMIT_SECONDS)
                self.assertLess(script.TIME_LIMIT_SECONDS, rh.LONG_CHECK_SECONDS[path])
            homes = [part for part in rh.shards(rh.CHECKS, rh.FULL_SHARDS) if any(check in part for check in listed)]
            self.assertEqual(len(homes), len(listed))

    @unittest.skipUnless(shutil.which("cargo"), "Cargo names the programs")
    def test_the_judges_parts_hold_every_program_once_and_are_even(self):
        package = {package["name"]: package for package in rh.rust_workspace().values()}[self.rust.JUDGE]
        programs = [target["name"] for target in package["targets"] if target["kind"] == ["test"]]
        parts = rh.crate_parts(self.rust.JUDGE, self.judge.PARTS, rh.WINDOWS_JUDGE_SECONDS)
        words = [command for part in parts for command in part]
        for command in words:
            self.assertEqual(command[:2], ["-p", self.rust.JUDGE])
        named = [name for command in words for flag, name in zip(command, command[1:]) if flag == "--test"]
        self.assertEqual(sorted(named), sorted(programs))
        for flag in ("--lib", "--bins", "--doc"):
            self.assertEqual(sum(command.count(flag) for command in words), 1, flag)
        self.assertLessEqual(set(rh.WINDOWS_JUDGE_SECONDS) - {"unit_programs"}, set(programs))
        loads = [sum(rh.WINDOWS_JUDGE_SECONDS.get(name, 0) for command in part for name in command) for part in parts]
        self.assertLess(max(loads), 1.25 * min(loads))
        # A crate that Cargo does not have, and a Cargo that cannot say, are no list.
        self.assertIsNone(rh.crate_parts("gone", 2, {}))
        with mock.patch.object(rh, "rust_workspace", return_value=None):
            self.assertIsNone(rh.crate_parts(self.rust.JUDGE, 2, {}))

    def test_the_times_of_the_linux_parts_change_no_check(self):
        self.assertEqual(rh.select_checks(["tools/ci/linux_rust_timings.json"], set())[0], "pr")
        for path in ("tools/ci/run_headless.py", ".github/workflows/linux-rust.yml"):
            self.assertEqual(rh.select_checks(["tools/ci/linux_rust_timings.json", path], set())[0], "full")

    @unittest.skipUnless(shutil.which("cargo"), "Cargo names the crates")
    def test_the_parts_hold_every_crate_once_and_are_even(self):
        parts = rh.rust_parts(self.rust.PARTS, self.without)
        members = {package["name"] for package in rh.rust_workspace().values()}
        self.assertEqual(sorted(name for part in parts for name in part), sorted(members - self.without))
        self.assertLessEqual(set(rh.WINDOWS_RUST_SECONDS), members)
        loads = [sum(rh.WINDOWS_RUST_SECONDS.get(name, rh.DEFAULT_RUST_CRATE_SECONDS) for name in part) for part in parts]
        # No part cuts a crate, so the longest one may be a part by itself and longer than the others.
        shared = [load for load, part in zip(loads, parts) if len(part) > 1]
        self.assertGreaterEqual(len(shared), self.rust.PARTS - 1)
        self.assertLess(max(shared), 1.25 * min(shared))

    def test_crates_that_need_one_call_stay_together_and_no_crate_is_lost_unseen(self):
        def crate(name, asks=()):
            return {"name": name, "features": {"more": []} if name == "a" else {}, "targets": [],
                    "dependencies": [{"name": other, "rename": None, "path": "x", "target": None, "features": features}
                                     for other, features in asks]}
        crates = {name: crate(name, asks) for name, asks in
                  (("a", ()), ("b", (("a", ["more"]),)), ("c", ()), ("d", ()), ("e", ()))}
        with mock.patch.object(rh, "rust_workspace", return_value=crates):
            parts = rh.rust_parts(2, frozenset({"e"}))
            self.assertEqual(sorted(parts), [["a", "b"], ["c", "d"]])
            # A name that the workspace does not have, and a Cargo that cannot say, are no list.
            self.assertIsNone(rh.rust_parts(2, frozenset({"gone"})))
        with mock.patch.object(rh, "rust_workspace", return_value=None):
            self.assertIsNone(rh.rust_parts(2, self.without))


class RustPackagesTests(unittest.TestCase):
    """The fast tier's cargo test runs the workspace members that hold a changed file."""

    def test_one_crate_changed(self):
        # c600-command's test of the locks reads the kernel's library.
        self.assertEqual(rh.rust_packages(["rust/c600-kernel/src/lib.rs"]),
                         ["c600-command", "c600-jumble", "c600-kernel"])
        # A member whose name starts like another's is told apart, and each package is named once.
        self.assertEqual(rh.rust_packages(["rust/c600-jumble-tool/src/a.rs", "rust/c600-jumble/src/b.rs",
                                           "rust/c600-jumble/tests/c.rs", "server.py"]),
                         ["c600-docs", "c600-jumble", "c600-jumble-tool"])  # c600-docs reads jumble-tool's sources
        self.assertEqual(rh.rust_packages(["rust/c600-ir/README.md"]), ["c600-ir"])

    def test_a_workspace_file_runs_the_whole_workspace(self):
        for path in ("rust/Cargo.toml", "rust/Cargo.lock", "rust/.cargo/config.toml",
                     "rust/vendor/num-bigint/src/lib.rs", "rust/rustfmt.toml", "rust/new-file.rs"):
            with self.subTest(path=path):
                self.assertIsNone(rh.rust_packages(["rust/c600-kernel/src/lib.rs", path]))

    def test_a_change_outside_the_rust_code_runs_no_cargo_test(self):
        for changed in (["server.py"], ["rusty/a.rs", "docs/wiki/log.md"], ["tests/test_language_rust.py"],
                        ["rust/README.md"], ["README.md"]):
            with self.subTest(changed=changed):
                self.assertEqual(rh.rust_packages(changed), [])

    def test_members_are_read_from_the_manifests(self):
        members = rh.rust_workspace()
        self.assertIsNotNone(members)
        self.assertIn("rust/c600-kernel/", members)
        for directory, package in members.items():
            self.assertTrue((ROOT / directory / "Cargo.toml").is_file(), directory)
            self.assertIn(f'name = "{package["name"]}"', (ROOT / directory / "Cargo.toml").read_text(encoding="utf-8"))
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "rust" / "crates" / "alpha").mkdir(parents=True)
            (root / "rust" / "beta").mkdir()
            for crate in ("crates/alpha", "beta"):
                (root / "rust" / crate / "src").mkdir()
                (root / "rust" / crate / "src" / "lib.rs").write_text("", encoding="utf-8")
            (root / "rust" / "Cargo.toml").write_text('[workspace]\nmembers = ["crates/alpha", "beta"]\n',
                                                      encoding="utf-8")
            (root / "rust" / "crates" / "alpha" / "Cargo.toml").write_text('[package]\nname = "alpha-pkg"\n',
                                                                            encoding="utf-8")
            (root / "rust" / "beta" / "Cargo.toml").write_text('[package]\nname = "beta"\n', encoding="utf-8")
            self.assertEqual(rh.rust_packages(["rust/crates/alpha/src/lib.rs"], root), ["alpha-pkg"])
            # An unusual package name or an unreadable manifest runs the whole workspace.
            (root / "rust" / "beta" / "Cargo.toml").write_text('[package]\nname = "beta; true"\n', encoding="utf-8")
            self.assertIsNone(rh.rust_packages(["rust/crates/alpha/src/lib.rs"], root))
            (root / "rust" / "beta" / "Cargo.toml").unlink()
            self.assertIsNone(rh.rust_packages(["rust/crates/alpha/src/lib.rs"], root))

    def test_linux_jobs(self):
        budget = rh.FAST_BUDGET_SECONDS
        everything = [c[0][len("tests/test_jumbling_rust_"):-3] for c in rh.CHECKS
                      if c[0].startswith("tests/test_jumbling_rust_")]
        fast = [name for name in everything if rh.SECONDS.get(f"tests/test_jumbling_rust_{name}.py", 0) <= budget]
        self.assertTrue(fast)
        self.assertLess(len(fast), len(everything))
        full_shards = json.dumps(rh.rust_shards(None))
        self.assertEqual(rh.linux_jobs("full", None, rh.CHECKS),
                         {"rust": "true", "packages": "--workspace", "rust_shards": full_shards,
                          "j1": json.dumps(everything)})
        # c600-jumble's tests read the kernel's sources (no floating point in either), so a change there runs both, and
        # c600-command's test of the locks reads its library.
        for changed, rust, packages, expected_pkgs, j1 in (
                (["rust/c600-kernel/src/lib.rs"], "true", "-p c600-command -p c600-jumble -p c600-kernel",
                 ["c600-command", "c600-jumble", "c600-kernel"], fast),
                (["rust/c600-ir/src/a.rs", "rust/c600-kernel/src/b.rs"], "true",
                 "-p c600-ir -p c600-jumble -p c600-kernel", ["c600-ir", "c600-jumble", "c600-kernel"], fast),
                (["rust/Cargo.lock"], "true", "--workspace", None, fast),
                (["server.py"], "false", "", [], []),
                (["session.py"], "true", "-p c600-migrate", ["c600-migrate"], []),
                (["docs/wiki/log.md"], "false", "", [], [])):
            with self.subTest(changed=changed):
                mode, _, checks, _ = rh.plan(changed, set())
                self.assertEqual(rh.linux_jobs(mode, changed, checks),
                                 {"rust": rust, "packages": packages,
                                  "rust_shards": json.dumps(rh.rust_shards(expected_pkgs)),
                                  "j1": json.dumps(j1)})
        # The full tier runs the exact same Rust shards as the fast tier's whole-workspace run.
        mode, _, checks, _ = rh.plan(["rust/Cargo.lock"], set())
        self.assertEqual(rh.linux_jobs(mode, ["rust/Cargo.lock"], checks)["rust_shards"], full_shards)


class OutsideInputTests(unittest.TestCase):
    """A file outside rust/ that a crate compiles in or reads selects that crate, and a bridge input the bridge's
    tests."""

    TABLE = "docs/progress/1.0/command-table.json"

    @classmethod
    def setUpClass(cls):
        cls.members = rh.rust_workspace()

    def packages(self, *changed):
        return rh.rust_packages(list(changed), members=self.members)

    def bridge(self, *changed):
        return rh.heavy_check_runs("tests/test_render_ffi.py", list(changed))

    def test_the_command_table_selects_the_crates_that_compile_it_in_and_their_dependents(self):
        selected = self.packages(self.TABLE)
        # c600-command and c600-migrate compile it in; c600-session and c600-tools depend on c600-command.
        self.assertLessEqual({"c600-command", "c600-migrate", "c600-session", "c600-tools"}, set(selected))
        self.assertNotIn("c600-kernel", selected)
        jobs = rh.linux_jobs("pr", [self.TABLE], [])
        self.assertEqual(jobs["rust"], "true")
        self.assertEqual(jobs["packages"], " ".join(f"-p {name}" for name in selected))
        self.assertTrue(self.bridge(self.TABLE))

    def test_every_file_compiled_in_from_outside_its_workspace_selects_the_crate(self):
        """Read here with a plain search of its own, so that the selection's parsing is not its own witness."""
        pattern = re.compile(r'^(?!\s*//).*?\binclude(?:_str|_bytes)?!\s*\(\s*"([^"]+)"', re.MULTILINE)
        found = {"rust": set(), "renderer/bridge": set()}
        for workspace, inputs in found.items():
            for source in (ROOT / workspace).rglob("*.rs"):
                if {"vendor", "target"} & set(source.parts):
                    continue
                for name in pattern.findall(source.read_text(encoding="utf-8")):
                    place = Path(os.path.normpath(source.parent / name)).relative_to(ROOT).as_posix()
                    if not place.startswith(workspace + "/"):
                        inputs.add((source.relative_to(ROOT).as_posix(), place))
        self.assertIn(("rust/c600-command/src/table.rs", self.TABLE), found["rust"])
        for source, place in sorted(found["rust"]):
            with self.subTest(source=source, place=place):
                holder = [package["name"] for directory, package in self.members.items()
                          if source.startswith(directory)]
                self.assertLessEqual(set(holder), set(self.packages(place)))
        for source, place in sorted(found["renderer/bridge"]):
            with self.subTest(source=source, place=place):
                self.assertTrue(self.bridge(place))

    def test_files_read_at_run_time_select_the_crate(self):
        for path, crate in (
                ("schemas/customisation-overlay.schema.json", "c600-overlay"),
                ("assets/model.npz", "c600-kernel"),
                ("research/jumbling/fixtures/wj-I_a.json", "c600-jumble"),
                # A literal that names a folder, one that a format! string completes, and a chain of joins.
                ("research/jumbling/restoration/19-height-depth-framework/records/x.json", "c600-archive"),
                ("renderer/acceptance/stages/x.hlsl", "c600-render"),
                ("work/experiments/language-lx/inputs/oracle/O06.json.gz", "c600-kernel")):
            with self.subTest(path=path):
                self.assertIn(crate, self.packages(path))
        self.assertTrue(self.bridge("renderer/shell/k2_reference/scripts/B5.json"))
        self.assertTrue(self.bridge("tools/looklab/data/design/command-labels.json"))

    def test_a_file_that_no_crate_reads_selects_nothing(self):
        for path in ("README.md", "docs/progress/1.0/k2-plan.md", "docs/wiki/log.md", "server.py",
                     "tools/wiki/lint.py"):
            with self.subTest(path=path):
                self.assertEqual(self.packages(path), [])
                self.assertFalse(self.bridge(path))

    def test_the_bridge_follows_only_the_crates_that_it_builds(self):
        linked = rh.linked_crates()
        self.assertIn("rust/c600-command/", linked)
        self.assertNotIn("rust/c600-k2-judge/", linked)
        # c600-migrate compiles core.py in, and the host of renderer/bridge imports 0.4 solves with it.
        self.assertIn("rust/c600-migrate/", linked)
        self.assertIn("c600-migrate", self.packages("core.py"))
        self.assertTrue(self.bridge("core.py"))

    def test_paths_named_in_compiled_in_data_count(self):
        for path in ("docs/architecture/1.0/language/claim-matrix/matrix.json", "research/jumbling/sim/kernel.py",
                     "research/jumbling/restoration/18-tail-completion/results/d1-tail/steps.json"):
            with self.subTest(path=path):
                self.assertLessEqual({"c600-archive", "c600-research"}, set(self.packages(path)))

    def test_what_python_started_by_a_rust_test_imports_counts(self):
        for path in ("renderer/shell/build_product.py", "renderer/shell/build_shell.py",
                     "renderer/acceptance/prepare_host.py"):
            with self.subTest(path=path):
                self.assertIn("c600-overlay", self.packages(path))

    def test_the_snippet_table_holds_every_rust_source_that_starts_python(self):
        starts = re.compile(r'Command::new\(\s*&?\s*"?[\w.]*python')
        found = {source.relative_to(ROOT).as_posix()
                 for tree in ("rust", "renderer/bridge") for source in (ROOT / tree).rglob("*.rs")
                 if not {"vendor", "target"} & set(source.parts) and starts.search(source.read_text(encoding="utf-8"))}
        self.assertEqual(found, set(rh._PYTHON_SNIPPETS))
        for source, scripts in rh._PYTHON_SNIPPETS.items():
            for path in (source, *scripts):
                self.assertTrue((ROOT / path).is_file(), path)

    def test_a_file_that_another_crate_takes_in_selects_that_crate_too(self):
        for path, crates in (("rust/c600-check/tests/support/json.rs", {"c600-check", "c600-run"}),
                             ("rust/c600-session/tests/walk/mod.rs", {"c600-session"})):
            with self.subTest(path=path):
                self.assertLessEqual(crates, set(self.packages(path)))
        self.assertTrue(self.bridge("renderer/bridge/tests/common/mod.rs"))

    def test_each_form_of_a_read(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            _write_workspace(root, {
                "Cargo.toml": '[workspace]\nmembers = ["a", "b"]\n',
                "a/Cargo.toml": '[package]\nname = "a"\n', "b/Cargo.toml": '[package]\nname = "b"\n',
                "a/src/lib.rs": 'fn f() { format!("data/formatted/x-{n}.json"); "data/m/MANIFEST.json"; }\n'
                                'const R: &str = r#"data/raw.json"#;\ninclude!("../../../data/code.rs");\n',
                "a/support/s.rs": 'const B: &str = include_str!("beside.txt");\n',
                "b/src/lib.rs": '#[path = "../../a/support/s.rs"]\nmod s;\n',
            })
            (root / "data").mkdir()
            (root / "data" / "code.rs").write_text("", encoding="utf-8")
            for path in ("data/formatted/x-1.json", "data/m/listed.bin", "data/raw.json", "data/code.rs"):
                with self.subTest(path=path):
                    self.assertEqual(rh.rust_packages([path], root), ["a"])
            self.assertEqual(rh.rust_packages(["rust/a/support/beside.txt"], root), ["a", "b"])

    def test_the_bridge_reaches_a_crate_through_another(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for name, text in {
                    "renderer/bridge/Cargo.toml": '[dependencies]\na = { path = "../../rust/a" }\n',
                    "renderer/bridge/src/lib.rs": "", "rust/a/Cargo.toml": '[dependencies]\nb = { path = "../b" }\n',
                    "rust/a/src/lib.rs": "", "rust/b/Cargo.toml": "",
                    "rust/b/src/lib.rs": 'const P: &str = "data/b.json";\n'}.items():
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text(text, encoding="utf-8")
            self.assertTrue(rh.bridge_reads(["data/b.json"], root))
            self.assertFalse(rh.bridge_reads(["data/other.json"], root))

    def test_what_cannot_be_read_selects_everything_and_says_why(self):
        member = {"rust/a/": {"name": "a", "dependencies": []}}
        good = {"rust/a/Cargo.toml": b"", "rust/a/src/lib.rs": b"", "renderer/bridge/Cargo.toml": b"",
                "renderer/bridge/src/lib.rs": b""}
        for case, files, why in (
                ("not UTF-8", good | {"rust/a/src/lib.rs": b"\xff"}, "cannot be read"),
                ("a source that is taken in and missing", good | {"rust/a/src/lib.rs": b'#[path = "no.rs"] mod no;'},
                 "cannot be read"),
                ("Python that cannot be parsed", good | {"rust/a/src/lib.rs": b'const P: &str = "tools/x.py";',
                                                         "tools/x.py": b"def (\n"}, "not Python"),
                ("no tree", {}, "is missing"),
                ("a reader outside every member", good | {"rust/stray/x.rs": b'const P: &str = "data/a.json";'},
                 "in no member")):
            with self.subTest(case=case), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                for name, data in files.items():
                    (root / name).parent.mkdir(parents=True, exist_ok=True)
                    (root / name).write_bytes(data)
                with contextlib.redirect_stderr(io.StringIO()) as said:
                    self.assertIsNone(rh.rust_packages(["data/a.json"], root, member))
                self.assertEqual(len(said.getvalue().splitlines()), 1)
                self.assertIn(why, said.getvalue())
        for case, manifest in (("an unreadable manifest", b"\xff"), ("a manifest that is not TOML", b"[x"),
                               ("a missing manifest", None)):
            with self.subTest(case=case), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                for name, data in (good | {"rust/a/src/lib.rs": b'const P: &str = "data/a.json";'}).items():
                    (root / name).parent.mkdir(parents=True, exist_ok=True)
                    (root / name).write_bytes(data)
                (root / "renderer/bridge/Cargo.toml").write_bytes(b'[dependencies]\nz = { path = "../../rust/z" }\n')
                if manifest is not None:
                    (root / "rust/z").mkdir()
                    (root / "rust/z/Cargo.toml").write_bytes(manifest)
                with contextlib.redirect_stderr(io.StringIO()) as said:
                    self.assertTrue(rh.bridge_reads(["data/a.json"], root))
                    # Cargo cannot list such a workspace either.
                    self.assertIsNone(rh.rust_packages(["data/a.json"], root))
                self.assertEqual(len(said.getvalue().splitlines()), 2)
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for name, data in good.items():
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_bytes(data)
            listing = os.scandir

            def scandir(path="."):
                if Path(path).name == "src":
                    raise PermissionError(13, "no access", str(path))
                return listing(path)

            with (mock.patch.object(os, "scandir", scandir),
                  contextlib.redirect_stderr(io.StringIO()) as said):
                self.assertIsNone(rh.rust_packages(["data/a.json"], root, member))
            self.assertEqual(len(said.getvalue().splitlines()), 1)

    def test_the_folder_of_one_segment_that_counts_whole_is_there(self):
        for folder in rh._WHOLE_FOLDERS:
            self.assertTrue((ROOT / folder).is_dir(), folder)

    def test_the_reads_of_a_workspace(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            _write_workspace(root, {
                "Cargo.toml": '[workspace]\nmembers = ["low", "high", "user", "other"]\n',
                "low/Cargo.toml": '[package]\nname = "low"\n',
                "high/Cargo.toml": '[package]\nname = "high"\n[dependencies]\nlow = { path = "../low" }\n',
                "user/Cargo.toml": '[package]\nname = "user"\n[dev-dependencies]\nhigh = { path = "../high" }\n',
                "other/Cargo.toml": '[package]\nname = "other"\n',
                "low/src/lib.rs": 'pub const A: &str = include_str!("../../../data/a.json");\n'
                                  '// include_str!("../../../data/comment.json") and "data/comment.json"\n',
                "low/tests/t.rs": '#[path = "../../other/tests/support.rs"]\nmod support;\n',
                "high/src/lib.rs": "", "user/src/lib.rs": "", "other/src/lib.rs": "",
                "other/tests/support.rs": 'fn read() { root().join("data").join("b.json"); }\n',
            })
            # Compiled in by low's library: its dependents too, and one step of development dependency. The file need
            # not be there: a renamed or deleted one is noticed by its old name.
            self.assertEqual(rh.rust_packages(["data/a.json"], root), ["high", "low", "user"])
            # Read by tests only, one of them another crate's file taken in with #[path]: no dependents.
            self.assertEqual(rh.rust_packages(["data/b.json"], root), ["low", "other"])
            self.assertEqual(rh.rust_packages(["data/comment.json", "data/new-name.json"], root), [])

    def test_a_renamed_file_that_is_compiled_in_is_noticed(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "docs" / "progress" / "1.0").mkdir(parents=True)
            (root / self.TABLE).write_text("{}\n", encoding="utf-8")
            git(root, "init", "-q", "-b", "main")
            git(root, "add", "-A")
            git(root, "commit", "-qm", "base")
            base = git(root, "rev-parse", "HEAD")
            git(root, "mv", self.TABLE, "docs/progress/1.0/renamed.json")
            git(root, "commit", "-qm", "rename")
            changed = rh.changed_files(base, root)
        self.assertIn(self.TABLE, changed)
        self.assertIn("c600-command", self.packages(*changed))


class DispatchTierTests(unittest.TestCase):
    """A manual run's tier input: full (the default) runs every check, fast diffs the branch against main."""

    def test_the_base_for_each_tier(self):
        self.assertEqual(rh.plan_base("full", "abc"), "")
        self.assertEqual(rh.plan_base("full", ""), "")
        self.assertEqual(rh.plan_base("fast", ""), rh.DISPATCH_BASE)
        self.assertEqual(rh.plan_base("fast", "abc"), "abc")
        self.assertEqual(rh.plan_base("", "abc"), "abc")  # a pull request
        self.assertEqual(rh.plan_base("", ""), "")  # a push to main or the nightly run

    def main(self, *argv, changed=("session.py",), tier=""):
        bases = []

        def changed_files(base):
            bases.append(base)
            return list(changed) if base else None

        out, err = io.StringIO(), io.StringIO()
        with mock.patch.object(rh, "changed_files", changed_files), \
                mock.patch.dict(os.environ, {"RUN_HEADLESS_BASE": "", "RUN_HEADLESS_TIER": tier}), \
                mock.patch.object(sys, "argv", ["run_headless.py", *argv]), \
                contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = rh.main()
        outputs = dict(line.split("=", 1) for line in out.getvalue().splitlines() if "=" in line)
        return code, bases, outputs, err.getvalue()

    def test_the_tier_chooses_the_mode(self):
        self.assertEqual(self.main("--plan-github", "--base", "abc")[2]["mode"], "pr")
        code, bases, outputs, _ = self.main("--plan-github", "--base", "abc", "--tier", "full")
        self.assertEqual((code, bases, outputs["mode"], outputs["packages"]), (0, [""], "full", "--workspace"))
        code, bases, outputs, _ = self.main("--plan-github", "--tier", "fast")
        self.assertEqual((code, bases, outputs["mode"]), (0, [rh.DISPATCH_BASE], "pr"))
        self.assertEqual(self.main("--plan-github")[2]["mode"], "full")

    def test_the_tier_comes_from_the_environment_and_is_checked(self):
        # The workflows pass the manual run's input as RUN_HEADLESS_TIER.
        self.assertEqual(self.main("--plan-github", "--base", "abc", tier="full")[2]["mode"], "full")
        self.assertEqual(self.main("--plan-github", tier="fast")[1], [rh.DISPATCH_BASE])
        for argv, tier in ((["--tier", "slow"], ""), ([], "Full")):
            with self.subTest(argv=argv, tier=tier), self.assertRaises(SystemExit) as raised:
                self.main("--plan-github", *argv, tier=tier)
            self.assertEqual(raised.exception.code, 2)

    def test_the_plan_prints_the_deferred_checks(self):
        code, _, _, err = self.main("--plan-github", "--base", "abc", changed=["rust/c600-kernel/src/lib.rs"])
        self.assertEqual(code, 0)
        self.assertIn("Deferred to the full tier: ", err)
        first = "tests/test_language_rust.py --part 1"
        self.assertIn(f"{first} ({rh.SECONDS[first]} s)", err)


class LookLabCheckEnvironment(unittest.TestCase):
    """tools/looklab/check.py keeps a Godot run's own folders inside the run's temporary folder, and watches the
    user's Godot folders, on Linux as on Windows. This tests the script's environment only: no Godot runs here."""

    XDG = ("XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME")

    def setUp(self):
        spec = importlib.util.spec_from_file_location("looklab_check", ROOT / "tools/looklab/check.py")
        self.check = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.check)

    def test_child_env_keeps_godots_folders_inside_the_temporary_folder(self):
        with tempfile.TemporaryDirectory() as folder:
            temporary = Path(folder)
            env = self.check.child_env(temporary)
            # As before, on every platform: the folders Godot and .NET read on Windows.
            for key in ("APPDATA", "LOCALAPPDATA", "TEMP", "TMP", "DOTNET_CLI_HOME", "NUGET_PACKAGES"):
                self.assertTrue(Path(env[key]).is_dir() and self.check.inside(env[key], temporary), key)
            self.assertEqual(env["LOOKLAB_TEMP_ROOT"], str(temporary))
            if os.name == "nt":
                # Nothing changes on Windows, where Godot reads AppData: the run's environment gains no key.
                parent = self.check.scoped_env()
                for key in self.XDG:
                    self.assertEqual(env.get(key), parent.get(key), key)
            else:
                # Off Windows Godot takes its user, config and cache folders from the XDG base directories.
                for key in self.XDG:
                    self.assertTrue(Path(env[key]).is_dir() and self.check.inside(env[key], temporary), key)
                self.assertEqual(len({env[key] for key in self.XDG}), 3)

    def test_the_guard_refuses_a_folder_outside_the_temporary_folder_on_every_platform(self):
        with tempfile.TemporaryDirectory() as folder:
            temporary = Path(folder)
            guard = self.check.DirectoryGuard(temporary)
            guard.line("LOOKLAB_DIR user " + json.dumps(str(temporary / "xdg_data_home" / "godot" / "app_userdata" / "x")))
            with self.assertRaises(self.check.CheckFailure):
                guard.line("LOOKLAB_DIR config " + json.dumps(str(temporary.parent / "outside-the-run")))
            with self.assertRaises(self.check.CheckFailure):
                self.check.DirectoryGuard(temporary).finish()

    def test_the_users_own_godot_folders_are_watched_off_windows_too(self):
        locations = self.check.real_godot_locations
        # The AppData folders, wherever the parent environment names them: unchanged.
        both = locations({"APPDATA": "a", "LOCALAPPDATA": "b"})
        self.assertEqual(both[:2], [Path("a") / "Godot", Path("b") / "Godot"])
        if os.name == "nt":
            self.assertEqual(len(both), 2)
            self.assertEqual(locations({"HOME": "home", "XDG_DATA_HOME": "d"}), [])
        else:
            home = {"HOME": "/home/sample"}
            self.assertEqual(locations(home), [Path("/home/sample/.local/share/godot"), Path("/home/sample/.config/godot"),
                                               Path("/home/sample/.cache/godot")])
            named = {**home, "XDG_DATA_HOME": "/d", "XDG_CONFIG_HOME": "/c", "XDG_CACHE_HOME": "/k"}
            self.assertEqual(locations(named), [Path("/d/godot"), Path("/c/godot"), Path("/k/godot")])
            self.assertEqual(locations({}), [])

    def test_a_run_that_writes_the_users_godot_folder_fails_off_windows_too(self):
        with tempfile.TemporaryDirectory() as folder:
            real = Path(folder) / "godot"
            real.mkdir()
            before = [self.check.listing(real)]
            self.check.verify_real_data([real], before, "LookLabCheck-x")
            (real / "app_userdata" / "LookLabCheck-x").mkdir(parents=True)
            with self.assertRaises(self.check.CheckFailure):
                self.check.verify_real_data([real], before, "LookLabCheck-x")


class LookLabJobTests(unittest.TestCase):
    """The Windows workflow's looklab job: LookLab's headless Godot lane on the pinned Godot, in the full tier."""

    def test_the_job_downloads_the_godot_that_the_lockfile_pins(self):
        tools = json.loads((ROOT / "tools/toolchain.lock.json").read_bytes())["tools"]
        godot = next(tool for tool in tools if tool["id"] == "godot")
        version = godot["version"]
        workflow = (ROOT / ".github/workflows/windows-headless.yml").read_text(encoding="utf-8")
        self.assertIn(f"/releases/download/{version}-stable/Godot_v{version}-stable_mono_win64.zip", workflow)
        # The job reads the digest from the lockfile when it runs, so the two cannot drift apart.
        self.assertIn('json.loads(pathlib.Path("tools/toolchain.lock.json").read_bytes())', workflow)
        self.assertNotIn(godot["installer_sha256"], workflow)
        # LookLab's lane runs exactly that build, headless, in the full tier only.
        check = (ROOT / "tools/looklab/check.py").read_text(encoding="utf-8")
        self.assertIn(f'GODOT_EXE = "Godot_v{version}-stable_mono_win64_console.exe"', check)
        self.assertIn("run: python tools/looklab/check.py --godot\n", workflow)
        self.assertIn("if: needs.plan.outputs.mode == 'full'\n", workflow)

    def test_the_godot_lane_gates(self):
        # The lane's failure fails the looklab job, and so the headless job: nothing turns it into a warning.
        workflow = (ROOT / ".github/workflows/windows-headless.yml").read_text(encoding="utf-8")
        job = workflow[workflow.index("\n  looklab:\n"):workflow.index("\n  headless:\n")]
        self.assertNotIn("continue-on-error", job)
        self.assertNotIn("::warning", job)
        self.assertNotIn("steps.lane.outcome", job)
        self.assertIn("needs: [plan, shard, looklab]", workflow)
        self.assertIn('test "$LOOKLAB" = success || test "$LOOKLAB" = skipped', workflow)


class TranscriptTests(unittest.TestCase):
    """tools/ci/transcripts.py: what the cross-platform job keeps and how it compares two systems' folders."""

    def main(self, argv):
        with contextlib.redirect_stdout(io.StringIO()):
            return transcripts.main(argv)

    def write(self, folder, name, data):
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)

    def test_keep_copies_the_work_folder_only_when_asked(self):
        with tempfile.TemporaryDirectory() as temporary:
            work, kept = Path(temporary) / "work", Path(temporary) / "kept"
            self.write(work, "a.trace.json", b"{}\n")
            self.write(work, "sub/receipts.json", b"[]\n")
            saved = os.environ.pop(transcripts.ENVIRONMENT, None)
            try:
                transcripts.keep("check", work)
                self.assertFalse(kept.exists())
                os.environ[transcripts.ENVIRONMENT] = str(kept)
                transcripts.keep("check", work)
            finally:
                os.environ.pop(transcripts.ENVIRONMENT, None)
                if saved is not None:
                    os.environ[transcripts.ENVIRONMENT] = saved
            self.assertEqual(sorted(transcripts.files(kept)), ["check/a.trace.json", "check/sub/receipts.json"])
            self.assertEqual((kept / "check" / "sub" / "receipts.json").read_bytes(), b"[]\n")

    def test_compare_passes_only_identical_folders(self):
        with tempfile.TemporaryDirectory() as temporary:
            a, b = Path(temporary) / "a", Path(temporary) / "b"
            for folder in (a, b):
                self.write(folder, "x.jsonl", b"> {}\n< {}\n")
            self.assertEqual(transcripts.compare(a, b), ([], 1, 10))
            self.assertEqual(self.main(["compare", str(a), str(b)]), 0)
            self.write(b, "x.jsonl", b"> {}\n< {1}\n")
            self.write(b, "y.jsonl", b"")
            self.write(a, "y.jsonl", b"z")
            self.write(a, "z.jsonl", b"z")
            problems, count, _ = transcripts.compare(a, b)
            self.assertEqual(count, 2)
            self.assertEqual(problems[0], "only in a: z.jsonl")
            self.assertIn("x.jsonl: 10 bytes against 11; line 2: '< {}' against '< {1}'", problems)
            self.assertIn("y.jsonl: empty on b", problems)
            self.assertEqual(self.main(["compare", str(a), str(b)]), 1)
            self.assertEqual(transcripts.compare(Path(temporary) / "c", Path(temporary) / "d")[0],
                             ["no transcript on either system"])
            self.assertEqual(self.main(["compare", str(a)]), 2)
            self.assertEqual(self.main(["compare", str(a), str(Path(temporary) / "missing")]), 2)


def _discover_workspace_targets(root: Path) -> dict[str, set[str]]:
    """Every crate's test targets, read from the folders and manifests under rust/ and not through Cargo, so that a crate
    or a target which the planner loses is missed here. A target behind a feature counts too: only a run of the whole
    crate covers it."""
    by_pkg: dict[str, set[str]] = {}
    for file in sorted((root / "rust").rglob("Cargo.toml")):
        crate_dir = file.parent
        if crate_dir == root / "rust" or {"vendor", "target"} & set(file.relative_to(root / "rust").parts):
            continue
        manifest = tomllib.loads(file.read_text(encoding="utf-8"))
        targets: set[str] = set()
        if "lib" in manifest or (crate_dir / "src" / "lib.rs").is_file():
            targets |= {"lib", "doc"} if manifest.get("lib", {}).get("doctest", True) else {"lib"}
        programs = [*(crate_dir / "src" / "bin").glob("*.rs"), *(crate_dir / "src" / "bin").glob("*/main.rs")]
        if manifest.get("bin") or programs or (crate_dir / "src" / "main.rs").is_file():
            targets.add("bins")
        explicit = manifest.get("test", [])
        targets |= {f"test:{entry['name']}" for entry in explicit}
        paths = {entry.get("path") for entry in explicit}
        targets |= {f"test:{p.stem}" for p in (crate_dir / "tests").glob("*.rs") if f"tests/{p.name}" not in paths}
        targets |= {f"test:{p.parent.name}" for p in (crate_dir / "tests").glob("*/main.rs")
                    if f"tests/{p.parent.name}/main.rs" not in paths}
        for kind, folder in (("example", "examples"), ("bench", "benches")):
            targets |= {f"{kind}:{p.stem}" for p in (crate_dir / folder).glob("*.rs")}
        by_pkg[manifest["package"]["name"]] = targets
    return by_pkg


def _write_workspace(root: Path, files: dict[str, str]) -> None:
    for name, content in files.items():
        file = root / "rust" / name
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(content, encoding="utf-8")


class LinuxRustShardTests(unittest.TestCase):
    """Completeness, non-duplication, resilience and workflow gating for Linux Rust shards."""

    def assert_exact_partition(
        self,
        shards: list[dict],
        expected_pkgs: list[str],
        root: Path = ROOT,
        discovered: dict[str, set[str]] | None = None,
    ):
        if discovered is None:
            discovered = _discover_workspace_targets(root)
        expected = {(pkg, target) for pkg in expected_pkgs for target in discovered[pkg]}
        seen: list[tuple[str, str]] = []
        cuts: dict[tuple[str, str], list[list[str]]] = {}
        names: list[str] = []
        for shard in shards:
            self.assertTrue(shard["name"], shard)
            names.append(shard["name"])
            self.assertTrue(shard["commands"], shard)
            shard_pkgs: set[str] = set()
            is_split_shard = False
            for cmd in shard["commands"]:
                if "--" in cmd:
                    sep = cmd.index("--")
                    cargo_args, harness_args = cmd[:sep], cmd[sep + 1:]
                else:
                    cargo_args, harness_args = cmd, []
                pkgs: list[str] = []
                tests: list[str] = []
                has_lib = has_bins = has_doc = has_workspace = False
                i = 0
                while i < len(cargo_args):
                    tok = cargo_args[i]
                    if tok == "-p":
                        pkgs.append(cargo_args[i + 1])
                        i += 2
                    elif tok == "--test":
                        tests.append(cargo_args[i + 1])
                        i += 2
                    elif tok == "--lib":
                        has_lib = True
                        i += 1
                    elif tok == "--bins":
                        has_bins = True
                        i += 1
                    elif tok == "--doc":
                        has_doc = True
                        i += 1
                    elif tok == "--workspace":
                        has_workspace = True
                        i += 1
                    else:
                        self.fail(f"unexpected cargo argument {tok!r} in {cmd}")
                # Cargo forbids mixing --doc with other target selectors.
                if has_doc:
                    self.assertFalse(has_lib or has_bins or tests, cmd)
                if has_workspace:
                    for pkg, targets in discovered.items():
                        shard_pkgs.add(pkg)
                        for target in targets:
                            seen.append((pkg, target))
                    continue
                self.assertTrue(pkgs, cmd)
                shard_pkgs.update(pkgs)
                if not (has_lib or has_bins or has_doc or tests):
                    self.assertFalse(harness_args, cmd)
                    for pkg in pkgs:
                        for target in discovered[pkg]:
                            seen.append((pkg, target))
                else:
                    is_split_shard = True
                    self.assertEqual(len(pkgs), 1, cmd)
                    pkg = pkgs[0]
                    if harness_args:
                        self.assertEqual(len(tests), 1, cmd)
                        self.assertFalse(has_lib or has_bins or has_doc, cmd)
                        cuts.setdefault((pkg, f"test:{tests[0]}"), []).append(harness_args)
                    else:
                        if has_lib:
                            seen.append((pkg, "lib"))
                        if has_bins:
                            seen.append((pkg, "bins"))
                        if has_doc:
                            seen.append((pkg, "doc"))
                        for t in tests:
                            seen.append((pkg, f"test:{t}"))
            if is_split_shard:
                self.assertEqual(len(shard_pkgs), 1, shard)
        self.assertEqual(len(names), len(set(names)), f"duplicate shard names: {names}")
        # Every cut program must appear as an exact filter / --skip complement pair.
        for key, halves in cuts.items():
            self.assertEqual(len(halves), 2, f"{key}: expected 2 complementary halves, got {halves}")
            pos = [h for h in halves if "--skip" not in h]
            neg = [h for h in halves if "--skip" in h]
            self.assertEqual((len(pos), len(neg)), (1, 1), f"{key}: {halves}")
            filters = pos[0]
            self.assertTrue(filters)
            self.assertEqual(neg[0], [arg for f in filters for arg in ("--skip", f)])
            seen.append(key)
        # No target may run twice, and the union must be exact.
        self.assertEqual(len(seen), len(set(seen)), f"duplicate targets: {len(seen)} vs {len(set(seen))}")
        self.assertEqual(set(seen), expected)

    def test_whole_workspace_single_crates_and_random_selections_partition_exactly(self):
        discovered = _discover_workspace_targets(ROOT)
        members = rh.rust_workspace()
        self.assertEqual({package["name"] for package in members.values()}, set(discovered))
        all_pkgs = sorted(discovered)
        rng = random.Random(20261225)
        samples = [sorted(rng.sample(all_pkgs, rng.randint(1, min(20, len(all_pkgs))))) for _ in range(10)]
        recorded = rh.load_linux_rust_timings()
        # The recorded times decide the balance alone: without them the same tests run.
        for timings in (recorded, {}):
            for chosen in (None, *([pkg] for pkg in all_pkgs), *samples):
                for budget in (rh.RUST_SHARD_BUDGET_SECONDS, 12.0):
                    with self.subTest(chosen=chosen, budget=budget, recorded=bool(timings)):
                        parts = rh.rust_shards(chosen, timings=timings, budget=budget, members=members)
                        self.assert_exact_partition(parts, chosen or all_pkgs, discovered=discovered)

    def test_a_long_crate_is_cut_by_its_targets_and_a_long_program_by_its_tests(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            _write_workspace(root, {
                "Cargo.toml": '[workspace]\nmembers = ["long", "short", "tiny"]\n',
                "long/Cargo.toml": '[package]\nname = "long"\n',
                "long/src/lib.rs": "", "long/src/main.rs": "", "long/tests/slow.rs": "", "long/tests/quick.rs": "",
                "short/Cargo.toml": '[package]\nname = "short"\n', "short/src/lib.rs": "",
                "tiny/Cargo.toml": '[package]\nname = "tiny"\n', "tiny/src/lib.rs": "",
            })
            timings = {
                "crates": {"long": 900.0, "short": 300.0, "tiny": 5.0},
                "programs": {"long": {"unit": 30.0, "doc": 10.0, "test:slow": 800.0, "test:quick": 60.0}},
                "splits": {"long": {"slow": {"filters": ["alpha", "beta::"], "match_fraction": 0.5}}},
            }
            parts = rh.rust_shards(None, root=root, timings=timings)
            self.assert_exact_partition(parts, ["long", "short", "tiny"], root=root)
            self.assertLessEqual(max(part["seconds"] for part in parts), rh.RUST_SHARD_BUDGET_SECONDS + 100)
            cut = ["-p", "long", "--test", "slow", "--"]
            commands = [command for part in parts for command in part["commands"]]
            self.assertIn([*cut, "alpha", "beta::"], commands)
            self.assertIn([*cut, "--skip", "alpha", "--skip", "beta::"], commands)
            # One or two small crates get one runner.
            self.assertEqual(len(rh.rust_shards(["short", "tiny"], root=root, timings=timings)), 1)
            # A filter that the test program would read as an option, or that no test's name can hold, cuts nothing.
            for bad in ("--exact", "-q", "a-b", "", "a b", "a;b", 3, None):
                timings["splits"]["long"]["slow"]["filters"] = ["alpha", bad]
                with self.subTest(filter=bad):
                    parts = rh.rust_shards(None, root=root, timings=timings)
                    self.assert_exact_partition(parts, ["long", "short", "tiny"], root=root)
                    self.assertFalse([c for part in parts for c in part["commands"] if "--" in c])
            timings["splits"]["long"]["slow"]["filters"] = ["alpha"]
            for bad in (0, 1, -1, 10 ** 400, float("nan"), "0.5", None, [0.5]):
                timings["splits"]["long"]["slow"]["match_fraction"] = bad
                with self.subTest(fraction=str(bad)[:20]):
                    parts = rh.rust_shards(None, root=root, timings=timings)
                    self.assert_exact_partition(parts, ["long", "short", "tiny"], root=root)
                    self.assertFalse([c for part in parts for c in part["commands"] if "--" in c])

    def test_a_crate_that_only_cargo_can_select_stays_whole(self):
        lib = {"big/src/lib.rs": "", "big/tests/a.rs": "", "big/tests/b.rs": ""}
        package = '[package]\nname = "big"\n'
        gate = '[features]\ndefault = ["on"]\non = []\noff = []\n'
        cases = {
            "a test behind a default feature":
                {"big/Cargo.toml": f'{package}{gate}[[test]]\nname = "a"\nrequired-features = ["on"]\n'},
            "a test behind another feature":
                {"big/Cargo.toml": f'{package}{gate}[[test]]\nname = "a"\nrequired-features = ["off"]\n'},
            "a program behind a feature":
                {"big/Cargo.toml": f'{package}{gate}[[bin]]\nname = "p"\npath = "src/p.rs"\n'
                                   'required-features = ["on"]\n', "big/src/p.rs": "fn main() {}"},
            "an example": {"big/Cargo.toml": package, "big/examples/shown.rs": "fn main() {}"},
            "a benchmark": {"big/Cargo.toml": package, "big/benches/speed.rs": "fn main() {}"},
            "a library without tests": {"big/Cargo.toml": f"{package}[lib]\ntest = false\n"},
            "a program without tests": {"big/Cargo.toml": f'{package}[[bin]]\nname = "p"\npath = "src/p.rs"\n'
                                                          "test = false\n", "big/src/p.rs": "fn main() {}"},
        }
        timings = {"crates": {"big": 5000.0}, "programs": {"big": {"test:a": 2000.0, "test:b": 2000.0}}}
        for name, files in cases.items():
            with self.subTest(case=name), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                _write_workspace(root, {"Cargo.toml": '[workspace]\nmembers = ["big"]\n', **lib, **files})
                self.assertIsNotNone(rh.rust_workspace(root))
                commands = [c for part in rh.rust_shards(None, root=root, timings=timings) for c in part["commands"]]
                self.assertEqual(commands, [["-p", "big"]])

    def test_a_crate_stays_in_one_call_with_those_that_turn_on_more_of_its_features(self):
        asked = '[package]\nname = "asked"\n[features]\ndefault = ["on"]\non = []\nmore = []\n'
        path = 'asked = { path = "../asked"'
        cases = {
            "nothing": (f"[dependencies]\n{path} }}\n", asked, False),
            "a default feature": (f'[dependencies]\n{path}, features = ["on"] }}\n', asked, False),
            "another feature": (f'[dependencies]\n{path}, features = ["more"] }}\n', asked, True),
            "another feature for tests": (f'[dev-dependencies]\n{path}, features = ["more"] }}\n', asked, True),
            "through a feature": (f'[dependencies]\n{path} }}\n[features]\nall = ["asked/more"]\n', asked, True),
            "through a renamed crate": ('[dependencies]\nother = { path = "../asked", package = "asked", optional = true '
                                        '}\n[features]\nall = ["other?/more"]\n', asked, True),
            "a feature of its own tests on one system": (
                f'[dependencies]\n{path}, features = ["more"] }}\n', asked + "[target.'cfg(windows)'.dev-dependencies]\n"
                'asked = { path = ".", features = ["more"] }\n', True),
            "a feature of its own tests": (f'[dependencies]\n{path}, features = ["more"] }}\n',
                                           asked + '[dev-dependencies]\nasked = { path = ".", features = ["more"] }\n',
                                           False),
        }
        timings = {"crates": {"asked": 900.0, "asking": 900.0, "third": 900.0}}
        for name, (asking, asked_manifest, joined) in cases.items():
            with self.subTest(case=name), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                _write_workspace(root, {
                    "Cargo.toml": '[workspace]\nmembers = ["asked", "asking", "third"]\n',
                    "asked/Cargo.toml": asked_manifest, "asked/src/lib.rs": "", "asked/tests/a.rs": "",
                    "asking/Cargo.toml": f'[package]\nname = "asking"\n{asking}', "asking/src/lib.rs": "",
                    "third/Cargo.toml": '[package]\nname = "third"\n', "third/src/lib.rs": "",
                })
                self.assertIsNotNone(rh.rust_workspace(root))
                parts = rh.rust_shards(None, root=root, timings=timings)
                self.assert_exact_partition(parts, ["asked", "asking", "third"], root=root)
                commands = [command for part in parts for command in part["commands"]]
                self.assertEqual(["-p", "asked", "-p", "asking"] in commands, joined, commands)
                # Alone, the crate has the features of its own run, as before.
                self.assert_exact_partition(rh.rust_shards(["asked"], root=root, timings=timings), ["asked"], root=root)

    def test_a_feature_asked_for_by_a_crate_in_between_keeps_its_ends_together(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            _write_workspace(root, {
                "Cargo.toml": '[workspace]\nmembers = ["asked", "between", "outer", "third"]\n',
                "asked/Cargo.toml": '[package]\nname = "asked"\n[features]\nmore = []\n', "asked/src/lib.rs": "",
                "between/Cargo.toml": '[package]\nname = "between"\n[dependencies]\nasked = { path = "../asked" }\n'
                                      '[features]\nall = ["asked/more"]\n', "between/src/lib.rs": "",
                "outer/Cargo.toml": '[package]\nname = "outer"\n[dependencies]\nbetween = { path = "../between", '
                                    'features = ["all"] }\n', "outer/src/lib.rs": "",
                "third/Cargo.toml": '[package]\nname = "third"\n', "third/src/lib.rs": "",
            })
            timings = {"crates": {name: 900.0 for name in ("asked", "between", "outer", "third")}}
            for selected in (["asked", "outer", "third"], ["asked", "between", "outer", "third"]):
                with self.subTest(selected=selected):
                    parts = rh.rust_shards(selected, root=root, timings=timings)
                    self.assert_exact_partition(parts, selected, root=root)
                    commands = [command for part in parts for command in part["commands"]]
                    together = [arg for name in selected if name != "third" for arg in ("-p", name)]
                    self.assertIn(together, commands)
                    self.assertFalse([command for command in commands if "third" in command and "asked" in command])

    def test_a_local_crate_outside_the_workspace_keeps_the_selection_in_one_call(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            asks = '[package]\nname = "asks"\n[dependencies]\noutside = { path = "../../outside" }\n'
            _write_workspace(root, {
                "Cargo.toml": '[workspace]\nmembers = ["asks", "asked"]\n', "asks/Cargo.toml": asks, "asks/src/lib.rs": "",
                "asked/Cargo.toml": '[package]\nname = "asked"\n[features]\nmore = []\n', "asked/src/lib.rs": "",
            })
            (root / "outside/src").mkdir(parents=True)
            (root / "outside/Cargo.toml").write_text('[package]\nname = "outside"\nversion = "0.1.0"\n', encoding="utf-8")
            (root / "outside/src/lib.rs").write_text("", encoding="utf-8")
            timings = {"crates": {"asks": 900.0, "asked": 900.0}}
            members = rh.rust_workspace(root)
            self.assertEqual(sorted(package["name"] for package in members.values()), ["asked", "asks"])
            parts = rh.rust_shards(None, root=root, timings=timings)
            self.assertEqual([part["commands"] for part in parts], [[["-p", "asked", "-p", "asks"]]])

    def test_features_that_cannot_be_read_keep_the_selection_in_one_call(self):
        members = {name: dict(package) for name, package in rh.rust_workspace().items()}
        members["rust/c600-kernel/"]["dependencies"] = None
        parts = rh.rust_shards(None, members=members)
        self.assertEqual(len(parts), 1)
        self.assert_exact_partition(parts, sorted(package["name"] for package in members.values()))

    def test_a_change_in_a_nested_crate_tests_the_crate_around_it_too(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            _write_workspace(root, {
                "Cargo.toml": '[workspace]\nmembers = ["outer"]\n',
                "outer/Cargo.toml": '[package]\nname = "outer"\n[dependencies]\ninner = { path = "inner" }\n',
                "outer/src/lib.rs": "", "outer/inner/Cargo.toml": '[package]\nname = "inner"\n',
                "outer/inner/src/lib.rs": "",
            })
            self.assertEqual(rh.rust_packages(["rust/outer/inner/src/lib.rs"], root), ["inner", "outer"])
            self.assertEqual(rh.rust_packages(["rust/outer/src/lib.rs"], root), ["outer"])

    def test_a_crate_that_cargo_adds_to_the_workspace_by_itself_is_tested(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            _write_workspace(root, {
                "Cargo.toml": '[workspace]\nmembers = ["named"]\n',
                "named/Cargo.toml": '[package]\nname = "named"\n[dependencies]\nadded = { path = "../added" }\n',
                "named/src/lib.rs": "", "added/Cargo.toml": '[package]\nname = "added"\n', "added/src/lib.rs": "",
            })
            self.assertEqual(rh.rust_packages(["rust/added/src/lib.rs"], root), ["added"])
            self.assert_exact_partition(rh.rust_shards(None, root=root, timings={}), ["added", "named"], root=root)

    def test_without_cargo_s_list_the_whole_workspace_runs_as_before(self):
        whole = [{"name": "workspace", "seconds": 0.0, "commands": [["--workspace"]]}]
        failures = (OSError("no cargo"), subprocess.TimeoutExpired("cargo", 120))
        answers = [subprocess.CompletedProcess([], code, stdout=out) for code, out in (
            (101, b""), (0, b"not json"), (0, b"\xff"), (0, b"[]"), (0, b'{"packages": [], "workspace_root": "/r"}'),
            (0, b'{"packages": [{"name": "--all", "manifest_path": "/r/a/Cargo.toml"}], "workspace_root": "/r"}'),
            (0, b'{"packages": [{"name": "a", "manifest_path": "/other/Cargo.toml"}], "workspace_root": "/r"}'))]
        for outcome in (*failures, *answers):
            with self.subTest(outcome=str(outcome)), mock.patch.object(rh.subprocess, "run", side_effect=[outcome] * 2):
                self.assertEqual(rh.rust_shards(None), whole)
                self.assertIsNone(rh.rust_packages(["rust/c600-kernel/src/lib.rs"]))
        with mock.patch.object(rh, "rust_workspace", return_value=None):
            jobs = rh.linux_jobs("pr", ["rust/c600-kernel/src/lib.rs"], [])
            self.assertEqual((jobs["rust"], jobs["packages"], json.loads(jobs["rust_shards"])),
                             ("true", "--workspace", whole))
        with mock.patch.object(rh, "rust_workspace", side_effect=AssertionError("asked without a Rust change")):
            self.assertEqual(rh.linux_jobs("pr", ["server.py"], [])["rust"], "false")
            self.assertEqual(rh.linux_jobs("docs-only", ["docs/wiki/log.md"], [])["rust_shards"], "[]")

    def test_timings_that_are_not_numbers_are_put_aside(self):
        whole = rh.rust_shards(None, timings={})
        for bad in (None, "fast", -1, True, float("nan"), float("inf"), 10 ** 400, [], {}):
            for data in ({"crates": {"c600-kernel": bad}}, {"programs": {"c600-kernel": {"unit": bad}}},
                         {"compile_seconds": bad}):
                with self.subTest(data=str(data)[:60]):
                    self.assertEqual(rh.checked_timings(data), {})
        for data in ({"crates": {"c600-kernel": None}}, {"crates": []}, {"programs": {"c600-kernel": 3}}, [], None, 7):
            with self.subTest(data=data):
                self.assertEqual(rh.checked_timings(data), {})
                if data is not None:
                    self.assertEqual(rh.rust_shards(None, timings=data), whole)
        with tempfile.TemporaryDirectory() as temporary:
            file = Path(temporary) / "times.json"
            self.assertEqual(rh.load_linux_rust_timings(file), {})
            for content in (b"", b"{", b"\xff\xfe", b"[1]", b'{"crates": {"a": "1"}}', b"[" * 100_000):
                file.write_bytes(content)
                with self.subTest(content=content[:20]):
                    self.assertEqual(rh.load_linux_rust_timings(file), {})
            file.write_bytes(b'{"crates": {"a": 1}}')
            self.assertEqual(rh.load_linux_rust_timings(file), {"crates": {"a": 1}})

    def test_unrecorded_crate_renamed_program_and_empty_timings(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "rust" / "big" / "src").mkdir(parents=True)
            (root / "rust" / "big" / "tests").mkdir()
            (root / "rust" / "small" / "src").mkdir(parents=True)
            (root / "rust" / "brand-new" / "src").mkdir(parents=True)
            (root / "rust" / "brand-new" / "tests").mkdir()
            (root / "rust" / "Cargo.toml").write_text(
                '[workspace]\nmembers = ["big", "small", "brand-new"]\n', encoding="utf-8",
            )
            (root / "rust" / "big" / "Cargo.toml").write_text('[package]\nname = "big"\n', encoding="utf-8")
            (root / "rust" / "big" / "src" / "lib.rs").write_text("", encoding="utf-8")
            (root / "rust" / "big" / "tests" / "renamed_prog.rs").write_text("", encoding="utf-8")
            (root / "rust" / "big" / "tests" / "kept.rs").write_text("", encoding="utf-8")
            (root / "rust" / "small" / "Cargo.toml").write_text('[package]\nname = "small"\n', encoding="utf-8")
            (root / "rust" / "small" / "src" / "lib.rs").write_text("", encoding="utf-8")
            (root / "rust" / "brand-new" / "Cargo.toml").write_text('[package]\nname = "brand-new"\n', encoding="utf-8")
            (root / "rust" / "brand-new" / "src" / "lib.rs").write_text("", encoding="utf-8")
            (root / "rust" / "brand-new" / "tests" / "smoke.rs").write_text("", encoding="utf-8")

            # Stale timings naming a deleted/renamed program (and split for it), and omitting brand-new.
            timings = {
                "crates": {"big": 900.0, "small": 20.0},
                "programs": {"big": {"test:old_prog": 700.0, "test:kept": 200.0}},
                "splits": {"big": {"old_prog": {"filters": ["a"], "match_fraction": 0.5}}},
            }
            all_pkgs = ["big", "brand-new", "small"]
            parts = rh.rust_shards(None, root=root, timings=timings)
            self.assert_exact_partition(parts, all_pkgs, root=root)
            rendered = json.dumps(parts)
            self.assertNotIn("old_prog", rendered)
            self.assertIn("renamed_prog", rendered)
            self.assertIn("brand-new", rendered)

            # Empty data file (both {} and 0-byte file on disk).
            empty_file = root / "empty.json"
            empty_file.write_text("", encoding="utf-8")
            self.assertEqual(rh.load_linux_rust_timings(empty_file), {})
            empty_shards = rh.rust_shards(None, root=root, timings={})
            self.assert_exact_partition(empty_shards, all_pkgs, root=root)
            # Even if forced to split via a small budget with empty timings, all crates still partition cleanly.
            self.assert_exact_partition(rh.rust_shards(None, root=root, timings={}, budget=20.0), all_pkgs, root=root)

    def test_linux_workflow_summary_and_limits(self):
        workflow = (ROOT / ".github/workflows/linux-rust.yml").read_text(encoding="utf-8")
        # Permissions, pinned actions, --no-fail-fast and fail-fast: false.
        self.assertIn("permissions:\n  contents: read\n", workflow)
        for match in re.finditer(r"uses:\s*(\S+)", workflow):
            self.assertRegex(match.group(1), r"@[0-9a-f]{40}$", match.group(1))
        self.assertIn('"--no-fail-fast"', workflow)
        self.assertIn("fail-fast: false", workflow)
        self.assertIn("name: cargo test (ubuntu-24.04)", workflow)
        self.assertIn("needs: [plan, cargo-test-shard]", workflow)
        summary_if = (
            "if: ${{ always() && !(needs.plan.result == 'success' && needs.plan.outputs.rust == 'false' "
            "&& needs.cargo-test-shard.result == 'skipped') }}"
        )
        self.assertIn(summary_if, workflow)
        self.assertIn('test "$PLAN" = success && test "$SHARDS" = success', workflow)

        # Evaluate the summary job's condition across the full (plan, rust, shards) table.
        def summary_outcome(plan_res: str, rust_out: str, shards_res: str) -> str:
            runs = not (plan_res == "success" and rust_out == "false" and shards_res == "skipped")
            if not runs:
                return "skipped"
            return "success" if (plan_res == "success" and shards_res == "success") else "failure"

        statuses = ("success", "failure", "cancelled", "skipped")
        for plan_res in statuses:
            for rust_out in ("true", "false", ""):
                for shards_res in statuses:
                    got = summary_outcome(plan_res, rust_out, shards_res)
                    if plan_res == "success" and rust_out == "false" and shards_res == "skipped":
                        self.assertEqual(got, "skipped", (plan_res, rust_out, shards_res))
                    elif plan_res == "success" and shards_res == "success":
                        self.assertEqual(got, "success", (plan_res, rust_out, shards_res))
                    else:
                        self.assertEqual(got, "failure", (plan_res, rust_out, shards_res))


if __name__ == "__main__":
    unittest.main()
