"""Private EJ orchestration. No real session or reader material."""
import contextlib
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "renderer/shell/k2_reference"))
import hidden_states as ej


class Check(unittest.TestCase):
    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.root = Path(d.name)
        self.work, self.states, self.unit = (self.root / key for key in ("private", "states", "unit"))
        for folder in (self.work, self.states, self.unit):
            folder.mkdir()
        self.runs = []
        self.success = True
        self.docs = {key: key for key in ("checker", "document", "plan", "report", "views")}
        self.facts = {"closed": "seal", "documents": self.docs}
        self.packet = {"pictures": []}

    def stub(self, args, *, capture_output, **kwargs):
        self.assertTrue(capture_output)
        out = Path(args[args.index("--out") + 1])
        if args[1] == "hidden":
            self.assertEqual(args[args.index("--seal") + 1], "checker")
            self.assertEqual(args[args.index("--closed") + 1], "seal")
            self.runs.append(args)
            if self.success:
                out.write_text(json.dumps({"done": True, "state": len(self.runs)}))
            return SimpleNamespace(returncode=0 if self.success else 1, stderr=b"sensitive")
        data = json.loads(Path(args[args.index("--handoff") + 1]).read_bytes())["ej"]
        needed = 3 - len([v for v in data["states"] if v])
        missing = [f"reader-{i}.json" for i, r in enumerate(data["readers"], 1) if r is None]
        if needed:
            missing.append(f"not covered, {needed} more states needed")
        report = {"task_judge": "EJ", "general": "Passed", "end": "finish", "facts": self.facts,
                  "missing": missing, "verdict": "Unprovable" if missing else "Passed", "reasons": []}
        out.write_text(json.dumps(report))
        return SimpleNamespace(returncode=4 if missing else 0)

    def call(self, filename):
        args = [str(self.unit), "--states", str(self.states), "--work", str(self.work), "--start", "fixture",
                "--judge", "judge", "--fixtures", "fixtures", "--out", str(self.root / filename)]
        with (patch.object(ej.handoff, "build_handoff", return_value=self.packet),
              patch.object(ej.subprocess, "run", side_effect=self.stub), contextlib.redirect_stdout(io.StringIO()) as output):
            code = ej.main(args)
        self.assertNotIn("sensitive", output.getvalue())
        return code, output.getvalue()

    def solve(self, n):
        folder = self.states / f"sensitive-{n}" / "session"
        folder.mkdir(parents=True)
        (folder / "journal").write_bytes(bytes([n]))

    def test_only_new_states_run_and_missing_parts_are_named(self):
        self.solve(2)
        self.solve(1)
        code, output = self.call("first")
        self.assertEqual(code, 4)
        for label in ("1 more", "reader-1.json", "reader-2.json"):
            self.assertIn(label, output)
        for name in ("reader-1.json", "reader-2.json"):
            (self.work / name).write_text('{"view": {}}')
        self.solve(3)
        self.assertEqual(self.call("next")[0], 0)
        self.assertEqual(len(self.runs), 3)
        self.assertEqual(self.call("next")[0], 64)

    def test_failed_run_has_no_retry(self):
        self.solve(1)
        self.success = False
        self.assertIn("no result.json", self.call("one")[1])
        self.success = True
        self.assertIn("3 more", self.call("two")[1])
        self.assertEqual(len(self.runs), 1)

    def test_missing_document_prevents_opening_states(self):
        self.solve(1)
        del self.docs["document"]
        self.assertEqual(self.call("one")[0], 4)
        self.assertFalse(self.runs)

    def test_edited_answer_is_incomplete_and_not_replaced(self):
        self.solve(1)
        self.call("first")
        result = next(self.work.glob("checks/*/result.json"))
        result.write_text('{"done":true}')
        self.assertIn("no result.json", self.call("second")[1])
        self.assertEqual(len(self.runs), 1)

    def test_never_writes_into_given_folder(self):
        self.solve(1)
        self.assertEqual(self.call("states/sensitive-1/session/verdict")[0], 4)
        self.assertFalse(self.runs)
        self.assertFalse((self.states / "sensitive-1/session/verdict").exists())


if __name__ == "__main__":
    unittest.main()
