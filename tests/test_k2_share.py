"""The share of a solve that the solver's own scripts prepared (renderer/shell/k2_reference/share.py)."""
from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "renderer" / "shell" / "k2_reference"))

from share import FORKED, HAND, SCRIPT, SHORTEST_FACTOR, at_most, share  # noqa: E402

SUMMARY = json.loads((ROOT / "research/jumbling/restoration/09-general-method/runs/schedule11/restore-summary.json").read_text(encoding="utf-8"))
AWAY = 176_499


class ShareTests(unittest.TestCase):
    def test_the_shortest_factor_is_the_references(self):
        self.assertEqual(min(SUMMARY["seed_lengths"].values()), SHORTEST_FACTOR)

    def test_the_reference_needs_more_factors_than_the_lower_bound(self):
        case = next(run for run in SUMMARY["runs"] if run["input"] == "uniform:1")
        self.assertEqual(case["moved_pieces_input"], AWAY)
        self.assertLessEqual(share(AWAY, [])["factors_at_least"], case["factors"])

    def test_no_way_to_cut_factors_out_of_a_commit_beats_the_bound(self):
        """Every commit of up to 120 turns, cut into a shared start, whole factors and a shared end."""
        for turns in range(121):
            best = max((head > 0) + (tail > 0) + (turns - head - tail) // SHORTEST_FACTOR
                       for head in range(min(turns, 25) + 1) for tail in range(min(turns - head, 25) + 1))
            self.assertEqual(at_most(turns), best, turns)

    def test_the_bar_is_exact(self):
        start = 3 * 20 * 7
        self.assertEqual(share(start, [(SCRIPT, 9), (HAND, 1)] * 7)["verdict"], "holds")
        self.assertEqual(share(start, [(SCRIPT, 9), (HAND, 1)] * 8)["verdict"], "not provable")

    def test_an_ordinary_solve_with_corrections_by_hand_holds(self):
        """600 batches by scripts and 270 commits by hand, each as long as an average factor."""
        result = share(AWAY, [(SCRIPT, 26_000)] * 600 + [(HAND, 178)] * 270)
        self.assertEqual((result["verdict"], result["by_hand_at_most"], result["by_hand_allowed"]), ("holds", 270 * 9, 2941))
        self.assertEqual(result["commits"], {SCRIPT: 600, FORKED: 0, HAND: 270})

    def test_nine_hundred_direct_twists_stay_inside_the_bound(self):
        self.assertEqual(share(AWAY, [(HAND, 1)] * 900)["by_hand_at_most"], 900)

    def test_script_work_that_does_nothing_does_not_dilute_handwork(self):
        for padding in (0, 1, 500):
            self.assertEqual(share(AWAY, [(HAND, 100_000)] + [(SCRIPT, 100_000)] * padding)["verdict"], "not provable")

    def test_handwork_cannot_hide_in_many_commits(self):
        whole = at_most(4_800)
        for part in (1, 2, 23, 24, 25, 48, 100, 2_400):
            self.assertGreaterEqual(share(AWAY, [(HAND, part)] * (4_800 // part))["by_hand_at_most"], whole - (4_800 % part > 0))

    def test_a_script_that_only_ends_a_factor_made_by_hand_does_not_own_it(self):
        self.assertEqual(share(AWAY, [(HAND, 100_000 - 2), (SCRIPT, 2)] * 450)["verdict"], "not provable")

    def test_a_forked_tool_counts_as_a_script_and_is_listed_apart(self):
        result = share(AWAY, [(FORKED, 70), (SCRIPT, 30)])
        self.assertEqual((result["verdict"], result["turns"]), ("holds", {SCRIPT: 30, FORKED: 70, HAND: 0}))

    def test_what_is_no_solve_is_refused(self):
        for start, commits in ((0, []), (True, []), (5, [("program", 1)]), (5, [(SCRIPT, -1)]), (5, [(SCRIPT, 1.0)]), (5, [(HAND, None)])):
            with self.assertRaises(ValueError):
                share(start, commits)


if __name__ == "__main__":
    unittest.main()
