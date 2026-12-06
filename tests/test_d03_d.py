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
        "d03": {"d": {"workspace": workspace, "focus_mode": False, "pair_maximised": False, "status": []}},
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

    def test_rows_d_dumps_the_layout_and_handles_no_row(self):
        rows = text(PROJECT / "D03" / "RowsD.cs")
        self.assertIn("public bool Handles(string command, string? argument) => false;", rows)
        self.assertIn('line["d"] = new SortedDictionary<string, object?>', rows)
        fields = re.findall(r'\["(\w+)"\] = frame\.', rows)
        self.assertEqual(fields, ["workspace", "focus_mode", "pair_maximised"])
        # The layout fields come from the frame in Dump; status is added to the finished line (WithStatus, CS M6).
        self.assertEqual(set(fields) | {"status"}, set(sidecar().D_FIELDS))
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
        self.assertEqual(sample, {"y", "d03-d-dump"})
        for name in (p.stem for p in (SHELL / "d02_scripts").glob("d03-d-*.json")):
            self.assertIn(name, d.EXPECT)

    def test_console_and_headless_checks_carry_d1(self):
        self.assertIn("(nameof(D03DScreenWordsReadOnlyWhatIsShown), D03DScreenWordsReadOnlyWhatIsShown)",
                      text(LAB / "tests" / "D03DTests.cs"))
        ui = text(LAB / "app" / "Live" / "D03UiD.cs")
        self.assertIn("ScreenReadsOnlyWhatIsShown(host, fault);", ui)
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
        self.assertIn("SymbolInput.Expand(field.Text, field.CaretColumn)", widgets)
        fields = text(LAB / "app" / "Chrome" / "Ui" / "InspectorPanels.cs")
        begin = fields.split("public void BeginEdit(")[1].split("public string? Type(")[0]
        self.assertIn("SymbolKeys.Attach(Editor);", begin)
        # Tab is the editor's own key for a candidate; D2 adds no new key and no new word.
        self.assertIn("Keycode: Godot.Key.Tab, ShiftPressed: false, CtrlPressed: false, AltPressed: false", widgets)

    def test_console_and_headless_checks_carry_d2(self):
        self.assertIn("(nameof(D03DBackslashInputExpandsOneName), D03DBackslashInputExpandsOneName)",
                      text(LAB / "tests" / "D03DTests.cs"))
        self.assertIn("TabTakesASymbolInAField(fault);", text(LAB / "app" / "Live" / "D03UiD.cs"))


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
        self.assertIn("stream.Write(D03.RowsD.WithStatus(buffer.ToArray()));", text(PROJECT / "D02" / "ShellJumble.cs"))
        self.assertIn("public static IReadOnlyList<StatusOnScreen> Statuses(JsonNode? statusPatterns)",
                      text(LAB / "app" / "Chrome" / "Model" / "Editor.cs"))
        self.assertIn("(nameof(D03DStatusPatternsOnScreen), D03DStatusPatternsOnScreen)", text(LAB / "tests" / "D03DTests.cs"))


if __name__ == "__main__":
    unittest.main()
