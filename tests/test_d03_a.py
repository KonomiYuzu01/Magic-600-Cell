"""ADR-D03, track A (registry and reach): the track's static pins (build framework, part 1).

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
TRACK = "A"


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


class Seams(unittest.TestCase):
    def test_the_seam_runs_only_after_every_existing_arm_and_with_d02_on(self):
        """A0: ShellChrome consults the list once in Unavailable, just before its last arm, and once as the last case of
        ExecuteAt's switch; the list answers nothing without D02 on; the dump writes one d03 object."""
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertEqual(chrome.count("ShellRows.Answers(command, argument)"), 1)
        self.assertRegex(chrome, r"_ when ShellRows\.Answers\(command, argument\) => ShellRows\.Unavailable\(command, argument\),\s*_ => NotHere,")
        self.assertEqual(chrome.count("ShellRows.Handles(d03, argument)"), 1)
        self.assertRegex(chrome, r"case var d03 when ShellRows\.Handles\(d03, argument\): ShellRows\.Execute\(command, argument, asked\); break;\s*\}")
        self.assertRegex(chrome, r"ShellJumble\.AddRows\(registry, folder\);\s*d03Drafts = ShellRows\.AddDrafts\(registry, folder\);")
        self.assertIn("palette.DraftRows.UnionWith(d03Drafts);", chrome)
        rows = text(PROJECT / "D03" / "ShellRows.cs")
        self.assertIn("private static bool On => ShellJumble.On;", rows)
        self.assertIn("public static bool Handles(string command, string? argument) => On && ", rows)
        self.assertIn("On && (Owner(command, argument) != null || DraftIds.Contains(command))", rows)
        self.assertEqual(text(PROJECT / "D02" / "ShellJumble.cs").count("D03.ShellRows.Dump(json);"), 1)

    def test_the_draft_rows_are_staged_and_carry_no_key(self):
        """A0: command-rows-d03.json is in the staged design folder, absent from the command table and unbound."""
        import json
        rows = json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"]
        table = {row["id"] for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        keymap = text(LAB / "data" / "design" / "keymap.json")
        for row in rows:
            self.assertNotIn(row["id"], table)
            self.assertNotIn("key", row)
            self.assertNotIn(f'"{row["id"]}"', keymap)
        build = text(SHELL / "build_shell.py")
        self.assertIn('shutil.copytree(DESIGN, project / "design")', build)
        self.assertIn('shutil.copytree(LEARN, project / "learn")', build)

    def test_the_headless_lane_runs_with_one_fault(self):
        """A0: the d03-ui mode prints its pass line, and lane_d03.py has one injected fault, run from check.py."""
        lane = text(LAB / "lane_d03.py")
        self.assertIn('("d03-ui", r"LOOKLAB_D03_UI_PASS tracks=5")', lane)
        self.assertIn('("d03-ui", "d03-track-skipped")', lane)
        self.assertEqual(text(LAB / "check.py").count('"lane_d03.py"'), 1)
        self.assertIn('GD.Print($"LOOKLAB_D03_UI_PASS tracks={ran}");', text(LAB / "app" / "Entry.cs"))


# A3's focus allowlist: the sites in Chrome/Ui/ that set a control's focus mode to none, counted per file, as A0 found
# them. The list may only shrink: track A clears its own files in A3, C6 and D4 clear theirs.
FOCUS_ALLOWLIST = {
    "ChromeFrame.cs": 1,
    "CommandPalette.cs": 1,
    "DraftLine.cs": 4,
    "KeyMapPanel.cs": 2,
    "NuBand.cs": 1,
    "PanelStateBox.cs": 1,
    "ScriptWidgets.cs": 2,
    "SessionPanels.cs": 1,
    "ShortcutSheet.cs": 1,
    "SolvingSurface.cs": 1,
}


class Focus(unittest.TestCase):
    def test_focus_none_sites_only_shrink(self):
        found = {}
        for path in sorted((LAB / "app" / "Chrome" / "Ui").glob("*.cs")):
            count = text(path).count("FocusModeEnum.None")
            if count:
                found[path.name] = count
        for name, count in found.items():
            self.assertLessEqual(count, FOCUS_ALLOWLIST.get(name, 0), f"{name}: a new focus-none site; give it keyboard reach")


if __name__ == "__main__":
    unittest.main()
