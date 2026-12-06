"""ADR-D03, track E: the solve test's planting and driver (renderer/shell/solve_test.py; build framework, part 1, steps
E4 and E5). Every defect here is synthetic and written in the test: the sealed list never reaches the build.
Standard library only.
"""
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "renderer" / "shell"))

import solve_test  # noqa: E402

DATA = ROOT / "tools" / "looklab" / "data"


def load(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


class Planting(unittest.TestCase):
    """E4 (row D03-T-03, the build half; PV-8): a defect is a change to the unit's own copy of the data."""

    def setUp(self):
        self.folder = Path(tempfile.mkdtemp())
        self.addCleanup(lambda: __import__("shutil").rmtree(self.folder))

    def test_a_clean_run_copies_the_data_root_as_the_build_stages_it(self):
        self.assertEqual(solve_test.plant({"id": "u", "change": []}, self.folder), [])
        data = self.folder / solve_test.DATA
        self.assertEqual(sorted(p.name for p in data.iterdir()), ["design", "learn", "samples"])
        self.assertEqual((data / "design" / "command-table.json").read_bytes(),
                         (ROOT / "docs" / "progress" / "1.0" / "command-table.json").read_bytes())
        self.assertEqual((data / "design" / "glossary-terms.json").read_bytes(),
                         (ROOT / "docs" / "progress" / "1.0" / "glossary" / "terms.json").read_bytes())
        self.assertEqual((data / "learn" / "levels.json").read_bytes(), (DATA / "learn" / "levels.json").read_bytes())
        # Track J's harness-only files stay out, as the build leaves them out.
        names = [p.name.lower() for p in data.rglob("*")]
        self.assertFalse([n for n in names if n.startswith("defects") or n in ("j0-session.json", "j1-session.json")])

    def test_a_defect_changes_only_the_units_copy(self):
        keymap = DATA / "design" / "keymap.json"
        before = keymap.read_bytes()
        levels = load(DATA / "learn" / "levels.json")
        name = levels["levels"][3]["name"]
        defect = {"id": "synthetic-1", "change": [
            {"file": "learn/levels.json", "path": ["levels", 3, "name"], "op": "char", "at": 0, "to": "X"},
            {"file": "tools/looklab/data/learn/levels.json", "path": ["levels"], "op": "swap", "i": 1, "j": 2},
            {"file": "docs/progress/1.0/command-table.json", "path": ["commands", 0, "label"], "op": "set",
             "value": "Changed"},
        ]}
        changed = solve_test.plant(defect, self.folder)
        self.assertEqual(changed, ["design/command-table.json", "learn/levels.json"])
        data = self.folder / solve_test.DATA
        planted = load(data / "learn" / "levels.json")
        self.assertEqual(planted["levels"][3]["name"], "X" + name[1:])
        self.assertEqual([level["id"] for level in planted["levels"][1:3]], [levels["levels"][2]["id"], levels["levels"][1]["id"]])
        self.assertEqual(load(data / "design" / "command-table.json")["commands"][0]["label"], "Changed")
        # The repository and the files the defect did not name are untouched.
        self.assertEqual(keymap.read_bytes(), before)
        self.assertEqual(load(DATA / "learn" / "levels.json"), levels)
        self.assertEqual((data / "design" / "keymap.json").read_bytes(), before)

    def test_a_change_outside_the_data_root_or_one_that_changes_nothing_is_refused(self):
        for change in (
            {"file": "../../AGENTS.json", "path": ["x"], "op": "set", "value": 1},
            {"file": "renderer/shell/launch.py", "path": ["x"], "op": "set", "value": 1},
            {"file": "samples/census.6cs", "path": ["x"], "op": "set", "value": 1},
            {"file": "learn/levels.json", "path": ["marks", "open"], "op": "set", "value": "open"},
            {"file": "learn/levels.json", "path": ["levels", 99, "name"], "op": "set", "value": "x"},
            {"file": "learn/levels.json", "path": ["marks", "open"], "op": "explode"},
        ):
            with self.subTest(change=change), tempfile.TemporaryDirectory() as folder:
                with self.assertRaises(ValueError):
                    solve_test.plant({"id": "synthetic-2", "change": [change]}, Path(folder))

    def test_the_planted_copy_leaks_nothing(self):
        """D02's J0 rules: the folder's name and the copy's file names hold no leak word, and the defect's id and
        its fields never reach the copy."""
        defect = {"id": "fable-99", "by": "fable", "kind": "wrong default", "note": "a synthetic defect",
                  "change": [{"file": "learn/levels.json", "path": ["marks", "open"], "op": "set", "value": "shut"}]}
        solve_test.plant(defect, self.folder)
        data = self.folder / solve_test.DATA
        self.assertEqual(solve_test.leaks(data.name), [])
        self.assertEqual([p for p in data.rglob("*") if solve_test.leaks(p.name)], [])
        planted = (data / "learn" / "levels.json").read_text(encoding="utf-8")
        self.assertEqual(solve_test.leaks(planted), [])
        for field in ("fable-99", "a synthetic defect", "wrong default"):
            self.assertNotIn(field, planted)
        self.assertEqual(solve_test.leaks("Fable-1 Clean-2 PLANTED defects"), ["plant", "defect", "fable-", "clean-"])


if __name__ == "__main__":
    unittest.main()
