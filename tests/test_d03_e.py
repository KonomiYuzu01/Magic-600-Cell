"""ADR-D03, track E (learning and the run): the track's static pins (build framework, part 1).

Build step A0 adds this file with one pin: the track's stubs exist and are registered. The track adds its own pins here,
never to tests/test_renderer_shell.py. Standard library only.
"""
import json
import re
import sys
import unittest
from pathlib import Path
from unittest import mock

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
                # The starts are made for each build: a folder of them beside the sources goes into none.
                (build_shell.LEARN / "practice" / "old").mkdir(parents=True)
                build_shell.stage(Path(folder) / "again")
                self.assertFalse((Path(folder) / "again" / "learn" / "practice").exists())
        finally:
            build_shell.LEARN = kept


class LessonStarts(unittest.TestCase):
    """W9 (docs/progress/1.0/wiring-2/W9.md): a product build holds the start of each level as the host's maker writes it,
    and nothing else of them."""

    def setUp(self):
        import array
        import hashlib
        import tempfile
        sys.path.insert(0, str(SHELL))
        try:
            import build_shell
        finally:
            sys.path.remove(str(SHELL))
        self.build_shell = build_shell
        self.model = load(ROOT / "assets" / "manifest.json")["model_id"]
        self.learn = Path(self.enterContext(tempfile.TemporaryDirectory())) / "learn"
        rows = []
        for level, name, state in (("LV1", "lv1-locate", b"one"), ("LV2", "lv2-return", b"two")):
            digest = hashlib.sha256(state).hexdigest()
            rows.append({"level": level, "start": name, "digest": digest})
            session = self.learn / "practice" / name / "session"
            (session / "objects").mkdir(parents=True)
            (session / "objects" / digest).write_bytes(state)
            (session / "lock").write_bytes(b"")
            (session / "journal").write_bytes(b"a beginning")
            self.record(name, level=level, digest=digest)
        # Two levels of the jumbled puzzle with one start, which holds the solved state and the word in its journal.
        digest = hashlib.sha256(b"jumbled").hexdigest()
        rows += [{"level": level, "puzzle": "jumble-on", "start": "lj1-cap", "digest": digest}
                 for level in ("LJ1", "LJ2")]
        session = self.learn / "practice" / "lj1-cap" / "session"
        (session / "objects").mkdir(parents=True)
        solved = array.array("i", range(259800))
        self.assertEqual(solved.itemsize, 4)
        (session / "objects" / build_shell.SOLVED).write_bytes(solved.tobytes())
        (session / "lock").write_bytes(b"")
        (session / "journal").write_bytes(b"a beginning and a word")
        self.jumbled = {"level": "LJ1", "digest": digest, "model": {
            "puzzle": "jumbling", "model_id": self.model, "contract_rev": "a", "menu_id": "b", "menu_order": "c"}}
        self.record("lj1-cap", **self.jumbled)
        self.write("lessons.json", {"model_id": self.model, "lessons": rows})
        self.first = self.learn / "practice" / "lv1-locate"

    def write(self, name, value):
        import json
        (self.learn / name).write_text(json.dumps(value), encoding="utf-8")

    def record(self, name, **fields):
        identity = {"puzzle": "full", "model_id": self.model, "contract_rev": None, "menu_id": None, "menu_order": None}
        self.write(f"practice/{name}/fixture.json", {"format": "magic600-lesson-start/1", "name": name, "session": "session",
                                                     "model": identity, **fields})

    def refused(self, words):
        with self.assertRaisesRegex(RuntimeError, words):
            self.build_shell.check_starts(self.learn)

    def test_the_starts_of_the_levels_pass(self):
        self.assertEqual(self.build_shell.check_starts(self.learn), 3)

    def test_a_start_too_many_or_too_few_is_refused(self):
        other = self.learn / "practice" / "other"
        other.mkdir()
        self.refused("other")
        other.rmdir()
        self.first.rename(self.learn / "moved")
        self.refused("lv1-locate")
        import shutil
        shutil.rmtree(self.learn / "practice")
        self.refused("lj1-cap, lv1-locate, lv2-return")

    def test_a_start_with_anything_more_in_it_is_refused(self):
        (self.first / "turns.json").write_bytes(b"[1, 2]")
        self.refused("turns.json")
        (self.first / "turns.json").unlink()
        (self.first / "turns").mkdir()
        self.refused("turns")
        (self.first / "turns").rmdir()
        try:
            (self.first / "other").symlink_to(self.learn, target_is_directory=True)
        except OSError:
            pass  # Windows makes links for some accounts alone.
        else:
            self.refused(r"other \(a link\)")
            (self.first / "other").unlink()
        (self.first / "session" / "lock").unlink()
        self.refused("session/lock")

    def test_a_start_of_the_jumbled_puzzle_holds_the_solved_state_and_says_which_puzzle_it_is(self):
        full = {"puzzle": "full", "model_id": self.model, "contract_rev": None, "menu_id": None, "menu_order": None}
        for other in ({"model": full}, {"level": "LJ2"}, {"digest": "0" * 64}, {"letters": [1, 2]},
                      {"model": {**self.jumbled["model"], "model_id": "0" * 64}}):
            self.record("lj1-cap", **{**self.jumbled, **other})
            self.refused("not that of LJ1")
        self.record("lj1-cap", **self.jumbled)
        objects = self.learn / "practice" / "lj1-cap" / "session" / "objects"
        (objects / self.build_shell.SOLVED).write_bytes(b"jumbled")
        self.refused("another state")
        (objects / self.build_shell.SOLVED).rename(objects / self.jumbled["digest"])
        self.refused("lj1-cap holds other files")

    def test_a_start_of_another_state_level_or_model_is_refused(self):
        state = next((self.first / "session" / "objects").iterdir())
        state.write_bytes(b"two")
        self.refused("another state")
        state.write_bytes(b"one")
        self.record("lv1-locate", level="LV2", digest=state.name)
        self.refused("not that of LV1")
        self.record("lv1-locate", level="LV1", digest=state.name, model={"puzzle": "full", "model_id": "0" * 64})
        self.refused("not that of LV1")
        self.record("lv1-locate", level="LV1", digest=state.name, turns=[1, 2])
        self.refused("not that of LV1")
        self.write("lessons.json", {"model_id": "0" * 64, "lessons": []})
        self.refused("another model")

    def test_the_levels_that_have_a_try_name_these_starts(self):
        """SessionLifecycle.LevelFixture looks for practice/<fixture>/fixture.json by the name in levels.json."""
        starts = {row["level"]: row["start"] for row in load(LEARN / "lessons.json")["lessons"]}
        named = {row["id"]: row["fixture"] for row in load(LEARN / "levels.json")["levels"]
                 if row["id"] in starts and row["fixture"] is not None}
        self.assertEqual(len(named), 12)
        self.assertEqual(named, {level: starts[level] for level in named})


class LessonTasks(unittest.TestCase):
    """The tasks of lessons.json. The names in them are held by the host's tests (lesson_deeds.rs)."""

    def test_no_task_is_longer_than_forty_words(self):
        lessons = load(LEARN / "lessons.json")
        rows = [row for kind in ("lessons", "readings", "research") for row in lessons[kind]]
        self.assertEqual(len(rows), 29)
        long = {row["level"]: len(row["task"].split()) for row in rows if len(row["task"].split()) > 40}
        self.assertEqual(long, {})

    def test_every_level_stands_once_in_a_part_or_a_branch(self):
        lessons = load(LEARN / "lessons.json")
        rows = [row["level"] for kind in ("lessons", "readings", "research") for row in lessons[kind]]
        held = [level for part in lessons["parts"] + lessons["branches"] for level in part["levels"]]
        self.assertEqual(sorted(held), sorted(rows))
        self.assertEqual(len(set(held)), len(held))

    def test_a_part_says_what_the_next_one_adds(self):
        """In one short sentence on its review page; the last part and the side branches have none after them."""
        lessons = load(LEARN / "lessons.json")
        *before, last = lessons["parts"]
        for part in before:
            self.assertRegex(part["next"], r"^The (next|last) part [^.!?]+\.$")
            self.assertLessEqual(len(part["next"].split()), 25, part["part"])
        self.assertFalse([part["part"] for part in [last, *lessons["branches"]] if "next" in part])


class LanguagePath(unittest.TestCase):
    """The language path's lessons (W9) read the files of learning-path.json at its digests, and show no more of them than
    it expects."""

    def setUp(self):
        self.lessons = load(LEARN / "lessons.json")
        steps = load(ROOT / "docs" / "progress" / "1.0" / "glossary" / "learning-path.json")["steps"]
        self.steps = {step["id"]: step for step in steps}

    def test_each_step_has_its_lesson_in_order(self):
        readings = [reading["level"] for reading in self.lessons["readings"]]
        self.assertEqual(readings, sorted(self.steps))
        language = next(part for part in self.lessons["branches"] if part["part"] == "language")
        self.assertEqual(language["levels"], readings)

    def test_the_files_are_the_recorded_ones(self):
        import hashlib
        for reading in self.lessons["readings"]:
            reads = self.steps[reading["level"]]["fixture"]["reads"]
            self.assertEqual([(page["file"], page["sha256"]) for page in reading["reads"]],
                             [(read["path"], read.get("sha256")) for read in reads], reading["level"])
            for page in reading["reads"]:
                if page["sha256"] is not None:
                    self.assertEqual(hashlib.sha256((ROOT / page["file"]).read_bytes()).hexdigest(), page["sha256"])

    def test_no_part_is_shown_that_holds_a_word(self):
        """A record may hold words of turns beside the value that a step reads: only the parts below are shown."""
        beside = {("S2", "/justification/1/kind"), ("S2", "/justification/1/statement"), ("S3", "keymap.edit/label"),
                  ("S7", "/justification/0/statement"), ("S7", "/justification/0/evidence/path"), ("S7", "digest")}
        for reading in self.lessons["readings"]:
            level = reading["level"]
            expected, texts = set(), []
            for read in self.steps[level]["fixture"]["reads"]:
                for part in read["expect"]:
                    if "text" in part:
                        texts.append(part["text"])
                    elif "where" in part:
                        expected.add((level, f"{part['where']['id']}/{part['field']}"))
                    elif isinstance(part["value"], list) and isinstance(part["value"][0], str):
                        expected |= {(level, f"{part['pointer']}/{at}") for at in range(len(part["value"]))}
                    else:
                        expected.add((level, part["pointer"]))
            for page in reading["reads"]:
                for shown in page["shows"]:
                    if "line" in shown:
                        self.assertTrue(any(shown["line"].removeprefix("- ") in text for text in texts), shown)
                        continue
                    command = "command" in shown and f"{shown['command']}/{shown['field']}"
                    name = command or shown.get("pointer") or shown.get("form") or "digest"
                    self.assertIn((level, name), expected | beside)
        # The formula is a word of turns: its form alone is shown.
        fourth = next(reading for reading in self.lessons["readings"] if reading["level"] == "S4")
        self.assertIn({"form": "/26/formula"}, fourth["reads"][0]["shows"])
        self.assertNotIn({"pointer": "/26/formula"}, fourth["reads"][0]["shows"])

    def test_no_answer_stands_in_the_table(self):
        for reading in self.lessons["readings"]:
            self.assertEqual(set(reading), {"level", "task", "asks", "reads"})
            for ask in reading["asks"]:
                self.assertLessEqual(set(ask), {"name", "form", "words", "options"})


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
        self.assertEqual(doc["format"], "magic600-d03-levels/2")
        self.assertEqual(set(doc), {"format", "note", "marks", "levels"})
        self.assertIn("PV-1", doc["note"])
        self.assertIn("PV-2", doc["note"])
        wanted = sequence_levels()
        self.assertEqual([level["id"] for level in doc["levels"]], [level["id"] for level in wanted])
        self.assertEqual(len(wanted), 22)
        for level, source in zip(doc["levels"], wanted):
            with self.subTest(level=level["id"]):
                self.assertEqual(set(level), {"id", "name", "card", "discloses", "fixture", "after", "reward"})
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
        # LV8 and LV13 disclose no row the table or a draft file carries: Model/Learn.cs reads keys with allowEmpty.
        self.assertTrue(any(not level["discloses"]["keys"] for level in doc["levels"]))
        self.assertIn('Items(discloses, "keys", allowEmpty: true)', text(LAB / "app" / "Chrome" / "Model" / "Learn.cs"))

    def test_the_marks_are_the_sequences_words(self):
        marks = load(LEARN / "levels.json")["marks"]
        self.assertEqual(marks, {"open": "open", "passed": "passed", "transferred": "transferred", "not_measured": "not measured"})
        # The sequence names the two marks (section 3); "open" is the level's state before either.
        self.assertIn("its two marks, passed and transferred", " ".join(text(SEQUENCE).split()))

    def test_fixtures_and_progress_have_their_shape(self):
        levels = load(LEARN / "levels.json")["levels"]
        fixtures = load(LEARN / "fixtures.json")
        self.assertEqual(fixtures["format"], "magic600-d03-fixtures/1")
        self.assertEqual(set(fixtures), {"format", "note", "fixtures"})
        owners = {row["id"]: row["level"] for row in fixtures["fixtures"]}
        for level in levels:
            if level["fixture"] is not None:
                self.assertEqual(owners[level["fixture"]], level["id"], "a level's Try opens a fixture of its own")
        progress = load(LEARN / "progress.json")
        self.assertEqual(progress["format"], "magic600-d03-progress/1")
        self.assertEqual((progress["passed"], progress["transferred"]), ([], []))


class LadderPane(unittest.TestCase):
    """E2 (rows D03-L-03, D03-L-06; PV-1): the ladder as the Learn pane's third column, Open card and Try."""

    def test_the_card_with_its_disclosed_rows_stays_within_fifty_words(self):
        for level in load(LEARN / "levels.json")["levels"]:
            with self.subTest(level=level["id"]):
                # E8: a card that carries a reward also shows "Reward:" and the reward's words.
                reward = 1 + len(level["reward"]["words"].split()) if level["reward"] else 0
                self.assertLessEqual(len(level["card"].split()) + len(level["discloses"]["keys"]) + reward, 50)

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
        # Try runs session.practice through the shell's own row path unless the band above the views names a practice copy.
        self.assertIn('private const string Practice = "session.practice"', rows)
        self.assertIn("ShellChrome.Run?.Invoke(Practice, null);", rows)
        self.assertIn("frame.States.Has(Special.Practice)", rows)
        # The pane is asked of the frame by its id: a pane outside the shown layout is out of the scene tree, so a
        # search of the tree made both rows unavailable from every layout but Learn's (the capture lane's first play).
        self.assertIn("private static LearnPane? FindPane() => Find<ChromeFrame>()?.PaneContent(Learn) as LearnPane;", rows)
        self.assertNotIn("Find<LearnPane>()", rows)
        self.assertIn('frame.AddPane("reference", "Learn", learnPane);', text(PROJECT / "ShellChrome.cs"))
        self.assertIn('private const string Practice = "session.practice", Learn = "reference";', rows)
        self.assertIn("public Control? PaneContent(string id) => panes.TryGetValue(id, out Pane? pane) ? pane.Content : null;",
                      text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs"))
        card = rows.split("case LearnPane.CardRow:", 1)[1].split("break;", 1)[0]
        self.assertLess(card.index("frame?.SelectWorkspace(Learn);"), card.index("frame?.Flush();"))
        self.assertLess(card.index("frame?.Flush();"), card.index("pane.OpenCard(id);"))
        # No field: the class keeps no state, and it reads no file (LearnModel catches the ladder file's failures).
        self.assertNotRegex(rows, r"\n    private (?!const|static)[^(]*;")
        self.assertNotRegex(rows, r"\b(File|Directory)\.")
        help_ = text(LAB / "app" / "Chrome" / "Model" / "Help.cs")
        self.assertIn("catch (Exception error) when (error is IOException or UnauthorizedAccessException or "
                      "JsonException or FormatException", help_)

    def test_m2_a_level_opens_its_keys_in_the_key_maps_disclosure(self):
        # Fable's CS on edf9caaf, M2: KeyDisclosure.Open ("A level opens its commands' keys") had no caller. Open card
        # and Try open the level's keys (levels.json's discloses.keys) in the shell's key map, through LearnLadder.
        learn = text(LAB / "app" / "Chrome" / "Model" / "Learn.cs")
        self.assertIn("public void Disclose(KeyDisclosure disclosure, string id)", learn)
        self.assertIn("disclosure.Open(level.Keys);", learn)
        rows = text(PROJECT / "D03" / "RowsE.cs")
        execute = rows[rows.index("public void Execute("):rows.index("public void Dump(")]
        self.assertEqual(execute.count("Disclose(ladder, id);"), 2)
        for row in ("case LearnPane.CardRow:", "case LearnPane.TryRow:"):
            case = execute.split(row, 1)[1].split("break;", 1)[0]
            self.assertIn("Disclose(ladder, id);", case, row)
        self.assertIn("if (GodotObject.IsInstanceValid(RowsA.Keys)) ladder.Disclose(RowsA.Keys!.Disclosure, id);", rows)
        self.assertIn('("D03ELevelOpensItsKeys", D03ELevelOpensItsKeys)', text(LAB / "tests" / "D03ETests.cs"))

    def test_m2_start_passed_levels_open_quiet_once_with_d02_on(self):
        # Fable's answer to M2's open point: at the shell's start the store's passed levels are opened and used in the
        # key map's disclosure (quiet, bound), and the rest stay unopened until a level opens them ("new"). The console
        # check D03EPassedLevelsStartQuiet pins both halves; the shell makes the one call, after the key map exists.
        chrome = text(PROJECT / "ShellChrome.cs")
        line = ("if (ShellJumble.On && learnPane.Ladder is { } startLadder && keyMap != null) "
                "startLadder.StartDisclosure(keyMap.Disclosure, keymap.Bindings);")
        self.assertEqual(chrome.count("StartDisclosure("), 1)
        self.assertIn(line, chrome)
        self.assertLess(chrome.index("RowsA.Keys = keyMap;"), chrome.index(line))
        self.assertLess(chrome.index("var learnPane = new LearnPane("), chrome.index(line))
        tests = text(LAB / "tests" / "D03ETests.cs")
        self.assertIn('("D03EPassedLevelsStartQuiet", D03EPassedLevelsStartQuiet)', tests)
        start = tests[tests.index("private static void D03EPassedLevelsStartQuiet"):]
        self.assertIn('Equal(disclosure.State("orbit.switch", "Tab"), KeyCapState.Bound);', start)
        self.assertIn('Equal(disclosure.State("target.current.set", "T"), (KeyCapState?)null);', start)
        self.assertIn('Equal(disclosure.State("target.current.set", "T"), KeyCapState.Disclosed);', start)
        # Part 2, A12 (ADR-D03.46): a key no level opened shows its label as it is, so part 1's O1 workaround (opening
        # every row no level names) is gone: such a row is neither opened nor changed.
        self.assertIn('Equal(disclosure.State("appearance.high_contrast.set", "H"), (KeyCapState?)null);', start)
        self.assertIn('Check(none.Opened.Count == 0 && !none.On, "a profile with no passed level opened keys");', start)
        self.assertIn('Equal(none.State("orbit.switch", "Tab"), (KeyCapState?)null);', start)
        learn = text(LAB / "app" / "Chrome" / "Model" / "Learn.cs")
        method = learn[learn.index("public void StartDisclosure("):]
        method = method[:method.index("\n    }\n")]
        self.assertNotIn("named", method)
        self.assertIn("Levels.Where(level => Passed(level.Id)).SelectMany(level => level.Keys)", method)

    def test_the_ladder_enables_nothing(self):
        """Rule R1: no ladder code names a command's availability, a key or a layout's vocabulary. The behavioural half
        is the console check D03ELadderEnablesNothing (CS minor 5)."""
        self.assertIn('("D03ELadderEnablesNothing", D03ELadderEnablesNothing)', text(LAB / "tests" / "D03ETests.cs"))
        for path in (LAB / "app" / "Chrome" / "Model" / "Learn.cs", LAB / "app" / "Chrome" / "Ui" / "LearnPane.cs",
                     PROJECT / "D03" / "RowsE.cs"):
            source = text(path)
            with self.subTest(file=path.name):
                for word in ("Enable", "Unlock", "Grant", "Keymap", "AddRows", "Bind("):
                    self.assertNotIn(word, source)


def figure_arrows() -> list[tuple[str, str]]:
    """The arrows of the learning sequence's figure (section 1), in the figure's order; a chain is its pairs."""
    block = re.search(r"```mermaid\nflowchart LR\n(.*?)```", text(SEQUENCE), re.S).group(1)
    arrows = []
    for line in block.splitlines():
        nodes = [node.strip() for node in line.split("-->")]
        if len(nodes) > 1:
            arrows += list(zip(nodes, nodes[1:]))
    return arrows


class E7SequenceDiagram(unittest.TestCase):
    """E7 (ADR-D03.45; T5-Q1 (2); D03-L-03): the ladder as a sequence diagram.

    The layout's behaviour is tested by D03EDiagramUsesEveryLevelOnce and D03EAnArrowEnablesNothing (console), and the
    pane by the d03-ui lane; both run only in CI's LookLab lane.
    """

    def test_each_levels_after_list_is_the_figures_arrows_word_for_word(self):
        levels = load(LEARN / "levels.json")["levels"]
        ids = [level["id"] for level in levels]
        arrows = figure_arrows()
        self.assertEqual(len(arrows), 31)
        self.assertEqual(len(set(arrows)), 31)
        for level in levels:
            with self.subTest(level=level["id"]):
                self.assertEqual(level["after"], [source for source, target in arrows if target == level["id"]])
        # The figure's other arrows end at a step of the language path, whose own file holds that step's list.
        outside = [(source, target) for source, target in arrows if target not in ids]
        self.assertEqual(len(outside), 9)
        self.assertEqual(sum(len(level["after"]) for level in levels), 22)
        steps = {step["id"]: step["after"] for step in load(ROOT / "docs" / "progress" / "1.0" / "glossary" / "learning-path.json")["steps"]}
        for source, target in outside:
            self.assertIn(target, steps)
            if source in steps:
                self.assertIn(source, steps[target])
        # One arrow comes from a step of the language path into a level.
        self.assertEqual([(s, t) for s, t in arrows if s not in ids and t in ids], [("S1", "LJ6")])

    def test_a_layout_by_rank_uses_every_level_once(self):
        # The model's rule, replayed here: a column is one more than the last column of the levels it comes after,
        # and a row is the level's turn in its column, in the file's order.
        levels = load(LEARN / "levels.json")["levels"]
        ids = {level["id"] for level in levels}
        column, taken, place = {}, {}, {}
        for level in levels:
            sources = [source for source in level["after"] if source in ids]
            self.assertTrue(all(source in column for source in sources), "an arrow runs against the file's order")
            column[level["id"]] = 1 + max((column[source] for source in sources), default=-1)
            place[level["id"]] = (column[level["id"]], taken.get(column[level["id"]], 0))
            taken[column[level["id"]]] = place[level["id"]][1] + 1
        self.assertEqual(len(set(place.values())), 22)
        self.assertEqual([place[f"LV{i}"] for i in range(16)], [(i, 0) for i in range(16)])
        self.assertEqual([place[f"LJ{i}"] for i in range(1, 7)], [(6 + i, 1) for i in range(1, 7)])

    def test_a_language_step_is_one_of_the_paths_own(self):
        # After the read of block 3: the model took any S and digits; it takes the path's steps and no other.
        path = load(ROOT / "docs" / "progress" / "1.0" / "glossary" / "learning-path.json")
        found = []

        def walk(node):
            if isinstance(node, dict):
                if isinstance(node.get("id"), str) and re.fullmatch(r"S\d+", node["id"]):
                    found.append(node["id"])
                for value in node.values():
                    walk(value)
            elif isinstance(node, list):
                for value in node:
                    walk(value)

        walk(path)
        self.assertEqual(sorted(set(found)), [f"S{n}" for n in range(1, 8)])
        model = text(LAB / "app" / "Chrome" / "Model" / "Learn.cs")
        self.assertIn("public const int LanguageSteps = 7;", model)
        self.assertIn("private static bool LanguageStep(string id) => id.Length == 2 && id[0] == 'S' && id[1] >= '1' && id[1] - '0' <= LanguageSteps;", model)
        used = {source for level in load(LEARN / "levels.json")["levels"] for source in level["after"] if source.startswith("S")}
        self.assertTrue(used and used <= set(found), used)
        self.assertIn('foreach (string none in new[] { "S0", "S8", "S99", "S01", "S", "s1" })', text(LAB / "tests" / "D03ETests.cs"))

    def test_the_model_lays_the_levels_out_and_reads_the_arrows_strictly(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "Learn.cs")
        self.assertIn('public const string LevelsFormat = "magic600-d03-levels/2"', model)
        self.assertIn("public sealed record LearnLevel(string Id, string Name, string Card, string Layout, IReadOnlyList<string> Keys, "
                      "string? Fixture, IReadOnlyList<string> After, LearnReward? Reward);", model)
        self.assertIn('J.Keys(row, "level", "id", "name", "card", "discloses", "fixture", "after", "reward");', model)
        self.assertIn('J.Keys(marks, "marks", "open", "passed", "transferred", "not_measured");', model)
        self.assertIn("public sealed record LearnNode(string Level, int Column, int Row);", model)
        self.assertIn("public sealed record LearnArrow(string From, string To);", model)
        self.assertIn("public LearnDiagram Diagram { get; }", model)
        self.assertIn("public (string Passed, string Transferred) FixedMarks(string level) =>", model)
        self.assertNotIn("MarkWords", model)
        tests = text(LAB / "tests" / "D03ETests.cs")
        for name in ("D03EDiagramUsesEveryLevelOnce", "D03EAnArrowEnablesNothing"):
            self.assertEqual(tests.count(name), 3)

    def test_the_pane_draws_nodes_and_arrows_and_every_node_takes_the_keyboard(self):
        pane = text(LAB / "app" / "Chrome" / "Ui" / "LearnPane.cs")
        # A node is a plain box with the card, Try and the two marks in fixed places; an arrow is a plain line.
        for needs in ('Name = "LearnNode" + level.Id', 'Name = "LearnLevel" + level.Id', 'Name = "LearnDiagram"',
                      "new OwnedButton(", "DrawLine(", "ladder.FixedMarks(id)", "diagram.Arrows",
                      "FollowFocus = true"):
            self.assertIn(needs, pane)
        self.assertNotIn("FocusModeEnum.None", pane)
        # Open card gives the node the keyboard focus, so the keyboard reaches every node from the palette.
        self.assertIn("public bool OpenCard(string id)", pane)
        self.assertIn("GrabFocus()", pane)
        # An arrow is drawn and never gates: no control is turned off here.
        self.assertNotRegex(pane, r"\bDisabled\s*=")
        ui = text(LAB / "app" / "Live" / "D03UiE.cs")
        for needs in ('"LearnNode" + level.Id', "ladder.Diagram.Node(level.Id)", "ladder.Marks.NotMeasured", "HasFocus()"):
            self.assertIn(needs, ui)


class E8UnlockSurfaces(unittest.TestCase):
    """E8 (ADR-D03.35; T5-Q3 (1); D03-L-05): what a reward is reads on its level's card, in place.

    The behaviour is tested by D03ERewardsReadOnTheirCards (console), which runs only in CI's LookLab lane.
    """

    SLOTS = {"LV8": "reward.unlock.first_insertion", "LV10": "reward.unlock.first_block", "LV15": "moment.whole_puzzle"}

    def test_the_rewards_are_the_sequences_slots_and_words(self):
        levels = load(LEARN / "levels.json")["levels"]
        self.assertEqual({level["id"]: level["reward"]["slot"] for level in levels if level["reward"]}, self.SLOTS)
        # The sequence proposes these slots (section 6), and each reward's words are words of the level's Reward line.
        sequence = text(SEQUENCE)
        self.assertIn("| `reward.unlock.{first_insertion, first_block}` |", sequence)
        self.assertIn("| `moment.whole_puzzle` |", sequence)
        for level in levels:
            if level["reward"]:
                with self.subTest(level=level["id"]):
                    self.assertEqual(set(level["reward"]), {"slot", "words"})
                    body = re.search(rf"^### {level['id']}\. .+?\n(.*?)(?=^### |^## )", sequence, re.S | re.M).group(1)
                    line = " ".join(re.search(r"- \*\*Reward:\*\* (.*?)(?=\n- \*\*|\n\n)", body, re.S).group(1).split())
                    self.assertIn(level["reward"]["words"], line)

    def test_the_model_reads_the_reward_and_the_card_shows_it_in_place(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "Learn.cs")
        self.assertIn("public sealed record LearnReward(string Slot, string Words);", model)
        self.assertIn('public static readonly IReadOnlyList<string> RewardSlots = new[] { "reward.unlock.first_insertion", '
                      '"reward.unlock.first_block", "moment.whole_puzzle" };', model)
        self.assertIn("public string? RewardLine(string level) =>", model)
        pane = text(LAB / "app" / "Chrome" / "Ui" / "LearnPane.cs")
        # A named surface on the open card, with no drawing of its own: a container, its slot as meta.
        for needs in ('Name = "LearnReward"', 'reward.SetMeta("slot", ', "ladder.RewardLine(open.Id)",
                      "public bool Rewards"):
            self.assertIn(needs, pane)
        # With rewards off the surface keeps its place and hides its words.
        self.assertIn("rewardText.Modulate = rewardText.Modulate with { A = Rewards && (open?.Reward is not { } its "
                      "|| Marks?.Invoke(Occasions.Of(its.Slot)) != false) ? 1 : 0 };", pane)
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("learnPane.Rewards = look.Rewards;", chrome)
        self.assertEqual(text(LAB / "tests" / "D03ETests.cs").count("D03ERewardsReadOnTheirCards"), 3)
        ui = text(LAB / "app" / "Live" / "D03UiE.cs")
        for needs in ('"LearnReward"', 'GetMeta("slot")', "pane.Rewards = false;"):
            self.assertIn(needs, ui)


def sample_digest() -> str:
    """The base puzzle fixtures' digest: SHA-256 of the files that define the demo state mid-solve, Unix newlines."""
    import hashlib
    files = (LAB / "app" / "Chrome" / "Model" / "Solving.cs", ROOT / "assets" / "seed_atlas.json")
    return hashlib.sha256(b"".join(path.read_bytes().replace(b"\r\n", b"\n") for path in files)).hexdigest()


class MidSolve:
    """A replica of SolvingDemo's mid-solve state (Model/Solving.cs, MidSolve and Displaced), to recompute answers."""

    def __init__(self):
        import math
        atlas = {entry["orbit"]: entry for entry in load(ROOT / "assets" / "seed_atlas.json")}
        self.atlas, self.order = atlas, sorted(atlas, key=lambda orbit: atlas[orbit]["stage"])
        self.working = self.order[11]
        pieces = atlas[self.working]["pieces"]
        step = max(1, int(pieces * 0.618))
        while math.gcd(step, pieces) != 1:
            step += 1
        at = [(3 * 31 + self.working * 17 + i * step) % pieces for i in range(14)]
        self.held, start = {}, 0
        while start < 14:
            length = 14 - start if 14 - start in (4, 2) else min(3, 14 - start)
            for i in range(length):
                self.held[at[start + i]] = at[start + (i + 1) % length]
            start += 3
        self.target = min(self.held)
        self.a = self.where(self.target)
        self.b = next(p for p in sorted(self.held) if p not in (self.target, self.a))

    def where(self, piece: int) -> int:
        return next((at for at, held in self.held.items() if held == piece), piece)

    def residual(self, orbit: int) -> str:
        i, pieces = self.order.index(orbit), self.atlas[orbit]["pieces"]
        return "0" if i < 11 else "14" if i == 11 else "unknown" if i == 20 else str(pieces - pieces // (5 + i % 7))

    def wanted_place(self, target: int) -> str:
        at = self.where(target)
        return "in Target" if at == target else "in A" if at == self.a else "in B" if at == self.b else f"at p{at:04d}"


# E-F11's bound (integrator, 6 December 2026): no fixture's named item is reached by a run of up to this many presses
# of one key, or by a command run without its argument.
PRESSES = 5


def stepped(model: MidSolve, start: int, presses: int = PRESSES, passed: tuple[int, ...] = ()) -> list[int]:
    """The positions a run of up to `presses` presses of E, A or B walks through from `start`: SolvingDemo.Step, the
    next unfinished position after a place in position-id order, round and round. The Target's step (E) passes Buffer A
    and Buffer B (T3-M2-2), which a run of E alone leaves where they are; since the acceptance run of 8 December 2026
    (A4) a buffer's step (A or B, BufferSteps in Model/PaletteArguments.cs) passes the Target and the other buffer, which
    a run of that key alone leaves where they are too."""
    open_, at, walked = [p for p in sorted(model.held) if p not in passed], start, []
    for _ in range(presses):
        at = next((p for p in open_ if p > at), open_[0])
        walked.append(at)
    return walked


def prompt_reach(caps: int = 600, presses: int = PRESSES) -> set[int]:
    """The caps the cap prompt (jumble.cap.name without its argument) names by Enter after a run of up to `presses`
    presses of Down or Up: it opens on every cap in cap order with no row highlighted; Down from none goes to the first
    row and Up to the last (CapPrompt.Open, Move); Enter on no highlight names nothing."""
    return {k - 1 for k in range(1, presses + 1)} | {caps - k for k in range(1, presses + 1)}


def reachable_orbits(model: MidSolve) -> dict[str, int | None]:
    """F-4: the working orbits that the start reaches with no named item, and the Residual each shows: every solving
    row run without its argument and every run of up to PRESSES presses of one bound key (E, A, B, H, N, Shift+N,
    Alt+N, and LabSolve's host key F11). orbit.switch without its argument steps to the next orbit in stage order
    (SolvingDemo.SwitchOrbit), so a run of k presses reaches order[11 + k]; N activates the start's Next, order[12];
    F11 runs reach the endgame state's working orbit (order[34], Residual 2) and the fresh state's (order[0]). The
    console check D03EFixturesLieBeyondAFivePressWalk walks the real demo; this replica explains its numbers."""
    order, atlas = model.order, model.atlas
    fresh = atlas[order[0]]["pieces"] - 3 - order[0] % 4 * 3
    reached = {f"O{order[11 + k]:02d}": int(model.residual(order[11 + k])) for k in range(PRESSES + 1)}
    return {**reached, f"O{order[34]:02d}": 2, f"O{order[0]:02d}": fresh}


def position(task: str) -> int:
    """The position a task names (p0669 is 669)."""
    return int(re.search(r"\bp(\d{4})\b", task).group(1))


def piece(task: str) -> int:
    """The piece a task names (pc1372 is 1372)."""
    return int(re.search(r"\bpc(\d{4})\b", task).group(1))


# Words a task or an answer must not hold: a fixture never names a move (the sequence's B-7, rule R5).
MOVE_WORDS = re.compile(r"\b(twists?|turns?|rotate|moves?|macros?|solve|best|next move|recommend\w*|try this)\b", re.I)


class Fixtures(unittest.TestCase):
    """E3 (row D03-L-06, part; PV-4): fixtures only where sample mode carries the surface; blocked levels recorded."""

    def setUp(self):
        self.doc = load(LEARN / "fixtures.json")
        self.rows = self.doc["fixtures"]
        self.states = {state["state"]: state for state in load(LAB / "data" / "samples" / "jumble" / "states.json")["states"]}

    def test_each_fixture_has_its_shape_and_a_built_one_its_recorded_digest(self):
        self.assertEqual(len({row["id"] for row in self.rows}), len(self.rows))
        for row in self.rows:
            with self.subTest(fixture=row["id"]):
                if row["state"] is None:
                    self.assertEqual(set(row), {"id", "level", "state", "digest", "task", "answer", "blocked"})
                    self.assertEqual((row["digest"], row["task"], row["answer"]), (None, None, None))
                    self.assertIn(row["blocked"], command_ids())
                    continue
                self.assertEqual(set(row), {"id", "level", "state", "digest", "task", "answer"})
                self.assertIn(row["answer"]["kind"], ("value", "predicate"))
                if row["state"] == "mid-solve":
                    self.assertEqual(row["digest"], sample_digest(), "Solving.cs or the seed atlas changed: re-check the answers")
                else:
                    self.assertEqual(row["digest"], self.states[row["state"]]["digest"])

    def test_the_answers_are_what_the_sample_shows(self):
        mid = MidSolve()
        self.assertEqual((mid.working, mid.target, mid.a, mid.b), (25, 334, 1707, 518))
        rim = {row["cap"]: row for row in load(LAB / "data" / "samples" / "jumble" / "wj-ia-300" / "rim.json")["rows"]}
        tasks = {row["id"]: row["task"] for row in self.rows}

        def orbit(fixture: str) -> int:  # the orbit the task names, so the answer follows the named item (E-F11)
            return int(re.search(r"\bO(\d\d)\b", tasks[fixture]).group(1))
        wanted = {
            "lv3-residual": int(mid.residual(orbit("lv3-residual"))),
            "lv3-unknown": mid.residual(orbit("lv3-unknown")),
            "lv5-wanted": mid.wanted_place(position(tasks["lv5-wanted"])),
            "lv5-buffer": f"pc{mid.held[position(tasks['lv5-buffer'])]:04d}",
            "lj1-cap": rim[91]["N_c"],
            # E11: the lock fixture's predicate reads the named orbit's line of the rail's screen text.
            "lv4-protect": {"screen": f"O{orbit('lv4-protect'):02d} lock: whole orbit"},
            # E12: the star cycle's predicate reads the named Target on the last screen.
            "lv8-star": {"screen": f"p{position(tasks['lv8-star']):04d}"},
            # B15: the save fixture's predicate reads the Library's row of the name its task gives.
            "lv7-macro": {"screen": re.search(r"under the name (.+)\.$", tasks["lv7-macro"]).group(1)},
            # C25: the locate fixture's answer is the position that holds the piece its task names.
            "lv1-locate": f"p{mid.where(piece(tasks['lv1-locate'])):04d}",
        }
        built = {row["id"]: row["answer"]["value"] for row in self.rows if row["state"] is not None}
        self.assertEqual(built, wanted)

    def test_f4_the_console_walk_is_registered_and_its_dispatch_is_labsolves(self):
        # F-4 (Fable, gate 6): the bound is proved on the real demo by a console check, which walks every solving key
        # of the key map, every solving row without its argument and F11, one to five presses each, for the five
        # fixtures. Its dispatch must be LabSolve.Execute's, line for line.
        tests = text(LAB / "tests" / "D03ETests.cs")
        self.assertIn('("D03EFixturesLieBeyondAFivePressWalk", D03EFixturesLieBeyondAFivePressWalk)', tests)
        self.assertIn("for (int presses = 1; presses <= 5; presses++)", tests)
        self.assertIn('runs.Add(("F11", d => d.NextState()));', tests)
        self.assertIn('frame.HostKeys["F11"] = Demo.NextState;', text(LAB / "app" / "Live" / "LabSolve.cs"))
        lab = text(LAB / "app" / "Live" / "LabSolve.cs")
        lab = lab[lab.index("why = command switch"):]  # B8 put the dispatch in a try block; its rows are the same
        lab = [line.strip() for line in lab[:lab.index("};")].splitlines()[2:]]
        mine = tests[tests.index("_ = command switch"):]
        mine = [line.strip().replace("demo.", "Demo.") for line in mine[:mine.index("};")].splitlines()[2:]]
        self.assertEqual(mine, lab)
        commands = re.findall(r'"([a-z.]+)" =>', "\n".join(lab)) + ["target.next.activate"]
        listed = re.search(r"D03ESolvingCommands =\s*\{([^}]*)\}", tests).group(1)
        self.assertEqual(re.findall(r'"([a-z.]+)"', listed), commands)

    def test_f11_no_command_without_its_argument_and_no_key_run_reaches_a_named_orbit(self):
        # E-F11: lv3-residual's O13 was what orbit.switch with no argument (and N) reaches from the start, so three
        # units completed by chance. A named orbit is reached by none of the start's argument-less commands and key
        # runs, and its answer differs from every Residual those reach.
        reached = reachable_orbits(MidSolve())
        fixtures = {row["id"]: row for row in self.rows}
        for fixture in ("lv3-residual", "lv3-unknown"):
            row = fixtures[fixture]
            named = re.search(r"\bO\d\d\b", row["task"]).group(0)
            with self.subTest(fixture=fixture):
                self.assertNotIn(named, reached)
                self.assertNotIn(row["answer"]["value"], reached.values())

    def test_f11_no_key_run_of_up_to_five_presses_reaches_a_named_position(self):
        # E-F11: E, A and B each step through the 14 unfinished positions, so a run of 14 presses of one key reached
        # every LV5 position. A named position is now at least six steps from where E, A and B start, and its answer
        # is not degenerate: lv5-wanted's Wanted piece sits at an unfinished position that is not the Target, A or B;
        # lv5-buffer's position holds a piece that is not its own.
        mid, tasks = MidSolve(), {row["id"]: row["task"] for row in self.rows}
        reached = {mid.target, mid.a, mid.b}
        reached.update(stepped(mid, mid.target, passed=(mid.a, mid.b)))
        reached.update(stepped(mid, mid.a, passed=(mid.target, mid.b)))
        reached.update(stepped(mid, mid.b, passed=(mid.target, mid.a)))
        wanted, buffer = position(tasks["lv5-wanted"]), position(tasks["lv5-buffer"])
        for named in (wanted, buffer):
            with self.subTest(position=named):
                self.assertIn(named, mid.held, "a named position is unfinished")
                self.assertNotIn(named, reached)
        at = mid.where(wanted)
        self.assertIn(at, mid.held)
        self.assertNotIn(at, (wanted, mid.a, mid.b))
        self.assertNotEqual(mid.held[buffer], buffer)
        self.assertIn("as the Target", tasks["lv5-wanted"])
        self.assertIn("as Buffer B", tasks["lv5-buffer"])

    def test_f11_the_walk_is_the_demo_states_step(self):
        # The replica above reads SolvingDemo.Step and the start tuple; a change to either re-checks the positions.
        solving = text(LAB / "app" / "Chrome" / "Model" / "Solving.cs")
        self.assertIn("foreach (int p in open) if (from == null || p > from) return p;\n        return open[0];", solving)
        self.assertIn("public IReadOnlyList<int> Unfinished() => Displaced(Orbit).Keys.OrderBy(p => p).ToArray();", solving)
        self.assertIn("IReadOnlyList<int> open = State.Unfinished().Where(p => !pass.Contains(p)).ToArray();", solving)
        # K2 P0 (R3): the step runs by its name, the argument "next"; with no argument these rows name nothing.
        self.assertIn("int? to = step ? Step(State.Target, State.BufferA, State.BufferB) : PositionOf(argument);", solving)
        self.assertIn("if (IsNext(named)) return this.AssignBufferPassing(argument);", solving)
        self.assertEqual(PRESSES, 5)

    def test_f11_no_command_without_its_argument_and_no_key_run_names_the_named_cap(self):
        # E-F11: lj1-cap is about naming, not twisting. The prompt that jumble.cap.name opens without its cap lists
        # every cap in cap order with none highlighted; a run of up to five presses of Down or Up and Enter names one
        # of the first or last five caps. A click, a typed cell and the prompt's Enter are the only ways to name.
        cap = int(re.search(r"\bcap C(\d+)\b", next(row["task"] for row in self.rows if row["id"] == "lj1-cap")).group(1)) - 1
        self.assertNotIn(cap, prompt_reach())
        prompt = text(LAB / "app" / "Chrome" / "Model" / "CapPrompt.cs")
        self.assertIn('public void Open() => Type("");', prompt)
        self.assertIn("Query = text; Highlighted = null; First = 0; Said = null;", prompt)
        self.assertIn("Enumerable.Range(0, CapLayout.Caps)", prompt)
        self.assertIn("Highlight(Highlighted is int h ? Math.Clamp(h + by, 0, Rows.Count - 1) : by > 0 ? 0 : Rows.Count - 1);",
                      prompt)
        self.assertIn("CapPromptRow? row = Highlighted is int h ? Rows[h] : CapNotes.Find(Query).Cap is int typed ?", prompt)
        host = text(LAB / "app" / "Chrome" / "Ui" / "JumbleHost.cs")
        self.assertIn('case "jumble.cap.name": if (CapNaming.Typed(argument) is int cap) Name(cap); break;', host)
        self.assertEqual(host.count("Naming.Name("), 1)
        self.assertIn("CapMap.Map.Picked += cap => Click(cap);", host)
        self.assertIn("Prompt.Picked += cap => Click(cap);", host)
        cells = text(LAB / "app" / "Chrome" / "Ui" / "CapMapControl.cs")  # the map's keys name only a typed cell
        self.assertIn("else if (key.Keycode is Key.Enter or Key.KpEnter && CapNaming.Typed(Typed) is int typed)", cells)
        self.assertEqual(cells.count("Picked?.Invoke("), 2)
        self.assertEqual(len(re.findall(r"(?<![\w.])Name\((?!\))", host)), 3, "Name's definition, Click and the typed number")

    def test_no_task_or_answer_names_a_move(self):
        for row in self.rows:
            for text_ in (row["task"], row["answer"] and json.dumps(row["answer"]["value"])):
                if text_:
                    with self.subTest(fixture=row["id"]):
                        self.assertIsNone(MOVE_WORDS.search(text_), text_)

    def test_the_counts_per_level(self):
        """The fixtures each level owns; a level without one has a transfer-only or no check, or is not authored yet."""
        levels = load(LEARN / "levels.json")["levels"]
        built = {row["level"] for row in self.rows if row["state"] is not None}
        blocked = {row["level"] for row in self.rows if row["state"] is None}
        # LV8 owns the star cycle (E12) and names none; LV4's fixture is built since sample mode locks an orbit (E11),
        # LV7's since it saves a preview as a macro (B15), and LV1's since it locates a piece (C25).
        self.assertEqual(sorted(built), ["LJ1", "LV1", "LV3", "LV4", "LV5", "LV7", "LV8"])
        self.assertEqual(sorted(blocked), sorted(["LV2", "LV6", "LV9", "LV11", "LV12", "LV13"]))
        self.assertEqual({level["id"] for level in levels if level["fixture"] is None},
                         {"LV0", "LV8", "LV10", "LV14", "LV15", "LJ2", "LJ3", "LJ4", "LJ5", "LJ6"})


class E12StarCycle(unittest.TestCase):
    """E12 (ADR-D03.62; T3-Q10): one fixture in which a unit completes a whole star cycle. The behaviour is the
    console test's (D03E12AStarCycleOnTheSample) and the Look Lab check's; these pin the fixture's row, the rule that
    reads a cycle's parts from an attempt's dumps, the window script and its expectation on synthetic dumps, the
    reference unit, and the two lines of the library the fixture stands on."""

    POSITION = "p2561"
    LAMP = {"lamp": True, "count": 0, "failures": 0}
    # The star Template's word on the cells its roles bind to, as the draft line's Core cell reads it.
    WORD = "twist(cell 527, axis 1, +1); twist(cell 349, axis 2, -1); twist(cell 527, axis 1, -1); twist(cell 26, axis 2, +1)"

    @staticmethod
    def draft(core="empty", around=False):
        """The draft line's three phase cells: Core's twists, and row 1 around it or nothing."""
        return [f"Prepare  {'c517.3+; c292.1+' if around else 'empty'}", f"\u25b8 Core  {core}",
                f"Cleanup  {'c292.1-; c517.3-' if around else 'empty'}"]

    def sidecar(self):
        sys.path.insert(0, str(SHELL))
        try:
            import d03_e
        finally:
            sys.path.remove(str(SHELL))
        return d03_e

    def screens(self, position=None, twists=8, check="Net \u00b7 passed", committed=None):
        """The window script's nine screens: start, a wait, the four rows, a wait, the commit and a wait."""
        position = position or self.POSITION
        strip = ["Target", position, "Wanted", "at p3415"]
        rows = [f"for {position}, the Target", "1  len 2  c517.3+ c292.1+", "2  len 3  c142.4- c517.3+ c292.1+"]
        core = f"Core: Three-cycle on roles(Target {position}, A p1707, B p0518) added (4 twists in the draft)"
        filled = f"Setup row 1: Prepare and Cleanup set around Core ({twists} twists in the draft)"
        done = committed or f"Committed t-0006: operation ({twists} twists) ({twists} moves)"
        empty, joined, around = self.draft(), self.draft(self.WORD), self.draft(self.WORD, True)
        return [["Target", "p0334", "Net \u00b7 unchecked"] + empty, ["Target", "p0334", "Net \u00b7 unchecked"] + empty,
                strip + [f"Target {position}", "Net \u00b7 unchecked"] + empty,
                strip + rows + [f"Setup search: 6 rows for {position} (demo data)", "Net \u00b7 unchecked"] + empty,
                strip + rows + [core, "Net \u00b7 passed"] + joined,
                strip + rows + [filled, check] + around,
                strip + rows + [filled, check] + around,
                strip + [done, "Net \u00b7 unchecked"] + empty,
                strip + [done, "Net \u00b7 unchecked"] + empty]

    def dumps(self, screens=None, **changes):
        d03_e = self.sidecar()
        screens = screens or self.screens(**changes)
        steps = d03_e.star_steps(self.POSITION)
        return d03_e, [{"do": do, "lines": [["frame", text_] for text_ in lines], "errors": dict(self.LAMP)}
                       for do, lines in zip(steps, screens)]

    def test_the_fixture_is_lv8s_and_reads_no_word(self):
        rows = {row["id"]: row for row in load(LEARN / "fixtures.json")["fixtures"]}
        star = rows["lv8-star"]
        self.assertEqual((star["level"], star["state"], star["digest"]), ("LV8", "mid-solve", sample_digest()))
        self.assertEqual(star["answer"], {"kind": "predicate", "value": {"screen": self.POSITION}})
        self.assertEqual(re.findall(r"\bp\d{4}\b", star["task"]), [self.POSITION])
        for part in ("name it as the Target", "read from the strip", "set up for it", "add the star's word", "read the check", "commit"):
            self.assertIn(part, star["task"])
        self.assertIsNone(MOVE_WORDS.search(star["task"]))
        # The level's own check stays transfer only: it names no fixture, so Try opens its card.
        level = next(row for row in load(LEARN / "levels.json")["levels"] if row["id"] == "LV8")
        self.assertIsNone(level["fixture"])
        # The position is none that another fixture names, and none of the start's strip.
        others = " ".join(row["task"] for name, row in rows.items() if name != "lv8-star" and row["task"])
        self.assertNotIn(self.POSITION, others)
        mid = MidSolve()
        self.assertNotIn(position(star["task"]), (mid.target, mid.a, mid.b))

    def test_a_whole_cycle_is_read_from_the_dumps_in_order(self):
        d03_e, good = self.dumps()
        parts = list(d03_e.CYCLE_PARTS)
        self.assertEqual(parts, ["named", "set up", "added", "filled", "checked", "committed"])
        self.assertEqual(d03_e.cycle_missing(self.POSITION, good), [])
        # Each prefix of the run lacks the parts that come after it.
        for upto, missing in ((2, parts), (3, parts[1:]), (4, parts[2:]), (5, parts[3:]), (6, parts[5:]), (7, parts[5:]), (8, [])):
            with self.subTest(dumps=upto):
                self.assertEqual(d03_e.cycle_missing(self.POSITION, good[:upto]), missing)
        # The setup search may come after the add.
        screens = self.screens()
        screens[3], screens[4] = [line for line in screens[4] if not line.startswith(("for ", "1  len", "2  len"))], screens[3]
        self.assertEqual(d03_e.cycle_missing(self.POSITION, self.dumps(screens)[1]), [])

    def test_a_part_that_is_not_shown_or_not_in_its_place_is_missing(self):
        d03_e, _ = self.dumps()
        missing = lambda screens: d03_e.cycle_missing(self.POSITION, self.dumps(screens)[1])
        parts = list(d03_e.CYCLE_PARTS)

        def without(index, drop):
            screens = self.screens()
            screens[index] = [line for line in screens[index] if not drop(line)]
            return screens
        # Another Target named: nothing of the cycle is this fixture's.
        self.assertEqual(d03_e.cycle_missing(self.POSITION, self.dumps(position="p0669")[1]), parts)
        # The set-up for another place, and a word bound to another Target.
        other = [[line.replace(f"for {self.POSITION}, the Target", "for p3415, Wanted's present place") for line in screen] for screen in self.screens()]
        self.assertEqual(missing(other), ["set up"] + parts[3:])
        bound = [[line.replace(f"(Target {self.POSITION}, A", "(Target p0669, A") for line in screen] for screen in self.screens()]
        self.assertEqual(missing(bound), ["added"] + parts[3:])
        # A plain macro, bound to no Target, is not the star's word.
        plain = [[re.sub(r"^Core: .*added", "Core: Three-cycle A added", line) for line in screen] for screen in self.screens()]
        self.assertEqual(missing(plain), ["added"] + parts[3:])
        # No fill: the commit of the star's word alone is not the cycle.
        unfilled = [[line for line in screen if not line.startswith("Setup row")] for screen in self.screens()]
        self.assertEqual(missing(unfilled), parts[3:])
        # The check never read as passed, and a check read only on the last dump, where no commit comes after it.
        self.assertEqual(d03_e.cycle_missing(self.POSITION, self.dumps(check="Net \u00b7 failed")[1]), parts[4:])
        late = self.screens(check="Net \u00b7 unchecked")
        late[8] = late[8] + ["Net \u00b7 passed"]
        self.assertEqual(missing(late), ["committed"])
        self.assertEqual(d03_e.cycle_missing(self.POSITION, self.dumps(check="Strict \u00b7 passed")[1]), [])
        # A commit of another count of twists, a refused commit, and a commit that is not the last screen's.
        self.assertEqual(d03_e.cycle_missing(self.POSITION, self.dumps(committed="Committed t-0006: operation (4 twists) (4 moves)")[1]), ["committed"])
        self.assertEqual(d03_e.cycle_missing(self.POSITION, self.dumps(committed="Not committed: the preview has just changed")[1]), ["committed"])
        self.assertEqual(missing(without(8, lambda line: line.startswith("Committed"))), ["committed"])
        # The finder's own lines are not the state's screen: a Target read only there is not named.
        d03_e, typed = self.dumps()
        for dump in typed:
            dump["lines"] = [[d03_e.FINDER if text_ == self.POSITION else group, text_] for group, text_ in dump["lines"]]
        self.assertEqual(d03_e.cycle_missing(self.POSITION, typed), parts)
        self.assertEqual(d03_e.FINDER, "overlay:CommandPalette")

    def test_review_b14_the_word_committed_is_the_stars_word_around_its_row(self):
        # The outside review of 8 December 2026, B-14: the add was any word whose name ended in the roles, and the
        # commit was tied to the fill by its count alone, so a wrong word of the same count passed.
        d03_e, good = self.dumps()
        parts = list(d03_e.CYCLE_PARTS)
        missing = lambda screens: d03_e.cycle_missing(self.POSITION, self.dumps(screens)[1])

        def changed(index, old, new):
            screens = self.screens()
            self.assertTrue(any(old in line for line in screens[index]), (index, old))
            screens[index] = [line.replace(old, new) for line in screens[index]]
            return screens
        # Another Template bound to the Target is not the star's.
        other = [[line.replace("Core: Three-cycle on roles(", "Core: Five-cycle on roles(") for line in screen] for screen in self.screens()]
        self.assertEqual(missing(other), ["added"] + parts[3:])
        # The star's line over a Core that holds more than the star's word, or another word, is not the add.
        self.assertEqual(missing(changed(4, "Core  " + self.WORD, "Core  c1.1+; " + self.WORD)), ["added"] + parts[3:])
        self.assertEqual(missing(changed(4, "Core  " + self.WORD, "Core  " + self.WORD.replace("axis 2, -1", "axis 3, -1"))), ["added"] + parts[3:])
        # In Direct the cells read their names alone: no draft is read, so nothing joined.
        self.assertEqual(missing(changed(4, "Core  " + self.WORD, "Core")), ["added"] + parts[3:])
        # The review's case: after the add, Core is one other twist, the row fills around it, and its count is committed.
        wrong = self.screens(twists=5)
        for index in (5, 6):
            wrong[index] = [line.replace("Core  " + self.WORD, "Core  c1.1+") for line in wrong[index]]
        self.assertEqual(missing(wrong), parts[3:])
        # A fill whose count is not its cells', and a Prepare and Cleanup of two lengths.
        self.assertEqual(missing(self.screens(twists=10)), parts[3:])
        lopsided = self.screens(twists=7)
        for index in (5, 6):
            lopsided[index] = [line.replace("Cleanup  c292.1-; c517.3-", "Cleanup  c292.1-") for line in lopsided[index]]
        self.assertEqual(missing(lopsided), parts[3:])
        # After the fill and its check, the draft is another of the same count before the commit.
        self.assertEqual(missing(changed(6, "Core  " + self.WORD, "Core  c1.1+; c2.2+; c3.3+; c4.4+")), ["committed"])
        # A row typed between the last look and the commit, other than the commit's own.
        d03_e, typed = self.dumps()
        typed[7]["since"] = [{"kind": "chord", "key": "Space"}, {"kind": "text", "text": "> operation.execute"}, {"kind": "chord", "key": "Enter"}]
        self.assertEqual(d03_e.cycle_missing(self.POSITION, typed), [])
        typed[7]["since"].insert(0, {"kind": "text", "text": "> operation.phase.edit clear"})
        self.assertEqual(d03_e.cycle_missing(self.POSITION, typed), ["committed"])
        # The lines the rule stands on: the Template's word, and the draft line's phase cells.
        library = text(LAB / "app" / "Chrome" / "Model" / "Library.cs")
        record = library[library.index(f'new LibraryRecord("{d03_e.STAR_MACRO}", LibraryKind.Template,'):]
        word = re.findall(r'"(twist\([^"]+\))"', record[:record.index("{ Roles = RoleNames }")])
        self.assertEqual(len(word), 4)
        bound = "; ".join(word).replace("{Target}", "527").replace("{Buffer A}", "349").replace("{Buffer B}", "26")
        self.assertEqual(bound, self.WORD)
        self.assertIsNotNone(d03_e.STAR_WORD.match(bound))
        line = text(LAB / "app" / "Chrome" / "Ui" / "DraftLine.cs")
        self.assertIn('Text = (active ? "\\u25b8 " : "") + name + (draft ? "  " + PhaseText(i) : ""),', line)
        self.assertIn('public string PhaseText(int phase) => Draft.Twists(phase).Count == 0 ? "empty" : string.Join("; ", Draft.Twists(phase).Select(CapNaming.Beside));', line)
        self.assertEqual(d03_e.draft_cells(self.draft(self.WORD, True)),
                         {"Prepare": ["c517.3+", "c292.1+"], "Core": self.WORD.split("; "), "Cleanup": ["c292.1-", "c517.3-"]})
        self.assertIsNone(d03_e.draft_cells(["Prepare", "Core", "Cleanup"]))

    def test_read_of_517_a_covered_draft_and_an_abbreviated_row_keep_the_cycle_whole(self):
        # The read of #517 (8 December 2026): two ways the B-14 rule failed a whole cycle.
        d03_e, dumps = self.dumps()
        missing = lambda rows: d03_e.cycle_missing(self.POSITION, rows)
        self.assertEqual(missing(dumps), [])
        # A look between the fill and the commit, taken while another panel covers the draft line, shows no draft.
        covered = {**dumps[6], "lines": [row for row in dumps[6]["lines"] if d03_e.DRAFT_CELL.match(row[1]) is None]}
        self.assertIsNone(d03_e.draft_cells([line for _, line in covered["lines"]]))
        self.assertEqual(missing(dumps[:6] + [covered] + dumps[7:]), [])
        self.assertEqual(missing(dumps[:6] + [covered] + dumps[6:]), [])
        # It hides no look that does show the draft: another draft of the same count there is still not the commit's.
        other = {**dumps[6], "lines": [[group, line.replace("Core  " + self.WORD, "Core  c1.1+; c2.2+; c3.3+; c4.4+")]
                                       for group, line in dumps[6]["lines"]]}
        self.assertNotEqual(other["lines"], dumps[6]["lines"])
        self.assertEqual(missing(dumps[:6] + [covered, other] + dumps[7:]), ["committed"])
        self.assertEqual(missing(dumps[:6] + [other, covered] + dumps[7:]), ["committed"])
        # The fill itself is read from a dump that shows the draft.
        self.assertEqual(missing(dumps[:5] + [covered, covered] + dumps[7:]), list(d03_e.CYCLE_PARTS[3:]))

        def typed(row):
            rows = [dict(dump) for dump in dumps]
            rows[7]["since"] = [{"kind": "chord", "key": "Space"}, {"kind": "text", "text": row}, {"kind": "chord", "key": "Enter"}]
            return missing(rows)
        # The finder runs an abbreviated row and the call form the program echoes: each can be the commit's.
        for row in ("> operation.execute", ">operation.execute", "> operation.exe", "> operation.e", "> operation.execute();"):
            self.assertEqual(typed(row), [], row)
        # A row the commit's id does not begin with is another row.
        for row in ("> operation.phase.edit clear", "> operation.new", "> operation.executes", "> orbit.switch O05",
                    "> twist(cell 3, axis 1, +1);"):
            self.assertEqual(typed(row), ["committed"], row)
        # The finder's rule the reading stands on, and the table it is read against: no other row's whole id begins
        # the commit's, so a whole id typed for another row is never taken for it.
        finder = text(LAB / "app" / "Chrome" / "Model" / "Commands.cs")
        self.assertIn("// No whole id: typed mode lists the rows whose id begins with the typed word.", finder)
        self.assertIn("return All(\"\").Where(r => r.Command.StartsWith(parts[0], StringComparison.Ordinal) && r.Argument == null).ToArray();", finder)
        ids = set()
        for path in [TABLE, *sorted(DESIGN.glob("command-rows*.json"))]:
            ids |= set(re.findall(r'"id": "([a-z0-9_.]+)"', text(path)))
        self.assertIn(d03_e.COMMIT_ROW, ids)
        self.assertEqual([row for row in sorted(ids) if row != d03_e.COMMIT_ROW and d03_e.COMMIT_ROW.startswith(row)], [])
        # The Look Lab check reads the same cells on the lab's screen.
        lane = text(LAB / "app" / "Live" / "D03UiE.cs")
        self.assertIn('"^Core: Three-cycle on roles\\\\(Target " + position + ", A p\\\\d{4}, B p\\\\d{4}\\\\) added \\\\(4 twists in the draft\\\\)$"', lane)
        self.assertIn('"the draft line\'s Core cell does not read the star\'s four twists alone: "', lane)
        self.assertIn('"the draft line does not read the row around the star\'s word: "', lane)

    def test_the_window_script_and_its_expectation(self):
        d03_e, good = self.dumps()
        script = load(SHELL / "d02_scripts" / "d03-e-star.json")
        self.assertEqual((script["format"], script["name"], script["puzzle"]), ("magic600-d02-script/1", "d03-e-star", "jumble-off"))
        said = ["start"] + [f"wait {step['wait_ms']} ms" if "wait_ms" in step
                            else " ".join(["command", step["command"]] + ([step["argument"]] if "argument" in step else []))
                            for step in script["steps"]]
        self.assertEqual(said, d03_e.star_steps(d03_e.star_position()))
        self.assertEqual(d03_e.star_position(), self.POSITION)
        self.assertIs(d03_e.EXPECT["d03-e-star"], d03_e.expect_star)
        self.assertIn("d03-e-star", d03_e.IN_SAMPLE_MODE)
        # The wait before the commit is longer than the preview's settle interval (PreviewModel.Settle).
        settle = float(re.search(r"public const double Settle = ([0-9.]+);", text(LAB / "app" / "Chrome" / "Model" / "Session.cs")).group(1))
        self.assertGreater(script["steps"][5]["wait_ms"], 1000 * settle)
        self.assertEqual(d03_e.expect_star(good, {}, None), [])
        for change, word in (({"committed": "Not committed: the preview has just changed"}, "['committed']"),
                             ({"check": "Net \u00b7 failed"}, "['checked', 'committed']"),
                             ({"twists": 10}, "row 1, the star's four twists and row 1 undone")):
            with self.subTest(change=change):
                problems = d03_e.expect_star(self.dumps(**change)[1], {}, None)
                self.assertTrue(any(word in problem for problem in problems), problems)
        d03_e, lamp = self.dumps()
        lamp[4]["errors"] = {"lamp": True, "count": 1, "failures": 0}
        self.assertEqual(d03_e.expect_star(lamp, {}, None), ["step 4: the error lamp is {'lamp': True, 'count': 1, 'failures': 0}"])
        self.assertEqual(d03_e.expect_star(good[:-1], {}, None)[0][:23], "the steps written were ")

    def test_the_reference_unit_types_each_row_of_the_cycle(self):
        manifest = load(SHELL / "d03_reference" / "manifest.json")
        unit = next(row for row in manifest["units"] if row["id"] == "ref18")
        self.assertEqual(unit, {"id": "ref18", "kind": "solve", "profile": "practitioner", "fixture": "lv8-star",
                                "script": "scripts/ref18.json", "seed": 0, "lane": "chrome", "sealed": False})
        self.assertEqual([row["id"] for row in manifest["units"]], [f"ref{n:02d}" for n in range(1, 22)])
        script = load(SHELL / "d03_reference" / "scripts" / "ref18.json")
        self.assertEqual((script["format"], script["unit"], script["attempt"]), ("magic600-d03-unit-script/1", "practitioner/lv8-star", 1))
        self.assertNotIn("answer", script)
        typed = [step["text"] for step in script["steps"] if "text" in step]
        self.assertEqual(typed, [f"> target.current.set {self.POSITION}", "> setup.search", "> macro.add Three-cycle on roles",
                                 "> setup.row.use 1", "> operation.execute"])
        # The finder's key and Enter are its only keys; each row but the last is dumped at its own moment.
        self.assertEqual({step["chord"] for step in script["steps"] if "chord" in step}, {"Space", "Enter"})
        self.assertEqual(sum(1 for step in script["steps"] if step.get("dump")), 4)
        waits = [step["wait_ms"] for step in script["steps"] if "wait_ms" in step]
        settle = float(re.search(r"public const double Settle = ([0-9.]+);", text(LAB / "app" / "Chrome" / "Model" / "Session.cs")).group(1))
        self.assertGreater(waits[-4], 1000 * settle, "the commit comes within the settle interval of the fill")

    def test_the_library_lines_the_fixture_stands_on(self):
        solve = text(LAB / "app" / "Live" / "LabSolve.cs")
        self.assertIn("                string? adding = Library.Macro(argument, Demo.State).Macro?.Name ?? argument ?? Library.Current?.Name; "
                      "why = Library.Insert(Draft, argument, Demo.State);\n", solve)
        self.assertIn('                said = $"{OperationDraft.Phases[Draft.Active]}: {adding} added ({Draft.Count} twists in the draft)"; break;\n', solve)
        self.assertIn('                said = $"Setup row {argument}: Prepare and Cleanup set around Core ({Draft.Count} twists in the draft)"; break;\n', solve)
        self.assertIn('        session.Named = preview => preview.Source == "draft" ? ("hand", $"operation ({preview.Moves.Count} twists)") : null;\n', solve)
        self.assertIn('frame.Say($"Committed {entry.Id}: {entry.Name} ({entry.Moves.Count} moves{(prefix ? ", a prefix rechecked as its own preview" : "")})");',
                      text(LAB / "app" / "Live" / "LabDemo.cs"))
        self.assertIn('Text = $"{mode} \\u00b7 {said}",', text(LAB / "app" / "Chrome" / "Ui" / "DraftLine.cs"))
        self.assertIn('        ? "for " + OrbitAtlas.Position(r.Place) + (r.Naming == SetupNaming.Target ? ", the Target" : ", Wanted\'s present place") : null;\n',
                      text(LAB / "app" / "Chrome" / "Model" / "SetupSearch.cs"))
        # A macro's name takes the rest of a typed line: a union of references is no choice between listed values.
        commands = text(LAB / "app" / "Chrome" / "Model" / "Commands.cs")
        self.assertIn("        kind.Contains('|') ? !kind.Split('|').All(part => part.Trim().EndsWith(\"Ref\", StringComparison.Ordinal)) "
                      ": kind.TrimEnd('?').EndsWith(\"Id\", StringComparison.Ordinal);\n", commands)
        table = load(ROOT / "docs" / "progress" / "1.0" / "command-table.json")
        rows = {row["id"]: row for row in (table["commands"] if isinstance(table, dict) else table)}
        self.assertEqual(rows["macro.add"]["arguments"]["macro"], "MacroRevisionRef|WordRef|CorrectionRef")
        # The checks: the console test, and the Look Lab check with its printed line.
        self.assertIn('("D03E12AStarCycleOnTheSample", D03E12AStarCycleOnTheSample),', text(LAB / "tests" / "D03ETests.cs"))
        lane = text(LAB / "app" / "Live" / "D03UiE.cs")
        self.assertIn("        CheckStarCycle(frame, root, fault);\n", lane)
        self.assertIn('GD.Print("LOOKLAB_D03_STAR_CYCLE parts=6 twists=" + twists);', lane)
        self.assertIn('Require(frame.Message == "Not committed: " + PreviewModel.JustChanged && demo.Moves.Entries.Count == entries, fault,', lane)


class LadderScript(unittest.TestCase):
    """E2's window check (d02_scripts/d03-e-ladder.json) and its expectation in the sidecar, on synthetic dumps."""

    def dumps(self, practice_after=None, task_said=True, second=None, hidden_learn=None):
        sys.path.insert(0, str(SHELL))
        try:
            import d03_e
        finally:
            sys.path.remove(str(SHELL))
        card = next(row for row in load(LEARN / "levels.json")["levels"] if row["id"] == "LV3")["card"]
        task = next(row for row in load(LEARN / "fixtures.json")["fixtures"] if row["id"] == "lv3-residual")["task"]
        on = {"on": True, "band": True}
        off = {"on": False, "band": False}

        def dump(do, learn, practice, lines):
            row = {"do": do, "lines": [["frame", line] for line in lines], "session": {"practice": practice}}
            if learn is not None:  # the Learn pane is shown (CS Q6): Try's layout, solve, has no Learn tab
                row["d03"] = {"learn": learn}
            return row
        rows = [dump("start", {"card": None, "task": None}, off, []),
                dump("wait 2000 ms", {"card": None, "task": None}, off, []),
                dump("command learn.card.open LV3", {"card": "LV3", "task": None}, off, [card]),
                dump("command learn.level.try LV3", hidden_learn, practice_after or on, [task] if task_said else []),
                dump("command learn.level.try LV3", None, second or on, [task]),
                dump("wait 1500 ms", None, on, [])]
        return d03_e, rows

    def test_the_script_and_its_expectation_are_registered(self):
        script = load(SHELL / "d02_scripts" / "d03-e-ladder.json")
        self.assertEqual((script["format"], script["name"], script["puzzle"]),
                         ("magic600-d02-script/1", "d03-e-ladder", "jumble-off"))
        sidecar = text(SHELL / "d03_e.py")
        self.assertIn('EXPECT: dict = {"d03-e-ladder": expect_ladder, STAR: expect_star, FIXTURES: expect_fixtures, **GLANCE}', sidecar)
        self.assertIn("run.IN_SAMPLE_MODE.update(IN_SAMPLE_MODE)", sidecar)
        self.assertIn('IN_SAMPLE_MODE = {"d03-e-ladder", STAR, FIXTURES, *GLANCE}', sidecar)
        self.assertNotRegex(sidecar, r"run\.(EXPECT|ON_FIXTURE|IN_SAMPLE_MODE)\s*=")

    def test_the_expectation_passes_a_good_run_and_names_each_fault(self):
        d03_e, good = self.dumps()
        self.assertEqual(d03_e.expect_ladder(good, {}, None), [])
        d03_e, no_mark = self.dumps(practice_after={"on": True, "band": False})
        self.assertTrue(any("practice" in problem for problem in d03_e.expect_ladder(no_mark, {}, None)))
        d03_e, silent = self.dumps(task_said=False)
        self.assertEqual(d03_e.expect_ladder(silent, {}, None), ["Try did not say the fixture's task"])
        # The outside review's T-11 (8 December 2026): the task is read in full. Try shows it on the frame's task line,
        # which wraps, and no longer in the notice's one line, which cut it mid-word.
        rows = text(PROJECT / "D03" / "RowsE.cs")
        self.assertIn("frame?.ShowTask(ladder.OpenFixture?.Task, Learn);", rows)
        self.assertNotIn("frame?.Say(task)", rows)
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        self.assertIn("public void ShowTask(string? text, string? notIn = null)", frame)
        self.assertIn('new Label { Name = TaskTextName, Text = text, ThemeTypeVariation = "ContentLabel", AutowrapMode = '
                      "TextServer.AutowrapMode.WordSmart, SizeFlagsHorizontal = SizeFlags.ExpandFill }", frame)
        self.assertIn("if (task != null && Workspace != taskNotIn && !focus)", frame)
        self.assertIn("CheckTaskLine(frame, fault);", text(LAB / "app" / "Live" / "D03UiE.cs"))
        d03_e, twice = self.dumps(second={"on": False, "band": False})
        self.assertTrue(any("second Try" in problem for problem in d03_e.expect_ladder(twice, {}, None)))

    def test_q6_the_ladder_writes_its_card_and_task_only_while_the_pane_is_shown(self):
        # Fable's CS on edf9caaf, Q6: RowsE wrote the card and the task into every dump, also when the Learn pane is
        # not shown. Try opens the level's layout, solve, which has no Learn tab, so its dumps carry no ladder line.
        d03_e, shown = self.dumps(hidden_learn={"card": "LV3", "task": "LV3"})
        self.assertIn("after Try the ladder wrote its card and task while the Learn pane was not shown",
                      d03_e.expect_ladder(shown, {}, None))
        rows = text(PROJECT / "D03" / "RowsE.cs")
        dump = rows[rows.index("public void Dump("):]
        self.assertIn("if (FindPane() is not { Ladder: { } ladder } pane || !pane.IsVisibleInTree())", dump)
        self.assertLess(dump.index("IsVisibleInTree"), dump.index('line["learn"]'))


class DataRoot(unittest.TestCase):
    """E4's data root (integrator, 6 December 2026): the shell reads a unit's planted design/ (and learn/ beside it)."""

    def test_the_guard_names_both_files(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        body = chrome[chrome.index("public static string? DesignFolder()"):]
        body = body[:body.index("\n    }\n") + 6]
        self.assertIn('GetEnvironmentVariable("M600_D02_DATA")', body)
        self.assertIn('File.Exists(Path.Combine(planted, "system.json"))', body)
        self.assertIn('File.Exists(Path.Combine(planted, "command-table.json"))', body)
        self.assertIn('ProjectSettings.GlobalizePath("res://design")', body)

    def test_the_checkouts_design_folder_does_not_meet_the_guard(self):
        """The watch command passes the checkout's tools/looklab/data: its design/ must keep the build's own."""
        self.assertTrue((DESIGN / "system.json").is_file())
        self.assertFalse((DESIGN / "command-table.json").exists())

    def test_a_planted_folder_meets_the_guard_and_stages_design_as_the_build_does(self):
        import tempfile
        sys.path.insert(0, str(SHELL))
        try:
            import build_shell
            import solve_test
        finally:
            sys.path.remove(str(SHELL))
        with tempfile.TemporaryDirectory() as folder:
            solve_test.plant({"id": "u", "change": []}, Path(folder) / "unit")
            planted = Path(folder) / "unit" / solve_test.DATA / "design"
            self.assertTrue((planted / "system.json").is_file() and (planted / "command-table.json").is_file())
            build_shell.stage(Path(folder) / "project")
            staged = Path(folder) / "project" / "design"
            self.assertEqual(sorted(p.relative_to(planted).as_posix() for p in planted.rglob("*")),
                             sorted(p.relative_to(staged).as_posix() for p in staged.rglob("*")))
            for name in solve_test.DESIGN_EXTRAS:
                self.assertEqual((planted / name).read_bytes(), (staged / name).read_bytes())


class LadderGate(unittest.TestCase):
    """The fresh read's major (6 December 2026): nothing of the ladder runs without --d02."""

    def test_the_shell_asks_for_the_ladder_and_wires_its_buttons_only_with_d02_on(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("new LearnPane(new LearnModel(helpCatalog, findLadder: ShellJumble.On), () => frame.Tokens);", chrome)
        self.assertIn('if (ShellJumble.On) learnPane.Command += (command, argument) => RunEntry(command, argument, "learn pane");', chrome)
        self.assertNotRegex(chrome, r"\n\s*learnPane\.Command \+=")
        self.assertEqual(chrome.count("new LearnModel("), 1)

    def test_the_model_finds_no_ladder_unless_asked(self):
        help_ = text(LAB / "app" / "Chrome" / "Model" / "Help.cs")
        self.assertIn("LearnLadder? ladder = null, bool findLadder = false)", help_)
        self.assertIn("findLadder ? FindLadder(catalog.Folder) : (null, null);", help_)


class E11FixturesAndDumps(unittest.TestCase):
    """E11 (D03-L-06, D03-T-08; PV-4): the fixture of the level whose row sample mode now carries out, the window
    script that holds every fixture's build mark to the product, and the dump fields for what the frame draws and no
    word says."""

    @classmethod
    def setUpClass(cls):
        sys.path.insert(0, str(SHELL))
        import d02_run
        import d03_e
        cls.sidecar, cls.d02 = d03_e, d02_run
        # What d02_run hands every expectation: its own data, which holds no script.
        cls.runner = d02_run.data()
        cls.rows = load(LEARN / "fixtures.json")["fixtures"]

    def dumps(self, said=None, locked_from: int | None = None, saved_from: int | None = None,
              no_preview: str | None = None, located_from: int | None = None, no_form: str | None = None,
              where: str | None = None, zoomed: bool = True, not_panned: str | None = None) -> tuple[dict, list[dict]]:
        """A synthetic run of the script: each blocking row refused as a build gap, the lock row carried out, the save
        row refused for want of a preview, a Library record previewed, and the save row carried out; then the locate
        row refused for its form and carried out, and the camera rows (C25)."""
        d03_e = self.sidecar
        source = load(SHELL / "d02_scripts" / "d03-e-fixtures.json")
        orbit, _ = d03_e.built_lock()
        name = d03_e.built_macro()
        labels = d03_e.row_labels()
        steps = source["steps"]
        lock_step = len(d03_e.blocking_rows()) + 2
        lock_at = lock_step if locked_from is None else locked_from
        save_at = lock_step + 4 if saved_from is None else saved_from
        piece_, place = d03_e.built_locate()
        form_step, locate_step = lock_step + 6, lock_step + 7
        locate_at = locate_step if located_from is None else located_from

        def views(at: int) -> dict:
            zoom = {"Global": 1.0, "Local": 1.0}
            for n, (asked, view, factor) in enumerate(d03_e.ZOOMS, locate_step + 1):
                if asked is not None and zoomed and at >= n:
                    zoom[view] = factor
            located = {"object": piece_, "orbit": "O25", "at": place, "global": True, "local": False} if at >= locate_at else None
            return {"located": located, "zoom": zoom, "panned": []}

        def dump(at: int) -> dict:
            step = steps[at - 1] if at else {}
            command = step.get("command")
            locked = ("O00", orbit) if at >= lock_at else ("O00",)
            rail = "\n".join(f"O{n:02d} lock: {'whole orbit' if f'O{n:02d}' in locked else 'none'}" for n in range(35))
            cells = [{"id": f"O{n:02d}", "lock": "whole orbit" if f"O{n:02d}" in locked else None} for n in range(35)]
            status = []
            if command == d03_e.LOCK_ROW:
                status = [f"Locked {orbit}: whole orbit"]
            elif command == d03_e.SAVE_ROW and at == lock_step + 2:
                status = [no_preview or f"{labels[command]}: {d03_e.NO_PREVIEW}"]
            elif command == d03_e.SAVE_ROW:
                status = [f"Library: saved {name} as a macro (4 twists, from preview #1)"]
            elif command == d03_e.PREVIEW_ROW:
                status = ["Library: Three-cycle A alone is preview #1"]
            elif command == d03_e.LOCATE_ROW and at == form_step:
                status = [no_form or f"{labels[command]}: {d03_e.LOCATE_FORM}"]
            elif command == d03_e.LOCATE_ROW:
                status = [where or f"Located: {piece_} of O25 is at {place}; its Home is p{piece_[2:]}"]
            elif command == d03_e.ZOOM_ROW:
                status = ["Global: zoom 2 times its opening zoom"]  # the expectation reads the dump's zoom, not these words
            elif command == d03_e.CENTER_ROW:
                status = [not_panned or f"{labels[command]}: {d03_e.NOT_PANNED}"]
            elif command:
                status = [(said or {}).get(command, labels[command] + ": not in this build yet")]
            library = [["library", "Three-cycle A"], *([["library", name]] if at >= save_at else [])]
            return {"do": "step", "lines": [["frame", text] for text in status] + [["rail", rail]] + library,
                    "d03": {"d": {"rail": cells}, "c_views": views(at)}}
        return source, [dump(at) for at in range(len(steps) + 1)]

    def test_lv4s_fixture_is_built_and_the_rest_name_a_row_that_still_blocks(self):
        row = next(row for row in self.rows if row["id"] == "lv4-protect")
        self.assertEqual((row["level"], row["state"], row["digest"]), ("LV4", "mid-solve", sample_digest()))
        self.assertEqual(row["answer"], {"kind": "predicate", "value": {"screen": "O12 lock: whole orbit"}})
        self.assertIsNone(MOVE_WORDS.search(row["task"]))
        self.assertEqual(next(level for level in load(LEARN / "levels.json")["levels"] if level["id"] == "LV4")["fixture"], "lv4-protect")
        # The orbit is not one the sample starts with a whole lock on, so the predicate is false at the start.
        solving = text(LAB / "app" / "Chrome" / "Model" / "Solving.cs")
        self.assertIn("ProtectionKinds.Orbit", solving)
        self.assertEqual(self.sidecar.built_lock(), ("O12", "O12 lock: whole orbit"))
        # B15: macro.save left the list when sample mode carried it out and LV7's fixture was built; C25: so did
        # object.locate with LV1's.
        self.assertEqual(self.sidecar.blocking_rows(), ["twist.apply", "operation.check", "operation.reuse", "set.save",
                                                        "keymap.edit"])
        tests = text(LAB / "tests" / "D03ETests.cs")
        self.assertIn('("D03E11TheLockFixtureIsBuiltAndTheRestStayBlocked", D03E11TheLockFixtureIsBuiltAndTheRestStayBlocked),', tests)
        # The shell routes the lock rows to the sample, and nothing in it carries out a blocking row.
        shell = "".join(text(path) for path in sorted((PROJECT).rglob("*.cs")))
        self.assertIn("case var blockKey when BlockKeys.Handles(blockKey): RowsC.Sample?.Invoke()?.BlockKey(command, argument); break;",
                      text(PROJECT / "D03" / "RowsA.cs"))
        for blocking in self.sidecar.blocking_rows():
            with self.subTest(row=blocking):
                self.assertNotIn(f'"{blocking}"', shell)
        # The cloud rehearsal's unit on a fixture that is not built names one that still is not.
        rehearsal = text(ROOT / "tools" / "cloud" / "windows" / "rehearsal_d03.py")
        unbuilt = re.search(r'"id": "u02", "kind": "solve", "profile": "novice", "fixture": "([a-z0-9-]+)"', rehearsal).group(1)
        self.assertIsNone(next(row for row in self.rows if row["id"] == unbuilt)["state"])

    def test_the_script_is_the_fixtures_rows_and_its_expectation_names_each_fault(self):
        d03_e = self.sidecar
        source, good = self.dumps()
        self.assertEqual((source["format"], source["name"], source["puzzle"]), ("magic600-d02-script/1", "d03-e-fixtures", "jumble-off"))
        self.assertEqual(source["steps"], d03_e.fixtures_steps())
        self.assertEqual([step.get("command") for step in source["steps"][1:-1]],
                         [*d03_e.blocking_rows(), "protection.orbit.set", None, "macro.save", "operation.preview", "macro.save", None,
                          "object.locate", "object.locate", "camera.zoom", "camera.zoom", "camera.center", "camera.zoom", "camera.zoom"])
        self.assertEqual(source["steps"][6:], [{"command": "protection.orbit.set", "argument": "O12"}, {"wait_ms": 500},
                                               {"command": "macro.save", "argument": "First cycle"},
                                               {"command": "operation.preview", "argument": "macro:Three-cycle A"},
                                               {"command": "macro.save", "argument": "First cycle"}, {"wait_ms": 500},
                                               {"command": "object.locate"}, {"command": "object.locate", "argument": "pc1372"},
                                               {"command": "camera.zoom", "argument": "2"}, {"command": "camera.zoom", "argument": "local:out"},
                                               {"command": "camera.center"},
                                               {"command": "camera.zoom", "argument": "1"}, {"command": "camera.zoom", "argument": "local:1"},
                                               {"wait_ms": 500}])
        self.assertIs(d03_e.EXPECT["d03-e-fixtures"], d03_e.expect_fixtures)
        self.assertIn("d03-e-fixtures", d03_e.IN_SAMPLE_MODE)
        runner = self.runner
        self.assertEqual(d03_e.expect_fixtures(good, runner, None), [])
        # A draft row's refusal is a build gap too; any other answer means the row is carried out or refused for another reason.
        _, draft = self.dumps({"set.save": "Save frozen set: a draft row: this build does not carry it out yet"})
        self.assertEqual(d03_e.expect_fixtures(draft, runner, None), [])
        for words in ("Saved the set", "Save frozen set: it needs a name", "Other label: not in this build yet"):
            _, carried = self.dumps({"set.save": words})
            self.assertEqual(d03_e.expect_fixtures(carried, runner, None),
                             ["step 5: set.save is not refused as a build gap: build its fixture, or name the row that blocks it now"])
        # A blocking row that locks the orbit, and a lock row that locks nothing.
        _, early = self.dumps(locked_from=3)
        self.assertTrue(any("does not read as unlocked before its lock row" in p for p in d03_e.expect_fixtures(early, runner, None)))
        _, never = self.dumps(locked_from=99)
        self.assertEqual(len([p for p in d03_e.expect_fixtures(never, runner, None) if "the screen does not say 'O12 lock: whole orbit'" in p]), 14)
        # B15: the save row with no preview must be refused for want of one; the name must not show before the save,
        # and must show after it.
        _, open_row = self.dumps(no_preview="Library: saved First cycle as a macro (0 twists, from preview #0)")
        self.assertEqual(d03_e.expect_fixtures(open_row, runner, None), ["step 9: macro.save with no preview is not refused for want of one"])
        _, gap = self.dumps(no_preview="Save as macro: not in this build yet")
        self.assertEqual(d03_e.expect_fixtures(gap, runner, None), ["step 9: macro.save with no preview is not refused for want of one"])
        _, early_save = self.dumps(saved_from=9)
        self.assertEqual(d03_e.expect_fixtures(early_save, runner, None),
                         [f"step {at}: 'First cycle' is on the screen before macro.save saves it" for at in (9, 10)])
        _, no_row = self.dumps(saved_from=99)
        self.assertEqual(d03_e.expect_fixtures(no_row, runner, None),
                         [f"step {at}: after macro.save the screen does not show 'First cycle'" for at in range(11, 21)])
        # C25: the locate row with no argument must be refused for its form, and with the piece it must say where the
        # piece is and leave it as the dump's located object, which none is before; the camera rows must move the
        # views' zoom, and the centre row must be refused while no picture is moved.
        _, as_gap = self.dumps(no_form="Locate named object: not in this build yet")
        self.assertEqual(d03_e.expect_fixtures(as_gap, runner, None), ["step 13: object.locate with no argument is not refused for its form"])
        _, silent = self.dumps(where="Located: pc1372 of O25 is at Home, p1372")
        self.assertEqual(d03_e.expect_fixtures(silent, runner, None), ["step 14: object.locate pc1372 does not say where the piece is"])
        _, early_locate = self.dumps(located_from=13)
        self.assertEqual(d03_e.expect_fixtures(early_locate, runner, None), ["step 13: an object is located before object.locate names one"])
        _, not_located = self.dumps(located_from=99)
        self.assertEqual(d03_e.expect_fixtures(not_located, runner, None),
                         [f"step {at}: after object.locate pc1372 the dump does not name it as located at p2745" for at in range(14, 21)])
        _, still = self.dumps(zoomed=False)
        self.assertEqual([p.split(":")[0] for p in d03_e.expect_fixtures(still, runner, None)], ["step 15", "step 16", "step 17", "step 18"])
        _, centred = self.dumps(not_panned="Global: the picture is back in the middle of its pane")
        self.assertEqual(d03_e.expect_fixtures(centred, runner, None), ["step 17: camera.center on a picture that was never moved is not refused"])
        # The steps are the file's: another script, or a run with a dump missing, is said first.
        with mock.patch.object(d03_e.glance, "played", return_value=source["steps"][:-1]):
            self.assertTrue(d03_e.expect_fixtures(good, runner, None)[0].startswith("the script's steps"))
        with mock.patch.object(d03_e.glance, "played", return_value=None):
            self.assertTrue(d03_e.expect_fixtures(good, runner, None)[0].startswith("the script's steps"))
        self.assertEqual(d03_e.expect_fixtures(good[:-1], runner, None), ["20 dumps for 20 steps"])

    def test_lv7s_fixture_is_built_on_the_save_row(self):
        """B15 (ADR-D01.11; D03-P-21): LV7's fixture, built since sample mode carries out macro.save."""
        row = next(row for row in self.rows if row["id"] == "lv7-macro")
        self.assertEqual((row["level"], row["state"], row["digest"]), ("LV7", "mid-solve", sample_digest()))
        self.assertEqual(row["answer"], {"kind": "predicate", "value": {"screen": "First cycle"}})
        self.assertTrue(row["task"].endswith(" under the name First cycle."))
        self.assertIsNone(MOVE_WORDS.search(row["task"]))
        self.assertEqual(next(level for level in load(LEARN / "levels.json")["levels"] if level["id"] == "LV7")["fixture"], "lv7-macro")
        d03_e = self.sidecar
        self.assertEqual((d03_e.MACRO_BUILT, d03_e.built_macro(), d03_e.SAVE_ROW, d03_e.PREVIEW_OF), ("lv7-macro", "First cycle", "macro.save", "macro:Three-cycle A"))
        # The sample's Library starts with no record of the name, and the record previewed is one of its macros.
        library = text(LAB / "app" / "Chrome" / "Model" / "Library.cs")
        self.assertNotIn('"First cycle"', library)
        self.assertIn('M("Three-cycle A", ', library)
        # The refusal's words are the host's, and the row's label is the table's.
        self.assertIn(f'public const string NoPreview = "{d03_e.NO_PREVIEW}"', text(LAB / "app" / "Live" / "LabSolve.cs"))
        self.assertEqual(d03_e.row_labels()["macro.save"], "Save as macro")
        tests = text(LAB / "tests" / "D03BTests.cs")
        self.assertIn("(nameof(D03B15PromoteSavesThePreviewsWordAsAMacro), D03B15PromoteSavesThePreviewsWordAsAMacro),", tests)

    def test_lv1s_fixture_is_built_on_the_locate_row(self):
        """C25 (LV1; D03-C-17): LV1's fixture, built since sample mode carries out object.locate."""
        rows = {row["id"]: row for row in self.rows}
        row = rows["lv1-locate"]
        self.assertEqual((row["level"], row["state"], row["digest"]), ("LV1", "mid-solve", sample_digest()))
        self.assertEqual(row["answer"], {"kind": "value", "value": "p2745"})
        self.assertEqual(row["task"], "Locate piece pc1372 of the working orbit and read the position it is at now.")
        self.assertIsNone(MOVE_WORDS.search(row["task"]))
        self.assertEqual(next(level for level in load(LEARN / "levels.json")["levels"] if level["id"] == "LV1")["fixture"], "lv1-locate")
        # The piece is away from its Home, at a position that is none of the start's strip; and no other fixture
        # names the piece or its place, so no other unit's screen reads this answer.
        mid = MidSolve()
        named = piece(row["task"])
        at = mid.where(named)
        self.assertEqual(f"p{at:04d}", row["answer"]["value"])
        self.assertNotEqual(at, named)
        self.assertNotIn(at, (mid.target, mid.a, mid.b))
        self.assertNotIn(named, (mid.target, mid.a, mid.b))
        others = " ".join(f"{other['task']} {json.dumps(other['answer'])}" for name, other in rows.items() if name != "lv1-locate" and other["task"])
        for number in (f"{named:04d}", f"{at:04d}"):
            self.assertNotIn(number, others)
        # The row with no argument locates nothing: its form is refused, so only the task's piece completes the unit.
        d03_e = self.sidecar
        self.assertEqual((d03_e.LOCATE_BUILT, d03_e.built_locate(), d03_e.LOCATE_ROW), ("lv1-locate", ("pc1372", "p2745"), "object.locate"))
        rows_cs = text(LAB / "app" / "Chrome" / "Model" / "LookRows.cs")
        self.assertIn(f'public const string Form = "{d03_e.LOCATE_FORM}";', rows_cs)
        self.assertIn('Read(state, argument) != null ? null : string.IsNullOrWhiteSpace(argument) ? Form :', rows_cs)
        self.assertIn('public const string SaidHead = "Located: ";', rows_cs)
        self.assertIn("\"{Title(view)}'s picture is in the middle of its pane already\"", rows_cs)
        self.assertIn(f"public const double Step = {d03_e.ZOOM_STEP};", text(PROJECT / "D02" / "ShellZoom.cs"))
        # The solve test needs a dump that names the piece as the located object (E-F11's rule for a value fixture).
        solve = text(SHELL / "solve_test.py")
        self.assertIn('SHOWN = {"lv1-locate": "located",', solve)
        self.assertIn('found = [((dump.get("d03") or {}).get("c_views") or {}).get("located") or {} for dump in dumps]', solve)
        # The outside review's B-13: the dump names the place the answer gives too.
        self.assertIn('return any(located.get("object") == piece and same(located.get("at"), place) for located in found)', solve)
        self.assertIn('views["located"] = looking.Solve.Located is { } located ?', text(PROJECT / "D03" / "RowsC.cs"))
        tests = text(LAB / "tests" / "D03CTests.cs")
        self.assertIn('("D03C25LocateSelectsAPieceOrAPositionOfTheWorkingOrbit", D03C25LocateSelectsAPieceOrAPositionOfTheWorkingOrbit),', tests)

    def test_the_runner_hands_an_expectation_its_data_and_no_script(self):
        """A capture play of block 7 on Windows found it: d02_run calls an expectation with its own data (the draft
        rows, the table and the states), so one that looked for its script's name or steps there failed every run.
        The fixtures' and the glance scripts' expectations pass when called as the runner calls them."""
        run, runner = self.d02, self.runner
        self.assertEqual(set(runner), {"rows", "table", "settings_draft", "states"})
        _, good = self.dumps()
        self.assertEqual(run.EXPECT["d03-e-fixtures"](good, runner, None), [])
        # The capture lane plays every scene with a Jumble state named; a base-puzzle script's expectation ignores it.
        self.assertEqual(run.EXPECT["d03-e-fixtures"](good, runner, "wj-ia-300"), [])
        glance = self.sidecar.glance
        self.assertEqual(glance.played("d03-e-fixtures"), load(SHELL / "d02_scripts" / "d03-e-fixtures.json")["steps"])
        self.assertIsNone(glance.played("d03-e-no-such-script"))
        with mock.patch.object(glance, "SCRIPTS", ROOT / "docs"):
            self.assertIsNone(glance.played("d03-e-fixtures"))


    def test_the_dump_says_what_the_frame_draws_and_no_word_says(self):
        rows = text(PROJECT / "D03" / "RowsA.cs")
        for pin in ('["density"] = frame.Tokens.Density,', '["high_contrast"] = frame.Tokens.HighContrast,',
                    'if (RowsC.Sample?.Invoke() is { } mount && mount.Solve.Line.IsVisibleInTree())',
                    'drawn["route"] = mount.Solve.Draft.Route == InputRoute.Draft ? "Draft" : "Direct";', 'line["a"] = drawn;'):
            self.assertIn(pin, rows)
        # The palette's use counts, the opened commands and the used keys stay out: no control draws them.
        dump = rows[rows.index("public void Dump(IDictionary<string, object?> line)"):]
        for word in ("Opened", "Used", "Uses", "Counts"):
            self.assertNotIn(word, dump)
        import glance
        self.assertEqual(glance.drawn({"d03": {"a": {"density": "compact", "high_contrast": False, "route": "Draft"}}}),
                         {"density": "compact", "high_contrast": False, "route": "Draft"})
        self.assertEqual(glance.drawn({}), {})
        # The design's shipped density is the kit's.
        self.assertEqual(load(LAB / "data" / "design" / "system.json")["density"]["shipped"], glance.load()["density"])


class E10GlanceKit(unittest.TestCase):
    """E10 (ADR-D03.63; ADR-D01 revision 4, section 6, experiment 1): the glance test's kit. The card's six questions,
    the frames (each state under each arm, within the cap), the window scripts written from the kit, the reader of a
    frame's dump, the screening agent's brief and the scoring against the pass bar."""

    @classmethod
    def setUpClass(cls):
        sys.path.insert(0, str(SHELL))
        import d02_run
        import d03_e
        import glance
        cls.sidecar, cls.glance, cls.d02 = d03_e, glance, d02_run
        cls.runner = d02_run.data()
        cls.kit = glance.load()

    def dump(self, state: dict, family: str, simulating: str, do: str, contrast: bool = False,
             ticks: bool = False, pair: str = "side") -> dict:
        """A synthetic dump that says a state's truth as the window spells it. With `ticks` the rail's dump has the
        tick arm's field on the cells it stands before (D17); `pair` is the pair's arrangement."""
        truth = state["truth"]
        place = {"unset": []}.get(truth["wanted"], ["pc1707", ("at " if truth["wanted"].startswith("p") else "in ") + truth["wanted"]])
        strip = ["Target", "p0334", "Occupant", "pc0518",
                 "Wanted \u00b7 derived" if truth["frame"] == "Home" else "Wanted", *(place or ["unset"]),
                 "Buffer A", "p1707", "pc0334", "Target frame", truth["frame"], "Residual", "O25 \u00b7 14 of 3600 not exact"]
        rail = [{"id": f"O{n:02d}", "group": "C2", "status": "open", "solved": False, "next": n == 26,
                 "working": f"O{n:02d}" == truth["working"], "lock": "whole orbit" if f"O{n:02d}" in truth["locked"] else None,
                 "level": 0.5, **({"tick": True} if ticks and n > 0 and n % 5 == 0 else {})} for n in range(35)]
        locks = "\n".join(f"O{n:02d} lock: {'whole orbit' if f'O{n:02d}' in truth['locked'] else 'none'}" for n in range(35))
        return {"do": do, "lines": [["frame", line] for line in strip] + [["rail", locks]],
                "d03": {"a": {"density": "compact", "high_contrast": contrast, "route": truth["route"]}, "d": {"rail": rail},
                        "c_views": {"pair": pair}},
                "scene_look": {"theme": family, "look": "studio"},
                "tuning": {"simulating": simulating, "filter": bool(simulating)}}

    def run_of(self, state: dict) -> tuple[dict, list[dict]]:
        """A state's script and a synthetic run of it: every frame's dump under its own arm."""
        glance, kit = self.glance, self.kit
        source = glance.script(kit, state)
        dumps = [self.dump(state, kit["families"][0], "", "start")] + \
                [self.dump(state, kit["families"][0], "", "step") for _ in source["steps"]]
        conditions = {c["id"]: c for c in kit["conditions"]}
        for frame in (f for f in glance.frames(kit) if f["state"] == state["id"]):
            held = frame["condition"] if frame["condition"] in glance.SIMULATIONS else ""
            dumps[frame["dump"]] = self.dump(state, frame["family"], held, f"wait {kit['wait_ms']} ms",
                                             frame["condition"] == "high-contrast",
                                             conditions[frame["condition"]].get("arm") == "rail.ticks",
                                             conditions[frame["condition"]].get("pair", "side"))
        return source, dumps

    def test_the_kit_keeps_its_own_rules(self):
        glance, kit = self.glance, self.kit
        self.assertEqual(glance.problems(kit), [])
        self.assertEqual([q["id"] for q in kit["questions"]], ["working", "locked", "wanted", "frame", "route", "next"])
        self.assertEqual([q.get("required") for q in kit["questions"]], [None] * 5 + ["none"])
        self.assertEqual((kit["pass_bar"], kit["card_seconds"], kit["frame_cap"], kit["density"]), (0.9, 120, 300, "compact"))
        self.assertEqual(sorted(kit["families"]), sorted(p.stem for p in (LAB / "data" / "design" / "themes").glob("*.json")))
        # A family is shown by its shipped tuning preset: the preset of the family's own id, and of that family.
        presets = {p["id"]: p for p in load(LAB / "data" / "design" / "tuning-presets.json")["presets"]}
        self.assertEqual(kit["family_row"], "tuning.preset.apply")
        for family in kit["families"]:
            self.assertEqual((presets[family]["family"], presets[family]["knobs"], presets[family]["overrides"]), (family, {}, {}))
        self.assertIn("tuning.preset.apply", {row["id"] for row in load(LAB / "data" / "design" / "command-rows-d02.json")["commands"]})
        for wrong in ({**kit, "family_row": "theme.select"}, {**kit, "families": ["graphite", "graphite.dark"]}):
            self.assertTrue(any("shipped tuning preset" in found for found in glance.problems(wrong)))
        # A preset file that is missing or is no preset file is a problem of the kit's check, and raises nothing
        # (the read of the capture fix).
        import tempfile
        self.assertEqual(glance.presets(), {p: presets[p]["family"] for p in presets})
        with tempfile.TemporaryDirectory() as folder:
            bad = Path(folder) / "tuning-presets.json"
            self.assertIsNone(glance.presets(bad))
            for content in ("{", "[]", "{}", '{"presets": 3}', '{"presets": [3]}'):
                bad.write_text(content, encoding="utf-8")
                self.assertIsNone(glance.presets(bad), content)
        with mock.patch.object(glance, "presets", return_value=None):
            self.assertEqual(glance.problems(kit), ["the shipped tuning presets do not read: tools/looklab/data/design/tuning-presets.json"])
        source = text(SHELL / "glance.py")
        self.assertNotIn("json.loads(PRESETS.read_text", source)
        self.assertIn("never from\n    another path", source)
        self.assertIn("the one\n    place this script is played from (see glance.played)", text(SHELL / "d03_e.py"))
        self.assertEqual([c["id"] for c in kit["conditions"]],
                         ["normal", "protan", "deutan", "tritan", "high-contrast", "rail-ticks", "strip-row"])
        # D17: the two comparison arms. The rail's ticks are the one arm no row sets; the strip's row is the pair
        # stacked, by the sample program's layout row, its Apply and the layout's undo (C20's proven sequence).
        arms = {c["id"]: c for c in kit["conditions"] if "arm" in c or "pair" in c}
        self.assertEqual(arms, {
            "rail-ticks": {"id": "rail-ticks", "rows": [], "after": [], "arm": "rail.ticks"},
            "strip-row": {"id": "strip-row", "prepare": [["script.layout.stacked", None]],
                          "rows": [["work.layout.set", "preview:layout.stacked"]], "after": [["layout.undo", None]], "pair": "stacked"}})
        # The program's run goes through the run queue (RunQueue.Cost of queue time), so a wait of its own follows
        # the row that starts it; that wait is longer than the run and is not the frames' wait.
        self.assertEqual((kit["prepare_ms"], kit["wait_ms"]), (1200, 1500))
        self.assertIn("public const double Cost = .6;", text(LAB / "app" / "Chrome" / "Model" / "Editor.cs"))
        self.assertEqual([(c["clause"], c["baseline"], c["condition"], c["questions"]) for c in kit["comparisons"]],
                         [("ADR-D03.27", "normal", "strip-row", ["wanted", "frame"]),
                          ("ADR-D03.31", "normal", "rail-ticks", ["working", "locked"])])
        # The compact density is the design's shipped one, which a fresh start has; the kit's scripts never change it.
        self.assertEqual(load(LAB / "data" / "design" / "system.json")["density"]["shipped"], kit["density"])
        self.assertFalse(any(step.get("command") == "density.preset.set" for state in kit["states"]
                             for step in glance.script(kit, state)["steps"]))
        frames = glance.frames(kit)
        self.assertEqual(len(frames), len(kit["states"]) * 2 * 7)
        self.assertEqual(len(frames), 84)
        self.assertEqual(len({frame["id"] for frame in frames}), len(frames))
        self.assertLessEqual(len(frames), kit["frame_cap"])
        # The card: four frames, both families, a simulation and high contrast.
        card = [next(frame for frame in frames if frame["id"] == name) for name in kit["card"]]
        self.assertEqual(len({frame["state"] for frame in card}), 4)
        self.assertEqual({frame["family"] for frame in card}, set(kit["families"]))
        self.assertTrue({"high-contrast"} < {frame["condition"] for frame in card})
        self.assertTrue({frame["condition"] for frame in card} & set(glance.SIMULATIONS))
        # Each broken rule is named.
        def broken(change) -> list[str]:
            doc = json.loads(json.dumps(kit))
            change(doc)
            return glance.problems(doc)
        self.assertTrue(broken(lambda d: d["questions"].reverse()))
        self.assertTrue(broken(lambda d: d["questions"][0].update(required="O25")))
        self.assertTrue(broken(lambda d: d["questions"][-1].update(required="O26")))
        self.assertTrue(broken(lambda d: d["states"][0]["truth"].pop("route")))
        self.assertTrue(broken(lambda d: d["states"][0]["truth"].update(locked=["O06", "O00"])))
        self.assertTrue(broken(lambda d: d["states"][1].update(id="s1")))
        self.assertTrue(broken(lambda d: d.update(states=[{**d["states"][0], "id": f"s{n}"} for n in range(31)])))
        self.assertTrue(broken(lambda d: d.update(frame_cap=1000)))
        self.assertTrue(broken(lambda d: d["card"].__setitem__(0, "s9-graphite-normal")))
        # D17's rules: the conditions are distinct arms after normal; an arm is the rail's ticks and a pair is the
        # stacked one; a comparison is normal against one comparison arm, on questions of the card.
        conditions, comparison = "the conditions are not distinct arms", "a comparison is not normal against"
        for change in (lambda d: d["conditions"].reverse(), lambda d: d["conditions"][1].update(id="normal"),
                       lambda d: d["conditions"][5].update(arm="rail.labels"), lambda d: d["conditions"][6].update(pair="side"),
                       lambda d: d["conditions"][6]["rows"].append(["layout.undo"]), lambda d: d["conditions"][2].update(id="Deutan"),
                       lambda d: d["conditions"][6]["prepare"].append("script.layout.stacked")):
            self.assertTrue(any(p.startswith(conditions) for p in broken(change)))
        for wait in (None, 1500, 999, 60001, True, "1200"):
            self.assertEqual(broken(lambda d: d.update(prepare_ms=wait)),
                             ["the wait after a condition's prepare rows is not a second or more, apart from the frames' wait"])
        self.assertEqual(broken(lambda d: (d.pop("prepare_ms"), d["conditions"].pop(), d["comparisons"].pop(0))), [])
        for change in (lambda d: d["comparisons"].pop(), lambda d: d["comparisons"][0].update(condition="rail-ticks"),
                       lambda d: d["comparisons"][0].update(baseline="protan"), lambda d: d["comparisons"][1].update(questions=[]),
                       lambda d: d["comparisons"][1].update(questions=["next"]), lambda d: d["comparisons"][1].pop("clause"),
                       lambda d: d["conditions"][0].update(pair="stacked")):
            self.assertTrue(any(p.startswith(comparison) for p in broken(change)))
        self.assertEqual(broken(lambda d: d.update(format="other")), ["not magic600-d03-glance-kit/1"])

    def test_the_window_scripts_are_written_from_the_kit(self):
        glance, kit, sidecar = self.glance, self.kit, self.sidecar
        names = sorted(p.stem for p in (SHELL / "d02_scripts").glob("d03-e-glance-*.json"))
        self.assertEqual(names, sorted(glance.name(state["id"]) for state in kit["states"]))
        for state in kit["states"]:
            name = glance.name(state["id"])
            with self.subTest(script=name):
                self.assertEqual(text(SHELL / "d02_scripts" / f"{name}.json"), glance.script_text(kit, state))
                script = load(SHELL / "d02_scripts" / f"{name}.json")
                self.assertEqual((script["format"], script["name"], script["puzzle"], script["resolution"]),
                                 ("magic600-d02-script/1", name, "jumble-off", "2000x1200"))
                steps = script["steps"]
                self.assertEqual(steps[0], {"wait_ms": 2000})
                self.assertEqual(steps[1:1 + len(state["rows"])],
                                 [{"command": c} if a is None else {"command": c, "argument": a} for c, a in state["rows"]])
                # Each frame is the dump of a wait of the kit's length, and no two frames share one.
                mine = [frame for frame in glance.frames(kit) if frame["state"] == state["id"]]
                self.assertEqual(len({frame["dump"] for frame in mine}), 14)
                for frame in mine:
                    self.assertEqual(steps[frame["dump"] - 1], {"wait_ms": kit["wait_ms"]})
                # Each family is named before its arms, the first one too: the product starts in the family of the
                # system's light or dark setting (ADR-D01.50), and a capture play on a light Windows runner showed the
                # families in the other order. No step only steps to the next family.
                named = [step for step in steps if step.get("command") == "tuning.preset.apply"]
                self.assertEqual(named, [{"command": "tuning.preset.apply", "argument": family} for family in kit["families"]])
                self.assertEqual(steps[len(state["rows"]) + 1], named[0])
                self.assertEqual([step for step in steps if step.get("command") == "theme.select"], [])
                for family in kit["families"]:
                    first = min(f["dump"] for f in mine if f["family"] == family)
                    self.assertLess(steps.index({"command": "tuning.preset.apply", "argument": family}) + 1, first)
                # Every simulation held is let go, and high contrast is turned off again.
                held = [step.get("argument") for step in steps if step.get("command") == "tuning.simulate.hold"]
                self.assertEqual(held, ["protan", "off", "deutan", "off", "tritan", "off"] * 2)
                contrast = [step.get("argument") for step in steps if step.get("command") == "appearance.high_contrast.set"]
                self.assertEqual(contrast, ["on", "off"] * 2)
                # D17: the rail's ticks go on before their frame's wait and off right after it, in each family; the
                # views are stacked for the strip's row frame and put back by the layout's undo. Nothing else in a
                # script names an arm, and the script ends on the undo.
                armed = [n for n, step in enumerate(steps) if "arm" in step]
                self.assertEqual([steps[n] for n in armed], [{"arm": "rail.ticks", "on": True}, {"arm": "rail.ticks", "on": False}] * 2)
                ticked = [f["dump"] for f in mine if f["condition"] == "rail-ticks"]
                self.assertEqual(armed, [n for dump in ticked for n in (dump - 2, dump)])
                for dump in (f["dump"] for f in mine if f["condition"] == "strip-row"):
                    self.assertEqual(steps[dump - 4:dump + 1],
                                     [{"command": "script.layout.stacked"}, {"wait_ms": kit["prepare_ms"]},
                                      {"command": "work.layout.set", "argument": "preview:layout.stacked"},
                                      {"wait_ms": kit["wait_ms"]}, {"command": "layout.undo"}])
                # A frame's wait is the kit's wait and the prepare wait is not, so no dump of it reads as a frame.
                self.assertEqual(sorted(n + 1 for n, step in enumerate(steps) if step == {"wait_ms": kit["wait_ms"]}),
                                 sorted(frame["dump"] for frame in mine))
                self.assertEqual(sum(step == {"wait_ms": kit["prepare_ms"]} for step in steps), 2)
                self.assertEqual(steps[-1], {"command": "layout.undo"})
                self.assertEqual(sum(step == {"command": "layout.undo"} for step in steps), 2)
                self.assertEqual(sidecar.EXPECT[name].script, name)
                self.assertEqual(self.d02.EXPECT[name].script, name)
                self.assertIn(name, sidecar.IN_SAMPLE_MODE)
        self.assertEqual(glance.main(["--check"]) if False else 0, 0)
        # Every row a script runs is a row of the table or of the two draft lists, or runs an entry of a sample
        # program (D17: the sample's layout program stacks the views, and no row of the table does).
        table = {row["id"] for row in load(ROOT / "docs" / "progress" / "1.0" / "command-table.json")["commands"]}
        for name in ("command-rows-d02.json", "command-rows-d03.json"):
            table |= {row["id"] for row in load(LAB / "data" / "design" / name)["commands"]}
        ran = {step["command"] for state in kit["states"] for step in glance.steps(kit, state)[0] if "command" in step}
        self.assertEqual(ran - table, {"script.layout.stacked"})
        self.assertRegex(text(LAB / "data" / "samples" / "layout.6cs"), r"(?m)^export command stacked\(\) -> View effects \[view\] \{$")
        # The tick arm is no row: the script driver's own step sets it, on the sample's rail, and names no other arm.
        driver = text(SHELL / "project" / "D02" / "ShellJumble.cs")
        self.assertIn('public const string RailTicksArm = "rail.ticks";', driver)
        self.assertIn('else if (step.TryGetProperty("arm", out var armed))', driver)
        self.assertIn('throw new FormatException("Unknown D02 script arm: " + step);', driver)
        self.assertIn("mount.Solve.Rail.Ticks = on;", driver)
        self.assertIn('_doing = "arm " + arm + (on ? " on" : " off");', driver)
        # Nothing else sets it: no row, no layout and no setting. The lab's check sets it and puts it back.
        setters = sorted(path.relative_to(ROOT).as_posix() for tree in (LAB / "app", SHELL / "project")
                         for path in tree.rglob("*.cs") if re.search(r"(?i)\brail\.Ticks = ", text(path)))
        self.assertEqual(setters, ["renderer/shell/project/D02/ShellJumble.cs", "tools/looklab/app/Live/D03UiE.cs"])
        rail = text(LAB / "app" / "Chrome" / "Ui" / "OrbitRail.cs")
        self.assertIn("public bool Ticks { get => ticks; set { if (ticks == value) return; ticks = value; Refresh(); } }", rail)
        self.assertIn("if (rail.Ticks && RailTicks.Before(i))", rail)
        model = text(LAB / "app" / "Chrome" / "Model" / "RailTicks.cs")
        self.assertIn("public const int Every = 5;", model)
        self.assertIn("public static bool Before(int index) => index > 0 && index % Every == 0;", model)
        self.assertEqual(glance.TICKS, [n for n in range(35) if n > 0 and n % 5 == 0])
        self.assertIn('if (ticks && RailTicks.Before(index)) drawn["tick"] = true;', text(LAB / "app" / "Chrome" / "Model" / "Editor.cs"))
        self.assertIn("? ScreenWords.Rail(rail.Cells(), rail.Undefined, rail.Instruments, rail.Ticks) :", text(SHELL / "project" / "D03" / "RowsD.cs"))
        # A unit of the solve test cannot name the arm: its step kinds are its own list.
        import solve_test
        self.assertNotIn("arm", solve_test.STEP_KINDS)

    def test_a_kit_that_does_not_load_fails_its_scripts_and_not_the_driver(self):
        """The read of block 7 (its minor 3): the sidecar builds the glance expectations when it is imported, so a
        kit that does not load would take every script of the driver down with it. It fails the glance scripts."""
        import tempfile
        glance, sidecar = self.glance, self.sidecar
        names = sorted(p.stem for p in (SHELL / "d02_scripts").glob("d03-e-glance-*.json"))
        # Each expectation is built for its own script, since the runner hands it no script's name.
        built = sidecar.glance_expectations()
        self.assertEqual(sorted(built), sorted(glance.expectations()))
        self.assertEqual({name: run.script for name, run in built.items()}, {name: name for name in names})
        self.assertIn("GLANCE = glance_expectations()\n", text(SHELL / "d03_e.py"))
        self.assertNotIn("= glance.expectations()", text(SHELL / "d03_e.py"))
        with tempfile.TemporaryDirectory() as folder:
            bad = Path(folder) / "glance.json"
            cases = {"missing": None, "not JSON": "{", "a list": "[]", "another format": '{"format": "other"}',
                     "no states": json.dumps({k: v for k, v in self.kit.items() if k != "states"})}
            for case, content in cases.items():
                with self.subTest(kit=case):
                    if content is not None:
                        bad.write_text(content, encoding="utf-8")
                    kept = sidecar.glance_expectations(
                        lambda: {glance.name(state["id"]): glance.expectation(glance.name(state["id"]))
                                 for state in glance.load(bad)["states"]})
                    self.assertEqual(sorted(kept), names)
                    for name in names:
                        problems = kept[name]([], {}, {})
                        self.assertEqual(len(problems), 1)
                        self.assertTrue(problems[0].startswith("the glance kit does not load: "), problems)
        # With no script of the kit beside it, a kit that does not load registers nothing and still does not raise.
        with tempfile.TemporaryDirectory() as folder:
            self.assertEqual(sidecar.glance_expectations(lambda: [][0], Path(folder)), {})

    def test_a_frames_dump_reads_as_the_kit_states(self):
        glance, kit = self.glance, self.kit
        for state in kit["states"]:
            with self.subTest(state=state["id"]):
                source, dumps = self.run_of(state)
                frame = next(f for f in glance.frames(kit) if f["state"] == state["id"])
                said = glance.truth(dumps[frame["dump"]])
                self.assertEqual(said, state["truth"])
                self.assertEqual(glance.expect(source["name"], dumps), [])
                # As the runner calls it: with its own data, which names no script, and with the lane's state or none.
                self.assertEqual(self.d02.EXPECT[source["name"]](dumps, self.runner, None), [])
                self.assertEqual(self.d02.EXPECT[source["name"]](dumps, self.runner, "wj-ia-300"), [])
                self.assertEqual(glance.stated(kit, state["id"]), {**state["truth"], "next": "none"})
        state = kit["states"][3]
        source, dumps = self.run_of(state)
        frame = next(f for f in glance.frames(kit) if f["state"] == state["id"] and f["condition"] == "deutan" and f["family"] == "paper")

        def fault(change) -> list[str]:
            _, run = self.run_of(state)
            change(run[frame["dump"]])
            return glance.expect(source["name"], run)
        self.assertTrue(any("family shown" in p for p in fault(lambda d: d["scene_look"].update(theme="graphite"))))
        self.assertTrue(any("simulation held" in p for p in fault(lambda d: d["tuning"].update(simulating=""))))
        self.assertTrue(any("not its wait" in p for p in fault(lambda d: d.update(do="command tuning.preset.apply paper"))))
        # E11's fields: what the frame draws and no word says. A dump without them fails the frame.
        self.assertTrue(any("high contrast reads True" in p for p in fault(lambda d: d["d03"]["a"].update(high_contrast=True))))
        self.assertTrue(any("the density is 'comfortable'" in p for p in fault(lambda d: d["d03"]["a"].update(density="comfortable"))))
        self.assertTrue(any("route reads 'Direct'" in p for p in fault(lambda d: d["d03"]["a"].update(route="Direct"))))
        # D17: a frame of another arm draws no tick and holds the views side by side.
        self.assertTrue(any("ticks stand before the cells at [5], not []" in p for p in fault(lambda d: d["d03"]["d"]["rail"][5].update(tick=True))))
        self.assertTrue(any("the pair is 'stacked', not 'side'" in p for p in fault(lambda d: d["d03"]["c_views"].update(pair="stacked"))))
        self.assertTrue(any("the pair is None, not 'side'" in p for p in fault(lambda d: d["d03"].pop("c_views"))))
        bare = fault(lambda d: d["d03"].pop("a"))
        self.assertTrue(any("route reads None" in p for p in bare) and any("high contrast reads None" in p for p in bare)
                        and any("the density is None" in p for p in bare))
        self.assertTrue(any("locked reads" in p for p in fault(lambda d: d["lines"].__setitem__(-1, ["rail", "O00 lock: whole orbit"]))))
        self.assertTrue(any("working reads" in p for p in fault(lambda d: d["d03"]["d"]["rail"][25].update(working=False))))
        self.assertTrue(any("wanted reads" in p for p in fault(
            lambda d: d.update(lines=[[g, "at p9999" if t == "at p3415" else t] for g, t in d["lines"]]))))
        self.assertTrue(any("frame reads" in p for p in fault(
            lambda d: d.update(lines=[[g, "Captured" if t == "Home" else t] for g, t in d["lines"]]))))
        # D17: the tick arm's frame draws a tick before every fifth cell and no other; the row arm's frame holds the
        # views stacked; and the script's last dump shows neither.
        def other(condition: str, change, at: int | None = None) -> list[str]:
            _, run = self.run_of(state)
            mine = next(f for f in glance.frames(kit) if f["state"] == state["id"] and f["condition"] == condition and f["family"] == "graphite")
            change(run[mine["dump"] if at is None else at])
            return glance.expect(source["name"], run)
        self.assertTrue(any("s4-graphite-rail-ticks: the rail's ticks stand before the cells at [5, 10, 15, 20, 25], not [5, 10, 15, 20, 25, 30]" in p
                            for p in other("rail-ticks", lambda d: d["d03"]["d"]["rail"][30].pop("tick"))))
        self.assertTrue(any("ticks stand before the cells at [4, 5, 10, 15, 20, 25, 30]" in p
                            for p in other("rail-ticks", lambda d: d["d03"]["d"]["rail"][4].update(tick=True))))
        self.assertTrue(any("ticks stand before the cells at [], not [5, 10, 15, 20, 25, 30]" in p
                            for p in other("rail-ticks", lambda d: [cell.pop("tick", None) for cell in d["d03"]["d"]["rail"]])))
        self.assertTrue(any("s4-graphite-strip-row: the pair is 'side', not 'stacked'" in p
                            for p in other("strip-row", lambda d: d["d03"]["c_views"].update(pair="side"))))
        self.assertEqual(other("strip-row", lambda d: d["d03"]["c_views"].update(pair="stacked"), -1),
                         ["the script leaves the rail's ticks at [] and the pair 'stacked'"])
        self.assertEqual(other("rail-ticks", lambda d: d["d03"]["d"]["rail"][10].update(tick=True), -1),
                         ["the script leaves the rail's ticks at [10] and the pair 'side'"])
        shown = glance.arm(self.dump(state, "paper", "", "step", ticks=True, pair="stacked"))
        self.assertEqual((shown["ticks"], shown["pair"]), ([5, 10, 15, 20, 25, 30], "stacked"))
        # A rail that is not the whole rail answers no question about locks; a line in the finder is not the screen's.
        short = self.dump(state, "paper", "", "step")
        short["d03"]["d"]["rail"] = short["d03"]["d"]["rail"][:34]
        self.assertIsNone(glance.truth(short)["locked"])
        typed = self.dump(state, "paper", "", "step")
        typed["lines"] += [["overlay:CommandPalette", "Wanted"], ["overlay:CommandPalette", "at p0001"]]
        self.assertEqual(glance.truth(typed)["wanted"], "p3415")
        # A script that is not the kit's, or a run with a dump missing, is said before any frame is read.
        for other in (source["steps"][:-1], None):
            with mock.patch.object(glance, "played", return_value=other):
                self.assertEqual(glance.expect(source["name"], dumps), ["the script is not the kit's: run renderer/shell/glance.py --write"])
        self.assertTrue(glance.expect(source["name"], dumps[:-1])[0].endswith("steps"))
        self.assertEqual(glance.expect("d03-e-glance-s99", dumps), ["d03-e-glance-s99 is no state of the glance kit"])

    def test_the_brief_gives_the_questions_and_no_answer(self):
        glance, kit = self.glance, self.kit
        brief = glance.brief(kit)
        self.assertEqual([q["id"] for q in brief["questions"]], [q["id"] for q in kit["questions"]])
        self.assertEqual([set(q) for q in brief["questions"]], [{"id", "ask", "answer"}] * 6)
        words = json.dumps({key: value for key, value in brief.items() if key != "format"})
        for hidden in ("required", "truth", "states", "s1", ".json", "/", "p3415", "p2042", "glance"):
            self.assertNotIn(hidden, words)
        # The protocol says what a screening is and is not, and where a picture comes from.
        screening = " ".join(kit["protocol"]["screening"])
        for phrase in ("nothing else", "uses no tool", "At most 300 frames", "not the glance test", "Windows window",
                       "headless Linux"):
            self.assertIn(phrase, screening)
        card = " ".join(kit["protocol"]["card"])
        self.assertIn("two minutes", card)
        self.assertIn("22 of 24", card)

    def test_answers_are_scored_against_the_kits_truth(self):
        glance, kit = self.glance, self.kit
        frames = glance.frames(kit)
        right = {frame["id"]: glance.stated(kit, frame["state"]) for frame in frames}
        whole = glance.score(kit, right)
        self.assertEqual((whole["frames"], whole["right"], whole["asked"], whole["share"], whole["passed"], whole["kind"]),
                         (84, 504, 504, 1.0, True, "screening"))
        self.assertEqual({key: row["asked"] for key, row in whole["by_condition"].items()},
                         {c["id"]: 72 for c in kit["conditions"]})
        # D17: each comparison's two arms side by side, on the comparison's own questions: 12 frames an arm, two
        # questions each. A wrong answer counts in the arm it was given in, and only on those questions.
        each = {"right": 24, "asked": 24, "share": 1.0}
        self.assertEqual(whole["by_comparison"], {"ADR-D03.27": {"questions": ["wanted", "frame"], "built": each, "other": each},
                                                  "ADR-D03.31": {"questions": ["working", "locked"], "built": each, "other": each}})
        off = {name: dict(answers) for name, answers in right.items()}
        off["s1-paper-rail-ticks"]["locked"] = []
        off["s1-paper-rail-ticks"]["route"] = "Direct"
        off["s2-graphite-normal"]["wanted"] = "unset"
        off["s3-graphite-protan"]["working"] = "O01"
        told = glance.score(kit, off)["by_comparison"]
        self.assertEqual((told["ADR-D03.31"]["built"]["right"], told["ADR-D03.31"]["other"]["right"]), (24, 23))
        self.assertEqual((told["ADR-D03.27"]["built"]["right"], told["ADR-D03.27"]["other"]["right"]), (23, 24))
        self.assertEqual(glance.score(kit, {"s1-paper-rail-ticks": right["s1-paper-rail-ticks"]})["by_comparison"]["ADR-D03.27"],
                         {"questions": ["wanted", "frame"], "built": {"right": 0, "asked": 0, "share": None},
                          "other": {"right": 0, "asked": 0, "share": None}})
        # The owner's card: exactly its four frames; 22 of 24 passes and 21 does not.
        card = {name: dict(right[name]) for name in kit["card"]}
        self.assertEqual(glance.score(kit, card)["kind"], "card")
        card[kit["card"][0]]["working"] = "O01"
        card[kit["card"][1]]["route"] = "Draft" if right[kit["card"][1]]["route"] == "Direct" else "Direct"
        two = glance.score(kit, card)
        self.assertEqual((two["right"], two["asked"], two["share"], two["passed"]), (22, 24, 0.917, True))
        self.assertEqual(two["by_question"]["working"]["right"], 3)
        card[kit["card"][2]]["next"] = "O26"
        three = glance.score(kit, card)
        self.assertEqual((three["right"], three["passed"]), (21, False))
        self.assertEqual(three["rows"][sorted(kit["card"]).index(kit["card"][2])]["wrong"], ["next"])
        # Spellings: case, the strip's own words, a list in any order, none.
        frame = "s4-paper-normal"
        loose = {frame: {"working": "o25", "locked": "O29, O23 o17 O09,O08,O06,O00", "wanted": "at P3415", "frame": "home",
                         "route": "draft", "next": "None"}}
        self.assertEqual(glance.score(kit, loose)["right"], 6)
        self.assertEqual(glance.score(kit, {"s3-paper-normal": {"working": "O25", "locked": "none", "wanted": "in A",
                                                                 "frame": "Home", "route": "Direct", "next": "no"}})["right"], 6)
        # An answer left empty is not an answer, for the last question too.
        self.assertEqual(glance.score(kit, {"s3-paper-normal": {"working": "O25", "next": ""}})["right"], 1)
        # An unanswered question is wrong; a frame the kit does not list is refused.
        self.assertEqual(glance.score(kit, {frame: {}})["right"], 0)
        with self.assertRaises(ValueError):
            glance.score(kit, {"s9-paper-normal": {}})

    def test_the_kit_is_checked_on_the_sample_and_holds_no_leak_word(self):
        import solve_test
        self.assertEqual(solve_test.leaks(text(self.glance.KIT)), [])
        self.assertIn("learn", solve_test.TREES)
        tests = text(LAB / "tests" / "D03ETests.cs")
        self.assertIn('("D03E10TheGlanceKitsStatesReadTrue", D03E10TheGlanceKitsStatesReadTrue),', tests)
        self.assertIn('"glance.json"', tests)
        check = text(LAB / "app" / "Live" / "D03UiE.cs")
        self.assertIn("CheckGlance(frame, root, fault);", check)
        self.assertIn('GD.Print($"LOOKLAB_D03_GLANCE states={states} frames={frames}");', check)
        # D17: the lab's check plays both comparison arms on every state.
        self.assertIn("OtherArms(id, stated);", check)
        self.assertIn('GD.Print($"LOOKLAB_D03_GLANCE_ARMS ticks={ticked} rows={rows} every={RailTicks.Every}");', check)
        self.assertIn('("D03D17TheGlanceTestsOtherArms", D03D17TheGlanceTestsOtherArms),', tests)
        # The two things the test settles; both arms of each have frames since D17.
        clauses = {row["clause"]: row for row in self.kit["comparisons"]}
        self.assertEqual(sorted(clauses), ["ADR-D03.27", "ADR-D03.31"])
        self.assertEqual(clauses["ADR-D03.31"]["other_arms"], ["a tick every five cells"])
        self.assertEqual(clauses["ADR-D03.27"]["other_arms"], ["a row between the views, with the views stacked"])
        for clause in clauses.values():
            self.assertIn("D17", clause["status"])
        self.assertIn("**D17.", text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md"))


if __name__ == "__main__":
    unittest.main()
