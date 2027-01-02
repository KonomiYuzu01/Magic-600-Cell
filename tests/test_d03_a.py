"""ADR-D03, track A (registry and reach): the track's static pins (build framework, part 1).

Build step A0 adds this file with one pin: the track's stubs exist and are registered. The track adds its own pins here,
never to tests/test_renderer_shell.py. Standard library only.
"""
import hashlib
import json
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
        # The starts of the lessons stay out: a product build makes its own.
        self.assertIn('shutil.copytree(LEARN, project / "learn", ignore=lambda folder, _: [STARTS]', build)

    def test_the_headless_lane_runs_with_one_fault(self):
        """A0: the d03-ui mode prints its pass line, and lane_d03.py has one injected fault, run from check.py."""
        lane = text(LAB / "lane_d03.py")
        self.assertIn('("d03-ui", r"LOOKLAB_D03_UI_PASS tracks=5")', lane)
        self.assertIn('("d03-ui", "d03-track-skipped")', lane)
        self.assertEqual(text(LAB / "check.py").count('"lane_d03.py"'), 1)
        self.assertIn('GD.Print($"LOOKLAB_D03_UI_PASS tracks={ran}");', text(LAB / "app" / "Entry.cs"))


# A1: the literal rows a control in Chrome/Ui raises, as Safe.Raise(Command, "<row>", ...) or Send("<row>", ...).
RAISED = re.compile(r'(?:Raise\(\s*\w+\s*,|Send\()\s*"([a-z][a-z0-9_]*(?:\.[a-z0-9_]+)+)"')


def rows_of(path: Path) -> set:
    import json
    return {row["id"] for row in json.loads(text(path))["commands"]}


def body(source: str, start: str, end: str) -> str:
    return source[source.index(start):source.index(end, source.index(start))]


def statement(source: str, at: int) -> str:
    """The C# statement that starts at `at`: to its first semicolon outside braces."""
    depth = 0
    for i in range(at, len(source)):
        depth += {"{": 1, "}": -1}.get(source[i], 0)
        if source[i] == ";" and depth == 0:
            return source[at:i + 1]
    raise AssertionError("no statement end")


def has(test: unittest.TestCase, needle: str, haystack: str, message: str = "") -> None:
    """assertIn without printing the haystack."""
    test.assertTrue(needle in haystack, message or f"missing: {needle}")


def lacks(test: unittest.TestCase, needle: str, haystack: str, message: str = "") -> None:
    test.assertFalse(needle in haystack, message or f"present: {needle}")


class A1(unittest.TestCase):
    """A1 (D03-P-29, D03-P-27 part, D03-P-21 part, D03-P-24 part): the History dock's and the commit bar's actions resolve
    through rows."""

    def test_the_history_dock_has_one_subscriber_path(self):
        """Outside sample mode the History panel's Command event has exactly one subscriber path, and no branch answers
        every command but one with "not in this build yet"."""
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertEqual(chrome.count("history.Command +="), 1, "the History dock has more than one subscriber")
        handler = statement(chrome, chrome.index("history.Command +="))
        lacks(self, "NotHere", handler, "the History dock answers its rows with a message after the press")
        lacks(self, 'command == "session.completion"', handler)

    def test_every_raised_row_is_a_row_and_registered_where_its_control_shows(self):
        """Every literal command id that Chrome/Ui raises is a row of the command table or of a draft file; the rows the
        shell's History dock raises are registered wherever the dock shows: the table's, or CR-D03-3's drafts with D02
        on outside sample mode (sample mode registers the whole draft file)."""
        design = LAB / "data" / "design"
        known = (rows_of(ROOT / "docs" / "progress" / "1.0" / "command-table.json") | rows_of(design / "command-rows-draft.json")
                 | rows_of(design / "command-rows-d02.json") | rows_of(design / "command-rows-d03.json"))
        raised = {}
        for path in sorted((LAB / "app" / "Chrome" / "Ui").glob("*.cs")):
            for row in RAISED.findall(text(path)):
                raised.setdefault(row, path.name)
        self.assertGreater(len(raised), 30)
        for row, where in sorted(raised.items()):
            has(self, row, known, f"{where} raises {row}, which is no row")
        table = rows_of(ROOT / "docs" / "progress" / "1.0" / "command-table.json")
        panels = text(LAB / "app" / "Chrome" / "Ui" / "SessionPanels.cs")
        dock = set(RAISED.findall(body(panels, "public sealed partial class HistoryPanel", "private Control CompletionRow")))
        self.assertTrue({"history.show", "history.entry.toggle", "layout.roll", "layout.undo", "session.rollback"} <= dock)
        listed = re.search(r"HistoryDrafts = new\[\]\s*\{([^}]*)\}", text(PROJECT / "D03" / "RowsA.cs"))
        self.assertTrue(listed, "RowsA names no History draft rows")
        drafts = set(re.findall(r'"([a-z.]+)"', listed.group(1)))
        self.assertEqual(drafts, {"history.show", "history.entry.toggle", "layout.roll"}, "CR-D03-3's rows")
        # CR-D03-4's session.branch.replay: A7 registers it (ShellRows.AddOlderDrafts, RowsA.OlderDrafts).
        self.assertEqual(dock - table - drafts, {"session.branch.replay"}, "a History row is registered in no mode the dock shows")
        has(self, 'id == "session.branch.replay" || id.StartsWith("preview.side.", System.StringComparison.Ordinal)', text(PROJECT / "D03" / "RowsA.cs"))
        self.assertTrue(drafts <= dock)
        add = body(text(PROJECT / "D03" / "ShellRows.cs"), "public static IReadOnlyList<string> AddDrafts", "public static bool Handles")
        has(self, "RowsA.HistoryDrafts", add)
        has(self, '"command-rows-draft.json"', add)
        has(self, "!ShellChrome.SampleOn", add, "sample mode registers the draft file itself; a repeated id is refused")

    def test_the_dock_and_the_bar_show_an_unavailable_row_on_its_control(self):
        """A row with no handler reads unavailable with its reason, on its control and before the press: the dock and the
        bar read the shell's Unavailable, and a press of an unavailable row raises nothing."""
        panels = text(LAB / "app" / "Chrome" / "Ui" / "SessionPanels.cs")
        for cls, end in (("public sealed partial class CommitBar", "public sealed partial class PreviewPanel"),
                         ("public sealed partial class HistoryPanel", "private Control CompletionRow")):
            part = body(panels, cls, end)
            has(self, "public Func<string, string?, string?>? Unavailable { get; set; }", part, cls)
            has(self, "RowGate.", part, cls)
        has(self, 'public const string Prefix = "Unavailable: ";', text(LAB / "app" / "Chrome" / "Model" / "Commands.cs"))
        chrome = text(PROJECT / "ShellChrome.cs")
        has(self, "history.Unavailable = ", chrome)
        has(self, "sample.Demo.Bar.Unavailable = ", chrome)
        # macro.save is the sample's row since B15 (the Library takes the preview's word); the shell's own rows
        # carry no arm for it, so outside sample mode Promote still reads unavailable.
        lacks(self, '"macro.save"', text(PROJECT / "D03" / "RowsA.cs"))

    def test_the_commit_bar_commits_through_operation_execute(self):
        """PV-7 (D03-P-24): the bar's Commit raises the table's operation.execute; the keymap file binds the commit keys
        to it and none to the one-press row; the hosts carry the row out as the presented preview's commit."""
        bar = body(text(LAB / "app" / "Chrome" / "Ui" / "SessionPanels.cs"), "public sealed partial class CommitBar", "public sealed partial class PreviewPanel")
        has(self, 'Safe.Raise(Command, "operation.execute", null)', bar)
        lacks(self, '"operation.preview.commit"', bar)
        keymap = text(LAB / "data" / "design" / "keymap.json")
        has(self, '"operation.execute"', keymap)
        lacks(self, '"operation.preview.commit"', keymap)
        demo = text(LAB / "app" / "Live" / "LabDemo.cs")
        has(self, '"operation.execute"', demo[demo.index("public static bool Handles"):demo.index("public InputSurface Surface")])
        self.assertRegex(demo, r'case "operation\.execute":\s*case "operation\.preview\.commit":')
        rows = text(PROJECT / "D03" / "RowsA.cs")
        has(self, '"operation.execute"', rows)
        # Outside sample mode the preview's own package has the row (P2.31).
        has(self, "CommitHand.CommitRow => current.pair.Holds", text(PROJECT / "D02" / "ShellPreview.cs"))
        # The palette never commits: it passes no user event for a row that commits.
        has(self, 'Presses.Commits(row.Command) ? null : UserEvent.Click("command palette")', text(PROJECT / "ShellChrome.cs"))


class A3(unittest.TestCase):
    """A3 (D03-P-07 part): keyboard reach and high contrast."""

    def test_high_contrast_is_a_palette_row_with_no_key(self):
        """CR-D03-1 (PV-9): the draft row carries the Appearance panel's own word, has a handler with D02 on, binds no
        key, and the gallery's ask runs it; the console test D03A3EveryRowListedByItsLabel lists every row by its label."""
        import json
        rows = {row["id"]: row for row in json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"]}
        has(self, 'Text = "' + rows["appearance.high_contrast.set"]["label"] + '"', text(LAB / "app" / "Chrome" / "Ui" / "AppearancePanel.cs"))
        lacks(self, '"appearance.high_contrast.set"', text(LAB / "data" / "design" / "keymap.json"))
        a = text(PROJECT / "D03" / "RowsA.cs")
        has(self, 'public const string ContrastRow = "appearance.high_contrast.set";', a)
        has(self, "ContrastRow => GodotObject.IsInstanceValid(Look),", a)
        chrome = text(PROJECT / "ShellChrome.cs")
        has(self, 'else if (what == "contrast" && ShellRows.Handles(RowsA.ContrastRow, null)) ExecuteAt(RowsA.ContrastRow, null, null, UserEvent.Click("gallery"));', chrome)
        has(self, "RowsA.Look = appearance;", chrome)
        has(self, '("D03A3EveryRowListedByItsLabel", D03A3EveryRowListedByItsLabel)', text(LAB / "tests" / "D03ATests.cs"))

    def test_track_a_buttons_take_focus(self):
        """Track A's button sites with focus none are cleared: the palette's row menu and the key map's List and Pin; the
        commit bar's scrub slider is no button and stays."""
        for name in ("CommandPalette.cs", "KeyMapPanel.cs", "AppearancePanel.cs"):
            lacks(self, "FocusModeEnum.None", text(LAB / "app" / "Chrome" / "Ui" / name), name)
        self.assertNotIn("CommandPalette.cs", FOCUS_ALLOWLIST)
        self.assertNotIn("KeyMapPanel.cs", FOCUS_ALLOWLIST)
        panels = text(LAB / "app" / "Chrome" / "Ui" / "SessionPanels.cs")
        self.assertEqual(panels.count("FocusModeEnum.None"), 1)
        self.assertIn("Scrub = new HSlider", panels[:panels.index("FocusModeEnum.None")][-400:])
        has(self, "b.Pressed += () => { act(); if (Visible) Query.GrabFocus(); };", text(LAB / "app" / "Chrome" / "Ui" / "CommandPalette.cs"))


class A4(unittest.TestCase):
    """A4 (D03-L-08 part): the palette keeps its own uses and pins."""

    def test_the_palette_holds_its_own_use_and_the_dump_holds_nothing_undrawn(self):
        """The shell's palette holds the solver's uses and pins for the session, and ranking reads only them (console test
        D03A4RankingReadsOnlyOwnUse). A dump holds only what is on screen (section 2, D1): the palette draws its order,
        not its use counts, and the key map draws a disclosed key as bound with the word "new", not the opened and used
        sets. So track A's Dump writes no field; D1's screen text reads what is drawn."""
        model = text(LAB / "app" / "Chrome" / "Model" / "Commands.cs")
        palette = body(model, "public sealed class PaletteModel", "public static class RowGate")
        has(self, "public IReadOnlyCollection<string> Pins => pins;", palette)
        ranking = body(palette, "public IReadOnlyList<PaletteRow> Rows(string query)", "public void Used(")
        order = ranking[ranking.index(".OrderByDescending"):]
        for allowed in ("x.row.Pinned", "uses.TryGetValue(x.row.Id", "x.index"):
            has(self, allowed, order)
        for word in ("unavailable", "Unavailable", "registry", "keymap"):
            lacks(self, word, order, f"ranking reads {word}")
        rows = text(PROJECT / "D03" / "RowsA.cs")
        dump = rows[rows.index("public void Dump(IDictionary<string, object?> line)"):]
        dump = dump[:dump.index("\n    }") + 6]
        # E11 (D03-T-08): the dump writes one object, `a`, of what the frame draws and no word says: the density, high
        # contrast, the theme family (A20) and the Draft line's lit route mark. Nothing undrawn joins it.
        self.assertEqual(re.findall(r'\["([a-z_]+)"\] =', dump), ["density", "high_contrast", "theme", "route", "a"],
                         "track A's dump writes a field that is not drawn")
        for undrawn in ("Opened", "Used", "UseCounts", "Pins", "Palette", "Disclosure"):
            lacks(self, undrawn, dump, f"the dump reads {undrawn}, which no control draws")
        # Minor 10 of Fable's CS: nothing in the shell reads the palette for track A, so RowsA holds none.
        lacks(self, "Palette", rows)
        lacks(self, "RowsA.Palette", text(PROJECT / "ShellChrome.cs"))
        has(self, '("D03A4RankingReadsOnlyOwnUse", D03A4RankingReadsOnlyOwnUse)', text(LAB / "tests" / "D03ATests.cs"))


class A8(unittest.TestCase):
    """A8 (D03-L-04, PV-3): key-map disclosure."""

    def test_disclosure_is_a_sixth_state_with_the_tables_row(self):
        """The sixth state, the existing row, the first use from the frame's keys, and the word "new" on the bound
        drawing; the keymap file is unchanged and no slot is invented (console test D03A8KeyDisclosure)."""
        import json
        model = text(LAB / "app" / "Chrome" / "Model" / "KeyMap.cs")
        has(self, "public enum KeyCapState { Bound, Unbound, Held, OutOfContext, Twist, Disclosed, Armed }", model)
        has(self, 'public const string Row = "keyboard.disclosure.set";', model)
        has(self, 'public const string Word = "new";', model)
        table = {row["id"] for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertIn("keyboard.disclosure.set", table)
        panel = text(LAB / "app" / "Chrome" / "Ui" / "KeyMapPanel.cs")
        has(self, "frame.KeyCommand += binding => { if (IsInstanceValid(this)) Disclosure.Use(binding.Key); };", panel)
        has(self, "KeyMapModel.Disclose(KeyMapModel.Mark(", panel)
        has(self, 'cap.State == KeyCapState.Disclosed ? KeyDisclosure.Word + " · " + cap.Label', panel)
        # PV-3: the disclosed cap draws with the bound state's colour and outline: no new slot.
        lacks(self, "keymap.key.disclosed", panel)
        lacks(self, "KeyCapState.Disclosed =>", panel)
        rows = text(PROJECT / "D03" / "RowsA.cs")
        has(self, "KeyDisclosure.Row => GodotObject.IsInstanceValid(Keys),", rows)
        has(self, "case KeyDisclosure.Row when GodotObject.IsInstanceValid(Keys): Keys!.Disclosure.Set(argument); break;", rows)
        has(self, "RowsA.Keys = keyMap;", text(PROJECT / "ShellChrome.cs"))
        has(self, '("D03A8KeyDisclosure", D03A8KeyDisclosure)', text(LAB / "tests" / "D03ATests.cs"))


class DraftNotes(unittest.TestCase):
    def test_the_d03_draft_notes_say_what_the_row_does_and_its_argument(self):
        """Section 11, item 11: the palette's help quotes a row's note, so the D03 draft rows' notes say what the row
        does and its argument, as D02's read, and carry no build words; the request stays in its own field."""
        import json
        for row in json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"]:
            note = row["note"]
            for word in ("PV-", "CR-D03", "proposed", "draft", "provisional", "the id ", "own words"):
                self.assertNotIn(word, note, row["id"])
            self.assertIn("Argument: ", note, row["id"])
            self.assertLessEqual(len(note.split()), 30, row["id"])


class FitDefects(unittest.TestCase):
    def test_the_chip_text_keeps_off_the_edge_and_the_history_name_takes_the_width(self):
        """Track C's C6 fit check (GS row 8) found the "Preview ready" chip's text on its top edge and a History name
        cut to "Repai". The chip's label keeps its own room above and below; the History row's name takes the middle
        width, with its id and time on a line below. The window lane confirms both (d03-c-fit-1280, d03-c-fit-2000)."""
        panels = text(LAB / "app" / "Chrome" / "Ui" / "SessionPanels.cs")
        chip = body(panels, "public static PanelContainer Chip(", "public static void Clear(")
        has(self, 'label.AddThemeStyleboxOverride("normal", new StyleBoxEmpty { ContentMarginTop = ChipInset, ContentMarginBottom = ChipInset });', chip)
        row = body(panels, "private Control Row(TokenSet t", "line.AddChild(words);")
        has(self, 'var words = new VBoxContainer { Name = "EntryWords"', row)
        has(self, "words.AddChild(label);", row)
        has(self, 'words.AddChild(ChromeWidgets.Text(detail, "MicroLabel", true));', row)
        lacks(self, "line.AddChild(label);", row)


class A2(unittest.TestCase):
    """A2 (D03-P-28): the sample History's undo acts on the history the sample dock shows (ADR-D01.15, ADR-D01.17), and
    sample mode never reaches the real session."""

    def test_the_sample_docks_undo_and_redo_act_on_the_sample_history(self):
        """The sample dock (LabDemo.History) raises session.undo and session.redo. SampleMount.Kept keeps them out of
        sample mode's handlers for the host's real session, so a press reaches the shell's router, which has no handler
        and answers "not in this build yet". The sample dock's own press of a kept row must be carried out on the sample
        history (LabDemo.Execute, on Moves), and never by the host."""
        demo = text(LAB / "app" / "Live" / "LabDemo.cs")
        mount = text(LAB / "app" / "Live" / "SampleMount.cs")
        has(self, 'case "session.undo": Moved(Moves.Undo(), "Nothing to undo"); break;', demo)
        has(self, '"session.undo", "session.redo" }', mount)
        # The press in the sample dock of a row the host keeps: carried out on the sample's own history, never by the host
        # (both halves, the integrator's conditions). LabDemo keeps raising every History row to the run it is given
        # (A6RecheckTests pins History.Command += run), and the sample mount gives it a run that keeps the Kept rows.
        has(self, "Demo = new LabDemo(frame, keymap, SampleDockRun(() => Demo!, run), layout);", mount, "the sample dock hands every row to the host")
        has(self, "(command, argument) => { if (Kept.Contains(command)) demo().Execute(command, argument); else host(command, argument); };", mount)
        has(self, "History.Command += run;", demo)
        has(self, "public bool Handles(string command) => !Kept.Contains(command) &&", mount)
        has(self, 'case "session.redo": Moved(Moves.Redo(), "Nothing to redo"); break;', demo)
        # Only the History dock raises the kept rows among the sample session's controls.
        panels = text(LAB / "app" / "Chrome" / "Ui" / "SessionPanels.cs")
        for row in ('"session.undo"', '"session.redo"'):
            raised = [m.start() for m in re.finditer(r"Send\(" + re.escape(row), panels)]
            self.assertTrue(raised and all(panels.rindex("public sealed partial class", 0, at) == panels.index("public sealed partial class HistoryPanel") for at in raised), row)
        has(self, "SampleDockUndoActsOnTheSampleHistory(host, frame, fault);", text(LAB / "app" / "Live" / "D03UiA.cs"))


class A5(unittest.TestCase):
    """A5 (D03-S-08, D03-P-21 part): the commit bar's check chip and inline parameters."""

    def test_the_frame_mode_bar_carries_the_check_chip(self):
        """R4's ADR-D01.65: the frame-mode bar (D02 on) shows Net or Strict with passed, failed or unchecked, in the draft
        line's words (CheckChipWords); with no result on sample data it reads unchecked; its policy row is unavailable
        with its reason after its words. Console test D03A5CheckChipWords; d03-ui BarCheckChipAndParameters."""
        bar = body(text(LAB / "app" / "Chrome" / "Ui" / "SessionPanels.cs"), "public sealed partial class CommitBar", "public sealed partial class PreviewPanel")
        has(self, "public bool ShowCheck { get; set; }", bar)
        has(self, "var check = Check?.Invoke() ?? CheckChipWords.None;", bar)
        has(self, 'CheckChip.Pressed += () => Send("protection.policy.set", other);', bar)
        literals = re.findall(r'"([^"\\]*)"', "\n".join(l for l in bar.splitlines() if not l.strip().startswith("//")))
        self.assertFalse([w for w in literals if "safe" in w.lower()], "the bar shows a safe lamp")
        # K2: the solver's window has no bar. Its chip stands in the part that commits (P2.36).
        lacks(self, "new CommitBar(", text(PROJECT / "ShellChrome.cs"))
        has(self, "public static class CheckChipWords", text(LAB / "app" / "Chrome" / "Model" / "Commands.cs"))
        has(self, '("D03A5CheckChipWords", D03A5CheckChipWords)', text(LAB / "tests" / "D03ATests.cs"))
        has(self, "BarCheckChipAndParameters(host, frame, fault);", text(LAB / "app" / "Live" / "D03UiA.cs"))


class A7(unittest.TestCase):
    """A7 (D03-P-02 part, D03-P-20, D03-P-42)."""

    def test_the_row_requests_match_the_draft_files(self):
        """Section 5's row requests against the draft files: CR-D03-1 and CR-D03-2 in command-rows-d03.json with their
        request; CR-D03-3 and CR-D03-4 in command-rows-draft.json; none in the command table, none with a key; and with
        D02 on outside sample mode the shell registers CR-D03-3 (A1) and CR-D03-4 (A7) after D02's preview rows."""
        import json
        design = LAB / "data" / "design"
        d03 = {row["id"]: row for row in json.loads(text(design / "command-rows-d03.json"))["commands"]}
        draft = {row["id"] for row in json.loads(text(design / "command-rows-draft.json"))["commands"]}
        table = rows_of(ROOT / "docs" / "progress" / "1.0" / "command-table.json")
        keymap = text(design / "keymap.json")
        self.assertEqual(d03["appearance.high_contrast.set"]["request"], "CR-D03-1")
        self.assertEqual(d03["camera.link"]["request"], "CR-D03-2")
        cr3 = {"history.show", "history.entry.toggle", "layout.roll"}
        cr4 = {"preview.side.both", "preview.side.before", "preview.side.after", "preview.side.next", "session.branch.replay"}
        self.assertTrue(cr3 <= draft and cr4 <= draft, "a CR-D03-3 or CR-D03-4 row left command-rows-draft.json")
        for row in cr3 | cr4 | set(d03):
            self.assertNotIn(row, table, row + " is in the command table: delete its draft row")
            lacks(self, f'"{row}"', keymap, row + " has a default key")
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertLess(chrome.index("previewDrafts = ShellPreview.AddRows(registry, folder);"),
                        chrome.index("d03Drafts = [.. d03Drafts, .. ShellRows.AddOlderDrafts(registry, folder)];"))
        older = body(text(PROJECT / "D03" / "ShellRows.cs"), "public static IReadOnlyList<string> AddOlderDrafts", "public static bool Handles")
        has(self, "if (!On || ShellChrome.SampleOn)", older)
        has(self, "!registry.Commands.ContainsKey(id)", older)

    def test_the_keymap_file_is_applied_as_a_layout_step(self):
        """file.keymap.apply (D03-P-02): the sample keymap file under design/keymaps/ applied as one layout-history step
        named "Key bindings"; with D02 on, the shell's layout history keeps the key set in force. Console test
        D03A7KeymapFileIsOneLayoutStep."""
        rows = text(PROJECT / "D03" / "RowsA.cs")
        has(self, 'public const string KeymapFileRow = "file.keymap.apply";', rows)
        has(self, "KeymapFileRow => KeySets.Unavailable(KeySetNames?.Invoke(), KeySetOf(argument)),", rows)
        chrome = text(PROJECT / "ShellChrome.cs")
        has(self, "RowsA.ApplyKeySet = name => KeySets.AsLayoutStep(sample != null ? sample.Demo.Tracker : layoutTracker, () => UseKeySet(name));", chrome)
        has(self, "() => KeySets.LayoutPart(keySets, ShellJumble.On)", chrome)
        has(self, "v => { if (KeySets.Restores(keySets, ShellJumble.On, v)) UseKeySet(v); }", chrome)
        self.assertTrue((LAB / "data" / "design" / "keymaps" / "left-hand.json").exists())
        has(self, '("D03A7KeymapFileIsOneLayoutStep", D03A7KeymapFileIsOneLayoutStep)', text(LAB / "tests" / "D03ATests.cs"))

    def test_the_consequence_checks_point_at_their_console_tests(self):
        """ADR-D01's engineering checks on the shell side (D03-P-42): each rule is held by a console test that the shell
        shares through its model; the shell uses that model. Live bindings adding no undo step has no console test yet
        (reported, not claimed here)."""
        program = text(LAB / "tests" / "Program.cs")
        held = (
            # the settle interval: no commit of a preview replaced within it
            ("A5SessionPreviewAndTwoHistories", "tests/A5FrameTests.cs", '"settle"'),
            # partial undo and multi-step rollback are append-only
            ("A5SessionPreviewAndTwoHistories", "tests/A5FrameTests.cs", '"roll"'),
            # the two histories never mix
            ("A5SessionPreviewAndTwoHistories", "tests/A5FrameTests.cs", '"layout undo and redo"'),
            # no key both runs and commits in one context
            ("A5EditorQueueResultsAndKeyRules", "tests/A5EditorTests.cs", '"a shipped key both runs and commits"'),
            # a package from others is refused at solving preview
            ("A5EditorPackagesMountsSlotsAndConsole", "tests/A5EditorTests.cs", '"a package preview in a solving session was not refused"'),
        )
        for name, path, message in held:
            has(self, f"private static void {name}()", text(LAB / path), f"{name} is gone")
            has(self, message, text(LAB / path), f"{name} no longer holds its rule")
        chrome = text(PROJECT / "ShellChrome.cs")
        # The shell carries the same models: one move history and one layout history, apart; the keymap the key rule
        # checks; the preview model that the part's judgement follows.
        has(self, "HistoryPanel? history = Moves == null ? null : new HistoryPanel(Moves, layouts, () => frame.Tokens);", chrome)
        has(self, 'Keymap.Load(Path.Combine(folder, "keymap.json"), registry)', chrome)
        has(self, "var model = new PreviewModel { Head = () => (int)revision(), Releases = jumble.Releases };", text(PROJECT / "D02" / "ShellPreview.cs"))


class ReadMinors(unittest.TestCase):
    def test_track_as_handed_over_state_is_let_go_with_the_shell(self):
        """The integrator's read of the phase 2 head, minor 2: RowsA's statics are cleared when the shell's frame leaves the
        tree, so none of them can outlive its shell."""
        rows = text(PROJECT / "D03" / "RowsA.cs")
        forget = body(rows, "internal static void Forget(object frame)", "public bool Handles")
        # Only the shell that handed its state over lets it go (minor 2 of the phase 3 read).
        self.assertLess(forget.index("if (!ReferenceEquals(Owner, frame))"), forget.index("Dock = null;"))
        for name in ("Owner", "Dock", "Look", "Keys", "KeySetNames", "ApplyKeySet"):
            has(self, f"{name} = null;", forget)
        chrome = text(PROJECT / "ShellChrome.cs")
        has(self, "RowsA.Owner = frame;", chrome)
        has(self, "frame.TreeExiting += () => RowsA.Forget(frame);", chrome)


class A6(unittest.TestCase):
    """A6 (D03-P-41 part, D03-E-04 part): long lists and backslash input in the palette."""

    def test_the_long_lists_build_the_rows_in_view_and_the_palette_takes_backslash_input(self):
        """The palette builds a window of its shown rows (LongLists.PaletteFirst); History past LongLists.From entries
        builds the entries in view by the scroll (VirtualRows.Range, Model/Gallery.cs, read only) with spacers; the
        palette's typed line takes D2's expansion (SymbolKeys.Attach). The gallery's VirtualList draws text rows only,
        so the palette and History keep their own rows and share its range rule. Console test
        D03A6LongListsBuildTheRowsInView; d03-ui LongHistoryBuildsTheRowsInView."""
        model = text(LAB / "app" / "Chrome" / "Model" / "Commands.cs")
        has(self, "entries > From ? VirtualRows.Range(entries, rowHeight, offset, viewHeight > 0 ? viewHeight : rowHeight * Unlaid)", model)
        history_panel = text(LAB / "app" / "Chrome" / "Ui" / "SessionPanels.cs")
        # The major of the phase 3 read: the dock builds again on its first layout and every resize, not only on scroll.
        has(self, "scroll.Resized += Follow;", history_panel)
        has(self, "scroll.GetVScrollBar().ValueChanged += _ => Follow();", history_panel)
        has(self, "if (!LongLists.Built(place, built)) continue;", history_panel)
        palette = text(LAB / "app" / "Chrome" / "Ui" / "CommandPalette.cs")
        has(self, "SymbolKeys.Attach(Query);", palette)
        has(self, "int first = LongLists.PaletteFirst(Selected, Rows.Count, Shown);", palette)
        history = body(text(LAB / "app" / "Chrome" / "Ui" / "SessionPanels.cs"), "public sealed partial class HistoryPanel", "private Control CompletionRow")
        has(self, 'Name = "HistoryBelow"', history)
        has(self, '("D03A6LongListsBuildTheRowsInView", D03A6LongListsBuildTheRowsInView)', text(LAB / "tests" / "D03ATests.cs"))
        has(self, "LongHistoryBuildsTheRowsInView(host, frame, fault);", text(LAB / "app" / "Live" / "D03UiA.cs"))


class A5Scan(unittest.TestCase):
    def test_the_history_dock_has_no_widget_only_action(self):
        """A local copy of A5ScreenChecksKeyboardAndWords' re-check N-7 (tools/looklab/tests/A5SolvingTests.cs) over the
        History dock: every "() => call(" there is Send or Safe.Raise(Command, ...), outside Changed and Draw handlers.
        It caught A6's arrow-bodied Window() in the full tier of 5855d74e."""
        panels = text(LAB / "app" / "Chrome" / "Ui" / "SessionPanels.cs")
        dock = body(panels, "public sealed partial class HistoryPanel", "private static Control CursorLine")
        actions = 0
        for m in re.finditer(r"(?P<before>[^\n]{0,24})\(\) => (?P<call>[A-Za-z_][A-Za-z_.]*)\((?P<first>[^,)]*)", dock):
            if m["before"].endswith("Changed += ") or m["before"].endswith("Draw += "):
                continue
            actions += 1
            self.assertTrue(m["call"] == "Send" or (m["call"] == "Safe.Raise" and m["first"] == "Command"),
                            f"a widget-only action calls {m['call']}({m['first']}")
        self.assertGreaterEqual(actions, 2)


class A2SiblingRows(unittest.TestCase):
    def test_the_sample_docks_other_history_rows_reach_the_sample_history(self):
        """Minor 4 of the phase 3 read: the sample dock's other rows (partial undo, rollback, branch select and replay,
        show and toggle) are not kept for the real session, so the host's router hands them to sample mode's arm, which
        carries them out on the sample history (LabDemo.Execute). No arm before it takes a session row except
        ShellSession's own four (timer, practice, completion)."""
        mount = text(LAB / "app" / "Live" / "SampleMount.cs")
        demo = text(LAB / "app" / "Live" / "LabDemo.cs")
        has(self, 'Kept = new HashSet<string>(StringComparer.Ordinal) { "session.undo", "session.redo" };', mount)
        handles = demo[demo.index("public static bool Handles"):demo.index("public InputSurface Surface")]
        for row in ("session.undo.partial", "session.rollback", "session.branch.select", "session.branch.replay", "history.show", "history.entry.toggle"):
            has(self, f'"{row}"', handles)
        has(self, 'case "session.undo.partial": Moved(Moves.StepBack(), "Nothing to step back in"); break;', demo)
        chrome = text(PROJECT / "ShellChrome.cs")
        has(self, "case var handled when sample != null && sample.Handles(handled): sample.Execute(command, argument); break;", chrome)
        session = text(PROJECT / "D02" / "ShellSession.cs")
        rows = session[session.index("Rows.UnionWith"):session.index("ShellSession.frame = frame;")]
        self.assertEqual(set(re.findall(r'"(session\.[a-z_.]+)"', rows)), {"session.timer.start", "session.timer.stop", "session.timer.toggle", "session.practice", "session.completion"})


# A3's focus allowlist: the sites in Chrome/Ui/ that set a control's focus mode to none, counted per file, as A0 found
# them. The list may only shrink, and it matches the sites exactly (C2): track A cleared its button sites in A3 (CommandPalette.cs, KeyMapPanel.cs; the commit
# bar's scrub slider in SessionPanels.cs is no button), D4 cleared ScriptWidgets.cs's, and C6 clears its own.
FOCUS_ALLOWLIST = {
    "CapGrips.cs": 1,  # the grips lie in the views; the turning keys and the ring make the same turns
    "ChromeFrame.cs": 1,
    "DraftLine.cs": 4,
    "FrameParts.cs": 1,  # the band's buttons while the pointer presses, so that they take no keys from the view; the next key makes Tab reach them
    "FrameSeats.cs": 1,  # the tools of a column while the pointer presses, as the band's buttons; the next key makes Tab reach them
    "OrbitRail.cs": 1,  # the cells while the pointer lies over them, as the band's buttons; F7 and Tab reach them
    "HeldLineUi.cs": 1,  # its buttons while the pointer presses, as the band's; the next key makes Tab reach them
    "LocksPanel.cs": 1,  # no site: it asks whether the control to go back to takes the keys
    "NuBand.cs": 1,
    "PanelStateBox.cs": 1,
    "PlanFields.cs": 1,  # no site: it asks whether the control to go back to takes the keys
    "ResearchPane.cs": 1,  # the line of the box that is typed in, kept while it is scrolled out of sight: Tab goes past what nobody sees
    "RunLine.cs": 1,  # a line that holds no result; one that holds a result is reached by Tab
    "SessionPanels.cs": 1,
    "ShortcutSheet.cs": 1,
    "StyleLayers.cs": 1,  # what a style draws round the parts holds no control of the window
    "SolvingSurface.cs": 2,  # a role of the open solve is reached by Tab; only under the pointer it takes no keyboard, so a click leaves that where it is
}


class Focus(unittest.TestCase):
    def test_focus_none_sites_match_the_list(self):
        found = {}
        for path in sorted((LAB / "app" / "Chrome" / "Ui").glob("*.cs")):
            count = text(path).count("FocusModeEnum.None")
            if count:
                found[path.name] = count
        for name, count in found.items():
            self.assertLessEqual(count, FOCUS_ALLOWLIST.get(name, 0), f"{name}: a new focus-none site; give it keyboard reach")
        # C2 (integrator, phase 3 read): the list is exact, so a cleared site also removes its entry here.
        self.assertEqual(found, FOCUS_ALLOWLIST, "the focus allowlist is not the sites in Chrome/Ui/; update it to match")


class FixWorkspaceLabels(unittest.TestCase):
    def test_every_workspace_label_names_its_workspace(self):
        """Reduced run, defect 1: a workspace.set label is "Room: " (ADR-D03.7, revision 7), or "Workspace: " for a layout
        that is no room, and the name workspaces.json gives its layout id
        (key 4 and the workspace radial read "Reference" while the workspace is "Learn"); no key changes."""
        design = LAB / "data" / "design"
        names = {w["id"]: w["name"] for w in json.loads(text(design / "workspaces.json"))["workspaces"]}
        keymap = json.loads(text(design / "keymap.json"))
        rows = [b for b in keymap["bindings"] if b["command"] == "workspace.set"]
        rows += [e for r in keymap["radials"].values() for e in r["entries"] if e["command"] == "workspace.set"]
        checked = 0
        for row in rows:
            layout = row["argument"].removeprefix("layout:")
            if layout in names:
                room = layout in {"solve", "script", "analyse", "finish-"}
                self.assertEqual(row["label"], ("Room: " if room else "Workspace: ") + names[layout], row["argument"])
                checked += 1
        self.assertEqual(checked, 11)
        keys = {b["argument"]: b["key"] for b in keymap["bindings"] if b["command"] == "workspace.set"}
        self.assertEqual([keys["layout:" + i] for i in ("solve", "script", "analyse", "reference", "finish-")], list("12345"))


class FixRadialTip(unittest.TestCase):
    def test_a_radial_entry_with_its_own_label_shows_it(self):
        """Reduced run, defect 2: the workspace radial's items all showed workspace.set's registry note. An entry with its
        own label shows that label as its tooltip; one without keeps the command's help; the unavailable branch stays."""
        model = text(LAB / "app" / "Chrome" / "Model" / "Commands.cs")
        has(self, "public string TipOf(RadialEntry entry) => entry.Label ?? commands[entry.Command].Help;", model)
        sheet = LAB / "app" / "Chrome" / "Ui" / "ShortcutSheet.cs"
        line = '            button.TooltipText = why == null ? registry.TipOf(entry) : "Unavailable: " + why;'
        has(self, line, text(sheet))
        has(self, "(nameof(D03AFixRadialTipIsTheEntryLabel), D03AFixRadialTipIsTheEntryLabel)", text(LAB / "tests" / "D03ATests.cs"))

    def test_the_shortcut_sheet_itself_is_unchanged(self):
        """Part 1 was granted ShortcutSheet.cs's tooltip line only. Part 2 assigns the file to track A (framework
        section 12.1), and A15 changes its radial overlay for menus in sectors. W1 puts the shortcut sheet above
        that overlay under ChromeOverlay.Sheet so its contents can scroll. The owner's Q2.2 changes its sentence on which
        view the keys act on. GRAPHITE.7 gives its title and its keys the theme types of a sheet. Pin that revision of the sheet."""
        sheet = (LAB / "app" / "Chrome" / "Ui" / "ShortcutSheet.cs").read_bytes().decode("utf-8")
        head = sheet[:sheet.index("public sealed partial class RadialOverlay")]
        self.assertEqual(hashlib.sha256(head.encode("utf-8")).hexdigest(),
                         "af8b9e7168f57272a99da5662f0a1564af1f7ce818d429d21025537909d46c16")
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        self.assertRegex(framework, r"to A: `Chrome/Model/RadialHold\.cs`, `GripFrame\.cs`, `ContextMenus\.cs`; `Chrome/Ui/ShortcutSheet\.cs`")


class FixEscapeDoesOneThing(unittest.TestCase):
    def test_one_escape_closes_the_topmost_transient_or_cancels(self):
        """Reduced run, defect 3: one Escape unpinned the key map and also cancelled the latest task, because the unpin sat
        outside the else-if chain; after Enter ran a palette row that pinned the key map, the next Escape did both. One
        Escape does one thing: an open overlay, then the window of the record, then the pinned key map, then a side panel's drawer (Q2.1), then the tuning panel's live change, then the
        slice that was let go and is being checked (K2 P7), then the loose step of the row (ADR round, P1), then the preview
        (K2 P2, the owner's pick B1.3: a preview goes before a job's stop is made ready), then an orbit's page that has the keyboard, then the wait of a script for a
        click (K2), then cancel
        (ADR-D01.26, "Esc cancels", when nothing is open), then focus mode, then the maximised pair."""
        shell = text(PROJECT / "ShellChrome.cs")
        case = shell.split('case "transient.close":')[1].split("break;")[0]
        steps = [l.strip() for l in case.splitlines() if l.strip() and not l.strip().startswith("//")]
        self.assertTrue(steps[0].startswith("if (frame.OpenOverlay is { } open) open.Close();"), steps)
        self.assertTrue(all(step.startswith("else if (") for step in steps[1:]), steps)
        # K2 gap 11w: the window of the solve's record lies under every overlay and over all the rest.
        self.assertEqual(steps[1], "else if (ShellAdapters.Record.Escape()) { }")
        self.assertEqual(steps[2], "else if (keyMap is { Shown.Pinned: true }) keyMap.Shown.Pin(false);")
        order = ["frame.OpenOverlay", "Record.Escape()", "Shown.Pinned", "frame.CloseDrawer()", "Tuning.Escape()", "ShellSlice.Escape()", "Steps.Escape()", "_preview is { Pending: true }", "Rail.Escape()", "Views.Escape()", "CancelLatest()",
                 "frame.Model.FocusMode", "frame.Model.PairMaximised"]
        self.assertEqual([next(i for i, step in enumerate(steps) if word in step) for word in order], list(range(13)))


class FixTypedHint(unittest.TestCase):
    """Reduced run, fix 5: the Local view's frozen hint (ADR-D02.12, jumble-words.json local.empty) reads
    "... F1 › jumble.cap.name <id>", where the screen asks for a cell (C###, CapNaming.Ask); typed as written, without ">", it was only a search filter that matched nothing.
    A filter whose first word is exactly a row id, with an argument after it and no search hit, reads as typed mode:
    the list shows typed mode's one row before Enter, and Enter runs it through the same path. Every other filter is a
    search (integrator's option a)."""

    def hint_filter(self):
        words = json.loads(text(LAB / "data" / "design" / "jumble-words.json"))["sentences"]
        hint = next(w["text"] for w in words if w["id"] == "local.empty")
        return hint.split("\u203a ", 1)[1].replace("<id>", "C92")

    def test_the_hints_phrase_is_no_search_hit(self):
        """If the search ever matches the hint's whole phrase, the phrase would stay a search: this check fails then."""
        self.assertEqual(self.hint_filter(), "jumble.cap.name C92")
        terms = self.hint_filter().lower().split()
        rows = []
        for name in (ROOT / "docs" / "progress" / "1.0" / "command-table.json",
                     *(LAB / "data" / "design" / f for f in ("command-rows-d02.json", "command-rows-draft.json",
                                                             "command-rows-d03.json"))):
            rows += [(r["id"], r["label"]) for r in json.loads(text(name))["commands"]]
        self.assertEqual([i for i, label in rows if all(t in i.lower() or t in label.lower() for t in terms)], [])

    def test_the_palette_lists_and_runs_the_typed_row(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "Commands.cs")
        has(self, "public string? AsTyped(string text)", model)
        has(self, "public IReadOnlyList<PaletteRow> Find(string text)", model)
        has(self, "text = AsTyped(text) ?? text;", model)
        palette = text(LAB / "app" / "Chrome" / "Ui" / "CommandPalette.cs")
        find = palette.split("private IReadOnlyList<PaletteRow> Find()")[1].split("\n    }\n")[0]
        has(self, "return Model.Find(Query.Text);", find)
        lacks(self, "Typed mode", find)
        has(self, "(nameof(D03AFixTypedHintNamesTheCap), D03AFixTypedHintNamesTheCap)", text(LAB / "tests" / "D03ATests.cs"))
        has(self, "PaletteRunsTheHintAsWritten(host, frame, fault);", text(LAB / "app" / "Live" / "D03UiA.cs"))


class A9(unittest.TestCase):
    """Part 2, A9 (ADR-D03.52; T5-Q9): one reader for a typed call. A line is a call only when it begins with a whole
    command id; its arguments are read bare, quoted or in the echoed call form and joined by ":"."""

    def test_the_palette_reads_a_call_through_one_reader(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "Commands.cs")
        has(self, "public static class CallLine", model)
        has(self, "public static TypedCall? Read(string text, CommandRegistry registry)", model)
        has(self, "if (!registry.Commands.TryGetValue(head, out ChromeCommand? command)) return null;", model)
        typed = model.split("public string? AsTyped(string text)")[1].split("\n    }\n")[0]
        has(self, "CallLine.Read(text, registry) is not { } call", typed)
        find = model.split("public IReadOnlyList<PaletteRow> Find(string text)")[1].split("\n    }\n")[0]
        has(self, "if (CallLine.Read(text, registry) is { } call)", find)
        # The reader runs no row and guesses no command: it holds no handler and no label lookup.
        reader = model.split("public static class CallLine")[1].split("\n}\n")[0]
        for word in ("Label", "Execute", "Run(", "Rows("):
            lacks(self, word, reader)
        has(self, "(nameof(D03A9PaletteReadsACall), D03A9PaletteReadsACall)", text(LAB / "tests" / "D03ATests.cs"))

    def test_the_table_lists_the_arguments_the_reader_splits_by(self):
        rows = {r["id"]: r for r in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertEqual(list(rows["buffer.assign"]["arguments"].items()), [("role", "A|B"), ("position", "PositionId")])
        # An expression keeps its spaces: its first argument is no closed kind.
        self.assertEqual(next(iter(rows["filter.preview"]["arguments"].values())), "FilterRef")

    def test_the_strips_words_find_their_rows(self):
        aliases = json.loads(text(LAB / "data" / "design" / "command-labels.json"))["aliases"]
        self.assertIn("wanted", aliases["target.current.set"])
        self.assertIn("position", aliases["buffer.assign"])
        self.assertIn("role", aliases["buffer.assign"])


class A10(unittest.TestCase):
    """Part 2, A10 (ADR-D03.43; T4-Q6): every key that runs a row reports itself, in the notice and in the status line
    of the view it was routed to. An unbound key's "no binding" is the command layer's (K2)."""

    def test_the_shell_reports_each_key_through_one_path(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        has(self, "void RunKey(string key, string command, string? argument, string? label, UserEvent? asked)", chrome)
        # The key's row is its binding's, or the orbit's lock on a rail cell (A14): either way one RunKey.
        has(self, "RunKey(binding.Key, row.Command, row.Argument, row.Label, UserEvent.Key(binding.Key));", chrome)
        has(self, 'frame.HostKeys["E"] = () => RunKey("E", "target.current.set", null, null, null);', chrome)
        run = chrome.split("void RunKey(")[1].split("\n        }\n")[0]
        has(self, "if (!ShellJumble.On) return;", run)
        has(self, "frame.SayKey(KeyNotice.Line(", run)
        # The key path runs the row exactly once and through the same gate as every other source.
        self.assertEqual(run.count("ExecuteAt("), 1)

    def test_the_notice_is_also_the_routed_views_status_line(self):
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        has(self, "public void SayKey(string line, bool warning = false)", frame)
        # The owner's Q2.2: the keys go to the view that was chosen, wherever the pointer is.
        has(self, "public void SayKey(string line, bool warning = false) => SayIn(RoutedView, line, warning);", frame)
        has(self, "if (view != null && IsInstanceValid(view)) { noted = view; view.KeyNote = line; }", frame)
        # A21: a key's notice still comes first; a shortened label's full text is next (FullText.Line).
        has(self, "Status.Text = FullText.Line(keyNote, fullText, StatusLine.Compose(head, named, status.Values));", frame)
        has(self, "public static string Line(string? keyNote, string? full, string composed) => keyNote ?? full ?? composed;",
            text(LAB / "app" / "Chrome" / "Model" / "FullText.cs"))
        has(self, "message = null; ClearKeyNote(); }", frame)

    def test_the_line_is_in_labels_and_about_twelve_words(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "KeyNotice.cs")
        has(self, "public const int Words = 12;", model)
        has(self, "public static bool InLabels(string line)", model)
        lacks(self, "using Godot", model)
        has(self, "(nameof(D03A10AKeyReportsItself), D03A10AKeyReportsItself)", text(LAB / "tests" / "D03ATests.cs"))
        # Every binding's label fits the budget before any result (the console test checks the same on the registry).
        for binding in json.loads(text(LAB / "data" / "design" / "keymap.json"))["bindings"]:
            self.assertLessEqual(len((binding.get("label") or "").split()), 8, binding)


class A11(unittest.TestCase):
    """Part 2, A11 (ADR-D03.53; T5-Q11 (2), T1-K1, T5-K2): Esc closes the innermost transient; with nothing open and a
    job running the first Esc arms the stop and the second stops the armed job; any other input disarms."""

    def test_the_escape_chain_arms_before_it_stops(self):
        shell = text(PROJECT / "ShellChrome.cs")
        case = shell.split('case "transient.close":')[1].split("break;")[0]
        has(self, "(sample.Inspect.Feedback.ArmsFirst ? EscStops(sample.Inspect.Feedback) : sample.Inspect.Feedback.CancelLatest())", case)
        # Everything that closes something stands before it in the else-if chain, so such an Esc never arms or stops.
        self.assertLess(case.index("Tuning.Escape()"), case.index("EscStops("))
        stops = shell.split("bool EscStops(FeedbackModel feedback)")[1].split("\n        }\n")[0]
        has(self, "switch (EscArm.Press(feedback))", stops)
        lacks(self, "CancelLatest", stops)
        has(self, "jobs.ArmsFirst = true; _stopArm = jobs;", shell)
        has(self, "if (ShellJumble.On && sample != null)", shell)

    def test_any_other_input_lets_the_arm_go(self):
        shell = text(PROJECT / "ShellChrome.cs")
        has(self, "if (command != KeyMapModel.StopRow) _stopArm?.Disarm();", shell)
        saw = shell.split("internal void SawInput(InputEvent input)")[1].split("\n    }\n")[0]
        has(self, "if (input is InputEventMouseButton { Pressed: true }) { jobs.Disarm(); return; }", saw)
        has(self, "?.Command != KeyMapModel.StopRow) jobs.Disarm();", saw)
        window = text(PROJECT / "Shell.cs")
        # K2 P4-09: before it stands only the check of a key that was down when the window lost the focus: such a key is no
        # input of the solver's until it was let go once.
        head = window.split("public override void _Input(InputEvent @event)")[1].split("_chrome?.TakePreviewKey(previewKey)")[0]
        has(self, "_chrome?.SawInput(@event);", head)
        self.assertEqual(head.count("return;"), 1)
        self.assertLess(head.index("if (!Counts(@event))"), head.index("return;"))
        self.assertLess(head.index("return;"), head.index("_chrome?.SawInput(@event);"))

    def test_the_arm_is_drawn_on_the_job_and_on_the_keycap(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "Inspect.cs")
        has(self, "public int? Armed { get; private set; }", model)
        has(self, "if (ended && Armed == id) Armed = null;", model)
        arm = text(LAB / "app" / "Chrome" / "Model" / "EscArm.cs")
        has(self, "if (feedback.Armed == latest.Id) return feedback.Cancel(latest.Id) ? EscStep.Stopped : EscStep.Nothing;", arm)
        has(self, "bool armed = task.State == TaskState.Running && Model.Armed == task.Id;", text(LAB / "app" / "Chrome" / "Ui" / "InspectorPanels.cs"))
        keys = text(LAB / "app" / "Chrome" / "Model" / "KeyMap.cs")
        has(self, "public enum KeyCapState { Bound, Unbound, Held, OutOfContext, Twist, Disclosed, Armed }", keys)
        has(self, 'public const string StopRow = "transient.close";', keys)
        panel = text(LAB / "app" / "Chrome" / "Ui" / "KeyMapPanel.cs")
        has(self, "public Func<bool>? StopArmed { get; set; }", panel)
        has(self, "(nameof(D03A11EscArmsThenStops), D03A11EscArmsThenStops)", text(LAB / "tests" / "D03ATests.cs"))


class A13(unittest.TestCase):
    """Part 2, A13 (ADR-D03.7, .50, .51; T5-Q7, T5-Q8): with D02 on the shell lays the D03 key overlay over the default
    keys. No key runs workspace.set; T and D are let go; the finder has one key."""

    def overlaid(self):
        """The overlay applied as Keymap.Parse applies an override file: a binding replaces the default on its key and
        context, and one with the empty command removes it; a radial of the same id replaces the default's."""
        design = LAB / "data" / "design"
        base = json.loads(text(design / "keymap.json"))
        over = json.loads(text(design / "keymap-d03.json"))
        self.assertEqual(set(over), {"format", "version", "radials", "bindings"})
        bindings = list(base["bindings"])
        for b in over["bindings"]:
            bindings = [x for x in bindings if not (x["key"] == b["key"] and x["context"] == b["context"])]
            if b["command"] != "":
                bindings.append(b)
        radials = {**base["radials"], **over["radials"]}
        return base, bindings, radials

    def test_no_key_runs_workspace_set(self):
        base, bindings, radials = self.overlaid()
        self.assertEqual([b for b in bindings if b["command"] == "workspace.set"], [])
        self.assertEqual([e for r in radials.values() for e in r["entries"] if e["command"] == "workspace.set"], [])
        was = [b for b in base["bindings"] if b["command"] == "workspace.set"]
        self.assertEqual(len(was), 7)
        now = {(b["key"], b["context"]): b for b in bindings}
        for b in was:
            new = now[(b["key"], b["context"])]
            if b["argument"] == "layout:focus":
                self.assertEqual((new["command"], new.get("argument")), ("layout.focus.toggle", None))
            elif b["argument"] == "layout:maximise":
                self.assertEqual((new["command"], new.get("argument")), ("layout.maximise.toggle", None))
            else:
                self.assertEqual((new["command"], new["argument"], new["label"]), ("work.layout.set", b["argument"], b["label"]))
        table = {r["id"]: r for r in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertEqual((table["work.layout.set"]["undo"], table["workspace.set"]["undo"]), ("none", "workspace"))

    def test_t_and_d_are_let_go_and_the_finder_has_one_key(self):
        base, bindings, _ = self.overlaid()
        taken = {(b["key"], b["context"]) for b in bindings}
        self.assertNotIn(("T", "global"), taken)
        self.assertNotIn(("D", "global"), taken)
        self.assertEqual([b for b in bindings if b["command"] == "density.preset.set"], [])
        self.assertEqual([b["key"] for b in bindings if b["command"] == "command.find"], ["Space", "Ctrl+K"])
        # Every other default binding stands.
        for b in base["bindings"]:
            if b["command"] != "workspace.set" and (b["key"], b["context"]) not in (("T", "global"), ("D", "global")):
                self.assertIn(b, bindings)

    def test_the_shell_applies_the_overlay_and_carries_the_rows_out(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        has(self, "if (ShellJumble.On) keymap = Keymap.Load(Path.Combine(folder, RowsA.KeyOverlay), registry, keymap);", chrome)
        # The overlay is in force before sample mode and the key sets take the keys as their defaults.
        self.assertLess(chrome.index("RowsA.KeyOverlay"), chrome.index("sample = Sample = new SampleMount("))
        self.assertLess(chrome.index("RowsA.KeyOverlay"), chrome.index("keySets = KeySets.Load("))
        # A20: theme.select also takes a family's id, so its arm gives a reason; density's is as it was.
        has(self, "ThemeRows.Row when ShellJumble.On => ThemeRows.Reason(themes.Select(t => t.Id).ToArray(), argument),", chrome)
        has(self, '"density.preset.set" when ShellJumble.On => null,', chrome)
        rows = text(PROJECT / "D03" / "RowsA.cs")
        has(self, 'public const string LayoutRow = "work.layout.set", FocusRow = "layout.focus.toggle", MaximiseRow = "layout.maximise.toggle";', rows)
        has(self, 'public const string KeyOverlay = "keymap-d03.json";', rows)
        has(self, "if (!Frame!.SelectWorkspace(layout)) Frame.Say(", rows)
        lacks(self, '"workspace.set"', rows)
        d03 = {r["id"]: r for r in json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"]}
        for row in ("layout.focus.toggle", "layout.maximise.toggle"):
            self.assertEqual(d03[row]["request"], "CR-D03-5")
        has(self, "(nameof(D03A13LayoutKeysLeaveWorkspaceSet), D03A13LayoutKeysLeaveWorkspaceSet)", text(LAB / "tests" / "D03ATests.cs"))


class A14(unittest.TestCase):
    """Part 2, A14 (ADR-D03.30; T3-Q4 (A); D03-S-01, S-07 (part), S-10): the core loop's remaining keys, in the two view
    contexts, on sample data. Shift+E steps the Target through the active block's members, C and Shift+C add the piece
    at the Target to the active block and remove it, X and Shift+X protect and release the position at the Target. S
    stays unbound until setup.search is built: its row is in the command table, and S is a seat of the turning keys."""

    KEYS = {"Shift+E": "target.block.next", "C": "block.add_current", "Shift+C": "block.remove",
            "X": "protection.position.protect", "Shift+X": "protection.position.release"}

    def test_the_overlay_binds_the_five_keys_in_the_view_contexts_and_s_stays_unbound(self):
        design = LAB / "data" / "design"
        base = json.loads(text(design / "keymap.json"))
        over = json.loads(text(design / "keymap-d03.json"))
        bound = {(b["key"], b["context"]): b for b in over["bindings"]}
        taken = {(b["key"], b["context"]) for b in base["bindings"]}
        for key, row in self.KEYS.items():
            for context in ("global-view", "local-view"):
                self.assertEqual(bound[(key, context)], {"key": key, "context": context, "command": row})
            # A new key, never a default one taken away; and never frame-wide.
            for context in ("global", "global-view", "local-view", "editor", "preview"):
                self.assertNotIn((key, context), taken)
            self.assertNotIn((key, "global"), bound)
        self.assertEqual([b for b in base["bindings"] + over["bindings"] if b["key"].split("+")[-1] == "S"], [])
        table = {row["id"] for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertLessEqual({"setup.search", "setup.row.use"}, table)
        # Who binds S for setup.search (ADR-D03.30) settles it with the fourth seat (ADR-D02.42) first.
        self.assertIn("S", {seat["key"] for seat in base["seats"]["held"]})
        for keys in [base, over, *(json.loads(text(path)) for path in sorted((design / "keymaps").glob("*.json")))]:
            self.assertNotRegex(json.dumps(keys), r"setup\.(search|row\.use)")

    def test_the_step_is_the_one_request_and_the_other_rows_are_the_tables(self):
        design = LAB / "data" / "design"
        d03 = {row["id"]: row for row in json.loads(text(design / "command-rows-d03.json"))["commands"]}
        table = {row["id"]: row for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertEqual(d03["target.block.next"]["request"], "CR-D03-10")
        self.assertNotIn("target.block.next", table)
        for row in ("block.add_current", "block.remove", "protection.position.protect", "protection.position.release"):
            self.assertIn(row, table)
            self.assertNotIn(row, d03)
        for gone in ("block.piece.add", "block.piece.remove"):
            self.assertNotIn(gone, d03)
        note = json.loads(text(design / "command-rows-d03.json"))["note"]
        has(self, "the block step has Shift+E there", note)

    def test_the_rows_run_on_the_samples_blocks_and_only_in_the_shell(self):
        keys = text(LAB / "app" / "Chrome" / "Model" / "BlockKeys.cs")
        for needs in ('public const string NextRow = "target.block.next", AddRow = "block.add_current", RemoveRow = "block.remove";',
                      # The step passes a member on a buffer, so it never makes an ill-formed tuple.
                      "!OnBuffer(state, BlockPlaces.Where(state, orbit, member))",
                      'public const string ProtectRow = "protection.position.protect", ReleaseRow = "protection.position.release";',
                      "public sealed class PositionLocks",
                      # The step follows the solver's own order: no list of unfinished positions, no residual, no rank.
                      "BlockSet.After(active, "):
            has(self, needs, keys)
        for word in ("Unfinished", "NotHome", "OrderBy", "Level("):
            lacks(self, word, keys)
        solve = text(LAB / "app" / "Live" / "LabSolve.cs")
        has(self, "public void BlockKey(string command, string? argument, string label)", solve)
        has(self, "BlockKeys.Run(command, argument, Demo, Blocks, Locks, Library.Selected, out said)", solve)
        mount = text(LAB / "app" / "Live" / "SampleMount.cs")
        has(self, "public void BlockKey(string command, string? argument) => Solve.BlockKey(command, argument, registry.Commands[command].Label);", mount)
        # Look Lab carries none of the rows: its sample handlers do not name them, so there they stay "not in this build".
        handles = solve[solve.index("public static bool Handles(string command)"):]
        handles = handles[:handles.index(";") + 1]
        for row in self.KEYS.values():
            lacks(self, row, handles)
        lacks(self, "BlockKeys.Handles", solve + mount)
        rows = text(PROJECT / "D03" / "RowsA.cs")
        has(self, "_ when BlockKeys.Handles(command) => RowsC.Sample?.Invoke() != null,", rows)
        has(self, "_ when BlockKeys.Handles(command) => BlockKeys.ArgumentReason(command, argument),", rows)
        has(self, "RowsC.Sample?.Invoke()?.BlockKey(command, argument);", rows)
        has(self, "(nameof(D03A14TheCoreLoopsKeys), D03A14TheCoreLoopsKeys)", text(LAB / "tests" / "D03ATests.cs"))


class A12UsedKeysAreKept(unittest.TestCase):
    """Block 1's read, on A12: the used-key set was stored and restored only by tests, so a restart lost it."""

    def test_look_lab_keeps_the_used_keys_with_the_view(self):
        frame = text(LAB / "app" / "Live" / "LabFrame.cs")
        has(self, 'app.ViewParts["frame.keyuse"] = (() => keys.Disclosure.Store(), v => keys.Disclosure.Restore(v));', frame)
        model = text(LAB / "app" / "Chrome" / "Model" / "KeyMap.cs")
        has(self, "public string Store() => string.Join(", model)
        has(self, "public void Restore(string stored)", model)


class A14TargetStep(unittest.TestCase):
    """E passes Buffer A and Buffer B, as Shift+E does (T3-M2-2)."""

    def test_the_targets_step_passes_both_buffers(self):
        solving = (LAB / "app/Chrome/Model/Solving.cs").read_text(encoding="utf-8")
        self.assertIn("Step(State.Target, State.BufferA, State.BufferB)", solving)
        self.assertIn('"every unfinished position in this orbit is a buffer"', solving)
        # A buffer's own step is not the Target's: BufferSteps passes the Target and the other buffer (K2 P0, R3).
        self.assertIn("if (IsNext(named)) return this.AssignBufferPassing(argument);", solving)

    def test_the_console_test_runs_it(self):
        tests = (LAB / "tests/D03ATests.cs").read_text(encoding="utf-8")
        self.assertEqual(tests.count("D03A14TheTargetStepPassesTheBuffers"), 3)
        self.assertIn('"E with only buffers left"', tests)

    def test_the_framework_says_so(self):
        framework = (ROOT / "docs/progress/1.0/adr-d03-build-framework.md").read_text(encoding="utf-8")
        self.assertIn("E passes Buffer A and Buffer B as well", framework)
        self.assertNotIn("E's own step in the sample does not pass the buffers", framework)


class A14RailLockAndCommitKeys(unittest.TestCase):
    """X on a hovered rail cell is the orbit's lock (ADR-D03.30), and the commit keys raise operation.execute
    (ADR-D03.32, D03-P-24)."""

    def test_the_default_keymap_carries_the_commit_keys(self):
        keymap = json.loads((LAB / "data/design/keymap.json").read_text(encoding="utf-8"))
        bound = {(b["key"], b["context"]): b["command"] for b in keymap["bindings"]}
        self.assertEqual(bound[("Ctrl+Enter", "global")], "operation.execute")
        self.assertEqual(bound[("Ctrl+Enter", "editor")], "operation.preview")
        self.assertEqual(bound[("Ctrl+Shift+Enter", "editor")], "operation.execute")
        self.assertNotIn(("Ctrl+Shift+Enter", "global"), bound)
        self.assertNotIn("operation.preview.commit", bound.values())
        overlay = json.loads((LAB / "data/design/keymap-d03.json").read_text(encoding="utf-8"))
        self.assertFalse([b for b in overlay["bindings"] if b["key"] in ("Ctrl+Enter", "Ctrl+Shift+Enter")])

    def test_the_key_rules_name_both_commit_rows(self):
        editor = (LAB / "app/Chrome/Model/Editor.cs").read_text(encoding="utf-8")
        self.assertIn('public const string Commit = "operation.execute";', editor)
        self.assertIn('public static bool Commits(string command) => command is Commit or "operation.preview.commit";', editor)

    def test_the_hosts_hint_and_raise_the_commit_row(self):
        for name in ("LabDemo.cs", "LabFrame.cs", "SampleMount.cs"):
            source = (LAB / "app/Live" / name).read_text(encoding="utf-8")
            self.assertIn("KeysFor(KeyRules.Commit, null)", source, name)
            self.assertNotIn('KeysFor("operation.preview.commit"', source, name)
        scripts = (LAB / "app/Live/LabScripts.cs").read_text(encoding="utf-8")
        self.assertIn("Editor.CommitKey += () => run(KeyRules.Commit, null);", scripts)
        shell = (PROJECT / "ShellChrome.cs").read_text(encoding="utf-8")
        self.assertEqual(shell.count("KeysFor(KeyRules.Commit, null)"), 2)
        # The frame decides which key a pending preview takes, so the d03-ui lane drives the decision; the shell names the rows.
        self.assertIn("internal static bool PreviewRow(string command) => ShellPreview.Handles(command);", shell)
        self.assertIn("if (Frame.PreviewKey(name, PreviewRow) is not { } binding) return false;", shell)
        frame = (LAB / "app/Chrome/Ui/ChromeFrame.cs").read_text(encoding="utf-8")
        self.assertIn("public Binding? PreviewKey(string key, Func<string, bool> previewRow) =>\n"
                      "        KeyCapture == null && OpenOverlay == null && GetViewport()?.GuiGetFocusOwner() is not (LineEdit or TextEdit) && !ControlKeeps(key)\n"
                      "        && Keys?.Resolve(key, KeyContexts()) is { } binding && previewRow(binding.Command) ? binding : null;", frame)
        ui = (LAB / "app/Live/D03UiA.cs").read_text(encoding="utf-8")
        self.assertEqual(ui.count("CommitKeysOnTheFramesKeyPath(host, frame, fault);"), 1)
        self.assertIn('Require(frame.Press("Ctrl+Enter") && ran.SequenceEqual(new[] { KeyRules.Commit }), fault,', ui)
        self.assertIn("Require(own.Preview.Pending == null && own.Moves.Entries.Count == entries + 1, fault,", ui)

    def test_x_on_a_hovered_rail_cell_is_the_orbits_lock(self):
        keys = (LAB / "app/Chrome/Model/BlockKeys.cs").read_text(encoding="utf-8")
        self.assertIn('OrbitSetRow = "protection.orbit.set", OrbitUnlockRow = "protection.orbit.unlock"', keys)
        self.assertIn("public static (string Command, string Argument)? OnRail(", keys)
        # The solving surface asks the rail, the sample mount hands that on, and the shell asks on its key path alone.
        solve = (LAB / "app/Live/LabSolve.cs").read_text(encoding="utf-8")
        self.assertIn("public Binding KeyRow(Binding binding) =>\n"
                      "        BlockKeys.OnRail(binding.Command, binding.Argument, Rail.Hovered, Demo.State) is { } onRail\n"
                      "            ? binding with { Command = onRail.Command, Argument = onRail.Argument, Label = null } : binding;", solve)
        mount = (LAB / "app/Live/SampleMount.cs").read_text(encoding="utf-8")
        self.assertIn("public Binding KeyRow(Binding binding) => Solve.KeyRow(binding);", mount)
        shell = (PROJECT / "ShellChrome.cs").read_text(encoding="utf-8")
        self.assertEqual(shell.count("KeyRow("), 1)
        self.assertNotIn("OnRail(", shell)
        self.assertIn("Binding row = sample?.KeyRow(binding) ?? binding;\n"
                      "            RunKey(binding.Key, row.Command, row.Argument, row.Label, UserEvent.Key(binding.Key));", shell)

    def test_x_on_a_rail_cell_works_before_any_view_was_hovered(self):
        # ADR-D03.36 (the read of block 3): the chain gains Global's context only while the host says so, and the shell
        # says so only while the pointer is on a rail cell, so a run driven by keys alone keeps its keys.
        model = (LAB / "app/Chrome/Model/Commands.cs").read_text(encoding="utf-8")
        self.assertIn("public static IReadOnlyList<string> Chain(IEnumerable<string>? host, string? chosen)", model)
        frame = (LAB / "app/Chrome/Ui/ChromeFrame.cs").read_text(encoding="utf-8")
        self.assertIn("Contexts() : null, ViewChoice.Context(choice.Chosen));", frame)
        # The owner's Q2.2: no source routes a key by the view under the pointer.
        for path in [*(LAB / "app").rglob("*.cs"), *PROJECT.rglob("*.cs")]:
            for word in ("ViewKeysWithoutHover", "HoveredView", "PointedView"):
                self.assertNotIn(word, path.read_text(encoding="utf-8"), path.name)
        ui = (LAB / "app/Live/D03UiA.cs").read_text(encoding="utf-8")
        self.assertEqual(ui.count("XOnARailCellIsTheOrbitsLock(host, frame, fault);"), 1)
        self.assertIn('Require(frame.Press("X") && ran.SequenceEqual(new[] { BlockKeys.OrbitSetRow + " " + name }), fault,', ui)
        tests = (LAB / "tests/D03ATests.cs").read_text(encoding="utf-8")
        self.assertEqual(tests.count("D03A14AViewKeyOnARailCellBeforeAnyHover"), 3)

    def test_the_console_tests_run_them(self):
        tests = (LAB / "tests/D03ATests.cs").read_text(encoding="utf-8")
        for name in ("D03A14XOnAHoveredRailCell", "D03P24TheCommitKeys"):
            self.assertEqual(tests.count(name), 3, name)

    def test_the_framework_records_both(self):
        framework = (ROOT / "docs/progress/1.0/adr-d03-build-framework.md").read_text(encoding="utf-8")
        self.assertIn("X on a hovered rail cell", framework)
        self.assertIn("built in block 3", framework)
        self.assertNotIn("Not built\n    yet: the D02 gate scripts and the commit bar's key hint use the old binding", framework)


class A14SeatKeysAndTextFocus(unittest.TestCase):
    """A14 beside ADR-D02.42, after the read of block 2: C, X and S are seat keys too.

    The C# behaviour is tested by D03A14SeatKeysAndTextKeepTheirKeys (console) and by the d03-ui lane's
    SeatAndTextKeysOnTheFramesKeyPath on the mounted frame; both run only in CI's LookLab lane. These pins hold the
    lines in place.
    """

    def test_the_frame_holds_a_key_back_and_leaves_a_typed_key_to_a_text_field(self):
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        claims = frame[frame.index("public bool Claims(string key"):frame.index("public bool Press(string key)")]
        held = claims.index("if (KeyHeldBack?.Invoke(key) == true) return false;")
        self.assertLess(held, claims.index("return Keys?.Resolve(key, KeyContexts()) is { } binding"))
        press = frame[frame.index("public bool Press(string key)"):frame.index("public override void _UnhandledKeyInput")]
        # A held-back key is asked after the capture, the host keys and an open overlay, and before the keymap.
        self.assertLess(press.index("if (overlay != null && overlay.Key(key)) return true;"),
                        press.index("if (KeyHeldBack?.Invoke(key) == true) return false;"))
        self.assertLess(press.index("if (KeyHeldBack?.Invoke(key) == true) return false;"),
                        press.index("if (Keys?.Resolve(key, KeyContexts()) is not { } binding) return overlay == null && (SeatKey(key) || SecondKey(key));"))
        unhandled = frame[frame.index("public override void _UnhandledKeyInput"):]
        unhandled = unhandled[:unhandled.index("\n    }") + 6]
        self.assertIn("if (TextFocusKeepsKeys && KeyMapModel.TypesText(key.CtrlPressed, key.AltPressed, key.MetaPressed, key.Unicode)\n"
                      "            && GetViewport().GuiGetFocusOwner() is LineEdit or TextEdit) return;", unhandled)
        self.assertLess(unhandled.index("TextFocusKeepsKeys"), unhandled.index("if (Press("))
        # Both are off unless a host turns them on, so Look Lab is unchanged.
        self.assertIn("public Func<string, bool>? KeyHeldBack { get; set; }", frame)
        self.assertIn("public bool TextFocusKeepsKeys { get; set; }", frame)
        lab = text(LAB / "app" / "Live" / "LabFrame.cs")
        self.assertNotIn("KeyHeldBack", lab)
        self.assertNotIn("TextFocusKeepsKeys", lab)

    def test_the_model_says_which_keys_a_held_seat_takes(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "KeyMap.cs")
        self.assertIn("public static bool SeatTakes(SeatKeys? seats, bool held, string key) => held && seats?.OfKey(key) != null;", model)
        self.assertIn("public static bool TypesText(bool ctrl, bool alt, bool meta, long unicode) => !ctrl && !alt && !meta && unicode >= 32;", model)
        self.assertIn("public bool SeatHeld => seat.Held;", text(LAB / "app" / "Chrome" / "Ui" / "JumbleHost.cs"))

    def test_the_shell_turns_both_on_with_d02(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        seats = chrome.index('if (keyMap != null && ShellJumble.Watched) keyMap.Seats = SeatKeys.Read(File.ReadAllText(Path.Combine(folder, "keymap.json")));')
        after = chrome[seats:seats + 940]
        self.assertIn("frame.KeyHeldBack = seatKey => KeyMapModel.SeatTakes(keyMap?.Seats, ShellJumble.Host?.SeatHeld == true, seatKey);", after)
        self.assertIn("frame.TextFocusKeepsKeys = true;", after)
        # Both sit in the D02 block that attaches the Jumble host.
        attach = chrome.index("ShellJumble.Attach(parent, frame, palette")
        self.assertLess(chrome.rindex("if (ShellJumble.On)", 0, attach), attach)
        self.assertLess(attach, seats)

    def test_the_mounted_frame_presses_the_keys_in_the_d03_ui_lane(self):
        ui = text(LAB / "app" / "Live" / "D03UiA.cs")
        self.assertEqual(ui.count("SeatAndTextKeysOnTheFramesKeyPath(host, frame, fault);"), 1)
        check = ui[ui.index("private static void SeatAndTextKeysOnTheFramesKeyPath"):]
        for needs in ('frame.Press("X") && ran.Count == 1 && ran[0] == BlockKeys.ProtectRow',
                      'frame.Press("C") && ran.Count == 1 && ran[0] == BlockKeys.AddRow',
                      '!frame.Press("X") && !frame.Press("C") && ran.Count == 0',
                      'frame.Press("Shift+X") && ran.Count == 1 && ran[0] == BlockKeys.ReleaseRow',
                      "a view key ran a row over the palette",
                      "a view key ran a row over the shortcut sheet",
                      "port.PushInput(new InputEventKey { Keycode = Godot.Key.X, Pressed = down, Unicode = down ? 'x' : 0 });",
                      'ran.Count == 0 && field.Text == "x"'):
            self.assertIn(needs, check)
        # The check restores what it changed on the mounted frame.
        for restored in ("frame.KeyCommand -= Saw;", "frame.Keys = keptKeys;", "frame.Contexts = keptContexts;",
                         "frame.KeyHeldBack = keptHeldBack;", "frame.TextFocusKeepsKeys = keptTextRule;"):
            self.assertIn(restored, check)

    def test_the_a5_lane_counts_the_used_keys_part(self):
        # Block 1's follow-up keeps the set of used keys as a view part ("frame.keyuse"), the sixteenth; LL took the
        # greybox's three parts and its pane check out with the page (k2-round/LL.md, LL.3), so thirteen parts, six checks.
        self.assertIn('app.ViewParts["frame.keyuse"]', text(LAB / "app" / "Live" / "LabFrame.cs"))
        self.assertIn("restart=kept parts=13 checks=6", text(LAB / "lane_a5.py"))
        self.assertIn("restart=kept parts=13 checks=6", text(LAB / "README.md"))



class A15GripFrameRadial(unittest.TestCase):
    """A15 (ADR-D03.47; T5-Q4 (1); D03-L-10 (part), D03-C-16): the Grip frame radial's two-key paths."""

    def test_the_two_rows_are_one_request_with_no_key(self):
        design = LAB / "data" / "design"
        rows = {row["id"]: row for row in json.loads(text(design / "command-rows-d03.json"))["commands"]}
        for row in ("grip.frame.path", "grip.frame.radial"):
            self.assertEqual(rows[row]["request"], "CR-D03-14")
            self.assertEqual(rows[row]["contexts"], ["puzzle", "keyboard"])
            self.assertNotIn("key", rows[row])
            for keymap in ("keymap.json", "keymap-d03.json"):
                self.assertNotIn(f'"{row}"', text(design / keymap))
        # The radial is a row of its own name: an id under "radial." is the keymap's, and the shell answers for those
        # before it asks the D03 rows.
        self.assertFalse(any(row.startswith("radial.") for row in rows))
        table = {row["id"] for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertIn("grip.select", table)
        self.assertFalse({"grip.frame.path", "grip.frame.radial"} & table)

    def test_a_path_resolves_through_the_corners(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "GripFrame.cs")
        self.assertIn("public sealed record GripPath(int First, int Second, int MarkTwo, int? Frame, bool Present);", model)
        self.assertIn("orders.FirstOrDefault(order => CornerOf(order, 1) == one.Corner && CornerOf(order, 2) == two.Corner)", model)
        paths = model[model.index("public IReadOnlyList<GripPath> Paths()"):model.index("private static int? CornerOf")]
        # No place in a list decides a path's frame.
        self.assertNotRegex(paths, r"orders\[|AdmissibleFrames|IndexOf|ElementAt")
        self.assertIn('AlreadySet = "this frame is already set"', model)
        self.assertIn("!Ready ? NeedsSession : PathOf(argument) is not { } path ? BadPath : path.Present ? AlreadySet : path.Frame == null ? NotTaken : null", model)
        self.assertIn("new RadialMenu(RadialRow, \"Grip frame\"", model)
        self.assertIn("new RadialEntry(PathRow,", model)

    def test_a_menu_in_sectors_is_laid_out_and_chosen_by_its_paths(self):
        commands = text(LAB / "app" / "Chrome" / "Model" / "Commands.cs")
        self.assertIn("public sealed record RadialMenu(string Id, string Label, IReadOnlyList<RadialEntry> Entries, IReadOnlyList<int>? Sectors = null)", commands)
        self.assertIn("public bool InSectors => Sectors is { Count: > 0 } sizes && sizes.All(size => size > 0) && sizes.Sum() == Entries.Count;", commands)
        hold = text(LAB / "app" / "Chrome" / "Model" / "RadialHold.cs")
        for function in ("public static (int Sector, int At) Where(int i, IReadOnlyList<int> sectors)",
                         "public static int Entry(int first, int second, IReadOnlyList<int> sectors)",
                         "public static string Digits(int i, IReadOnlyList<int>? sectors)",
                         "public static string PathHint(int first, IReadOnlyList<int> sectors)",
                         "public static RadialLayout Layout(IReadOnlyList<int> sectors, double width, double height, double dead)",
                         "public static int Nearest(double dx, double dy, IReadOnlyList<(double X, double Y)> places, double dead)"):
            self.assertIn(function, hold)
        overlay = text(LAB / "app" / "Chrome" / "Ui" / "ShortcutSheet.cs")
        overlay = overlay[overlay.index("public sealed partial class RadialOverlay"):]
        for needs in ("sectors = menu.InSectors;",
                      "RadialLayout? layout = sectors ? RadialHold.Layout(menu.Sectors!, size.X, size.Y, dead) : null;",
                      # The first Godot run of the d03-ui check found two entries of a stack 0.2 px into each other: an
                      # entry is as tall as its theme makes it, so the layout takes the size an entry really has.
                      "ring.AddChild(probe);", "size = size.Max(probe.GetCombinedMinimumSize()); ring.RemoveChild(probe); probe.QueueFree();",
                      "RadialHold.Digits(i, sectors ? menu.Sectors : null)",
                      "if (!sectors || Menu is not { } menu) return Choose(digit - 1);",
                      "int named = RadialHold.Entry(First, digit, menu.Sectors!);", "if (shows == null || named < 0) return Choose(named);",
                      "sectors ? RadialHold.Nearest(at.X, at.Y, places, dead) : RadialHold.Pointed(at.X, at.Y, directions, dead)",
                      "RadialHold.PathHint(First, Menu.Sectors!)",
                      "Closed += () => { heldKey = null; Pointed = -1; First = 0; shows = null; };"):
            self.assertIn(needs, overlay)

    def test_the_shell_opens_the_radial_and_a_path_runs_the_tables_row(self):
        rows = text(PROJECT / "D03" / "RowsA.cs")
        self.assertIn("GripFrame.RadialRow or GripFrame.PathRow or GripFrame.TwistRadialRow => OpenRadial != null,", rows)
        self.assertIn('GripFrame.RadialRow => !ShellGrip.Model.Ready ? GripFrame.NeedsSession : argument == null ? null : "nothing to do for " + argument,', rows)
        self.assertIn("GripFrame.PathRow => ShellGrip.Model.PathReason(argument),", rows)
        self.assertIn("case GripFrame.RadialRow when ShellGrip.Model.Radial() is { } menu: OpenRadial?.Invoke(menu); break;", rows)
        # A path hands its cap and frame over as numbers; the typed row reads a cell, so no text is made and parsed again.
        self.assertIn("case GripFrame.PathRow when ShellGrip.Model.Selection(argument) is { } to:\n                "
                      "if (ShellGrip.Select(to.Cap, to.Frame) is { } refused && GodotObject.IsInstanceValid(Frame)) Frame!.Say(refused, true);", rows)
        self.assertRegex(rows, r"ApplyKeySet = null; Frame = null; OpenRadial = null;")
        # The grip is set only by the table's row: no D03 row reaches the core's grip itself.
        self.assertNotIn("GripSet", rows)
        self.assertNotIn("Model.Set(", rows)
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertEqual(chrome.count("if (ShellJumble.On) RowsA.OpenRadial = menu => radial.Open(menu, frame.LocalPointer);"), 1)
        self.assertEqual(text(LAB / "app" / "Chrome" / "Ui" / "JumbleHost.cs").count('"Grip needs a live Jumble session"'), 1)
        self.assertIn('NeedsSession = "Grip needs a live Jumble session"', text(LAB / "app" / "Chrome" / "Model" / "GripFrame.cs"))

    def test_the_console_tests_and_the_d03_ui_check_run(self):
        tests = text(LAB / "tests" / "D03ATests.cs")
        for name in ("D03A15TheGripFramePaths", "D03A15TheRadialInSectors"):
            self.assertEqual(tests.count(f"(nameof({name}), {name}),"), 1)
            self.assertEqual(tests.count(f"private static void {name}()"), 1)
        ui = text(LAB / "app" / "Live" / "D03UiA.cs")
        self.assertEqual(ui.count("GripFrameRadialTakesTwoKeys(host, frame, fault);"), 1)
        check = ui[ui.index("private static void GripFrameRadialTakesTwoKeys"):]
        for needs in ('overlay.Key("3") && overlay.IsOpen && overlay.First == 3 && chosen.Count == 0',
                      'overlay.Key("2") && !overlay.IsOpen && chosen.Count == 1 && chosen[0].Command == GripFrame.PathRow && chosen[0].Argument == "3 2"',
                      "RowGate.Prefix + GripFrame.AlreadySet",
                      "a plain menu no longer takes one digit"):
            self.assertIn(needs, check)

    def test_the_framework_records_it(self):
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        step = framework[framework.index("**A15. The Grip frame radial.**"):framework.index("**A16. The twist radial.**")]
        self.assertIn("- **As built:**", step)
        self.assertIn("CR-D03-14", step)
        self.assertRegex(framework, r"\| CR-D03-14 \| `grip\.frame\.radial` and `grip\.frame\.path`[^|]*\| A15 \|")



class A16TwistRadial(unittest.TestCase):
    """A16 (ADR-D03.48; T5-Q5 (2)): the twist radial of the gripped cap's 11 twists, offered in Draft only."""

    def test_the_row_is_a_request_with_no_key(self):
        design = LAB / "data" / "design"
        rows = {row["id"]: row for row in json.loads(text(design / "command-rows-d03.json"))["commands"]}
        row = rows["twist.radial"]
        self.assertEqual((row["request"], row["contexts"], row["kind"]), ("CR-D03-15", ["puzzle", "keyboard"], "view"))
        for keymap in ("keymap.json", "keymap-d03.json"):
            self.assertNotIn('"twist.radial"', text(design / keymap))

    def test_an_entry_runs_the_tables_append_row(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "GripFrame.cs")
        self.assertIn('TwistRadialRow = "twist.radial", AppendRow = "operation.phase.append_twist";', model)
        self.assertIn("public static readonly IReadOnlyList<int> TwistSectors = new[] { 2, 2, 2, 2, 3 };", model)
        self.assertIn("new RadialEntry(AppendRow, TwistText(twist),", model)
        table = {row["id"]: row for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertEqual(set(table["operation.phase.append_twist"]["arguments"]), {"cap", "rotation", "phase"})
        self.assertNotIn("twist.radial", table)
        # The sample's handler takes the row's argument as the twist that joins the active phase.
        solve = text(LAB / "app" / "Live" / "LabSolve.cs")
        self.assertIn('case "operation.phase.append_twist":', solve)
        self.assertIn("string twist = argument ?? SampleTwists[sample++ % SampleTwists.Length];", solve)

    def test_it_is_offered_in_draft_only(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "GripFrame.cs")
        self.assertIn('!Ready ? NeedsSession : draft == null ? NeedsDraft : draft == false ? DraftOnly : argument != null ? "nothing to do for " + argument : null;', model)
        rows = text(PROJECT / "D03" / "RowsA.cs")
        self.assertIn("private static bool? DraftRoute() => RowsC.Sample?.Invoke() is { } mount ? mount.Solve.Draft.Route == InputRoute.Draft : null;", rows)
        self.assertIn("GripFrame.TwistRadialRow => ShellGrip.Model.TwistRadialReason(DraftRoute(), argument),", rows)
        self.assertIn("case GripFrame.TwistRadialRow when ShellGrip.Model.TwistRadial() is { } twists: OpenRadial?.Invoke(twists); break;", rows)
        # The radial appends nothing itself: no row of track A reaches the Draft.
        self.assertNotIn("Draft.Append", rows)

    def test_the_console_tests_and_the_d03_ui_check_run(self):
        tests = text(LAB / "tests" / "D03ATests.cs")
        for name in ("D03A16TheElevenTwists", "D03A16TheTwistRadial"):
            self.assertEqual(tests.count(f"(nameof({name}), {name}),"), 1)
            self.assertEqual(tests.count(f"private static void {name}()"), 1)
        ui = text(LAB / "app" / "Live" / "D03UiA.cs")
        check = ui[ui.index("private static void GripFrameRadialTakesTwoKeys"):]
        for needs in ("RadialMenu twists = grip.TwistRadial()!;",
                      "RadialHold.Digits(i, GripFrame.TwistSectors)",
                      "chosen[2].Command == GripFrame.AppendRow && chosen[2].Argument == grip.TwistText(grip.Twists()[3])",
                      'overlay.Key("5") && overlay.Key("3") && chosen.Count == 4'):
            self.assertIn(needs, check)

    def test_the_framework_records_it(self):
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        step = framework[framework.index("**A16. The twist radial.**"):framework.index("**A17. Editing a radial from its row.**")]
        self.assertIn("- **As built:**", step)
        self.assertIn("CR-D03-15", step)
        self.assertRegex(framework, r"\| CR-D03-15 \| `twist\.radial`[^|]*\| A16 \|")



class A17RadialEdit(unittest.TestCase):
    """A17 (ADR-D03.49, part; T5-Q6): radial.edit from the palette's row menu, as a layout-history step on the sample
    store; the keymap file carries the user's radials."""

    def test_the_row_is_the_tables_and_no_draft_row_is_added(self):
        table = {row["id"]: row for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertEqual(table["radial.edit"]["undo"], "layout")
        self.assertEqual(set(table["radial.edit"]["arguments"]), {"radial", "entries"})
        drafts = {row["id"] for row in json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"]}
        self.assertFalse(any(row.startswith("radial.") for row in drafts))
        model = text(LAB / "app" / "Chrome" / "Model" / "RadialEdits.cs")
        self.assertIn('public const string Row = "radial.edit", Step = "Radial menu";', model)
        self.assertIn("public const int Least = 2, Most = 8;", model)
        # The model returns the edited menu and changes no keymap.
        self.assertIn("edited = menu with { Entries = entries.AsReadOnly() };", model)
        self.assertNotRegex(model, r"keys\.Radials\[[^\]]*\]\s*=")

    def test_the_keymap_file_carries_the_radials(self):
        scripts = text(LAB / "app" / "Chrome" / "Model" / "Scripts.cs")
        own = scripts[scripts.index("public sealed class KeymapOverrides"):scripts.index("public sealed class LineHistory")]
        self.assertIn("public void SetRadial(RadialMenu menu) => radials[menu.Id] = menu;", own)
        self.assertIn("public void Clear() { bindings.Clear(); radials.Clear(); }", own)
        self.assertIn("foreach (RadialMenu menu in radials.Values)", own)
        self.assertIn("was.Label != menu.Label || !was.Entries.SequenceEqual(menu.Entries)", own)
        # The sample's layout state holds the scripts' key store, so an edit is a layout step and an undo restores it.
        mount = text(LAB / "app" / "Live" / "SampleMount.cs")
        self.assertIn("() => Scripts.Store()", mount)
        self.assertIn("v => Scripts.Restore(v)", mount)
        self.assertIn("Demo.Tracker.Run(RadialEdits.Step, () => Scripts.EditRadial(argument, out said));", mount)
        self.assertIn('public string Store() => Preset + "\\n" + Overrides.ToJson();', text(LAB / "app" / "Live" / "LabScripts.cs"))
        self.assertIn("if (why == null) { Overrides.SetRadial(edited!); Apply(); }", text(LAB / "app" / "Live" / "LabScripts.cs"))

    def test_a_refused_edit_records_no_step(self):
        mount = text(LAB / "app" / "Live" / "SampleMount.cs")
        edit = mount[mount.index("public void EditRadial(string? argument)"):]
        edit = edit[:edit.index("\n    }\n") + 1]
        self.assertLess(edit.index("if (Scripts.RadialEditReason(argument) is { } why)"), edit.index("Demo.Tracker.Run("))
        self.assertIn('{ frame.Say(label + ": " + why, true); return; }', edit)

    def test_the_palettes_row_menu_adds_a_row_and_the_shell_runs_the_edit(self):
        palette = text(LAB / "app" / "Chrome" / "Ui" / "CommandPalette.cs")
        self.assertIn("public Func<IEnumerable<RadialMenu>>? RadialTargets { get; set; }", palette)
        self.assertIn("public event Action<PaletteRow, string>? Radial;", palette)
        self.assertIn("if (RadialTargets?.Invoke() is { } targets)", palette)
        # The palette raises the ask and edits nothing itself.
        self.assertNotIn("RadialEdits", palette)
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("palette.RadialTargets = () => keymap.Radials.Values;", chrome)
        # The whole line is A18's pin: a radial's own row opens the editor, and every other row is added.
        self.assertIn("palette.Radial += (row, menu) => Execute(RadialEdits.Row,", chrome)
        self.assertIn("RadialEdits.Add(menu, row.Command, row.Argument));", chrome)
        wiring = chrome[chrome.rindex("if (ShellJumble.On && sample != null)", 0, chrome.index("palette.RadialTargets")):chrome.index("palette.RadialTargets")]
        self.assertLess(len(wiring), 80)
        self.assertIn('_ when command.StartsWith("radial.", StringComparison.Ordinal) && !(ShellJumble.On && command == RadialEdits.Row) => null,', chrome)
        rows = text(PROJECT / "D03" / "RowsA.cs")
        self.assertIn("RadialEdits.Row => OpenRadial != null,", rows)
        self.assertIn("RadialEdits.Row => RowsC.Sample?.Invoke() is { } keeper ? keeper.RadialEditReason(argument) : RadialEdits.NoStore,", rows)
        self.assertIn("case RadialEdits.Row: RowsC.Sample?.Invoke()?.EditRadial(argument); break;", rows)

    def test_the_console_tests_and_the_d03_ui_check_run(self):
        tests = text(LAB / "tests" / "D03ATests.cs")
        for name in ("D03A17RadialEdits", "D03A17TheKeymapFileCarriesTheRadials"):
            self.assertEqual(tests.count(f"(nameof({name}), {name}),"), 1)
            self.assertEqual(tests.count(f"private static void {name}()"), 1)
        ui = text(LAB / "app" / "Live" / "D03UiA.cs")
        self.assertEqual(ui.count("PaletteRowMenuAddsToARadial(host, frame, fault);"), 1)
        check = ui[ui.index("private static void PaletteRowMenuAddsToARadial"):]
        for needs in ("the row menu is not its three items with no radial to add to",
                      'asked.Count == 1 && asked[0].Row == row && asked[0].Radial == "radial.view"',
                      "RadialEdits.Apply(keymap, registry, RadialEdits.Add(asked[0].Radial, row.Command, row.Argument), out RadialMenu? edited, out _)"):
            self.assertIn(needs, check)

    def test_the_framework_records_it(self):
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        step = framework[framework.index("**A17. Editing a radial from its row.**"):framework.index("**A18. The radial drag editor.**")]
        self.assertIn("- **As built:**", step)
        self.assertIn("`<radial> add <command> [argument]`", step)



class A18RadialEditor(unittest.TestCase):
    """A18 (ADR-D03.49; T5-Q6 (2)): the radial drag editor; every drag has a keyboard twin, and each change is one
    radial.edit step."""

    def test_the_editor_edits_nothing_itself(self):
        editor = text(LAB / "app" / "Chrome" / "Ui" / "RadialEditor.cs")
        self.assertIn("public sealed partial class RadialEditor : ChromeOverlay", editor)
        self.assertIn("public event Action<string>? Edit;", editor)
        # Every gesture goes through Ask, which raises the argument; the editor holds no keymap of its own.
        for gesture in ("MoveLeft.Pressed += () => Ask(Model?.Left());", "MoveRight.Pressed += () => Ask(Model?.Right());",
                        "TakeOut.Pressed += () => Ask(Model?.Out());", "Ask(Model?.In(adding.Command, adding.Argument))",
                        "Ask(row != null ? Model.DropRow(row.Command, row.Argument, at.X, at.Y, reach) : Model.DropEntry(entry, at.X, at.Y, directions, dead, reach));"):
            self.assertIn(gesture, editor)
        self.assertEqual(editor.count("Safe.Raise(Edit, argument);"), 1)
        for never in ("RadialEdits.Apply", "SetRadial", "KeymapOverrides"):
            self.assertNotIn(never, editor)

    def test_every_drag_has_a_keyboard_twin(self):
        editor = text(LAB / "app" / "Chrome" / "Ui" / "RadialEditor.cs")
        self.assertIn("key.Keycode is Godot.Key.Left or Godot.Key.Right or Godot.Key.Delete", editor)
        self.assertIn("string? twin = key.Keycode == Godot.Key.Left ? Model?.Left() : key.Keycode == Godot.Key.Right ? Model?.Right() : Model?.Out();", editor)
        # The entries and the rows take keyboard focus, and keep their keys from the frame.
        self.assertEqual(editor.count("new OwnedButton("), 5)
        model = text(LAB / "app" / "Chrome" / "Model" / "RadialEdits.cs")
        for twin in ("public string? Left() => Selected > 0 ? RadialEdits.Move(Radial, Selected + 1, Selected) : null;",
                     "public string? Right() => Selected >= 0 && Selected < Count - 1 ? RadialEdits.Move(Radial, Selected + 1, Selected + 2) : null;",
                     "public string? Out() => Selected >= 0 ? RadialEdits.Remove(Radial, Selected + 1) : null;",
                     "public string In(string command, string? argument) => RadialEdits.Add(Radial, command, argument);"):
            self.assertIn(twin, model)

    def test_the_shell_runs_each_gesture_as_the_row(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("var radialEditor = new RadialEditor(registry, commands, () => keymap, () => frame.Tokens);", chrome)
        self.assertIn("radialEditor.Edit += edit => Execute(RadialEdits.Row, edit);", chrome)
        self.assertIn("sample.Demo.Tracker.Restored += radialEditor.Refresh;", chrome)
        self.assertIn("RowsA.OpenRadialEditor = radialEditor.Open;", chrome)
        self.assertIn("palette.Radial += (row, menu) => Execute(RadialEdits.Row, row.Command == menu ? menu : RadialEdits.Add(menu, row.Command, row.Argument));", chrome)
        rows = text(PROJECT / "D03" / "RowsA.cs")
        opens = "case RadialEdits.Row when RowsC.Sample?.Invoke() is { } keeper && RadialEdits.Opens(keeper.Scripts.Keys, argument, out _) is { } opened: OpenRadialEditor?.Invoke(opened); break;"
        self.assertIn(opens, rows)
        self.assertLess(rows.index(opens), rows.index("case RadialEdits.Row: RowsC.Sample?.Invoke()?.EditRadial(argument); break;"))
        self.assertIn("Frame = null; OpenRadial = null; OpenRadialEditor = null;", rows)
        self.assertIn("RadialEdits.Opens(Scripts.Keys, argument, out string? missing) != null ? missing : Scripts.RadialEditReason(argument);", text(LAB / "app" / "Live" / "SampleMount.cs"))

    def test_the_console_test_and_the_d03_ui_check_run(self):
        tests = text(LAB / "tests" / "D03ATests.cs")
        self.assertEqual(tests.count("(nameof(D03A18EveryDragHasAKeyboardTwin), D03A18EveryDragHasAKeyboardTwin),"), 1)
        ui = text(LAB / "app" / "Live" / "D03UiA.cs")
        self.assertEqual(ui.count("RadialEditorGesturesAreEdits(host, frame, fault);"), 1)
        check = ui[ui.index("private static void RadialEditorGesturesAreEdits"):]
        for needs in ("editor.Drop(0, null, editor.PlaceOf(2));", "editor.MoveLeft.EmitSignal(BaseButton.SignalName.Pressed);",
                      "a drop in the hub edited the menu", "a drop out of the ring did not take the entry out",
                      "a row dropped into the ring did not join it"):
            self.assertIn(needs, check)

    def test_the_framework_records_it(self):
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        step = framework[framework.index("**A18. The radial drag editor.**"):framework.index("**A19. Settings search.**")]
        self.assertIn("- **As built:**", step)
        self.assertIn("Left, Right and Delete", step)


class A19SettingsSearch(unittest.TestCase):
    """A19 (ADR-D03.9; T1-Q5 (a); D03-F-16): the palette's "Settings" group finds every setting, each a live control in
    its panel, and every value that differs from its default carries a mark."""

    def test_one_list_holds_every_setting(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "Settings.cs")
        self.assertIn("public sealed record Setting(string Id, string Area, string Label, string Panel, string Control, string Value, string Default, bool ThisRun = false, string Explanation = \"\")", model)
        self.assertIn("public bool Differs => !string.Equals(Value, Default, StringComparison.Ordinal);", model)
        self.assertIn('public const string Group = "Settings", Row = "settings.show", Mark = "*", None = "none";', model)
        for area in ('AppearanceArea = "Appearance"', 'MotionArea = "Motion"', 'KeysArea = "Keys"', 'TuningArea = "Tuning"'):
            self.assertIn(area, model)
        for setting in ("appearance.theme", "appearance.density", "appearance.scale", "appearance.contrast", "appearance.character", "appearance.scene",
                        "appearance.rewards", "motion.reduced", "keys.set", "keys.disclosure", "keys.own", '"tuning.knob." + id', '"tuning.role." + role'):
            self.assertIn(setting, model)
        # The list reads; nothing in it changes a value.
        for never in ("SetTheme(", "SetDensity(", "SetKnob(", "SetOverride(", ".HighContrast =", ".Rewards =", ".ReducedMotion ="):
            self.assertNotIn(never, model)

    def test_the_palette_lists_the_group_after_the_commands(self):
        commands = text(LAB / "app" / "Chrome" / "Model" / "Commands.cs")
        self.assertIn("public Func<IReadOnlyList<Setting>>? Settings { get; set; }", commands)
        self.assertIn("if (registry.Commands.ContainsKey(SettingsList.Row) && Settings?.Invoke() is { } settings)", commands)
        self.assertIn(".ThenBy(x => Settings != null && SettingsList.IsRow(x.row) ? 1 : 0)", commands)
        self.assertIn("Shipped = setting.Words, Changed = setting.Differs", commands)
        palette = text(LAB / "app" / "Chrome" / "Ui" / "CommandPalette.cs")
        self.assertIn('heading.Name = "PaletteSettingsHead"', palette)
        self.assertIn("if (row.Changed) { Label changed = ChromeWidgets.Text(SettingsList.Mark, \"AccentLabel\");", palette)
        # Without settings the count line reads as it did; a count of one is singular (the acceptance run of 8 December
        # 2026, A15: "1 commands").
        self.assertIn('(settingRows == 0 ? Plural(Rows.Count, "command") : Plural(Rows.Count - settingRows, "command") + ", " + Plural(settingRows, "setting"))', palette)
        self.assertIn('internal static string Plural(int n, string noun) => n == 1 ? $"1 {noun}" : $"{n} {noun}s";', palette)

    def test_the_row_is_one_draft_row(self):
        rows = json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"]
        row = next(r for r in rows if r["id"] == "settings.show")
        self.assertEqual((row["kind"], row["contexts"], row["request"]), ("workspace", ["any"], "CR-D03-16"))
        self.assertNotIn("key", row)
        self.assertIn("Argument:", row["note"])
        self.assertLessEqual(len(row["note"].split()), 30)
        table = json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))
        self.assertNotIn("settings.show", json.dumps(table))

    def test_each_panel_draws_the_mark_only_when_asked(self):
        appearance = text(LAB / "app" / "Chrome" / "Ui" / "AppearancePanel.cs")
        self.assertIn("public bool DefaultMarks { get => marks; set { if (marks == value) return; marks = value; Refresh(); } }", appearance)
        self.assertIn("if (!marks) { column.AddChild(control); return; }", appearance)
        self.assertIn("if (!marks) return;", appearance)
        # Rewards has its control only with the marks on, and the panel's own words come from the one model.
        self.assertIn("if (marks)\n        {", appearance)
        self.assertIn("var rewards = new CheckButton { Name = SettingsList.RewardsControl,", appearance)
        self.assertIn("internal static string Title(string id) => SettingsList.Title(id);", appearance)
        self.assertIn("internal static string KnobText(Knob knob, double value) => SettingsList.KnobText(knob, value);", appearance)
        tuning = text(LAB / "app" / "Chrome" / "Ui" / "TuningPanel.cs")
        self.assertIn("public bool DefaultMarks { get => defaultMarks; set { if (defaultMarks == value) return; defaultMarks = value; Sync(); } }", tuning)
        self.assertIn("if (DefaultMarks)\n                {", tuning)
        self.assertIn("public Control? ControlOf(Setting setting)", tuning)
        keys = text(LAB / "app" / "Chrome" / "Ui" / "KeyMapPanel.cs")
        self.assertIn("public Func<KeySettings>? Settings { get; set; }", keys)
        self.assertIn('private readonly HBoxContainer settingsBox = new() { Name = "KeyMapSettings", Visible = false };', keys)
        self.assertIn("if (Settings?.Invoke() is { } settings && settings != settingsShown) ShowSettings(settings);", keys)
        # A key control changes nothing itself: it asks for its row.
        for ask in ('Safe.Raise(Ask, "keymap.preset.set", null);', 'Safe.Raise(Ask, KeyDisclosure.Row, on ? "on" : "off");', 'Safe.Raise(Ask, "keymap.defaults", null);'):
            self.assertIn(ask, keys)

    def test_a_setting_and_its_panel_name_a_choice_by_one_rule(self):
        # The first Godot run of the d03-ui check found the scene look's setting naming a control the panel does not
        # have ("SceneLookChoice" for "ScenelookChoice"). The panel and the list now take the name from one place.
        model = text(LAB / "app" / "Chrome" / "Model" / "Settings.cs")
        self.assertIn('public static string ChoiceControl(string label) => label.Replace(" ", "") + "Choice";', model)
        for label in ("Theme", "Density", "Scene look"):
            self.assertIn(f'AppearancePanel, ChoiceControl("{label}"), ', model)
        self.assertNotIn('Choice", ', model)
        panel = text(LAB / "app" / "Chrome" / "Ui" / "AppearancePanel.cs")
        self.assertIn("var choice = new OptionButton { Name = SettingsList.ChoiceControl(label), FitToLongestItem = false, ClipText = true };", panel)
        for label in ("Theme", "Density", "Scene look"):
            self.assertIn(f'Choice("{label}", ', panel)
        # The d03-ui check asks the panel for every setting's control, and reads the families as the host does.
        check = text(LAB / "app" / "Live" / "D03UiA.cs")
        self.assertIn("foreach (Setting setting in SettingsList.Of(look))\n                Require(panel.FindChild(setting.Control, true, false) is Control, fault,", check)
        self.assertIn("var look = new Appearance(system, themes);", check)

    def test_dropping_the_own_keys_is_one_layout_step_and_says_what_it_clears(self):
        # After the read of block 3: one press drops the own bindings and the own radial menus and resets the key set.
        # On sample data that is one layout-history step, as a key set and a radial edit are, and the control says so.
        mount = text(LAB / "app" / "Live" / "SampleMount.cs")
        self.assertIn('case "keymap.defaults": KeySets.AsLayoutStep(Demo.Tracker, Scripts.Defaults); break;', mount)
        self.assertNotIn('case "keymap.defaults": Scripts.Defaults(); break;', mount)
        model = text(LAB / "app" / "Chrome" / "Model" / "KeyMap.cs")
        self.assertIn("if (steps != null) steps.Run(Step, apply);", model)
        scripts = text(LAB / "app" / "Live" / "LabScripts.cs")
        self.assertIn("Keymap before = Keys; int radials = Overrides.Radials.Count; Overrides.Clear(); Preset = DefaultPreset; Apply();", scripts)
        self.assertIn('(radials > 0 ? SettingsList.Count(radials, "radial menu") + " as shipped · " : "")', scripts)
        keys = text(LAB / "app" / "Chrome" / "Ui" / "KeyMapPanel.cs")
        self.assertIn("Name = SettingsList.OwnControl, TooltipText = OwnHelp };", keys)
        help_line = next(line for line in keys.splitlines() if "public const string OwnHelp" in line)
        for words in ("key bindings", "radial menu edits", "default key set", "one layout step", "undo"):
            self.assertIn(words, help_line)

    def test_the_shell_turns_it_on_with_d02(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        start = chrome.index("// ADR-D03 A19 (ADR-D03.9)")
        block = chrome[start:chrome.index("helpCard.Learn +=", start)]
        self.assertIn("if (ShellJumble.On)\n        {", block)
        for line in ("appearance.StartTheme = startTheme; appearance.DefaultMarks = true;", "if (Tuning != null) Tuning.DefaultMarks = true;",
                     "commands.Settings = SettingsNow; RowsA.Settings = SettingsNow;", "keyMap.Ask += (askedRow, askedWith) => Execute(askedRow, askedWith);",
                     "frame.RevealAndFocus(DockSide.Right, picked.Panel, itsControl);", "keyMap?.Reveal(picked.Control);"):
            self.assertIn(line, block)
        # Nothing of it is set outside that block.
        self.assertEqual(chrome.count("DefaultMarks = true"), 2)
        self.assertEqual(chrome.count(".Settings = "), 3)
        rows = text(PROJECT / "D03" / "RowsA.cs")
        self.assertIn("SettingsList.Row => Settings != null,", rows)
        self.assertIn("SettingsList.Row => SettingsList.Reason(Settings?.Invoke(), argument),", rows)
        self.assertIn("case SettingsList.Row when SettingsList.Named(Settings?.Invoke(), argument) is { } setting: ShowSetting?.Invoke(setting); break;", rows)
        self.assertIn("Settings = null; ShowSetting = null;", rows)

    def test_the_checks_and_the_framework(self):
        tests = text(LAB / "tests" / "D03ATests.cs")
        for name in ("D03A19EverySetting", "D03A19TheSettingsGroup"):
            self.assertEqual(tests.count(f"(nameof({name}), {name}),"), 1)
        ui = text(LAB / "app" / "Live" / "D03UiA.cs")
        self.assertIn("SettingsGroupAndMarks(host, frame, fault);", ui)
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        step = framework[framework.index("**A19. Settings search.**"):framework.index("Block 3: 39 hours, 7 steps.")]
        self.assertIn("- **As built:**", step)
        self.assertIn("`settings.show` with the setting's id (CR-D03-16)", step)
        self.assertIn("| CR-D03-16 | `settings.show`", framework)
        self.assertIn("| 43 | With `--d02`: open the palette and type \"settings\"", framework)


class A22PaletteSelection(unittest.TestCase):
    """ADR-D01.18; D03-L-08: opened over a selection, the palette lists the rows the table types for it."""

    MODEL = LAB / "app" / "Chrome" / "Model" / "Commands.cs"
    PALETTE = LAB / "app" / "Chrome" / "Ui" / "CommandPalette.cs"

    def test_the_tables_typed_arguments_decide_what_is_valid(self):
        model = text(self.MODEL)
        self.assertIn("public sealed record PaletteSelection(string Kind, string Reference, string Name)\n", model)
        for line in ('        [Piece] = new[] { "PieceId", "CanonicalObjectRef" },\n', '        [Orbit] = new[] { "OrbitId", "OrbitIds", "CanonicalObjectRef" },\n',
                     '        [Macro] = new[] { "MacroRevisionRef", "MacroRevisionRefs", "WordRef", "ResolvedDraftRef|WordRef" },\n', '        [Block] = new[] { "BlockRef" },\n'):
            self.assertIn(line, model)
        # A required argument only: the palette's own row takes the object as an option and is not in its own list.
        self.assertIn("row.Arguments.Any(argument => kinds.Contains(argument.Kind, StringComparer.Ordinal));\n", model)
        self.assertNotIn("argument.Kind.TrimEnd('?')", model)
        table = {row["id"]: row for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertEqual(table["command.find"]["arguments"], {"query": "Text", "object": "CanonicalObjectRef?"})
        # Every kind the palette reads is a kind the table still uses.
        used = {kind for row in table.values() for kind in row.get("arguments", {}).values()}
        for kind in ("PieceId", "OrbitId", "OrbitIds", "CanonicalObjectRef", "MacroRevisionRef", "MacroRevisionRefs", "WordRef", "ResolvedDraftRef|WordRef", "BlockRef"):
            self.assertIn(kind, used)

    def test_the_list_is_filtered_and_typed_mode_is_not(self):
        model = text(self.MODEL)
        self.assertIn("    public void Over(PaletteSelection? selection) { Selection = selection; ShowAll = false; }\n", model)
        self.assertIn("    public void SetShowAll(bool all) { ShowAll = Selection != null && all; }\n", model)
        self.assertIn("        Selection is { } over && !ShowAll ? Ranked(registry.Order.Where(id => over.ValidFor(registry.Commands[id])).Select(id => RowOver(over, id)).ToList(), query) : All(query);\n", model)
        self.assertIn("        return argument != null || row.Unavailable != null ? row : row with { Unavailable = PaletteSelection.NotTaken };\n", model)
        # Typed mode reads every row, whatever the palette is over.
        find = model[model.index("    public IReadOnlyList<PaletteRow> Find(string text)"):model.index("    public string Store()")]
        self.assertEqual(find.count('All("")'), 2)
        self.assertEqual(find.count('Rows("")'), 0)
        # One ranking for both lists: the selection ranks nothing.
        self.assertEqual(model.count("Ranked(rows, query)"), 1)
        self.assertEqual(model.count("    private IReadOnlyList<PaletteRow> Ranked(List<PaletteRow> rows, string query)\n"), 1)

    def test_the_palette_names_the_selection_and_the_switch_raises_its_row(self):
        palette = text(self.PALETTE)
        self.assertIn('    public const string OverName = "PaletteOver", OverLabel = "PaletteOverName", ShowAllName = "PaletteShowAll";\n', palette)
        self.assertIn('    private readonly Button showAll = ChromeWidgets.Tool("Show all", "", true);\n', palette)
        self.assertIn('    public static string OverLine(PaletteSelection selection) => "For " + selection.Name;\n', palette)
        self.assertIn("        column.AddChild(Query); column.AddChild(over); column.AddChild(list);", palette)
        self.assertIn("        showAll.Pressed += () => { if (Command != null) Safe.Raise(Command, PaletteSelection.ShowAllRow, null); else SetShowAll(!Model.ShowAll); };\n", palette)
        # The selection is read at an opening and goes when the palette closes; a second press keeps it, and the query and a form too.
        self.assertIn("        if (IsOpen) { if (ActiveForm != null) FocusActiveField(); else Query.GrabFocus(); return; }\n        Model.Over(Over?.Invoke()); Opened(byKeyboard);\n", palette)
        self.assertIn("        Closed += () => Model.Over(null);\n", palette)
        self.assertIn("    public void OpenOver(PaletteSelection? selection) { Model.Over(selection); Opened(); }\n", palette)

    def test_the_switch_is_a_draft_row_with_no_key(self):
        rows = {row["id"]: row for row in json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"]}
        row = rows["palette.show_all"]
        self.assertEqual((row["label"], row["kind"], row["contexts"], row["request"]), ("Show all commands", "app", ["any"], "CR-D03-22"))
        self.assertIn("Argument: none.", row["note"])
        self.assertNotIn("palette.show_all", text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))
        for name in ("keymap.json", "command-rows-draft.json", "command-rows-d02.json"):
            self.assertNotIn("palette.show_all", text(LAB / "data" / "design" / name), name)
        self.assertIn("palette.show_all", json.loads(text(LAB / "data" / "design" / "command-icons.json"))["labelOnly"])
        self.assertIn('    public const string ShowAllRow = "palette.show_all";\n', text(self.MODEL))
        self.assertIn('        PaletteRows.AddDrafts(registry, File.ReadAllText(Path.Combine(folder, "command-rows-d03.json")));\n', text(LAB / "app" / "Live" / "LabFrame.cs"))

    def test_both_hosts_open_over_the_samples_selection(self):
        lab, mount, shell = text(LAB / "app" / "Live" / "LabFrame.cs"), text(LAB / "app" / "Live" / "SampleMount.cs"), text(ROOT / "renderer" / "shell" / "project" / "ShellChrome.cs")
        solve, model = text(LAB / "app" / "Live" / "LabSolve.cs"), text(self.MODEL)
        self.assertIn("        palette.Over = () => Solves.TryGetValue(frame, out LabSolve? over) ? over.PaletteOver() : null;\n", lab)
        self.assertIn("        palette.Over = () => Solve.PaletteOver();\n", mount)
        self.assertIn("        palette.Command += run;\n", mount)
        self.assertIn("        palette.Command += Execute;\n", lab)
        for host in (lab, shell):
            self.assertIn("frame.OverlayCommands.Add(PaletteSelection.ShowAllRow);\n", host)
            self.assertIn("                case PaletteSelection.ShowAllRow: palette.SetShowAll(!commands.ShowAll); break;\n", host)
        self.assertIn("            PaletteSelection.ShowAllRow => commands.Selection != null ? null : PaletteSelection.NotOver,\n", lab)
        self.assertIn("            PaletteSelection.ShowAllRow => listed?.Selection != null ? null : PaletteSelection.NotOver,\n", shell)
        # The finder with an argument opens over the selection it names; outside sample mode the shell has none.
        self.assertIn('            "command.find" when argument != null => sample != null ? sample.Solve.SelectionReason(argument) : "it takes no argument here; type what you look for",\n', shell)
        self.assertIn('                case "command.find" when argument != null && sample != null: palette.OpenOver(sample.Solve.SelectionOf(argument)); break;\n', shell)
        self.assertLess(shell.index('"command.find" when argument != null =>'), shell.index('"command.find" or "transient.close" or "help.open"'))
        self.assertLess(shell.index("PaletteSelection.ShowAllRow => listed?.Selection"), shell.index("_ when ShellRows.Answers(command, argument)"))
        # The rail's hovered cell first, then the Library's record while the Library has the pointer or the keyboard.
        over = solve[solve.index("    public PaletteSelection? PaletteOver()"):solve.index("    public PaletteSelection? SelectionOf(")]
        self.assertLess(over.index("Rail.Hovered is int orbit"), over.index("Library.Current is { } record"))
        self.assertIn("        return Library.Current is { } record && LibraryView.OnSelected() ? SampleSelections.Record(record) : null;\n", over)
        panel = text(LAB / "app" / "Chrome" / "Ui" / "LibraryPanel.cs")
        on = panel[panel.index("    public bool OnSelected()"):panel.index("    // The filter takes the keyboard")]
        self.assertIn("        if (GetViewport()?.GuiGetFocusOwner() is { } owner && (owner == this || IsAncestorOf(owner))) return true;\n", on)
        # The pointer's place is the viewport's hovered control: no rectangle is compared, so an unlaid panel has none.
        self.assertIn("        for (Node? at = GetViewport()?.GuiGetHoveredControl(); at != null && at != this; at = at.GetParent())\n", on)
        self.assertIn('            if (at.HasMeta("library_record")) return at.GetMeta("library_record").AsString() == name && IsAncestorOf(at);\n', on)
        self.assertNotIn("GetGlobalMousePosition", on)
        # The sample's spelling: the orbit for the switch, the two locks and the residual view (the acceptance run of
        # 8 December 2026, A11), the macro for its preview and selection.
        self.assertIn('            Spell = command => command is "orbit.switch" or BlockKeys.OrbitSetRow or BlockKeys.OrbitUnlockRow or ResidualsView.Row ? name : null,\n', model)
        self.assertIn('            Spell = command => command switch { "macro.select" => record.Name, "operation.preview" => LibraryModel.PreviewRequest(record.Name), _ => null },\n', model)

    def test_the_checks_and_the_record(self):
        self.assertIn("        (nameof(D03A22ThePaletteListsTheRowsOfItsSelection), D03A22ThePaletteListsTheRowsOfItsSelection),\n", text(LAB / "tests" / "D03ATests.cs"))
        lane = text(LAB / "app" / "Live" / "D03UiA.cs")
        self.assertIn("        PaletteOpensOverASelection(host, frame, fault);\n", lane)
        self.assertIn('GD.Print("LOOKLAB_D03_PALETTE_OVER all=" + every + " orbit=" + rows + " macro=" + macroRows);', lane)
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        step = framework[framework.index("**A22. The palette's selection filter.**"):framework.index("**C25. LV1's camera rows.**")]
        for words in ("ADR-D01.18; D03-L-08", "- **As built:**", "`palette.show_all`", "CR-D03-22", "`command.find` with an argument", "Not built"):
            self.assertIn(words, step)
        self.assertIn('| CR-D03-22 | `palette.show_all`, "Show all commands" (kind app)', framework)


class A23OrbitJumpRow(unittest.TestCase):
    """ADR-D01.19, .64; D03-L-09: the typed orbit jump as a row. The row arms the jump the rail's held key holds; it is
    a draft row (CR-D03-24) with no key bound."""

    MODEL = LAB / "app" / "Chrome" / "Model" / "OrbitJumpRow.cs"
    RAIL = LAB / "app" / "Chrome" / "Ui" / "OrbitRail.cs"

    def setUp(self):
        sys.path.insert(0, str(SHELL))
        try:
            self.a, self.run = __import__("d03_a"), __import__("d02_run")
        finally:
            sys.path.remove(str(SHELL))
        self.script = json.loads(text(SHELL / "d02_scripts" / "d03-a-jump.json"))

    def good(self, home: str = "O07") -> list[dict]:
        dumps, orbit = [], home
        for i, (step, said) in enumerate(zip(self.a.JUMP_STEPS, self.a.JUMP_SAID)):
            orbit = self.a.JUMP_ORBIT.get(i, orbit)
            # An orbit's id on screen is no word of the jump: the jump's has a blank place.
            lines = [["frame", "Ready"], ["solve", "Orbits · one admissible order · demo data"], ["solve", "O07"], ["solve", "O12"]]
            if said:
                lines.append(["solve", said])
            if i >= self.a.JUMP_REFUSED:
                lines.append(["frame", "Jump to orbit by number: " + self.a.JUMP_REASON])
            rail = [{"id": f"O{n:02d}", "working": f"O{n:02d}" == orbit} for n in range(35)]
            dumps.append({"step": i, "do": step, "lines": lines, "d03": {"d": {"rail": rail}}})
        return dumps

    def test_the_row_is_one_draft_row_with_no_argument_and_no_key(self):
        rows = [row for row in json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"] if row["id"] == "orbit.jump"]
        self.assertEqual(rows, [{"id": "orbit.jump", "label": "Jump to orbit by number", "kind": "workspace", "contexts": ["any"],
                                 "note": "Arms the typed orbit jump: the next two digits select the working orbit, as orbit.switch does, "
                                         "and Esc lets go. The row selects nothing by itself. Argument: none.",
                                 "request": "CR-D03-24"}])
        # The table has the switch and no jump: the row is a request, and the table is not edited.
        table = [row["id"] for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]]
        self.assertEqual([row for row in table if row.startswith("orbit.")], ["orbit.switch"])
        for keymap in sorted((LAB / "data" / "design").glob("keymap*.json")):
            self.assertNotIn('"orbit.jump"', text(keymap), keymap.name)

    def test_the_model_arms_the_rails_own_jump_and_the_fixture_file_is_untouched(self):
        model = text(self.MODEL)
        self.assertIn("public sealed class ArmedJump\n", model)
        self.assertIn('    public const string Row = "orbit.jump";\n', model)
        self.assertIn(f'    public const string NoArgument = "{self.a.JUMP_REASON}";\n', model)
        self.assertIn("    public bool Armed => armed && jump.Held;\n", model)
        self.assertIn("        if (was && digit is >= 0 and <= 9 && jump.Typed.Length == 0) LetGo();\n", model)
        # The jump itself is the fixtures' file's, which this step does not edit (its digest is pinned by the learn
        # fixtures): the armed state is beside it.
        solving = text(LAB / "app" / "Chrome" / "Model" / "Solving.cs")
        self.assertIn("public sealed class OrbitJump\n", solving)
        self.assertNotIn("Armed", solving[solving.index("public sealed class OrbitJump\n"):solving.index("public enum InputRoute")])

    def test_the_rail_holds_types_and_releases_through_the_armed_jump_alone(self):
        rail = text(self.RAIL)
        self.assertIn("    public ArmedJump Armed => armed ??= new ArmedJump(Jump);\n", rail)
        self.assertIn("            if (key.Pressed && !key.Echo) Armed.Hold(); else if (!key.Pressed) Armed.Release();\n", rail)
        self.assertIn('        if (Armed.Digit(digit) is { } orbit) Safe.Raise(Command, "orbit.switch", OrbitAtlas.Name(orbit));\n', rail)
        self.assertIn("    public void Arm() { Armed.Arm(); Refresh(); }\n", rail)
        # Esc lets go and is the rail's; a key for a text field lets go and stays the field's; a hidden rail lets go.
        self.assertIn("        if (!IsVisibleInTree()) { if (Jump.Held) { Armed.Release(); Refresh(); } return; }\n", rail)
        self.assertIn("            if (escape || GetViewport().GuiGetFocusOwner() is LineEdit or TextEdit)\n", rail)
        self.assertIn("                if (escape) GetViewport().SetInputAsHandled();\n", rail)
        # What the rail says is the held key's own text, so an armed jump reads as a held one.
        self.assertIn("        typed.Text = Jump.Held ? \"O\" + Jump.Typed.PadRight(2, '_') : Undefined ? Numeral.Undefined.Word : \"\";\n", rail)
        self.assertIn('typed.Name = JumpLabel;', rail)
        # No code holds, types or releases the jump past the armed jump, so its flag is never stale.
        past = []
        for folder in (LAB / "app", PROJECT):
            for path in sorted(folder.rglob("*.cs")):
                if path != self.MODEL and re.search(r"\bJump\.(Hold|Release|Digit)\(", text(path)):
                    past.append(path.name)
        self.assertEqual(past, [])
        self.assertIn("        Draft.HeldCleared += () => { Rail!.Armed.Release(); Rail.Refresh(); };\n", text(LAB / "app" / "Live" / "LabSolve.cs"))

    def test_the_shell_carries_the_row_on_the_samples_rail(self):
        rows = text(PROJECT / "D03" / "RowsA.cs")
        self.assertIn("        ArmedJump.Row => RowsC.Sample?.Invoke()?.Solve.Rail != null,\n", rows)
        self.assertIn("        ArmedJump.Row => ArmedJump.Reason(argument, RowsC.Sample?.Invoke()?.Solve.Rail is { } shown && shown.IsVisibleInTree()),\n", rows)
        self.assertIn("            case ArmedJump.Row: RowsC.Sample?.Invoke()?.Solve.Rail?.Arm(); break;\n", rows)

    def test_the_script_plays_the_expected_steps_in_sample_mode(self):
        played = ["start"]
        for step in self.script["steps"]:
            if "wait_ms" in step:
                played.append(f"wait {step['wait_ms']} ms")
            elif "chord" in step:
                played.append("chord " + step["chord"])
            else:
                played.append("command " + step["command"] + (" " + step["argument"] if "argument" in step else ""))
        self.assertEqual(played, self.a.JUMP_STEPS)
        self.assertEqual(len(self.a.JUMP_SAID), len(self.a.JUMP_STEPS))
        self.assertEqual((self.script["name"], self.script["puzzle"], self.script["resolution"]), ("d03-a-jump", "jumble-off", "1280x720"))
        self.assertIn("d03-a-jump", self.run.IN_SAMPLE_MODE)
        self.assertEqual({step["command"] for step in self.script["steps"] if "command" in step}, {"orbit.jump"})
        # The digits typed are the pairs the expectation names: 12, a lone 0, 05 and 99.
        chords = [step["chord"] for step in self.script["steps"] if "chord" in step]
        self.assertEqual(chords, ["1", "2", "0", "Escape", "0", "5", "9", "9"])
        self.assertEqual(self.a.JUMP_ORBIT, {4: "O12", 10: "O05"})

    def test_the_expectation_holds_the_rails_words_the_orbit_and_the_refusal(self):
        expect = self.run.EXPECT["d03-a-jump"]
        self.assertEqual((expect.__name__, expect.__code__.co_code), ("expect_jump", self.a.expect_jump.__code__.co_code))
        self.assertEqual(expect(self.good(), {}, None), [])
        # A sample that opens on the first pair's orbit: the second pair still changes the orbit.
        self.assertEqual(expect(self.good("O12"), {}, None), [])
        short = self.good()[:-1]
        self.assertTrue(any("the steps written were" in problem for problem in expect(short, {}, None)))
        none = self.good(); none[0]["d03"]["d"]["rail"] = []
        self.assertEqual(expect(none, {}, None), ["the rail opens with the working orbits []"])
        stayed = self.good()
        for dump in stayed[4:10]:
            dump["d03"]["d"]["rail"] = [{"id": f"O{n:02d}", "working": n == 7} for n in range(35)]
        self.assertIn("step 4: the working orbit is ['O07'], not O12", expect(stayed, {}, None))
        silent = self.good(); silent[2]["lines"] = [line for line in silent[2]["lines"] if line[1] != "O__"]
        self.assertEqual(expect(silent, {}, None), ["step 2: the rail says [] of the jump, not 'O__'"])
        held = self.good(); held[4]["lines"].append(["solve", "O__"])
        self.assertEqual(expect(held, {}, None), ["step 4: the rail says ['O__'] of the jump, not None"])
        kept = self.good(); kept[7]["lines"].append(["solve", "O0_"])
        self.assertEqual(expect(kept, {}, None), ["step 7: the rail says ['O0_'] of the jump, not None"])
        early = self.good(); early[5]["lines"].append(["frame", "Jump to orbit by number: " + self.a.JUMP_REASON])
        self.assertEqual(expect(early, {}, None), ["step 5: the frame says the row's refusal"])
        accepted = self.good(); accepted[14]["lines"] = [line for line in accepted[14]["lines"] if self.a.JUMP_REASON not in line[1]]
        self.assertEqual(expect(accepted, {}, None), ["step 14: the frame does not say the row's refusal"])
        armed = self.good(); armed[14]["lines"].append(["solve", "O__"])
        self.assertEqual(expect(armed, {}, None), ["step 14: the rail says ['O__'] of the jump, not None"])

    def test_the_checks_and_the_framework_record_the_step(self):
        self.assertIn("(nameof(D03A23TheOrbitJumpAsARow), D03A23TheOrbitJumpAsARow),", text(LAB / "tests" / "D03ATests.cs"))
        ui = text(LAB / "app" / "Live" / "D03UiA.cs")
        self.assertEqual(ui.count("TheOrbitJumpRowArmsTheRail(host, frame, fault);"), 1)
        self.assertIn('GD.Print("LOOKLAB_D03_ORBIT_JUMP armed=3 held=1 to="', ui)
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        step = framework[framework.index("**A23. The orbit jump as a row.**"):framework.index("**A20. Rows that load a theme and a layout file.**")]
        for words in ("ADR-D01.19, .64; D03-L-09", "- **As built:**", "`orbit.jump`", "CR-D03-24", "`d03-a-jump`", "Not built"):
            self.assertIn(words, step)
        self.assertIn('| CR-D03-24 | `orbit.jump`, "Jump to orbit by number" (kind workspace)', framework)
        self.assertIn("| 80 | With `--d02 --sample`: open the finder and run \"Jump to orbit by number\".", framework)


class A20ThemeAndLayoutFile(unittest.TestCase):
    """ADR-D01.2; D03-P-02: rows that load a theme and a layout file. theme.select takes a family's id, and the draft
    row file.layout.apply (CR-D03-25) loads a layout file's layouts as one step of the layout history."""

    KEEPS = LAB / "app" / "Chrome" / "Model" / "LayoutKeeps.cs"
    THEMES = LAB / "app" / "Chrome" / "Model" / "ThemeRows.cs"

    def setUp(self):
        sys.path.insert(0, str(SHELL))
        try:
            self.a, self.run = __import__("d03_a"), __import__("d02_run")
        finally:
            sys.path.remove(str(SHELL))
        self.script = json.loads(text(SHELL / "d02_scripts" / "d03-a-files.json"))

    def good(self, opened: str = "graphite") -> list[dict]:
        dumps, count = [], 1   # "Opened"
        for step, (do, theme, (in_use, saved, writes)) in enumerate(zip(self.a.FILES_STEPS, self.a.FILES_THEME, self.a.FILES_KEPT)):
            theme = theme or opened
            more, name = self.a.FILES_HISTORY.get(step, (0, "Opened"))
            lines = [["frame", "Ready"]]
            if step in self.a.FILES_SAID:
                lines.append(["frame", "A row: " + self.a.FILES_SAID[step]])
            dumps.append({"step": step, "do": do, "sample": True, "lines": lines, "errors": {"lamp": True, "count": 0, "failures": 0},
                          "d03": {"a": {"theme": theme, "density": "standard", "high_contrast": False},
                                  "c_views": {"layouts": {"in_use": in_use, "rearranged": False, "saved": list(saved), "writes": writes, "session": True},
                                              "layout_steps": [count + more, name]}}})
        return dumps

    def test_the_theme_row_takes_a_familys_id(self):
        rows = text(self.THEMES)
        self.assertIn('    public const string Row = "theme.select", Next = "next", NextPreset = "preset.next";\n', rows)
        self.assertIn("        argument is null or Next or NextPreset || Names(families, argument) ? null\n", rows)
        self.assertIn('        : $"no theme family is named {argument}; the families are {string.Join(", ", families)}";\n', rows)
        # The families are the theme files, and the table's argument is the optional family.
        self.assertEqual(sorted(path.stem for path in (LAB / "data" / "design" / "themes").glob("*.json")), ["graphite", "paper"])
        table = {row["id"]: row for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertEqual(table["theme.select"]["arguments"], {"family": "ThemeFamilyId?"})
        # The lab and the shell select through the one helper; the shell's reason is the helper's with D02 on.
        select = "appearance.Edit(a => a.SetTheme(ThemeRows.Family(themes.Select(t => t.Id).ToArray(), a.Theme, argument)), true, true); break;"
        for host in (LAB / "app" / "Live" / "LabFrame.cs", PROJECT / "ShellChrome.cs"):
            self.assertEqual(text(host).count('                case "theme.select": ' + select), 1, host.name)
            self.assertEqual(text(host).count('case "theme.select" when argument == "preset.next": NextPreset(); break;'), 1, host.name)
        shell = text(PROJECT / "ShellChrome.cs")
        self.assertIn("            ThemeRows.Row when ShellJumble.On => ThemeRows.Reason(themes.Select(t => t.Id).ToArray(), argument),\n", shell)
        self.assertIn('            "density.preset.set" when ShellJumble.On => null,\n', shell)
        self.assertIn("            ThemeRows.Row when argument != null => ThemeRows.Reason(themes.Select(t => t.Id).ToArray(), argument),\n",
                      text(LAB / "app" / "Live" / "LabFrame.cs"))
        # The key map's two arguments are the two the helper keeps.
        bound = [binding.get("argument") for binding in json.loads(text(LAB / "data" / "design" / "keymap.json"))["bindings"] if binding["command"] == "theme.select"]
        self.assertEqual(sorted(bound), ["next", "preset.next"])

    def test_the_layout_file_row_is_one_draft_row_with_no_key(self):
        rows = [row for row in json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"] if row["id"] == "file.layout.apply"]
        self.assertEqual(rows, [{"id": "file.layout.apply", "label": "Apply layout file", "kind": "workspace", "contexts": ["any"],
                                 "note": "Loads a layout file's layouts as saved layouts and shows the first, as one layout-history step. "
                                         "A file that fails its check loads nothing. Argument: the file's name.",
                                 "request": "CR-D03-25"}])
        table = [row["id"] for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]]
        self.assertEqual([row for row in table if row.startswith("file.layout")], [])
        self.assertIn("file.keymap.apply", table)
        for keymap in sorted((LAB / "data" / "design").glob("keymap*.json")):
            self.assertNotIn("file.layout.apply", text(keymap), keymap.name)

    def test_the_file_is_read_whole_and_loaded_as_save_as_writes(self):
        keeps = text(self.KEEPS)
        self.assertIn('    public const string ApplyRow = "file.layout.apply", ApplyStep = "Layout file";\n', keeps)
        self.assertIn("        layouts.Select(layout => Save(layout.Name, layout.Arrangement)).ToArray();\n", keeps)
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        load = frame[frame.index("    public string? LoadLayouts(string path, string text)"):frame.index("    // A workspace the solver has rearranged is marked on its tab")]
        # Read first, and nothing is written before the file passed.
        self.assertLess(load.index("LayoutKeeps.Read(text, PresetNames)"), load.index("keeps.Load(layouts)"))
        self.assertLess(load.index("if (reason != null) return LayoutKeeps.Refused(path, reason);"), load.index("keeps.Load(layouts)"))
        self.assertLess(load.index("if (layouts.Count == 0) return LayoutKeeps.NoLayouts(path);"), load.index("keeps.Load(layouts)"))
        self.assertIn("        else SelectWorkspace(first);\n", load)
        self.assertIn("{ Workspace = first; ResetWorkspace(first); }", load)

    def test_the_shell_loads_the_file_as_one_named_layout_step(self):
        rows = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn("command == LayoutKeeps.CheckRow || command == LayoutKeeps.ApplyRow) && Keeps != null)", rows)
        self.assertIn("        LayoutKeeps.CheckRow or LayoutKeeps.ApplyRow => LayoutKeeps.CheckReason(argument, argument != null && LayoutFiles.Read(argument) != null),\n", rows)
        arm = rows[rows.index("        if (command == LayoutKeeps.ApplyRow)\n"):]
        arm = arm[:arm.index("            return;\n        }\n") + 30]
        self.assertIn("            void Load() => refused = loading.LoadLayouts(argument, System.Text.Encoding.UTF8.GetString(file));\n", arm)
        self.assertIn("            if (LayoutStep != null) LayoutStep(LayoutKeeps.ApplyStep, Load); else Load();\n", arm)
        self.assertIn("            if (refused != null) loading.Say(refused, true);\n", arm)
        # The dump states the theme family in use, which the frame draws in.
        self.assertIn('            ["theme"] = frame.Tokens.Theme.Id,\n', text(PROJECT / "D03" / "RowsA.cs"))

    def test_the_script_plays_the_expected_steps_in_sample_mode(self):
        played = ["start"] + ["command " + step["command"] + (" " + step["argument"] if "argument" in step else "") for step in self.script["steps"]]
        self.assertEqual(played, self.a.FILES_STEPS)
        self.assertEqual((self.script["name"], self.script["puzzle"], self.script["resolution"]), ("d03-a-files", "jumble-off", "2000x1200"))
        self.assertIn("d03-a-files", self.run.IN_SAMPLE_MODE)
        self.assertEqual((len(self.a.FILES_THEME), len(self.a.FILES_KEPT)), (len(self.a.FILES_STEPS),) * 2)
        # The files are the sample store's two, and one that is not there.
        keeps = text(self.KEEPS)
        self.assertIn('SampleFile = "sample-layouts.json", DamagedFile = "damaged-layouts.json";', keeps)
        self.assertIn('[SampleFile] = File(("Wide views", wide), ("Plain", first)),', keeps)

    def test_the_expectation_holds_the_theme_the_layouts_and_the_one_step(self):
        expect = self.run.EXPECT["d03-a-files"]
        self.assertEqual((expect.__name__, expect.__code__.co_code), ("expect_files", self.a.expect_files.__code__.co_code))
        self.assertEqual(expect(self.good(), {}, None), [])
        self.assertEqual(expect(self.good("paper"), {}, None), [])
        self.assertTrue(any("the steps written were" in problem for problem in expect(self.good()[:-1], {}, None)))
        stayed = self.good(); stayed[1]["d03"]["a"]["theme"] = "graphite"
        self.assertEqual(expect(stayed, {}, None), ["step 1: the theme family is 'graphite', not 'paper'"])
        took = self.good(); took[3]["d03"]["a"]["theme"] = "slate"
        self.assertEqual(expect(took, {}, None), ["step 3: the theme family is 'slate', not 'graphite'"])
        quiet = self.good(); quiet[3]["lines"] = [["frame", "Ready"]]
        self.assertEqual(expect(quiet, {}, None), [f"step 3: the frame does not say {self.a.FILES_SAID[3]!r}"])
        # The load: both layouts saved, the first shown as it was saved, and one step by its name.
        half = self.good(); half[5]["d03"]["c_views"]["layouts"]["saved"] = ["Wide views"]
        self.assertTrue(any(problem.startswith("step 5: the layouts are ('user:Wide views', ['Wide views'], 2)") for problem in expect(half, {}, None)))
        edited = self.good(); edited[5]["d03"]["c_views"]["layouts"]["rearranged"] = True
        self.assertEqual(expect(edited, {}, None), ["step 5: the loaded layout user:Wide views reads as rearranged"])
        base = self.good()[2]["d03"]["c_views"]["layout_steps"][0]
        two = self.good(); two[5]["d03"]["c_views"]["layout_steps"] = [base + 2, "Layout file"]
        self.assertEqual(expect(two, {}, None), [f"step 5: the layout history is {[base + 2, 'Layout file']!r}, not {[base + 1, 'Layout file']!r}"])
        named = self.good(); named[5]["d03"]["c_views"]["layout_steps"] = [base + 1, "Workspace: Wide views"]
        self.assertTrue(any("step 5: the layout history is" in problem for problem in expect(named, {}, None)))
        # The undo keeps the saved layouts; a refused file writes nothing and makes no step.
        lost = self.good(); lost[6]["d03"]["c_views"]["layouts"]["saved"] = []
        self.assertTrue(any(problem.startswith("step 6: the layouts are") for problem in expect(lost, {}, None)))
        wrote = self.good(); wrote[7]["d03"]["c_views"]["layouts"]["writes"] = 3
        self.assertTrue(any(problem.startswith("step 7: the layouts are") for problem in expect(wrote, {}, None)))
        stepped = self.good(); stepped[7]["d03"]["c_views"]["layout_steps"] = [base + 2, "Layout file"]
        self.assertTrue(any("step 7: the layout history is" in problem for problem in expect(stepped, {}, None)))
        lit = self.good(); lit[8]["errors"] = {"lamp": True, "count": 1, "failures": 1}
        self.assertTrue(any("step 8: the error lamp" in problem for problem in expect(lit, {}, None)))
        outside = self.good(); outside[0]["sample"] = False
        self.assertIn("a step ran outside sample mode", expect(outside, {}, None))
        stepped = self.good(); stepped[2]["d03"]["c_views"]["layout_steps"] = [base + 1, "Appearance: theme graphite"]
        self.assertTrue(any("the layout history is" in problem and "after graphite" in problem for problem in expect(stepped, {}, None)))

    def test_the_checks_and_the_framework_record_the_step(self):
        self.assertIn("(nameof(D03A20AThemeByItsFamilyAndALayoutFile), D03A20AThemeByItsFamilyAndALayoutFile),", text(LAB / "tests" / "D03ATests.cs"))
        ui = text(LAB / "app" / "Live" / "D03UiA.cs")
        self.assertEqual(ui.count("AThemeByItsFamilyAndALayoutFile(host, frame, fault);"), 1)
        self.assertIn('GD.Print("LOOKLAB_D03_FILE_ROWS theme="', ui)
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        step = framework[framework.index("**A20. Rows that load a theme and a layout file.**"):framework.index("**A21.")]
        for words in ("ADR-D01.2; D03-P-02", "- **As built:**", "`theme.select`", "`file.layout.apply`", "CR-D03-25", "`d03-a-files`", "Not built"):
            self.assertIn(words, step)
        self.assertIn('| CR-D03-25 | `file.layout.apply`, "Apply layout file" (kind workspace)', framework)
        self.assertIn("| 81 | With `--d02 --sample`: open the finder, type `> theme.select paper` and run it.", framework)


class A21FullText(unittest.TestCase):
    """ADR-D01.7; D03-P-13: while the pointer is on a label that is drawn shortened, the routed view's status line
    shows its full text; it goes when the pointer leaves, and a label that fits writes nothing."""

    FRAME = LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs"
    MODEL = LAB / "app" / "Chrome" / "Model" / "FullText.cs"

    def setUp(self):
        sys.path.insert(0, str(SHELL))
        try:
            self.a, self.run = __import__("d03_a"), __import__("d02_run")
        finally:
            sys.path.remove(str(SHELL))
        self.script = json.loads(text(SHELL / "d02_scripts" / "d03-a-full-text.json"))

    def good(self) -> list[dict]:
        said = "Check layout file: " + self.a.FULL_REFUSAL
        dumps = []
        for step, (do, says, shown) in enumerate(zip(self.a.FULL_STEPS, self.a.FULL_SAID, self.a.FULL_SHOWN)):
            lines = [["frame", "Solve"], ["view:Global", "nothing hovered"], ["view:Local", "nothing hovered"]]
            if says:
                lines.append(["frame", said])
            if shown:
                lines[1] = ["view:Global", said]
            dumps.append({"step": step, "do": do, "lines": lines})
        return dumps

    def test_the_model_gives_a_full_text_only_to_a_label_short_of_room(self):
        model = text(self.MODEL)
        self.assertIn("        if (string.IsNullOrWhiteSpace(text) || needed <= drawn + Slack) return null;\n", model)
        self.assertIn("    public static string Line(string? keyNote, string? full, string composed) => keyNote ?? full ?? composed;\n", model)

    def test_the_frame_measures_the_label_under_the_pointer_and_writes_the_routed_views_line(self):
        frame = text(self.FRAME)
        measure = frame[frame.index("    public static string? Shortened(Control? control)"):frame.index("    private static float TextWidth(Font font, int size, string text)")]
        # A label that wraps is never shortened; a label or a button that clips or trims is measured against its width.
        self.assertIn("case Label label when label.AutowrapMode == TextServer.AutowrapMode.Off && (label.ClipText || label.TextOverrunBehavior != TextServer.OverrunBehavior.NoTrimming):", measure)
        self.assertIn("case Button button when button.ClipText || button.TextOverrunBehavior != TextServer.OverrunBehavior.NoTrimming:", measure)
        self.assertEqual(measure.count("return FullText.Of("), 2)
        self.assertIn("            default:\n                return null;\n", measure)
        show = frame[frame.index("    public void ShowFullText(Control? under)"):]
        show = show[:show.index("\n    }\n") + 7]
        # Only a control of this frame that is on screen; the view that was chosen; and the view that showed it lets go.
        self.assertIn("under != null && IsInstanceValid(under) && IsAncestorOf(under) && under.IsVisibleInTree() ? ChromeWidgets.Shortened(under) : null;", show)
        self.assertIn("        ViewFrame? view = full == null ? null : RoutedView;\n", show)
        self.assertIn("        if (fullIn != null && IsInstanceValid(fullIn)) fullIn.FullLabel = null;\n", show)
        # The frame asks at each process step, once it is laid out, with the control under the pointer.
        process = frame[frame.index("    public override void _Process(double delta)"):]
        process = process[:process.index("\n    }\n")]
        self.assertLess(process.index(") Flush();"), process.index("        ShowFullText(pointer == null ? null : GetViewport().GuiGetHoveredControl());\n"))
        self.assertEqual(frame.count("ShowFullText(pointer == null ? null : GetViewport().GuiGetHoveredControl());"), 1)
        # The view's line: a key's notice, then the full text, then its own line; the tooltip follows.
        self.assertEqual(frame.count("FullText.Line(keyNote, fullText, StatusLine.Compose("), 2)
        self.assertIn("    public string? FullLabel { get => fullText; set { if (fullText == value) return; fullText = value; RefreshStatus(); } }\n", frame)
        # The status line itself wraps (C6), so it never reads as shortened.
        self.assertIn("        Status.AutowrapMode = TextServer.AutowrapMode.WordSmart; Status.SizeFlagsHorizontal = SizeFlags.ExpandFill;\n", frame)
        # The shell adds nothing: the shared frame does it for every host.
        for path in sorted(PROJECT.rglob("*.cs")):
            self.assertNotIn("ShowFullText", text(path), path.name)

    def test_the_script_plays_the_expected_steps_in_sample_mode(self):
        played = ["start"]
        for step in self.script["steps"]:
            played.append("hover " + step["hover_control"] if "hover_control" in step else "command " + step["command"] + " " + step["argument"])
        self.assertEqual(played, self.a.FULL_STEPS)
        self.assertEqual((self.script["name"], self.script["puzzle"], self.script["resolution"]), ("d03-a-full-text", "jumble-off", "2000x1200"))
        self.assertIn("d03-a-full-text", self.run.IN_SAMPLE_MODE)
        self.assertEqual((len(self.a.FULL_SAID), len(self.a.FULL_SHOWN)), (len(self.a.FULL_STEPS),) * 2)
        # The refusal is far longer than a 2000 px window can show on one line, at any font the design system has.
        self.assertGreater(len(self.a.FULL_REFUSAL), 400)
        self.assertNotIn(" ", self.a.FULL_FILE)
        # The two controls the pointer goes to have the names the script gives.
        frame = text(self.FRAME)
        self.assertIn('Notice.Name = "FrameNotice";', frame)
        self.assertIn('ChromeWidgets.Text(noticeLeft > 0 ? message ?? Model.Refusal ?? "" : "", "DimLabel", true); Notice.Name = "FrameNotice";', frame)
        self.assertIn('Name = "OrbitRail"', text(LAB / "app" / "Chrome" / "Ui" / "OrbitRail.cs"))
        # A step whose control is not there, or has no area on screen, says so in its name, so the steps differ.
        driver = text(PROJECT / "D02" / "ShellJumble.cs")
        self.assertIn('else _doing += " (clipped)";', driver)
        self.assertIn('else _doing += " (not found)";', driver)

    def test_the_expectation_holds_the_status_lines_copy_of_the_frames_line(self):
        expect = self.run.EXPECT["d03-a-full-text"]
        self.assertEqual((expect.__name__, expect.__code__.co_code), ("expect_full_text", self.a.expect_full_text.__code__.co_code))
        self.assertEqual(expect(self.good(), {}, None), [])
        clipped = self.good(); clipped[2]["do"] += " (clipped)"
        self.assertTrue(any("the steps written were" in problem for problem in expect(clipped, {}, None)))
        missing = self.good(); missing[2]["lines"][1] = ["view:Global", "nothing hovered"]
        self.assertEqual(expect(missing, {}, None), ["step 2: the views whose status line shows the full text are [], not one with the whole line"])
        both = self.good(); both[2]["lines"][2] = ["view:Local", both[2]["lines"][1][1]]
        self.assertTrue(any(problem.startswith("step 2: the views whose status line shows the full text are ['view:Global', 'view:Local']") for problem in expect(both, {}, None)))
        cut = self.good(); cut[5]["lines"][1] = ["view:Global", self.a.FULL_REFUSAL]
        self.assertTrue(any(problem.startswith("step 5: the views whose status line shows the full text are ['view:Global']") for problem in expect(cut, {}, None)))
        stays = self.good(); stays[3]["lines"][1] = ["view:Global", stays[2]["lines"][1][1]]
        self.assertEqual(expect(stays, {}, None), ["step 3: ['view:Global'] shows the frame's line in its status line"])
        early = self.good(); early[1]["lines"][2] = ["view:Local", early[2]["lines"][1][1]]
        self.assertEqual(expect(early, {}, None), ["step 1: ['view:Local'] shows the frame's line in its status line"])
        unsaid = self.good(); unsaid[4]["lines"] = unsaid[4]["lines"][:3]
        self.assertEqual(expect(unsaid, {}, None), ["step 4: the frame's line says the refusal in 0 lines"])

    def test_the_checks_and_the_framework_record_the_step(self):
        self.assertIn("(nameof(D03A21AShortenedLabelsFullText), D03A21AShortenedLabelsFullText),", text(LAB / "tests" / "D03ATests.cs"))
        ui = text(LAB / "app" / "Live" / "D03UiA.cs")
        self.assertEqual(ui.count("AShortenedLabelsFullTextInTheStatusLine(host, frame, fault);"), 1)
        self.assertIn('GD.Print("LOOKLAB_D03_FULL_TEXT shown=3 fits=1 pointer=1 chars="', ui)
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        step = framework[framework.index("**A21. A shortened label's full text in the status line.**"):framework.index("**C23.")]
        for words in ("ADR-D01.7; D03-P-13", "- **As built:**", "`d03-a-full-text`", "Not built"):
            self.assertIn(words, step)
        self.assertIn("| 82 | With `--d02 --sample`: narrow the window, or a side panel, until a line in a panel ends in", framework)


class CaptureMenus(unittest.TestCase):
    """Block 3's capture-only script (the integrator's request, 7 December 2026): d03-a-menus is played for its
    pictures, so its expectation checks the steps and the error lamp alone."""

    def setUp(self):
        sys.path.insert(0, str(SHELL))
        try:
            self.a, self.run = __import__("d03_a"), __import__("d02_run")
        finally:
            sys.path.remove(str(SHELL))
        self.script = json.loads(text(SHELL / "d02_scripts" / "d03-a-menus.json"))

    def played(self) -> list[str]:
        names = ["start"]
        for step in self.script["steps"]:
            if "wait_ms" in step:
                names.append(f"wait {step['wait_ms']} ms")
            elif "chord" in step or "text" in step:
                names.append("chord " + step["chord"] if "chord" in step else "text " + step["text"])
            elif "command" in step:
                names.append("command " + step["command"] + (" " + step["argument"] if "argument" in step else ""))
            else:
                names.append(f"unknown {sorted(step)}")
        return names

    def good(self) -> list[dict]:
        return [{"step": index, "do": step, "errors": {"lamp": True, "count": 0, "failures": 0, "last": None}}
                for index, step in enumerate(self.a.MENUS_STEPS)]

    def test_the_script_plays_the_expected_steps_in_sample_mode_on_the_base_puzzle(self):
        self.assertEqual(self.played(), self.a.MENUS_STEPS)
        self.assertEqual((self.script["name"], self.script["puzzle"]), ("d03-a-menus", "jumble-off"))
        self.assertIn("d03-a-menus", self.run.IN_SAMPLE_MODE)
        self.assertIn("capture only", self.script["note"])

    def test_the_expectation_checks_the_steps_and_the_lamp_alone(self):
        expect = self.run.EXPECT["d03-a-menus"]
        self.assertEqual(expect(self.good(), {}, None), [])
        missed = self.good(); missed[7]["do"] += " (not pressed: no key)"
        self.assertTrue(any("the steps written were" in problem for problem in expect(missed, {}, None)))
        lit = self.good(); lit[2]["errors"] = {"lamp": True, "count": 1, "failures": 1, "last": "InvalidOperationException"}
        self.assertTrue(any("step 2: the error lamp" in problem for problem in expect(lit, {}, None)))
        bare = self.good(); bare[0]["errors"] = {}
        self.assertTrue(any("step 0: the error lamp" in problem for problem in expect(bare, {}, None)))

    def test_each_row_and_argument_is_one_the_shell_carries(self):
        rows = [(step["command"], step.get("argument")) for step in self.script["steps"] if "command" in step]
        self.assertEqual(rows, [("radial.edit", "radial.view"), ("settings.show", "appearance.density"), ("learn.card.open", "LV8")])
        keymap = json.loads(text(LAB / "data" / "design" / "keymap.json"))
        self.assertIn("radial.view", json.dumps(keymap))
        self.assertIn('Add("appearance.density", AppearanceArea, "Density", AppearancePanel, ChoiceControl("Density"),', text(LAB / "app" / "Chrome" / "Model" / "Settings.cs"))
        levels = {level["id"]: level for level in json.loads(text(LAB / "data" / "learn" / "levels.json"))["levels"]}
        self.assertIsNotNone(levels["LV8"]["reward"])  # the card the script opens carries a reward line (E8)


if __name__ == "__main__":
    unittest.main()
