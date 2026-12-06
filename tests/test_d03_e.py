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


LEARN = LAB / "data" / "learn"
DESIGN = LAB / "data" / "design"
SEQUENCE = ROOT / "docs" / "progress" / "1.0" / "level-game-learning-sequence.md"
TABLE = ROOT / "docs" / "progress" / "1.0" / "command-table.json"


def load(path: Path):
    import json
    return json.loads(text(path))


def sequence_levels() -> list[dict]:
    """The levels of the learning sequence, sections 4 and 5: id, heading, skill line and the Discloses line."""
    levels = []
    for match in re.finditer(r"^### (L[VJ]\d+)\. (.+?)\n(.*?)(?=^### |^## )", text(SEQUENCE), re.S | re.M):
        level, title, body = match.groups()
        skill = " ".join(re.search(r"- \*\*Skill:\*\* (.*?)(?=\n- \*\*)", body, re.S).group(1).split())
        discloses = re.search(r"- \*\*Discloses:\*\* (.*?)(?=\n- \*\*)", body, re.S).group(1)
        levels.append({"id": level, "title": title, "skill": skill, "discloses": discloses})
    return levels


def command_ids() -> set[str]:
    """The ids the shell registers with --d02 and --sample: the table's and the three draft files'."""
    ids = {row["id"] for row in load(TABLE)["commands"]}
    for name in ("command-rows-d02.json", "command-rows-draft.json", "command-rows-d03.json"):
        for section in load(DESIGN / name).values():
            if isinstance(section, list):
                ids |= {row["id"] for row in section if isinstance(row, dict) and "id" in row}
    return ids


class LadderData(unittest.TestCase):
    """E1 (rows D03-L-03, D03-T-02): the ladder's data, word for word from the learning sequence (PV-1, PV-2)."""

    def test_the_levels_are_the_sequences_in_its_order_word_for_word(self):
        doc = load(LEARN / "levels.json")
        self.assertEqual(doc["format"], "magic600-d03-levels/1")
        self.assertEqual(set(doc), {"format", "note", "marks", "levels"})
        self.assertIn("PV-1", doc["note"])
        self.assertIn("PV-2", doc["note"])
        wanted = sequence_levels()
        self.assertEqual([level["id"] for level in doc["levels"]], [level["id"] for level in wanted])
        self.assertEqual(len(wanted), 22)
        for level, source in zip(doc["levels"], wanted):
            with self.subTest(level=level["id"]):
                self.assertEqual(set(level), {"id", "name", "card", "discloses", "fixture"})
                self.assertEqual(level["name"], source["title"].split(" (")[0])
                self.assertEqual(level["card"], source["skill"][0].upper() + source["skill"][1:])
                self.assertLessEqual(len(level["card"].split()), 50)

    def test_a_level_discloses_rows_of_its_discloses_line_and_a_shipped_layout(self):
        doc = load(LEARN / "levels.json")
        ids = command_ids()
        layouts = {space["id"] for space in load(DESIGN / "workspaces.json")["workspaces"]}
        by_id = {level["id"]: level for level in sequence_levels()}
        for level in doc["levels"]:
            with self.subTest(level=level["id"]):
                self.assertEqual(set(level["discloses"]), {"layout", "keys"})
                self.assertIn(level["discloses"]["layout"], layouts - {"gallery"})
                keys = level["discloses"]["keys"]
                self.assertEqual(len(keys), len(set(keys)))
                named = re.findall(r"`([a-z_]+(?:\.[a-z_0-9]+)+)`", by_id[level["id"]]["discloses"])
                self.assertEqual(keys, [key for key in named if key in ids])

    def test_the_marks_are_the_sequences_words(self):
        marks = load(LEARN / "levels.json")["marks"]
        self.assertEqual(marks, {"open": "open", "passed": "passed", "transferred": "transferred"})
        # The sequence names the two marks (section 3); "open" is the level's state before either.
        self.assertIn("its two marks, passed and transferred", " ".join(text(SEQUENCE).split()))

    def test_fixtures_and_progress_have_their_shape(self):
        levels = load(LEARN / "levels.json")["levels"]
        fixtures = load(LEARN / "fixtures.json")
        self.assertEqual(fixtures["format"], "magic600-d03-fixtures/1")
        self.assertEqual(set(fixtures), {"format", "note", "fixtures"})
        named = {level["fixture"]: level["id"] for level in levels if level["fixture"] is not None}
        self.assertEqual({row["id"]: row["level"] for row in fixtures["fixtures"]}, named)
        progress = load(LEARN / "progress.json")
        self.assertEqual(progress["format"], "magic600-d03-progress/1")
        self.assertEqual((progress["passed"], progress["transferred"]), ([], []))


class LadderPane(unittest.TestCase):
    """E2 (rows D03-L-03, D03-L-06; PV-1): the ladder as the Learn pane's third column, Open card and Try."""

    def test_the_card_with_its_disclosed_rows_stays_within_fifty_words(self):
        for level in load(LEARN / "levels.json")["levels"]:
            with self.subTest(level=level["id"]):
                self.assertLessEqual(len(level["card"].split()) + len(level["discloses"]["keys"]), 50)

    def test_the_pane_asks_the_host_for_the_two_draft_rows(self):
        pane = text(LAB / "app" / "Chrome" / "Ui" / "LearnPane.cs")
        self.assertIn('public const string CardRow = "learn.card.open", TryRow = "learn.level.try", TryLabel = "Try";', pane)
        self.assertIn("public event Action<string, string?>? Command;", pane)
        self.assertIn("if (model.Ladder is { } ladder) AddLadder(ladder);", pane)
        drafts = {row["id"]: row for row in load(DESIGN / "command-rows-d03.json")["commands"]}
        self.assertEqual(drafts["learn.card.open"]["label"], "Open card")
        self.assertEqual(drafts["learn.level.try"]["label"], "Try")
        for row in ("learn.card.open", "learn.level.try"):
            self.assertNotIn("key", drafts[row])
        # A control never disables or hides another: the ladder sets no Disabled and changes no row's availability.
        self.assertNotRegex(pane, r"\bDisabled\s*=")

    def test_the_rows_carry_out_only_the_ladders_rows_and_keep_no_state(self):
        rows = text(PROJECT / "D03" / "RowsE.cs")
        self.assertIn("public bool Handles(string command, string? argument) => command is LearnPane.CardRow or "
                      "LearnPane.TryRow;", rows)
        self.assertRegex(rows, r"public string\? Unavailable\(string command, string\? argument\)\s*\{\s*if \(!Handles"
                               r"\(command, argument\)\)\s*\{\s*return null;")
        # Try runs session.practice through the shell's own row path unless the views carry the practice mark.
        self.assertIn('private const string Practice = "session.practice"', rows)
        self.assertIn("ShellChrome.Run?.Invoke(Practice, null);", rows)
        self.assertIn("PracticeMark.Slot", rows)
        # No field: the class keeps no state, and it reads no file (LearnModel catches the ladder file's failures).
        self.assertNotRegex(rows, r"\n    private (?!const|static)[^(]*;")
        self.assertNotRegex(rows, r"\b(File|Directory)\.")
        help_ = text(LAB / "app" / "Chrome" / "Model" / "Help.cs")
        self.assertIn("catch (Exception error) when (error is IOException or UnauthorizedAccessException or "
                      "JsonException or FormatException", help_)

    def test_the_ladder_enables_nothing(self):
        """Rule R1: no ladder code names a command's availability, a key or a layout's vocabulary."""
        for path in (LAB / "app" / "Chrome" / "Model" / "Learn.cs", LAB / "app" / "Chrome" / "Ui" / "LearnPane.cs",
                     PROJECT / "D03" / "RowsE.cs"):
            source = text(path)
            with self.subTest(file=path.name):
                for word in ("Enable", "Unlock", "Grant", "Keymap", "AddRows", "Bind("):
                    self.assertNotIn(word, source)


if __name__ == "__main__":
    unittest.main()
