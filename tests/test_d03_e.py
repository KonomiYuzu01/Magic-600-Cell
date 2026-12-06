"""ADR-D03, track E (learning and the run): the track's static pins (build framework, part 1).

Build step A0 adds this file with one pin: the track's stubs exist and are registered. The track adds its own pins here,
never to tests/test_renderer_shell.py. Standard library only.
"""
import re
import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
SHELL = ROOT / "renderer" / "shell"
PROJECT = SHELL / "project"
LAB = ROOT / "tools" / "looklab"
TRACK = "E"


def text(path: Path) -> str:
    return path.read_text(encoding="utf-8")


class Stubs(unittest.TestCase):
    def test_the_tracks_stubs_exist_and_are_registered(self):
        """A0: the track's rows, console tests, headless UI check and script sidecar exist, each registered once."""
        rows = text(PROJECT / "D03" / f"Rows{TRACK}.cs")
        self.assertRegex(rows, rf"public sealed class Rows{TRACK} : IShellRows")
        listed = re.search(r"List = new IShellRows\[\]\s*\{([^}]*)\}", text(PROJECT / "D03" / "ShellRows.cs")).group(1)
        self.assertEqual(re.findall(r"new Rows([A-E])\(\)", listed), list("ABCDE"))
        self.assertIn(f"private static IEnumerable<(string Name, Action Run)> D03{TRACK}Tests()",
                      text(LAB / "tests" / f"D03{TRACK}Tests.cs"))
        self.assertEqual(text(LAB / "tests" / "Program.cs").count(f"tests.AddRange(D03{TRACK}Tests());"), 1)
        self.assertIn(f"internal static class D03Ui{TRACK}", text(LAB / "app" / "Live" / f"D03Ui{TRACK}.cs"))
        self.assertEqual(text(LAB / "app" / "Entry.cs").count(f'("{TRACK}", Live.D03Ui{TRACK}.Run)'), 1)
        sidecar = text(SHELL / f"d03_{TRACK.lower()}.py")
        self.assertIn("def register(run) -> None:", sidecar)
        self.assertIn('D03_SIDECARS = ("d03_a", "d03_b", "d03_c", "d03_d", "d03_e")', text(SHELL / "d02_run.py"))



class LearnStaging(unittest.TestCase):
    def test_the_learn_folder_is_staged_only_when_it_exists(self):
        """A0 (integrator, 6 December 2026): build_shell.py stages tools/looklab/data/learn/ as learn/ only once the
        folder exists, so E1 creates the folder and never edits build_shell.py."""
        import tempfile
        sys.path.insert(0, str(SHELL))
        try:
            import build_shell
        finally:
            sys.path.remove(str(SHELL))
        self.assertEqual(build_shell.LEARN, ROOT / "tools" / "looklab" / "data" / "learn")
        kept = build_shell.LEARN
        try:
            with tempfile.TemporaryDirectory() as folder:
                build_shell.LEARN = Path(folder) / "learn"
                build_shell.stage(Path(folder) / "without")
                self.assertFalse((Path(folder) / "without" / "learn").exists())
                build_shell.LEARN.mkdir()
                (build_shell.LEARN / "levels.json").write_text("{}", encoding="utf-8")
                build_shell.stage(Path(folder) / "with")
                self.assertEqual((Path(folder) / "with" / "learn" / "levels.json").read_text(encoding="utf-8"), "{}")
        finally:
            build_shell.LEARN = kept

if __name__ == "__main__":
    unittest.main()
