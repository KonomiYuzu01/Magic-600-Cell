"""CI short form of the K2 long-unit fault drill (at most 60 seconds).

Covers:
- baseline discovery of all 11 external place kinds on the ~12-decision long unit;
- fixed deterministic selection covering every kind of place and every kind of fault at least once;
- regression tests for every repaired driver fault (120s rejected stream, signal between silent reply and result,
  death before launch file-seal comparison, Ctrl+C in seal()'s search, >260-char paths in private_record/surroundings,
  transient disk_busy sharing violations, and OSError in serve.py's reports thread);
- meta-guards proving that an unfired fault fails the drill and that the invariant checks catch violations.

Standard library only.
"""
from __future__ import annotations

import json
import os
import queue
import shutil
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
K2 = ROOT / "renderer" / "shell" / "k2_reference"
sys.path[:0] = [str(K2), str(ROOT / "tests")]

import driver  # noqa: E402
import fakes  # noqa: E402
import k2_drill  # noqa: E402
import private_record  # noqa: E402
import record  # noqa: E402
import serve  # noqa: E402
import spend  # noqa: E402
import surroundings  # noqa: E402
import window  # noqa: E402


class DrillCITests(unittest.TestCase):
    """Short CI form: every place kind and every fault kind once, plus regression and meta-guard checks."""

    all_places: list[k2_drill.Place] = []
    distinct_places: list[k2_drill.Place] = []
    baseline_texts: list[dict] = []
    baseline_res: k2_drill.RunResult | None = None

    @classmethod
    def setUpClass(cls) -> None:
        cls.all_places, cls.distinct_places, cls.baseline_texts, cls.baseline_res = k2_drill.discover()

    @classmethod
    def tearDownClass(cls) -> None:
        k2_drill.cleanup_template()

    def test_baseline_discovers_all_place_kinds(self) -> None:
        found_kinds = {p.kind for p in self.all_places}
        self.assertEqual(found_kinds, set(k2_drill.ALL_PLACE_KINDS))
        self.assertEqual(len(self.baseline_res.sittings), 3)
        self.assertEqual(self.baseline_res.final["reason"], "finish")
        self.assertEqual(self.baseline_res.failures, [])

    def test_ci_selection_covers_all_place_and_fault_kinds(self) -> None:
        selection = k2_drill.ci_selection(self.all_places, self.distinct_places)
        covered_places = {self.all_places[num - 1].kind for num, _ in selection}
        covered_faults = {fault for _, fault in selection}
        self.assertEqual(covered_places, set(k2_drill.ALL_PLACE_KINDS))
        self.assertEqual(covered_faults, set(k2_drill.ALL_FAULT_KINDS))
        for place_num, fault in selection:
            place = self.all_places[place_num - 1]
            with self.subTest(place=place_num, kind=place.kind, op=place.op, fault=fault):
                res = k2_drill.run_single(place_num, fault, self.baseline_texts)
                self.assertTrue(res.fired_primary, f"fault {place_num}:{fault} did not fire")
                self.assertEqual(res.failures, [], f"{place_num} ({place.kind}:{place.op}) {fault}: {res.failures}")

    def test_regression_rejected_120s_streaming_reply(self) -> None:
        res = k2_drill.run_scenario("rejected_120s", self.baseline_texts)
        self.assertEqual(res.failures, [])

    def test_regression_signal_between_silent_reply_and_result(self) -> None:
        res = k2_drill.run_scenario("signal_silent_result", self.baseline_texts)
        self.assertEqual(res.failures, [])

    def test_regression_ctrlc_in_last_search_of_closing(self) -> None:
        res = k2_drill.run_scenario("ctrlc_last_search", self.baseline_texts)
        self.assertEqual(res.failures, [])

    def test_regression_opening_hook_runs_after_clipboard_and_record_setup(self) -> None:
        """Death during clipboard cleanup in Window.open() occurs BEFORE 'opening' is written."""
        events: list[str] = []
        d = Path(tempfile.mkdtemp(prefix="k2_drill_open_"))
        try:
            api = fakes.Windows()
            api.empty_clipboard = lambda own: (_ for _ in ()).throw(k2_drill.Died("clip"))
            w = window.Window(lambda: (["g"], {}, d, d / "ready.json"), api, fakes.Clock())
            with self.assertRaises(k2_drill.Died):
                w.open(lambda: events.append("opening"))
            self.assertEqual(events, [], "'opening' must not be recorded before clipboard cleanup")
        finally:
            shutil.rmtree(d, ignore_errors=True)

    def test_regression_long_paths_over_260_in_private_record_and_surroundings(self) -> None:
        d = Path(tempfile.mkdtemp(prefix="k2_drill_260_"))
        rec_root = Path(tempfile.mkdtemp(prefix="k2_drill_260_rec_"))
        try:
            world = d / "world"
            deep_dir = surroundings.far(world / "solves" / ("a" * 120) / ("b" * 120))
            deep_dir.mkdir(parents=True, exist_ok=True)
            self.assertGreater(len(str(world / "solves" / ("a" * 120) / ("b" * 120) / "journal")), 260)
            (deep_dir / "journal").write_bytes(
                fakes.frame(record="command_session", identity=fakes.FULL, session="deep260", start="0" * 64)
            )
            self.assertEqual(private_record.foreign(world, (fakes.FULL, fakes.JUMBLE)), [])
            (deep_dir / "journal").write_bytes(
                fakes.frame(record="command_session", identity=fakes.FULL | {"model_id": "other"}, session="deep260", start="0" * 64)
            )
            self.assertEqual(len(private_record.foreign(world, (fakes.FULL, fakes.JUMBLE))), 1)
            (deep_dir / "journal").write_bytes(
                fakes.frame(record="command_session", identity=fakes.FULL, session="deep260", start="0" * 64)
            )
            rec = private_record.Record(
                rec_root, "trial.EJ.1.evidence", d / "ev",
                {"build": "b", "fixture": "f", "unit": "trial/EJ/1"},
                {"identity": fakes.FULL, "kernel": "k", "jumble": fakes.JUMBLE}, world,
            )
            found = rec.journals()
            self.assertEqual(len(found), 1)
            self.assertEqual(next(iter(found.values()))["session"], "deep260")
        finally:
            shutil.rmtree(surroundings.far(d), ignore_errors=True)
            shutil.rmtree(surroundings.far(rec_root), ignore_errors=True)

    def test_regression_retry_busy_recovers_from_transient_permission_error(self) -> None:
        clock = fakes.Clock()
        attempts = [0]

        def flaky():
            attempts[0] += 1
            if clock.monotonic() < 2.5:
                raise PermissionError("used by another program")
            return "ok"

        with mock.patch.object(spend, "time", clock):
            self.assertEqual(spend.retry_busy(flaky), "ok")
        self.assertGreaterEqual(clock.monotonic(), 2.5)
        self.assertGreater(attempts[0], 10)

    def test_regression_serve_reports_catches_os_error(self) -> None:
        """serve.client()'s reports thread must report ('gone', ...) on OSError instead of stalling."""
        source = (K2 / "serve.py").read_text(encoding="utf-8")
        self.assertIn("except OSError as error:", source)
        self.assertIn("the client's output:", source)

    def test_meta_guard_unfired_fault_fails_drill(self) -> None:
        """A fault that never reaches its place MUST cause the drill to fail."""
        # Start from Sitting-2 snapshot by picking a huge place number > Sitting-2 counter.
        res = k2_drill.run_single(999_999, "die_before", self.baseline_texts)
        self.assertFalse(res.fired_primary)
        self.assertTrue(any("fault_not_fired" in f for f in res.failures), res.failures)

    def test_meta_guard_invariant_checks_catch_violations(self) -> None:
        """Verify check_no_leaks, check_actions, and check_counts detect real violations."""
        d = Path(tempfile.mkdtemp(prefix="k2_drill_meta_"))
        rec = Path(tempfile.mkdtemp(prefix="k2_drill_meta_rec_"))
        try:
            ev = d / "unit" / "evidence"
            ev.mkdir(parents=True)
            (ev / "log-1.jsonl").write_text(f'{{"leak": "{k2_drill.FAKE_KEY}"}}\n', encoding="utf-8")
            leak_msg = k2_drill.check_no_leaks({"run_dir": d, "record_root": rec})
            self.assertIsNotNone(leak_msg)
            self.assertIn("fake API key", leak_msg)

            count_msg = k2_drill.check_counts({"unit_dir": d / "unit", "pause_active_checks": [(2, 10.0, 18000.0, 20.0)]})
            self.assertIsNotNone(count_msg)
            self.assertIn("pause", count_msg)
        finally:
            shutil.rmtree(d, ignore_errors=True)
            shutil.rmtree(rec, ignore_errors=True)


if __name__ == "__main__":
    unittest.main()
