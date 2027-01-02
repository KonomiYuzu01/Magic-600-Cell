"""ADR-D03, track D (dumps, documents and editor inputs): the track's static pins (build framework, part 1).

Build step A0 adds this file with one pin: the track's stubs exist and are registered. The track adds its own pins here,
never to tests/test_renderer_shell.py. Standard library only.
"""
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
TRACK = "D"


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


def sidecar():
    import importlib.util
    spec = importlib.util.spec_from_file_location("m600_d03_d_test", SHELL / "d03_d.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def good_dump(do: str, workspace: str = "solve") -> dict:
    """A synthetic dump line in D1's shape, as ShellJumble writes it in sample mode."""
    return {
        "do": do, "sample": True,
        "lines": [["frame", "600"], ["frame", "Workspace: Solve"], ["view:Global", "Global"],
                  ["panel:history", "History"], ["frame", "  let a = 1;\n\nshow(a);"], ["overlay:ContextMenu", "Unavailable: no preview"]],
        "errors": {"lamp": True, "count": 0, "failures": 0},
        "d03": {"d": {"workspace": workspace, "focus_mode": False, "pair_maximised": False, "status": [], "rail": [],
                      "keymap": [], "echo": []}},
    }


class D1Dumps(unittest.TestCase):
    """D1 (D03-T-08): the text dumps of every surface, holding only what is on screen."""

    def test_screen_text_reads_lists_trees_the_editor_and_tooltips_in_view(self):
        screen = text(LAB / "app" / "Chrome" / "Ui" / "ScreenText.cs")
        self.assertIn("case ItemList list: Rows(list, group, lines); break;", screen)
        self.assertIn("if (node is Window { Visible: false }) return;", screen)
        self.assertIn("case Tree tree: Rows(tree, group, lines); break;", screen)
        self.assertIn("case TextEdit edit when Shown(edit) is { Length: > 0 } shown:", screen)
        self.assertIn("node is BaseButton tipped && ScreenWords.Tip(text, tipped.TooltipText)", screen)
        # Only what is on screen: the rows and lines in view, through the model's rules.
        for rule in ("ScreenWords.Range(first, last, list.ItemCount)", "ScreenWords.InView(", "edit.GetFirstVisibleLine()",
                     "edit.GetLastFullVisibleLine()", "edit.GetNextVisibleLineOffsetFrom", "item.GetNextVisible()"):
            self.assertIn(rule, screen)
        model = text(LAB / "app" / "Chrome" / "Model" / "Editor.cs")
        self.assertIn("public static class ScreenWords", model)

    def test_rows_d_dumps_the_layout_and_handles_the_three_log_rows_only(self):
        rows = text(PROJECT / "D03" / "RowsD.cs")
        # D10, D11 and D12: the rows track D carries out are the import of a checked log, "Use this log's layout"
        # and "Compare with log"; every other row is none of its.
        self.assertIn("public bool Handles(string command, string? argument) => command == LogImport.Row || command == LogLayout.Row || command == LogCompare.Row;", rows)
        self.assertIn('line["d"] = new SortedDictionary<string, object?>', rows)
        # The d object's fields; D18's drag is an object of its own beside it (D18ViewDrag).
        fields = re.findall(r'\["(\w+)"\] = frame\.', rows.split('line["d"] = ')[1].split("        };\n")[0])
        self.assertEqual(fields, ["workspace", "focus_mode", "pair_maximised", "rail", "keymap"])
        # The layout fields come from the frame in Dump; status is added to the finished line (WithStatus, CS M6).
        self.assertEqual(set(fields) | {"status", "echo"}, set(sidecar().D_FIELDS))
        # The constructor does nothing: RowsD declares none, and its frame is set by the driver.
        self.assertNotIn("public RowsD(", rows)
        jumble = text(PROJECT / "D02" / "ShellJumble.cs")
        self.assertEqual(jumble.count("D03.RowsD.Frame = frame;"), 1)
        self.assertIn("D02's switch, the launch's --d02", jumble)

    def test_shape_accepts_a_screen_dump(self):
        self.assertEqual(sidecar().shape(good_dump("start")), [])

    def test_shape_refuses_what_is_not_on_screen_or_misshapen(self):
        d = sidecar()
        for change, word in (
            (lambda dump: dump["lines"].append(["dock", "History"]), "group"),
            (lambda dump: dump["lines"].append(["frame", " "]), "blank"),
            (lambda dump: dump["lines"].append(["frame", "Commit "]), "ends in a space"),
            (lambda dump: dump["lines"].append(["frame"]), "pair"),
            (lambda dump: dump.pop("lines"), "no lines"),
            (lambda dump: dump.pop("d03"), "no d03"),
            (lambda dump: dump["d03"].update(e={"defects": ["D7"]}), "d03.e.defects"),
            (lambda dump: dump["d03"]["d"].update(samples=[1]), "track D's fields"),
            (lambda dump: dump["d03"].update(c=[{"source": "x"}]), "d03.c[0].source"),
            (lambda dump: dump["d03"]["d"].update(focus_mode="no"), "focus_mode"),
            (lambda dump: dump["d03"]["d"].update(workspace="nowhere"), "workspace"),
            (lambda dump: dump["d03"].pop("d"), "RowsD.Frame is not set"),
        ):
            dump = good_dump("start")
            change(dump)
            problems = d.shape(dump)
            self.assertTrue(any(word in problem for problem in problems), (word, problems))

    def test_the_dump_script_dumps_each_layout_in_sample_mode(self):
        d = sidecar()
        script = json.loads((SHELL / "d02_scripts" / "d03-d-dump.json").read_text(encoding="utf-8"))
        self.assertEqual(script["name"], "d03-d-dump")
        self.assertEqual(script["format"], "magic600-d02-script/1")
        arguments = [step["argument"] for step in script["steps"] if step.get("command") == "workspace.set"]
        workspaces = [w["id"] for w in json.loads((LAB / "data" / "design" / "workspaces.json").read_text(encoding="utf-8"))["workspaces"]]
        self.assertEqual(arguments, ["layout:" + w for w in workspaces])
        self.assertEqual(d.WORKSPACES, tuple(workspaces))
        dumps = [good_dump(do) for do in d.DUMP_STEPS]
        for k, w in enumerate(workspaces):
            for i in (3 + 2 * k, 4 + 2 * k):
                if i < len(dumps):
                    dumps[i]["d03"]["d"]["workspace"] = w
        self.assertEqual(d.expect_dump(dumps, {}, None), [])
        wrong = json.loads(json.dumps(dumps))
        wrong[5]["d03"]["d"]["workspace"] = "solve"
        self.assertTrue(any("step 5" in p for p in d.expect_dump(wrong, {}, None)))
        outside = json.loads(json.dumps(dumps))
        outside[0]["sample"] = False
        self.assertIn("the dump script runs outside sample mode", d.expect_dump(outside, {}, None))
        failed = json.loads(json.dumps(dumps))
        failed[2]["errors"]["failures"] = 1
        self.assertTrue(any(p.startswith("step 2: error lamp") for p in d.expect_dump(failed, {}, None)))
        self.assertTrue(d.expect_dump(dumps[:-1], {}, None)[0].startswith("the steps written were"))

    def test_register_adds_to_the_runs_tables_without_rebinding(self):
        from types import SimpleNamespace
        d = sidecar()
        expect, sample, fixture = {"x": None}, {"y"}, {"z"}
        run = SimpleNamespace(EXPECT=expect, IN_SAMPLE_MODE=sample, ON_FIXTURE=fixture)
        d.register(run)
        self.assertIs(run.EXPECT, expect)
        self.assertIs(run.IN_SAMPLE_MODE, sample)
        self.assertIs(run.ON_FIXTURE, fixture)
        self.assertIn("d03-d-dump", expect)
        self.assertEqual(sample, {"y", "d03-d-dump", "d03-d-documents", "d03-d-compile-key", "d03-d-import", "d03-d-log-layout",
                                  "d03-d-log-compare", "d03-d-notebook", "d03-d-log-view", "d03-d-instruments", "d03-d-restore",
                                  "d03-d-view-drag"})
        for name in (p.stem for p in (SHELL / "d02_scripts").glob("d03-d-*.json")):
            self.assertIn(name, d.EXPECT)

    def test_console_and_headless_checks_carry_d1(self):
        self.assertIn("(nameof(D03DScreenWordsReadOnlyWhatIsShown), D03DScreenWordsReadOnlyWhatIsShown)",
                      text(LAB / "tests" / "D03DTests.cs"))
        ui = text(LAB / "app" / "Live" / "D03UiD.cs")
        self.assertIn("ScreenReadsOnlyWhatIsShown(host, fault);", ui)
        self.assertIn("tree.ScrollToItem(root.GetChild(Many - 1));", ui)
        self.assertIn('Require(!lines.Contains("D1 hidden popup"), fault, "a hidden popup\'s contents are read");', ui)


class D2BackslashInput(unittest.TestCase):
    """D2 (D03-E-04): one expansion function, used by the editor, the command bar and the = fields (A6 adds the palette)."""

    def test_one_expansion_in_the_model(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "Editor.cs")
        self.assertIn("public static SymbolEdit? Expand(string text, int caret, int index = 0)", model)
        self.assertIn("public sealed record SymbolEdit(int Start, int End, string Symbol)", model)
        self.assertEqual(model.count("public static class SymbolInput"), 1)

    def test_the_editor_the_command_bar_and_the_equals_fields_use_it(self):
        editor = text(LAB / "app" / "Chrome" / "Ui" / "ScriptPanels.cs")
        self.assertIn("SymbolInput.Expand(Code.GetLine(line), column, index)", editor)
        self.assertNotIn("Code.InsertTextAtCaret(found[index].Symbol)", editor)
        widgets = text(LAB / "app" / "Chrome" / "Ui" / "ScriptWidgets.cs")
        bar = widgets.split("public sealed partial class CommandBar")[1].split("public void Ask(")[0]
        self.assertIn("SymbolKeys.Attach(Input);", bar)
        self.assertIn("SymbolInput.Complete(field.Text, field.CaretColumn)", widgets)
        self.assertIn("field.EmitSignal(LineEdit.SignalName.TextChanged, field.Text);", widgets)
        fields = text(LAB / "app" / "Chrome" / "Ui" / "InspectorPanels.cs")
        begin = fields.split("public void BeginEdit(")[1].split("public string? Type(")[0]
        self.assertIn("SymbolKeys.Attach(Editor);", begin)
        # Review point 4: no key in the fields. Tab stays the editor's own key for a candidate; D2 adds no key.
        keys = widgets.split("public static class SymbolKeys")[1].split("public static class ScriptDrag")[0]
        self.assertNotIn("Key.", keys)
        self.assertIn("public static void Attach(LineEdit field) => field.TextChanged += _ => Take(field);", keys)
        self.assertIn("public static SymbolEdit? Complete(string text, int caret)", text(LAB / "app" / "Chrome" / "Model" / "Editor.cs"))

    def test_console_and_headless_checks_carry_d2(self):
        self.assertIn("(nameof(D03DBackslashInputExpandsOneName), D03DBackslashInputExpandsOneName)",
                      text(LAB / "tests" / "D03DTests.cs"))
        self.assertIn("TabTakesASymbolInAField(fault);", text(LAB / "app" / "Live" / "D03UiD.cs"))


class D3Documents(unittest.TestCase):
    """D3 (D03-E-13, E-15, E-20, E-18, E-03, E-22 part): restore, problems, the palette route, the ticks."""

    def test_the_shell_restores_reports_and_routes(self):
        documents = text(PROJECT / "D02" / "ShellDocuments.cs")
        self.assertIn("DocumentSet.Restore(SampleDocuments.ExitInventory(store, compiler, ChangedSinceExit), store, compiler)", documents)
        self.assertNotIn("set.Open(SampleDocuments.MidLogPath);", documents)
        self.assertIn("set.Route(argument) == OpenRoute.List", documents)
        self.assertIn("tabs.ShowList(argument!);", documents)
        # Review point 1: the reporting is D03's (RowsD.cs), and D02's file only calls it.
        self.assertEqual(documents.count("D03.DocumentProblems.Report(set);"), 3)
        # K2 gap package 11: the window's one list, the sample's or the live one, is given before the documents load.
        chrome = text(PROJECT / "ShellChrome.cs")
        mounted = chrome.index("DocumentProblems.Mount(problems, sample == null ? Feed.Console : null);")
        self.assertLess(mounted, chrome.index("ShellDocuments.Load(frame, registry, sample);"))
        self.assertNotIn("Reported", documents)
        rows = text(PROJECT / "D03" / "RowsD.cs")
        self.assertIn("tab.Report(Severity.Error, problem.Text, problem.Source, problem.Line);", rows)
        self.assertIn('json.WriteBoolean("list", tabs.ListOpen);', documents)

    def test_the_model_and_the_row_carry_d3(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "Documents.cs")
        for pin in ("public enum OpenRoute { Activate, Read, List, Missing }", "public OpenRoute Route(string? argument)",
                    "public IReadOnlyList<DocumentFeedback> Feedback()", "public static string ExitInventory(MemoryDocumentStore store"):
            self.assertIn(pin, model)
        row = text(LAB / "app" / "Chrome" / "Ui" / "DocumentTabs.cs")
        self.assertIn('public const string DiskSlot = "document.tab.disk";', row)
        self.assertIn('Label disk = Mark("", "severity.warning", DiskSlot);', row)
        self.assertIn("public void ShowList(string search) => OpenList(search.Trim(), true);", row)
        # R6: the solved mark returns before any length is drawn, and the length is the level of the track.
        tick = row.split("private static void DrawRailTick")[1].split("private static void DrawLamp")[0]
        self.assertLess(tick.index("if (cell.Solved)"), tick.index("track.Size.X * (float)level"))

    def test_console_and_headless_checks_carry_d3(self):
        tests = text(LAB / "tests" / "D03DTests.cs")
        for name in ("D03DDocumentsRestoreWithTheDiskMark", "D03DDocumentProblemsGoToTheSharedTab", "D03DOpenRoutesToTheList",
                     "D03DLogTicksFollowR6", "D03DInlineOutputsCollapse"):
            self.assertIn(f"(nameof({name}), {name})", tests)
        # The row's disk mark and its list are drawn UI: tests/test_shared_chrome.py keeps DocumentRow out of Live/, so
        # no headless check builds one; gate sitting row 10 (d03-d-documents) sees them in the window.
        self.assertNotIn("DocumentRow", text(LAB / "app" / "Live" / "D03UiD.cs"))


class D5SourcesAndLists(unittest.TestCase):
    """D5 (D03-E-07 part, D03-P-41 part, D03-P-35, D03-L-01): drag sources, the Problems list, the flash, the card."""

    def test_rail_orbits_and_library_macros_are_drag_sources(self):
        rail = text(LAB / "app" / "Chrome" / "Ui" / "OrbitRail.cs")
        self.assertIn('ScriptDrag.Source(this, at => At(at) is int orbit ? SixCsService.Reference("orbit", OrbitAtlas.Name(orbit)) : null);', rail)
        library = text(LAB / "app" / "Chrome" / "Ui" / "LibraryPanel.cs")
        self.assertIn('if (record.IsMacro) { string reference = SixCsService.Reference("macro", record.Name); ScriptDrag.Source(name, () => reference); }', library)
        # A5's scan reads every `() => Call(` in the Library as an action that must send a registry row.
        panel = library.split("public sealed partial class LibraryPanel")[1].split("public sealed partial class SignatureMarks")[0]
        self.assertNotRegex(panel, r"\(\) => SixCsService")
        self.assertIn("public static void Source(Control control, Func<Vector2, string?> reference)", text(LAB / "app" / "Chrome" / "Ui" / "ScriptWidgets.cs"))
        # Left out: dragging a sticker or a cell out of a view, where a drag turns the camera.
        self.assertNotIn("ScriptDrag", text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs"))

    def test_problems_build_only_the_rows_in_view(self):
        panels = text(LAB / "app" / "Chrome" / "Ui" / "InspectorPanels.cs")
        feedback = panels.split("public sealed partial class FeedbackPanel")[1]
        self.assertIn("foreach (Problem p in shown.Skip(first).Take(count))", feedback)
        self.assertIn("FeedbackWindow.Of(Model.Shown.Count(), tokens().Px(\"row.height\"), scroll.ScrollVertical, scroll.Size.Y)", feedback)
        self.assertNotIn("foreach (Problem p in Model.Shown.Reverse())", feedback)
        # Review point 2: Find Last Error scrolls after the next frame's layout.
        self.assertIn("GetTree().Connect(SceneTree.SignalName.ProcessFrame, Callable.From(() => { if (IsInstanceValid(scroll)) scroll.ScrollVertical = offset; }), (uint)ConnectFlags.OneShot);", feedback)
        model = text(LAB / "app" / "Chrome" / "Model" / "Inspect.cs")
        self.assertIn("(int first, int count) = VirtualRows.Range(rows, rowHeight, offset, view);", model)

    def test_the_flash_words_come_from_the_model(self):
        self.assertIn("Feedback.Ended += task => frame.Say(TaskFlash.Words(task)", text(LAB / "app" / "Live" / "SampleInspect.cs"))

    def test_console_checks_carry_d5(self):
        tests = text(LAB / "tests" / "D03DTests.cs")
        for name in ("D03DRailOrbitsAndMacrosAreReferences", "D03DProblemsBuildOnlyRowsInView", "D03DCompletionFlashOncePerTask",
                     "D03DHelpCardKeepsItsWordBudget"):
            self.assertIn(f"(nameof({name}), {name})", tests)


class D1StatusPatterns(unittest.TestCase):
    """CS finding M6 (section 0.3): D1's dump lists, for each status pattern on screen, its role and its shape word."""

    def test_a_status_pattern_on_screen_is_listed_with_its_role_and_shape(self):
        d = sidecar()
        dump = good_dump("start")
        # The host reports the conflict pattern drawn on 3 pieces in Global; the preview pattern is fed but not drawn.
        dump["status_patterns"] = {"sent": True, "statuses": {
            "conflict": {"count": 3, "global": 3, "local": 0, "pattern": {"shape": "cross_hatch"}},
            "preview": {"count": 9, "global": 0, "local": 0, "pattern": {"shape": "dashed_edge"}},
        }}
        problems = d.shape(dump)
        self.assertTrue(any("conflict" in problem for problem in problems), problems)
        self.assertIn("d03.d.status", text(PROJECT / "D03" / "RowsD.cs"))
        # Listed as the change writes it: the conflict pattern alone, its shape word from status-patterns.json.
        dump["d03"]["d"]["status"] = [{"role": "conflict", "shape": "cross_hatch", "views": ["Global"]}]
        self.assertEqual(d.shape(dump), [])
        self.assertEqual(d.PATTERN_SHAPES["conflict"], "cross_hatch")
        for wrong in ([{"role": "conflict", "shape": "hatch", "views": ["Global"]}],
                      [{"role": "conflict", "shape": "cross_hatch", "views": ["Global"]},
                       {"role": "preview", "shape": "dashed_edge", "views": ["Global"]}],
                      [{"role": "conflict", "shape": "cross_hatch", "views": ["Side"]}], []):
            dump["d03"]["d"]["status"] = wrong
            self.assertTrue(d.shape(dump), wrong)
        # Review minor 1: a count that is no number gives a problem line, not a TypeError.
        dump["d03"]["d"]["status"] = [{"role": "conflict", "shape": "cross_hatch", "views": ["Global"]}]
        dump["status_patterns"]["statuses"]["preview"]["local"] = "many"
        self.assertTrue(any("preview.local is 'many'" in problem for problem in d.shape(dump)), d.shape(dump))
        dump["status_patterns"]["statuses"]["preview"]["local"] = 0
        # Nothing sent: nothing is on screen, whatever the counts say.
        dump["status_patterns"]["sent"] = False
        dump["d03"]["d"]["status"] = []
        self.assertEqual(d.shape(dump), [])

    def test_the_writer_adds_the_status_list_from_the_line_itself(self):
        rows = text(PROJECT / "D03" / "RowsD.cs")
        self.assertIn('d["status"] = new JsonArray(ScreenWords.Statuses(root["status_patterns"])', rows)
        self.assertIn("stream.Write(D03.RowsD.Finish(buffer.ToArray(), D03.RowsD.EchoSince(ref _echoSeen)));", text(PROJECT / "D02" / "ShellJumble.cs"))
        self.assertIn("public static IReadOnlyList<StatusOnScreen> Statuses(JsonNode? statusPatterns)",
                      text(LAB / "app" / "Chrome" / "Model" / "Editor.cs"))
        self.assertIn("(nameof(D03DStatusPatternsOnScreen), D03DStatusPatternsOnScreen)", text(LAB / "tests" / "D03DTests.cs"))


class D4CaretAndPicks(unittest.TestCase):
    """D4 (D03-E-01, D03-E-02 part, D03-P-30 part) and gate sitting row 10's script."""

    def test_the_caret_states_cover_their_script(self):
        states = json.loads((LAB / "data" / "samples" / "caret-states.json").read_text(encoding="utf-8"))
        self.assertEqual(states["format"], "magic600-caret-states/1")
        script = (LAB / "data" / "samples" / states["program"]).read_text(encoding="utf-8").splitlines()
        self.assertEqual(len(states["states"]), len(script))
        self.assertLessEqual(set(states["states"]), {"mid", "endgame", "fresh"})
        self.assertIn("Sample data", states["note"])

    def test_the_wiring_is_the_shells_few_lines(self):
        documents = text(PROJECT / "D02" / "ShellDocuments.cs")
        self.assertEqual(documents.count("D03.SamplePicks.Mount(frame, sample);"), 1)
        rows = text(PROJECT / "D03" / "RowsD.cs")
        mount = rows.split("internal static class SamplePicks")[1]
        for pin in ("ShellPick.SelectionChanged += Picked;", "ShellPick.SelectionChanged -= Picked;", "rail.Chosen += Chosen;",
                    "rail.Chosen -= Chosen;", "sample.Scripts.CaretState += Caret;", "sample.Scripts.CaretState -= Caret;",
                    "frame.TreeExiting += () =>", "sample.Solve.Demo.Show(state)"):
            self.assertIn(pin, mount)
        self.assertNotIn("Commit", mount)

    def test_reveal_never_takes_focus(self):
        panels = text(LAB / "app" / "Chrome" / "Ui" / "ScriptPanels.cs")
        reveal = panels.split("public void Reveal(ScriptEntry entry)")[1].split("private (int First, int Last) Region")[0]
        self.assertNotIn("GrabFocus", reveal)
        self.assertIn("Safe.Raise(CaretRested, Open, Code.GetCaretLine() + 1);", panels)
        scripts = text(LAB / "app" / "Live" / "LabScripts.cs")
        self.assertIn("if (Outputs.At(cell) is { } command && Find(command) is { } entry) Editor.Reveal(entry);", scripts)

    def test_facts_keep_chosen_by_and_use_existing_words(self):
        inspect = text(LAB / "app" / "Live" / "SampleInspect.cs")
        self.assertIn('Inspector.SetFact(PickFacts.Cells, "Cells", cells);', inspect)
        self.assertIn('Inspector.SetFact(PickFacts.Slots, "Sticker slots", slots);', inspect)
        self.assertEqual(inspect.count('"Chosen by"'), 1)
        model = text(LAB / "app" / "Chrome" / "Model" / "Inspect.cs")
        # K2: the pick's own words, with the cells by their names (C1 to C600).
        self.assertIn(": (piece.Where, piece.Named);", model)
        self.assertIn('public string Where => InPreview ? "in a preview" : Cell is int cell ? "cell " + CapNaming.Cell(cell) : "off lattice";', model)
        self.assertIn("OrbitAtlas.Name(orbit), rail!.Tip(orbit)", text(PROJECT / "D03" / "RowsD.cs"))

    def test_track_d_has_no_focus_none_site(self):
        # The orbit rail's one site is the cells' while the pointer lies over them (P4.12); tests/test_d03_a.py counts it.
        for name in ("ScreenText.cs", "DocumentTabs.cs", "ScriptPanels.cs", "ScriptWidgets.cs", "InspectorPanels.cs",
                     "LibraryPanel.cs"):
            self.assertNotIn("FocusModeEnum.None", text(LAB / "app" / "Chrome" / "Ui" / name), name)

    def test_the_documents_script_and_its_expectation(self):
        d = sidecar()
        script = json.loads((SHELL / "d02_scripts" / "d03-d-documents.json").read_text(encoding="utf-8"))
        self.assertEqual(script["name"], "d03-d-documents")
        self.assertIn("d03-d-documents", d.IN_SAMPLE_MODE)

        def dump(do):
            line = good_dump(do)
            line["documents"] = {"row": True, "active": "session", "list": False, "list_rows": [],
                                 "problems": ["final hash does not match"],
                                 "tabs": [{"id": i, "diskChanged": i == "sweep.6cs", "lamp": None} for i in d.SAMPLE_DOCUMENTS]}
            return line
        dumps = [dump(do) for do in d.DOCUMENT_STEPS]
        dumps[2]["documents"].update(list=True, list_rows=list(d.SAMPLE_LOGS))
        for i in (4, 5, 6):
            dumps[i]["documents"]["active"] = "sweep.6cs"
        dumps[6]["documents"]["tabs"][5]["lamp"] = "Problems"
        self.assertEqual(d.expect_documents(dumps, {}, None), [])
        for break_it, word in ((lambda x: x[2]["documents"].update(list=False), "step 2"),
                               (lambda x: x[0]["documents"]["tabs"][4].update(diskChanged=True), "changed on disk"),
                               (lambda x: x[6]["documents"]["tabs"][5].update(lamp="NotCompiled"), "lamp"),
                               (lambda x: x[3]["documents"].update(problems=[]), "failed log"),
                               (lambda x: x.pop(), "steps written")):
            broken = json.loads(json.dumps(dumps))
            break_it(broken)
            self.assertTrue(any(word in p for p in d.expect_documents(broken, {}, None)), word)

    def test_console_checks_carry_d4(self):
        tests = text(LAB / "tests" / "D03DTests.cs")
        for name in ("D03DCaretShowsTheStateAfterItsLine", "D03DAPickFillsSelectionFactsAndRevealsItsLine"):
            self.assertIn(f"(nameof({name}), {name})", tests)


class RunFindings(unittest.TestCase):
    """The reduced run's findings on D03-T-08 (D-F1 to D-F4): the dump misses things the build draws."""

    def test_f1_the_dump_carries_every_drawn_rail_cell(self):
        self.assertIn('["rail"] = ', text(PROJECT / "D03" / "RowsD.cs"))
        self.assertIn("rail", sidecar().D_FIELDS)

    def test_f2_the_dump_carries_every_drawn_key_cap_while_the_key_map_shows(self):
        self.assertIn('["keymap"] = ', text(PROJECT / "D03" / "RowsD.cs"))
        self.assertIn("keymap", sidecar().D_FIELDS)

    def test_f3_an_empty_fields_placeholder_is_read(self):
        self.assertIn("PlaceholderText", text(LAB / "app" / "Chrome" / "Ui" / "ScreenText.cs"))
        self.assertIn('Require(lines.Contains("D1 placeholder field")', text(LAB / "app" / "Live" / "D03UiD.cs"))

    def test_f4_the_dump_carries_the_commands_echoed_since_the_last(self):
        self.assertIn("D03.RowsD.Finish(", text(PROJECT / "D02" / "ShellJumble.cs"))
        self.assertIn("echo", sidecar().D_FIELDS)


class F5Minors(unittest.TestCase):
    """D-F5: the read's minors on D4."""

    def test_a_behaviour_check_of_the_caret_and_the_reveal(self):
        ui = text(LAB / "app" / "Live" / "D03UiD.cs")
        self.assertIn("TheCaretDrivesTheStateAndARevealDoesNot(host, frame, fault);", ui)
        self.assertIn('"a pick\'s reveal started the follow wait, so it switches the sample state"', ui)
        reveal = text(LAB / "app" / "Chrome" / "Ui" / "ScriptPanels.cs").split("public void Reveal(ScriptEntry entry)")[1].split("private (int First")[0]
        self.assertIn("follow.Stop(); revealedAt = (Code.GetCaretLine(), Code.GetCaretColumn());", reveal)
        self.assertIn("if (!revealed && follow.IsInsideTree()", text(LAB / "app" / "Chrome" / "Ui" / "ScriptPanels.cs"))
        self.assertIn("D-F5: raised on every click", text(LAB / "app" / "Chrome" / "Ui" / "OrbitRail.cs"))


class D6CommandBar(unittest.TestCase):
    """Part 2, D6 (ADR-D03.36, .37; T4-Q1 (1), T4-Q7 (1)): the command bar opens in the routed view's status line
    without dimming, echoes its call there with its result, and Enter opens it from a view context while F4 stays."""

    def test_the_bar_has_a_row_and_f4_in_the_two_view_contexts(self):
        import json
        design = LAB / "data" / "design"
        rows = {row["id"]: row for row in json.loads(text(design / "command-rows-d03.json"))["commands"]}
        self.assertEqual((rows["script.bar"]["label"], rows["script.bar"]["request"]), ("Command bar", "CR-D03-13"))
        # The lab registers the same id with the same label, and only where no row has it.
        scripts = text(LAB / "app" / "Live" / "LabScripts.cs")
        self.assertIn('("script.bar", "Command bar", ', scripts)
        self.assertIn("if (!registry.Commands.ContainsKey(id)) registry.Add(", scripts)
        over = json.loads(text(design / "keymap-d03.json"))["bindings"]
        self.assertEqual(sorted((b["key"], b["context"]) for b in over if b["command"] == "script.bar"),
                         [("F4", "global-view"), ("F4", "local-view")])
        # ADR round, P1: Enter in a view makes the row of steps.
        self.assertEqual(sorted(b["context"] for b in over if (b["key"], b["command"]) == ("Enter", "operation.execute")), ["global-view", "local-view"])
        base = json.loads(text(design / "keymap.json"))["bindings"]
        self.assertEqual([b for b in base if b["key"] == "Enter"], [])
        self.assertNotIn('"script.bar"', text(design / "keymap.json"))
        self.assertIn('frame.HostKeys["F4"] = () => run("script.bar", null);', text(LAB / "app" / "Live" / "SampleMount.cs"))
        # The row is registered before the overlay that binds it is read.
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertLess(chrome.index("d03Drafts = ShellRows.AddDrafts(registry, folder);"), chrome.index("RowsA.KeyOverlay"))

    def test_the_bar_opens_in_the_routed_views_status_line_and_echoes_there(self):
        self.assertIn("(nameof(D03D6TheBarEchoesItsCall), D03D6TheBarEchoesItsCall)", text(LAB / "tests" / "D03DTests.cs"))
        bar = text(LAB / "app" / "Chrome" / "Ui" / "ScriptWidgets.cs")
        for needs in ("public Func<Rect2?>? Place { get; set; }", "public event Action<string>? Entering;", "public event Action<string>? Ran;",
                      "Rect2? place = IsInsideTree() ? Place?.Invoke() : null; Docked = place != null;",
                      "Input.FocusExited += () => { if (Docked) Close(); };"):
            self.assertIn(needs, bar)
        overlay = text(LAB / "app" / "Chrome" / "Ui" / "CommandPalette.cs")
        self.assertIn("protected void Dock(Rect2? at)", overlay)
        self.assertIn("ground.Visible = at == null;", overlay)
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        for needs in ("public Rect2 FooterRect => footerBox.GetGlobalRect();", "public void SayIn(ViewFrame? view, string line, bool warning = false)",
                      "public ViewFrame RoutedView => "):
            self.assertIn(needs, frame)
        # Only the shell gives the bar a place, with D02 on in sample mode; Look Lab's bar stays ADR-D01's overlay.
        chrome = text(PROJECT / "ShellChrome.cs")
        on = chrome.index("if (ShellJumble.On && sample != null)")
        block = chrome[on:on + 1900]
        for needs in ("commandBar.Place = () => { barView = frame.RoutedView; return barView.FooterRect; };",
                      "commandBar.Entering += _ => barSaid = frame.Said;", "commandBar.Ran += typedLine =>",
                      "frame.SayIn(barView, KeyNotice.Bar("):
            self.assertIn(needs, block)
        self.assertNotIn(".Place = ", "".join(text(path) for path in (LAB / "app" / "Live").rglob("*.cs")))
        self.assertIn("public static string Echo(string command, string? argument)", text(LAB / "app" / "Chrome" / "Model" / "Commands.cs"))
        self.assertIn("public static string Echo(string call, string? label, string? result)", text(LAB / "app" / "Chrome" / "Model" / "KeyNotice.cs"))


class D7Rerun(unittest.TestCase):
    """Part 2, D7 (ADR-D03.54; T5-Q10 (1)): a stopped job's Tasks row offers Rerun; its host runs it again."""

    def test_a_stopped_job_offers_rerun_where_the_shell_names_a_host(self):
        self.assertIn("(nameof(D03D7AStoppedJobOffersRerun), D03D7AStoppedJobOffersRerun)", text(LAB / "tests" / "D03DTests.cs"))
        model = text(LAB / "app" / "Chrome" / "Model" / "Inspect.cs")
        for needs in ("public IDictionary<string, Action<TaskItem>> Reruns { get; }",
                      "public bool CanRerun(TaskItem task) => task.State == TaskState.Cancelled && Reruns.ContainsKey(task.Origin) && !asked.Contains(task.Id);",
                      "public bool Rerun(int id)", 'public const string RerunWord = "Rerun"'):
            self.assertIn(needs, model)
        panel = text(LAB / "app" / "Chrome" / "Ui" / "InspectorPanels.cs")
        self.assertIn("if (Model.CanRerun(task))", panel)
        self.assertIn('again.Name = "TaskRerun";', panel)
        # The scripts host sends a rerun through the host's run, so it passes the same gate and joins the queue.
        scripts = text(LAB / "app" / "Live" / "LabScripts.cs")
        body = scripts[scripts.index("public void Rerun(TaskItem task)"):]
        self.assertIn("run(entry.Command, null);", body[:600])
        # Only the shell names hosts, with D02 on in sample mode: without it no row offers Rerun.
        chrome = text(PROJECT / "ShellChrome.cs")
        on = chrome.index("if (ShellJumble.On && sample != null)")
        self.assertIn('jobs.Reruns["script"] = mount.Scripts.Rerun; jobs.Reruns["tasks"] = _ => mount.Inspect.StartTask();', chrome[on:on + 1200])
        self.assertNotIn("Reruns[", "".join(text(path) for path in (LAB / "app").rglob("*.cs") if path.name != "Inspect.cs"))
        # The stop's notice names the key and the job (A10, A11).
        arm = text(LAB / "app" / "Chrome" / "Model" / "EscArm.cs")
        self.assertIn("StoppedWords", arm)
        self.assertIn("case EscStep.Stopped: frame.Say(EscArm.StoppedWords(job!)); return true;", chrome)


class D8DumpAndLamp(unittest.TestCase):
    """Part 2, D8 (run findings): the rail's dump lines name all 35 cells, and the lamp shows no raw path."""

    @staticmethod
    def dumps(rail: str) -> list[dict]:
        sys.path.insert(0, str(SHELL))
        try:
            import importlib
            run = importlib.import_module("d02_run")
        finally:
            sys.path.remove(str(SHELL))
        chip = ["Net \u00b7 unchecked", "Strict \u00b7 unchecked", "Net \u00b7 unchecked"]
        frames = {1: chip[0], 3: chip[1], 5: chip[2]}
        return run, [{"do": do, "lines": [["rail", rail]] + ([["frame", frames[i]]] if i in frames else [])}
                     for i, do in enumerate(run.RAIL_LOCK_STEPS)]

    def test_the_rail_names_every_cell_by_the_name_a_click_takes(self):
        self.assertIn("(nameof(D03D8TheDumpNamesEveryCell), D03D8TheDumpNamesEveryCell)", text(LAB / "tests" / "D03DTests.cs"))
        model = text(LAB / "app" / "Chrome" / "Model" / "Solving.cs")
        self.assertIn('public static string Line(RailCell cell) => $"{cell.Id} lock: {Protections.Words(cell.Protection)}";', model)
        self.assertIn("cells.Where(cell => all || cell.Protection != ProtectionKinds.None).Select(Line);", model)
        rail = text(LAB / "app" / "Chrome" / "Ui" / "OrbitRail.cs")
        self.assertIn("public bool NamesAll { get; set; }", rail)
        self.assertIn('public string LockWords => string.Join("\\n", OrbitRailModel.Lines(rail.Cells(), rail.NamesAll));', rail)
        # Only the shell asks for every cell, with D02 on in sample mode: Look Lab's rail spells its locks as before.
        chrome = text(PROJECT / "ShellChrome.cs")
        on = chrome.index("if (ShellJumble.On && sample != null)")
        self.assertIn("sample.Solve.Rail.NamesAll = true;", chrome[on:on + 1400])
        self.assertNotIn("NamesAll = ", "".join(text(path) for path in (LAB / "app").rglob("*.cs")))
        # A click by text takes a cell's id or its whole dump line.
        self.assertIn("if (all[i].Id == wanted || OrbitRailModel.Line(all[i]) == wanted)", text(PROJECT / "D02" / "ShellJumble.cs"))

    def test_the_rail_locks_row_reads_a_rail_that_names_every_cell(self):
        locked = ["O01 lock: whole orbit", "O02 lock: positions", "O03 lock: identities", "O04 lock: positions, a block"]
        every = locked + [f"O{i:02d} lock: none" for i in range(5, 36)]
        self.assertEqual(len(every), 35)
        for lines in (locked, every):
            run, dumps = self.dumps("\n".join(lines))
            self.assertEqual(run.expect_rail_locks(dumps, {}, None), [])
        # A rail of open cells only spells no lock, and a line that names no kind is still refused.
        run, dumps = self.dumps("\n".join(f"O{i:02d} lock: none" for i in range(1, 36)))
        self.assertIn("step 1: the rail spells no lock", run.expect_rail_locks(dumps, {}, None))
        run, dumps = self.dumps("\n".join(locked + ["O05 lock: partial", "O06 open"]))
        problems = run.expect_rail_locks(dumps, {}, None)
        self.assertTrue(any("O05 lock: partial" in problem and "O06 open" in problem for problem in problems), problems)

    def test_the_lamp_and_problems_show_a_file_by_its_name(self):
        log = text(LAB / "app" / "Chrome" / "Model" / "ErrorLog.cs")
        self.assertIn("public static string Line(string text, bool names) => names ? Paths.Replace(Line(text), path => Leaf(path.Value)) : Line(text);", log)
        # The log file still takes the whole text: only the shown line is cut.
        self.assertIn('File.AppendAllText(file, DateTime.Now.ToString("HH:mm:ss ", System.Globalization.CultureInfo.InvariantCulture) + text + "\\n");', log)
        errors = text(LAB / "app" / "Chrome" / "Ui" / "ChromeErrors.cs")
        self.assertIn("public static bool FileNames { get; set; }", errors)
        self.assertIn("first = ErrorLog.Line(now.Fresh[0], ChromeErrors.FileNames);", errors)
        self.assertIn("Problems.Report(Severity.Error, ErrorLog.Line(failure, ChromeErrors.FileNames), Source, 0);", errors)
        # The shell turns it on with D02 on, before the sample mounts the lamp; nothing in Look Lab does.
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("ChromeErrors.FileNames = ShellJumble.On;", chrome)
        self.assertLess(chrome.index("ChromeErrors.FileNames = ShellJumble.On;"), chrome.index("new SampleMount("))
        self.assertLess(chrome.index("ChromeErrors.FileNames = ShellJumble.On;"), chrome.index("ChromeErrors.Mount("))
        self.assertNotIn("FileNames = ", "".join(text(path) for path in (LAB / "app").rglob("*.cs")))


class EchoReadsBack(unittest.TestCase):
    """Block 1's read, on A9 and D6: the echo of an argument that holds a quote or a backslash reads back to it."""

    def test_the_echo_escapes_as_the_languages_strings_do(self):
        commands = text(LAB / "app" / "Chrome" / "Model" / "Commands.cs")
        self.assertIn('command + "(\\"" + Escape(argument) + "\\");";', commands)
        self.assertIn("int close = Closing(text, at + 1); if (close < 0) return null;", commands)
        self.assertIn("word = Unescape(text.Substring(at + 1, close - at - 1)); at = close + 1;", commands)
        # The language's own writer escapes the same two characters the same way (rust/c600-syntax/src/lex.rs, quote).
        lexer = text(ROOT / "rust" / "c600-syntax" / "src" / "lex.rs")
        self.assertIn("""'"' => out.push_str("\\\\\\""),""", lexer)
        self.assertIn("""'\\\\' => out.push_str("\\\\\\\\"),""", lexer)
        self.assertIn("the echo does not read back: ", text(LAB / "tests" / "D03DTests.cs"))


class D9DocumentRowsAndKeys(unittest.TestCase):
    """D9 (ADR-D03.39, .44; T4-Q3 (1); D03-E-12): Compile is Ctrl+B, and every document row is offered in every mode
    and is the open session's outside sample mode (K2 P3). The behaviour is the
    console test's (D03D9*) and the two window scripts'; these pin the key, the shell's wiring and the expectations."""

    def test_compile_is_ctrl_b_in_the_d03_overlay_only(self):
        design = LAB / "data" / "design"
        over = json.loads(text(design / "keymap-d03.json"))["bindings"]
        self.assertEqual([b for b in over if b["command"] == "file.document.compile"],
                         [{"key": "Ctrl+B", "context": "global", "command": "file.document.compile"}])
        self.assertEqual([b["command"] for b in over if b["key"] == "Ctrl+B"], ["file.document.compile"])
        # The default keys and the key sets leave the chord and the row alone: the overlay loads only with D02 on.
        for name in ["keymap.json"] + sorted("keymaps/" + p.name for p in (design / "keymaps").glob("*.json")):
            for binding in json.loads(text(design / name)).get("bindings", []):
                self.assertNotEqual(binding["key"], "Ctrl+B", name)
                self.assertNotEqual(binding["command"], "file.document.compile", name)
        # The keymap has no context of a document: global reaches the editor and every document tab.
        self.assertIn('public static readonly IReadOnlyList<string> Contexts = Array.AsReadOnly(new[] { Global, "global-view", "local-view", "editor", "preview" });',
                      text(LAB / "app" / "Chrome" / "Model" / "Commands.cs"))

    def test_every_document_row_is_offered_in_every_mode(self):
        table = json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))
        rows = sorted(row["id"] for row in table["commands"] if row["id"].startswith("file.document."))
        d = sidecar()
        self.assertEqual(rows, sorted(row for row, _argument, _label in d.ROWS))
        labels = {row["id"]: row["label"] for row in table["commands"]}
        for row, _argument, label in d.ROWS:
            self.assertEqual(labels[row], label, row)
        documents = text(PROJECT / "D02" / "ShellDocuments.cs")
        # The rows are the table's that the document set handles, whatever the mode. Outside sample mode the session's services
        # take them before the shell's own set is asked (K2 P3), whose reason is for a window without them.
        self.assertIn("if (DocumentSet.Handles(id)) Rows.Add(id);", documents)
        self.assertIn("sampleOn ? documents?.Unavailable(command, argument) : Waiting;", documents)
        self.assertIn('private const string Waiting = "the document services are not in this build yet";', documents)
        services = text(PROJECT / "ShellAdapters.Services.cs")
        self.assertIn("public string? Missing => null;", services)
        self.assertIn("public bool Handles(string command, string? argument) => SessionServices.Handles(command) && !ShellAdapters.Third.Handles(command, argument);", services)
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertLess(chrome.index("_ when ShellAdapters.Owner(command, argument) is { } package"), chrome.index("_ when ShellDocuments.Handles(command)"))
        self.assertIn("_ when ShellDocuments.Handles(command) => ShellDocuments.Unavailable(command, argument),", chrome)
        self.assertIn('frame.Say($"{registry.Commands[command].Label}: {why}", true);', chrome)

    def test_the_compile_keys_script_and_its_expectation(self):
        d = sidecar()
        script = json.loads(text(SHELL / "d02_scripts" / "d03-d-compile-key.json"))
        self.assertEqual(script["name"], d.COMPILE_KEY)
        self.assertEqual([step for step in script["steps"] if "chord" in step], [{"chord": "Ctrl+B"}] * 2)
        self.assertIn(d.COMPILE_KEY, d.IN_SAMPLE_MODE)
        self.assertIs(d.EXPECT[d.COMPILE_KEY], d.expect_compile_key)

        def dump(do, active, lamp):
            line = good_dump(do)
            line["documents"] = {"row": True, "active": active, "list": False, "list_rows": [], "problems": [],
                                 "tabs": [{"id": i, "diskChanged": i == "sweep.6cs", "lamp": lamp if i == "sweep.6cs" else
                                           "NotCompiled" if i.endswith(".6cs") else None} for i in d.SAMPLE_DOCUMENTS]}
            return line
        active = ["session"] * 4 + ["sweep.6cs"] * 3
        dumps = [dump(do, active[i], "Problems" if i >= 5 else "NotCompiled") for i, do in enumerate(d.COMPILE_KEY_STEPS)]
        dumps[5]["lines"].append(["frame", "Ctrl+B \u00b7 Compile document \u00b7 compiled with problems"])
        self.assertEqual(d.expect_compile_key(dumps, {}, None), [])
        clean = json.loads(json.dumps(dumps))
        for line in clean[5:]:
            line["documents"]["tabs"][5]["lamp"] = "Clean"
        self.assertTrue(any("notice" in p for p in d.expect_compile_key(clean, {}, None)))      # the word is the lamp's
        clean[6]["lines"].append(["frame", "Ctrl+B \u00b7 Compile document \u00b7 compiled clean"])
        self.assertEqual(d.expect_compile_key(clean, {}, None), [])
        for break_it, word in ((lambda x: x[3]["documents"]["tabs"][4].update(lamp="Clean"), "changed a lamp"),
                               (lambda x: x[3]["documents"].update(active="census.6cs"), "steps 2 and 3"),
                               (lambda x: x[4]["documents"]["tabs"][5].update(lamp="Clean"), "step 4"),
                               (lambda x: x[6]["documents"]["tabs"][5].update(lamp="NotCompiled"), "step 6"),
                               (lambda x: x[5]["lines"].pop(), "notice"),
                               (lambda x: x[0].update(sample=False), "outside sample mode"),
                               (lambda x: x[2]["errors"].update(count=1), "error lamp"),
                               (lambda x: x.pop(), "steps written")):
            broken = json.loads(json.dumps(dumps))
            break_it(broken)
            self.assertTrue(any(word in p for p in d.expect_compile_key(broken, {}, None)), word)

    def test_the_document_rows_script_and_its_expectation(self):
        d = sidecar()
        script = json.loads(text(SHELL / "d02_scripts" / "d03-d-document-rows.json"))
        self.assertEqual(script["name"], d.DOCUMENT_ROWS)
        self.assertEqual(["start"] + [f"wait {step['wait_ms']} ms" if "wait_ms" in step else
                                      " ".join(filter(None, ("command", step["command"], step.get("argument")))) for step in script["steps"]],
                         d.DOCUMENT_ROWS_STEPS)
        self.assertEqual({row for row, _argument, _label in d.ROWS}, {step["command"] for step in script["steps"] if "command" in step})
        self.assertNotIn(d.DOCUMENT_ROWS, d.IN_SAMPLE_MODE)                                       # it runs live
        self.assertNotIn(d.DOCUMENT_ROWS, d.ON_FIXTURE)
        self.assertIs(d.EXPECT[d.DOCUMENT_ROWS], d.expect_document_rows)

        def dump(i, do):
            line = good_dump(do)
            line["sample"] = False
            _do, said, is_open = d.DOCUMENT_ROWS_SAID[i - 1] if i else ("start", None, False)
            tabs = [{"id": "session", "diskChanged": False, "lamp": None}]
            if is_open:
                tabs.append({"id": d.MADE_LOG, "diskChanged": False, "lamp": "Clean" if i >= 7 else "NotCompiled"})
            line["documents"] = {"row": True, "active": tabs[-1]["id"], "list": False, "list_rows": [], "problems": [], "tabs": tabs}
            if said:
                line["lines"].append(["frame", said])
            return line
        dumps = [dump(i, do) for i, do in enumerate(d.DOCUMENT_ROWS_STEPS)]
        self.assertEqual(len(dumps), 10)
        self.assertEqual(d.expect_document_rows(dumps, {}, None), [])
        dumps[6]["documents"]["tabs"][1]["lamp"] = "Clean"                                        # the compile ended at once
        self.assertEqual(d.expect_document_rows(dumps, {}, None), [])
        for break_it, word in ((lambda x: x[4]["lines"].pop(), "step 4: after 'command file.document.save' the frame does not say"),
                               (lambda x: x[7]["lines"].__setitem__(-1, ["frame", "compiled with problems"]), "step 7"),
                               (lambda x: x[7]["documents"]["tabs"][1].update(lamp="NotCompiled"), "step 7: after 'wait 1000 ms' the documents are"),
                               (lambda x: x[2]["documents"]["tabs"].pop(), "step 2: after 'command file.document.new log' the documents are"),
                               (lambda x: x[9]["documents"]["tabs"].append({"id": "untitled-1", "lamp": "Clean"}), "step 9"),
                               (lambda x: x[0].update(sample=True), "in sample mode"),
                               (lambda x: x[7]["errors"].update(failures=1), "error lamp"),
                               (lambda x: x.pop(), "steps written")):
            broken = json.loads(json.dumps(dumps))
            break_it(broken)
            self.assertTrue(any(word in p for p in d.expect_document_rows(broken, {}, None)), word)

    def test_console_checks_carry_d9(self):
        name = "D03D9CompileIsCtrlBAndEveryDocumentRowHasAHandler"
        self.assertIn(f"(nameof({name}), {name})", text(LAB / "tests" / "D03DTests.cs"))


class D10ImportGate(unittest.TestCase):
    """D10 (ADR-D03.40, .41; ADR-D01.82; T4-Q4 (1); D03-E-17): the import of a checked log on sample data, confirmed
    on a bar across the log's pane. The behaviour is the console test's (D03D10*), the d03-ui lane's and the window
    script's; these pin the gates, the bar, the shell's wiring and the expectation."""

    def test_the_gates_are_the_models(self):
        gate = text(LAB / "app" / "Chrome" / "Model" / "LogImport.cs")
        self.assertIn('public const string Row = "file.log.import", ConfirmWord = "confirm", CancelWord = "cancel";', gate)
        # The file check gate: a log, a passed check of the bytes it has now, and no change on disk since.
        self.assertIn("if (shown.Kind != DocumentKind.Log) return NeedsLog;", gate)
        self.assertIn('if (shown.Facts == null) return "the file check did not pass: " + (shown.Reason ?? "no verified state");', gate)
        self.assertIn("if (shown.DiskText != null) return OnDisk;", gate)
        # The confirm gate: only the bar's press confirms, of the log asked about at the bytes it was asked at.
        self.assertIn('public static bool IsBarPress(UserEvent? asked) => asked is { Kind: "click", Input: BarInput };', gate)
        self.assertIn("if (!IsBarPress(asked) || !AskingOf(shown) || shown.Facts is not { } facts) return null;", gate)
        # A user event is made where the press arrives: by the shell, and never in the model.
        self.assertNotIn("UserEvent.Click(", gate)
        self.assertNotIn("UserEvent.Key(", gate)
        self.assertIn("public bool AskingOf(Document shown) => Asking == shown.Id && digest == shown.Digest;", gate)
        self.assertIn("public void Shown(Document shown) { if (Asking != null && !AskingOf(shown)) Close(); }", gate)
        # What an import takes of a log: its facts, and on sample data the saved state alone.
        self.assertIn("public static bool Sample(SolvingDemo demo, LogFacts facts) => demo.Show(facts.Saved.Id);", gate)
        self.assertIn("public sealed record LogFacts(int Moves, string Time, string ModelIdentity, SolvingState Saved);",
                      text(LAB / "app" / "Chrome" / "Model" / "Documents.cs"))
        self.assertEqual(gate.count("FrameModel"), 0)                                            # it holds no layout
        d = sidecar()
        self.assertIn(f'public const string Question = "{d.IMPORT_QUESTION}";', gate)
        for said in (d.IMPORT_SAID[4],):
            self.assertIn(f'public const string SolversOwn = "{said}";', gate)

    def test_the_bar_is_the_bodys_first_row_in_the_branch_gates_form(self):
        bar = text(LAB / "app" / "Chrome" / "Ui" / "ImportGateBar.cs")
        self.assertIn("public sealed partial class ImportGateBar : BarRow", bar)
        self.assertIn('public const string BarName = "ImportGate", ConfirmName = "ImportConfirm", CancelName = "ImportCancel";', bar)
        self.assertIn('Label ask = ChromeWidgets.Text(LogImport.Question, "AccentLabel");', bar)
        self.assertIn('Button yes = ChromeWidgets.Tool("Confirm", LogImport.ConfirmTip); yes.Name = ConfirmName;', bar)
        self.assertIn('Button no = ChromeWidgets.Tool("Cancel", LogImport.CancelTip); no.Name = CancelName;', bar)
        self.assertIn("Name = BarName; Visible = false;", bar)
        self.assertNotIn("Modulate", bar)
        tabs = text(LAB / "app" / "Chrome" / "Ui" / "DocumentTabs.cs")
        self.assertIn("private readonly ImportGateBar gate = new();", tabs)
        self.assertIn("gate.Answered += word => Safe.Raise(ImportAnswered, word);", tabs)
        body = tabs[tabs.index("public DocumentBody()"):]
        self.assertLess(body.index("AddChild(gate);"), body.index("AddChild(details);"))
        self.assertLess(body.index("AddChild(details);"), body.index("AddChild(text);"))
        # The branch switch's gate, whose form the bar takes: the question in the accent, then Confirm and Cancel.
        history = text(LAB / "app" / "Chrome" / "Ui" / "SessionPanels.cs")
        self.assertIn('Label ask = ChromeWidgets.Text("Switch lines?", "AccentLabel");', history)
        self.assertIn('Button no = SessionWidgets.FaceTool("session.branch.select", "Keep the current line", t, () => Send("session.branch.select", "cancel"), "cancel"); no.Name = "BranchCancel";', history)
        # No overlay and no dimming: the body is a column of the bar, the details and the text.
        self.assertNotIn("Modulate", body[:body.index("public void Show(")])
        self.assertIn("LOOKLAB_D03_IMPORT_BAR asked=1 answers=", text(LAB / "app" / "Live" / "D03UiD.cs"))

    def test_the_shell_runs_the_row_on_sample_data_and_waits_outside_it(self):
        documents = text(PROJECT / "D02" / "ShellDocuments.cs")
        self.assertIn('private const string ImportWaiting = "the import of a log into the session is not in this build yet";', documents)
        self.assertIn("!sampleOn ? ImportWaiting : documents is { } set && imports is { } gate ? gate.Reason(set.Active, argument) : LogImport.NeedsLog;", documents)
        self.assertIn("if (gate.Confirm(shown, asked) is not { } facts) { frame.Say(LogImport.SolversOwn, true); break; }", documents)
        self.assertIn("if (sampleDemo is { } demo) LogImport.Sample(demo, facts);", documents)
        self.assertIn("body.ImportAnswered += word => Run?.Invoke(LogImport.Row, word, UserEvent.Click(LogImport.BarInput));", documents)
        self.assertIn("imports?.Shown(document);", documents)
        # The import's handler reaches neither the frame's model nor its tokens: the layout and the preferences stay.
        handler = documents[documents.index("internal static void Import("):documents.index("private static void ShowImport()")]
        for word in ("frame.Model", "ApplyTokens", "SetWorkspace", "Labels", "Views"):
            self.assertNotIn(word, handler, word)
        rows = text(PROJECT / "D03" / "RowsD.cs")
        self.assertIn("command == LogImport.Row ? ShellDocuments.ImportReason(argument)", rows)
        self.assertIn("if (command == LogImport.Row) ShellDocuments.Import(argument, asked);", rows)
        self.assertIn("ShellDocuments.Run = (row, argument, asked) => ExecuteAt(row, argument, null, asked);", text(PROJECT / "ShellChrome.cs"))
        table = json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))
        row = next(r for r in table["commands"] if r["id"] == "file.log.import")
        self.assertEqual((row["label"], row["kind"], row["gates"]), ("Import a checked log", "commit", ["file_check", "confirm"]))

    def test_the_imports_script_and_its_expectation(self):
        d = sidecar()
        script = json.loads(text(SHELL / "d02_scripts" / "d03-d-import.json"))
        self.assertEqual(script["name"], d.IMPORT)
        self.assertEqual([step["click_text"] for step in script["steps"] if "click_text" in step], ["Cancel", "Confirm"])
        self.assertEqual(len(script["steps"]) + 1, len(d.IMPORT_STEPS))
        self.assertIn(d.IMPORT, d.IN_SAMPLE_MODE)
        self.assertIs(d.EXPECT[d.IMPORT], d.expect_import)

        def dump(i, do):
            line = good_dump(do)
            asked = i in d.IMPORT_ASKED
            line["documents"] = {"row": True, "active": d.IMPORTED, "list": False, "list_rows": [], "problems": [],
                                 "tabs": [{"id": name, "diskChanged": False, "lamp": None} for name in d.SAMPLE_DOCUMENTS],
                                 "import": d.IMPORTED if asked else None, "import_bar": asked,
                                 "imported": d.IMPORTED if i >= d.IMPORT_DONE else None}
            if asked:
                line["lines"].append(["view:document", d.IMPORT_QUESTION])
            if i in d.IMPORT_SAID:
                line["lines"].append(["frame", d.IMPORT_SAID[i]])
            return line
        dumps = [dump(i, do) for i, do in enumerate(d.IMPORT_STEPS)]
        self.assertEqual(d.expect_import(dumps, {}, None), [])
        for break_it, word in ((lambda x: x[4]["documents"].update(imported=d.IMPORTED), "step 4: the log imported"),
                               (lambda x: x[4]["documents"].update({"import": None, "import_bar": False}), "step 4: the import asks"),
                               (lambda x: x[5]["documents"].update({"import": d.IMPORTED, "import_bar": True}), "step 5: the import asks"),
                               (lambda x: x[7]["documents"].update({"import": d.IMPORTED, "import_bar": True}), "step 7: the import asks"),
                               (lambda x: x[9]["documents"].update(import_bar=False), "step 9: the import asks"),
                               (lambda x: x[9]["lines"].pop(), "step 9: the bar's question is not on screen"),
                               (lambda x: x[10]["documents"].update(imported=None), "step 10: the log imported"),
                               (lambda x: x[10]["lines"].pop(), "step 10: the frame does not say"),
                               (lambda x: x[10]["d03"]["d"].update(workspace="script"), "changed the layout"),
                               (lambda x: x[12]["lines"].pop(), "step 12: the frame does not say"),
                               (lambda x: x[12]["documents"].update({"import": "bad-hash.sample-log", "import_bar": True}), "step 12: the import asks"),
                               (lambda x: x[0].update(sample=False), "outside sample mode"),
                               (lambda x: x.pop(), "steps written")):
            broken = json.loads(json.dumps(dumps))
            break_it(broken)
            self.assertTrue(any(word in p for p in d.expect_import(broken, {}, None)), word)

    def test_console_checks_carry_d10(self):
        name = "D03D10AnImportIsConfirmedOnTheBarAndTakesOnlyTheLogsFacts"
        self.assertIn(f"(nameof({name}), {name})", text(LAB / "tests" / "D03DTests.cs"))


class D11LogLayout(unittest.TestCase):
    """D11 (ADR-D03.41; T4-Q8 (1); CR-D03-9): "Use this log's layout", on sample data. The behaviour is the console
    test's (D03D11*) and the window script's; these pin the gate, the one validator, the draft row, the shell's
    wiring and the expectation."""

    def test_the_gate_is_model_match_and_the_validator_is_the_frames(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "LogLayout.cs")
        self.assertIn('public const string Row = "file.log.layout", Gate = "model_match", Field = "layout";', model)
        self.assertIn('if (!shown.Passes(Gate)) return NotMatched + (shown.Reason ?? "it is not checked");', model)
        # The gate is model_match alone: the model asks for no verified state and no other gate.
        for word in ("Verified", "Facts", "final_hash"):
            self.assertNotIn(word, model.replace("final hash", ""), word)
        self.assertIn("public bool Passes(string gate) => Kind == DocumentKind.Log && CurrentCompile is { } result && result.Gates.Any(g => g.Name == gate && g.Passed);",
                      text(LAB / "app" / "Chrome" / "Model" / "Documents.cs"))
        # One validator: the frame's own, on a copy of the frame; the value is applied whole, and the log's pane stays.
        self.assertIn("FrameModel probe = LayoutPreviews.CopyOf(model);", model)
        self.assertIn("if (!Apply(probe, value, pane)) return probe.Refusal;", model)
        self.assertIn("if (!model.Apply(value)) return false;", model)
        self.assertIn("if (pane != null && !model.IsOpen(pane)) model.Drop(pane, FrameModel.Pair, DropZone.Right);", model)
        previews = text(LAB / "app" / "Chrome" / "Model" / "LayoutPreviews.cs")
        self.assertIn("private FrameModel Copy() => CopyOf(model);", previews)
        self.assertIn("public static FrameModel CopyOf(FrameModel model)", previews)
        # The log's view and preferences are never read: the model knows the log's "layout" field and the frame model.
        code = "\n".join(line for line in model.splitlines() if not line.lstrip().startswith("//"))
        for word in ("Tokens", "Density", "Labels", "ViewFields", "Camera", "SolvingDemo", "MoveHistory", '"view"', '"preferences"'):
            self.assertNotIn(word, code, word)
        d = sidecar()
        for said in (d.LOG_LAYOUT_SAID[3], d.LOG_LAYOUT_SAID[5], d.LOG_LAYOUT_SAID[7]):
            reason = said.split(": ", 1)[1]
            self.assertTrue(any(f'"{part}"' in model for part in (reason, reason.split(": ")[0] + ": ")), said)
        self.assertIn('public static string StepName(Document log) => "Layout of " + log.Name;', model)
        self.assertIn('"Using the layout of " + log.Name + "; the view and the preferences are as they were"', model)

    def test_the_sample_logs_that_carry_a_layout(self):
        documents = text(LAB / "app" / "Chrome" / "Model" / "Documents.cs")
        self.assertIn('public const string LayoutLogPath = "with-layout" + LogExtension;', documents)
        self.assertIn('public const string OtherModelLogPath = "other-model" + LogExtension;', documents)
        self.assertIn("Put(LayoutLogPath, LogText(modelIdentity, states[0], moves, \"00:12:34\", layout));", documents)
        self.assertIn("Put(OtherModelLogPath, LogText(OtherModel, states[0], moves, \"00:12:34\", layout));", documents)
        # A store that is given no layout is the store it always was, and no sample log open at the exit changed.
        self.assertIn("string? layout = null)\n    {\n        var store = new MemoryDocumentStore();", documents)
        self.assertIn("if (layout != null)\n        {\n            Put(LayoutLogPath", documents)
        self.assertIn('new[] { MidLogPath, EndgameLogPath, BadLogPath, "census.6cs", "sweep.6cs" };', documents)
        self.assertIn("store = SampleDocuments.Store(SampleModel, states, scripts, LogLayout.Sample(frame.Workspaces));",
                      text(PROJECT / "D02" / "ShellDocuments.cs"))

    def test_the_draft_row(self):
        rows = json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"]
        row = next(r for r in rows if r["id"] == "file.log.layout")
        self.assertEqual((row["label"], row["kind"], row["contexts"], row["request"]), ("Use this log's layout", "workspace", ["any"], "CR-D03-9"))
        self.assertIn("model_match", row["note"])
        table = json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))
        self.assertNotIn("file.log.layout", [r["id"] for r in table["commands"]])
        # No key: the row has none in the D03 overlay or the defaults.
        for keys in ("keymap.json", "keymap-d03.json"):
            self.assertNotIn("file.log.layout", text(LAB / "data" / "design" / keys))

    def test_the_shell_runs_the_row_as_one_layout_step_and_waits_outside_sample_mode(self):
        documents = text(PROJECT / "D02" / "ShellDocuments.cs")
        self.assertIn('private const string LayoutWaiting = "a log\'s stored layout is not in this build yet";', documents)
        self.assertIn("!sampleOn ? LayoutWaiting", documents)
        self.assertIn("LogLayout.Reason(set.Active, frame.Model, PaneOf(set.Active), argument)", documents)
        handler = documents[documents.index("internal static void UseLayout()"):documents.index("private static void ShowActive(")]
        self.assertIn("void Apply() => applied = LogLayout.Apply(frame.Model, value, PaneOf(shown));", handler)
        self.assertIn("if (D03.RowsC.LayoutStep is { } step) step(LogLayout.StepName(shown), Apply); else Apply();", handler)
        # The handler reaches the frame's model and nothing else of the frame or the session.
        for word in ("ApplyTokens", "SetWorkspace", "Labels", "Views", "sampleDemo", "imports", "imported"):
            self.assertNotIn(word, handler, word)
        rows = text(PROJECT / "D03" / "RowsD.cs")
        self.assertIn(": command == LogLayout.Row ? ShellDocuments.LayoutReason(argument)\n", rows)
        self.assertIn("else if (command == LogLayout.Row) ShellDocuments.UseLayout();", rows)

    def test_the_log_layouts_script_and_its_expectation(self):
        d = sidecar()
        script = json.loads(text(SHELL / "d02_scripts" / "d03-d-log-layout.json"))
        self.assertEqual(script["name"], d.LOG_LAYOUT)
        self.assertEqual(len(script["steps"]) + 1, len(d.LOG_LAYOUT_STEPS))
        self.assertEqual(len(d.LOG_LAYOUT_PAIRS), len(d.LOG_LAYOUT_STEPS))
        self.assertIn(d.LOG_LAYOUT, d.IN_SAMPLE_MODE)
        self.assertIs(d.EXPECT[d.LOG_LAYOUT], d.expect_log_layout)

        def dump(i, do):
            line = good_dump(do)
            done = d.LOG_LAYOUT_DONE
            shown = max(step for step in d.LOG_LAYOUT_SHOWN if step <= max(i, 1))
            line["documents"] = {"row": True, "active": d.LOG_LAYOUT_SHOWN[shown], "import": None, "import_bar": False, "imported": None}
            steps = 4 + (1 if i >= done else 0)
            name = d.LOG_LAYOUT_STEP if i in (done, done + 1) else "Arrange panes"
            line["d03"]["c_views"] = {"pair": d.LOG_LAYOUT_PAIRS[i], "centre": d.LOG_LAYOUT_CENTRE if i >= 6 else "pair",
                                      "layout_steps": [steps, name]}
            if i in d.LOG_LAYOUT_SAID:
                line["lines"].append(["frame", d.LOG_LAYOUT_SAID[i]])
            return line
        dumps = [dump(i, do) for i, do in enumerate(d.LOG_LAYOUT_STEPS)]
        self.assertEqual(d.expect_log_layout(dumps, {}, None), [])
        views = lambda x, i: x[i]["d03"]["c_views"]
        for break_it, word in ((lambda x: views(x, 3).update(pair="stacked"), "step 3: the pair"),
                               (lambda x: x[3]["lines"].pop(), "step 3: the frame does not say"),
                               (lambda x: x[5]["lines"].pop(), "step 5: the frame does not say"),
                               (lambda x: views(x, 5).update(layout_steps=[4, d.LOG_LAYOUT_STEP]), "before the row ran"),
                               (lambda x: x[7]["lines"].pop(), "step 7: the frame does not say"),
                               (lambda x: views(x, 9).update(pair="side"), "step 9: the pair"),
                               (lambda x: views(x, 9).update(centre="pair"), "step 9: the centre"),
                               (lambda x: views(x, 9).update(layout_steps=[6, d.LOG_LAYOUT_STEP]), "step 9: the layout is not one step"),
                               (lambda x: views(x, 9).update(layout_steps=[5, "Arrange panes"]), "step 9: the layout is not one step"),
                               (lambda x: x[9]["documents"].update(active="session"), "step 9: the document shown"),
                               (lambda x: x[9]["documents"].update(imported=d.LAYOUT_LOG), "step 9: an import"),
                               (lambda x: x[9]["d03"]["d"].update(workspace="script"), "changed the layout in use"),
                               (lambda x: views(x, 10).update(layout_steps=[6, d.LOG_LAYOUT_STEP]), "step 10: the refused row"),
                               (lambda x: x[10]["lines"].pop(), "step 10: the frame does not say"),
                               (lambda x: views(x, 11).update(layout_steps=[5, d.LOG_LAYOUT_STEP]), "step 11: layout.undo"),
                               (lambda x: views(x, 11).update(pair="stacked"), "step 11: the pair"),
                               (lambda x: x[4]["errors"].update(count=1), "step 4: error lamp"),
                               (lambda x: x[0].update(sample=False), "outside sample mode"),
                               (lambda x: x.pop(), "steps written")):
            broken = json.loads(json.dumps(dumps))
            break_it(broken)
            self.assertTrue(any(word in p for p in d.expect_log_layout(broken, {}, None)), word)

    def test_console_checks_carry_d11(self):
        name = "D03D11ALogsLayoutIsUsedOnAModelMatchAsOneLayoutStep"
        self.assertIn(f"(nameof({name}), {name})", text(LAB / "tests" / "D03DTests.cs"))
        self.assertIn('"file.layout.export", "file.layout.check", "file.log.layout", ', text(LAB / "tests" / "D03ATests.cs"))


class D12LogCompare(unittest.TestCase):
    """D12 (ADR-D03.42; ADR-D01.83; T4-Q5 (1); D03-E-21; CR-D03-19): comparing two logs, on sample data. The
    behaviour is the console test's (D03D12*), the Look Lab check's and the window script's; these pin the two
    levels and their words, who is compared, the host's drag, the draft row, the shell's wiring and the expectation."""

    def test_the_result_names_its_levels_and_reads_equal_or_differ(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "LogCompare.cs")
        self.assertIn('public const string Row = "file.log.compare";', model)
        self.assertIn('public const string Equal = "equal", Differ = "different", NotKnown = "not known";', model)
        self.assertIn('public const string StateLevel = "Saved state", HistoryLevel = "History";', model)
        # Unknown is never equal, and it is no difference either.
        self.assertIn("public string StateWord => StatesEqual ? LogCompare.Equal : StatesDiffer ? LogCompare.Differ : LogCompare.NotKnown;", model)
        self.assertIn("if (!shown.Residuals[orbit.Id].Known || !other.Residuals[orbit.Id].Known)", model)
        self.assertIn('if (Unknown) return OrbitAtlas.Name(Orbit) + ": unknown, not compared";', model)
        # The last entry the logs share, and each orbit's slots in slot-id order.
        self.assertIn("public string? LastShared => Shared > 0 ? ShownEntries[Shared - 1] : null;", model)
        self.assertIn('"the last shared entry is " + Shared.ToString(CultureInfo.InvariantCulture) + ", " + entry', model)
        self.assertIn(".OrderBy(slot => slot).ToArray();", model)
        self.assertIn("foreach (OrbitFacts orbit in shown.Atlas.Orbits)", model)
        d = sidecar()
        for said in (d.LOG_COMPARE_SAID[3], d.LOG_COMPARE_SAID[5], d.LOG_COMPARE_SAID[7]):
            self.assertIn('"' + said.split(": ", 1)[1] + '"', model, said)
        self.assertIn('"' + d.LOG_COMPARE_SAID[12] + '"', model)
        self.assertIn('=> "Compare " + shown.Name + " with " + other.Name;', model)

    def test_a_comparison_is_of_two_checked_logs_and_changes_nothing(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "LogCompare.cs")
        self.assertIn('if (log.Facts == null) return NotChecked + log.Name + " is not checked" + (log.Reason is { } why ? ": " + why : "");', model)
        self.assertIn("shown.Facts is { } a && other.Facts is { } b", model)
        self.assertIn("if (other.Id == shown.Id) return Itself;", model)
        # It reads two logs: no user event, no command, no demo, no move history and no write of a document.
        code = "\n".join(line for line in model.splitlines() if not line.lstrip().startswith("//"))
        for word in ("UserEvent", "SolvingDemo", "MoveHistory", "Execute(", ".Edit(", ".Write(", "Target =", "BufferA", "Rank", "Suggest"):
            self.assertNotIn(word, code, word)
        # An import still takes only the log's facts: the comparison reads the log's entries from its own bytes.
        self.assertIn("public sealed record LogFacts(int Moves, string Time, string ModelIdentity, SolvingState Saved);",
                      text(LAB / "app" / "Chrome" / "Model" / "Documents.cs"))
        self.assertIn('json.RootElement.TryGetProperty("moves", out JsonElement moves)', model)

    def test_the_endgame_sample_log_goes_on_from_the_mid_logs_history(self):
        documents = text(LAB / "app" / "Chrome" / "Model" / "Documents.cs")
        self.assertIn('Put(MidLogPath, LogText(modelIdentity, states[0], moves, "00:12:34"));', documents)
        self.assertIn('Put(EndgameLogPath, LogText(modelIdentity, states[1], moves.Append("C03 R03").ToArray(), "01:23:45"));', documents)
        # The import's expectation counts the endgame log's three entries.
        self.assertIn(f"Imported {sidecar().IMPORTED}: 3 moves", sidecar().IMPORT_SAID[sidecar().IMPORT_DONE])

    def test_a_hosts_tab_drags_over_the_panes_zones(self):
        layer = text(LAB / "app" / "Chrome" / "Ui" / "PaneDrag.cs")
        self.assertIn("public sealed record PaneDragRules(string Title, Func<string, DropZone, string?> Reason, Func<string, DropZone, bool> Drop);", layer)
        self.assertIn("public void Follow(Control handle, string pane, Func<PaneDragRules?>? rules = null)", layer)
        self.assertIn("if (rules != null && with == null) return;", layer)
        self.assertIn("PaneDragRules? with = own;\n        own = null;", layer)
        # The document row tells its host of each tab; none by default, so Look Lab's own tabs are as they were.
        tabs = text(LAB / "app" / "Chrome" / "Ui" / "DocumentTabs.cs")
        self.assertIn("public Action<Button, Document>? TabMade { get; set; }", tabs)
        self.assertIn("TabMade?.Invoke(tab, document);", tabs)
        for host in (LAB / "app" / "Live").glob("*.cs"):
            self.assertNotIn("TabMade", text(host), host.name)
        documents = text(PROJECT / "D02" / "ShellDocuments.cs")
        self.assertIn("if (document.Kind == DocumentKind.Log && frame.PaneDrags) frame.PaneDrag.Follow(tab, PaneOf(document)!, () => TabDrag(frame, set, document));", documents)
        self.assertIn("string? Reason(string target, DropZone zone) => LogCompare.DropReason(set.Active, dragged, target == PaneOf(set.Active), zone);", documents)
        # The release runs the row, with the edge and the log, as the pointer's own action.
        self.assertIn('Run?.Invoke(LogCompare.Row, LogCompare.EdgeWord(zone) + ":" + dragged.Name, UserEvent.Click(TabDragInput));', documents)

    def test_the_block_is_a_row_of_the_compared_pane(self):
        box = text(LAB / "app" / "Chrome" / "Ui" / "LogCompareBox.cs")
        self.assertIn("public sealed partial class LogCompareBox : VBoxContainer", box)
        self.assertIn('public const string BoxName = "LogCompare", TitleName = "CompareTitle", LevelName = "CompareLevel", OrbitName = "CompareOrbit", CloseName = "CompareClose";', box)
        self.assertIn("close.Pressed += () => Safe.Raise(Closed);", box)
        for word in ("Popup", "Overlay", "Modulate", "Tween", "Colors."):
            self.assertNotIn(word, box, word)
        tabs = text(LAB / "app" / "Chrome" / "Ui" / "DocumentTabs.cs")
        # A pane that is not compared holds no block, so a script's click finds the one Close.
        self.assertIn("private LogCompareBox? compare;", tabs)
        self.assertIn("AddChild(compare); MoveChild(compare, gate.GetIndex() + 1);", tabs)
        self.assertIn("if (compare != null) { compare.Visible = false; compare.QueueFree(); compare = null; }", tabs)
        script = json.loads(text(SHELL / "d02_scripts" / "d03-d-log-compare.json"))
        self.assertIn({"click_control": "CompareClose"}, script["steps"])

    def test_the_draft_row(self):
        rows = json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"]
        row = next(r for r in rows if r["id"] == "file.log.compare")
        self.assertEqual((row["label"], row["kind"], row["contexts"], row["request"]), ("Compare with log", "workspace", ["any"], "CR-D03-19"))
        table = json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))
        self.assertNotIn("file.log.compare", [r["id"] for r in table["commands"]])
        for keys in ("keymap.json", "keymap-d03.json"):
            self.assertNotIn("file.log.compare", text(LAB / "data" / "design" / keys))
        self.assertIn("| CR-D03-19 | `file.log.compare`", text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md"))

    def test_the_shell_lays_the_two_logs_side_by_side_as_one_layout_step(self):
        documents = text(PROJECT / "D02" / "ShellDocuments.cs")
        self.assertIn('private const string CompareWaiting = "the replay of two logs is not in this build yet";', documents)
        self.assertIn("if (!sampleOn) return CompareWaiting;", documents)
        handler = documents[documents.index("internal static void Compare(string? argument)"):documents.index("private static void ShowCompare()")]
        self.assertIn("if (Other(set, name) is not { } other || LogCompare.Compare(shown, other) is not { } result) return;", handler)
        self.assertIn("dropped = LogCompare.Lay(frame.Model, pane, beside, zone);", handler)
        # The row is refused where the same drop would change nothing, by the same lay on a copy of the frame.
        self.assertIn("LogCompare.Lay(probe, PaneOf(other)!, PaneOf(set.Active)!, zone);", documents)
        self.assertIn("return probe.Plain() == frame.Model.Plain() ? LogCompare.Already : null;", documents)
        model = text(LAB / "app" / "Chrome" / "Model" / "LogCompare.cs")
        self.assertIn("return SplitOf(model.Centre, pane) is not { } split || model.Resize(split, .5);", model)
        self.assertIn("if (D03.RowsC.LayoutStep is { } step) step(LogCompare.StepName(shown, other), Apply); else Apply();", handler)
        self.assertIn("frame.Say(result.Said);", handler)
        # The handler reaches the frame's model and the two documents, and nothing of the session.
        for word in ("sampleDemo", "imports", "imported", "ApplyTokens", "SetWorkspace", ".Edit(", "set.Execute("):
            self.assertNotIn(word, handler, word)
        # Another document, or other bytes of either log, ends the comparison; so do Close and the row with no argument.
        self.assertIn("if (compared != null && (pane != shownPane || !StillCompared(set))) EndCompare(frame);", documents)
        self.assertIn("body.CompareClosed += () => Run?.Invoke(LogCompare.Row, null, UserEvent.Click(CompareBoxInput));", documents)
        self.assertIn("if (D03.RowsC.LayoutStep is { } step) step(LogCompare.EndStep, Close); else Close();", documents)
        rows = text(PROJECT / "D03" / "RowsD.cs")
        self.assertIn(": command == LogCompare.Row ? ShellDocuments.CompareReason(argument) : null;", rows)
        self.assertIn("else if (command == LogCompare.Row) ShellDocuments.Compare(argument);", rows)
        # The dump: the log compared, whether its block shows, and the result's lines.
        for field in ('json.WriteString("compared", comparing && compared is { } other ? DocumentSet.ScreenId(other) : null);',
                      'json.WriteBoolean("compare_box",', 'json.WriteStartArray("compare");'):
            self.assertIn(field, documents)

    def test_the_log_compares_script_and_its_expectation(self):
        d = sidecar()
        script = json.loads(text(SHELL / "d02_scripts" / "d03-d-log-compare.json"))
        self.assertEqual(script["name"], d.LOG_COMPARE)
        self.assertEqual(len(script["steps"]) + 1, len(d.LOG_COMPARE_STEPS))
        self.assertIn(d.LOG_COMPARE, d.IN_SAMPLE_MODE)
        self.assertIs(d.EXPECT[d.LOG_COMPARE], d.expect_log_compare)
        mid, end, same = d.COMPARE_MID, d.COMPARE_END, d.COMPARE_SAME
        differ = [f"{mid} and {end}", "Saved state: different in 2 orbits, 9 slots; 1 orbit unknown",
                  "History: different; the last shared entry is 2, C02 R02", f"{mid}: 2 entries; {end}: 3 entries",
                  "O03: 8 slots: 1, 2, 3, 4, 5, 6 and 2 more", "O07: 1 slot: 5", "O20: unknown, not compared"]
        equal = [f"{same} and {mid}", "Saved state: not known; 1 orbit unknown", "History: equal, 2 entries", "O20: unknown, not compared"]
        # The layout history as the tracker keeps it: its length, and the name at its cursor.
        history = {0: [3, "Opened"], 1: [3, "Opened"], 2: [4, "Arrange panes"], 3: [4, "Arrange panes"], 4: [4, "Arrange panes"],
                   5: [4, "Arrange panes"], 6: [5, d.LOG_COMPARE_STEP], 7: [5, d.LOG_COMPARE_STEP], 8: [6, d.LOG_COMPARE_STEP],
                   9: [6, d.LOG_COMPARE_STEP], 10: [6, "Arrange panes"], 11: [5, d.LOG_COMPARE_STEP], 12: [6, "Close the comparison"],
                   13: [7, d.LOG_COMPARE_STEP], 14: [9, "Arrange panes"], 15: [10, "Arrange panes"],
                   16: [11, f"Compare {same} with {mid}"], 17: [12, "Close the comparison"], 18: [12, "Close the comparison"]}

        def dump(i, do):
            line = good_dump(do)
            wanted = d.LOG_COMPARE_WITH.get(i)
            lines = differ if wanted == end else equal if wanted == mid else []
            line["documents"] = {"row": True, "active": mid, "import": None, "import_bar": False, "imported": None,
                                 "compared": wanted, "compare_box": wanted is not None, "compare": list(lines)}
            line["d03"]["c_views"] = {"pair": "side", "centre": d.LOG_COMPARE_CENTRE.get(i, "pair"), "layout_steps": history[i]}
            line["lines"] += [["pane", text_] for text_ in lines]
            if i in d.LOG_COMPARE_SAID:
                line["lines"].append(["frame", d.LOG_COMPARE_SAID[i]])
            return line
        dumps = [dump(i, do) for i, do in enumerate(d.LOG_COMPARE_STEPS)]
        self.assertEqual(d.expect_log_compare(dumps, {}, None), [])
        docs = lambda x, i: x[i]["documents"]
        views = lambda x, i: x[i]["d03"]["c_views"]

        def swap_orbits(x):
            lines = docs(x, 6)["compare"]
            lines[4], lines[5] = lines[5], lines[4]
        for break_it, word in ((lambda x: x[3]["lines"].pop(), "step 3: the frame does not say"),
                               (lambda x: x[4]["lines"].pop(), "step 4: the frame does not say"),
                               (lambda x: x[5]["lines"].pop(), "step 5: the frame does not say"),
                               (lambda x: views(x, 5).update(layout_steps=[5, "Arrange panes"]), "step 5: a refused row"),
                               (lambda x: docs(x, 5).update(compared=end), "step 5: the log compared"),
                               (lambda x: docs(x, 6).update(compared=None), "step 6: the log compared"),
                               (lambda x: docs(x, 6).update(compare_box=False), "step 6: the log compared"),
                               (lambda x: docs(x, 6).update(compare=[]), "step 6: the log compared"),
                               (lambda x: docs(x, 6)["compare"].__setitem__(1, "Saved state: equal"), "step 6: the comparison reads"),
                               (lambda x: docs(x, 6)["compare"].__setitem__(1, "Saved state: different in 3 orbits, 9 slots; 1 orbit unknown"), "step 6: the saved-state line counts"),
                               (lambda x: docs(x, 6)["compare"].__setitem__(2, "History: equal, 2 entries"), "step 6: the comparison reads"),
                               (lambda x: docs(x, 6)["compare"].__setitem__(5, "O07: one slot"), "step 6: an orbit's line"),
                               (swap_orbits, "step 6: the orbits' lines are not in orbit-id order"),
                               (lambda x: x[6].update(lines=[l for l in x[6]["lines"] if l[0] != "pane"]), "step 6: the block's levels are not on screen"),
                               (lambda x: views(x, 6).update(centre=f"[pair | document:{mid}]"), "step 6: the centre"),
                               (lambda x: views(x, 6).update(layout_steps=[5, "Arrange panes"]), "step 6: it is not one layout step"),
                               (lambda x: views(x, 6).update(layout_steps=[6, d.LOG_COMPARE_STEP]), "step 6: it is not one layout step"),
                               (lambda x: x[6]["lines"].pop(), "step 6: the frame does not say"),
                               (lambda x: views(x, 7).update(layout_steps=[6, d.LOG_COMPARE_STEP]), "step 7: a refused row"),
                               (lambda x: views(x, 8).update(centre=d.LOG_COMPARE_CENTRE[6]), "step 8: the centre"),
                               (lambda x: docs(x, 10).update(compared=end), "step 10: the log compared"),
                               (lambda x: views(x, 11).update(layout_steps=[7, d.LOG_COMPARE_STEP]), "step 11: it is not one layout step"),
                               (lambda x: docs(x, 12).update(compared=end, compare_box=True, compare=list(differ)), "step 12: the log compared"),
                               (lambda x: x[12]["lines"].pop(), "step 12: the frame does not say"),
                               (lambda x: docs(x, 14).update(compared=end, compare_box=True, compare=list(differ)), "step 14: the log compared"),
                               (lambda x: docs(x, 16)["compare"].__setitem__(1, "Saved state: equal"), "step 16: two logs of one saved state"),
                               (lambda x: docs(x, 16).update(imported=mid), "step 16: an import"),
                               (lambda x: docs(x, 17).update(compared=mid, compare_box=True, compare=list(equal)), "step 17: the log compared"),
                               (lambda x: x[9]["errors"].update(count=1), "step 9: error lamp"),
                               (lambda x: x[0].update(sample=False), "outside sample mode"),
                               (lambda x: x.pop(), "steps written")):
            broken = json.loads(json.dumps(dumps))
            break_it(broken)
            self.assertTrue(any(word in p for p in d.expect_log_compare(broken, {}, None)), word)
        # The capture of 8 December 2026: the sample task's end took the frame's one notice line after step 16 said
        # its own, and the step failed on a line that was said. Where the task's end stands, one step is passed over.
        end_of_task = ["frame", d.SAMPLE_TASK_END]

        def task_ends_at(*steps):
            run = json.loads(json.dumps(dumps))
            for i in steps:
                self.assertEqual(run[i]["lines"][-1], ["frame", d.LOG_COMPARE_SAID[i]])
                run[i]["lines"][-1] = list(end_of_task)
            return d.expect_log_compare(run, {}, None)
        for i in d.LOG_COMPARE_SAID:
            self.assertEqual(task_ends_at(i), [], i)
        # The task ends once: a second step that reads its end has not said its own line.
        second = task_ends_at(16, 17)
        self.assertEqual(len(second), 1)
        self.assertIn("step 17: the frame does not say", second[0])
        # A step that says nothing is still a problem, with or without the task's end elsewhere.
        silent = json.loads(json.dumps(dumps))
        silent[16]["lines"].pop()
        self.assertTrue(any("step 16: the frame does not say" in p for p in d.expect_log_compare(silent, {}, None)))
        silent[12]["lines"][-1] = list(end_of_task)
        self.assertEqual([p[:8] for p in d.expect_log_compare(silent, {}, None)], ["step 16:"])
        # The words the rule stands on: the task's name, its end's words, and the line that says them in the frame.
        inspect = text(LAB / "app" / "Live" / "SampleInspect.cs")
        self.assertIn('public const string SampleTask = "orbit census (sample)";', inspect)
        self.assertIn("Feedback.Ended += task => frame.Say(TaskFlash.Words(task), task.State != TaskState.Ok);", inspect)
        self.assertIn('public static string Words(TaskItem task) => $"Task {task.State.ToString().ToLowerInvariant()}: {task.Name}";',
                      text(LAB / "app" / "Chrome" / "Model" / "Inspect.cs"))
        self.assertEqual(d.SAMPLE_TASK_END, "Task ok: orbit census (sample)")

    def test_console_and_look_lab_checks_carry_d12(self):
        name = "D03D12TwoLogsCompareAtTheLevelNamed"
        self.assertIn(f"(nameof({name}), {name})", text(LAB / "tests" / "D03DTests.cs"))
        self.assertIn('"file.log.layout", "file.log.compare", "file.document.disk", "history.copy", "palette.show_all", "session.timer.toggle", "orbit.jump", "file.layout.apply", "appearance.piece_buttons.set", "program.again", "orbit.unfinished.next", "filter.rest.set", "jumble.pose_tree", "view.mark.next" }, "the D03 draft rows differ");', text(LAB / "tests" / "D03ATests.cs"))
        lane = text(LAB / "app" / "Live" / "D03UiD.cs")
        self.assertIn("        TwoLogsCompareInABlockOfTheLogsPane(host, frame, fault);\n", lane)
        self.assertIn('GD.Print("LOOKLAB_D03_LOG_COMPARE lines=" + differ.Lines.Count + " drops=" + drops.Count);', lane)


class D13NotebookCells(unittest.TestCase):
    """D13 (ADR-D03.38; ADR-D01.59; T4-Q2 (1); D03-E-08): the notebook column, on the sample runs. The behaviour is
    the console test's (D03D13*), the Look Lab check's and the window script's; these pin what a cell is, that an
    edit asks for no run, that the column is a widget a program arranges, that a typed cell is kept, and the
    script's expectation."""

    MODEL = LAB / "app" / "Chrome" / "Model" / "Notebook.cs"
    COLUMN = LAB / "app" / "Chrome" / "Ui" / "NotebookColumn.cs"
    HOST = LAB / "app" / "Live" / "LabScripts.cs"

    @staticmethod
    def code(source: str) -> str:
        return "\n".join(line for line in source.splitlines() if not line.lstrip().startswith("//"))

    def test_a_cell_is_a_declaration_in_column_one_with_its_region(self):
        model = text(self.MODEL)
        self.assertIn(r'new(@"^(?:export\s+)?(fn|view|command|contract|type)\s+([A-Za-z_][A-Za-z0-9_]*)", RegexOptions.Compiled);', model)
        # The kinds are the frozen syntax's declarations (6cs-1), and an import is no declaration.
        ast = text(ROOT / "rust" / "c600-syntax" / "src" / "ast.rs")
        kinds = re.search(r"pub enum DeclKind \{(.*?)\n\}", ast, re.S).group(1)
        self.assertEqual(re.findall(r"^    (\w+),", kinds, re.M), ["Fn", "View", "Command", "Contract"])
        self.assertIn("Type(Box<TypeDecl>),", ast)
        # A region runs to the last line before the next cell that is not blank; it is not cut at a brace, so a
        # half-typed declaration keeps its lines.
        self.assertIn("int last = (k + 1 < heads.Count ? heads[k + 1].First : lines.Length) - 1;", model)
        self.assertIn("while (last > at && lines[last].Trim().Length == 0) last--;", model)
        self.assertNotIn("SixCsService.Region", self.code(model))
        self.assertIn("public bool Runs => Entry != null;", model)
        self.assertIn("entries.FirstOrDefault(entry => entry.Line == at + 1)", model)

    def test_an_edit_replaces_the_cells_region_and_asks_for_no_run(self):
        model = text(self.MODEL)
        self.assertIn('public const string RunVerb = "run", EditVerb = "edit", LeaveVerb = "leave";', model)
        self.assertIn('public const string EditedSince = "edited since this run", Before = "computed before: ";', model)
        # The model reads and replaces text: it has no queue, no run, no result store and no user event.
        for word in ("RunQueue", "Enqueue", "ResultStore", "UserEvent", "Execute(", "RunEntry"):
            self.assertNotIn(word, self.code(model), word)
        host = text(self.HOST)
        used = host[host.index("    private void NotebookUsed(string value)"):host.index("    // Every run goes through the visible queue")]
        # Run goes through the host's run, as a key would send it; the handler runs, queues and starts nothing else.
        self.assertIn("if (cell.Entry is { } entry) run(entry.Command, null);", used)
        self.assertEqual(used.count("run("), 1)
        for word in ("Start(", "Enqueue", "RunEntry", "Queue.", "Results."):
            self.assertNotIn(word, self.code(used), word)
        # An edit: the cells are held, the editor takes the text, and the program is told as typed in.
        self.assertIn("if (verb != Notebook.EditVerb || text == null || text == cell.Text || Notebook.Edit(module.Source, cell, text) is not { } source) return;", used)
        self.assertIn("heldCells = Notebook.Held(cells, at, text); heldSource = source;", used)
        self.assertIn("Editor.Take(edited);", used)
        self.assertIn("ProgramEdited(edited, true);", used)
        edited = host[host.index("    private void ProgramEdited(ScriptProgram program, bool typing)"):host.index("    // ADR-D03 D13: a module's cells.")]
        for word in ("Start(", "Enqueue", "RunEntry", "run("):
            self.assertNotIn(word, self.code(edited), word)
        # The result of the run before says so: the run keeps the cell's text, and blank ends are no edit.
        self.assertIn("is { } cell) cellRuns.Ran(cell);", host)
        self.assertIn("Notebook.Note(cellRuns.EditedSince(cell), result.Since)", host)
        self.assertIn("ranAt[entry.Command] = cell.Text.Trim();", model)

    def test_the_column_is_a_widget_a_program_arranges_and_not_the_default_editor(self):
        model, host = text(self.MODEL), text(self.HOST)
        self.assertIn("public sealed record NotebookWidget(string Id, string Label, IReadOnlyList<NotebookShown> Cells) : PanelWidget(Id, Label);", model)
        self.assertIn("            case NotebookWidget notebook:\n", text(LAB / "app" / "Chrome" / "Ui" / "ScriptWidgets.cs"))
        self.assertIn('public const string NotebookPanel = "census.notebook", NotebookModule = "census";', host)
        self.assertIn('return new ScriptPanelSpec(id, "Census notebook", module.File,', host)
        # ADR-D01.59: no screen has the column until its panel is mounted by its id; the host mounts it nowhere by
        # itself, and neither frame host names it.
        self.assertNotIn("Mount(NotebookPanel)", host)
        for frame in ("LabFrame.cs", "SampleMount.cs"):
            self.assertNotIn("Notebook", text(LAB / "app" / "Live" / frame), frame)
        # The shell stages the scripts host, and the column comes with the shared library.
        self.assertIn('"LabScripts.cs"', text(SHELL / "build_shell.py"))

    def test_the_cell_typed_in_is_kept(self):
        column, host = text(self.COLUMN), text(self.HOST)
        panels = text(LAB / "app" / "Chrome" / "Ui" / "ScriptPanels.cs")
        # The column never writes a text that is already the one shown, and typing and leaving are told apart from
        # the column's own redraw and from a panel that is laid out again.
        self.assertIn("if (edit.Text != shown.Cell.Text) edit.Text = shown.Cell.Text;", column)
        self.assertIn("edit.TextChanged += () => { if (!showing) Safe.Raise(Edited, at, edit.Text); };", column)
        self.assertIn("edit.FocusExited += () => { if (!showing && !leaving) Safe.Raise(Left, at); };", column)
        self.assertIn("edit.TreeExiting += () => leaving = true;", column)
        # The run key in a cell: Ctrl+Enter without Shift (with Shift it is the commit key, which a cell never takes).
        self.assertIn("if (e is not InputEventKey { Pressed: true, Echo: false, CtrlPressed: true, ShiftPressed: false } key || key.Keycode is not (Key.Enter or Key.KpEnter)) return;", column)
        self.assertIn("if (at < Cells.Count && Cells[at].Cell.Runs) Safe.Raise(Run, at);", column)
        # A panel drawn again keeps the column, and draws it from the cells as they are now.
        self.assertIn("if (widget is NotebookWidget notebook && kept != null) { kept.Show(notebook.Cells); column.AddChild(kept); kept = null; }", panels)
        self.assertIn("public void Take(ScriptPanelSpec? spec) => Spec = spec;", panels)
        self.assertIn("notebookHost.Take(spec);", host)
        # While a cell is typed in the slots are not drawn again; what the declarations mount follows when it is left.
        self.assertIn("if (now != exported && !typing) { exported = now; ShowSlots(); ApplyMounts(); }", host)
        self.assertIn("if (verb == Notebook.LeaveVerb) { NotebookLeft(); return; }", host)
        # The editor takes a cell's edit and raises nothing.
        take = panels[panels.index("    public void Take(ScriptProgram program)"):panels.index("    public void Show(string? id, int line = 0)")]
        self.assertNotIn("Edited", take)

    def test_the_notebooks_script_and_its_expectation(self):
        d = sidecar()
        script = json.loads(text(SHELL / "d02_scripts" / "d03-d-notebook.json"))
        self.assertEqual(script["name"], d.NOTEBOOK)
        self.assertEqual(len(script["steps"]) + 1, len(d.NOTEBOOK_STEPS))
        self.assertIn(d.NOTEBOOK, d.IN_SAMPLE_MODE)
        self.assertIs(d.EXPECT[d.NOTEBOOK], d.expect_notebook)
        # The script's names and the expectation's words are the column's and the host's.
        column, host, model = text(self.COLUMN), text(self.HOST), text(self.MODEL)
        self.assertIn('public static string RunName(string cell) => "NotebookRun_" + cell;', column)
        self.assertIn('public static string EditName(string cell) => "NotebookEdit_" + cell;', column)
        self.assertIn(f'"{d.NOTEBOOK_TITLE}"', host)
        self.assertIn(f'NotebookPanel = "{d.NOTEBOOK_PANEL}"', host)
        self.assertIn('"' + d.NOTEBOOK_EDITED.split(" \u00b7 ")[1] + '"', model)
        self.assertIn('Result(entry, "12", "12 fibres drawn"); break;', host)
        self.assertIn('? "pending" : failed.Contains(command) ? "failed" : null;', host)
        self.assertEqual(d.NOTEBOOK_CELLS, re.findall(r"^export fn (\w+)\(", text(LAB / "data" / "samples" / "census.6cs"), re.M))
        slot = "panel:slot.1"
        head = [[slot, d.NOTEBOOK_TITLE], [slot, "orbits"], [slot, "read"], [slot, "Run"], [slot, "fibres"], [slot, "read"], [slot, "Run"]]
        under = {2: [], 3: ["pending"], 4: [d.NOTEBOOK_RAN], 5: [d.NOTEBOOK_RAN], 6: [d.NOTEBOOK_EDITED], 7: [d.NOTEBOOK_EDITED],
                 8: [d.NOTEBOOK_EDITED, "pending"], 9: [d.NOTEBOOK_RAN]}

        def dumps(change=None):
            out = []
            for i, do in enumerate(d.NOTEBOOK_STEPS):
                lines = [["frame", "Ready"]] + (head + [[slot, line] for line in under[i]] if i in d.NOTEBOOK_MOUNTED else [])
                out.append({"do": do, "sample": True, "lines": lines})
            if change:
                change(out)
            return out

        self.assertEqual(d.expect_notebook(dumps(), {}, None), [])
        # Typing ran the cell again: the result lost its note, or a run waits.
        def reran(out): out[7]["lines"] = [["frame", "Ready"]] + head + [[slot, d.NOTEBOOK_RAN]]
        def waits(out): out[6]["lines"].append([slot, "pending"])
        # The typed cell lost the focus, so the run key ran nothing; the panel shows before it is mounted or stays
        # after it is unmounted; a cell or its Run is missing; the run outside sample mode.
        def unfocused(out): out[9]["lines"] = [["frame", "Ready"]] + head + [[slot, d.NOTEBOOK_EDITED]]
        def early(out): out[1]["lines"] += head
        def stays(out): out[10]["lines"] += head
        def no_run(out): out[4]["lines"].remove([slot, "Run"])
        def no_result(out): out[4]["lines"].remove([slot, d.NOTEBOOK_RAN])
        def outside(out): out[0]["sample"] = False
        for change in (reran, waits, unfocused, early, stays, no_run, no_result, outside):
            self.assertEqual(len(d.expect_notebook(dumps(change), {}, None)), 1, change.__name__)
        self.assertEqual(len(d.expect_notebook(dumps()[:-1], {}, None)), 1)

    def test_console_and_look_lab_checks_carry_d13(self):
        name = "D03D13ACellIsADeclarationAndItsRegionAndAnEditRunsNothing"
        self.assertIn(f"(nameof({name}), {name})", text(LAB / "tests" / "D03DTests.cs"))
        lane = text(LAB / "app" / "Live" / "D03UiD.cs")
        self.assertIn("        ACellRunsByItsKeyAndAnEditRunsNothing(host, frame, fault);\n", lane)
        self.assertIn('GD.Print("LOOKLAB_D03_NOTEBOOK cells=" + ((NotebookColumn)built).Cells.Count + " words=" + words.Count);', lane)


class D14LogView(unittest.TestCase):
    """D14 (ADR-D01.82; ADR-D01.10; D03-E-16; D03-C-06 (part)): a checked log as the view of its saved state, on
    sample data. The behaviour is the console test's (D03D14*), the Look Lab check's and the window script's; these
    pin that only a checked log has a view, that it opens at the saved state, that it reads and changes nothing,
    that unknown is never solved, where the block sits, and the script's expectation."""

    MODEL = LAB / "app" / "Chrome" / "Model" / "LogView.cs"
    BOX = LAB / "app" / "Chrome" / "Ui" / "LogViewBox.cs"
    BODY = LAB / "app" / "Chrome" / "Ui" / "DocumentTabs.cs"
    HOST = SHELL / "project" / "D02" / "ShellDocuments.cs"

    @staticmethod
    def code(source: str) -> str:
        return "\n".join(line for line in source.splitlines() if not line.lstrip().startswith("//"))

    def test_only_a_checked_log_has_a_view_and_it_opens_at_the_saved_state(self):
        model = text(self.MODEL)
        self.assertIn("public static LogView? Of(Document log) => log.Kind == DocumentKind.Log && log.Facts is { } facts ? new LogView(log, facts) : null;", model)
        self.assertIn("Entries = LogCompare.Entries(log); Position = Entries.Count;", model)
        self.assertIn("public bool AtSaved => Position == Count;", model)
        # The view is of the log at the bytes it has now: other bytes are another view.
        self.assertIn("public bool Shows(Document log) => log.Kind == DocumentKind.Log && log.Name == Log && log.Digest == Digest && log.Facts != null;", model)
        self.assertIn("int to = Math.Clamp(position, 0, Count);", model)

    def test_a_position_before_the_last_entry_is_a_preview_in_words(self):
        model = text(self.MODEL)
        self.assertIn('public const string SavedWord = "Saved state", PreviewWord = "Preview";', model)
        for words in (': AtSaved ? SavedWord + " \u00b7 after entry " + N(Count) + " of " + N(Count)',
                      ': Position == 0 ? PreviewWord + " \u00b7 before entry 1 of " + N(Count)',
                      ': PreviewWord + " \u00b7 after entry " + N(Position) + " of " + N(Count);',
                      "if (AtSaved) { lines.AddRange(SavedLines); lines.Add(NotDrawn); }"):
            self.assertIn(words, model)
        # No state is drawn on sample data: both sentences say what the core does not do yet, and name no milestone
        # (the outside review's T-5, 8 December 2026).
        self.assertEqual(len(re.findall(r'public const string (?:NotDrawn|NoReplay) = "Sample data: [^"(]* once the core [^"(]*\.";', model)), 2)
        self.assertNotIn("(K2)", "".join(line for line in model.splitlines() if "public const string" in line))

    def test_the_view_reads_a_log_and_changes_nothing(self):
        model = self.code(text(self.MODEL))
        for word in ("using Godot", "Commit", "Import", "Undo", "DocumentSet", "FrameModel", ".Edit(", "Revision"):
            self.assertNotIn(word, model, word)
        self.assertNotIn(" set; }", model.replace("private set; }", ""))
        # The pane's chip is the document's binding, which the view never writes. The chip and the view are the
        # checked version's: while the pane shows the file on disk (D16) it carries neither.
        self.assertIn("frame.AddPane(pane, document.Name, body, ViewBinding.Of(document.ShowsDisk ? null : document.Binding));", text(self.HOST))
        self.assertIn("        body.View(document.ShowsDisk ? null : view);\n", text(self.HOST))

    def test_unknown_is_never_solved(self):
        model = text(self.MODEL)
        self.assertIn("if (residual.ExactlySolved) return null;", model)
        self.assertIn('if (!residual.Known) return OrbitAtlas.Name(orbit.Id) + ": unknown";', model)
        self.assertIn("int solved = orbits.Count(o => o.Residual.ExactlySolved), unknown = orbits.Count(o => !o.Residual.Known);", model)
        self.assertIn('(unknown > 0 ? ", " + N(unknown) + " unknown" : "")', model)

    def test_the_block_is_a_row_of_the_logs_pane_and_its_scrub_runs_no_row(self):
        box, body = text(self.BOX), text(self.BODY)
        self.assertIn('BoxName = "LogView", ScrubName = "LogViewScrub", BackName = "LogViewBack", ForwardName = "LogViewForward";', box)
        self.assertIn("Name = BoxName; Visible = false;", box)
        self.assertIn("back.Pressed += () => View?.Step(-1);", box)
        self.assertIn("scrub.ValueChanged += value => View?.Set((int)value);", box)
        self.assertIn("forward.Pressed += () => View?.Step(1);", box)
        self.assertIn("back.Disabled = view.Position == 0; forward.Disabled = view.AtSaved;", box)
        # The block follows the view without raising the scrub's own change again.
        self.assertIn("scrub.SetValueNoSignal(view.Position);", box)
        for word in ("CommandTable", "Invoke(", "Rows", "TopLevel", "Popup", "ZIndex"):
            self.assertNotIn(word, self.code(box), word)
        self.assertIn("AddChild(view); MoveChild(view, details.GetIndex());", body)
        self.assertIn("if (view != null) { view.Show(null); view.QueueFree(); view = null; }", body)

    def test_the_shell_shows_the_view_in_sample_mode_and_keeps_its_scrub(self):
        host = text(self.HOST)
        self.assertIn("LogView? view = !sampleOn ? null : Views.TryGetValue(pane, out LogView? kept) && kept.Shows(document) ? kept : LogView.Of(document);", host)
        self.assertIn("if (view != null) Views[pane] = view; else Views.Remove(pane);", host)
        self.assertEqual(host.count("        ShowView(pane, body, "), 2)
        self.assertIn("        Views.Clear();\n", host)
        self.assertIn('if (viewed == null) json.WriteNull("view");', host)

    def test_the_log_views_script_and_its_expectation(self):
        d = sidecar()
        script = json.loads(text(SHELL / "d02_scripts" / "d03-d-log-view.json"))
        self.assertEqual(script["name"], d.LOG_VIEW)
        self.assertEqual(len(script["steps"]) + 1, len(d.LOG_VIEW_STEPS))
        self.assertIn(d.LOG_VIEW, d.IN_SAMPLE_MODE)
        self.assertIs(d.EXPECT[d.LOG_VIEW], d.expect_log_view)
        # The script's names and the expectation's words are the block's, the model's and the sample's.
        model, box, sample = text(self.MODEL), text(self.BOX), text(LAB / "app" / "Chrome" / "Model" / "Documents.cs")
        for name in {step["click_control"] for step in script["steps"] if "click_control" in step}:
            self.assertIn(f'"{name}"', box)
        self.assertIn(f'public const string NotDrawn = "{d.VIEW_NOT_DRAWN}";', model)
        self.assertIn(f'public const string NoReplay = "{d.VIEW_NO_REPLAY}";', model)
        self.assertIn('string[] moves = { "C01 R01", "C02 R02" };', sample)
        self.assertIn('Put(MidLogPath, LogText(modelIdentity, states[0], moves, "00:12:34"));', sample)
        self.assertEqual(d.VIEW_LOG, "mid.sample-log")
        saved = d.VIEW_SAVED + ["Orbits: 17 of 20 exactly solved, 1 unknown", "O03: 8 not home, 2 misoriented", "O07: 1 not home",
                                "O20: unknown", d.VIEW_NOT_DRAWN]
        chip = [f"binding:document:{d.VIEW_LOG}", "saved"]
        active = {6: "census.6cs", 11: d.VIEW_BAD}

        def dump(i, do):
            line = good_dump(do)
            at = d.LOG_VIEW_AT.get(i)
            lines = [] if at is None else saved if at == d.VIEW_COUNT else d.VIEW_PREVIEWS[at]
            line["research"] = {"history_entries": 4}
            line["documents"] = {"row": True, "active": active.get(i, "session" if at is None else d.VIEW_LOG), "import": None,
                                 "import_bar": False, "imported": None,
                                 "view": None if at is None else {"log": d.VIEW_LOG, "position": at, "count": d.VIEW_COUNT,
                                                                  "saved": at == d.VIEW_COUNT, "lines": list(lines)}}
            line["lines"] += [["pane", text_] for text_ in lines] + ([chip] if at is not None else [])
            return line
        dumps = [dump(i, do) for i, do in enumerate(d.LOG_VIEW_STEPS)]
        self.assertEqual(d.expect_log_view(dumps, {}, None), [])
        view = lambda x, i: x[i]["documents"]["view"]

        def swap_orbits(x):
            lines = view(x, 2)["lines"]
            lines[3], lines[4] = lines[4], lines[3]
        for break_it, word in ((lambda x: x[1]["documents"].update(view=dict(view(x, 2))), "step 1: 'session' has a view"),
                               (lambda x: x[2]["documents"].update(view=None), "step 2: the view is None"),
                               (lambda x: view(x, 2).update(position=1), "step 2: the view is"),
                               (lambda x: view(x, 2).update(saved=False), "step 2: the view is"),
                               (lambda x: view(x, 2)["lines"].__setitem__(0, "Preview \u00b7 after entry 2 of 2"), "step 2: the saved state reads"),
                               (lambda x: view(x, 2)["lines"].pop(), "step 2: the saved state reads"),
                               (lambda x: view(x, 2)["lines"].__setitem__(2, "Orbits: 18 of 20 exactly solved"), "step 2: the saved state's orbits read"),
                               (lambda x: view(x, 2)["lines"].__setitem__(2, "Orbits: 18 of 20 exactly solved, 1 unknown"), "step 2: the orbits listed"),
                               (lambda x: view(x, 2)["lines"].__setitem__(5, "O20: 0 not home"), "step 2: the unknown orbit"),
                               (swap_orbits, "step 2: the orbits listed"),
                               (lambda x: x[2].update(lines=[l for l in x[2]["lines"] if l[0] != "pane"]), "step 2: the view's words are not on screen"),
                               (lambda x: x[2]["lines"].remove(chip), "step 2: the log's pane does not carry the chip"),
                               (lambda x: view(x, 3).update(saved=True), "step 3: the view is"),
                               (lambda x: view(x, 3)["lines"].__setitem__(0, d.VIEW_SAVED[0]), "step 3: the preview reads"),
                               (lambda x: x[3]["lines"].remove(chip), "step 3: the log's pane does not carry the chip"),
                               (lambda x: view(x, 5).update(position=1), "step 5: the view is"),
                               (lambda x: x[6]["documents"].update(view=dict(view(x, 5))), "step 6: 'census.6cs' has a view"),
                               (lambda x: x[7]["documents"].update(view=dict(view(x, 2))), "step 7: the view is"),
                               (lambda x: x[10]["documents"].update(view=dict(view(x, 8))), "step 10: the view is"),
                               (lambda x: x[11]["documents"].update(view=dict(view(x, 2))), f"step 11: '{d.VIEW_BAD}' has a view"),
                               (lambda x: x[12]["documents"].update(view=dict(view(x, 2))), "step 12: 'session' has a view"),
                               (lambda x: x[4]["documents"].update(imported=d.VIEW_LOG), "step 4: an import"),
                               (lambda x: x[9]["research"].update(history_entries=5), "step 9: the session's history moved"),
                               (lambda x: x[9]["errors"].update(count=1), "step 9: error lamp"),
                               (lambda x: x[0].update(sample=False), "outside sample mode"),
                               (lambda x: x.pop(), "steps written")):
            broken = json.loads(json.dumps(dumps))
            break_it(broken)
            self.assertTrue(any(word in p for p in d.expect_log_view(broken, {}, None)), word)

    def test_console_and_look_lab_checks_carry_d14(self):
        name = "D03D14ACheckedLogIsAViewOfItsSavedStateAndItsHistoryScrubs"
        self.assertIn(f"(nameof({name}), {name})", text(LAB / "tests" / "D03DTests.cs"))
        lane = text(LAB / "app" / "Live" / "D03UiD.cs")
        self.assertIn("        ACheckedLogsViewScrubsItsHistory(host, frame, fault);\n", lane)
        self.assertIn('GD.Print("LOOKLAB_D03_LOG_VIEW entries=" + view.Count + " lines=" + saved.Length);', lane)


class D15Instruments(unittest.TestCase):
    """D15 (ADR-D03.23; ADR-D01.77; D03-C-15 (part), D03-S-12): the orientation glyphs on the rail's cells and the
    set-kind glyphs on the Library's set rows and the focus-layer editor's kinds. The behaviour is the console
    test's (D03D15*), the Look Lab check's and the window script's; these pin that each place draws the placeholder
    instrument through the one drawing call, that a host turns each on and only the shell's sample mode does, that
    the rail keeps its layout and its words, that the kind's word stays, and the script's expectation."""

    ROLES = LAB / "app" / "Chrome" / "Model" / "InstrumentPlaceholders.cs"
    MARK = LAB / "app" / "Chrome" / "Ui" / "InstrumentMark.cs"
    RAIL = LAB / "app" / "Chrome" / "Ui" / "OrbitRail.cs"
    LIBRARY = LAB / "app" / "Chrome" / "Ui" / "LibraryPanel.cs"
    EDITOR = LAB / "app" / "Chrome" / "Ui" / "PieceFilterUi.cs"

    def test_a_value_names_its_role_and_none_resolves_to_a_default(self):
        roles = text(self.ROLES)
        self.assertIn('public const string OrientationGroup = "orientation.glyph", SetKindGroup = "set.kind";', roles)
        self.assertIn('public static string? Orientation(string? group) => string.IsNullOrEmpty(group) ? null : Glyph(OrientationGroup + "." + group.ToLowerInvariant());', roles)
        self.assertIn('private static string? Glyph(string role) => InstrumentPlaceholders.Resolve(role) is { Form: PlaceholderForm.Glyph } ? role : null;', roles)
        placed = roles.split("public static class InstrumentRoles")[1]
        # The two kinds of set, and the signs: a value that is not named has none.
        self.assertEqual(placed.count("_ => null,"), 3)
        for kind, value in (("LibraryKind.QuerySet", "query"), ("LibraryKind.PieceSet", "piece"), ("LibraryKind.PositionSet", "position"),
                            ("FilterKind.LiveQuery", "query"), ("FilterKind.FixedPieces", "piece"), ("FilterKind.WatchedPositions", "position")):
            self.assertIn(f'{kind} => Glyph(SetKindGroup + ".{value}")', placed)
        # The sidecar's groups are the placeholders' five, in their order.
        d = sidecar()
        self.assertIn('new[] { ("trivial", "T"), ("c2", "C2"), ("c5", "C5"), ("d5", "D5"), ("a5", "A5") }),', roles)
        self.assertEqual([group.lower() for group in d.ORIENTATION_GROUPS], ["trivial", "c2", "c5", "d5", "a5"])
        self.assertEqual(d.orientation_glyph("D5"), "orientation.glyph.d5")
        self.assertIsNone(d.orientation_glyph("S5"))

    def test_the_rail_draws_the_glyph_in_its_own_glyphs_box(self):
        rail = text(self.RAIL)
        self.assertIn("public bool Instruments { get => instruments; set { if (instruments == value) return; instruments = value; Refresh(); } }", rail)
        self.assertIn("public const int GlyphRadius = 5;", rail)
        self.assertIn("            if (!(rail.Instruments && InstrumentRoles.Orientation(cell.Group) is { } role && InstrumentGlyphs.Draw(this, new Vector2(mid, line + 6), role, t, GlyphRadius)))\n"
                      '                Group(cell.Group, new Vector2(mid, line + 7), GlyphRadius, t.C("rail.cell.group"));\n', rail)
        # The cells' layout and the rail's height do not follow the switch, and the rail's words do not either.
        self.assertIn('cells.CustomMinimumSize = new Vector2(0, t.Px("rail.height")); cells.QueueRedraw();', rail)
        self.assertIn("var track = new Rect2(x + 3, line + 15, step - (frameless ? 12 : 6), 4);", rail)
        self.assertIn('public string LockWords => string.Join("\\n", OrbitRailModel.Lines(rail.Cells(), rail.NamesAll));', rail)
        # One drawing call draws every placeholder; the smaller square is a size of the same call.
        glyphs = text(LAB / "app" / "Chrome" / "Ui" / "InstrumentGlyphs.cs")
        self.assertIn("public static bool Draw(CanvasItem on, Vector2 at, string role, TokenSet tokens, int? radius = null) =>", glyphs)
        self.assertIn("int radius = small ?? GripMarks.Radius(tokens), size = radius + 2;", glyphs)
        self.assertEqual(glyphs.count("private static bool Square("), 1)

    def test_a_set_row_begins_with_its_glyph_and_keeps_its_word(self):
        library, mark = text(self.LIBRARY), text(self.MARK)
        self.assertIn("public bool SetKinds { get => setKinds; set { if (setKinds == value) return; setKinds = value; Refresh(); } }", library)
        self.assertIn("string? setKind = setKinds ? InstrumentRoles.SetKind(record.Kind) : null;", library)
        self.assertIn("if (setKind != null) line.AddChild(new InstrumentMark(setKind, LibraryModel.Word(record.Kind), tokens));", library)
        self.assertIn('if (setKind != null) { Label word = ChromeWidgets.Text(LibraryModel.Word(record.Kind), "DimLabel"); word.Name = SetKindWordName; line.AddChild(word); }', library)
        # Every other row keeps the kind's icon.
        self.assertIn('Label kind = ChromeWidgets.Text("", "DimLabel"); ChromeIcons.Apply(kind, LibraryModel.Glyph(record.Kind), t.Px("icon.small"));', library)
        # The mark draws through the one call, takes no input and says its words in its tooltip.
        self.assertIn("public override void _Draw() => InstrumentGlyphs.Draw(this, new Vector2(Size.X / 2, InstrumentRoles.Sign(Role) != null ? Size.Y / 2 : GripMarks.Radius(tokens()) + 1), Role, tokens());", mark)
        self.assertIn("MouseFilter = MouseFilterEnum.Pass;", mark)
        self.assertIn("Said = InstrumentRoles.Words(role, word); TooltipText = InstrumentRoles.Sign(role) != null ? word : Said;", mark)
        for word in ("GuiInput", "Pressed", "DrawRect", "DrawString", "DrawLine"):
            self.assertNotIn(word, mark, word)
        self.assertIn("InstrumentMark mark => mark.Said,", text(LAB / "app" / "Chrome" / "Ui" / "ScreenText.cs"))

    def test_the_focus_layer_editors_kinds_are_led_by_their_glyphs(self):
        editor = text(self.EDITOR)
        self.assertIn("public bool SetKinds { get => setKinds; set { if (setKinds == value) return; setKinds = value; MarkKinds(); } }", editor)
        marks = editor.split("private void MarkKinds()")[1].split("    public FocusLayerEditor(Func<TokenSet> tokens)")[0]
        self.assertIn("if (!setKinds) return;", marks)
        self.assertIn("var mark = new InstrumentMark(role, PieceFilterModel.Word(all[i]), tokens) { Name = KindMarkName(all[i]) };", marks)
        self.assertIn("kindRow.AddChild(mark); kindRow.MoveChild(mark, kinds[i].GetIndex());", marks)
        # The buttons, their words and their order are as they were.
        self.assertIn('var b = new OwnedButton("Kind" + k, char.ToUpperInvariant(word[0]) + word[1..], k switch', editor)
        self.assertIn("for (int i = 0; i < kinds.Length; i++) kinds[i].SetPressedNoSignal((int)Model.Kind == i);", editor)

    def test_only_the_shells_sample_mode_turns_the_instruments_on(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("            sample.Solve.Rail.Instruments = true; sample.Solve.LibraryView.SetKinds = true;\n", chrome)
        self.assertIn("            if (sample != null) Jumble.FilterEditor.SetKinds = true;\n", chrome)
        on, at = chrome.index("if (ShellJumble.On && sample != null)"), chrome.index("sample.Solve.Rail.Instruments = true;")
        self.assertLess(on, at)
        self.assertNotIn("\n        }\n", chrome[on:at])
        # Look Lab's own frame and the shared code never turn one on: each is off until a host asks.
        for path in list((LAB / "app").rglob("*.cs")):
            source = text(path)
            if path.name == "D03UiD.cs":
                continue
            for switch in (".Instruments = true", ".SetKinds = true"):
                self.assertNotIn(switch, source, f"{path.name}: {switch}")
        # The dump names a cell's instrument only where the rail draws it.
        self.assertIn("? ScreenWords.Rail(rail.Cells(), rail.Undefined, rail.Instruments, rail.Ticks) :", text(PROJECT / "D03" / "RowsD.cs"))
        self.assertIn('if (instruments && InstrumentRoles.Orientation(cell.Group) is { } role) drawn["glyph"] = role;',
                      text(LAB / "app" / "Chrome" / "Model" / "Editor.cs"))

    @staticmethod
    def cell(i, group="C5", glyph=True):
        cell = {"id": f"O{i:02d}", "group": group, "status": "open", "solved": False, "next": False, "working": i == 7, "lock": None, "level": 0.25}
        if glyph:
            cell["glyph"] = "orientation.glyph." + group.lower()
        return cell

    def test_the_rails_dump_takes_an_instrument_on_every_cell_or_on_none(self):
        d = sidecar()
        groups = ["trivial", "C2", "C5", "D5", "A5"]
        rail = [self.cell(i, groups[i % 5]) for i in range(35)]
        self.assertEqual(d.rail_problems(rail), [])
        self.assertEqual(d.rail_problems([self.cell(i, groups[i % 5], glyph=False) for i in range(35)]), [])
        some = [self.cell(i, groups[i % 5], glyph=i != 3) for i in range(35)]
        self.assertEqual(len(d.rail_problems(some)), 1)
        other = [dict(cell) for cell in rail]
        other[4]["glyph"] = "orientation.glyph.c2"                                        # an A5 cell
        self.assertEqual(len(d.rail_problems(other)), 1)
        unknown = [dict(cell) for cell in rail]
        unknown[0]["group"], unknown[0]["glyph"] = "S5", "orientation.glyph.s5"
        self.assertEqual(len(d.rail_problems(unknown)), 1)
        extra = [dict(cell) for cell in rail]
        extra[9]["track"] = "unknown"
        self.assertEqual(len(d.rail_problems(extra)), 1)

    def test_the_instruments_script_and_its_expectation(self):
        d = sidecar()
        script = json.loads(text(SHELL / "d02_scripts" / "d03-d-instruments.json"))
        self.assertEqual(script["name"], d.INSTRUMENTS)
        steps = ["start"] + [f"wait {step['wait_ms']} ms" if "wait_ms" in step
                             else " ".join(filter(None, ("command", step["command"], step.get("argument")))) for step in script["steps"]]
        self.assertEqual(steps, d.INSTRUMENTS_STEPS)
        self.assertIn(d.INSTRUMENTS, d.IN_SAMPLE_MODE)
        self.assertNotIn(d.INSTRUMENTS, d.ON_FIXTURE)
        self.assertIs(d.EXPECT[d.INSTRUMENTS], d.expect_instruments)
        # The expectation's sets and words are the sample Library's, and its signs the placeholders'.
        library, roles = text(LAB / "app" / "Chrome" / "Model" / "Library.cs"), text(self.ROLES)
        kinds = {"Query set": "QuerySet", "Piece set": "PieceSet", "Position set": "PositionSet"}
        for name, word in d.INSTRUMENTS_SETS:
            self.assertIn(f'R("{name}", LibraryKind.{kinds[word]}, ', library)
            self.assertIn(f'LibraryKind.{kinds[word]} => "{word}"', library)
        self.assertIn('("set.kind", "set-kind-glyphs", PlaceholderForm.Glyph, new[] { ("query", "Q"), ("piece", "P"), ("position", "O") }),', roles)
        self.assertIn('Sign(role) != null ? word + " (sign)" : InstrumentPlaceholders.Resolve(role) is { } glyph ? word + " (placeholder glyph " + glyph.Letter + ")" : word;', roles)
        self.assertIn(f'"{d.INSTRUMENTS_BRANCH}", new[] {{ LibraryKind.QuerySet, LibraryKind.PieceSet, LibraryKind.PositionSet }}', library)
        self.assertIn('{ "Templates", "Sets", "Blocks", "Saved states", "Built-in" };', library)
        groups = ["trivial", "C2", "C5", "D5", "A5"]
        rail = [self.cell(i, groups[i % 5]) for i in range(35)]
        rows = [line for name, word in d.INSTRUMENTS_SETS
                for line in (["panel:library", d.set_mark(word)], ["panel:library", name], ["panel:library", word])]

        # C22: the block marks. Global outlines the selected block and Local shows no member of it.
        selected = dict(d.INSTRUMENTS_SELECTED_MARK)
        self.assertEqual(selected, {"block": "Corner block", "mark": "selected"})
        self.assertEqual((d.INSTRUMENTS_SELECTED, d.INSTRUMENTS_UNSELECTED), (5, 6))
        self.assertEqual(d.INSTRUMENTS_STEPS[5:], ["command macro.select Corner block", "command macro.select Three-cycle A"])
        self.assertIn(f'R("{d.INSTRUMENTS_BLOCK}", LibraryKind.Block, ', library)
        self.assertIn(f'M("{d.INSTRUMENTS_MACRO}", ', library)
        self.assertIn('("block.mark", "block-marks", PlaceholderForm.Glyph, new[] { ("attained", "A"), ("protected", "P"), ("selected", "S") }),', roles)
        outline = {"block": "Corner block", "outlined": True, "piece": "pc0000", "x": .4, "y": .6}
        block_row = [["panel:library", d.set_mark("selected", "S")], ["panel:library", "Corner block"]]

        def dumps(change=None):
            out = [{"do": do, "sample": True, "errors": {"count": 0, "failures": 0},
                    "d03": {"d": {"rail": [dict(cell) for cell in rail]},
                            "c_views": {"blocks": {"Global": [dict(outline)] if i == d.INSTRUMENTS_SELECTED else [], "Local": []},
                                        "block_marks": {"Global": [dict(selected)] if i == d.INSTRUMENTS_SELECTED else [], "Local": [],
                                                        "Library": None if i < 2 else [dict(selected)] if i == d.INSTRUMENTS_SELECTED else []}}},
                    "library": {"left_dock": "library", "panel": True, "open": ["Macros"] + ([d.INSTRUMENTS_BRANCH] if i == d.INSTRUMENTS_OPEN else [])},
                    "lines": [["frame", "Ready"], ["panel:library", "Sets 3"]] + ([list(row) for row in rows] if i == d.INSTRUMENTS_OPEN else [])
                             + ([list(row) for row in block_row] if i == d.INSTRUMENTS_SELECTED else [])}
                   for i, do in enumerate(d.INSTRUMENTS_STEPS)]
            if change:
                change(out)
            return out

        self.assertEqual(d.expect_instruments(dumps(), {}, None), [])
        mark = d.set_mark("Piece set")

        def marks_of(out, step):
            return out[step]["d03"]["c_views"]["block_marks"]

        def name_first(out):
            out[5]["lines"][-2:] = [out[5]["lines"][-1], ["panel:library", "Templates 1"], out[5]["lines"][-2]]

        for name, change in (("no mark on the selected block's row", lambda out: marks_of(out, 5).update(Library=[])),
                             ("a second mark on the row", lambda out: marks_of(out, 5)["Library"].append({"block": "Corner block", "mark": "protected"})),
                             ("the outlined block without its mark", lambda out: marks_of(out, 5).update(Global=[])),
                             ("a mark in a view that does not draw the block", lambda out: marks_of(out, 5).update(Local=[dict(selected)])),
                             ("a view with no list", lambda out: marks_of(out, 5).update(Local=None)),
                             ("the mark's word not on screen", lambda out: out[5]["lines"].remove(block_row[0])),
                             ("the name before the mark", name_first),
                             ("a mark before a block is selected", lambda out: marks_of(out, 2).update(Global=[dict(selected)])),
                             ("the mark stays after the selection moved on", lambda out: marks_of(out, 6).update(Library=[dict(selected)])),
                             ("no block marks in the dump", lambda out: out[4]["d03"].pop("c_views"))):
            self.assertEqual(len(d.expect_instruments(dumps(change), {}, None)), 1, name)

        def swap(out):
            lines = out[3]["lines"]
            a, b = lines.index(["panel:library", "Corner block pieces"]), lines.index(["panel:library", "Piece set"])
            lines[a], lines[b] = lines[b], lines[a]

        for name, change in (("no glyph on a cell", lambda out: out[1]["d03"]["d"]["rail"][5].pop("glyph")),
                             ("no glyph on the rail", lambda out: [cell.pop("glyph") for cell in out[2]["d03"]["d"]["rail"]]),
                             ("no rail", lambda out: out[0]["d03"]["d"].update(rail=[])),
                             ("another group's glyph", lambda out: out[4]["d03"]["d"]["rail"][1].update(glyph="orientation.glyph.a5")),
                             ("a mark while folded", lambda out: out[2]["lines"].append(["panel:library", mark])),
                             ("a mark before the Library", lambda out: out[1]["lines"].append(["panel:library", mark])),
                             ("a set without its mark", lambda out: out[3]["lines"].remove(["panel:library", mark])),
                             ("a fourth mark", lambda out: out[3]["lines"].append(["panel:library", "macro (placeholder glyph M)"])),
                             ("the word gone", lambda out: out[3]["lines"].remove(["panel:library", "Position set"])),
                             ("the word before the name", swap),
                             ("the branch not open", lambda out: out[3]["library"].update(open=["Macros"])),
                             ("the branch not folded", lambda out: out[4]["library"]["open"].append(d.INSTRUMENTS_BRANCH)),
                             ("no Library", lambda out: out[2]["library"].update(panel=False)),
                             ("an error", lambda out: out[3]["errors"].update(count=1)),
                             ("outside", lambda out: out[0].update(sample=False))):
            self.assertEqual(len(d.expect_instruments(dumps(change), {}, None)), 1, name)
        self.assertEqual(len(d.expect_instruments(dumps()[:-1], {}, None)), 1)

    def test_console_and_look_lab_checks_carry_d15(self):
        name = "D03D15TheRailAndTheSetsNameTheirInstruments"
        self.assertIn(f"(nameof({name}), {name})", text(LAB / "tests" / "D03DTests.cs"))
        lane = text(LAB / "app" / "Live" / "D03UiD.cs")
        self.assertIn("        InstrumentsLeadTheRailTheSetRowsAndTheKinds(host, frame, fault);\n", lane)
        self.assertIn('GD.Print("LOOKLAB_D03_INSTRUMENTS rail=" + rail.Glyphs.Count(role => role != null) + " sets=" + sets + " kinds=" + Marks(editor).Count);', lane)


class D16Restore(unittest.TestCase):
    """D16 (ADR-D01.79, revision 6's R-3; D03-E-13; CR-D03-20): the restore at start and the choice between the two
    versions of a document whose file changed on disk since the exit. The behaviour is the console test's (D03D16*),
    the Look Lab check's and the window script's; these pin that the document holds both versions until one of the
    row's words chooses, that the choice writes no file and a save does not write over the file before it, that
    the bar is a row of the pane which gives its word to the host, the shell's wiring and dump, the draft row, and
    the script's expectation."""

    MODEL = LAB / "app" / "Chrome" / "Model" / "Documents.cs"
    BAR = LAB / "app" / "Chrome" / "Ui" / "DiskChoiceBar.cs"

    def test_the_document_holds_both_versions_until_a_word_chooses(self):
        model = text(self.MODEL)
        self.assertIn('public const string Row = "file.document.disk";', model)
        self.assertIn('public const string ShowWord = "show", KeepWord = "keep", FileWord = "file";', model)
        self.assertIn("public string Shown => ShowsDisk && DiskText != null ? DiskText : Text;", model)
        # The restore keeps the file's bytes beside the contents at exit, with their digest.
        self.assertIn("                if (store.Read(path) is { } bytes && Document.Hash(bytes) is { } onDisk && onDisk != doc.SavedDigest)\n"
                      "                {\n"
                      "                    doc.DiskText = Encoding.UTF8.GetString(bytes);\n"
                      "                    doc.DiskDigest = onDisk;\n", model)
        choice = model.split("    public string? Disk(string id, string? word)")[1].split("    public string? CompileDocument(string id)")[0]
        self.assertIn("        if (Unavailable(doc, DiskRow, word) is { } reason) return reason;\n", choice)
        self.assertIn("            doc.ShowsDisk = !doc.ShowsDisk;\n            return null;\n", choice)
        self.assertIn("        if (word == DiskChoice.FileWord) doc.Text = doc.DiskText!;\n"
                      "        doc.SavedDigest = doc.DiskDigest ?? Document.Hash(Encoding.UTF8.GetBytes(doc.DiskText!));\n"
                      "        Settle(doc);\n"
                      "        if (word == DiskChoice.FileWord && doc.Kind == DocumentKind.Log) Compile(doc);\n", choice)
        # The choice writes no file: the store is written by Write alone, which Save and Save as call.
        self.assertNotIn("store.", choice)
        self.assertEqual(model.count("store.Write(path, bytes);"), 1)
        # The row is the set's; it is refused on one version and without a word, and a save waits for the choice.
        self.assertIn("command is NewRow or OpenRow or SaveRow or SaveAsRow or CompileRow or CloseRow or DiskRow;", model)
        for reason in ("        SaveRow when doc.DiskText != null => DiskChoice.ChooseFirst,\n",
                       "        SaveAsRow when doc.DiskText != null && SamePath(doc.Path, argument!) => DiskChoice.ChooseFirst,\n",
                       "        DiskRow when doc.DiskText == null => DiskChoice.NotChanged,\n",
                       "        DiskRow when argument is not (DiskChoice.ShowWord or DiskChoice.KeepWord or DiskChoice.FileWord) => DiskChoice.Words,\n"):
            self.assertIn(reason, model)
        self.assertLess(model.index("DiskRow when doc.DiskText == null"), model.index("DiskRow when argument is not"))
        self.assertIn("                return Disk(doc.Id, argument) ?? DiskChoice.Said(argument!, doc);\n", model)
        # An exit's inventory is the contents at exit and the digest saved then, so an exit before the choice keeps both.
        self.assertIn("new InventoryDocument(doc.Id, KindWord(doc.Kind), doc.Path, doc.PathMark, doc.SavedDigest, doc.Text, doc.Pinned)", model)
        # The sidecar's words are the model's.
        d = sidecar()
        self.assertIn(f'public const string Notice = "{d.RESTORE_NOTICE}";', model)
        self.assertIn('public const string ShowsKept = "showing the contents at exit", ShowsFile = "showing the file on disk";', model)
        # K2 A-01: a document of a live solve has words of its own, which name no exit; the sample's stay the sidecar's.
        self.assertIn("private static bool Live(Document document) => document.Held != null;", model)
        self.assertIn('public static string Line(Document document) => (Live(document) ? LiveNotice : Notice) + " \u00b7 " + Shows(document);', model)
        self.assertIn("private static string Shows(Document document) => document.ShowsDisk ? ShowsFile : Live(document) ? ShowsText : ShowsKept;", model)
        self.assertIn(f'public static string ShowLabel(Document document) => !document.ShowsDisk ? "{d.RESTORE_SHOW["keep"]}" : '
                      f'Live(document) ? "Show session\'s text" : "{d.RESTORE_SHOW["file"]}";', model)
        self.assertIn("(LiveKeepLabel, LiveKeepTip) : (KeepLabel, KeepTip);", model)
        self.assertIn("(FileLabel, Live(document) ? LiveFileTip : FileTip);", model)
        self.assertIn(f'public const string KeepLabel = "{d.RESTORE_BUTTONS[0]}", FileLabel = "{d.RESTORE_BUTTONS[1]}";', model)
        self.assertIn('public const string NotChanged = "its file has not changed on disk since the exit";', model)
        self.assertIn('public const string Words = "choose show, keep or file";', model)
        self.assertIn('public const string ChooseFirst = "its file changed on disk since the exit \u00b7 choose a version first";', model)
        self.assertIn('KeepWord => (Live(document) ? "kept the session\'s text \u00b7 " : "kept the contents at exit \u00b7 ") + document.Name + " is not written until Save",', model)
        for said in (d.RESTORE_SAID[3], d.RESTORE_SAID[5]):
            self.assertTrue(said.startswith("Choose document version: "), said)
        self.assertTrue(d.RESTORE_SAID[6].startswith("Save document: "))

    def test_the_bar_is_a_row_of_the_pane_and_gives_its_word(self):
        bar, tabs = text(self.BAR), text(LAB / "app" / "Chrome" / "Ui" / "DocumentTabs.cs")
        self.assertIn("public sealed partial class DiskChoiceBar : VBoxContainer", bar)
        self.assertIn("Name = BarName; Visible = false;", bar)
        self.assertIn("line.AutowrapMode = TextServer.AutowrapMode.WordSmart; AddChild(line);", bar)
        self.assertIn("var buttons = new HFlowContainer { Name = ButtonsName }; AddChild(buttons);", bar)
        for word in ("ShowWord", "KeepWord", "FileWord"):
            self.assertIn(f"Safe.Raise(Chosen, DiskChoice.{word});", bar)
        self.assertIn("        Visible = document.DiskText != null;\n        if (!Visible) return;\n", bar)
        # Its two choices are named for the document that is offered.
        self.assertIn("        (keep.Text, keep.TooltipText) = DiskChoice.Keep(document);\n        (file.Text, file.TooltipText) = DiskChoice.Take(document);\n", bar)
        # The bar changes no document and runs no row.
        for word in ("DocumentSet", "Execute", ".Disk(", "DiskText =", "ShowsDisk =", ".Text ="):
            self.assertNotIn(word, bar.replace("line.Text =", "").replace("show.Text =", ""), word)
        body = tabs.split("public sealed partial class DocumentBody : VBoxContainer")[1]
        self.assertIn("        AddChild(gate);\n        disk.Chosen += word => Safe.Raise(DiskChosen, word);\n        AddChild(disk);\n        AddChild(details);\n", body)
        self.assertIn("        disk.Offer(document);\n        if (text.Text != document.Shown) text.Text = document.Shown;\n", body)
        # The outside review's U-3: the pane's text wraps, so a log's one long line is read without a sideways scroll.
        self.assertIn('private readonly TextEdit text = new() { Name = "DocumentText", Editable = false, '
                      "SizeFlagsVertical = SizeFlags.ExpandFill, WrapMode = TextEdit.LineWrappingMode.Boundary };", body)

    def test_the_shell_runs_the_row_and_dumps_the_choice(self):
        documents, chrome = text(PROJECT / "D02" / "ShellDocuments.cs"), text(PROJECT / "ShellChrome.cs")
        # On the live solve a press names the document of its pane (K2 A-01); Shown is empty in sample mode, where the word stands alone.
        self.assertIn('        body.DiskChosen += word => Run?.Invoke(DiskChoice.Row, Shown.TryGetValue(pane, out Document? of) ? of.Id + ":" + word : word, UserEvent.Click(DiskChoice.BarInput));\n', documents)
        self.assertIn("        if (!sampleOn) Shown[pane] = document;\n", documents)
        # The row is one of the set's: the documents' host takes it from the registry, and outside sample mode it waits.
        self.assertIn("            if (DocumentSet.Handles(id)) Rows.Add(id);\n", documents)
        self.assertIn("        sampleOn ? documents?.Unavailable(command, argument) : Waiting;\n", documents)
        self.assertIn("        string line = set.Execute(command, argument);\n", documents)
        self.assertLess(chrome.index("_ when ShellDocuments.Handles(command) => ShellDocuments.Unavailable(command, argument),"),
                        chrome.index("_ when ShellRows.Answers(command, argument) => ShellRows.Unavailable(command, argument),"))
        self.assertLess(chrome.index("case var document when ShellDocuments.Handles(document):"),
                        chrome.index("case var d03 when ShellRows.Handles(d03, argument): ShellRows.Execute(command, argument, asked); break;"))
        # No track's rows name it: it is the documents' own.
        for rows in sorted((PROJECT / "D03").glob("Rows*.cs")):
            self.assertNotIn("DiskChoice", text(rows), rows.name)
        dump = documents.split("    public static void Dump(Utf8JsonWriter json)")[1]
        self.assertIn('            if (choosing == null) json.WriteNull("disk");\n', dump)
        for line in ('json.WriteString("document", DocumentSet.ScreenId(set.Active.Id));',
                     'json.WriteString("shows", set.Active.ShowsDisk ? DiskChoice.FileWord : DiskChoice.KeepWord);',
                     'json.WriteString("line", choosing.DiskLine);',
                     'json.WriteNumber("kept_chars", set.Active.Text.Length);',
                     'json.WriteNumber("file_chars", set.Active.DiskText!.Length);',
                     'json.WriteNumber("pane_chars", choosing.ShownText.Length);'):
            self.assertIn(line, dump)
        self.assertIn("offering.IsVisibleInTree() && offering.DiskOffered ? offering : null;", dump)
        # The sample's changed file is the one the script chooses on, one line break longer on disk.
        d = sidecar()
        self.assertIn(f'private const string ChangedSinceExit = "{d.RESTORE_CHANGED}";', documents)
        self.assertIn("store.Write(changed, bytes.Concat(new[] { (byte)'\\n' }).ToArray());", text(self.MODEL))

    def test_the_draft_row(self):
        rows = json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"]
        row = next(r for r in rows if r["id"] == "file.document.disk")
        self.assertEqual((row["label"], row["kind"], row["contexts"], row["request"]), ("Choose document version", "app", ["any"], "CR-D03-20"))
        # The row was the file's last when D16 added it; the second wave's rows follow it (B16's history.copy). One row before it
        # left the file for the command table (K2 SM-01: reward.set).
        self.assertEqual(rows[21], row)
        table = json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))
        self.assertNotIn("file.document.disk", [r["id"] for r in table["commands"]])
        # Its kind is that of the table's row that drops a document's contents and touches no file.
        self.assertEqual(next(r["kind"] for r in table["commands"] if r["id"] == "file.document.close"), row["kind"])
        for keys in ("keymap.json", "keymap-d03.json"):
            self.assertNotIn("file.document.disk", text(LAB / "data" / "design" / keys))
        self.assertIn("| CR-D03-20 | `file.document.disk`", text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md"))

    def test_the_restore_script_and_its_expectation(self):
        d = sidecar()
        script = json.loads(text(SHELL / "d02_scripts" / "d03-d-restore.json"))
        self.assertEqual(script["name"], d.RESTORE)

        def did(step):
            if "wait_ms" in step:
                return f"wait {step['wait_ms']} ms"
            if "click_text" in step:
                return "click text " + step["click_text"]
            return " ".join(filter(None, ("command", step["command"], step.get("argument"))))

        self.assertEqual(["start"] + [did(step) for step in script["steps"]], d.RESTORE_STEPS)
        self.assertEqual(len(d.RESTORE_ACTIVE), len(d.RESTORE_STEPS))
        self.assertIn(d.RESTORE, d.IN_SAMPLE_MODE)
        self.assertNotIn(d.RESTORE, d.ON_FIXTURE)
        self.assertIs(d.EXPECT[d.RESTORE], d.expect_restore)
        # A press is a click on the one control with that text, so the script names each button by its face.
        self.assertEqual([step["click_text"] for step in script["steps"] if "click_text" in step],
                         [d.RESTORE_SHOW["keep"], d.RESTORE_SHOW["file"], d.RESTORE_BUTTONS[0]])
        changed = d.SAMPLE_DOCUMENTS.index(d.RESTORE_CHANGED)

        def dumps(change=None):
            out = []
            for i, do in enumerate(d.RESTORE_STEPS):
                tabs = [{"id": doc, "lamp": "NotCompiled" if doc.endswith(".6cs") else "Clean",
                         "dirty": doc == d.RESTORE_CHANGED and d.RESTORE_KEPT <= i < d.RESTORE_SAVED,
                         "diskChanged": doc == d.RESTORE_CHANGED and i < d.RESTORE_KEPT} for doc in d.SAMPLE_DOCUMENTS]
                lines = [["frame", "Ready"]] + ([["frame", d.RESTORE_SAID[i]]] if i in d.RESTORE_SAID else [])
                disk, shows = None, d.RESTORE_SHOWS.get(i)
                if shows:
                    disk = {"document": d.RESTORE_CHANGED, "shows": shows, "line": d.RESTORE_LINE[shows], "kept_chars": 40, "file_chars": 41,
                            "pane_chars": 41 if shows == "file" else 40}
                    lines += [["pane", word] for word in (d.RESTORE_LINE[shows], d.RESTORE_SHOW[shows], *d.RESTORE_BUTTONS)]
                out.append({"do": do, "sample": True, "errors": {"count": 0, "failures": 0}, "lines": lines,
                            "documents": {"active": d.RESTORE_ACTIVE[i], "tabs": tabs, "disk": disk}})
            if change:
                change(out)
            return out

        self.assertEqual(d.expect_restore(dumps(), {}, None), [])
        offered = {"document": d.RESTORE_CHANGED, "shows": "keep", "line": d.RESTORE_LINE["keep"], "kept_chars": 40, "file_chars": 41, "pane_chars": 40}
        for name, change in (("the mark stays after keep", lambda out: out[12]["documents"]["tabs"][changed].update(diskChanged=True)),
                             ("another document marked", lambda out: out[0]["documents"]["tabs"][1].update(diskChanged=True)),
                             ("the mark gone before the choice", lambda out: out[9]["documents"]["tabs"][changed].update(diskChanged=False)),
                             ("not unsaved after keep", lambda out: out[11]["documents"]["tabs"][changed].update(dirty=False)),
                             ("unsaved before the choice", lambda out: out[6]["documents"]["tabs"][changed].update(dirty=True)),
                             ("unsaved after Save", lambda out: out[13]["documents"]["tabs"][changed].update(dirty=True)),
                             ("a choice on the other document", lambda out: out[2]["documents"].update(disk=dict(offered))),
                             ("a choice after keep", lambda out: out[12]["documents"].update(disk=dict(offered))),
                             ("the bar's words with no choice", lambda out: out[9]["lines"].append(["pane", d.RESTORE_BUTTONS[0]])),
                             ("no choice on the changed document", lambda out: out[4]["documents"].update(disk=None)),
                             ("the wrong version", lambda out: out[7]["documents"]["disk"].update(shows="keep")),
                             ("the pane's text is not the file's", lambda out: out[7]["documents"]["disk"].update(pane_chars=40)),
                             ("the pane's text is not the exit's", lambda out: out[8]["documents"]["disk"].update(pane_chars=41)),
                             ("the two versions the same", lambda out: out[4]["documents"]["disk"].update(file_chars=40)),
                             ("the line of the other version", lambda out: out[8]["documents"]["disk"].update(line=d.RESTORE_LINE["file"])),
                             ("a button gone", lambda out: out[5]["lines"].remove(["pane", d.RESTORE_BUTTONS[1]])),
                             ("a button twice", lambda out: out[6]["lines"].append(["pane", d.RESTORE_BUTTONS[0]])),
                             ("both faces of the first button", lambda out: out[4]["lines"].append(["pane", d.RESTORE_SHOW["file"]])),
                             ("the refusal not said", lambda out: out[3]["lines"].remove(["frame", d.RESTORE_SAID[3]])),
                             ("Save not refused", lambda out: out[6]["lines"].remove(["frame", d.RESTORE_SAID[6]])),
                             ("Save not said", lambda out: out[13]["lines"].remove(["frame", d.RESTORE_SAID[13]])),
                             ("a lamp changed", lambda out: out[13]["documents"]["tabs"][changed].update(lamp="Clean")),
                             ("another document shown", lambda out: out[10]["documents"].update(active=d.RESTORE_OTHER)),
                             ("an error", lambda out: out[11]["errors"].update(failures=1)),
                             ("outside", lambda out: out[0].update(sample=False))):
            self.assertEqual(len(d.expect_restore(dumps(change), {}, None)), 1, name)
        self.assertEqual(len(d.expect_restore(dumps()[:-1], {}, None)), 1)

    def test_console_and_look_lab_checks_carry_d16(self):
        name = "D03D16BothVersionsAreKeptUntilTheSolverChooses"
        self.assertIn(f"(nameof({name}), {name})", text(LAB / "tests" / "D03DTests.cs"))
        self.assertIn('"file.log.compare", "file.document.disk", "history.copy", "palette.show_all", "session.timer.toggle", "orbit.jump", "file.layout.apply", "appearance.piece_buttons.set", "program.again", "orbit.unfinished.next", "filter.rest.set", "jumble.pose_tree", "view.mark.next" }, "the D03 draft rows differ");', text(LAB / "tests" / "D03ATests.cs"))
        lane = text(LAB / "app" / "Live" / "D03UiD.cs")
        self.assertIn("        ADocumentChangedOnDiskOffersBothVersions(host, frame, fault);\n", lane)
        self.assertIn('GD.Print("LOOKLAB_D03_DISK_CHOICE words=" + words.Count + " versions=2");', lane)


class Block6Read(unittest.TestCase):
    """The four minors of block 6's read. The behaviour is the console test's (D03DAPathHasOneSpellingAndALogOneVersion)
    and the Look Lab check's; these pin that a path has one spelling where paths are compared and written, that a
    log's three rows wait while it holds two versions, that a comparison is of two documents by their ids, and that
    the frame lets go of the layout previews it held."""

    MODEL = LAB / "app" / "Chrome" / "Model"

    def test_a_path_has_one_spelling(self):
        model = text(self.MODEL / "Documents.cs")
        self.assertIn("    private static bool SamePath(string? left, string right) => left != null && string.Equals(NormalPath(left), NormalPath(right), "
                      "StringComparison.OrdinalIgnoreCase);\n", model)
        # The read of block 7 (its minor 1): the root stays as spelled (a server's double slash, one leading slash, a
        # drive's letter), every empty part after it goes, and ".." never climbs above a root.
        self.assertIn("        string text = path.Trim().Replace('\\\\', '/');\n", model)
        # The read of the second wave's first part: a server and its share belong to the root (two held parts), so
        # ".." stops at the share, and three slashes or more are one slash and name no server.
        self.assertIn('        if (text.StartsWith("//", StringComparison.Ordinal) && !text.StartsWith("///", StringComparison.Ordinal)) { root = "//"; held = 2; }\n', model)
        self.assertIn("        else if (text.StartsWith('/')) root = \"/\";\n", model)
        self.assertIn("        else if (text.Length >= 2 && char.IsAsciiLetter(text[0]) && text[1] == ':') root = text.Length > 2 && text[2] == '/' ? text[..3] : text[..2];\n", model)
        self.assertIn('            if (part.Length == 0 || part == ".") continue;\n', model)
        self.assertIn('            if (part != "..") parts.Add(part);\n', model)
        self.assertIn('            else if (parts.Count > held && parts[^1] != "..") parts.RemoveAt(parts.Count - 1);\n', model)
        self.assertIn("            else if (!root.EndsWith('/')) parts.Add(part);\n", model)
        self.assertIn('        return parts.Count <= held ? "" : root + string.Join("/", parts);\n', model)
        self.assertNotIn('root = "//";\n', model)
        # Its minor 2: an inventory written under a raw spelling restores under the one spelling, the active
        # document's identity with it.
        restore = model[model.index("    public static DocumentSet Restore("):model.index("    public static bool Handles(string command)")]
        self.assertIn("            if (at != null && NormalPath(at) is { Length: > 0 } one && one != at)\n", restore)
        # One id twice in a hand-edited inventory: the active id names the first of the two.
        self.assertIn("            renamed.TryAdd(entry.Id, unique);\n", restore)
        self.assertNotIn("renamed[entry.Id] =", restore)
        self.assertIn("                if (id == at) id = one;\n", restore)
        self.assertIn("        set.Activate(renamed.GetValueOrDefault(saved.Active, saved.Active));\n", restore)
        # A save writes under the one spelling, and a path that names nothing is refused before it.
        write = model[model.index("    private void Write(Document doc, string path)"):]
        self.assertIn("        path = NormalPath(path);\n", write[:write.index("store.Write(")])
        self.assertIn('        SaveAsRow when NormalPath(argument!).Length == 0 => "give a path",\n', model)
        # A file is read and opened under the one spelling, and no path of a document is compared as raw text.
        self.assertIn("        if (store.Read(NormalPath(argument)) != null) return OpenRoute.Read;\n", model)
        self.assertIn("        if (store.Read(NormalPath(path)) is not { } bytes) return Named(path) is { } named ? Active = named : null;\n        path = NormalPath(path);\n", model)
        self.assertNotIn("string.Equals(doc.Path", model)
        self.assertNotIn("store.Read(argument", model)

    def test_a_log_that_holds_two_versions_waits_in_its_three_rows(self):
        choice = text(self.MODEL / "Documents.cs")
        self.assertIn('    public static string ChooseFirstOf(Document document) => document.Name + " changed on disk since the exit \u00b7 choose a version first";\n', choice)
        self.assertIn("    public const string OnDisk = DiskChoice.ChooseFirst;\n", text(self.MODEL / "LogImport.cs"))
        self.assertIn("        if (shown.DiskText != null) return DiskChoice.ChooseFirst;\n", text(self.MODEL / "LogLayout.cs"))
        compare = text(self.MODEL / "LogCompare.cs")
        self.assertIn("            if (log.DiskText != null) return DiskChoice.ChooseFirstOf(log);\n", compare)
        self.assertIn("        shown.Facts is { } a && other.Facts is { } b && shown.DiskText == null && other.DiskText == null\n", compare)

    def test_a_comparison_is_of_two_documents_by_their_ids(self):
        compare = text(self.MODEL / "LogCompare.cs")
        self.assertIn("    public string? ShownId { get; init; }\n    public string? OtherId { get; init; }\n", compare)
        self.assertIn("        shown.Id == ShownId && other.Id == OtherId && shown.Name == Shown && other.Name == Other", compare)
        self.assertIn("Entries(shown), Entries(other)) { ShownId = shown.Id, OtherId = other.Id }\n", compare)
        # Nothing else in the library or the shell makes a comparison, so none there is without its ids.
        made = "".join(text(p) for p in sorted((LAB / "app" / "Chrome").rglob("*.cs"))) + "".join(text(p) for p in sorted(PROJECT.rglob("*.cs")))
        self.assertEqual(made.count("new LogComparison("), 1)

    def test_the_frame_lets_go_of_the_previews_it_held(self):
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        setter = frame[frame.index("    public LayoutPreviews? Previews\n"):]
        setter = setter[:setter.index("\n    }\n")]
        self.assertIn("            if (ReferenceEquals(previews, value)) return;\n", setter)
        self.assertIn("previews.Changed -= KeepsChanged; previews.Rest = null; previews.Dispose(); }\n", setter)
        self.assertLess(setter.index("ReferenceEquals(previews, value)"), setter.index("previews.Dispose()"))

    def test_the_console_test_is_registered(self):
        name = "D03DAPathHasOneSpellingAndALogOneVersion"
        self.assertIn("        (nameof(%s), %s),\n" % (name, name), text(LAB / "tests" / "D03DTests.cs"))


class D18ViewDrag(unittest.TestCase):
    """D18 (ADR-D01.58; D03-E-07): a drag out of a view into the editor. The behaviour is the console test's
    (D03D18*), the Look Lab check's and the window script's; these pin the model's rule, the sticker kind of
    reference, that the frame starts the drag, that the shell follows the press before the camera and marks none of
    the drag's events handled, the driver's pointer step, the dump, the gesture's name on the view's row, the
    script with its expectation, and the framework's record."""

    def test_the_model_tells_the_two_drags_apart_by_the_press(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "ViewDrag.cs")
        self.assertIn('public const string Kind = "sticker";', model)
        self.assertIn("public const double Threshold = 3;", model)
        self.assertIn("        selectedPiece is uint selected && pressedPiece == selected && pressedSticker is uint sticker\n"
                      "            ? SixCsService.Reference(Kind, sticker.ToString(CultureInfo.InvariantCulture)) : null;", model)
        self.assertIn("        armed = ctrl ? null : reference; fromX = x; fromY = y;\n        return Armed;", model)
        self.assertIn("        if (Math.Sqrt(dx * dx + dy * dy) < Threshold) return null;", model)
        self.assertIn("        armed = null; Carrying = true; Started++; Last = carried;", model)
        # The model holds no input type, so the console tests run it.
        self.assertNotIn("using Godot;", model)
        self.assertNotIn("InputEvent", model)
        # The shell's camera keeps the same three pixels.
        self.assertIn("DragThreshold = 3", text(PROJECT / "D02" / "ShellCamera.cs"))
        editor = text(LAB / "app" / "Chrome" / "Model" / "Editor.cs")
        self.assertIn('        "sticker" => $"sticker({id})",\n', editor)
        self.assertIn('"cell" => $"cell({id})"', editor)
        widgets = text(LAB / "app" / "Chrome" / "Ui" / "ScriptWidgets.cs")
        self.assertIn('    public const string CarriedName = "ReferenceDrag";\n'
                      "    public static void Carry(Control from, string reference)\n"
                      "    {\n"
                      '        Label carried = ChromeWidgets.Text(reference, "CodeLabel"); carried.Name = CarriedName;\n'
                      "        from.ForceDrag(Variant.From(reference), carried);\n"
                      "    }\n", widgets)
        tests = text(LAB / "tests" / "D03DTests.cs")
        self.assertIn("(nameof(D03D18ADragFromTheSelectedPieceCarriesItsReference), D03D18ADragFromTheSelectedPieceCarriesItsReference),", tests)
        self.assertIn('Refuse(() => SixCsService.Reference("piece", "1"), "piece");', tests)

    def test_the_shell_follows_the_press_before_the_camera(self):
        shell = text(PROJECT / "Shell.cs")
        followed = "        var carried = D02.ShellJumble.On && _session && !menuPointer && FollowViewDrag(@event);\n"
        camera = "        var turned = !carried && D02.ShellJumble.On && (Turn(@event) | Pan(@event));\n"
        self.assertIn(followed, shell)
        self.assertIn(camera, shell)
        self.assertLess(shell.index(followed), shell.index(camera))
        # The drag's events are never marked handled: the control under the pointer takes the drop.
        self.assertNotIn("SetInputAsHandled", shell[shell.index(followed):shell.index(camera)])
        follow = shell.split("    private bool FollowViewDrag(InputEvent input)\n")[1].split("\n    /// <summary>")[0]
        self.assertNotIn("SetInputAsHandled", follow)
        # Before the chrome exists there is no frame to start the drag from: the press stays the click's, so its
        # release selects. The guard stands after the release and before the press arms.
        guard = "                if (_chrome is null) return false;\n"
        released = "                if (!button.Pressed) return _viewDrag.Release();\n"
        self.assertEqual(follow.count(guard), 1)
        self.assertLess(follow.index(released), follow.index(guard))
        self.assertLess(follow.index(guard), follow.index("_viewDrag.Press("))
        for line in (released,
                     "                var pressed = SurfacePoint(button.Position) is { } at ? D02.ShellPick.HoverAt(at) : null;\n",
                     "                return _viewDrag.Press(Magic600.Chrome.ViewDrag.Reference(D02.ShellPick.Selection?.Piece, pressed?.Piece, pressed?.Sticker),\n"
                     "                    button.CtrlPressed, button.Position.X, button.Position.Y);\n",
                     "            case InputEventMouseMotion motion when _viewDrag.Holds && (motion.ButtonMask & MouseButtonMask.Left) != 0:\n",
                     "                if (_viewDrag.Move(motion.Position.X, motion.Position.Y) is { } reference && _chrome is { } chrome)\n"
                     "                    Magic600.Chrome.ScriptDrag.Carry(chrome.Frame, reference);\n"
                     "                return true;\n"):
            self.assertIn(line, follow)
        # The hover is the one at the press's own pixel: a press no motion brought there reads none from another.
        pick = text(PROJECT / "D02" / "ShellPick.cs")
        self.assertIn("    public static Picked? HoverAt((uint X, uint Y) at) => _hover == at && !_viewMoved ? HoverAtPointer : null;\n",
                      pick)
        # A view that moved (camera, zoom or pan) voids the hover in hand and the one in flight for the press; a
        # hover asked on a later frame brings it back. The hover's own readers keep their rule.
        self.assertIn("    public static void ViewMoved()\n"
                      "    {\n"
                      "        _viewMoved = true;\n"
                      "        _askedBeforeMove = null;\n"
                      "        foreach (var asked in Pending)\n"
                      "            if (asked.HoverAt != null) _askedBeforeMove = asked.Ticket;\n"
                      "    }\n", pick)
        self.assertIn("            else if (hoverAt == _hover)\n"
                      "            {\n"
                      "                _pickedHoverAt = hoverAt;\n"
                      "                if (t != _askedBeforeMove) _viewMoved = false;\n", pick)
        self.assertIn("    public static Picked? HoverAtPointer => _pickedHoverAt == _hover ? Hover : null;\n", pick)
        self.assertEqual(pick.count("_viewMoved"), 4)
        # The shell says so where it sends each of the three, before the frame the next hover asks on. The read of
        # #516 (minor 1) named four more sends that change a view's picture: Global's view fields, Local's cap and
        # focus, Local's shape and zoom where its panes are laid, and the raw view's clip as it moves.
        # K0: Local's panes are laid in HostPanes.cs, which the shell calls before the pick's step.
        panes = text(PROJECT / "HostPanes.cs")
        self.assertEqual((shell + panes).count("D02.ShellPick.ViewMoved();\n"), 7)
        step = shell.index("D02.ShellPick.Step(library, _host)")
        for sent in ("            _camera.Dirty = false;\n            turning.Dirty = false;\n            D02.ShellPick.ViewMoved();\n",
                     "D02.ShellJumble.Zoom.Factor(view)));\n                D02.ShellPick.ViewMoved();\n",
                     "        _panSent[view] = pan;\n        D02.ShellPick.ViewMoved();\n",
                     "            _globalProjection = projection;\n            // ADR-D03 D18: the view fields changed Global's picture",
                     "cell != HostLibrary.FocusNone && !hidden));\n        D02.ShellPick.ViewMoved();\n",
                     "            SetPanes("):
            self.assertIn(sent, shell)
            self.assertLess(shell.index(sent), step)
        self.assertIn("D02.ShellJumble.Zoom.Factor(HostLibrary.Local)));\n            D02.ShellPick.ViewMoved();\n", panes)
        # The raw clip moves from the motion's own step; a hover in flight then is one asked before the move.
        self.assertIn("                HostLibrary.ProjectionStereographic, (uint)cell, h, shape.Spread));\n            D02.ShellPick.ViewMoved();\n", shell)
        # The release that ends a reference drag is no click.
        self.assertIn("case InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: false } up when !turned && !carried:", shell)
        self.assertIn("                D03.RowsD.ViewDrag = _viewDrag;\n", shell)
        self.assertIn("                    D03.RowsD.ViewDrag = null;\n", shell)
        # The view's row names the gesture, with a session open.
        lines = text(PROJECT / "D03" / "ViewLines.cs")
        self.assertIn('public static readonly string[] WithSession = { "click: select", "right click: menu", "selection drag: reference" };', lines)

    def test_the_dump_and_the_drivers_pointer_step(self):
        rows = text(PROJECT / "D03" / "RowsD.cs")
        self.assertIn("    internal static ViewDrag? ViewDrag { get; set; }\n", rows)
        self.assertIn('            line["d_view_drag"] = new SortedDictionary<string, object?>(System.StringComparer.Ordinal)\n'
                      "            {\n"
                      '                ["started"] = drag.Started, ["last"] = drag.Last, ["armed"] = drag.Armed, ["carrying"] = drag.Carrying,\n'
                      '                ["dragging"] = frame.GetViewport().GuiIsDragging(),\n'
                      "            };\n", rows)
        d = sidecar()
        self.assertEqual(set(re.findall(r'\["(\w+)"\] = (?:drag\.|frame\.GetViewport\(\)\.GuiIsDragging)', rows)), d.VIEW_DRAG_KEYS)
        # The drag's fields are beside d: D1's fields stay as they are.
        self.assertNotIn("view_drag", d.D_FIELDS)
        driver = text(PROJECT / "D02" / "ShellJumble.cs")
        for line in ('        else if (step.TryGetProperty("pointer", out var pointer))\n',
                     '            _doing = "pointer " + act;\n',
                     "                    var pointerOpening = pointerInLocal ? _frame.LocalOpening : _frame.Opening;\n",
                     '                    _doing += " at " + fx.ToString(CultureInfo.InvariantCulture) + " " + fy.ToString(CultureInfo.InvariantCulture) + (pointerInLocal ? " in local" : "");\n',
                     '                    _doing += " to " + name;\n',
                     '                    var found = _frame.FindChildren(name, "Control", true, false).OfType<Control>().FirstOrDefault(control => control.IsVisibleInTree());\n',
                     '                    else _doing += " (not found)";\n',
                     "                    var moves = _pointerHeld ? 10 : 1;\n",
                     "                        if (_pointerHeld) Input.FlushBufferedEvents();\n",
                     '                    _pointerHeld = act == "press";\n',
                     '                else _doing += " (no pointer)";\n',
                     '            else _doing += " (unknown)";\n',
                     "    private Vector2? _pointerAt;\n    private bool _pointerHeld;\n"):
            self.assertIn(line, driver)
        self.assertLess(driver.index('step.TryGetProperty("pointer", out var pointer)'), driver.index('step.TryGetProperty("click", out var click)'))

    def dumps(self, corner: bool = False) -> list[dict]:
        d = sidecar()
        selection = {"piece": 7, "sticker": 41, "slot": 41, "lattice": True, "view": 1, "revision": 0}
        hover = {"piece": 7, "sticker": 43, "slot": 43, "lattice": True, "view": 1, "revision": 0}
        reference = "sticker(43)"
        made = []
        for i, do in enumerate(d.VIEW_DRAG_STEPS):
            held = 7 <= i < 12
            lines = [["frame", "Workspace: Solve"], ["view:Global", "Global"]]
            if held:
                lines.append(["frame", reference])
            if i >= 9:
                lines.append(["frame", 'edition "6cs-1";\nlet a = ' + (reference if i >= 12 else "") + "1;"])
            made.append({
                "do": do, "sample": True, "lines": lines, "errors": {"lamp": True, "count": 0, "failures": 0},
                "camera_turns": 12 if i >= 14 else 0,
                "pick": {"selection": (selection if corner else None) if i >= 17 else selection if i >= 2 else None,
                         "hover": hover if 4 <= i < 8 else None},
                "d03": {"c_views": {"pan_steps": 0, "centre": "[pair | editor]" if i >= 8 else "pair"},
                        "d_view_drag": {"started": 1 if i >= 7 else 0, "last": reference if i >= 7 else None, "armed": i == 6,
                                        "carrying": held, "dragging": held}},
            })
        return made

    def test_the_script_and_its_expectation(self):
        import contextlib
        import io
        d = sidecar()
        script = json.loads(text(SHELL / "d02_scripts" / "d03-d-view-drag.json"))
        self.assertEqual((script["name"], script["puzzle"], script["format"], script["resolution"]),
                         (d.VIEW_DRAG, "jumble-off", "magic600-d02-script/1", "2000x1200"))

        def named(step: dict) -> str:
            if "wait_ms" in step:
                return f"wait {step['wait_ms']} ms"
            if "command" in step:
                return f"command {step['command']} {step['argument']}"
            if "click" in step:
                return "click " + " ".join(str(part) for part in step["click"])
            if "drag" in step:
                return "drag " + " ".join(str(part) for part in step["drag"])
            act = "pointer " + step["pointer"]
            return act + (" at " + " ".join(str(part) for part in step["at"]) if "at" in step else " to " + step["to"] if "to" in step else "")

        self.assertEqual(["start"] + [named(step) for step in script["steps"]], d.VIEW_DRAG_STEPS)
        self.assertIn(d.VIEW_DRAG, d.IN_SAMPLE_MODE)
        self.assertIs(d.EXPECT[d.VIEW_DRAG], d.expect_view_drag)
        # The press is on the default layout's corner sticker: the layout changes only once the drag is in hand.
        steps = d.VIEW_DRAG_STEPS
        self.assertLess(steps.index("pointer press"), steps.index("pointer move at 0.06 0.06"))
        self.assertLess(steps.index("pointer move at 0.06 0.06"), steps.index("command work.layout.set layout:script"))
        self.assertLess(steps.index("pointer move to Code"), steps.index("pointer release"))

        def expect(dumps: list[dict]) -> tuple[list[str], str]:
            said = io.StringIO()
            with contextlib.redirect_stdout(said):
                problems = d.expect_view_drag(dumps, {}, None)
            return problems, said.getvalue()

        # Good runs: the corner click in the Script layout picks nothing, or picks; neither is judged.
        problems, said = expect(self.dumps())
        self.assertEqual(problems, [])
        self.assertIn("carried sticker(43) (selected sticker 41, piece 7); the corner click in the Script layout picked nothing", said)
        problems, said = expect(self.dumps(corner=True))
        self.assertEqual(problems, [])
        self.assertIn("picked sticker 41", said)

        def broken(change) -> list[str]:
            dumps = self.dumps()
            change(dumps)
            return expect(dumps)[0]

        def drag(dumps, step):
            return dumps[step]["d03"]["d_view_drag"]

        self.assertTrue(any("the steps written were" in problem for problem in broken(lambda m: m[10].update(do="pointer move to Code (not found)"))))
        self.assertIn("the view drag's script runs outside sample mode", broken(lambda m: m[0].update(sample=False)))
        self.assertTrue(any(problem.startswith("step 4: error lamp is") for problem in broken(lambda m: m[4]["errors"].update(count=1))))
        self.assertTrue(any(problem.startswith("step 2: the drag's fields are") for problem in broken(lambda m: m[2]["d03"].pop("d_view_drag"))))
        self.assertEqual(broken(lambda m: m[3]["pick"].update(selection=None)), ["step 3: the corner click selected no sticker"])
        self.assertTrue(any(problem.startswith("step 5: the pointer at rest on the corner hovers None")
                            for problem in broken(lambda m: m[5]["pick"].update(hover=None))))
        self.assertTrue(any(problem.startswith("step 5: the pointer at rest on the corner hovers")
                            for problem in broken(lambda m: m[5]["pick"].update(hover={"piece": 8, "sticker": 50}))))
        # The press arms and starts nothing; the move starts one drag; the window holds it until the release.
        self.assertTrue(any(problem.startswith("step 6 (pointer press): the drag is") for problem in broken(lambda m: drag(m, 6).update(armed=False))))
        self.assertTrue(any(problem.startswith("step 6 (pointer press): the drag is") for problem in broken(lambda m: drag(m, 6).update(started=1))))
        self.assertTrue(any(problem.startswith("step 7 (pointer move at 0.06 0.06): the drag is") for problem in broken(lambda m: drag(m, 7).update(started=0))))
        self.assertTrue(any(problem.startswith("step 7 ") for problem in broken(lambda m: drag(m, 7).update(last="sticker(41)"))))
        self.assertTrue(any(problem.startswith("step 9 ") for problem in broken(lambda m: drag(m, 9).update(dragging=False))))
        self.assertTrue(any(problem.startswith("step 12 (pointer release): the drag is") for problem in broken(lambda m: drag(m, 12).update(dragging=True))))
        self.assertTrue(any(problem.startswith("step 15 ") for problem in broken(lambda m: drag(m, 15).update(started=2))))
        # The reference drag is not the camera's, and the selection stays.
        self.assertTrue(any("the reference drag turned the camera by 3 steps and panned by 0" in problem
                            for problem in broken(lambda m: m[8].update(camera_turns=3))))
        self.assertTrue(any("turned the camera by 0 steps and panned by 2" in problem
                            for problem in broken(lambda m: m[10]["d03"]["c_views"].update(pan_steps=2))))
        self.assertTrue(any(problem.endswith("the selection changed during the reference drag")
                            for problem in broken(lambda m: m[11]["pick"].update(selection=None))))
        # The layout and the drop.
        self.assertTrue(any(problem.startswith("step 9: the centre is 'pair', with no editor pane")
                            for problem in broken(lambda m: m[9]["d03"]["c_views"].update(centre="pair"))))
        self.assertTrue(any(problem.startswith("step 10: a text on screen holds sticker(43) before the drop")
                            for problem in broken(lambda m: m[10]["lines"].append(["frame", "let b = sticker(43);"]))))
        self.assertTrue(any(problem.startswith("step 13: after the drop 0 texts in view hold sticker(43)")
                            for problem in broken(lambda m: m[13].update(lines=m[9]["lines"]))))
        self.assertTrue(any(problem.startswith("step 12: after the drop 1 texts in view hold sticker(43), the first 2 times")
                            for problem in broken(lambda m: m[12]["lines"].__setitem__(-1, ["frame", "sticker(43)sticker(43) x"]))))
        # The camera's drag after it.
        self.assertTrue(any(problem.startswith("step 15: the left drag from the opening's centre did not turn the camera")
                            for problem in broken(lambda m: [m[i].update(camera_turns=0) for i in (14, 15, 16, 17)])))
        self.assertTrue(any(problem.startswith("step 15: the camera drag's release was taken as a click")
                            for problem in broken(lambda m: m[15]["pick"].update(selection=None))))

    def test_the_look_lab_check_and_the_frameworks_record(self):
        check = text(LAB / "app" / "Live" / "D03UiD.cs")
        self.assertIn("        AViewsDragCarriesItsReferenceToTheEditor(host, frame, fault);\n", check)
        self.assertIn("            ScriptDrag.Carry(frame, reference);\n", check)
        self.assertIn('GD.Print("LOOKLAB_D03_VIEW_DRAG carried=1 dropped=1 chars=" + reference.Length);', check)
        self.assertIn("            if (window.GuiIsDragging()) window.GuiCancelDrag();\n", check)
        c = __import__("importlib").util.spec_from_file_location("m600_d03_c_for_d18", SHELL / "d03_c.py")
        module = __import__("importlib").util.module_from_spec(c)
        c.loader.exec_module(module)
        self.assertEqual(module.LINES_POINTER[-1], "selection drag: reference")
        self.assertEqual(module.gesture_icon(module.LINES_POINTER[-1]), "gesture.drag")
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        step = framework[framework.index("**D18. A drag out of a view into the editor.**"):framework.index("At A1's size midpoints the eleven rows")]
        for words in ("ADR-D01.58; D03-E-07", "- **As built:**", "`d03-d-view-drag`", "`ViewDrag`", "`ScriptDrag.Carry`", "`d03.d_view_drag`",
                      "no new gesture is listed for the owner", "Not built"):
            self.assertIn(words, step)
        self.assertIn("| 84 | With `--d02 --sample`: set the Script layout, so the editor is beside the views", framework)


class OutsideReview(unittest.TestCase):
    """The outside review of 8 December 2026 (one round on main 9ba082e1): its findings on the shell's documents and
    views. The shell is compiled and not run here, so these pin the lines; the behaviour is the console tests'
    (D03Review*)."""

    def test_b4_a_dragged_tab_compares_its_own_log(self):
        # The review's case: the endgame log saved as other/mid.sample-log and dragged compared the first log named
        # mid.sample-log, because the drop's row carried the name and its handler looked the name up again.
        documents = text(PROJECT / "D02" / "ShellDocuments.cs")
        drag = documents[documents.index("    private static PaneDragRules TabDrag("):documents.index("    private static Document? draggedLog;")]
        self.assertRegex(drag, r"draggedLog = dragged;\s+try\s+\{\s+Run\?\.Invoke\(LogCompare\.Row, [^;]+;\s+\}\s+finally\s+\{\s+draggedLog = null;\s+\}")
        self.assertIn("            return compared == dragged.Id;\n", drag)
        self.assertIn("    private static Document? Other(DocumentSet set, string name) =>\n"
                      "        draggedLog is { } dragged && set.Documents.Contains(dragged) && string.Equals(dragged.Name, name, StringComparison.OrdinalIgnoreCase)\n"
                      "            ? dragged : set.Named(name);\n", documents)
        # Both the row's reason and its handler take the document that way, and no other line looks a log up by name.
        self.assertIn("        Document? other = Other(set, name);\n", documents)
        self.assertIn("        if (Other(set, name) is not { } other || LogCompare.Compare(shown, other) is not { } result) return;\n", documents)
        self.assertEqual(documents.count("set.Named("), 1)
        # The model's lookup is the first by path, then by id or name: the reason a name alone cannot stand for a tab.
        model = text(LAB / "app" / "Chrome" / "Model" / "Documents.cs")
        self.assertIn("        return opened.FirstOrDefault(doc => SamePath(doc.Path, name))\n", model)

    def test_b6_the_press_reads_a_hover_of_the_revision_and_the_view_it_is_in(self):
        # The review's case: hover, twist so that another piece is at the pixel, then drag before the new hover's
        # reply. The hover in hand was of the revision before, and the press carried its sticker.
        shell = text(PROJECT / "Shell.cs")
        follow = shell.split("    private bool FollowViewDrag(InputEvent input)\n")[1].split("\n    /// <summary>")[0]
        read = "                var pressed = SurfacePoint(button.Position) is { } at ? D02.ShellPick.HoverAt(at) : null;\n"
        held = ("                if (pressed is not null && (pressed.Revision != _adoptedRevision || pressed.View != ViewAt(button.Position))) "
                "pressed = null;\n")
        self.assertEqual(follow.count(held), 1)
        self.assertLess(follow.index(read), follow.index(held))
        self.assertLess(follow.index(held), follow.index("_viewDrag.Press("))
        # The pick carries both: the view it was picked in and the revision its frame drew, and the shell adopts a
        # frame's revision as it submits the frame. A grip's click holds its pick to the adopted revision the same way.
        pick = text(PROJECT / "D02" / "ShellPick.cs")
        self.assertIn("    public sealed record Picked(uint Piece, uint Sticker, uint? Slot, bool Lattice, ulong View, ulong Revision)\n", pick)
        self.assertIn("                    pick.View, pick.EngineRevision) { InPreview = pieceOnly, Seen = pieceOnly ? SeenIn(pick, alone) : null }\n", pick)
        self.assertIn("            _adoptedRevision = frame.EngineRevision;\n", shell)
        self.assertIn("            if (!D02.ShellGrip.ClickHits(pick, revision)) return false;\n", shell)

    def test_b7_a_press_under_an_open_overlay_arms_no_drag(self):
        # The review's case: a drag inside the command finder armed the reference drag of the sticker beneath it,
        # because the drag's handler stood aside only for the context menu.
        shell = text(PROJECT / "Shell.cs")
        follow = shell.split("    private bool FollowViewDrag(InputEvent input)\n")[1].split("\n    /// <summary>")[0]
        guard = "                if (_chrome.Frame.OpenOverlay != null) return false;\n"
        self.assertEqual(follow.count(guard), 1)
        # After the release (a drag in hand still ends) and the chrome's guard, before the hover is read and the press arms.
        self.assertLess(follow.index("                if (!button.Pressed) return _viewDrag.Release();\n"), follow.index(guard))
        self.assertLess(follow.index("                if (_chrome is null) return false;\n"), follow.index(guard))
        self.assertLess(follow.index(guard), follow.index("D02.ShellPick.HoverAt(at)"))
        self.assertLess(follow.index(guard), follow.index("_viewDrag.Press("))
        # The grip's click stands aside for an overlay the same way.
        self.assertIn("    private bool CanClickGrip() => _session && _chrome?.Frame.OpenOverlay == null && !_menuPointer &&", shell)

    def test_b5_a_dump_names_a_document_without_its_folder(self):
        # A saved document's id is its path, and the dump wrote the id of every tab. Each id the dump writes now goes
        # through DocumentSet.ScreenId, which names no folder.
        documents = text(PROJECT / "D02" / "ShellDocuments.cs")
        dump = documents.split("    public static void Dump(Utf8JsonWriter json)")[1]
        for line in ('json.WriteString("active", DocumentSet.ScreenId(set.Active.Id));',
                     'json.WriteString("id", DocumentSet.ScreenId(document.Id));',
                     'json.WriteString("import", imports?.Asking is { } asking ? DocumentSet.ScreenId(asking) : null);',
                     'json.WriteString("imported", imported is { } taken ? DocumentSet.ScreenId(taken) : null);',
                     'json.WriteString("compared", comparing && compared is { } other ? DocumentSet.ScreenId(other) : null);',
                     'json.WriteString("document", DocumentSet.ScreenId(set.Active.Id));'):
            self.assertIn(line, dump)
        # No id and no path of a document is written any other way.
        self.assertEqual([line for line in re.findall(r"json\.WriteString\w*\([^;]*;", dump)
                          if re.search(r"\.(?:Id|Path)\b", line) and "DocumentSet.ScreenId(" not in line], [])
        model = text(LAB / "app" / "Chrome" / "Model" / "Documents.cs")
        self.assertIn("    public static string ScreenId(string id)\n", model)
        self.assertIn("(nameof(D03ReviewB5ADumpNamesADocumentWithoutItsFolder), D03ReviewB5ADumpNamesADocumentWithoutItsFolder),",
                      text(LAB / "tests" / "D03DTests.cs"))
        # The sample's documents have no folder, so the window scripts read their ids as before.
        sys.path.insert(0, str(SHELL))
        try:
            import d03_d
        finally:
            sys.path.remove(str(SHELL))
        for name in d03_d.SAMPLE_DOCUMENTS + [d03_d.LAYOUT_LOG, d03_d.RESTORE_CHANGED, d03_d.RESTORE_OTHER]:
            self.assertNotRegex(name, r"[/\\:]")


if __name__ == "__main__":
    unittest.main()
