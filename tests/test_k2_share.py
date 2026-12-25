"""The share of a solve that the solver's own scripts prepared (renderer/shell/k2_reference/share.py)."""
from __future__ import annotations

import json
import random
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "renderer" / "shell" / "k2_reference"))

from share import FORKED, HAND, SCRIPT, share  # noqa: E402

SUMMARY = ROOT / "research/jumbling/restoration/09-general-method/runs/schedule11/restore-summary.json"


def run(start, *steps):
    """Steps given by what they bring home; a negative number sends pieces away."""
    away, listed = start, []
    for origin, gain in steps:
        away -= gain
        listed.append((origin, away))
    return share(start, listed)


class ShareTests(unittest.TestCase):
    def test_the_reference_brings_two_pieces_home_a_factor(self):
        for case in json.loads(SUMMARY.read_text(encoding="utf-8"))["runs"]:
            if case["status"] == "restored" and case["input"].startswith("uniform:"):
                self.assertAlmostEqual(case["moved_pieces_input"] / case["factors"], 2, delta=0.01)

    def test_the_bar_is_exact(self):
        at_the_bar = run(2000, (HAND, 100), (SCRIPT, 1900))
        self.assertEqual((at_the_bar["verdict"], at_the_bar["pieces"]), ("holds", {SCRIPT: 1900, FORKED: 0, HAND: 100}))
        self.assertEqual(run(2000, (HAND, 101), (SCRIPT, 1899))["verdict"], "fails")

    def test_work_that_cancels_earns_nothing(self):
        plain = run(100, (HAND, 10), (SCRIPT, 90))
        padded = run(100, (HAND, 10), *[(SCRIPT, -3), (SCRIPT, 3)] * 200, (SCRIPT, 90))
        self.assertEqual((plain["verdict"], padded["verdict"]), ("fails", "fails"))
        self.assertEqual(padded["pieces"], plain["pieces"])

    def test_scripts_that_break_and_repair_a_solve_do_not_dilute_handwork(self):
        result = run(100, (HAND, 60), (SCRIPT, -60), (SCRIPT, 60), (SCRIPT, 40))
        self.assertEqual((result["verdict"], result["pieces"][HAND]), ("fails", 60))

    def test_a_script_between_two_hands_is_handwork(self):
        result = run(100, (HAND, -50), (SCRIPT, 2), (HAND, 50), (SCRIPT, 98))
        self.assertEqual(result["pieces"], {SCRIPT: 98, FORKED: 0, HAND: 2})
        self.assertEqual(result["by_hand"], [{"steps": [1, 3], "pieces": 2, "with_scripts": True}])

    def test_a_script_that_only_ends_a_factor_made_by_hand_earns_nothing(self):
        result = run(100, *[(HAND, -80), (SCRIPT, 82)] * 50)
        self.assertEqual((result["verdict"], result["pieces"][HAND]), ("fails", 100))

    def test_a_hand_turn_costs_the_scripts_only_the_stretch_that_it_is_in(self):
        result = run(100, (SCRIPT, 40), (HAND, -5), (SCRIPT, 6), (SCRIPT, 59))
        self.assertEqual(result["pieces"], {SCRIPT: 99, FORKED: 0, HAND: 1})

    def test_a_forked_tool_counts_and_is_listed_apart(self):
        result = run(100, (FORKED, 30), (SCRIPT, -1), (FORKED, 11), (SCRIPT, 60))
        self.assertEqual((result["verdict"], result["pieces"]), ("holds", {SCRIPT: 60, FORKED: 40, HAND: 0}))
        self.assertEqual(run(10, (FORKED, 0), (HAND, 1), (SCRIPT, 9))["pieces"][HAND], 1)

    def test_an_unsolved_puzzle_does_not_pass(self):
        for steps in ([], [(SCRIPT, 99)], [(SCRIPT, 100), (SCRIPT, -2)]):
            self.assertEqual(run(100, *steps)["verdict"], "not solved")

    def test_the_shares_always_add_up_to_what_was_brought_home(self):
        draw = random.Random(2026)
        for _ in range(500):
            start = draw.randrange(1, 400)
            steps = [(draw.choice((SCRIPT, FORKED, HAND)), draw.randrange(0, 500)) for _ in range(draw.randrange(1, 40))]
            result = share(start, steps)
            self.assertEqual(sum(result["pieces"].values()), start - min(start, *(away for _, away in steps)))
            self.assertEqual(result["pieces"][HAND], sum(stretch["pieces"] for stretch in result["by_hand"]))

    def test_what_is_no_solve_is_refused(self):
        for start, steps in ((0, []), (True, []), (5, [("program", 0)]), (5, [(SCRIPT, -1)]), (5, [(SCRIPT, 1.0)]), (5, [(HAND, None)])):
            with self.assertRaises(ValueError):
                share(start, steps)


if __name__ == "__main__":
    unittest.main()
