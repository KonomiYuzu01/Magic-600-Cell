"""ADR-D03, track B (the preview and session model): the track's static pins (build framework, part 1).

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
TRACK = "B"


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


CHROME = LAB / "app" / "Chrome"
TESTS = LAB / "tests" / "D03BTests.cs"


def registered(name: str) -> bool:
    """Whether the track's console test list registers this test once."""
    return text(TESTS).count(f'("{name}", {name}),') == 1


class Releases(unittest.TestCase):
    def test_b1_previews_take_numbers_from_the_one_release_sequence(self):
        """B1, D03-P-18 (R6 J-4, N-1): a preview and its prefix recheck take a release from the session's one sequence,
        and a check result is taken only for the latest release at the current head."""
        self.assertTrue(registered("D03PreviewLateResultDiscarded"))
        session = text(CHROME / "Model" / "Session.cs")
        self.assertIn("public long Release { get; init; }", session)
        self.assertIn("public ReleaseRecord Releases { get; set; } = new();", session)
        self.assertEqual(session.count("Release = Releases.Next()"), 2)
        self.assertIn("public bool Finish(long release, PreviewCheck check, double now)", session)
        self.assertIn("p.Release != release || (Head != null && p.Head != Now)", session)


if __name__ == "__main__":
    unittest.main()
