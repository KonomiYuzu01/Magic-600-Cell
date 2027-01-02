#!/usr/bin/env python3
"""The check of the signs (tools/design/check_signs.py): the files of the repository hold, and each fault is found."""

from __future__ import annotations

import contextlib
import copy
import io
import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools" / "design"))
import check_signs  # noqa: E402


def _make_valid_set() -> dict:
    return {
        "format": "magic600-style-icons",
        "version": 1,
        "id": "test",
        "grid": 24,
        "simpleGrid": 16,
        "pen": 1.5,
        "simplePen": 1.25,
        "ends": "butt",
        "corner": "miter",
        "signs": {
            "alpha": {
                "kind": None,
                "full": [
                    {"op": "move", "x": 4, "y": 4, "ink": "ink"},
                    {"op": "line", "x": 20, "y": 4, "ink": "ink"},
                    {"op": "line", "x": 20, "y": 20, "ink": "ink"},
                    {"op": "line", "x": 4, "y": 20, "ink": "ink"},
                    {"op": "close", "ink": "ink"},
                ],
                "simple": [
                    {"op": "move", "x": 3, "y": 3, "ink": "ink"},
                    {"op": "line", "x": 13, "y": 3, "ink": "ink"},
                    {"op": "line", "x": 13, "y": 13, "ink": "ink"},
                    {"op": "line", "x": 3, "y": 13, "ink": "ink"},
                    {"op": "close", "ink": "ink"},
                ],
            },
            "beta": {
                "kind": None,
                "full": [
                    {"op": "move", "x": 4, "y": 4, "ink": "ink"},
                    {"op": "line", "x": 20, "y": 20, "ink": "ink"},
                    {"op": "move", "x": 20, "y": 4, "ink": "ink"},
                    {"op": "line", "x": 4, "y": 20, "ink": "ink"},
                ],
                "simple": [
                    {"op": "move", "x": 3, "y": 3, "ink": "ink"},
                    {"op": "line", "x": 13, "y": 13, "ink": "ink"},
                    {"op": "move", "x": 13, "y": 3, "ink": "ink"},
                    {"op": "line", "x": 3, "y": 13, "ink": "ink"},
                ],
            },
            "step.back": {
                "kind": None,
                "mirror": "step.forward",
                "full": [
                    {"op": "move", "x": 15, "y": 5, "ink": "ink"},
                    {"op": "line", "x": 8, "y": 12, "ink": "ink"},
                    {"op": "line", "x": 15, "y": 19, "ink": "ink"},
                ],
                "simple": [
                    {"op": "move", "x": 10, "y": 3, "ink": "ink"},
                    {"op": "line", "x": 5, "y": 8, "ink": "ink"},
                    {"op": "line", "x": 10, "y": 13, "ink": "ink"},
                ],
            },
            "step.forward": {
                "kind": None,
                "mirror": "step.back",
                "full": [
                    {"op": "move", "x": 9, "y": 5, "ink": "ink"},
                    {"op": "line", "x": 16, "y": 12, "ink": "ink"},
                    {"op": "line", "x": 9, "y": 19, "ink": "ink"},
                ],
                "simple": [
                    {"op": "move", "x": 6, "y": 3, "ink": "ink"},
                    {"op": "line", "x": 11, "y": 8, "ink": "ink"},
                    {"op": "line", "x": 6, "y": 13, "ink": "ink"},
                ],
            },
        },
    }


class TestCheckSigns(unittest.TestCase):
    def _run(self, design: Path) -> tuple[int, str]:
        said = io.StringIO()
        with contextlib.redirect_stdout(said):
            code = check_signs.main(["--design", str(design)])
        return code, said.getvalue()

    def test_the_files_of_the_repository_hold(self) -> None:
        code, said = self._run(check_signs.DESIGN)
        self.assertEqual(code, 0, said)
        for family in ("plain", "graphite", "paper"):
            self.assertIn(f"{family}: 165 signs, good", said)

    def test_a_changed_file_and_a_style_that_says_what_differs(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            design = Path(folder)
            for name in ("icons.json", "command-icons.json"):
                shutil.copy2(check_signs.DESIGN / name, design / name)
            for family in ("plain", "graphite", "paper"):
                (design / "styles" / family).mkdir(parents=True)
                shutil.copy2(check_signs.DESIGN / "styles" / family / "icons.json", design / "styles" / family / "icons.json")
            own = design / "styles" / "own"
            own.mkdir()
            (own / "style.json").write_text(json.dumps({"fallback": "paper"}), encoding="utf-8")
            part = {"format": "magic600-style-icons", "version": 1, "id": "own", "pen": 1.25}
            (own / "icons.json").write_text(json.dumps(part), encoding="utf-8")
            code, said = self._run(design)
            self.assertEqual(code, 0, said)
            self.assertIn("own: 165 signs, good", said)
            # Two of its signs are the same one.
            undo = json.loads((design / "styles" / "paper" / "icons.json").read_text(encoding="utf-8"))["signs"]["history.undo"]
            (own / "icons.json").write_text(json.dumps({**part, "signs": {"history.undo": undo, "history.roll": undo}}), encoding="utf-8")
            code, said = self._run(design)
            self.assertEqual(code, 1, said)
            self.assertIn("too alike: history.roll vs history.undo", said)
            (own / "icons.json").write_text(json.dumps(part), encoding="utf-8")
            paper = design / "styles" / "paper" / "icons.json"
            paper.write_bytes(paper.read_bytes() + b"\n")
            code, said = self._run(design)
            self.assertEqual(code, 1, said)
            self.assertIn("paper/icons.json is not what tools/design/signs/build_signs.py makes", said)

    def test_valid_set_passes(self) -> None:
        data = _make_valid_set()
        report = check_signs.check_file(
            data, required_meanings={"alpha", "beta", "step.back", "step.forward"}
        )
        self.assertTrue(report["ok"], msg=report["errors"])
        self.assertEqual(len(report["closest"]), 6)  # C(4, 2) = 6

    def test_fails_when_stroke_leaves_grid(self) -> None:
        data = _make_valid_set()
        # Push a line endpoint right onto x=24 so half-pen (0.75) exits [0, 24]
        data["signs"]["alpha"]["full"][1]["x"] = 24
        report = check_signs.check_file(data)
        self.assertFalse(report["ok"])
        self.assertTrue(
            any("leaves [0,24]" in e for e in report["errors"]),
            msg=f"Expected grid bounds error, got: {report['errors']}",
        )

        # Also prove arc/dot leaving simple grid fails
        data2 = _make_valid_set()
        data2["signs"]["beta"]["simple"].append({"op": "dot", "x": 15, "y": 8, "r": 2, "ink": "ink"})
        report2 = check_signs.check_file(data2)
        self.assertFalse(report2["ok"])
        self.assertTrue(
            any("leaves [0,16]" in e for e in report2["errors"]),
            msg=f"Expected simple grid bounds error, got: {report2['errors']}",
        )

    def test_fails_on_missing_meaning(self) -> None:
        data = _make_valid_set()
        report = check_signs.check_file(
            data, required_meanings={"alpha", "beta", "step.back", "step.forward", "missing.meaning"}
        )
        self.assertFalse(report["ok"])
        self.assertTrue(
            any("missing.meaning" in e for e in report["errors"]),
            msg=f"Expected missing meaning error, got: {report['errors']}",
        )

    def test_fails_on_two_signs_too_alike(self) -> None:
        data = _make_valid_set()
        # Near-duplicate of alpha: differs by only a tiny 1-unit corner tick (< 12% of pixels)
        near = copy.deepcopy(data["signs"]["alpha"])
        near["simple"].append({"op": "dot", "x": 8, "y": 8, "r": 0.5, "ink": "ink"})
        data["signs"]["alpha_near"] = near
        report = check_signs.check_file(data)
        self.assertFalse(report["ok"])
        self.assertTrue(
            any("too alike" in e and "alpha" in e and "alpha_near" in e for e in report["errors"]),
            msg=f"Expected too-alike error, got: {report['errors']}",
        )

    def test_fails_on_s68_glyph_geometry_mismatch(self) -> None:
        d1 = _make_valid_set()
        d2 = copy.deepcopy(d1)
        d1["signs"]["alpha"]["kind"] = "glyph"
        d2["signs"]["alpha"]["kind"] = "glyph"
        d2["signs"]["alpha"]["full"][1]["x"] = 19  # alter glyph geometry in second family
        errs = check_signs.check_glyph_geometry_parity([("plain", d1), ("graphite", d2)])
        self.assertTrue(any("alpha.full" in e for e in errs), msg=f"Expected S6.8 parity error, got: {errs}")

    def test_fails_on_broken_mirror_pair(self) -> None:
        data = _make_valid_set()
        # Shift step.forward vertically so it is no longer an exact horizontal mirror of step.back
        data["signs"]["step.forward"]["simple"][0]["y"] = 5
        report = check_signs.check_file(data)
        self.assertFalse(report["ok"])
        self.assertTrue(
            any("mirrored pair" in e for e in report["errors"]),
            msg=f"Expected mirrored pair error, got: {report['errors']}",
        )


if __name__ == "__main__":
    unittest.main()
