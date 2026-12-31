"""ADR-D03, track C (canvas and views): the track's static pins (build framework, part 1).

Build step A0 adds this file with one pin: the track's stubs exist and are registered. The track adds its own pins here,
never to tests/test_renderer_shell.py. Standard library only.
"""
import contextlib
import io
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
TRACK = "C"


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


def played(script: dict) -> list[str]:
    """The dump names d02's player writes for a script's steps (ShellJumble's _doing)."""
    names = ["start"]
    for step in script["steps"]:
        if "wait_ms" in step:
            names.append(f"wait {step['wait_ms']} ms")
        elif "click" in step:
            names.append("click " + " ".join(f"{v:g}" for v in step["click"]) + (" in local" if step.get("in") == "local" else "")
                         + (" ctrl" if step.get("ctrl") else ""))
        elif "click_local" in step:
            names.append("local click " + " ".join(f"{v:g}" for v in step["click_local"]))
        elif "chord" in step:
            names.append("chord " + step["chord"])
        elif "hold" in step or "release" in step:
            names.append("hold " + step["hold"] if "hold" in step else "release " + step["release"])
        elif "grip_click" in step or "grip_pick" in step:
            names.append("grip click " + step["grip_click"] if "grip_click" in step else "grip pick " + step["grip_pick"])
        elif "drag" in step:
            names.append("drag " + " ".join(f"{v:g}" for v in step["drag"]) + (" in local" if step.get("in") == "local" else "")
                         + (" right" if step.get("button") == "right" else "") + (" ctrl" if step.get("ctrl") else ""))
        elif "text" in step:
            names.append("text " + step["text"])
        elif "command" in step:
            names.append("command " + step["command"] + (" " + step["argument"] if "argument" in step else ""))
        elif "click_control" in step or "hover_control" in step:
            names.append("click " + step["click_control"] if "click_control" in step else "hover " + step["hover_control"])
        else:
            names.append(f"unknown {sorted(step)}")
    return names


def imported(name: str):
    sys.path.insert(0, str(SHELL))
    try:
        return __import__(name)
    finally:
        sys.path.remove(str(SHELL))


# C10: what a view's arrow layer dumps where one end has no projection (case (e)) and no mark is drawn.
NO_ARROW = {"case": "e", "derived": False, "head": None, "mark": None, "mark_at": None, "tail": None}


class BasePick(unittest.TestCase):
    """C1 (D03-C-18, D03-C-02): the d03-c-base-pick script, its expectation on synthetic dumps, and the shell's wiring.
    The dumps themselves need the product window (the gate sitting's row 4)."""

    SCRIPT = "d03-c-base-pick"
    STICKER = 41  # a sticker of cell 0 (stickers 0 to 432)
    PIECES = list(range(1000))  # a stand-in slot_piece: sticker s is piece s

    def setUp(self):
        self.c = imported("d03_c")
        self.script = json.loads(text(SHELL / "d02_scripts" / f"{self.SCRIPT}.json"))

    def dump(self, step: str, selection=None, hover=None, target=4, anchors=None, revision=7, said=()) -> dict:
        picked = (lambda s: None if s is None else {"piece": s, "sticker": s, "slot": s, "lattice": True, "view": 1,
                                                    "revision": revision})
        sel, hov = picked(selection), picked(hover)
        cell = selection // 433 if selection is not None else 0
        if anchors is None:
            anchors = {"Global": [{"name": "target", "x": .4, "y": .6, "on_piece": False}], "Local": []}
        status = (self.c.hover_name({"piece": hover, "sticker": hover, "slot": hover}) + "  ·  J K L: twist"
                  if hover is not None else "nothing hovered")
        return {"do": step, "sample": True, "lines": [["frame", words] for words in said],
                "pick": {"selection": sel, "hover": hov, "asked": 3, "hits": 2, "misses": 1, "stale": 0, "dropped": 0},
                "local_plan": {"jumble": False, "cap": -1, "framed": cell, "by_selection": selection is not None,
                               "words": ""},
                "d03": {"c_views": {"outline": {"hover": hover, "selection": selection, "revision": revision},
                                    "target": target, "orbit": 0, "anchors": anchors,
                                    "blocks": {"Global": [{"block": "Corner block", "outlined": False, "piece": "pc0000",
                                                           "x": .3, "y": .3}], "Local": []},
                                    "block_marks": {"Global": [], "Local": [], "Library": None},
                                    "arrow": {"Global": dict(NO_ARROW), "Local": dict(NO_ARROW)},
                                    "status_lines": {"Global": status, "Local": status}}}}

    def good(self) -> list[dict]:
        s, steps = self.STICKER, self.c.BASE_PICK_STEPS
        state = {0: {}, 1: {}, 2: {"selection": s}, 3: {"selection": s}, 4: {"selection": s, "target": 5},
                 5: {"selection": s, "target": 5}, 6: {"target": 5}, 7: {"target": 5}, 8: {"selection": s, "target": 5},
                 9: {"selection": s, "target": 5}, 10: {"selection": s, "hover": 300, "target": 5},
                 11: {"selection": s, "hover": 300, "target": 5}}
        return [self.dump(step, **state[i]) for i, step in enumerate(steps)]

    def problems(self, dumps) -> list[str]:
        with contextlib.redirect_stdout(io.StringIO()):
            return self.c.expect_base_pick(dumps, {}, None, pieces=self.PIECES)

    def test_the_script_plays_the_expected_steps_in_sample_mode_on_the_base_puzzle(self):
        self.assertEqual(self.script["puzzle"], "jumble-off")
        self.assertEqual(self.script["name"], self.SCRIPT)
        self.assertEqual(played(self.script), self.c.BASE_PICK_STEPS)
        run = imported("d02_run")
        self.assertEqual(run.EXPECT[self.SCRIPT].__name__, "expect_base_pick")
        self.assertIn(self.SCRIPT, run.IN_SAMPLE_MODE)
        self.assertNotIn(self.SCRIPT, run.ON_FIXTURE)

    def test_a_good_run_passes(self):
        self.assertEqual(self.problems(self.good()), [])

    def test_e_that_only_refuses_fails(self):
        """CS minor 9: the strip's refusal alone does not pass; E must move the sample Target."""
        dumps = self.good()
        for i in range(4, len(dumps)):
            dumps[i]["d03"]["c_views"]["target"] = 4
        dumps[5]["lines"] = [["frame", self.c.NO_TARGET]]
        found = self.problems(dumps)
        self.assertTrue(any("E left the strip's Target at 4 and only refused" in problem for problem in found), found)

    def test_each_defect_is_named(self):
        cases = {
            "the corner click selected no sticker": lambda d: d[3].update(self.dump(d[3]["do"], target=5)),
            "not the sticker's home slot": lambda d: d[3]["pick"]["selection"].update(slot=9),
            "not the model's": lambda d: d[3]["pick"]["selection"].update(piece=8),
            "as selected, not the picked piece": lambda d: d[9]["d03"]["c_views"]["outline"].update(selection=None),
            "not the selected sticker's cell": lambda d: d[3]["local_plan"].update(framed=5),
            "E left the strip's Target": lambda d: [x["d03"]["c_views"].update(target=4) for x in d[4:]],
            "E changed the selection": lambda d: d[5]["pick"].update(selection=None),
            "E named a Jumble cap": lambda d: d[5].update(named=17),
            "did not clear the selection": lambda d: d[7]["d03"]["c_views"]["outline"].update(selection=41),
            "hovers no sticker": lambda d: d[11]["pick"].update(hover=None),
            "as hovered, not the hovered piece": lambda d: d[11]["d03"]["c_views"]["outline"].update(hover=2),
            "the drag changed the selection": lambda d: d[11]["pick"]["selection"].update(piece=42, sticker=42, slot=42),
            "Local's status line reads": lambda d: d[11]["d03"]["c_views"]["status_lines"].update(Local="nothing hovered"),
            "Global's status line reads": lambda d: d[11]["d03"]["c_views"]["status_lines"].update(Global="piece 1 · sticker 1"),
            "the revision moved": lambda d: d[6]["d03"]["c_views"]["outline"].update(revision=8),
            "Global draws none of the strip's anchors": lambda d: d[1]["d03"]["c_views"]["anchors"].update(Global=[]),
            "off the view": lambda d: d[3]["d03"]["c_views"]["anchors"]["Global"][0].update(x=1.5),
            "Local has no anchor layer": lambda d: d[3]["d03"]["c_views"]["anchors"].update(Local=None),
            "carries no strip anchors": lambda d: d[3]["d03"]["c_views"].pop("anchors"),
            "carries no block map": lambda d: d[3]["d03"]["c_views"].pop("blocks"),
            "carries no block marks": lambda d: d[3]["d03"]["c_views"].pop("block_marks"),
            "its block map does not draw": lambda d: d[5]["d03"]["c_views"]["block_marks"].update(
                Local=[{"block": "Corner block", "mark": "selected"}]),
            "carries no state arrow": lambda d: d[3]["d03"]["c_views"].pop("arrow"),
            "Global draws an arrow in case (e)": lambda d: d[5]["d03"]["c_views"]["arrow"]["Global"].update(
                tail={"x": .2, "y": .2}, head={"x": .4, "y": .6}),
            "Local anchors a block": lambda d: d[5]["d03"]["c_views"]["blocks"].update(
                Local=[{"block": "Corner block", "outlined": False, "piece": "pc0000", "x": .3, "y": .3}]),
            "outside sample mode": lambda d: d[2].update(sample=False),
            "Jumble on or missing": lambda d: d[2]["local_plan"].update(jumble=True),
            "stale and": lambda d: d[-1]["pick"].update(stale=1),
        }
        for words, spoil in cases.items():
            with self.subTest(words):
                dumps = self.good()
                spoil(dumps)
                found = self.problems(dumps)
                self.assertTrue(any(words in problem for problem in found), found)

    def test_local_draws_the_target_anchor_when_it_frames_the_targets_cell(self):
        """The Target's slot comes from the model (CorePlaces.Slot of the strip's orbit and Target), not from the dump."""
        self.c._RUN = imported("d02_run")
        target = 5
        slot = self.c.model_slot(0, target)
        self.assertIsInstance(slot, int)
        dump = self.dump("wait 800 ms", selection=41, target=target)
        dump["local_plan"]["framed"] = slot // 433
        found = self.c.local_anchor_problems(3, dump)
        self.assertTrue(any("does not draw the Target's anchor" in problem for problem in found), found)
        dump["d03"]["c_views"]["anchors"]["Local"] = [{"name": "target", "x": .5, "y": .5, "on_piece": False}]
        self.assertEqual(self.c.local_anchor_problems(3, dump), [])
        dump["local_plan"]["framed"] = (slot // 433 + 1) % 600  # another cell: Local need not draw it
        dump["d03"]["c_views"]["anchors"]["Local"] = []
        self.assertEqual(self.c.local_anchor_problems(3, dump), [])

    def test_the_run_says_whether_the_model_piece_check_ran(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.c.expect_base_pick(self.good(), {}, None, pieces=self.PIECES)
        self.assertIn("model piece check on", out.getvalue())
        self.assertIn('piece_check = "on" if pieces is not None else "SKIPPED (assets/model.npz unread)"', text(SHELL / "d03_c.py"))

    def test_no_target_is_the_models_own_words(self):
        self.assertIn(f'"{self.c.NO_TARGET}"', text(LAB / "app" / "Chrome" / "Model" / "Solving.cs"))

    def test_other_steps_are_refused(self):
        dumps = self.good()
        dumps[4]["do"] = "chord J"
        self.assertEqual(len(self.problems(dumps)), 1)

    def test_the_shell_dumps_the_views_pick_marks_and_anchors_and_wires_the_sample(self):
        rows = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn('line["c_views"] = views;', rows)
        for field in ('["hover"] = ShellStyle.SentHover', '["selection"] = ShellStyle.SentSelection',
                      '["revision"] = ShellStyle.SentRevision', '["target"] = state.Target',
                      'sample.Solve.GlobalAnchors', 'sample.Solve.LocalAnchors', 'places.AnchorPlaces(state, layer.Project)'):
            self.assertIn(field, rows)
        # RowsC's Dump writes nothing but its own keys.
        self.assertEqual(re.findall(r'line\["([a-z_]+)"\]', rows), ["c_views", "c_fit"])
        shell = text(PROJECT / "Shell.cs")
        self.assertEqual(shell.count("D03.RowsC.Sample = () => _chrome?.Sample;"), 1)
        self.assertIn("if (!ReferenceEquals(_chrome, made)) return;\n                    D03.RowsC.Sample = null;\n                    D03.RowsC.Frame = null;", shell)
        model = text(LAB / "app" / "Chrome" / "Model" / "CorePlaces.cs")
        self.assertIn("public IReadOnlyList<AnchorPlace> AnchorPlaces(SolvingState state, Func<int, int, (double X, double Y)?>? project)", model)
        self.assertIn('("D03CAnchorPlacesFollowTheStrip", D03CAnchorPlacesFollowTheStrip)', text(LAB / "tests" / "D03CTests.cs"))


class HopfAnchors(unittest.TestCase):
    """C2 (D03-C-12): the strip's anchors under every Global chart. The chart's numbers are the console tests'
    (D03CHopfChart*); this checks the script, its expectation on synthetic dumps and the shell's wiring."""

    SCRIPT = "d03-c-hopf-anchors"

    def setUp(self):
        self.c = imported("d03_c")
        self.script = json.loads(text(SHELL / "d02_scripts" / f"{self.SCRIPT}.json"))

    def dump(self, step: str, chart: str, target) -> dict:
        anchors = [{"name": "target", "x": target[0], "y": target[1], "on_piece": False}]
        return {"do": step, "sample": True, "lines": [],
                "d03": {"c_views": {"outline": {"hover": None, "selection": None, "revision": 3}, "chart": chart,
                                    "target": 4, "orbit": 0, "anchors": {"Global": anchors, "Local": []},
                                    "arrow": {"Global": dict(NO_ARROW), "Local": dict(NO_ARROW)}}}}

    def good(self) -> list[dict]:
        places = [("chain", (.3, .4)), ("chain", (.3, .4)), ("rings", (.3, .4)), ("rings", (.6, .2)),
                  ("rings", (.6, .2)), ("rings", (.55, .3)), ("chain", (.55, .3)), ("chain", (.35, .45))]
        return [self.dump(step, *places[i]) for i, step in enumerate(self.c.HOPF_ANCHORS_STEPS)]

    def problems(self, dumps) -> list[str]:
        with contextlib.redirect_stdout(io.StringIO()):
            return self.c.expect_hopf_anchors(dumps, {}, None)

    def test_the_script_switches_global_to_the_rings_and_back_in_sample_mode(self):
        self.assertEqual(self.script["puzzle"], "jumble-off")
        self.assertEqual(played(self.script), self.c.HOPF_ANCHORS_STEPS)
        run = imported("d02_run")
        self.assertEqual(run.EXPECT[self.SCRIPT].__name__, "expect_hopf_anchors")
        self.assertIn(self.SCRIPT, run.IN_SAMPLE_MODE)
        rows = {row["id"] for row in json.loads(text(LAB / "data" / "design" / "command-rows-d02.json"))["commands"]}
        self.assertTrue({"view.preset.global.hopf_rings", "view.preset.global.chain"} <= rows)

    def test_a_good_run_passes(self):
        self.assertEqual(self.problems(self.good()), [])

    def test_each_defect_is_named(self):
        def spoil_anchor(step, place):
            return lambda d: d[step]["d03"]["c_views"]["anchors"]["Global"][0].update(x=place[0], y=place[1])
        cases = {
            "Global draws the chain, not the rings": lambda d: d[3]["d03"]["c_views"].update(chart="chain"),
            "Global draws none of the strip's anchors": lambda d: d[3]["d03"]["c_views"]["anchors"].update(Global=[]),
            "did not follow the rings": spoil_anchor(3, (.3, .4)),
            "the drag turned the rings but not": spoil_anchor(5, (.6, .2)),
            "carries no state arrow": lambda d: d[5]["d03"]["c_views"].pop("arrow"),
            "Local has no arrow layer": lambda d: d[3]["d03"]["c_views"]["arrow"].update(Local=None),
            "the revision moved": lambda d: d[4]["d03"]["c_views"]["outline"].update(revision=4),
            "outside sample mode": lambda d: d[0].update(sample=False),
        }
        for words, spoil in cases.items():
            with self.subTest(words):
                dumps = self.good()
                spoil(dumps)
                found = self.problems(dumps)
                self.assertTrue(any(words in problem for problem in found), found)

    def test_the_shell_places_global_anchors_by_the_chart_global_draws(self):
        shell = text(PROJECT / "Shell.cs")
        wire = shell[shell.index("sample.GlobalView = "):shell.index("sample.LocalView = ")]
        self.assertNotIn("_hopf", wire)  # the anchors no longer vanish under the rings
        self.assertIn("WithHopfChart(GlobalProjection(opening, (double)g.Size.X / g.Size.Y), places)", wire)
        helper = shell[shell.index("private Magic600.Chrome.CoreView? WithHopfChart("):shell.index("private Magic600.Chrome.CoreView? LocalProjection(")]
        self.assertIn("if (D02.ShellHopf.Drawn == D02.ShellHopf.Chain) return view;", helper)
        self.assertIn("Magic600.Chrome.HopfChart.Load(D02.ShellHopf.RingsPath())", helper)
        self.assertIn("catch (Exception error) when (error is System.IO.IOException or UnauthorizedAccessException or "
                      "JsonException or System.IO.InvalidDataException)", helper)
        self.assertIn("D02.ShellHopf.Drawn == D02.ShellHopf.Sheet, Transposed(_camera.Spin)", helper)
        self.assertIn('["chart"] = ShellHopf.Drawn == ShellHopf.Rings ? "rings"', text(PROJECT / "D03" / "RowsC.cs"))

    def test_the_models_chart_uses_the_cores_numbers_as_the_grips_port_does(self):
        """The Model's chart (console-tested) and ShellGrip.Chart (the grips') are two ports of product.cpp's chart:
        their numeric constants must stay the same."""
        model = text(LAB / "app" / "Chrome" / "Model" / "CorePlaces.cs")
        model = model[model.index("public Func<int, double[], (double X, double Y, double Z)> For("):]
        grip = text(PROJECT / "D02" / "ShellGrip.cs")
        grip = grip[grip.index("internal static Func<int, double[], (double X, double Y, double Z)> Chart("):]
        grip = grip[:grip.index("public static void Dump(")]

        for value in (".6", ".68", "14.75", ".57", "9.5", ".28", "8.063", "2.62", "30", "18", "72", "180"):
            with self.subTest(value):
                pattern = rf"(?<![\w.]){re.escape(value)}f?(?![\w\d])"
                self.assertTrue(re.search(pattern, model), f"the Model's chart lacks {value}")
                self.assertTrue(re.search(pattern, grip), f"ShellGrip.Chart lacks {value}")
        self.assertIn("HopfChart.Load(Path.Combine(Root, \"tools/looklab/fixtures/hopf-rings.json\"))", text(LAB / "tests" / "D03CTests.cs"))


class StatusVisibility(unittest.TestCase):
    """C3 (D03-C-11): what a focus layer does to picks and conflicts. The core's text is pinned here; the rule that keeps
    conflicts visible is the console test D03CConflictsBreakThroughEveryFocusLayer."""

    def test_the_cores_pick_ignores_hidden_and_dimmed_pieces_and_conflicts_break_through(self):
        header = " ".join(text(ROOT / "renderer" / "core" / "include" / "sa2_interop.h").replace("*", " ").split())
        self.assertIn("Picking follows visibility: the ID pass of a frame, or of the pane under the point, uses the style "
                      "slot that frame or pane drew with, and a piece that slot hides or dims (dim_amount > 0) answers no "
                      "instance", header)
        self.assertIn("Conflict bypasses focus dim and hide in the colour pass.", header)

    def test_the_shells_focus_mask_is_the_console_tested_rule(self):
        """ShellStyle keeps its own loop (tests/test_d02_drawing.py pins it); it must stay the rule the console test
        holds in StatusPatterns.Outside."""
        style = text(PROJECT / "D02" / "ShellStyle.cs")
        focus = style[style.index("private static (InactiveMode, bool[]?) Focus("):style.index("public static void SetFocusViews(")]
        model = text(LAB / "app" / "Chrome" / "Model" / "StatusPatterns.cs")
        self.assertIn("outside[piece] = !member!(piece) && !conflict(piece);", focus)
        self.assertIn("outside[piece] = !member(piece) && !conflict(piece);", model)
        self.assertIn('("D03CConflictsBreakThroughEveryFocusLayer", D03CConflictsBreakThroughEveryFocusLayer)',
                      text(LAB / "tests" / "D03CTests.cs"))


class SampleStatus(unittest.TestCase):
    """C3 (D03-C-13, D03-P-10 part): the sample status map and the d03-c-status script. The feed's rule is the console
    test D03CSampleDraftFeedsUncheckedAndStale; this checks the data, the script, its expectation and the wiring."""

    SCRIPT = "d03-c-status"
    MAP = {"state": "wj-ia-300", "moves": [[5, 9], [7, 9, 11]], "stale": [2]}

    def setUp(self):
        self.c = imported("d03_c")
        self.script = json.loads(text(SHELL / "d02_scripts" / f"{self.SCRIPT}.json"))

    def dump(self, step: str, **patterns) -> dict:
        statuses = {name: {"source": "fed", "count": 0, "pieces": []}
                    for name in ("protected", "conflict", "unchecked_prefix", "preview", "stale")}
        for name, (source, pieces) in patterns.items():
            statuses[name] = {"source": source, "count": len(pieces), "pieces": pieces}
        return {"do": step, "sample": True, "status_patterns": {"statuses": statuses}}

    def good(self) -> list[dict]:
        shown = {4: {"preview": ("sample", [5, 7, 9, 11]), "conflict": ("sample", [])},
                 5: {"preview": ("sample", [5, 7, 9, 11])},
                 6: {"unchecked_prefix": ("sample", [5, 9]), "conflict": ("sample", [])}}
        return [self.dump(step, **shown.get(i, {})) for i, step in enumerate(self.c.STATUS_STEPS)]

    def problems(self, dumps, state="wj-ia-300") -> list[str]:
        with contextlib.redirect_stdout(io.StringIO()):
            return self.c.expect_status(dumps, {}, state, mapping=self.MAP)

    def test_the_map_is_sample_data_of_a_jumble_sample_state(self):
        mapping = self.c.sample_map()
        self.assertEqual(mapping["format"], "magic600-d03-status-sample/1")
        self.assertIs(mapping["sample"], True)
        self.assertIn("Sample data", mapping["note"])
        states = json.loads(text(LAB / "data" / "samples" / "jumble" / "states.json"))["states"]
        self.assertIn(mapping["state"], [row["state"] for row in states])
        lists = mapping["moves"] + [mapping["stale"]]
        self.assertTrue(lists and all(lists))
        for pieces in lists:
            self.assertEqual(len(set(pieces)), len(pieces))
            self.assertTrue(all(0 <= p < 177120 for p in pieces))

    def test_the_script_stages_scrubs_and_cancels_the_sample_draft_on_the_maps_state(self):
        self.assertEqual(self.script["state"], self.c.sample_map()["state"])
        self.assertNotIn("puzzle", self.script)
        self.assertEqual(played(self.script), self.c.STATUS_STEPS)
        run = imported("d02_run")
        self.assertEqual(run.EXPECT[self.SCRIPT].__name__, "expect_status")
        self.assertIn(self.SCRIPT, run.IN_SAMPLE_MODE)
        self.assertIn(self.SCRIPT, run.ON_FIXTURE)
        table = {row["id"] for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertTrue({"operation.phase.append_twist", "view.preview.scrub", "operation.preview.cancel"} <= table)

    def test_a_good_run_passes(self):
        self.assertEqual(self.problems(self.good()), [])

    def test_each_defect_is_named(self):
        cases = {
            "the preview pattern shows": lambda d: d[4]["status_patterns"]["statuses"].update(
                preview={"source": "fed", "count": 4, "pieces": [5, 7, 9, 11]}),
            "the unchecked_prefix pattern shows": lambda d: d[6]["status_patterns"]["statuses"].update(
                unchecked_prefix={"source": "sample", "count": 1, "pieces": [5]}),
            "step 6: the preview pattern is not empty": lambda d: d[6]["status_patterns"]["statuses"].update(
                preview={"source": "sample", "count": 4, "pieces": [5, 7, 9, 11]}),
            "still sourced from the sample draft": lambda d: d[8]["status_patterns"]["statuses"].update(
                conflict={"source": "sample", "count": 0, "pieces": []}),
            "outside sample mode": lambda d: d[1].update(sample=False),
        }
        for words, spoil in cases.items():
            with self.subTest(words):
                dumps = self.good()
                spoil(dumps)
                found = self.problems(dumps)
                self.assertTrue(any(words in problem for problem in found), found)
        self.assertIn("needs the wj-ia-300 session fixture", self.problems(self.good(), state="deep-2")[0])

    def test_the_shell_feeds_the_patterns_from_the_sample_draft_and_labels_them(self):
        # The logic lives in D03/StatusDraft.cs; ShellStatus keeps a few lines of wiring (the read's major 2).
        status = text(PROJECT / "D02" / "ShellStatus.cs")
        self.assertIn("D03.StatusDraft.Reset();", status)
        self.assertIn("if (repairPreview == default && D03.StatusDraft.Feed() is { } draftFeed && draftFeed != default)", status)
        self.assertIn("Encode(Marks, preview, repairPreview, sample, fromSample)", status)
        self.assertIn(': D03.StatusDraft.Source(fromSample, fed[i] is not null, i);', status)
        self.assertEqual(status.count("StatusDraft"), 3)
        self.assertNotIn("ReadSampleMap", status)
        draft = text(PROJECT / "D03" / "StatusDraft.cs")
        self.assertIn('public const string MapFile = "status-sample-map.json";', draft)
        self.assertIn('Path.Combine(Path.GetDirectoryName(ShellJumble.JumbleFolder()) ?? "", "d03", MapFile);', draft)
        feed = draft[draft.index("public static StatusPatterns.PreviewFeed? Feed()"):draft.index("public static string Source(")]
        self.assertIn("if (!ShellChrome.SampleOn", feed)
        self.assertIn("if (Map() is not { } map) return null;", feed)
        self.assertIn("return _map is { } map && map.State == ShellJumble.Bound ? map : null;", feed)
        self.assertIn("StatusPatterns.SampleFeed(map, model.Pending, model.Scrub, CorePlaces.Pieces)", feed)
        self.assertIn("catch (Exception error) when (error is IOException", feed)
        self.assertIn("fromSample && fed && pattern != StatusPatterns.Protected - 1 ? SampleSource : \"fed\"", draft)
        # Staged with the samples tree (build_shell.py copies tools/looklab/data/samples/), and no harness-only name.
        build = imported("build_shell")
        self.assertIn("shutil.copytree(SAMPLES, project / \"samples\", ignore=leave_out_harness_only)", text(SHELL / "build_shell.py"))
        self.assertFalse(build.harness_only("status-sample-map.json"))
        self.assertTrue((LAB / "data" / "samples" / "d03" / "status-sample-map.json").is_file())
        self.assertFalse((LAB / "data" / "design" / "status-sample-map.json").exists())
        # The live repair preview's rows stay with ShellPreview outside sample mode only, so scrub and cancel reach
        # the sample draft in sample mode.
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("if (sample == null && parent is Shell owner)", chrome)
        console = text(LAB / "tests" / "D03CTests.cs")
        for name in ("D03CSampleMapIsSampleDataOfABoundState", "D03CSampleDraftFeedsUncheckedAndStale"):
            self.assertIn(f'("{name}", {name})', console)

class PaneMarks(unittest.TestCase):
    """C4 (D03-F-13, D03-S-16, D03-F-20 part): the frame-wide marks on free and preview panes' heads."""

    SCRIPT = "d03-c-marks"

    def setUp(self):
        self.c = imported("d03_c")
        self.script = json.loads(text(SHELL / "d02_scripts" / f"{self.SCRIPT}.json"))

    def good(self) -> list[dict]:
        order = [self.c.PRACTICE, self.c.EXPLORE, self.c.COLOURS]  # Global's order: the session's marks, then Explore's
        dumps = []
        for i, step in enumerate(self.c.MARKS_STEPS):
            wanted = self.c.MARKS_WANTED.get(i) or self.c.MARKS_WANTED.get(i - 1 if i - 1 in self.c.MARKS_WANTED else 3, set())
            frame = [w for w in order if w in wanted]
            rows = [{"pane": "preview", "words": list(frame)}] if i >= 3 else []
            if i >= 12:
                rows.append({"pane": "document", "words": list(frame)})
            dumps.append({"do": step, "sample": True, "d03": {"c_views": {
                "outline": {"revision": 1}, "frame_marks": frame, "pane_marks": rows}}})
        return dumps

    def problems(self, dumps) -> list[str]:
        with contextlib.redirect_stdout(io.StringIO()):
            return self.c.expect_marks(dumps, {}, None)

    def test_the_script_switches_each_mark_on_with_a_preview_pane_open(self):
        self.assertEqual(self.script["puzzle"], "jumble-off")
        self.assertEqual(played(self.script), self.c.MARKS_STEPS)
        run = imported("d02_run")
        self.assertEqual(run.EXPECT[self.SCRIPT].__name__, "expect_marks")
        self.assertIn(self.SCRIPT, run.IN_SAMPLE_MODE)

    def test_the_marks_words_are_the_models_own(self):
        model = LAB / "app" / "Chrome" / "Model"
        self.assertIn(f'"{self.c.EXPLORE}"', text(model / "Explore.cs"))
        self.assertIn(f'"{self.c.PRACTICE}"', text(model / "SessionCells.cs"))
        self.assertIn(f'"{self.c.COLOURS}"', text(model / "ColourMark.cs"))

    def test_a_good_run_passes(self):
        self.assertEqual(self.problems(self.good()), [])

    def test_each_defect_is_named(self):
        cases = {
            "the preview pane's head is not shown": lambda d: d[5]["d03"]["c_views"].update(pane_marks=[]),
            "pane's head carries": lambda d: d[10]["d03"]["c_views"]["pane_marks"][0]["words"].pop(),
            "Global's frame-wide marks are": lambda d: d[14]["d03"]["c_views"]["frame_marks"].append(self.c.EXPLORE),
            "the revision moved": lambda d: d[7]["d03"]["c_views"]["outline"].update(revision=2),
            "outside sample mode": lambda d: d[2].update(sample=False),
        }
        for words, spoil in cases.items():
            with self.subTest(words):
                dumps = self.good()
                spoil(dumps)
                found = self.problems(dumps)
                self.assertTrue(any(words in problem for problem in found), found)

    def test_the_frame_draws_the_marks_on_every_free_pane_head_with_the_views_mark_control(self):
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        self.assertIn("PanelContainer chip = MarkChip(tokens, ShowLabels, new ViewMark(glyph, text, colourToken, tooltip));", frame)
        self.assertIn("PanelContainer chip = ViewFrame.MarkChip(Tokens, Labels, mark);", frame)
        self.assertIn("public static readonly IReadOnlyList<string> PaneMarkSlots = new[] { ExploreState.Slot, PracticeMark.Slot, ColourMark.Slot };", frame)
        head = frame[frame.index('var paneMarks = new HBoxContainer { Name = "PaneMarks"'):]
        self.assertLess(head.index("tabs.AddChild(paneMarks);"), head.index("tabs.AddChild(new BindingChip(active, binding));"))
        self.assertIn("Global.MarksChanged += QueuePaneMarks;", frame)
        # Without --d02 no pane head carries a mark: the flag is off by default and only the shell's D02 wiring sets it.
        self.assertIn("private bool paneMarksQueued, paneMarksShown;", frame)
        self.assertIn("        if (PaneMarksShown)\n        {\n            var paneMarks = new HBoxContainer", frame)
        self.assertEqual(text(PROJECT / "Shell.cs").count("frame.PaneMarksShown = true;"), 1)
        self.assertEqual(frame.count("Safe.Raise(MarksChanged);"), 3)  # AddMark, ClearMarks and C7's ReplaceMarks
        shell = text(PROJECT / "Shell.cs")
        self.assertEqual(shell.count("D03.RowsC.Frame = () => _chrome?.Frame;"), 1)
        rows = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn('views["frame_marks"] = frame.PaneMarks().Select(mark => mark.Words).ToArray();', rows)
        self.assertIn('frame.FindChildren("PaneMarks", "HBoxContainer", true, false)', rows)
        self.assertIn("PaneMarksRepeatGlobalsFrameWideMarks(frame, fault);", text(LAB / "app" / "Live" / "D03UiC.cs"))


class StatusLineHover(unittest.TestCase):
    """C5 (D03-F-02 part): the status line's head names the hovered sticker in both main views. The words are the
    inspector's (PieceInspection.Line); the console test D03CStatusLineNamesTheHoveredSticker holds the model."""

    def test_the_name_is_the_inspectors_line_on_the_base_terms(self):
        c = imported("d03_c")
        self.assertEqual(c.hover_name({"piece": 12, "sticker": 900, "slot": 900}), "piece 12 · sticker 900 · cell C3")
        self.assertEqual(c.hover_name({"piece": 12, "sticker": 900, "slot": None}), "piece 12 · sticker 900 · off lattice")
        inspect = text(LAB / "app" / "Chrome" / "Model" / "Inspect.cs")
        self.assertIn('?? FormattableString.Invariant($"piece {Id}")) + " · " + Named + " · " + Where;', inspect)
        self.assertIn('"cell " + CapNaming.Cell(cell) : "off lattice"', inspect)

    def test_both_views_compose_the_hover_and_the_shell_refreshes_them_on_a_pick(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "Frame.cs")
        self.assertIn("public static string PickName(uint piece, uint sticker, int? cell) => new PieceInspection(piece, sticker, cell, false, null).Line;", model)
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        self.assertIn("string? head = StatusLine.Hovered(status.Host, Hovered?.Invoke());", frame)
        self.assertIn("Global.Hovered = Local.Hovered = () => HoverName?.Invoke();", frame)
        shell = text(PROJECT / "Shell.cs")
        self.assertIn("? new Magic600.Chrome.PieceInspection(hover.Piece, hover.Sticker, hover.Cell, D02.ShellJumble.Feed.State.Mode, null) { Awaits = false }.Line : null;", shell)
        self.assertIn("D02.ShellPick.Changed += refresh;", shell)
        self.assertIn("frame.TreeExiting += () => D02.ShellPick.Changed -= refresh;", shell)
        self.assertIn('views["status_lines"]', text(PROJECT / "D03" / "RowsC.cs"))
        self.assertIn('("D03CStatusLineNamesTheHoveredSticker", D03CStatusLineNamesTheHoveredSticker)',
                      text(LAB / "tests" / "D03CTests.cs"))


class LayoutFitAndTokens(unittest.TestCase):
    """C6 (D03-G-03, D03-P-11): the art probe's three layout defects and the token lint over the shell's own C#."""

    LITERAL = re.compile(r'new\s+Color\s*\(|\bColors\.[A-Z]\w+|Color\.FromHtml|"#[0-9a-fA-F]{6}(?:[0-9a-fA-F]{2})?"')

    def setUp(self):
        self.c = imported("d03_c")

    def dumps(self, staged=(), committed=()) -> list[dict]:
        rows = []
        for i, step in enumerate(self.c.FIT_STEPS):
            fit = list(staged) if i == self.c.FIT_STAGED else list(committed) if i == self.c.FIT_COMMITTED else []
            rows.append({"do": step, "preview": {"id": 3} if i >= self.c.FIT_STAGED else {}, "d03": {"c_fit": fit}})
        return rows

    def problems(self, dumps) -> list[str]:
        with contextlib.redirect_stdout(io.StringIO()):
            return self.c.expect_fit(dumps, {}, "wj-ia-300")

    def test_the_scripts_play_the_art_probes_flow_at_both_widths(self):
        run = imported("d02_run")
        for script, size in zip(self.c.FIT, ("1280x720", "2000x1200")):
            with self.subTest(script):
                written = json.loads(text(SHELL / "d02_scripts" / f"{script}.json"))
                self.assertEqual((written["state"], written["resolution"]), ("wj-ia-300", size))
                self.assertEqual(played(written), self.c.FIT_STEPS)
                self.assertEqual(run.EXPECT[script].__name__, "expect_fit")
                self.assertIn(script, run.ON_FIXTURE)
                self.assertNotIn(script, run.IN_SAMPLE_MODE)

    def test_the_expectation_names_each_recorded_defect(self):
        """On frames like the art probe's (docs/progress/1.0/art-capacity-probe.md, 'Not the art')."""
        recorded = [
            {"group": "view:Local", "name": "Status", "text": "nothing hovered  ·  revision 4", "fault": "shortened"},
            {"group": "frame", "name": "@Label@12", "text": "Preview ready", "fault": "touches the chip's top edge"},
            {"group": "frame", "name": "@Label@40", "text": "Repair 2 at cap 150", "fault": "shortened"},
        ]
        found = self.problems(self.dumps(staged=recorded[:2], committed=recorded))
        for words in ("view:Local's status line is shortened", "the Preview ready chip's text touches its top edge",
                      "'Repair 2 at cap 150' is shortened"):
            self.assertTrue(any(words in problem for problem in found), (words, found))
        # A shortened text the design allows (ADR-D01.7) elsewhere is not one of these defects.
        allowed = [{"group": "panel:library", "name": "@Label@7", "text": "a long macro name", "fault": "shortened"}]
        self.assertEqual(self.problems(self.dumps(staged=allowed, committed=allowed)), [])
        self.assertIn("a step wrote no fit list", self.problems([dict(d, d03={}) for d in self.dumps()])[0])

    def test_the_shell_dumps_what_does_not_fit_and_names_the_status_line(self):
        rows = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn('line["c_fit"] = Overruns(shown);', rows)
        self.assertIn('found.Add(Entry(group, control, text, "shortened"));', rows)
        self.assertIn('found.Add(Entry(group, control, text, "touches the chip\'s top edge"));', rows)
        self.assertIn('public Label Status { get; } = Named(ChromeWidgets.Text("", "DimLabel", true), "Status");',
                      text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs"))
        gallery = text(LAB / "tests" / "A5GalleryTests.cs")
        self.assertIn('Directory.GetFiles(Path.Combine(Root, "renderer/shell/project"), "*.cs", SearchOption.AllDirectories)', gallery)

    def test_the_shells_own_csharp_names_tokens(self):
        """The console lint's regex (TokenLint) over renderer/shell/project, as A5GalleryPalettesIconsAndTokenLint scans it."""
        gallery = text(LAB / "app" / "Chrome" / "Model" / "Gallery.cs")
        self.assertIn(r'new\s+Color\s*\(|\bColors\.[A-Z]\w+|Color\.FromHtml|""#[0-9a-fA-F]{6}(?:[0-9a-fA-F]{2})?""', gallery)
        found = []
        for path in sorted(PROJECT.rglob("*.cs")):
            if any(part.startswith(".") for part in path.relative_to(PROJECT).parts):
                continue
            for number, line in enumerate(text(path).split("\n"), 1):
                code = line.split("//", 1)[0]
                if self.LITERAL.search(code) and "(float)c.R" not in code:
                    found.append(f"{path.relative_to(ROOT).as_posix()}:{number}: {code.strip()}")
        self.assertEqual(found, [])


    def test_the_status_line_wraps_on_its_own_row_and_the_echo_names_tokens(self):
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        footer = frame[frame.index("// ADR-D03 C6 (D03-G-03): the status line"):frame.index("Marks.Position = ")]
        self.assertIn("Status.AutowrapMode = TextServer.AutowrapMode.WordSmart;", footer)
        self.assertIn("Status.TextOverrunBehavior = TextServer.OverrunBehavior.NoTrimming;", footer)
        self.assertIn("statusRow.AddChild(Status); lines.AddChild(statusRow);", footer)
        self.assertIn('row.AddChild(ChromeWidgets.Text(name, "AccentLabel")); row.AddChild(Tools);', footer)

    def test_the_echo_looks_as_before_in_every_mode_and_names_its_colours(self):
        """The read's major 1: with D02 off (bare or with the chrome) the echo is exactly as before: a backdrop of
        Color(0, 0, 0, 0.75f) and Colors.White text; its colours are named (EchoColours) and the lint still covers Shell.cs."""
        model = text(LAB / "app" / "Chrome" / "Model" / "Frame.cs")
        self.assertIn("Backdrop => (new Rgb(0, 0, 0), 0.75f),", model)
        self.assertIn("Text => (new Rgb(1, 1, 1), 1f),", model)
        shell = text(PROJECT / "Shell.cs")
        echo = shell[shell.index("private void CreateEcho()"):shell.index("private string EchoText()")]
        self.assertIn("BgColor = EchoColour(Magic600.Chrome.EchoColours.Backdrop)", echo)
        self.assertIn('_echo.AddThemeColorOverride("font_color", EchoColour(Magic600.Chrome.EchoColours.Text));', echo)
        self.assertIn("return new Color((float)c.R, (float)c.G, (float)c.B, alpha);", echo)
        self.assertNotIn("StyleEcho", shell)  # no restyle by the chrome's theme, with D02 on or off
        self.assertIn("ShellEchoKeepsItsColours", text(LAB / "tests" / "D03CTests.cs"))
        self.assertIn(r'Path.Combine(Root, "renderer/shell/project"), "*.cs", SearchOption.AllDirectories', text(LAB / "tests" / "A5GalleryTests.cs"))

class CameraLink(unittest.TestCase):
    """C7 (D03-C-04 part): the draft row camera.link, with no key, switches the link the shell already has."""

    def test_the_row_is_a_draft_with_no_key_and_the_marks_words(self):
        rows = json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"]
        row = next(r for r in rows if r["id"] == "camera.link")
        self.assertNotIn("key", row)
        self.assertNotIn("keys", row)
        table = {r["id"] for r in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertNotIn("camera.link", table)
        keymap = text(LAB / "data" / "design" / "keymap.json")
        self.assertNotIn('"camera.link"', keymap)

    def test_rows_c_carries_it_and_changes_only_the_link_and_its_mark(self):
        rows = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn("command == ViewLink.Row || command == LocalPlans.DefaultRow || command == ViewPresets.RadialRow || (command == ResidualsView.Row && Sample?.Invoke() != null)\n", rows)
        self.assertIn("ViewLink.Row => ViewLink.ArgumentReason(argument),", rows)
        execute = rows[rows.index("public void Execute("):rows.index("public void Dump(")]
        self.assertIn("ShellLocal.Linked = linked;", execute)
        self.assertIn("view.ReplaceMarks(ViewLink.Glyph, shown);", execute)
        # C24: where the mark takes a click its tooltip says so; the frame's line says the link alone.
        self.assertIn("ViewLink.Of(linked, frame.PressMarks.Contains(ViewLink.Glyph)) is not { } mark) return;", execute)
        self.assertIn("frame.Say(ViewLink.Of(linked)!.Tip);", execute)
        for forbidden in ("Session", "Commit", "Twist", "Execute(", "HostLibrary"):
            self.assertNotIn(forbidden, execute.split("{", 1)[1])
        constructor = re.findall(r"public RowsC\(", rows)
        self.assertEqual(constructor, [])  # the constructor does nothing (IShellRows' remarks)
        self.assertIn('("D03CCameraLinkRowSwitchesTheLink", D03CCameraLinkRowSwitchesTheLink)', text(LAB / "tests" / "D03CTests.cs"))
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        replace = frame[frame.index("public bool ReplaceMarks(string glyph, ViewMark? with)"):frame.index("// ADR-D03 C4: the marks this frame shows now")]
        self.assertIn("Marks.MoveChild(chip, Math.Min(place, Marks.GetChildCount() - 1));", replace)  # in place
        self.assertIn("added.Insert(Math.Min(at, added.Count), (chip, with));", replace)


class GodotConstants(unittest.TestCase):
    """CS9135: a Godot StringName (a control's Name, ThemeTypeVariation) is no compile-time constant, so a property
    pattern, a case label or a default parameter cannot use a string for it. Track C's C# compares it instead."""

    TRACK_FILES = ("renderer/shell/project/Shell.cs", "renderer/shell/project/D03/RowsC.cs",
                   "renderer/shell/project/D02/ShellPick.cs", "renderer/shell/project/D02/ShellStatus.cs",
                   "renderer/shell/project/D02/ShellStyle.cs", "renderer/shell/project/D02/ShellLocal.cs",
                   "renderer/shell/project/D02/ShellExplore.cs", "tools/looklab/app/Chrome/Ui/ChromeFrame.cs",
                   "tools/looklab/app/Chrome/Ui/BindingChip.cs", "tools/looklab/app/Live/D03UiC.cs")
    PATTERN = re.compile(r'\b(?:ThemeTypeVariation|Name)\s*:\s*"|case\s+"[^"]*"\s+when\s+\w+\.Name\b')

    def found(self, source: str) -> list[str]:
        return [line.strip() for line in source.split("\n") if self.PATTERN.search(line.split("//", 1)[0])]

    def test_no_stringname_is_pattern_matched_against_a_string(self):
        for path in self.TRACK_FILES:
            with self.subTest(path):
                self.assertEqual(self.found(text(ROOT / path)), [])

    def test_the_pin_catches_the_build_error_of_4db2ede0(self):
        broken = ('float top = control.GetParent() is PanelContainer { ThemeTypeVariation: "Chip" } ? control.Position.Y\n'
                  '    : control.GetParent() is HBoxContainer row && row.GetParent() is PanelContainer { ThemeTypeVariation: "Chip" } ? 1 : 2;')
        self.assertEqual(len(self.found(broken)), 2)


class DumpHoldsOnlyWhatIsDrawn(unittest.TestCase):
    """CS, Fable's M3: a dump holds only what is on screen. The anchor layer (Chrome/Ui/SolvingSurface.cs, AnchorLayer)
    draws each anchor's glyph (its name), at its place, larger when it sits on a piece; it draws no number, and the pick
    inspector strip is off in sample mode. So an anchor's dump fields are exactly name, x, y and on_piece."""

    def test_rows_c_dumps_only_the_anchor_fields_the_layer_draws(self):
        """Every key the Anchors block writes, whatever its value, is one the expectation accepts (ANCHOR_DRAWN, written
        once, in d03_c.py), and every one of those is written."""
        c = imported("d03_c")
        self.assertEqual(c.ANCHOR_DRAWN, {"name", "x", "y", "on_piece"})
        rows = text(PROJECT / "D03" / "RowsC.cs")
        anchors = rows[rows.index("private static object?[]? Anchors("):]
        anchors = anchors[:anchors.index("}).ToArray();")]
        self.assertEqual(set(re.findall(r'\["([a-z_]+)"\]\s*=', anchors)), c.ANCHOR_DRAWN)
        self.assertNotIn("Slot", anchors)

    def test_the_expectation_refuses_an_anchor_field_nothing_draws(self):
        c = imported("d03_c")
        dump = {"d03": {"c_views": {"anchors": {
            "Global": [{"name": "target", "x": .4, "y": .6, "on_piece": False, "slot": 1299}], "Local": []}}}}
        found = c.anchor_problems(1, dump)
        self.assertTrue(any("not drawn" in problem for problem in found), found)
        drawn = {"d03": {"c_views": {"anchors": {
            "Global": [{"name": "target", "x": .4, "y": .6, "on_piece": False}], "Local": []}}}}
        self.assertEqual(c.anchor_problems(1, drawn), [])


class ResidualsRow(unittest.TestCase):
    """The reduced run's finding: view.residuals, which the LV3 card names, answered "not in this build yet" in sample
    mode. It opens the working orbit's rail cell in place, which shows the orbit's exact residual classes and its
    unfinished positions (Chrome/Ui/OrbitRail.cs, Expand and Expansion); an argument names another orbit."""

    def test_the_lv3_card_names_the_row(self):
        levels = text(LAB / "data" / "learn" / "levels.json")
        self.assertIn("view.residuals", levels)

    def test_rows_c_carries_it_in_sample_mode(self):
        rows = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn("ResidualsView.Row", rows)
        execute = rows[rows.index("public void Execute("):rows.index("public void Dump(")]
        self.assertIn("rail.Expand(orbit);", execute)

    def test_the_script_opens_the_working_orbits_cell(self):
        c = imported("d03_c")
        self.assertIn("d03-c-residuals", c.EXPECT)
        self.assertIn("d03-c-residuals", c.IN_SAMPLE_MODE)


    def dumps(self, working=3) -> list[dict]:
        c = imported("d03_c")
        opened = {0: None, 1: None, 2: working, 3: working, 4: 7, 5: 7, 6: 7, 7: 7}
        rows = []
        for i, step in enumerate(c.RESIDUALS_STEPS):
            shown = opened[i]
            words = [["frame", f"O{shown:02d} · triad · 120 pieces · stage 4 of 35"]] if shown is not None else []
            if i == 7:
                words.append(["frame", "View residuals: " + c.NO_ORBIT])
            rows.append({"do": step, "sample": True, "lines": words, "d03": {"c_views": {
                "outline": {"revision": 2}, "orbit": working, "rail_expanded": shown}}})
        return rows

    def problems(self, dumps) -> list[str]:
        return imported("d03_c").expect_residuals(dumps, {}, None)

    def test_a_good_run_passes_and_each_defect_is_named(self):
        self.assertEqual(self.problems(self.dumps()), [])
        cases = {
            "the rail cell open is None, not orbit 3": lambda d: d[3]["d03"]["c_views"].update(rail_expanded=None),
            "orbit O07's cell is not on screen": lambda d: d[5].update(lines=[]),
            "O99 was not refused": lambda d: d[7].update(lines=[["frame", "O07 · triad"]]),
            "a rail cell is open before the row ran": lambda d: d[1]["d03"]["c_views"].update(rail_expanded=3),
        }
        for words, spoil in cases.items():
            with self.subTest(words):
                dumps = self.dumps()
                spoil(dumps)
                found = self.problems(dumps)
                self.assertTrue(any(words in problem for problem in found), found)

    def test_the_script_and_the_words(self):
        c = imported("d03_c")
        self.assertEqual(played(json.loads(text(SHELL / "d02_scripts" / "d03-c-residuals.json"))), c.RESIDUALS_STEPS)
        solving = text(LAB / "app" / "Chrome" / "Model" / "Solving.cs")
        self.assertIn(f'"{c.NO_ORBIT}"', solving)
        self.assertIn(f'public const string NoOrbit = "{c.NO_ORBIT}";', text(LAB / "app" / "Chrome" / "Model" / "Frame.cs"))
        rows = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn("command == ViewLink.Row || command == LocalPlans.DefaultRow || command == ViewPresets.RadialRow || (command == ResidualsView.Row && Sample?.Invoke() != null)\n", rows)
        self.assertIn('views["rail_expanded"] = sample.Solve.Rail.Expanded;', rows)
        self.assertIn('("D03CResidualsRowOpensTheOrbitsCell", D03CResidualsRowOpensTheOrbitsCell)', text(LAB / "tests" / "D03CTests.cs"))
        run = imported("d02_run")
        self.assertIn("d03-c-residuals", run.IN_SAMPLE_MODE)


class C8BlockMap(unittest.TestCase):
    """Part 2, C8 (ADR-D03.21, .27; T3-Q1 (A), T2-Q5 (1); D03-C-14, the view half): the strip is a column at the seam
    by default, and each view draws the block map of B10's sets as a chrome layer of ADR-D01.77's placeholders. The
    core's outline channel has no free entry, so no sticker is outlined (ADR-D03 section 9, item 4; PHS.52)."""

    def test_the_strip_is_a_column_at_the_seam_by_default(self):
        self.assertIn('public string PairArrangement { get; private set; } = "side";', text(LAB / "app" / "Chrome" / "Model" / "Frame.cs"))
        surface = text(LAB / "app" / "Chrome" / "Ui" / "SolvingSurface.cs")
        self.assertIn("private bool vertical = true;", surface)
        self.assertIn("(seam as IPairSeam)?.Arrange(side);", text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs"))
        shipped = json.loads(text(LAB / "data" / "design" / "workspaces.json"))["workspaces"]
        self.assertEqual(shipped[0]["arrangement"]["pair"]["arrangement"], "side")

    def test_the_block_map_is_a_model_of_marks_and_a_layer_that_draws_them(self):
        self.assertIn('("D03C8TheBlockMapInTheViews", D03C8TheBlockMapInTheViews)', text(LAB / "tests" / "D03CTests.cs"))
        places = text(LAB / "app" / "Chrome" / "Model" / "BlockPlaces.cs")
        for needs in ("public sealed record BlockMark(string Block, BlockKind Kind, bool Outlined, int Piece, double X, double Y);",
                      "public static IReadOnlyList<BlockMark> Of(BlockMap map, SolvingState state, Func<int, int, (double X, double Y)?>? project)",
                      "public static int Where(SolvingState state, int orbit, int piece)",
                      'kind == BlockKind.Home ? "block.outline.home" : "block.outline.referenced"'):
            self.assertIn(needs, places)
        # The model of the blocks still reads no state (B10): the places are a file of their own.
        self.assertNotIn("SolvingState", text(LAB / "app" / "Chrome" / "Model" / "Blocks.cs"))
        layer = text(LAB / "app" / "Chrome" / "Ui" / "BlockLayer.cs")
        self.assertIn("public sealed partial class BlockLayer : Control", layer)
        self.assertIn("InstrumentGlyphs.Outline(this, ", layer)
        self.assertIn("InstrumentGlyphs.Anchor(this, ", layer)
        self.assertIn("MouseFilter = MouseFilterEnum.Ignore;", layer)
        # The anchor glyph is the outline's own placeholder square: no role is added to the frozen design system.
        glyphs = text(LAB / "app" / "Chrome" / "Ui" / "InstrumentGlyphs.cs")
        self.assertIn("public static bool Anchor(CanvasItem on, Vector2 at, string role, TokenSet tokens)", glyphs)
        self.assertNotIn("block.anchor", text(LAB / "data" / "design" / "system.json"))

    def test_only_the_shell_turns_the_block_map_on(self):
        solve = text(LAB / "app" / "Live" / "LabSolve.cs")
        self.assertIn("public BlockSet Blocks { get; }", solve)
        self.assertIn("public bool DrawsBlocks", solve)
        self.assertIn("Blocks.Global(Blocks.Active(Library.Selected, Demo.State.Orbit))", solve)
        attach = solve[solve.index("private void Attach()"):]
        attach = attach[:attach.index("Line.Refresh();")]
        # The block layers lie under the strip's anchors, so an anchor stays readable on a block.
        self.assertLess(attach.index("frame.Global.Slot.AddChild(GlobalBlocks);"), attach.index("frame.Global.Slot.AddChild(GlobalAnchors);"))
        self.assertIn("Visible = DrawsBlocks", attach)
        chrome = text(PROJECT / "ShellChrome.cs")
        on = chrome.index("if (ShellJumble.On && sample != null)")
        self.assertIn("sample.Solve.DrawsBlocks = true;", chrome[on:on + 2400])
        every = "".join(text(path) for path in (LAB / "app").rglob("*.cs"))
        self.assertNotIn("DrawsBlocks = true", every)

    def test_the_dump_holds_only_what_the_block_layer_draws(self):
        c = imported("d03_c")
        self.assertEqual(c.BLOCK_DRAWN, {"block", "outlined", "piece", "x", "y"})
        rows = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn('views["blocks"] = ', rows)
        blocks = rows[rows.index("private static object?[]? Blocks("):]
        blocks = blocks[:blocks.index("}).ToArray();")]
        self.assertEqual(set(re.findall(r'\["([a-z_]+)"\]\s*=', blocks)), c.BLOCK_DRAWN)

    def test_the_run_checks_the_block_map_each_view_draws(self):
        c = imported("d03_c")

        def dump(**views):
            return {"d03": {"c_views": {"blocks": views}}}

        corner = {"block": "Corner block", "outlined": False, "piece": "pc0000", "x": .4, "y": .6}
        good = dump(Global=[corner], Local=[dict(corner, outlined=True), dict(corner, outlined=True, piece="pc0001", x=.5)])
        self.assertEqual(c.block_problems(1, good), [])
        self.assertEqual(c.block_problems(1, dump(Global=[], Local=[])), [])
        cases = {
            "carries no block map": {"d03": {"c_views": {}}},
            "Local has no block layer": dump(Global=[], Local=None),
            "Local anchors a block": dump(Global=[], Local=[corner]),
            "Global outlines more than the active block": dump(Global=[dict(corner, outlined=True), dict(corner, outlined=True, block="Edge block")], Local=[]),
            "marks a block twice": dump(Global=[corner, dict(corner, piece="pc0001")], Local=[]),
            "off the view": dump(Global=[dict(corner, x=1.5)], Local=[]),
            "not drawn on screen": dump(Global=[dict(corner, slot=7)], Local=[]),
        }
        for words, spoiled in cases.items():
            with self.subTest(words):
                found = c.block_problems(1, spoiled)
                self.assertTrue(any(words in problem for problem in found), found)
        # The base-pick run checks it at every step it checks the strip's anchors.
        sidecar = text(SHELL / "d03_c.py")
        self.assertEqual(sidecar.count("problems += block_problems(step, dumps[step])"), 1)



class C9StateArrow(unittest.TestCase):
    """C9 (ADR-D03.24 to .26; T2-K2 (o)): the state arrow's six cases as a model, with L_min, the band and its memory
    and the overlap mark's depth sign. The behaviour is the console tests' (D03C9*); these pin the model's shape, the
    placement's two new answers and that nothing here reads the residual. C10 draws it."""

    def test_the_model_is_six_cases_from_the_tuple_and_two_points(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "StateArrow.cs")
        self.assertIn("public enum ArrowCase { AtTarget, Apart, Overlapping, OutsidePane, NoProjection, NoRelation }", model)
        self.assertIn("public enum PlaceKind { None, Outside, Placed }", model)
        self.assertIn("public readonly record struct SeenPoint(PlaceKind Kind, double X, double Y, double Depth)", model)
        self.assertIn("public static ArrowDrawing Of(SolvingState state, bool undefined, SeenPoint wanted, SeenPoint target, ArrowMetrics metrics, ArrowMemory? memory = null)", model)
        self.assertIn("public const double Band = 1.25, DepthMargin = .08;", model)
        # The marks are the ADR's instruments, by name.
        adr = text(ROOT / "docs" / "architecture" / "1.0" / "design" / "adr" / "ADR-D03-canvas-ui-ux.md")
        self.assertIn("`mark.overlap.{unsigned, toward, away}`; `mark.outside.{directed, undirected}` (ADR-D03.25)", adr)
        for mark in ("arrow.state", "mark.overlap.unsigned", "mark.overlap.toward", "mark.overlap.away", "mark.outside.directed", "mark.outside.undirected"):
            self.assertIn(f'"{mark}"', model)
        # A view in (c) returns to (b) only above the band; without two placed ends the memory is left alone.
        self.assertIn("bool overlapping = memory is { Overlapping: true } ? !(length > metrics.MinLength * metrics.Band) : length < metrics.MinLength;", model)
        self.assertEqual(model.count("memory?.Enter("), 1)
        # The memory is for one committed revision, one chart and one pane.
        self.assertIn("public void At(int revision, string chart, string pane)", model)

    def test_no_case_reads_the_residual_and_the_drawing_has_no_length(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "StateArrow.cs")
        for word in ("Residual", "NotHome", "WrongBuffer", "Unfinished", "Orientation", "Displaced"):
            self.assertNotIn(word, model)
        drawing = next(line for line in model.splitlines() if line.startswith("public sealed record ArrowDrawing("))
        self.assertEqual(drawing, "public sealed record ArrowDrawing(ArrowCase Case, (double X, double Y)? Tail, (double X, double Y)? Head, string? Mark, (double X, double Y)? MarkAt, bool Derived)")

    def test_the_placement_tells_outside_from_no_projection_and_keeps_the_anchors_places(self):
        places = text(LAB / "app" / "Chrome" / "Model" / "CorePlaces.cs")
        self.assertIn("public (double X, double Y)? Place(int slot, CoreView view) => In(Look(slot, view).Point);", places)
        self.assertIn("private static (double X, double Y)? In(SeenPoint point) => point.Placed ? (point.X, point.Y) : null;", places)
        self.assertIn("public SeenPoint Seen(int slot, CoreView view)", places)
        self.assertIn("return pastEye ? SeenPoint.None : point;", places)
        self.assertIn("public Func<int, int, SeenPoint> Seer(Func<CoreView?> view) =>", places)
        self.assertIn("return new SeenPoint(Math.Abs(x) > 1 || Math.Abs(y) > 1 ? PlaceKind.Outside : PlaceKind.Placed, (x + 1) / 2, (1 - y) / 2, z);", places)
        self.assertIn("bool pastEye = !view.Orthographic && w[3] >= view.D4;", places)
        self.assertNotIn("Clip(", places)

    def test_the_console_tests_are_registered(self):
        tests = text(LAB / "tests" / "D03CTests.cs")
        for name in ("D03C9TheSixCases", "D03C9TheBandAndItsMemory", "D03C9NoCaseReadsTheResidual", "D03C9NoArrowWhereTheStripShowsUndefined",
                     "D03C9PlacesTellOutsideFromNoProjection"):
            self.assertEqual(tests.count(name), 3, name)


class C10StateArrowDrawn(unittest.TestCase):
    """C10 (ADR-D03.24, .25; T2-K2 (o); D03-C-15, part): each main view draws the case C9 gives. The drawing is the
    d03-ui lane's and the window's; these pin the layer, its place between the block map and the anchors, that only
    the shell turns it on, what the dump carries, and the expectation that judges a run's dumps."""

    def test_the_layer_draws_the_models_case_and_takes_no_input(self):
        layer = text(LAB / "app" / "Chrome" / "Ui" / "ArrowLayer.cs")
        self.assertIn("public sealed partial class ArrowLayer : Control", layer)
        self.assertIn("public ArrowLayer(Func<TokenSet> tokens, Func<ArrowDrawing?> drawing, Func<Rect2>? pane = null)", layer)
        self.assertIn("MouseFilter = MouseFilterEnum.Ignore;", layer)
        # L_min reads the density and nothing of the state.
        self.assertIn("public static float MinLength(TokenSet tokens) => GripMarks.Radius(tokens) * 4f;", layer)
        # A change of case is a cut: nothing is animated between two cases.
        for word in ("Tween", "Lerp", "Animation", "Residual"):
            self.assertNotIn(word, layer)
        # The marks are the art hooks list's placeholders, in the arrow's own role colour.
        glyphs = text(LAB / "app" / "Chrome" / "Ui" / "InstrumentGlyphs.cs")
        self.assertIn("public static bool State(CanvasItem on, Vector2 tail, Vector2 head, bool derived, bool square, TokenSet tokens)", glyphs)
        self.assertIn("public static void Overlap(CanvasItem on, Vector2 at, int sign, TokenSet tokens)", glyphs)
        self.assertIn("public static void Outside(CanvasItem on, Vector2 at, Vector2? outward, TokenSet tokens)", glyphs)
        self.assertEqual(glyphs.count("tokens.C(StateArrow.Instrument)"), 2)
        hooks = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-art-hooks.md")
        self.assertIn("A ring at the Target's anchor; a dot inside it for \"toward\", a cross for \"away\"", hooks)
        self.assertIn("A short bar on the pane's edge; with a chevron when the direction is known", hooks)
        model = text(LAB / "app" / "Chrome" / "Model" / "StateArrow.cs")
        self.assertIn("public static int? OverlapSign(string? mark) => mark switch { OverlapUnsigned => 0, OverlapToward => 1, OverlapAway => -1, _ => null };", model)
        self.assertIn("public static bool? OutsideHasDirection(string? mark) => mark switch { OutsideDirected => true, OutsideUndirected => false, _ => null };", model)

    def test_the_arrow_lies_over_the_block_map_and_under_the_anchors(self):
        solve = text(LAB / "app" / "Live" / "LabSolve.cs")
        attach = solve[solve.index("private void Attach()"):]
        attach = attach[:attach.index("Line.Refresh();")]
        blocks, arrow, anchors = (attach.index(f"frame.Global.Slot.AddChild({name});") for name in ("GlobalBlocks", "GlobalArrow", "GlobalAnchors"))
        self.assertLess(blocks, arrow)
        self.assertLess(arrow, anchors)
        self.assertIn("{ Visible = globalArrow != null }", attach)
        self.assertIn("{ Visible = localArrow != null }", attach)
        # The memory of case (c) is for the committed revision, the view's chart and its pane's size, and the strip's
        # own switch says where no arrow is drawn.
        self.assertIn('memory.At(state.Revision, view.Chart(), FormattableString.Invariant($"{size.X:0}x{size.Y:0}"));', solve)
        self.assertIn("return StateArrow.Of(state, Strip.Undefined, End(state.WantedAt), End(state.Target), new ArrowMetrics(size.X, size.Y, ArrowLayer.MinLength(frame.Tokens)), memory);", solve)

    def test_only_the_shell_turns_the_arrow_on_and_each_view_has_its_own_points(self):
        mount = text(LAB / "app" / "Live" / "SampleMount.cs")
        draw = mount[mount.index("public void DrawArrows(Func<string> globalChart)"):]
        draw = draw[:draw.index("\n    }\n") + 1]
        self.assertIn("if (Places is not { } places) return;", draw)
        self.assertIn("places.Seer(Global)", draw)
        self.assertIn("places.Seer(() => LocalView?.Invoke())", draw)
        # Local's arrow is laid in the opening the core draws Local in, as Local's anchors are.
        self.assertIn("frame.LocalOpening.Position - frame.Local.Slot.GetGlobalRect().Position, frame.LocalOpening.Size", draw)
        chrome = text(PROJECT / "ShellChrome.cs")
        on = chrome.index("if (ShellJumble.On && sample != null)")
        self.assertIn("sample.DrawArrows(() => ShellHopf.Drawn == ShellHopf.Rings ?", chrome[on:on + 3600])
        every = "".join(text(path) for path in (LAB / "app").rglob("*.cs"))
        self.assertNotIn("sample.DrawArrows(", every)
        # Look Lab's own frame describes no view: besides the mount, only the d03-ui check of the layer does.
        callers = {path.name for path in (LAB / "app").rglob("*.cs") if ".DrawArrows(" in text(path)}
        self.assertEqual(callers, {"SampleMount.cs", "D03UiC.cs"})

    def test_the_dump_holds_only_what_the_arrow_layer_draws(self):
        c = imported("d03_c")
        self.assertEqual(c.ARROW_DRAWN, {"case", "derived", "head", "mark", "mark_at", "tail"})
        rows = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn('views["arrow"] = ', rows)
        arrow = rows[rows.index("private static object? Arrow(ArrowLayer? layer)"):]
        arrow = arrow[:arrow.index("};")]
        self.assertEqual(set(re.findall(r'\["([a-z_]+)"\]\s*=', arrow)), c.ARROW_DRAWN)
        # No length leaves the model as a value (ADR-D03.26).
        self.assertNotIn("Length", arrow)
        # The marks a case may carry are the model's names.
        model = text(LAB / "app" / "Chrome" / "Model" / "StateArrow.cs")
        for marks in c.ARROW_MARKS.values():
            for mark in marks - {None}:
                self.assertIn(f'"{mark}"', model)
        self.assertEqual(sorted(c.ARROW_MARKS), ["a", "b", "c", "d", "e", "f"])
        self.assertIn("public static string Letter(ArrowCase found) => ((char)('a' + (int)found)).ToString();", model)

    def test_the_run_checks_the_arrow_each_view_draws(self):
        c = imported("d03_c")
        wanted, target = {"name": "wanted", "x": .25, "y": .5}, {"name": "target", "x": .75, "y": .5}
        at = lambda anchor: {"x": anchor["x"], "y": anchor["y"]}

        def arrow(case, tail=None, head=None, mark=None, mark_at=None, **more):
            return dict({"case": case, "derived": False, "head": head, "mark": mark, "mark_at": mark_at, "tail": tail}, **more)

        def dump(Global, Local, global_anchors=(wanted, target), local_anchors=(target,)):
            return {"d03": {"c_views": {"arrow": {"Global": Global, "Local": Local},
                                        "anchors": {"Global": list(global_anchors), "Local": list(local_anchors)}}}}

        apart, nothing = arrow("b", at(wanted), at(target)), arrow("e")
        edge = {"x": 1.0, "y": .5}
        good = [
            dump(apart, nothing),
            dump(arrow("c", mark="mark.overlap.toward", mark_at=at(target)), arrow("e", mark="mark.outside.undirected", mark_at=at(target))),
            dump(arrow("a"), arrow("f"), global_anchors=(target,), local_anchors=()),
            dump(arrow("d", at(target), edge, "mark.outside.directed", edge), arrow("d"), global_anchors=(target,)),
        ]
        for n, fine in enumerate(good):
            self.assertEqual(c.arrow_problems(1, fine), [], n)
        cases = {
            "carries no state arrow": {"d03": {"c_views": {}}},
            "Local has no arrow layer": dump(apart, None),
            "not drawn on screen": dump(dict(apart, length=31.5), nothing),
            "not one of (a) to (f)": dump(arrow("g"), nothing),
            "in case (b) carries the mark": dump(dict(apart, mark="mark.overlap.unsigned", mark_at=at(target)), nothing),
            "with one end, or with no length": dump(arrow("b", None, at(target)), nothing),
            "draws an arrow in case (c)": dump(arrow("c", at(wanted), at(target), "mark.overlap.away", at(target)), nothing),
            "is in case (b) and draws no arrow": dump(arrow("b"), nothing),
            "do not go together": dump(arrow("c", mark="mark.overlap.away"), nothing),
            "off the view": dump(arrow("d", at(target), {"x": 1.25, "y": .5}), nothing, global_anchors=(target,)),
            "without both the Wanted and the Target anchors": dump(apart, nothing, global_anchors=(target,)),
            "although it draws both anchors": dump(arrow("d", at(target), edge), nothing),
            "does not run from the Wanted piece's anchor": dump(arrow("b", at(target), at(wanted)), nothing),
            "overlap mark is not at the Target's anchor": dump(arrow("c", mark="mark.overlap.unsigned", mark_at=at(wanted)), nothing),
        }
        for words, spoiled in cases.items():
            with self.subTest(words):
                found = c.arrow_problems(1, spoiled)
                self.assertTrue(any(words in problem for problem in found), found)
        # Both runs that check the strip's anchors check the arrow at the same steps.
        sidecar = text(SHELL / "d03_c.py")
        self.assertEqual(sidecar.count("problems += arrow_problems(step, dumps[step])"), 2)

    def test_the_checks_are_registered(self):
        tests = text(LAB / "tests" / "D03CTests.cs")
        self.assertEqual(tests.count("D03C10TheLettersTheMarksAndThePane"), 3)
        ui = text(LAB / "app" / "Live" / "D03UiC.cs")
        self.assertEqual(ui.count("StateArrowFollowsTheCase(frame, fault)"), 1)
        self.assertIn("private static void StateArrowFollowsTheCase(ChromeFrame frame, string fault)", ui)


class C10ClickRule(unittest.TestCase):
    """C10 (ADR-D03.13; T3-K1; D03-P-25, D03-C-18 part): a plain click picks, Ctrl+click on a grip commits one twist
    and no drag commits, on both puzzles. The runs need the product window; these check the two scripts, their
    expectations on synthetic dumps, the player's two new steps and the shell's rule as it is written."""

    def setUp(self):
        self.c = imported("d03_c")

    # The Jumble run: what each step's dump holds on a good run.
    def jumble(self) -> list[dict]:
        dumps, state = [], {"selection": None, "cap": 0, "committed": 5, "digest": "aa", "revision": 9, "last": None, "turns": 0, "pans": 0}
        change = {
            "local click 0.5 0.48": {"selection": (77, 150 * 433 + 7)}, "command grip.select": {"cap": 150},
            "grip pick Local": {"selection": (78, 150 * 433 + 9)},
            "grip click Local": {"committed": 6, "digest": "bb", "revision": 10, "last": {"cap": 150, "item": 4}},
            "drag 120 0 in local": {"turns": 10}, "drag 0 90 in local right": {"turns": 20}, "drag 60 30 in local ctrl": {"pans": 10},
        }
        for step in self.c.CLICK_RULE_STEPS:
            state.update(change.get(step, {}))
            picked = state["selection"]
            dumps.append({
                "do": step, "camera_turns": state["turns"],
                "pick": {"selection": None if picked is None else {"piece": picked[0], "slot": picked[1]}},
                "grip": {"cap": state["cap"], "committed": state["committed"], "refused": 0, "state_digest": state["digest"],
                         "keys": [{"chord": "KeyJ", "item": 4}, {"chord": "KeyK", "item": 7}], "host": {"last": state["last"]}},
                "motion": {"state_revision": state["revision"], "state_digest": state["digest"]},
                "d03": {"c_views": {"pan_steps": state["pans"]}}})
        return dumps

    def base(self) -> list[dict]:
        dumps, state = [], {"selection": None, "turns": 0, "pans": 0}
        change = {"click 0.02 0.02": {"selection": 41}, "click 0.5 0.5": {"selection": None}, "click 0.02 0.02 ctrl": {"selection": 41},
                  "drag 160 0": {"turns": 10}, "drag 0 120 right": {"turns": 20}, "drag 80 40 ctrl": {"pans": 10}}
        for step in self.c.CLICK_RULE_BASE_STEPS:
            state.update(change.get(step, {}))
            picked = state["selection"]
            dumps.append({
                "do": step, "camera_turns": state["turns"], "local_plan": {"jumble": False},
                "pick": {"selection": None if picked is None else {"piece": picked, "slot": picked}},
                "motion": {"state_revision": 3, "state_digest": "cc"},
                "d03": {"c_views": {"pan_steps": state["pans"], "outline": {"revision": 3}}}})
        return dumps

    def problems(self, expect, dumps) -> list[str]:
        with contextlib.redirect_stdout(io.StringIO()):
            return expect(dumps, {}, None)

    def at(self, steps, name) -> int:
        return steps.index(name)

    def test_the_scripts_play_the_expected_steps_on_each_puzzle(self):
        run = imported("d02_run")
        jumble = json.loads(text(SHELL / "d02_scripts" / "d03-c-click-rule.json"))
        self.assertEqual(played(jumble), self.c.CLICK_RULE_STEPS)
        # The Jumble run is on grip-frame's fixture and cap, whose retained twists are admissible.
        grip_frame = json.loads(text(SHELL / "d02_scripts" / "grip-frame.json"))
        self.assertEqual((jumble["state"], jumble.get("puzzle", "jumble-on")), (grip_frame["state"], "jumble-on"))
        self.assertEqual(jumble["steps"][:5], grip_frame["steps"][:5])
        self.assertEqual(run.EXPECT["d03-c-click-rule"].__name__, "expect_click_rule")
        self.assertIn("d03-c-click-rule", run.ON_FIXTURE)
        base = json.loads(text(SHELL / "d02_scripts" / "d03-c-click-rule-base.json"))
        self.assertEqual(played(base), self.c.CLICK_RULE_BASE_STEPS)
        self.assertEqual(base["puzzle"], "jumble-off")
        self.assertEqual(run.EXPECT["d03-c-click-rule-base"].__name__, "expect_click_rule_base")
        # Every drag of both scripts is one of the three bindings, and each script has all three.
        for script in (jumble, base):
            kinds = [(step.get("button", "left"), bool(step.get("ctrl"))) for step in script["steps"] if "drag" in step]
            self.assertEqual(kinds, [("left", False), ("right", False), ("left", True)])

    def test_good_runs_pass(self):
        self.assertEqual(self.problems(self.c.expect_click_rule, self.jumble()), [])
        self.assertEqual(self.problems(self.c.expect_click_rule_base, self.base()), [])

    def test_each_defect_of_the_jumble_run_is_named(self):
        steps = self.c.CLICK_RULE_STEPS
        i = lambda name: self.at(steps, name)

        def grip(name, **values):
            return lambda d: d[i(name)]["grip"].update(values)

        def from_step(name, change):
            return lambda d: [change(x) for x in d[i(name):]]

        cases = {
            "picked slot": lambda d: d[i("wait 600 ms")]["pick"]["selection"].update(slot=12 * 433),
            "gripped cap 0": grip("wait 1400 ms", cap=0),
            "picked nothing": lambda d: d[i("wait 601 ms")]["pick"].update(selection=None),
            "the plain click at the grip's centre changed the head": grip("wait 601 ms", committed=6, state_digest="bb"),
            "did not commit exactly one twist: committed 5 to 5": from_step("grip click Local", lambda x: x["grip"].update(committed=5)),
            "refused 0 to 1": from_step("grip click Local", lambda x: x["grip"].update(refused=1)),
            "not cap 150's twist 4": grip("wait 1600 ms", host={"last": {"cap": 150, "item": 7}}),
            "did not move the head": from_step("grip click Local", lambda x: x["grip"].update(state_digest="aa")),
            "the shown head did not follow": from_step("grip click Local", lambda x: x["motion"].update(state_revision=9, state_digest="aa")),
            "at 'wait 603 ms' the head had moved after a drag": from_step("wait 603 ms", lambda x: x["grip"].update(committed=7)),
            "the left drag turned the camera by 0 steps": from_step("drag 120 0 in local", lambda x: x.update(camera_turns=x["camera_turns"] - 10)),
            "the right drag turned the camera by 10 steps and panned by 3": from_step("drag 0 90 in local right", lambda x: x["d03"]["c_views"].update(pan_steps=x["d03"]["c_views"]["pan_steps"] + 3)),
            "the Ctrl+left drag panned by 0 steps": from_step("drag 60 30 in local ctrl", lambda x: x["d03"]["c_views"].update(pan_steps=0)),
            "the Ctrl+left drag panned by 10 steps and turned the camera by 4": from_step("drag 60 30 in local ctrl", lambda x: x.update(camera_turns=24)),
            "the left drag changed the selection": from_step("drag 120 0 in local", lambda x: x["pick"]["selection"].update(piece=80)),
            "missing a grip checkpoint": lambda d: d[i("wait 603 ms")].pop("grip"),
            "the steps written were": lambda d: d.pop(i("grip pick Local")),
        }
        for words, spoil in cases.items():
            with self.subTest(words):
                dumps = self.jumble()
                spoil(dumps)
                found = self.problems(self.c.expect_click_rule, dumps)
                self.assertTrue(any(words in problem for problem in found), found)

    def test_each_defect_of_the_base_run_is_named(self):
        steps = self.c.CLICK_RULE_BASE_STEPS
        i = lambda name: self.at(steps, name)

        def from_step(name, change):
            return lambda d: [change(x) for x in d[i(name):]]

        cases = {
            "the plain corner click picked no sticker": lambda d: d[i("wait 800 ms")]["pick"].update(selection=None),
            "did not clear the selection": lambda d: d[i("wait 801 ms")]["pick"].update(selection={"piece": 41, "slot": 41}),
            "the head moved by 'wait 802 ms', after 'click 0.02 0.02 ctrl'": from_step("click 0.02 0.02 ctrl", lambda x: x["motion"].update(state_revision=4, state_digest="dd")),
            "the head moved by 'wait 805 ms', after 'drag 80 40 ctrl'": from_step("drag 80 40 ctrl", lambda x: x["motion"].update(state_revision=4)),
            "the revision moved during the run": from_step("drag 160 0", lambda x: x["d03"]["c_views"]["outline"].update(revision=4)),
            "no head to judge by": lambda d: [x.pop("motion") for x in d],
            "the left drag turned the camera by 0 steps": from_step("drag 160 0", lambda x: x.update(camera_turns=x["camera_turns"] - 10)),
            "the Ctrl+left drag panned by 0 steps": from_step("drag 80 40 ctrl", lambda x: x["d03"]["c_views"].update(pan_steps=0)),
            "the right drag changed the selection": from_step("drag 0 120 right", lambda x: x["pick"]["selection"].update(piece=42)),
            "the base puzzle shows a grip": lambda d: d[3].update(grip={"cap": 0}),
            "Jumble on or missing": lambda d: d[5]["local_plan"].update(jumble=True),
            "the steps written were": lambda d: d.pop(i("hold Ctrl")),
        }
        for words, spoil in cases.items():
            with self.subTest(words):
                dumps = self.base()
                spoil(dumps)
                found = self.problems(self.c.expect_click_rule_base, dumps)
                self.assertTrue(any(words in problem for problem in found), found)

    def test_the_player_clicks_with_ctrl_and_picks_at_the_grips_centre(self):
        pick = text(PROJECT / "D02" / "ShellPick.cs")
        self.assertIn("public static string ScriptClick(Rect2 opening, JsonElement click, bool local = false) => ScriptClick(opening, click, local, false);", pick)
        self.assertIn("public static string ScriptClick(Rect2 opening, JsonElement click, bool local, bool ctrl)", pick)
        self.assertEqual(pick.count("CtrlPressed = ctrl });"), 2)
        self.assertIn('+ (local ? " in local" : "") + (ctrl ? " ctrl" : "");', pick)
        player = text(PROJECT / "D02" / "ShellJumble.cs")
        self.assertIn("_doing = ShellPick.ScriptClick(inLocal ? _frame.LocalOpening : _frame.Opening, click, inLocal, ctrl);", player)
        self.assertIn('else if (step.TryGetProperty("grip_pick", out var gripPick))', player)
        self.assertIn('_doing = GripPointer("pick", gripPick.GetString()!);', player)
        pointer = player[player.index("private static string GripPointer(string action, string pane)"):]
        pointer = pointer[:pointer.index("return name;")]
        # The pick is the grip's click at the same point, without Ctrl.
        self.assertIn('var ctrl = action == "click";', pointer)
        self.assertEqual(pointer.count("CtrlPressed = ctrl,"), 2)
        self.assertNotIn("CtrlPressed = true", pointer)
        self.assertIn('["pan_steps"] = ShellJumble.Pan.Steps,', text(PROJECT / "D03" / "RowsC.cs"))

    def test_the_shells_rule_is_a_click_that_did_not_turn_or_pan_and_ctrl_on_a_grip(self):
        shell = text(PROJECT / "Shell.cs")
        # A release that turned the camera or ended a pan is no click, so no drag picks or commits.
        self.assertIn("var turned = !carried && D02.ShellJumble.On && (Turn(@event) | Pan(@event));", shell)
        self.assertIn("case InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: false } up when !turned && !carried:", shell)
        release = shell[shell.index("case InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: false } up when !turned && !carried:"):]
        release = release[:release.index("break;")]
        self.assertIn("if (GripClick(up, at)) GetViewport().SetInputAsHandled();", release)
        self.assertIn("else D02.ShellPick.Click(at.X, at.Y, ViewAt(up.Position));", release)
        # The twist needs Ctrl at the press and at the release, the key held, and a grip; a plain click never has it.
        self.assertIn("_gripPress = down.CtrlPressed && D02.ShellGrip.Held && !menuPointer && CanClickGrip() &&", shell)
        self.assertIn("if (_gripPress is not int press || press != D02.ShellGrip.Gesture || !up.CtrlPressed || !CanClickGrip()) return false;", shell)
        self.assertIn("if (!D02.ShellJumble.On || !D02.ShellGrip.Model.Ready) return;", shell)
        # The base puzzle has no grip in this build: the grip is wired on the Jumble puzzle alone (conflict 1).
        self.assertIn("if (!D02.ShellJumble.On || !D02.ShellLocal.Plan.Jumble || !_session || _hostLibrary is not { } library || _chrome == null) return;", shell)
        pan = text(PROJECT / "D02" / "ShellPan.cs")
        self.assertIn("_view = button.CtrlPressed ? viewAt(button.Position) : null;", pan)
        self.assertIn("return dragged;", pan)


class C11LocalPlans(unittest.TestCase):
    """C11 (ADR-D03.15; T2-Q1 (1); D03-C-01, C-05): a Local plan is one named Local preset, the whole of what a script
    shapes in Local, and one row restores the default plan. The behaviour is the console tests' (D03C11*) and the
    d03-ui lane's; these pin the model's shape, the route a sample script takes, the row and the shell's wiring."""

    def test_the_preset_is_five_parts_and_never_the_pick_layer(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "LocalPreset.cs")
        self.assertIn("public sealed record LocalPreset(string Name, bool AutoFrame = true, string? Focus = null, "
                      "IReadOnlyDictionary<string, double>? Opacities = null,\n    string? Orbit = null, bool Pending = false)", model)
        # A refused preset changes nothing: the one check runs before the first change.
        set_plan = model[model.index("public string? Set(LocalPreset preset)"):]
        set_plan = set_plan[:set_plan.index("return null;")]
        self.assertLess(set_plan.index("if (preset.Problem(layers) is { } problem) return problem;"), set_plan.index("Framing.AutoFrame = preset.AutoFrame;"))
        for call in ("SetPick(", "Cycle(", ".Restore(", "Inactive"):
            self.assertNotIn(call, set_plan)
        self.assertIn('public const string DefaultRow = "view.local.plan.default";', model)
        # D02's rule for the framing model stays as it was: its file is read whole by D02LocalPlanDrawsCellZeroOnTheBasePuzzle.
        plan = text(LAB / "app" / "Chrome" / "Model" / "LocalPlan.cs")
        self.assertNotIn("LocalPreset", plan)
        self.assertNotIn("Class", plan)

    def test_a_sample_script_sets_a_plan_through_the_scripts_own_run(self):
        sample = text(LAB / "data" / "samples" / "layout.6cs")
        self.assertIn("export command orbit_plan() -> View effects [view] {", sample)
        scripts = text(LAB / "app" / "Live" / "LabScripts.cs")
        entry = scripts[scripts.index("case LocalPlans.OrbitStudyRow:"):]
        entry = entry[:entry.index("break;\n            case ")]
        self.assertIn("LocalPreset study = LocalPlans.OrbitStudy(workingOrbit());", entry)
        self.assertIn("if (plans.Set(study) is { } refused)", entry)
        # The run goes through the visible queue, as every script's does, and both hosts give the scripts Local's layers.
        self.assertIn("public void ShapeLocal(FocusLayers local, Func<string> orbit, Action changed)", scripts)
        for host in ("SampleMount.cs", "LabFrame.cs"):
            source = text(LAB / "app" / "Live" / host)
            self.assertEqual(source.count('.ShapeLocal(layers["local"], () => OrbitAtlas.Name('), 1, host)
            self.assertEqual(source.count("LocalMarks()) view.AddMark(mark.Glyph, mark.Text, mark.Colour, mark.Tip);"), 1, host)
            self.assertIn("if (view == frame.Local) foreach (var mark in ", source, host)

    def test_one_row_restores_the_default_plan(self):
        rows = {row["id"]: row for row in json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"]}
        row = rows["view.local.plan.default"]
        self.assertEqual((row["label"], row["kind"], row["request"]), ("Default Local plan", "view", "CR-D03-12"))
        table = {row["id"] for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertNotIn("view.local.plan.default", table)
        keymap = text(LAB / "data" / "design" / "keymap-d03.json") + text(LAB / "data" / "design" / "keymap.json")
        self.assertNotIn("view.local.plan.default", keymap)
        c = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn("LocalPlans.DefaultRow => Plans is { } plans ? plans.RestoreReason(argument) : NoPlans,", c)
        self.assertIn("if (Plans is { } plans && plans.RestoreReason(argument) == null && plans.Restore() == null)", c)
        self.assertIn('["local_plan"] = Plans?.Current.Name,', c)

    def test_the_shell_gives_the_plan_its_framing_and_the_script_overlay(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        on = chrome.index("if (ShellJumble.On && sample != null)")
        block = chrome[on:on + 3600]
        self.assertIn("plans.Framing = ShellLocal.Plan;", block)
        self.assertIn("if (_preview is { } shown && shown.ScriptOverlay != plans.Current.Pending) Execute(ShellPreview.OverlayRow, null);", block)
        self.assertIn("internal bool ScriptOverlay => preview.Overlay;", text(PROJECT / "D02" / "ShellPreview.cs"))
        # Outside the shell nothing gives a plan a framing rule.
        every = "".join(text(path) for path in (LAB / "app").rglob("*.cs"))
        self.assertNotIn(".Framing = ", every)

    def test_the_checks_are_registered(self):
        tests = text(LAB / "tests" / "D03CTests.cs")
        for name in ("D03C11APlanSetsItsPartsAndTheDefaultRestoresThem", "D03C11ARefusedPlanChangesNothing", "D03C11NoPlanTouchesThePickLayer"):
            self.assertEqual(tests.count(name), 3, name)
        ui = text(LAB / "app" / "Live" / "D03UiC.cs")
        self.assertEqual(ui.count("LocalPlanIsOneNamedPreset(frame, fault)"), 1)
        self.assertIn("private static void LocalPlanIsOneNamedPreset(ChromeFrame frame, string fault)", ui)


class C12PresetsAndPickLayer(unittest.TestCase):
    """C12 (ADR-D03.18, .19; T2-Q4 (1), T2-Q7; D03-C-08, C-10 part): a view preset is called by its own row, by the
    radial row and by the switcher on the view's border, and the pick layer changes only by its own key. The behaviour
    is the console tests' (D03C12*) and the d03-ui lane's; these pin the model's shape, the frame's slot, the hosts'
    wiring, the row, the shell's wiring and the window script."""

    c = imported("d03_c")

    def test_a_preset_is_a_name_and_a_row_and_never_the_pick_layer(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "ViewPresets.cs")
        self.assertIn("public sealed record ViewPresetEntry(string Name, string Command, string? Argument = null);", model)
        presets = model[model.index("public sealed class ViewPresets"):model.index("public static class PickLayer")]
        for call in ("SetPick(", "Cycle(", "FocusLayers", "Inactive"):
            self.assertNotIn(call, presets)
        self.assertIn('public const string RadialRow = "view.preset.radial";', presets)
        # The radial's entries are the presets' own rows; Global's are D02's chart rows and Local's are C11's plans.
        self.assertIn("new RadialMenu(RadialRow, viewName + \" presets\", offer.Entries.Select(entry => new RadialEntry(entry.Command, entry.Argument, entry.Name)).ToArray());", presets)
        self.assertIn("new ViewPresetEntry(Chain, JumbleViews.ChainRow), new ViewPresetEntry(JumbleViews.RingSheet, JumbleViews.SheetRow),", presets)
        self.assertIn("new ViewPresetEntry(LocalPreset.DefaultName, LocalPlans.DefaultRow), new ViewPresetEntry(LocalPlans.OrbitStudyName, LocalPlans.OrbitStudyRow),", presets)
        pick = model[model.index("public static class PickLayer"):]
        self.assertIn('public const string Slot = "pick.layer";', pick)
        self.assertIn('public static string Status(FocusLayers layers) => "picks " + Of(layers).Name.ToLowerInvariant();', pick)

    def test_the_frame_changes_the_slot_in_place_and_names_the_layer(self):
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        show = frame[frame.index("public void ShowPickLayer(FocusLayers layers, bool named = false)"):]
        show = show[:show.index("public string? PickLayerWords => pickLayer;")]
        self.assertIn('if (at < 0) AddMark(mark.Glyph, mark.Words, mark.Colour, mark.Tooltip).SetMeta("slot", PickLayer.Slot);', show)
        self.assertIn("else if (added[at].Mark != mark)", show)
        self.assertIn("ReplaceMarks(added[at].Mark.Glyph, mark);", show)
        # The status line names the layer only where the host asks for it.
        self.assertIn("string? words = named ? PickLayer.Status(layers) : null;\n        if (pickLayer != words) { pickLayer = words; RefreshStatus(); }", show)
        # C23: the gestures have a row of their own, so the layer's words follow the hovered element.
        self.assertIn("IReadOnlyList<string> named = pickLayer == null ? Array.Empty<string>() : new[] { pickLayer };", frame)
        # Both sample hosts show the mark through the frame, with the layer keys of the one table. The shell's hosts ask
        # for the words on the status line; Look Lab's own host does not, so its screens keep their words (the A5
        # sweep's word limits: two views, two words each).
        for host, call in (("SampleMount.cs", "view.ShowPickLayer(own, named: true);"), ("LabFrame.cs", "view.ShowPickLayer(own);")):
            source = text(LAB / "app" / "Live" / host)
            self.assertEqual(source.count("ShowPickLayer("), 1, host)
            self.assertEqual(source.count(call), 1, host)
            self.assertIn("LayerKey(string id) => PickLayer.KeyOf(id);", source, host)
        jumble = text(LAB / "app" / "Chrome" / "Ui" / "JumbleHost.cs")
        self.assertEqual(jumble.count("ShowPickLayer("), 2)
        self.assertEqual(jumble.count(", named: true);"), 2)
        check = text(LAB / "app" / "Live" / "D03UiC.cs")
        self.assertIn('Require(aimed.PickLayerWords == null && other.PickLayerWords == null && !aimed.Status.TooltipText.Contains("picks ", StringComparison.Ordinal), fault,', check)
        self.assertIn("own.ShowPickLayer(layers, named: true);", check)

    def test_the_switcher_takes_the_focus_and_raises_only_rows(self):
        switcher = text(LAB / "app" / "Chrome" / "Ui" / "PresetSwitcher.cs")
        self.assertIn("public sealed partial class PresetSwitcher : Button", switcher)
        self.assertNotIn("FocusMode", switcher)
        for call in ("SetPick(", "FocusLayers", ".Set(", ".Restore("):
            self.assertNotIn(call, switcher)
        self.assertIn("Safe.Raise(Command, entry.Command, entry.Argument);", switcher)
        self.assertIn("if (RowGate.Why(Unavailable, entry.Command, entry.Argument) is { } why) { Menu.SetItemDisabled(index, true); Menu.SetItemTooltip(index, RowGate.Prefix + why); }", switcher)
        # A view that offers no preset carries no switcher.
        self.assertIn("view.Tools.GetNodeOrNull(NodeName) != null || presets.Of(id).Entries.Count == 0) continue;", switcher)

    def test_the_radial_row_is_a_draft_row_with_shift_v_in_the_view_contexts(self):
        rows = {row["id"]: row for row in json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"]}
        row = rows["view.preset.radial"]
        self.assertEqual((row["label"], row["kind"], row["request"], row["contexts"]), ("View presets", "view", "CR-D03-12", ["puzzle"]))
        table = {row["id"] for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertNotIn("view.preset.radial", table)
        # Its default key is the integrator's (7 December 2026): Shift+V, in the two view contexts of the D03 overlay.
        self.assertNotIn("view.preset.radial", text(LAB / "data" / "design" / "keymap.json"))
        over = json.loads(text(LAB / "data" / "design" / "keymap-d03.json"))["bindings"]
        self.assertEqual([b for b in over if b["command"] == "view.preset.radial"],
                         [{"key": "Shift+V", "context": context, "command": "view.preset.radial"} for context in ("global-view", "local-view")])
        c = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn("ViewPresets.RadialRow => Presets is { } presets && RowsA.OpenRadial != null ? presets.RadialReason(Routed().Id, argument) : ViewPresets.NoPresets,", c)
        for key in ("global_preset", "local_preset", "pick_layers", "preset_switchers", "pick_words"):
            self.assertIn(f'["{key}"] = ', c)

    def test_the_shell_mounts_the_pick_keys_on_the_base_puzzle_and_the_presets_with_d02_on(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("bool pickKeys = !ShellLocal.Plan.Jumble;\n                host.OwnLayers(pickKeys);", chrome)
        self.assertIn("presets.Give(ViewPresets.Global, () => ViewPresets.Charts(ShellHopf.ChartName()));", chrome)
        self.assertIn("if (sample?.Scripts.Plans is { } localPlans) presets.Give(ViewPresets.Local, () => ViewPresets.Plans(localPlans));", chrome)
        self.assertIn("void DressPresets() => PresetSwitcher.Dress(frame, presets, Execute, (command, argument) => _unavailable(command, argument));", chrome)
        self.assertIn("DressPresets(); frame.Rebuilt += DressPresets;", chrome)
        self.assertLess(chrome.index("if (ShellJumble.On)"), chrome.index("var presets = new ViewPresets();"))
        # ADR-D02's own views carry no pick layer: the host shows one only where it is asked to.
        host = text(LAB / "app" / "Chrome" / "Ui" / "JumbleHost.cs")
        self.assertIn("public void OwnLayers(bool picks = false)", host)
        self.assertIn("if (!picks) return;\n        pickLayers = own;", host)
        # Look Lab's own host mounts no switcher: its registry holds no D03 row.
        every = "".join(text(path) for path in (LAB / "app" / "Live").glob("Lab*.cs")) + text(LAB / "app" / "Live" / "SampleMount.cs")
        self.assertNotIn("PresetSwitcher", every)

    def test_the_checks_are_registered(self):
        tests = text(LAB / "tests" / "D03CTests.cs")
        for name in ("D03C12PresetsAreCalledByTheirRows", "D03C12NoPresetChangesThePickLayer"):
            self.assertEqual(tests.count(f'("{name}", {name}),'), 1, name)
        ui = text(LAB / "app" / "Live" / "D03UiC.cs")
        self.assertEqual(ui.count("PresetsAndThePickLayer(frame, fault)"), 1)
        self.assertIn("static void PresetsAndThePickLayer(", ui)

    def good(self) -> list[dict]:
        dumps, now = [], (self.c.CHAIN, self.c.DEFAULT_PLAN, ["cells", "cells"])
        for index, step in enumerate(self.c.PRESETS_STEPS):
            now = self.c.PRESETS_WANTED.get(index, now)
            later = min((at for at in self.c.PRESETS_WANTED if at >= index), default=None)
            shown = self.c.PRESETS_WANTED[later] if later is not None else now
            dumps.append({"do": step, "sample": True, "d03": {"c_views": {
                "global_preset": shown[0], "local_preset": shown[1], "pick_layers": list(shown[2]),
                "preset_switchers": {"Global": "preset: " + shown[0], "Local": "preset: " + shown[1]},
                "pick_words": {"Global": "picks " + shown[2][0], "Local": "picks " + shown[2][1]},
                "outline": {"revision": 3}}}})
        return dumps

    def problems(self, dumps) -> list[str]:
        with contextlib.redirect_stdout(io.StringIO()):
            return self.c.expect_presets(dumps, {}, None)

    def test_the_script_plays_the_expected_steps_in_sample_mode(self):
        run = imported("d02_run")
        script = json.loads(text(SHELL / "d02_scripts" / "d03-c-presets.json"))
        self.assertEqual(played(script), self.c.PRESETS_STEPS)
        self.assertEqual(script["puzzle"], "jumble-off")
        self.assertEqual(run.EXPECT["d03-c-presets"].__name__, "expect_presets")
        self.assertIn("d03-c-presets", run.IN_SAMPLE_MODE)
        # Every wait is judged, and the two chords are layer keys of the one table (6 cells, 7 stickers).
        waits = [index for index, step in enumerate(self.c.PRESETS_STEPS) if step.startswith("wait ")]
        self.assertEqual(waits, sorted(self.c.PRESETS_WANTED))
        model = text(LAB / "app" / "Chrome" / "Model" / "Gallery.cs")
        layers = model[model.index("public static readonly IReadOnlyList<(string Id, string Key, string Icon, string Name)> Layers"):]
        self.assertEqual(re.findall(r'\("([a-z]+)", ', layers[:layers.index("});")])[:2], ["cells", "stickers"])

    def test_a_good_run_passes_and_each_fault_is_named(self):
        self.assertEqual(self.problems(self.good()), [])
        moved = self.good(); views = moved[5]["d03"]["c_views"]; views["pick_layers"] = ["cells", "cells"]
        self.assertTrue(any("step 5: the pick layers" in problem for problem in self.problems(moved)))
        stuck = self.good(); stuck[7]["d03"]["c_views"]["local_preset"] = self.c.DEFAULT_PLAN
        self.assertTrue(any("step 7: the presets" in problem for problem in self.problems(stuck)))
        bare = self.good(); bare[3]["d03"]["c_views"]["preset_switchers"] = {"Global": "preset: " + self.c.CHAIN, "Local": None}
        self.assertTrue(any("step 3: the border switchers" in problem for problem in self.problems(bare)))
        silent = self.good(); silent[3]["d03"]["c_views"]["pick_words"] = {"Global": "picks cells", "Local": "picks cells"}
        self.assertTrue(any("step 3: the status lines" in problem for problem in self.problems(silent)))
        revised = self.good(); revised[12]["d03"]["c_views"]["outline"] = {"revision": 4}
        self.assertTrue(any("the revision moved" in problem for problem in self.problems(revised)))
        outside = self.good(); outside[2]["sample"] = False
        self.assertTrue(any("outside sample mode" in problem for problem in self.problems(outside)))
        self.assertTrue(self.problems(self.good()[:-1]))


class CaptureViews(unittest.TestCase):
    """Block 4's capture-only script (the integrator's request, 7 December 2026): d03-c-views is played for its
    pictures, so its expectation checks the steps and the error lamp alone. These pin the script, the names its clicks
    find, and the rows it runs."""

    def setUp(self):
        self.c = imported("d03_c")
        self.script = json.loads(text(SHELL / "d02_scripts" / "d03-c-views.json"))

    def good(self) -> list[dict]:
        return [{"step": index, "do": step, "errors": {"lamp": True, "count": 0, "failures": 0, "last": None}}
                for index, step in enumerate(self.c.VIEWS_STEPS)]

    def test_the_script_plays_the_expected_steps_in_sample_mode_on_the_base_puzzle(self):
        run = imported("d02_run")
        self.assertEqual(played(self.script), self.c.VIEWS_STEPS)
        self.assertEqual((self.script["name"], self.script["puzzle"]), ("d03-c-views", "jumble-off"))
        self.assertIn("d03-c-views", run.IN_SAMPLE_MODE)
        self.assertNotIn("d03-c-views", run.ON_FIXTURE)
        self.assertIn("capture only", self.script["note"])

    def test_the_expectation_checks_the_steps_and_the_lamp_alone(self):
        expect = imported("d02_run").EXPECT["d03-c-views"]
        self.assertEqual(expect(self.good(), {}, None), [])
        missed = self.good(); missed[4]["do"] += " (not found)"
        self.assertTrue(any("the steps written were" in problem for problem in expect(missed, {}, None)))
        lit = self.good(); lit[6]["errors"] = {"lamp": True, "count": 1, "failures": 1, "last": "FileNotFoundException"}
        self.assertTrue(any("step 6: the error lamp" in problem for problem in expect(lit, {}, None)))
        self.assertTrue(expect(self.good()[:-1], {}, None))
        # Nothing of the views is judged: a dump with no view words passes.
        self.assertNotIn("c_views", json.dumps(self.good()))

    def test_each_click_finds_a_control_the_frame_names(self):
        panels = text(LAB / "app" / "Chrome" / "Ui" / "SessionPanels.cs")
        self.assertIn('public static string EntryName(int index) => "HistoryEntry" + index.ToString(CultureInfo.InvariantCulture);', panels)
        # Only a dock whose host follows the selection names its entries, and the name is the row's own name label.
        selects = panels[panels.index("        if (Selects)\n        {\n            row.FocusMode = FocusModeEnum.All;"):]
        self.assertIn('if (row.FindChild("EntryWords", true, false)?.GetChild(0) is Label named) named.Name = EntryName(index);', selects[:900])
        self.assertIn('button.Name = "DockRail_" + panel.Id.Replace(\'.\', \'_\');', text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs"))
        self.assertIn('public const string HistoryPanel = "history.sample";', text(LAB / "app" / "Live" / "SampleMount.cs"))
        self.assertIn('(DockSide.Right, "inspector", "Inspector", "panel.inspector")', text(PROJECT / "ShellChrome.cs"))
        self.assertIn('choose.Name = "Scope" + scope;', text(LAB / "app" / "Chrome" / "Ui" / "InspectorPanels.cs"))
        self.assertIn('ViewName = name; Name = name + "Frame";', text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs"))
        clicks = [step.get("click_control") or step.get("hover_control") for step in self.script["steps"] if "click_control" in step or "hover_control" in step]
        self.assertEqual(clicks, ["DockRail_history_sample", "HistoryEntry1", "HistoryEntry3", "GlobalFrame", "DockRail_inspector", "ScopeGlobal"])
        # The d03-ui lane holds the entry's name on a followed dock.
        check = text(LAB / "app" / "Live" / "D03UiC.cs")
        self.assertIn("history.List.FindChild(HistoryPanel.EntryName(0), true, false) is Label named && named.Text == moves.Entries[0].Name", check)

    def test_each_row_is_one_the_shell_carries(self):
        rows = [(step["command"], step.get("argument")) for step in self.script["steps"] if "command" in step]
        self.assertEqual(rows, [("view.open", "history"), ("view.pin", "history"), ("view.preset.radial", None)])
        self.assertIn('public const string Pane = "history.view"', text(LAB / "app" / "Chrome" / "Model" / "HistoryViews.cs"))
        self.assertIn('Source = "history"', text(LAB / "app" / "Chrome" / "Model" / "HistoryViews.cs"))
        self.assertIn('PinRow = "view.pin"', text(LAB / "app" / "Chrome" / "Model" / "FreeViews.cs"))
        self.assertIn('public const string RadialRow = "view.preset.radial";', text(LAB / "app" / "Chrome" / "Model" / "ViewPresets.cs"))


class TwoDefaultKeys(unittest.TestCase):
    """Block 5's first step (the integrator's defaults, 7 December 2026; checked at the sitting): Shift+V opens the
    view presets' radial in the two view contexts (ADR-D03.18's held key), and K holds the preview view's flip while a
    preview waits (ADR-D03.17), by the draft row view.compare.flip (CR-D03-18). The behaviour is the console tests'
    (D03C15TheFlipRowByAKeyAndWithout, D03TheTwoDefaultKeysCollideWithNothing) and the d03-ui lane's; these pin the
    data, the shell's wiring and the record."""

    def test_the_two_keys_are_bound_in_the_overlay_and_nowhere_else(self):
        design = LAB / "data" / "design"
        base = json.loads(text(design / "keymap.json"))
        over = json.loads(text(design / "keymap-d03.json"))["bindings"]
        self.assertEqual([b for b in over if b["key"].split("+")[-1] == "K"], [{"key": "K", "context": "preview", "command": "view.compare.flip"}])
        self.assertEqual([(b["context"], b["command"]) for b in over if b["key"] == "Shift+V"],
                         [("global-view", "view.preset.radial"), ("local-view", "view.preset.radial")])
        # Q3.2 (owner decision 2026-12-31): Ctrl+K opens the unified finder in global; bare K stays free for preview flip.
        self.assertEqual([b for b in base["bindings"] if b["key"] == "Shift+V" or b["key"].split("+")[-1] == "K"],
                         [{"key": "Ctrl+K", "context": "global", "command": "command.find"}])
        seats = [key["key"] for key in base["seats"]["retained"]] + [seat["key"] for seat in base["seats"]["held"]]
        self.assertFalse({"K", "V"} & set(seats))
        for other in sorted((design / "keymaps").glob("*.json")):
            self.assertEqual([b for b in json.loads(text(other))["bindings"] if b["key"] == "Shift+V" or b["key"].split("+")[-1] == "K"], [], other.name)
        self.assertIn('public const string SplitKey = "Backslash", PreviewKey = "Down";', text(LAB / "app" / "Chrome" / "Model" / "JumbleViews.cs"))

    def test_the_flip_has_a_draft_row(self):
        drafts = json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))
        row = {row["id"]: row for row in drafts["commands"]}["view.compare.flip"]
        self.assertEqual((row["label"], row["kind"], row["request"], row["contexts"]), ("Flip preview view", "view", "CR-D03-18", ["any"]))
        self.assertIn("the view presets' radial has Shift+V there and the preview view's flip has K in the preview context", drafts["note"])
        table = {row["id"] for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertNotIn("view.compare.flip", table)
        flips = text(LAB / "app" / "Chrome" / "Model" / "PreviewFlips.cs")
        self.assertIn('public const string Row = "view.compare.flip";', flips)
        self.assertIn(": stage.Side == PreviewSide.Both ? PreviewModel.FlipsNothing : null;", flips)
        self.assertIn("byKey || (argument == null ? !flipped : argument is \"on\" or \"true\");", flips)
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        self.assertIn("| CR-D03-18 | `view.compare.flip`", framework)

    def test_the_shell_carries_the_row_and_holds_its_key(self):
        c = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn("|| (command == PreviewFlips.Row && Compared != null)\n", c)
        self.assertIn("PreviewFlips.Row => PreviewFlips.Reason(Compared?.Invoke(), argument),", c)
        self.assertIn('if (PreviewFlips.Run(Compared?.Invoke(), argument, asked?.Kind == "key") is { } flipped) Frame?.Invoke()?.Say(flipped);', c)
        self.assertIn("HistoryView = null; Views = null; Presets = null; Compared = null;", c)
        self.assertIn('["flipped"] = Compared?.Invoke()?.Flipped,', c)
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn('var keyHold = new KeyHold { Name = "KeyHold" };', chrome)
        self.assertIn("frame.AddChild(keyHold);", chrome)
        # The key's row runs first, then the hold takes the key: the same binding the radial's hold reads.
        ran = chrome.index("RunKey(binding.Key, row.Command, row.Argument, row.Label, UserEvent.Key(binding.Key));")
        held = chrome.index("keyHold.HoldFlip(row, RowsC.Compared?.Invoke());")
        self.assertLess(ran, held)
        self.assertLess(chrome.index("if (radial.IsOpen && radial.Menu?.Id == binding.Command) radial.Hold(binding.Key);"), held)
        # The stage is the sample's preview in sample mode and the session's otherwise, each set with D02 on.
        sample = chrome.index("RowsC.Compared = () => sample.Demo.Preview;")
        self.assertLess(chrome.index("sample.Demo.PreviewView.Flips = true; sample.Demo.PreviewView.Refresh();"), sample)
        # A session with no core has no preview: the stage is set only where there is one, so no dump reads a stage
        # of nothing.
        self.assertIn("if (preview is { } flips) RowsC.Compared = () => flips.Stage;", chrome)
        self.assertNotIn("ShellPreview flips = preview;", chrome)
        self.assertIn("internal PreviewModel Stage => Model;", text(PROJECT / "D02" / "ShellPreview.cs"))
        hold = text(LAB / "app" / "Chrome" / "Ui" / "KeyHold.cs")
        self.assertIn("if (binding.Command == PreviewFlips.Row && stage is { Flipped: true }) Hold(binding.Key, () => stage.Flip(false));", hold)
        self.assertIn("if (what == NotificationWMWindowFocusOut || what == NotificationApplicationFocusOut) Release();", hold)
        self.assertIn("public override void _ExitTree() => Release();", hold)
        # The key that comes up is compared as the keymap names a key: one function gives a chord's key.
        self.assertIn("Keymap.KeyOf(Keymap.KeyName(false, false, false, OS.GetKeycodeString(key.Keycode))) == held", hold)
        self.assertIn("public static string HeldBy(string key) => Keymap.KeyOf(key);", text(LAB / "app" / "Chrome" / "Model" / "PreviewFlips.cs"))
        self.assertIn('public static string KeyOf(string chord) => chord.EndsWith("+", StringComparison.Ordinal) ? "+" : chord[(chord.LastIndexOf(\'+\') + 1)..];',
                      text(LAB / "app" / "Chrome" / "Model" / "Commands.cs"))


class C13ClassOpacity(unittest.TestCase):
    """C13 (ADR-D03.20; T2-Q7 (3); D03-C-10 part): each element class has an amount from 0 to 1, the View section
    holds one field for each, only a class at 1 is picked, and the scene draws the state of the sticker class's amount.
    The behaviour is the console tests' (D03C13*) and the d03-ui lane's; these pin the rule, the control, the hosts'
    wiring and the shell's style path."""

    def test_only_a_full_class_is_picked(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "ClassOpacities.cs")
        self.assertIn("public static InactiveMode State(double amount) => amount >= 1 ? InactiveMode.Normal : amount <= 0 ? InactiveMode.Hidden : InactiveMode.Dimmed;", model)
        self.assertIn('public const string Drawn = "stickers";', model)
        gallery = text(LAB / "app" / "Chrome" / "Model" / "Gallery.cs")
        self.assertIn("public bool CanPick(string layer) => layer == Pick && ClassOpacities.State(ClassOpacity(layer)) == InactiveMode.Normal;", gallery)
        # The amount stays continuous: the model keeps what is set, from 0 to 1.
        self.assertIn("if (Layers.All(l => l.Id != layer) || !(value >= 0 && value <= 1)) return false;", gallery)

    def test_the_view_section_holds_one_amount_for_each_class_and_says_what_is_drawn(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "ClassOpacities.cs")
        self.assertIn('.Select(layer => new ViewFieldSpec(Field(layer.Id), layer.Name + " opacity", 0, 1, .01) { Says = amount => Says(layer.Id, amount), Tip = Tip }).ToArray();', model)
        self.assertIn('State(amount) is var state && state == InactiveMode.Normal ? null : layer == Drawn ? "drawn " + state.ToString().ToLowerInvariant() : NotDrawn;', model)
        self.assertIn("until its style table holds an amount", model)
        fields = text(LAB / "app" / "Chrome" / "Model" / "ViewFields.cs")
        self.assertIn("field.Says = f.Says; field.Tip = f.Tip;", fields)
        self.assertIn("public string? Note => IsFact ? null : Says?.Invoke(Value);", text(LAB / "app" / "Chrome" / "Model" / "Inspect.cs"))
        panel = text(LAB / "app" / "Chrome" / "Ui" / "InspectorPanels.cs")
        self.assertIn('Caption.Text = Field.Note is { } note ? Field.Label + " · " + note : Field.Label;', panel)
        self.assertIn('Caption.TooltipText = Field.Label + ": click to reset to its default" + (Field.Tip is { } tip ? ". " + tip : "");', panel)

    def test_the_sample_binds_the_amounts_to_the_views_own_layers(self):
        mount = text(LAB / "app" / "Live" / "SampleMount.cs")
        self.assertIn("(view, id) => ClassOpacities.ClassOf(id) is { } layer ? layers[view.ToLowerInvariant()].ClassOpacity(layer) : start(view, id)));", mount)
        self.assertEqual(mount.count("ClassOpacities.Bind(Views, view => layers[view.ToLowerInvariant()]);"), 1)
        edited = mount[mount.index("private void ViewEdited(ViewChange change)"):]
        self.assertLess(edited.index("if (ClassOpacities.ClassOf(change.Id) != null) return;"), edited.index("ViewFields.Product.First(f => f.Id == change.Id).Label"))
        # The binding is the model's: an edit sets each written view's layers, and a change elsewhere shows in the section.
        model = text(LAB / "app" / "Chrome" / "Model" / "ClassOpacities.cs")
        bind = model[model.index("public static void Bind(ViewFields views, Func<string, FocusLayers?> layersOf)"):]
        self.assertIn("foreach (string view in ViewFields.Written(change.Scope)) layersOf(view)?.SetOpacity(layer, change.Value);", bind)
        self.assertIn("if (views.Value(view, Field(layer.Id)) != own.ClassOpacity(layer.Id)) views.Sync(view, Field(layer.Id), own.ClassOpacity(layer.Id));", bind)
        # Look Lab's own section is its parameters, one set for both views.
        self.assertNotIn("ClassOpacities", text(LAB / "app" / "Live" / "LabInspect.cs"))

    def test_the_shells_style_draws_the_sticker_class_on_every_piece(self):
        style = text(PROJECT / "D02" / "ShellStyle.cs")
        focus = style[style.index("private static (InactiveMode, bool[]?) Focus("):style.index("public static void SetFocusViews(")]
        self.assertLess(focus.index("var mode = JumbleStyle.FocusMode(layers, member);"), focus.index("var (drawn, whole) = ClassOpacities.Style(layers, mode);"))
        self.assertLess(focus.index("member = _ => false;"), focus.index("if (mode == InactiveMode.Normal) return (mode, null);"))
        # A conflict still breaks through: the one loop decides for the focus layer and for the class.
        self.assertEqual(focus.count("outside[piece] = !member!(piece) && !conflict(piece);"), 1)
        # Two views share one mask only where neither draws a class under full.
        self.assertIn("&& !ClassOpacities.Under(global) && !ClassOpacities.Under(local)\n            ? (local.Inactive, _global.Outside)", style)
        c = text(PROJECT / "D03" / "RowsC.cs")
        for key in ("sticker_opacity", "sent_modes"):
            self.assertIn(f'["{key}"] = ', c)
        # Picking follows what the slot drew: the core's contract (pinned in StatusVisibility), which the shell relies on.
        self.assertIn("The core's ID pass answers no instance for a dimmed or hidden piece, so only a full class is picked.", focus)

    def test_a_class_under_full_wins_over_the_focus_layer(self):
        # After the read of block 4: under the old rule (the stronger of the two) a hiding focus layer's members drew
        # full under a dimmed class, so they were picked although the class was under 1 (ADR-D03.20).
        model = text(LAB / "app" / "Chrome" / "Model" / "ClassOpacities.cs")
        self.assertIn("return own != InactiveMode.Normal ? (own, true) : (focus, false);", model)
        self.assertNotIn("own >= focus", model)
        tests = text(LAB / "tests" / "D03CTests.cs")
        self.assertIn("Check(ClassOpacities.Style(layers, focus) == (InactiveMode.Dimmed, true), $\"a dimmed class under the focus layer's {focus}\");", tests)
        self.assertIn("bool[] outside = StatusPatterns.Outside(pieces, whole ? _ => false : inFocus, conflict);", tests)
        # FocusLayers.CanPick is the rule in the model; nothing at run time calls it. The shell's picking is the core's.
        callers = [path.name for folder in (LAB / "app", PROJECT) for path in folder.rglob("*.cs")
                   if "CanPick(" in text(path) and path.name not in ("Gallery.cs", "D03UiC.cs")]
        self.assertEqual(callers, [])

    def test_the_checks_are_registered(self):
        tests = text(LAB / "tests" / "D03CTests.cs")
        for name in ("D03C13OnlyAFullClassIsPicked", "D03C13TheViewSectionSetsEachViewsAmounts", "D03C13AClassUnderFullTakesTheWholeView"):
            self.assertEqual(tests.count(f'("{name}", {name}),'), 1, name)
        ui = text(LAB / "app" / "Live" / "D03UiC.cs")
        self.assertEqual(ui.count("ClassAmountsInTheViewSection(frame, fault)"), 1)
        self.assertIn("static void ClassAmountsInTheViewSection(", ui)


class C14HistoryViews(unittest.TestCase):
    """C14 (ADR-D03.16; T2-Q2 (3), T2-K3; D03-C-03, C-06 part): selecting a History entry binds the history view to
    that position and outlines, on the main pair, the pieces the entry moved; hover binds nothing; the pair's own
    binding is never set; a Jumble session has no history view. The behaviour is the console tests' (D03C14*) and the
    d03-ui lane's check with its injected fault; these pin the rule, the dock's selection, the hosts' wiring and the
    shell's style path."""

    def test_the_model_binds_by_the_entry_and_keeps_the_rows_words(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "HistoryViews.cs")
        for needs in ('public const string OpenRow = "view.open", CloseRow = "view.close", Source = "history";',
                      'public const string InJumble = "history views are not available in a Jumble session";',
                      "jumble ? InJumble : command == OpenRow ? (open ? AlreadyOpen : null) : open ? null : NotOpen;",
                      "Span(moves, selected) is { } span ? ViewBinding.At(span.First + span.Count, Count(moves)) : Head(moves);",
                      "foreach (int piece in map.Moves[move % map.Moves.Count]) moved[piece] = true;",
                      "if (moved[piece]) outline[piece] = JumbleOverlay.Entry;",
                      'public const string OutlineSlot = "outline.history.moved";'):
            self.assertIn(needs, model)
        # The rows are the frozen table's own: nothing is added to it and no draft row stands in.
        table = json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))
        ids = {row["id"] for row in table["commands"]}
        self.assertLessEqual({"view.open", "view.close"}, ids)
        self.assertNotIn("history.view", text(LAB / "data" / "design" / "command-rows-draft.json"))

    def test_the_dock_selects_by_a_press_and_never_by_hover(self):
        panels = text(LAB / "app" / "Chrome" / "Ui" / "SessionPanels.cs")
        dock = panels[panels.index("public sealed partial class HistoryPanel : VBoxContainer"):]
        self.assertIn("public bool Selects { get; set; }", dock)
        self.assertIn("public string? Selected { get; private set; }", dock)
        self.assertIn("if (entry != null && Moves.Entries.All(e => e.Id != entry)) entry = null;", dock)
        row = dock[dock.index("HistoryEntry entry = Moves.Entries[index];"):dock.index("// ADR-D03.35: the first-completed-orbit moment")]
        self.assertIn("Control row = Row(t, Selected == entry.Id, undone,", row)
        # A row takes a press only where a host follows the selection, so a dock nobody follows is as it was.
        self.assertLess(row.index("if (Selects)"), row.index("row.GuiInput += input =>"))
        self.assertIn("Select(Selected == entry.Id ? null : entry.Id);", row)
        self.assertIn("public void Select(string? entry)", dock)
        self.assertEqual(len(re.findall(r"(?<![.\w])Select\(", dock)), 2)
        for hover in ("MouseEntered", "MouseExited", "InputEventMouseMotion"):
            self.assertNotIn(hover, row)
        # A commit after an undo moves the entry off the line: it is no selection then.
        self.assertEqual(dock.count("DropStaleSelection();"), 2)

    def test_the_view_follows_the_selection_and_the_pair_is_never_bound(self):
        panel = text(LAB / "app" / "Chrome" / "Ui" / "HistoryViewPanel.cs")
        self.assertIn("public static (Action Open, Action Close, Action Stop) Follow(ChromeFrame frame, HistoryPanel history, FreeViews views, Action<bool[]?> outline, Func<bool[]?> moved,\n"
                      "        Func<bool>? reopens = null)", panel)
        self.assertIn("views.Drive(HistoryViews.Source, HistoryViews.Binding(history.Moves, history.Selected));", panel)
        self.assertIn("frame.Bind(HistoryViews.Pane, binding);", panel)
        self.assertIn("outline(moved());", panel)
        self.assertIn("history.Selects = true; history.Refresh();", panel)
        self.assertIn("history.Selects = false; history.Refresh();", panel)
        # Only the history view's pane is bound or added: the main pair keeps the binding it has.
        self.assertEqual(panel.count("frame.Bind("), 1)
        self.assertEqual(panel.count("frame.AddPane(HistoryViews.Pane,"), 1)
        self.assertNotIn("FrameModel.Pair,", panel.replace("frame.Model.Drop(HistoryViews.Pane, FrameModel.Pair, DropZone.Right);", ""))
        for hover in ("MouseEntered", "Hover"):
            self.assertNotIn(hover, panel)
        # No other file of the shared library or of the shell takes a History selection's binding (the lane's check
        # reads it to compare).
        takes = sorted(path.name for path in list((LAB / "app").rglob("*.cs")) + list(PROJECT.rglob("*.cs")) if "HistoryViews.Binding(" in text(path))
        self.assertEqual(takes, ["D03UiC.cs", "HistoryViewPanel.cs"])

    def test_only_the_shell_turns_it_on_with_d02_on_and_sample_data(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        on = chrome.index("if (ShellJumble.On && sample != null)\n        {\n            FeedbackModel jobs")
        block = chrome[on:chrome.index("\n        }\n", on)]
        self.assertIn("HistoryPanel sampleHistory = sample.Demo.History;", block)
        self.assertIn("ShellStyle.MovedNow = () => HistoryViews.Moved(sampleHistory.Moves, sampleHistory.Selected, StatusDraft.Map(), ShellStyle.PieceCount);", block)
        self.assertIn("RowsC.HistoryView = HistoryViewPanel.Follow(frame, sampleHistory, freeViews, _ => ShellStyle.Invalidate(), ShellStyle.MovedNow,\n"
                      "                () => !ShellLocal.Plan.Jumble);", block)
        self.assertEqual(chrome.count("HistoryViewPanel.Follow("), 1)
        self.assertEqual(chrome.count("ShellStyle.MovedNow = "), 1)
        rows = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn("|| ((command == HistoryViews.OpenRow || command == HistoryViews.CloseRow) && argument == HistoryViews.Source && HistoryView != null)\n", rows)
        self.assertEqual(rows.count("HistoryViews.Reason(command, ShellLocal.Plan.Jumble, HistoryOpen)"), 2)
        self.assertIn("if (command == HistoryViews.OpenRow) view.Open(); else view.Close();", rows)
        for key in ("selected", "view_binding", "pair_binding", "moved"):
            self.assertIn(f'["{key}"] = ', rows)
        # Look Lab's own host follows nothing: its History dock takes no press.
        live = "".join(text(path) for path in (LAB / "app" / "Live").rglob("*.cs") if path.name != "D03UiC.cs")
        self.assertNotIn("HistoryViewPanel", live)
        self.assertNotIn(".Selects", live)

    def test_the_style_draws_the_moved_set_under_the_later_outlines(self):
        style = text(PROJECT / "D02" / "ShellStyle.cs")
        self.assertIn("public static Func<bool[]?>? MovedNow { get; set; }", style)
        apply = style[style.index("public static int Apply(HostLibrary library, IntPtr host, ulong revision, ulong? bound)"):]
        # Asked each time the style is sent, so the outline is true of the state bound then.
        self.assertLess(apply.index("bool[]? entryMoved = MovedNow?.Invoke();"), apply.index("HistoryViews.Outline(outline, entryMoved);"))
        self.assertIn("if (entryMoved?.Length != PieceCount) entryMoved = null;", apply)
        self.assertLess(apply.index("HistoryViews.Outline(outline, entryMoved);"), apply.index("if (ShellTurn.Flash is { } flash)"))
        self.assertEqual(style.count("HistoryViews."), 1)
        # The pieces come from the sample status map on the bound sample state it names, and from nowhere else.
        draft = text(PROJECT / "D03" / "StatusDraft.cs")
        self.assertIn("public static StatusPatterns.SampleMap? Map()", draft)
        self.assertIn("return _map is { } map && map.State == ShellJumble.Bound ? map : null;", draft)

    def test_the_checks_are_registered_and_the_lane_reads_the_result(self):
        tests = text(LAB / "tests" / "D03CTests.cs")
        for name in ("D03C14ASelectedEntryBindsTheHistoryView", "D03C14TheOutlineIsTheSelectedEntrysMovedSet", "D03C14HistoryViewsAreOffInAJumbleSession"):
            self.assertEqual(tests.count(f'("{name}", {name}),'), 1, name)
        ui = text(LAB / "app" / "Live" / "D03UiC.cs")
        self.assertEqual(ui.count("HistoryOutlineFollowsTheSelection(frame, fault)"), 1)
        self.assertIn('public const string HoverFault = "d03-history-hover";', ui)
        self.assertIn('GD.Print($"LOOKLAB_D03_HISTORY_OUTLINE entries={moves.Entries.Count} outlined={outlined}");', ui)
        lane = text(LAB / "lane_d03.py")
        self.assertIn('"d03-ui": (r"LOOKLAB_D03_HISTORY_OUTLINE entries=[1-9]\\d* outlined=[1-9]\\d*",', lane)
        self.assertIn('("d03-ui", "d03-history-hover"),', lane)
        self.assertIn("if sum(re.fullmatch(also, line) is not None for line in result.stdout.splitlines()) != 1:", lane)


class C15Compare(unittest.TestCase):
    """C15 (ADR-D03.17; T2-Q3 (1), T2-K1; D03-C-07): a free view is pinned and returned to committed; two states
    compare by a held flip; the split wipe reads unavailable with the reason that names the core change; the shell
    sets no cap of its own on the views. The behaviour is the console tests' (D03C15*) and the d03-ui lane's; these
    pin the rule, the controls, the rows and the hosts' wiring."""

    def test_the_pin_is_on_the_binding_and_the_chip_says_it(self):
        binding = text(LAB / "app" / "Chrome" / "Model" / "ViewBinding.cs")
        self.assertIn("public bool Pinned { get; init; }", binding)
        self.assertIn("public string Words => Pinned ? SourceWords + ", binding)
        self.assertIn('public string Tip => Pinned ? SourceTip + ". " + PinTip : SourceTip;', binding)
        chip = text(LAB / "app" / "Chrome" / "Ui" / "BindingChip.cs")
        self.assertIn("TooltipText = binding.Tip;", chip)
        self.assertIn('AddChild(ChromeWidgets.Text(binding.Words, "MicroLabel"));', chip)

    def test_a_pinned_view_declines_its_driver_and_nothing_caps_the_views(self):
        views = text(LAB / "app" / "Chrome" / "Model" / "FreeViews.cs")
        self.assertIn('public const string PinRow = "view.pin", ReturnRow = "view.committed", WipeRow = "view.compare.wipe";', views)
        self.assertIn("if (Of(view) is not { Pinned: false }) return false;", views)
        self.assertIn("Set(view, now with { Pinned = on });", views)
        self.assertIn("Set(view, ViewBinding.Committed);", views)
        # T2-K1: no cap of the shell's own. The record holds any number of views; the count of drawn panes is the core's.
        for cap in ("MaxPanes", "Cap", "Count >", "Length >", "at most"):
            self.assertNotIn(cap, views.split("public sealed class FreeViews")[1], cap)
        # The pin and the wipe are the frozen table's rows; the return is a draft row with its request.
        table = {row["id"] for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertLessEqual({"view.pin", "view.compare.wipe"}, table)
        self.assertNotIn("view.committed", table)
        drafts = {row["id"]: row for row in json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"]}
        row = drafts["view.committed"]
        self.assertEqual((row["kind"], row["contexts"], row["request"]), ("view", ["any"], "CR-D03-17"))
        self.assertIn("Argument: ", row["note"])
        self.assertLessEqual(len(row["note"].split()), 30)
        self.assertNotIn("view.committed", text(LAB / "data" / "design" / "keymap.json"))
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        self.assertIn("| CR-D03-17 | `view.committed`", framework)

    def test_the_history_view_follows_the_record(self):
        panel = text(LAB / "app" / "Chrome" / "Ui" / "HistoryViewPanel.cs")
        for needs in ("if (now.Pinned) views.Set(HistoryViews.Source, HistoryViews.Recount(now, history.Moves));",
                      "else if (now.Source == BindingSource.History) views.Drive(HistoryViews.Source, HistoryViews.Binding(history.Moves, history.Selected));",
                      "if (panel != null && !named) Close();",
                      "foreach (string line in HistoryViews.Lines(history.Moves, binding, history.Selected != null))"):
            self.assertIn(needs, panel)
        model = text(LAB / "app" / "Chrome" / "Model" / "HistoryViews.cs")
        self.assertIn(": ViewBinding.At(Math.Min(binding.Position, Count(moves)), Count(moves)) with { Pinned = binding.Pinned };", model)
        self.assertIn("if ((selection || binding.Pinned) && EntryEndingAt(moves, binding.Position) is { } entry)", model)

    def test_the_flip_is_held_and_changes_no_side(self):
        session = text(LAB / "app" / "Chrome" / "Model" / "Session.cs")
        self.assertIn("public void Flip(bool held) { if (held == Flipped) return; Flipped = held; Safe.Raise(Flipping); }", session)
        self.assertIn("public PreviewSide Shown => Flipped ? Other(Side) : Side;", session)
        compare = text(LAB / "app" / "Chrome" / "Ui" / "PreviewCompare.cs")
        self.assertIn("bool before = model.Shown != PreviewSide.After, after = model.Shown != PreviewSide.Before;", compare)
        self.assertNotIn("model.Side", compare)
        self.assertIn("model.Flipping += () => { if (IsInstanceValid(this)) QueueRedraw(); };", compare)
        panels = text(LAB / "app" / "Chrome" / "Ui" / "SessionPanels.cs")
        view = panels[panels.index("public sealed partial class PreviewPanel : VBoxContainer"):panels.index("public sealed partial class HistoryPanel : VBoxContainer")]
        self.assertIn("public bool Flips { get; set; }", view)
        held = view[view.index("if (Flips)"):]
        for needs in ("flip.Disabled = both;", "flip.ButtonDown += () => Model.Flip(true);", "flip.ButtonUp += () => Model.Flip(false);",
                      "flip.TreeExiting += () => Model.Flip(false);"):
            self.assertIn(needs, held)
        # The control is direct manipulation, as the scrub's click is: it runs no row, and no row is named for it.
        self.assertNotIn("Safe.Raise(Command", held[:held.index("head.AddChild(flip);")])
        # Off until a host turns it on: the shell does, with D02 on; Look Lab's own preview view has none.
        live = "".join(text(path) for path in (LAB / "app" / "Live").rglob("*.cs") if path.name not in ("D03UiC.cs", "K2DraftUi.cs"))
        self.assertNotIn("Flips", live)
        preview = text(PROJECT / "D02" / "ShellPreview.cs")
        self.assertIn("panel = new PreviewPanel(Model, () => frame.Tokens, drawn: true) { Flips = true };", preview)
        self.assertIn("comparison = Model.Flipped ? PreviewModel.Other(plain) : plain;", preview)
        chrome = text(PROJECT / "ShellChrome.cs")
        on = chrome.index("if (ShellJumble.On && sample != null)\n        {\n            FeedbackModel jobs")
        self.assertIn("sample.Demo.PreviewView.Flips = true; sample.Demo.PreviewView.Refresh();", chrome[on:chrome.index("\n        }\n", on)])

    def test_the_shell_carries_the_rows_and_the_wipe_reads_unavailable(self):
        rows = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn("|| ((command == FreeViews.PinRow || command == FreeViews.ReturnRow) && Views != null)\n        || command == FreeViews.WipeRow;", rows)
        for needs in ("FreeViews.PinRow => Views?.PinReason(argument),", "FreeViews.ReturnRow => Views?.ReturnReason(argument),",
                      "FreeViews.WipeRow => FreeViews.WipeReason,", "if (command == FreeViews.WipeRow) return;",
                      "string? refused = command == FreeViews.PinRow ? views.Pin(argument, out said) : views.Return(argument, out said);"):
            self.assertIn(needs, rows)
        views = text(LAB / "app" / "Chrome" / "Model" / "FreeViews.cs")
        self.assertIn('public const string WipeReason = "the split wipe needs two states drawn in one pane, a core change (ADR-D03.17); hold Flip in the preview view to compare two states";', views)
        chrome = text(PROJECT / "ShellChrome.cs")
        on = chrome.index("if (ShellJumble.On && sample != null)\n        {\n            FeedbackModel jobs")
        block = chrome[on:chrome.index("\n        }\n", on)]
        self.assertIn("var freeViews = new FreeViews();", block)
        self.assertEqual(chrome.count("RowsC.Views = "), 1)
        self.assertIn("RowsC.Views = freeViews;", block)

    def test_the_checks_are_registered(self):
        tests = text(LAB / "tests" / "D03CTests.cs")
        for name in ("D03C15APinnedViewKeepsItsSource", "D03C15TheHeldFlipShowsTheOtherState"):
            self.assertEqual(tests.count(f'("{name}", {name}),'), 1, name)
        ui = text(LAB / "app" / "Live" / "D03UiC.cs")
        self.assertEqual(ui.count("APinnedViewKeepsItsSourceAndTheFlipIsHeld(host, frame, fault)"), 1)
        self.assertIn("static void APinnedViewKeepsItsSourceAndTheFlipIsHeld(", ui)


class C16StylesAfterAnAdoption(unittest.TestCase):
    """C16 (ADR-D03's section 9, item 4; D02-18): the core drops the per-piece style at each adoption. The shell sends
    the adopted revision's words as before, and the outline words that follow the pieces go ahead to a revision that is
    handed out but not adopted yet, so its first frame draws them. The rule is the console test's
    (D03C16AnAdoptedRevisionsFirstFrameDrawsTheStyleWords, which failed on the old rule); these pin the rule, the
    shell's style path and what the held send may carry."""

    def test_the_rule_sends_ahead_to_a_pending_revision(self):
        sends = text(LAB / "app" / "Chrome" / "Model" / "StyleSends.cs")
        self.assertIn("public static (bool Adopted, bool Held) Plan(ulong adopted, ulong pending, ulong sentAdopted, ulong sentHeld, bool changed) =>", sends)
        self.assertIn("(changed || adopted != sentAdopted, pending != 0 && (changed || pending != sentHeld));", sends)
        # The host's contract, which the console test's stand-in follows.
        library = text(PROJECT / "HostLibrary.cs")
        self.assertIn("one for a revision handed out but not adopted yet is held and set", library)
        self.assertIn("The core drops it at the next adoption", library)

    def test_the_style_path_follows_the_rule(self):
        style = text(PROJECT / "D02" / "ShellStyle.cs")
        apply = style[style.index("public static int Apply(HostLibrary library, IntPtr host, ulong revision, ulong? bound)"):style.index("private static (int? Hovered, int? Selected) PieceMarks(byte[] outline)")]
        self.assertIn("ulong pending = PendingAfter(revision);", apply)
        self.assertIn("var (sendAdopted, sendHeld) = StyleSends.Plan(revision, pending, _revision, _held.For, _dirty || ShellSlice.Restyle);", apply)
        # The adopted revision's send is as it was: skipped only when nothing changed at the same revision.
        self.assertLess(apply.index("if (!sendAdopted)"), apply.index("bool stateStyle = JumbleStyle.BoundFor(bound, revision);"))
        self.assertNotIn("revision == _revision", apply)
        # The held send follows a sent or an unchanged adopted style, never a refused one: both exits come after it.
        self.assertEqual(apply.count("if (sendHeld) SendHeld(library, host, pending);"), 2)
        self.assertLess(apply.index("_dirty = false;"), apply.rindex("if (sendHeld) SendHeld(library, host, pending);"))
        # Both passes draw the pieces' own outlines by the model's one rule.
        self.assertEqual(style.count("StyleSends.Marks(outline, hovered, selected, ShellError.Pieces);"), 1)
        self.assertEqual(style.count("StyleSends.Held(PieceCount, hovered, selected, ShellError.Pieces, SentHeight)"), 1)

    def test_the_held_send_carries_only_what_follows_the_pieces(self):
        # After the read of block 4: the bytes and the record are the model's, so the console test drives them
        # (D03C16TheHeldSendCarriesThePieceMarksOnce); the shell's SendHeld only hands them to the host.
        style = text(PROJECT / "D02" / "ShellStyle.cs")
        held = style[style.index("private static void SendHeld(HostLibrary library, IntPtr host, ulong pending)"):]
        held = held[:held.index("\n    }\n") + 7]
        self.assertIn("var (hovered, selected) = Picked();", held)
        self.assertIn("_held.Send(pending, StyleSends.Held(PieceCount, hovered, selected, ShellError.Pieces, SentHeight),", held)
        self.assertIn("(ahead, outline) => library.SetPieceStyle(host, ahead, HostLibrary.StyleOutline, outline, false));", held)
        # Nothing of the bound state goes ahead: its state is not known before the bind.
        for state in ("_tintOutline", "_tintFill", "_lines", "_cut", "_global", "_local", "MovedNow", "StyleFill", "SetViewStyle", "ShellTurn.Flash"):
            self.assertNotIn(state, held, state)
        self.assertIn("public static ulong HeldFor => _held.For;", style)
        self.assertIn("public static int HeldCode => _held.Code;", style)
        picked = style[style.index("private static (int? Hovered, int? Selected) Picked() =>"):style.index("private static readonly HeldSend _held = new();")]
        for own in ("ShellPick.Hover", "ShellPick.Selection", "hover.Piece < PieceCount", "selection.Piece < PieceCount"):
            self.assertIn(own, picked)
        # The model: the words, their order, the height mode's packing, and a send that counts as tried at once.
        sends = text(LAB / "app" / "Chrome" / "Model" / "StyleSends.cs")
        self.assertIn("public const byte Selected = 1, Hovered = 2, Error = 0x10;", sends)
        self.assertIn("public const byte StyleError = 0x10;", text(PROJECT / "HostLibrary.cs"))
        self.assertIn("public const byte Selected = StyleSends.Selected, Hovered = StyleSends.Hovered;", style)
        marks = sends[sends.index("public static void Marks("):sends.index("public static byte[] Held(")]
        self.assertLess(marks.index("outline[hover] = Hovered;"), marks.index("outline[pick] = Selected;"))
        self.assertLess(marks.index("outline[pick] = Selected;"), marks.index("outline[piece] |= Error;"))
        made = sends[sends.index("public static byte[] Held("):sends.index("public sealed class HeldSend")]
        self.assertIn("outline[piece] = JumbleStyle.Encode(outline[piece], 0, true, OverlayInk.None, false, false).Outline;", made)
        record = sends[sends.index("public sealed class HeldSend"):]
        self.assertLess(record.index("For = pending;"), record.index("Code = send(pending, outline);"))
        rows = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn('views["style_held"] = ', rows)
        self.assertIn('["revision"] = ShellStyle.HeldFor,', rows)

    def test_the_check_is_registered(self):
        tests = text(LAB / "tests" / "D03CTests.cs")
        for name in ("D03C16AnAdoptedRevisionsFirstFrameDrawsTheStyleWords", "D03C16TheHeldSendCarriesThePieceMarksOnce"):
            self.assertEqual(tests.count(f'("{name}", {name}),'), 1, name)
        self.assertIn("private sealed class C16Host", tests)


class C17PanelStates(unittest.TestCase):
    """C17 (ADR-D03.10, .11; T1-Q6 (a), T1-K2; D03-P-12, P-34): a panel's content and its activity are two axes where
    the shell turns them on with D02. The model is the console tests' (D03C17...), the plate, the stripes and the
    tab's ring are the d03-ui lane's; these pin the shell's wiring, the script and its expectation."""

    def setUp(self):
        self.c = imported("d03_c")
        self.script = json.loads(text(SHELL / "d02_scripts" / "d03-c-panels.json"))

    def good(self) -> list[dict]:
        names = ("console", "history.sample", "inspector", "scripts", "tasks")
        said = {2: {"tasks": "ready+busy"}, 3: {"tasks": "ready+armed"}}
        for step, word in self.c.PANELS_DEMO:
            said[step] = {name: word for name in names}
        said[10] = said[9]; said[12] = said[11]
        said[13] = said[14] = {name: "stale" if name == "scripts" else "stale+busy" for name in names}
        return [{"step": index, "do": step, "sample": True, "errors": {"lamp": True, "count": 0, "failures": 0, "last": None},
                 "d03": {"c_views": {"panels": dict(said.get(index, {}))}}} for index, step in enumerate(self.c.PANELS_STEPS)]

    def test_the_script_plays_the_expected_steps_in_sample_mode_on_the_base_puzzle(self):
        run = imported("d02_run")
        self.assertEqual(played(self.script), self.c.PANELS_STEPS)
        self.assertEqual((self.script["name"], self.script["puzzle"]), ("d03-c-panels", "jumble-off"))
        self.assertIn("d03-c-panels", run.IN_SAMPLE_MODE)
        self.assertNotIn("d03-c-panels", run.ON_FIXTURE)

    def test_the_expectation_reads_the_two_axes(self):
        expect = imported("d02_run").EXPECT["d03-c-panels"]
        self.assertEqual(expect(self.good(), {}, None), [])
        # One axis: the fifth demo state replaces stale, so no panel is stale and busy together.
        one = self.good()
        for step in (11, 12):
            one[step]["d03"]["c_views"]["panels"] = {name: "busy" for name in one[step]["d03"]["c_views"]["panels"]}
        self.assertTrue(any("step 11: the panels read" in problem for problem in expect(one, {}, None)))
        unarmed = self.good(); unarmed[3]["d03"]["c_views"]["panels"]["tasks"] = "ready+busy"
        self.assertTrue(any("step 3: the Tasks panel reads 'ready+busy'" in problem for problem in expect(unarmed, {}, None)))
        running = self.good(); running[4]["d03"]["c_views"]["panels"]["tasks"] = "ready+busy"
        self.assertTrue(any("step 4: the Tasks panel reads" in problem for problem in expect(running, {}, None)))
        cleared = self.good(); cleared[13]["d03"]["c_views"]["panels"]["scripts"] = "ready"
        self.assertTrue(any("step 13: Cancel beside Scripts left" in problem for problem in expect(cleared, {}, None)))
        kept = self.good(); kept[15]["d03"]["c_views"]["panels"] = {"tasks": "stale"}
        self.assertTrue(any("step 15: the last F12 left" in problem for problem in expect(kept, {}, None)))
        outside = self.good(); outside[5]["sample"] = False
        self.assertIn("a step ran outside sample mode", expect(outside, {}, None))
        missed = self.good(); missed[4]["do"] += " (not found)"
        self.assertTrue(any("the steps written were" in problem for problem in expect(missed, {}, None)))
        lit = self.good(); lit[6]["errors"] = {"lamp": True, "count": 1, "failures": 1, "last": "FileNotFoundException"}
        self.assertTrue(any("step 6: the error lamp" in problem for problem in expect(lit, {}, None)))

    def test_each_click_finds_a_control_the_frame_names(self):
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        self.assertIn("tab.Name = \"DockTab_\" + panel.Id.Replace('.', '_');", frame)
        self.assertIn('run.Name = "RunSampleTask";', text(LAB / "app" / "Live" / "SampleInspect.cs"))
        box = text(LAB / "app" / "Chrome" / "Ui" / "PanelStateBox.cs")
        self.assertIn("public static string CancelName(string id) => \"PanelCancel_\" + id.Replace('.', '_');", box)
        self.assertIn("cancel.Name = CancelName(id); cancel.FocusMode = Control.FocusModeEnum.All;", box)
        self.assertIn('frame.HostKeys["F12"] = () => ShowPanelState(panelState + 1);', text(LAB / "app" / "Live" / "SampleMount.cs"))
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn('(DockSide.Left, "scripts", "Scripts", "panel.scripts")', chrome)
        self.assertIn('(DockSide.Bottom, "tasks", "Tasks", "panel.tasks")', chrome)

    def test_the_shell_turns_the_axes_on_with_d02_and_shows_the_sample_jobs(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("frame.PanelStates.TwoAxes = ShellJumble.On;", chrome)
        sample = chrome[chrome.index("FeedbackModel jobs = sample.Inspect.Feedback;"):]
        sample = sample[:sample.index("        Run = Execute;")]
        for line in ('var jobPanels = new Dictionary<string, string>(StringComparer.Ordinal) { ["tasks"] = "tasks", ["script"] = "scripts" };',
                     "jobs.Changed += () => PanelJobs.Show(panelStates, jobs, jobPanels);",
                     "panelStates.Asked += (id, action) => { if (action == PanelStates.Cancel && PanelJobs.Cancel(panelStates, jobs, id) is { } cancelled) frame.Say(cancelled); };",
                     "PanelJobs.Show(panelStates, jobs, jobPanels);\n        }"):
            self.assertIn(line, sample)
        mount = text(LAB / "app" / "Live" / "SampleMount.cs")
        self.assertIn("if (action == PanelStates.Cancel) return; frame.PanelStates.Set(id, PanelCondition.Ready);", mount)
        # Look Lab's own host keeps one axis, and the frame shows the tabs' activity only with two.
        self.assertNotIn("TwoAxes", text(LAB / "app" / "Live" / "LabFrame.cs"))
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        self.assertIn("PanelStates.Changed += () => { if (PanelStates.TwoAxes && !dirty && IsInstanceValid(this)) ShowActivity(); };", frame)
        self.assertIn("if (PanelStates.TwoAxes) ShowActivity();", frame)
        self.assertEqual(frame.count("ShowActivity()"), 3)

    def test_the_dump_names_each_panel_that_is_not_ready_and_idle(self):
        c = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn('["panels"] = Frame?.Invoke() is { } framed && GodotObject.IsInstanceValid(framed) ? Panels(framed.PanelStates) : null,', c)
        self.assertIn("if (states.Says(id) is var says && says != PanelStates.Id(PanelCondition.Ready)) said[id] = says;", c)
        model = text(LAB / "app" / "Chrome" / "Model" / "PanelStates.cs")
        self.assertIn('public string Says(string id) => Id(Of(id).Condition) + (BusyOf(id) == null ? "" : Armed(id) ? "+" + EscArm.Word : "+busy");', model)
        self.assertIn('public const string Word = "armed";', text(LAB / "app" / "Chrome" / "Model" / "EscArm.cs"))

    def test_a_refused_or_budget_stopped_slot_is_never_the_error_plate(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "PanelStates.cs")
        slot = model[model.index("public static (PanelCondition? Content, bool Busy) OfSlot(SlotState slot)"):]
        slot = slot[:slot.index("};")]
        self.assertEqual(slot.count("PanelCondition.Error"), 1)
        self.assertIn("SlotState.Error => (PanelCondition.Error, false),", slot)
        self.assertNotIn("SlotState.Refused", slot)
        self.assertNotIn("SlotState.BudgetStopped", slot)
        self.assertIn("_ => (PanelCondition.Ready, false),", slot)
        self.assertIn("public enum SlotState { Empty, Pending, Ready, Stale, Refused, BudgetStopped, Error }", text(LAB / "app" / "Chrome" / "Model" / "ToolSlots.cs"))

    def test_the_console_tests_and_the_lane_check_are_registered(self):
        tests = text(LAB / "tests" / "D03CTests.cs")
        for name in ("D03C17APanelsContentAndActivityAreTwoAxes", "D03C17ARefusedOrBudgetStoppedSlotIsNeverTheErrorPlate", "D03C17TheJobsShowOnTheirPanels"):
            self.assertEqual(tests.count(f'("{name}", {name}),'), 1, name)
        lane = text(LAB / "app" / "Live" / "D03UiC.cs")
        self.assertIn("        APanelsPlateStripesAndRing(host, frame, fault);\n", lane)
        self.assertIn('GD.Print("LOOKLAB_D03_PANEL_AXES plates=3 tab=" + id);', lane)


class C18PaneDrag(unittest.TestCase):
    """C18 (ADR-D03.3; T1-Q1 (a); D03-F-03, F-04): a pane or tab drag draws its drop zones and says a refused zone's
    reason before the release, and "Move pane" is the keyboard's move (the draft row pane.move, CR-D03-11). The model
    is the console tests' (D03C18...), the drag layer is the d03-ui lane's; these pin the row, the shell's wiring, the
    script and its expectation."""

    def setUp(self):
        self.c = imported("d03_c")
        self.script = json.loads(text(SHELL / "d02_scripts" / "d03-c-panes.json"))

    def good(self) -> list[dict]:
        rows = []
        for index, step in enumerate(self.c.PANES_STEPS):
            said = self.c.PANES_SAID.get(index)
            rows.append({"step": index, "do": step, "sample": True, "errors": {"lamp": True, "count": 0, "failures": 0, "last": None},
                         "lines": [["frame", said]] if said else [], "d03": {"c_views": {"centre": self.c.PANES_CENTRES[index]}}})
        return rows

    def test_the_script_plays_the_expected_steps_in_sample_mode_on_the_base_puzzle(self):
        run = imported("d02_run")
        self.assertEqual(played(self.script), self.c.PANES_STEPS)
        self.assertEqual(len(self.c.PANES_CENTRES), len(self.c.PANES_STEPS))
        self.assertEqual((self.script["name"], self.script["puzzle"]), ("d03-c-panes", "jumble-off"))
        self.assertIn("d03-c-panes", run.IN_SAMPLE_MODE)
        self.assertNotIn("d03-c-panes", run.ON_FIXTURE)

    def test_the_expectation_reads_the_centre_and_what_the_frame_says(self):
        expect = imported("d02_run").EXPECT["d03-c-panes"]
        self.assertEqual(expect(self.good(), {}, None), [])
        stuck = self.good(); stuck[2]["d03"]["c_views"]["centre"] = "[pair | history.view]"
        self.assertTrue(any("step 2: the centre is '[pair | history.view]'" in problem for problem in expect(stuck, {}, None)))
        moved = self.good(); moved[5]["d03"]["c_views"]["centre"] = "[history.view+pair]"
        self.assertTrue(any("step 5: the centre is" in problem for problem in expect(moved, {}, None)))
        silent = self.good(); silent[5]["lines"] = []
        self.assertTrue(any("step 5: the frame does not say" in problem for problem in expect(silent, {}, None)))
        outside = self.good(); outside[1]["sample"] = False
        self.assertIn("a step ran outside sample mode", expect(outside, {}, None))
        missed = self.good(); missed[3]["do"] += " (unavailable)"
        self.assertTrue(any("the steps written were" in problem for problem in expect(missed, {}, None)))
        lit = self.good(); lit[6]["errors"] = {"lamp": True, "count": 1, "failures": 1, "last": "InvalidOperationException"}
        self.assertTrue(any("step 6: the error lamp" in problem for problem in expect(lit, {}, None)))

    def test_the_words_the_script_expects_are_the_models(self):
        moves = text(LAB / "app" / "Chrome" / "Model" / "PaneDrops.cs")
        self.assertIn('public const string Row = "pane.move", PairName = "views";', moves)
        self.assertIn('public const string ArgumentWords = "it takes left, right, up or down, and a pane\'s name after a colon";', moves)
        self.assertIn('public const string NoPane = "no other pane is open: the views fill the centre";', moves)
        self.assertIn('("left", DropZone.Left, "the left edge"), ("up", DropZone.Top, "the top edge"), ("right", DropZone.Right, "the right edge"), ("down", DropZone.Bottom, "the bottom edge"),', moves)
        self.assertIn('return model.MoveToEdge(pane, edge) ? title(pane) + ": moved to " + Edges.First(e => e.Zone == edge).Says : null;', moves)
        self.assertIn('node.IsSplit ? "[" + Describe(node.A!) + (node.Horizontal ? " | " : " / ") + Describe(node.B!) + "]" : string.Join("+", node.Tabs);', moves)
        self.assertIn('public const string Pane = "history.view", Title = "History view";', text(LAB / "app" / "Chrome" / "Model" / "HistoryViews.cs"))
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        self.assertIn('public string PaneTitle(string id) => id == FrameModel.Pair ? "the views" : panes.TryGetValue(id, out Pane? pane) ? pane.Title : id;', frame)

    def test_the_row_is_a_draft_row_with_no_key(self):
        drafts = json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))
        row = {row["id"]: row for row in drafts["commands"]}["pane.move"]
        self.assertEqual((row["label"], row["kind"], row["request"], row["contexts"]), ("Move pane", "workspace", "CR-D03-11", ["any"]))
        self.assertIn("Argument: ", row["note"])
        table = {row["id"] for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertNotIn("pane.move", table)
        over = json.loads(text(LAB / "data" / "design" / "keymap-d03.json"))["bindings"]
        self.assertEqual([binding for binding in over if binding["command"] == "pane.move"], [])
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        self.assertIn("| CR-D03-11 | `pane.move`", framework)

    def test_the_shell_carries_the_row_and_turns_the_drag_on_with_d02(self):
        c = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn("|| (command == PaneMoves.Row && Frame?.Invoke() != null)\n", c)
        self.assertIn("PaneMoves.Row => Frame?.Invoke() is { } framed ? PaneMoves.Reason(framed.Model, argument) : PaneMoves.NoPane,", c)
        self.assertIn("if (Frame?.Invoke() is { } framed && PaneMoves.Run(framed.Model, argument, framed.PaneTitle) is { } moved) framed.Say(moved);", c)
        self.assertIn('["centre"] = Frame?.Invoke() is { } arranged && GodotObject.IsInstanceValid(arranged) ? PaneMoves.Describe(arranged.Model.Centre) : null,', c)
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("frame.PaneDrags = ShellJumble.On;", chrome)
        self.assertNotIn("PaneDrags", text(LAB / "app" / "Live" / "LabFrame.cs"))

    def test_the_frame_starts_a_drag_only_where_its_host_turned_it_on(self):
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        self.assertEqual(frame.count("if (PaneDrags) PaneDrag.Follow("), 2)
        self.assertIn("if (PaneDrags) PaneDrag.Follow(tab, id);", frame)
        self.assertIn("if (PaneDrags) PaneDrag.Follow(rest, active);", frame)
        self.assertIn("set { if (value != paneDrags) { paneDrags = value; dirty = true; } }", frame)
        # The pair is a target and never a handle: it has no tab, so no drag starts on it.
        self.assertIn("if (node.Tabs.Contains(FrameModel.Pair)) { Control pair = PairControl(); paneGroups.Add((pair, node)); return pair; }", frame)
        layer = text(LAB / "app" / "Chrome" / "Ui" / "PaneDrag.cs")
        self.assertIn("Reason = own != null ? own.Reason(target, zone) : frame.Model.DropReason(pane, target, zone);", layer)
        self.assertIn("return drop && pane != null && target != null && zone is { } to && (with != null ? with.Drop(target, to) : frame.Model.Drop(pane, target, to));", layer)
        self.assertIn("case InputEventKey { Pressed: true, Keycode: Key.Escape }: End(false); GetViewport()?.SetInputAsHandled(); break;", layer)
        model = text(LAB / "app" / "Chrome" / "Model" / "Frame.cs")
        self.assertIn("if (DropReason(pane, target, zone) is { } reason) return Refuse(reason);", model)

    def test_the_console_tests_and_the_lane_check_are_registered(self):
        tests = text(LAB / "tests" / "D03CTests.cs")
        for name in ("D03C18ADropSaysItsReasonBeforeItIsMade", "D03C18TheDropZonesOfATarget", "D03C18MovePaneTakesAPaneToAnEdge"):
            self.assertEqual(tests.count(f'("{name}", {name}),'), 1, name)
        lane = text(LAB / "app" / "Live" / "D03UiC.cs")
        self.assertIn("        APaneDragDrawsItsDropZones(frame, fault);\n", lane)
        self.assertIn('GD.Print("LOOKLAB_D03_PANE_DRAG drops=2 refused=1");', lane)


class C19LayoutKeeps(unittest.TestCase):
    """C19 (ADR-D03.4, .5; T1-Q2 (a), T1-Q3 (a); D03-F-11; CR-D03-8): each layout keeps its working arrangement for the
    session, only "Save as" writes the user's store, only "Reset" restores a layout's own arrangement, and the
    session's layout takes effect once with one notice. The rules are the console tests' (D03C19...), the bar is the
    d03-ui lane's; these pin the rows, the shell's wiring, the script and its expectation."""

    def setUp(self):
        self.c = imported("d03_c")
        self.script = json.loads(text(SHELL / "d02_scripts" / "d03-c-layouts.json"))

    def good(self) -> list[dict]:
        rows, centre = [], "pair"
        for index, step in enumerate(self.c.LAYOUTS_STEPS):
            in_use, rearranged, saved, writes = self.c.LAYOUTS_KEPT[index]
            centre = self.c.LAYOUTS_CENTRES.get(index, centre)
            said = self.c.LAYOUTS_SAID.get(index)
            rows.append({"step": index, "do": step, "sample": True, "errors": {"lamp": True, "count": 0, "failures": 0, "last": None},
                         "lines": [["frame", said]] if said else [],
                         "d03": {"c_views": {"centre": centre, "layouts": {"in_use": in_use, "rearranged": rearranged, "saved": list(saved),
                                                                         "writes": writes, "session": index < 13}}}})
        return rows

    def test_the_script_plays_the_expected_steps_in_sample_mode_on_the_base_puzzle(self):
        run = imported("d02_run")
        self.assertEqual(played(self.script), self.c.LAYOUTS_STEPS)
        self.assertEqual(len(self.c.LAYOUTS_KEPT), len(self.c.LAYOUTS_STEPS))
        self.assertEqual((self.script["name"], self.script["puzzle"]), ("d03-c-layouts", "jumble-off"))
        self.assertIn("d03-c-layouts", run.IN_SAMPLE_MODE)
        self.assertNotIn("d03-c-layouts", run.ON_FIXTURE)
        # The store is written once in the whole script: by the one Save as that is not refused.
        self.assertEqual([kept[3] for kept in self.c.LAYOUTS_KEPT], [0] * 5 + [1] * 10)

    def test_the_expectation_reads_what_each_layout_keeps_and_what_the_frame_says(self):
        expect = imported("d02_run").EXPECT["d03-c-layouts"]
        self.assertEqual(expect(self.good(), {}, None), [])
        lost = self.good(); lost[3]["d03"]["c_views"]["layouts"]["rearranged"] = False
        self.assertTrue(any("step 3: the layouts are ('solve', False, [], 0)" in problem for problem in expect(lost, {}, None)))
        reset = self.good(); reset[3]["d03"]["c_views"]["centre"] = "pair"
        self.assertTrue(any("step 3: the centre is 'pair'" in problem for problem in expect(reset, {}, None)))
        saved = self.good(); saved[4]["d03"]["c_views"]["layouts"]["writes"] = 1
        self.assertTrue(any("step 4: the layouts are" in problem for problem in expect(saved, {}, None)))
        unsaved = self.good(); unsaved[5]["d03"]["c_views"]["layouts"]["saved"] = []
        self.assertTrue(any("step 5: the layouts are" in problem for problem in expect(unsaved, {}, None)))
        kept = self.good(); kept[7]["d03"]["c_views"]["layouts"]["rearranged"] = True
        self.assertTrue(any("step 7: the layouts are" in problem for problem in expect(kept, {}, None)))
        silent = self.good(); silent[9]["lines"] = []
        self.assertTrue(any("step 9: the frame does not say 'Gallery: the session's layout is loaded" in problem.replace('"', "'") for problem in expect(silent, {}, None)))
        on = self.good(); on[13]["d03"]["c_views"]["layouts"]["session"] = True
        self.assertTrue(any("step 13: the session's switch is True" in problem for problem in expect(on, {}, None)))
        none = self.good(); none[2]["d03"]["c_views"]["layouts"] = None
        self.assertTrue(any("step 2: the layouts are (None, None, None, None)" in problem for problem in expect(none, {}, None)))
        outside = self.good(); outside[1]["sample"] = False
        self.assertIn("a step ran outside sample mode", expect(outside, {}, None))
        missed = self.good(); missed[10]["do"] += " (unavailable)"
        self.assertTrue(any("the steps written were" in problem for problem in expect(missed, {}, None)))
        lit = self.good(); lit[12]["errors"] = {"lamp": True, "count": 1, "failures": 1, "last": "JsonException"}
        self.assertTrue(any("step 12: the error lamp" in problem for problem in expect(lit, {}, None)))

    def test_the_words_the_script_expects_are_the_models(self):
        keeps = text(LAB / "app" / "Chrome" / "Model" / "LayoutKeeps.cs")
        self.assertIn('public const string UserPrefix = "user:", Format = "magic600-layouts";', keeps)
        # A saved layout's name is one name in any case, and so is its id in what the session keeps for it.
        for held in ("Dictionary<string, string> working", "Dictionary<string, string> session", "HashSet<string> opened"):
            self.assertIn("private readonly " + held + " = new(StringComparer.OrdinalIgnoreCase);", keeps)
        self.assertIn('public const string SaveRow = "workspace.set", SaveArgument = "save:", SessionArgument = "session:";', keeps)
        self.assertIn('public const string ExportRow = "file.layout.export", CheckRow = "file.layout.check";', keeps)
        self.assertIn('public const string Switch = "Load the session\'s layout";', keeps)
        self.assertIn('public bool LoadSession { get; private set; } = true;', keeps)
        self.assertIn('return name + " is a preset\'s name; a saved layout takes another";', keeps)
        self.assertIn('public static string SavedLine(string name, bool over) => (over ? "Saved over the layout " : "Saved as the layout ") + name;', keeps)
        self.assertIn('if (id == inUse ? !rearranged : Working(id) == null) return name(id) + " is " + (preset(id) ? "at its preset" : "as it was saved") + " already";', keeps)
        self.assertIn('public static string SessionNotice(string layout) => layout + ": the session\'s layout is loaded; Reset restores the layout\'s own";', keeps)
        self.assertIn('public string ExportLine(string path) => "Exported " + Count(names.Count) + " to " + path;', keeps)
        self.assertIn('return reason == null ? path + ": " + Count(layouts.Count) + ", each a legal arrangement" : Refused(path, reason);', keeps)
        self.assertIn('public static string Refused(string path, string reason) => path + " is refused whole: " + reason;', keeps)
        self.assertIn('return Switch + ": " + (on ? "on; a layout first opens as the session left it" : "off; a layout opens at its own arrangement");', keeps)
        self.assertIn('public const string SampleLayout = "gallery", SampleFile = "sample-layouts.json", DamagedFile = "damaged-layouts.json";', keeps)
        self.assertIn('[DamagedFile] = File(("Wide views", wide), ("Editor over views", tabbed.ToJsonString())),', keeps)
        # The frame's one check of a whole centre says the words, after the route's name (the outside review's A-9).
        frame = text(LAB / "app" / "Chrome" / "Model" / "Frame.cs")
        self.assertIn('if (pairGroup.Tabs.Count != 1) return what + " tabs a pane over the Global and Local views";', frame)
        self.assertIn('public const string StoredGives = "the stored arrangement", DropGives = "the layout the drop would give", '
                      'MoveGives = "the layout the move would give";', frame)
        self.assertIn("if (CentreReason(centre, StoredGives) is { } broken) return Refuse(broken);", frame)
        self.assertIn(": CentreReason(Dropped(pane, target, zone), DropGives);", frame)
        self.assertIn(": CentreReason(Moved(pane, zone), MoveGives);", frame)
        # The sample session's layout is on a layout that no other sample-mode script measures.
        gallery = {w["id"]: w for w in json.loads(text(LAB / "data" / "design" / "workspaces.json"))["workspaces"]}["gallery"]
        self.assertEqual((gallery["name"], gallery["arrangement"]["centre"]["ratio"]), ("Gallery", 0.3))

    def test_one_validator_checks_a_layout_on_every_route(self):
        keeps = text(LAB / "app" / "Chrome" / "Model" / "LayoutKeeps.cs")
        self.assertIn("return !probe.Apply(arrangement) ? probe.Refusal : ", keeps)
        self.assertIn("if (ArrangementReason(arrangement) is { } reason) return reason;", keeps)          # the session's layout
        self.assertIn("if (ArrangementReason(arrangement) is { } reason) throw J.Error(name, reason);", keeps)  # a file's layout
        self.assertIn("if (!model.Apply(own)) return false;", keeps)                                       # a layout's own

    def test_the_file_rows_are_draft_rows_and_the_reset_row_is_the_tables(self):
        drafts = {row["id"]: row for row in json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"]}
        export, check = drafts["file.layout.export"], drafts["file.layout.check"]
        self.assertEqual((export["label"], export["kind"], export["request"], export["contexts"]), ("Export layouts", "file", "CR-D03-8", ["any"]))
        self.assertEqual((check["label"], check["kind"], check["request"], check["contexts"]), ("Check layout file", "query", "CR-D03-8", ["any"]))
        table = {row["id"]: row for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        for row in (export, check):
            self.assertIn("Argument: ", row["note"])
            self.assertLessEqual(len(row["note"].split()), 30)
            self.assertNotIn(row["id"], table)
        # They mirror the key map's rows, which the table holds.
        self.assertEqual((table["file.keymap.export"]["kind"], table["file.keymap.check"]["kind"]), ("file", "query"))
        self.assertEqual((table["work.layout.reset"]["undo"], table["work.layout.set"]["undo"], table["workspace.set"]["label"]), ("layout", "layout", "Write workspace record"))
        over = json.loads(text(LAB / "data" / "design" / "keymap-d03.json"))["bindings"]
        self.assertEqual([b for b in over if b["command"] in ("file.layout.export", "file.layout.check", "work.layout.reset")], [])
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        self.assertIn('| CR-D03-8 | `file.layout.export`, "Export layouts" (kind file), and `file.layout.check`, "Check layout file" (kind query)', framework)

    def test_the_shell_gives_the_frame_what_a_layout_keeps_with_d02(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("if (ShellJumble.On) { frame.Keeps = new LayoutKeeps(); frame.ResetRow = RowsC.LayoutResetRow; }", chrome)
        self.assertIn('case "workspace.reset": frame.ResetWorkspace(); break;', chrome)
        self.assertIn('"workspace.set" when frame.Keeps != null && LayoutKeeps.SaveName(argument) is { } saveName => LayoutKeeps.NameReason(saveName, frame.PresetNames),', chrome)
        self.assertIn('case "workspace.set" when frame.Keeps is { } kept && LayoutKeeps.SwitchOf(argument) is { } load: frame.Say(kept.SetLoadSession(load)); break;', chrome)
        # The two forms come before the row's own arm, which reads every other argument as a layout's name.
        self.assertLess(chrome.index('case "workspace.set" when frame.Keeps != null && LayoutKeeps.SaveName(argument) is { } saveName:'), chrome.index('                case "workspace.set":\n'))
        self.assertIn("if (LayoutKeeps.SampleSession(frame.Workspaces) is { } left) layoutKeeps.SetSession(LayoutKeeps.SampleLayout, left);", chrome)
        c = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn('public const string LayoutResetRow = "work.layout.reset";', c)
        # ADR-D03 A20: the row that loads a layout file is carried beside the two.
        self.assertIn("|| ((command == LayoutResetRow || command == LayoutKeeps.ExportRow || command == LayoutKeeps.CheckRow || command == LayoutKeeps.ApplyRow) && Keeps != null)\n", c)
        self.assertIn("LayoutResetRow => Frame?.Invoke()?.ResetReason(argument),", c)
        self.assertIn("Frame?.Invoke()?.ResetWorkspace(LayoutKeeps.ResetLayout(argument));", c)
        self.assertIn("framed.Say(LayoutKeeps.CheckLine(argument, System.Text.Encoding.UTF8.GetString(bytes), framed.PresetNames, out bool refused), refused);", c)
        self.assertIn('["in_use"] = kept.Workspace, ["rearranged"] = kept.WorkspaceModified, ["saved"] = keeps.Saved.Select(id => keeps.Name(id)).ToArray(),', c)
        # Look Lab's own host keeps no layouts: its frame is as it was.
        for host in ("LabFrame.cs", "SampleMount.cs", "LabDemo.cs"):
            self.assertNotIn("Keeps", text(LAB / "app" / "Live" / host), host)

    def test_the_frame_keeps_layouts_only_for_a_host_that_asks(self):
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        self.assertIn("private LayoutKeeps? keeps;", frame)
        self.assertIn("if (entered && id == Workspace) { dirty = true; return true; }", frame)
        self.assertIn("if (!keeps.Enter(Model, entered ? Workspace : null, baseline, id, WorkspaceName(id), stored, out baseline, out string? said)) return false;", frame)
        self.assertIn("if (keeps == null) return id == Workspace && SelectWorkspace(id);", frame)
        self.assertIn('public string ResetRow { get; set; } = "workspace.reset";', frame)
        self.assertIn("reset.Pressed += () => { if (RowCommand != null) RowCommand(ResetRow, null); else ResetWorkspace(); };", frame)
        self.assertIn("if (keeps is { } kept)\n", frame)
        self.assertIn("foreach (string id in keeps?.Saved ?? Array.Empty<string>())", frame)
        layout = text(LAB / "app" / "Chrome" / "Ui" / "FrameLayout.cs")
        self.assertIn("new LayoutTracker(frame.WorkspaceName, frame.Flush, layout);", layout)
        self.assertIn("if (frame.HasWorkspace(parts[1])) frame.SelectWorkspace(parts[1]);", layout)

    def test_the_console_tests_and_the_lane_check_are_registered(self):
        tests = text(LAB / "tests" / "D03CTests.cs")
        for name in ("D03C19ALayoutKeepsItsWorkingArrangement", "D03C19OnlySaveAsWritesTheUsersStore", "D03C19TheSessionsLayoutLoadsOnceAndSaysSo"):
            self.assertEqual(tests.count(f'("{name}", {name}),'), 1, name)
        lane = text(LAB / "app" / "Live" / "D03UiC.cs")
        self.assertIn("        ALayoutKeepsItsArrangement(frame, fault);\n", lane)
        self.assertIn('GD.Print("LOOKLAB_D03_LAYOUT_KEEPS saved=" + keeps.Saved.Count + " writes=" + keeps.Writes + " session=1");', lane)


class C20LayoutPreview(unittest.TestCase):
    """C20 (ADR-D03.6; T1-Q4 (a); D03-F-12): a layout that a program prepares is held as a preview, a chip in the top
    bar whose sheet is a schematic of named boxes with Apply and Dismiss; nothing applies without Apply, which is one
    named step of the layout history. The rules are the console tests' (D03C20...), the chip and the sheet are the
    d03-ui lane's; these pin the shell's wiring, the script and its expectation."""

    def setUp(self):
        self.c = imported("d03_c")
        self.script = json.loads(text(SHELL / "d02_scripts" / "d03-c-layout-preview.json"))

    def good(self) -> list[dict]:
        rows = []
        steps = {0: [1, "Opened"], 1: [2, "Arrange panes"], 2: [2, "Arrange panes"], 3: [2, "Arrange panes"], 4: [2, "Arrange panes"],
                 5: [3, "Arrange panes"], 6: [3, "Arrange panes"], 7: [3, "Arrange panes"], 8: [3, "Arrange panes"],
                 9: [4, self.c.PREVIEW_STEP], 10: [4, "Arrange panes"]}
        for index, step in enumerate(self.c.PREVIEW_STEPS):
            held = None
            if index in self.c.PREVIEW_HELD or index == 7:
                held = {"id": "layout.stacked", "name": "Stacked", "stale": self.c.PREVIEW_HELD.get(index, True), "closes": None,
                        "opens": None, "sheet": False}
            said = self.c.PREVIEW_SAID.get(index)
            rows.append({"step": index, "do": step, "sample": True, "errors": {"lamp": True, "count": 0, "failures": 0, "last": None},
                         "lines": [["frame", said]] if said else [],
                         "d03": {"c_views": {"layout_preview": held, "pair": "stacked" if index == 9 else "side", "layout_steps": steps[index]}}})
        return rows

    def test_the_script_plays_the_expected_steps_in_sample_mode_on_the_base_puzzle(self):
        run = imported("d02_run")
        self.assertEqual(played(self.script), self.c.PREVIEW_STEPS)
        self.assertEqual((self.script["name"], self.script["puzzle"]), ("d03-c-layout-preview", "jumble-off"))
        self.assertIn("d03-c-layout-preview", run.IN_SAMPLE_MODE)
        self.assertNotIn("d03-c-layout-preview", run.ON_FIXTURE)
        # The program is the sample's own layout program, whose entry arranges the pair.
        program = text(LAB / "data" / "samples" / "layout.6cs")
        self.assertIn("export command stacked() -> View effects [view] {\n    return arrange(pair(stacked, 0.5));", program)

    def test_the_expectation_reads_the_preview_the_pair_and_the_layout_history(self):
        expect = imported("d02_run").EXPECT["d03-c-layout-preview"]
        self.assertEqual(expect(self.good(), {}, None), [])
        moved = self.good(); moved[3]["d03"]["c_views"]["pair"] = "stacked"
        self.assertTrue(any("step 3: the pair is 'stacked', not 'side'" in problem for problem in expect(moved, {}, None)))
        none = self.good(); none[3]["d03"]["c_views"]["layout_preview"] = None
        self.assertTrue(any("step 3: the layout preview is (None," in problem for problem in expect(none, {}, None)))
        fresh = self.good(); fresh[5]["d03"]["c_views"]["layout_preview"]["stale"] = False
        self.assertTrue(any("step 5: the layout preview is" in problem for problem in expect(fresh, {}, None)))
        # The outside review of 8 December 2026, B-8: the panes a preview would close and open are its sheet's
        # lists, and the script never opens the sheet, so a dump that lists them holds what no screen showed.
        self.assertFalse(hasattr(self.c, "PREVIEW_OPENS"))
        for field, listed in (("opens", ["history.view"]), ("opens", []), ("closes", [])):
            shut = self.good(); shut[5]["d03"]["c_views"]["layout_preview"][field] = listed
            self.assertTrue(any("step 5: the layout preview is" in problem for problem in expect(shut, {}, None)), (field, listed))
        rows = text(PROJECT / "D03" / "RowsC.cs")
        for field, lists in (("closes", "Closes"), ("opens", "Opens")):
            self.assertIn(f'                ["{field}"] = previewing.PreviewSheet is {{ IsOpen: true }} ? previews.{lists}(preview.Value).ToArray() : null,\n', rows)
            self.assertEqual(rows.count(f"previews.{lists}("), 1)
        self.assertIn('                ["sheet"] = previewing.PreviewSheet is { IsOpen: true },\n', rows)
        # The chip shows the name and whether the preview is stale; the sheet shows the lists.
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        self.assertIn("Button chip = ChromeWidgets.Tool(LayoutPreviews.ChipText(prepared, stale), LayoutPreviews.ChipTip(prepared, stale)); chip.Name = PreviewChip;", frame)
        self.assertIn("PreviewSheet.Show(preview, previews.Boxes(preview.Value), previews.Closes(preview.Value), previews.Opens(preview.Value), "
                      "previews.Stale ? LayoutPreviews.StaleReason(preview) : null, LayoutTitle);", frame)
        applied = self.good(); applied[6]["d03"]["c_views"]["pair"] = "stacked"
        self.assertTrue(any("step 6: the pair is 'stacked'" in problem for problem in expect(applied, {}, None)))
        early = self.good(); early[4]["d03"]["c_views"]["layout_steps"] = [3, self.c.PREVIEW_STEP]
        problems = expect(early, {}, None)
        self.assertTrue(any("steps 3 and 4: the layout history moved" in problem for problem in problems))
        self.assertTrue(any("before Apply" in problem for problem in problems))
        nostep = self.good(); nostep[9]["d03"]["c_views"]["layout_steps"] = [3, "Arrange panes"]
        self.assertTrue(any("step 9: Apply is not one step named 'Layout preview: Stacked'" in problem for problem in expect(nostep, {}, None)))
        two = self.good(); two[9]["d03"]["c_views"]["layout_steps"] = [5, self.c.PREVIEW_STEP]
        self.assertTrue(any("step 9: Apply is not one step" in problem for problem in expect(two, {}, None)))
        kept = self.good(); kept[9]["d03"]["c_views"]["layout_preview"] = kept[8]["d03"]["c_views"]["layout_preview"]
        self.assertTrue(any("step 9: a layout preview is held" in problem for problem in expect(kept, {}, None)))
        stuck = self.good(); stuck[10]["d03"]["c_views"]["layout_steps"] = [4, self.c.PREVIEW_STEP]
        self.assertTrue(any("step 10: layout.undo did not step back" in problem for problem in expect(stuck, {}, None)))
        # U-8: no label of the shared UI is made clipped and then set to wrap. Godot gives a label that does both a
        # minimum height of one pixel, which is how the history view's pane read blank.
        made = re.compile(r"\b(\w+)\s*=\s*ChromeWidgets\.Text\([^;]*,\s*true\)")
        for source in sorted((LAB / "app" / "Chrome" / "Ui").glob("*.cs")):
            code = text(source).splitlines()
            for at, line in enumerate(code):
                for label in made.findall(line):
                    after = "\n".join(code[at:at + 6])
                    self.assertNotRegex(after, r"\b" + re.escape(label) + r"\.AutowrapMode\s*=\s*TextServer\.AutowrapMode\.(?!Off)",
                                        f"{source.name}:{at + 1}")
        # U-9: a layout that names the history view opens it again, and a pane is named in words.
        panel = text(LAB / "app" / "Chrome" / "Ui" / "HistoryViewPanel.cs")
        self.assertIn("else if (panel == null && named)", panel)
        self.assertIn("if (reopens != null && !reopens()) { frame.Model.Itself(() => frame.Model.Close(HistoryViews.Pane)); return; }", panel)
        self.assertIn("() => !ShellLocal.Plan.Jumble);", text(PROJECT / "ShellChrome.cs"))
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        self.assertIn('ChromeWidgets.Empty("pane.close", PaneName(active) + PaneNotOpen);', frame)
        self.assertNotIn("Pane not available", frame)
        # U-4, U-5, U-7, U-10, U-15, U-16, U-21: what does not fit a part scrolls there, and the bar has the design
        # system's width. A bar is as wide as its track's margins, so an empty track left every bar with no width.
        theme = text(LAB / "app" / "Chrome" / "Ui" / "ChromeTheme.cs")
        self.assertIn('var track = new StyleBoxEmpty(); track.SetContentMarginAll(t.Px("scrollbar.width") / 2f);', theme)
        self.assertIn('theme.SetStylebox("scroll", type, track);', theme)
        self.assertNotIn('theme.SetStylebox("scroll", type, new StyleBoxEmpty())', theme)
        # U-3: read-only text is in the text colour, and a document's text wraps in its pane.
        self.assertIn('theme.SetColor("font_readonly_color", type, text);', theme)
        self.assertRegex(text(LAB / "app" / "Chrome" / "Ui" / "DocumentTabs.cs"),
                         r'TextEdit text = new\(\) \{ Name = "DocumentText", Editable = false, [^;]*WrapMode = TextEdit\.LineWrappingMode\.Boundary \};')
        # U-5: a notebook cell's lines wrap in the dock.
        self.assertRegex(text(LAB / "app" / "Chrome" / "Ui" / "NotebookColumn.cs"),
                         r"var edit = new TextEdit \{ Name = EditName\(name\), ScrollFitContentHeight = true, [^;]*WrapMode = TextEdit\.LineWrappingMode\.Boundary \};")
        # U-6: a setup row's line wraps on its own line, with the row's two buttons under it.
        slot = text(LAB / "app" / "Chrome" / "Ui" / "SetupSlotView.cs")
        self.assertIn('Label line = ChromeWidgets.Text(lines[i], "ReadoutLabel"); line.Name = RowLineName;', slot)
        self.assertIn("row.AddChild(line); row.AddChild(act);", slot)
        self.assertNotIn('ChromeWidgets.Text(lines[i], "ReadoutLabel", true)', slot)
        # U-13: the applied layout's notice goes with the undo; both hosts withdraw it when a layout step is taken.
        stale = self.good(); stale[10]["lines"] = [["frame", self.c.PREVIEW_SAID[9]]]
        self.assertEqual(expect(stale, {}, None), ["step 10: the frame still says 'Applied the layout Stacked' after layout.undo"])
        self.assertIn("if (layoutTracker.Execute(command, argument) is { } still) frame.Say(still, true); "
                      "else frame.Unsay(LayoutPreviews.IsApplied);",
                      text(PROJECT / "ShellChrome.cs"))
        self.assertIn("if (Tracker.Execute(command, argument) is { } still) frame.Say(still, true); "
                      "else frame.Unsay(LayoutPreviews.IsApplied);",
                      text(LAB / "app" / "Live" / "LabDemo.cs"))
        # U-14, U-32: the script player lays the frame out after its own step, so a frame of the capture does not
        # pair the step's notice with the layout before it.
        self.assertIn("if (_wait != -1) _frame.Flush();", text(PROJECT / "D02" / "ShellJumble.cs"))
        # T-2: the rail's head is short, and the sentence it shortened is its tooltip.
        self.assertIn('head.Text = $" Orbits \u00b7 {(ByOrbitId ? "orbit-id order" : OrbitRailModel.OrderLabel)} \u00b7 {SolvingDemo.Mark}";',
                      text(LAB / "app" / "Chrome" / "Ui" / "OrbitRail.cs"))
        untracked = self.good()
        for row in untracked:
            row["d03"]["c_views"]["layout_steps"] = None
        self.assertTrue(any("step 9: Apply is not one step" in problem for problem in expect(untracked, {}, None)))
        silent = self.good(); silent[6]["lines"] = []
        self.assertTrue(any("step 6: the frame does not say" in problem for problem in expect(silent, {}, None)))
        outside = self.good(); outside[1]["sample"] = False
        self.assertIn("a step ran outside sample mode", expect(outside, {}, None))
        missed = self.good(); missed[9]["do"] += " (unavailable)"
        self.assertTrue(any("the steps written were" in problem for problem in expect(missed, {}, None)))

    def test_the_words_the_script_expects_are_the_models(self):
        previews = text(LAB / "app" / "Chrome" / "Model" / "LayoutPreviews.cs")
        self.assertIn('public const string ApplyRow = "work.layout.set", Argument = "preview:";', previews)
        self.assertIn('public const string NoPreview = "no layout is prepared", Same = "the layout is arranged so already";', previews)
        self.assertIn('public static string StaleReason(LayoutPreview preview) => "the layout changed after " + preview.Name + " was prepared; run " + preview.Id + " again";', previews)
        self.assertIn('Current == null ? NoPreview : id != null && id != Current.Id ? "no layout preview is named " + id : Stale ? StaleReason(Current) : null;', previews)
        self.assertIn('public static string PreparedLine(LayoutPreview preview) => preview.Name + ": a layout is prepared; its chip in the top bar opens it";', previews)
        self.assertIn('public const string AppliedWords = "Applied the layout ";', previews)
        self.assertIn("public static string AppliedLine(LayoutPreview preview) => AppliedWords + preview.Name;", previews)
        # The read of U-13: a layout step withdraws the applied layout's line and no other.
        self.assertIn("public static bool IsApplied(string notice) => notice.StartsWith(AppliedWords, StringComparison.Ordinal);", previews)
        self.assertIn('public static string StepName(LayoutPreview preview) => "Layout preview: " + preview.Name;', previews)
        scripts = text(LAB / "app" / "Live" / "LabScripts.cs")
        self.assertIn('if (Prepared(command, entry, "Stacked", model => model.SetPairArrangement("stacked", .5))) break;', scripts)
        self.assertIn('string id = entry.Program + "." + entry.Name;', scripts)

    def test_a_preview_holds_a_value_and_the_frames_validator_checks_it(self):
        previews = text(LAB / "app" / "Chrome" / "Model" / "LayoutPreviews.cs")
        self.assertIn("public sealed record LayoutPreview(string Id, string Name, string Source, string Value, int Revision);", previews)
        self.assertIn("if (!probe.Apply(value)) return probe.Refusal;", previews)             # a prepared value, on a copy
        self.assertIn("if (!model.Apply(Current!.Value)) return model.Refusal;", previews)    # Apply: the held value
        self.assertIn("public bool Stale => Current != null && Current.Revision != Revision;", previews)
        # Stale after any layout change (ADR-D03.6): the stored arrangement, the maximised pair and the host's part.
        self.assertIn('private string Signature() => model.Store() + "\\n" + (model.PairMaximised ? "maximised" : "") + "\\n" + rest?.Invoke();', previews)
        self.assertIn("public int Revision { get { Look(); return revision; } }", previews)
        self.assertIn("if (now != seen) { seen = now; revision++; }", previews)
        # A previews object that is let go listens to the frame model no more.
        self.assertIn("watch = Look;\n        model.Changed += watch;", previews)
        self.assertIn("public void Dispose() => model.Changed -= watch;", previews)
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        # The frame lets go of the previews it held (the read of block 6), and the same ones given again stay.
        self.assertIn("            if (ReferenceEquals(previews, value)) return;\n", frame)
        self.assertIn("if (previews != null) { previews.Changed -= KeepsChanged; previews.Rest = null; previews.Dispose(); }", frame)
        self.assertIn('Require(next.Revision == held + 2 && previews.Revision == let && frame.Previews == next, fault, "the previews the frame let go still listen to the frame model");',
                      text(LAB / "app" / "Live" / "D03UiC.cs"))
        self.assertIn("if (previews != null) { previews.Changed += KeepsChanged; previews.Rest = LayoutRest; }", frame)
        self.assertIn('private string LayoutRest() => Workspace + "\\n" + Tokens.Density + "\\n" + (Labels ? "labels" : "");', frame)
        self.assertEqual(frame.count("dirty = true; previews?.Look();"), 2)                    # the layout in use changed
        self.assertIn("frame.Previews = before; made?.Dispose();", text(LAB / "app" / "Live" / "D03UiC.cs"))
        # Nothing but Apply reaches the frame's model: Prepare, the schematic and Dismiss work on a copy or on nothing.
        self.assertEqual(previews.count("model.Apply("), 1)
        self.assertIn("copy.Apply(model.Store());", previews)

    def test_a_program_prepares_a_layout_only_where_the_frame_holds_previews(self):
        scripts = text(LAB / "app" / "Live" / "LabScripts.cs")
        self.assertIn("if (frame.Previews is not { } previews) return false;", scripts)
        self.assertEqual(scripts.count("if (Prepared(command, entry, "), 3)
        # Look Lab's own runs arrange the frame as they did.
        self.assertIn('demo.LayoutRun("Script: stacked", () => frame.Model.SetPairArrangement("stacked", .5)); frame.Say("Stacked"); break;', scripts)
        for host in ("LabFrame.cs", "SampleMount.cs", "LabDemo.cs"):
            self.assertNotIn("Previews =", text(LAB / "app" / "Live" / host), host)
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("if (ShellJumble.On) frame.Previews = new LayoutPreviews(frame.Model);", chrome)
        self.assertIn("RowsC.LayoutStep = (name, change) => sample.Demo.Tracker.Run(name, change);", chrome)

    def test_apply_is_the_layout_rows_and_one_named_step(self):
        a = text(PROJECT / "D03" / "RowsA.cs")
        self.assertIn("LayoutRow when LayoutPreviews.IdOf(argument) is { } previewed => GodotObject.IsInstanceValid(Frame) && Frame!.Previews is { } held ? held.ApplyReason(previewed) : LayoutPreviews.NoPreview,", a)
        self.assertIn("case LayoutRow when LayoutPreviews.IdOf(argument) is { } previewed && GodotObject.IsInstanceValid(Frame): RowsC.ApplyPreview(Frame!, previewed); break;", a)
        # The preview's arm comes before the arm that reads the argument as a layout's name.
        self.assertLess(a.index("case LayoutRow when LayoutPreviews.IdOf(argument)"), a.index("case LayoutRow when LayoutOf(argument) is { } layout"))
        self.assertLess(a.index("LayoutRow when LayoutPreviews.IdOf(argument) is { } previewed =>"), a.index("LayoutRow when LayoutOf(argument) == null =>"))
        c = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn("if (frame.Previews.ApplyReason(id) is { } reason) { frame.Say(reason, true); return; }", c)
        self.assertIn("if (LayoutStep != null) LayoutStep(LayoutPreviews.StepName(preview), Apply); else Apply();", c)
        self.assertIn('["layout_steps"] = LayoutSteps?.Invoke() is { } stepped ? new object?[] { stepped.Count, stepped.Newest } : null,', c)
        self.assertIn('["pair"] = Frame?.Invoke() is { } paired && GodotObject.IsInstanceValid(paired) ? paired.Model.PairArrangement : null,', c)
        self.assertIn("LayoutFiles = new MemoryDocumentStore(); LayoutStep = null; LayoutSteps = null;", c)
        table = {row["id"]: row for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertIn("a program may only prepare one as a layout preview", table["work.layout.set"]["note"])

    def test_the_frame_shows_the_chip_only_for_a_host_that_holds_previews(self):
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        self.assertIn("private LayoutPreviews? previews;", frame)
        self.assertIn("if (previews?.Current is { } prepared)\n", frame)
        self.assertIn("chip.Pressed += () => OpenLayoutPreview();", frame)
        self.assertIn("if (RowCommand != null) RowCommand(LayoutPreviews.ApplyRow, LayoutPreviews.Argument + shown.Id);", frame)
        sheet = text(LAB / "app" / "Chrome" / "Ui" / "LayoutPreviewSheet.cs")
        self.assertIn("public sealed partial class LayoutPreviewSheet : ChromeOverlay", sheet)
        self.assertIn("ApplyButton.Disabled = stale != null;", sheet)
        self.assertIn('case "Enter" or "Kp Enter": Apply(); return true;', sheet)
        self.assertIn('case "Delete": Dismiss(); return true;', sheet)
        self.assertIn("public void Apply() { if (Preview is { } preview && !ApplyButton.Disabled) Safe.Raise(Applied, preview); }", sheet)
        # The sheet draws and asks; it never arranges the frame.
        self.assertNotIn("Model.", sheet)

    def test_the_console_tests_and_the_lane_check_are_registered(self):
        tests = text(LAB / "tests" / "D03CTests.cs")
        for name in ("D03C20APreparedLayoutAppliesOnlyByApply", "D03C20TheSchematicNamesItsBoxesAndWhatCloses"):
            self.assertEqual(tests.count(f'("{name}", {name}),'), 1, name)
        lane = text(LAB / "app" / "Live" / "D03UiC.cs")
        self.assertIn("        APreparedLayoutIsAChipWithItsSchematic(frame, fault);\n", lane)
        self.assertIn('GD.Print("LOOKLAB_D03_LAYOUT_PREVIEW applied=2 dismissed=1 stale=1");', lane)


class C21LayoutChange(unittest.TestCase):
    """C21 (ADR-D03.8; T1-Q7 (a); D03-F-11): a layout, focus, maximise, density or labels step that the pointer did
    not make is named in one line of the layout row, and each changed cell carries a one-time mark in the slot
    layout.change; a burst is one line; the undo key shows only while the step is the newest. The rules are the
    console tests' (D03C21...), the line and the mark layer are the d03-ui lane's; these pin the frame's and the
    shell's wiring, the script and its expectation."""

    def setUp(self):
        self.c = imported("d03_c")
        self.script = json.loads(text(SHELL / "d02_scripts" / "d03-c-layout-change.json"))

    def good(self) -> list[dict]:
        rows = []
        cells = {1: ["dock:inspector", "dock:problems", "view:Global", "view:Local", "pane:preview+canvas", "pane:research"],
                 2: ["view:Global", "view:Local"], 3: ["dock:library", "view:Global", "view:Local", "pane:research"],
                 5: ["view:Global", "view:Local"], 6: ["view:Global", "view:Local", "pane:research"], 7: ["view:Global", "view:Local", "pane:research"],
                 8: ["dock:scripts", "view:Global", "view:Local", "pane:editor"]}
        for index, step in enumerate(self.c.CHANGE_STEPS):
            line = self.c.CHANGE_LINES.get(index)
            kind, rest = (line.split(": ", 1) + [None])[:2] if line else (None, None)
            parts = self.c.CHANGE_PARTS.get(index, (kind, None, None, None))
            marked = cells.get(index, [])
            rows.append({"step": index, "do": step, "sample": True, "errors": {"lamp": True, "count": 0, "failures": 0, "last": None}, "lines": [],
                         "d03": {"c_views": {"layout_change": {"line": line, "kind": parts[0], "what": parts[1], "others": parts[2], "key": parts[3],
                                                              "marked": list(marked), "drawn": list(marked)}}}})
        return rows

    def test_the_script_plays_the_expected_steps_in_sample_mode_on_the_base_puzzle(self):
        run = imported("d02_run")
        self.assertEqual(played(self.script), self.c.CHANGE_STEPS)
        self.assertEqual((self.script["name"], self.script["puzzle"]), ("d03-c-layout-change", "jumble-off"))
        self.assertIn("d03-c-layout-change", run.IN_SAMPLE_MODE)
        self.assertNotIn("d03-c-layout-change", run.ON_FIXTURE)
        # The keys the script presses are the D03 overlay's layout keys and the default keymap's one layout.undo key.
        overlay = json.loads(text(LAB / "data" / "design" / "keymap-d03.json"))["bindings"]
        bound = {(b["key"], b["context"]): (b["command"], b.get("argument")) for b in overlay}
        self.assertEqual(bound[("3", "global")], ("work.layout.set", "layout:analyse"))
        self.assertEqual(bound[("F", "global")], ("layout.focus.toggle", None))
        self.assertEqual(bound[("M", "global")], ("layout.maximise.toggle", None))
        default = json.loads(text(LAB / "data" / "design" / "keymap.json"))["bindings"]
        self.assertEqual([b["key"] for b in default if b["command"] == "layout.undo"], [self.c.CHANGE_UNDO])
        self.assertFalse([b for b in overlay if b["command"] == "layout.undo" or b["key"] == self.c.CHANGE_UNDO])
        # The longer wait outlasts a mark and both waits outlast a burst; the steps of a burst have no wait between.
        previews = text(LAB / "app" / "Chrome" / "Model" / "LayoutChanges.cs")
        self.assertIn("public const double BurstSeconds = 2, MarkSeconds = 3;", previews)
        waits = [step["wait_ms"] for step in self.script["steps"] if "wait_ms" in step]
        self.assertEqual(waits, [3500, 2500])
        # The click is on the bar's labels toggle, by the name the frame gives it.
        self.assertIn({"click_control": "LabelsToggle"}, self.script["steps"])
        self.assertIn('words.Name = "LabelsToggle";', text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs"))

    def test_the_expectation_reads_the_line_its_parts_and_the_marks(self):
        expect = imported("d02_run").EXPECT["d03-c-layout-change"]
        self.assertEqual(expect(self.good(), {}, None), [])
        absent = self.good()
        for row in absent:
            row["d03"]["c_views"]["layout_change"] = None
        self.assertTrue(any("the frame names no layout change" in problem for problem in expect(absent, {}, None)))
        early = self.good(); early[0]["d03"]["c_views"]["layout_change"]["line"] = "Layout: Solve"
        self.assertTrue(any("step 0: a line or a mark stands before any change" in problem for problem in expect(early, {}, None)))
        nokey = self.good(); nokey[1]["d03"]["c_views"]["layout_change"]["line"] = "Layout: Analyse; undo Ctrl+Alt+Z"
        self.assertTrue(any("step 1: the line is 'Layout: Analyse; undo Ctrl+Alt+Z'" in problem for problem in expect(nokey, {}, None)))
        noburst = self.good(); noburst[3]["d03"]["c_views"]["layout_change"]["others"] = 0
        self.assertTrue(any("step 3: the line's parts are ('Focus', 'off', 0, 'F')" in problem for problem in expect(noburst, {}, None)))
        # Maximise is a step of the layout history (ADR-D03.7; the outside review's A-8): its line carries the undo key.
        self.assertEqual(self.good()[5]["d03"]["c_views"]["layout_change"]["line"], "Maximise: on by M; undo Ctrl+Alt+Z")
        undo = self.good(); undo[5]["d03"]["c_views"]["layout_change"]["line"] = "Maximise: on by M"
        self.assertTrue(any("step 5: the line is 'Maximise: on by M', not" in problem for problem in expect(undo, {}, None)))
        named = self.good(); named[9]["d03"]["c_views"]["layout_change"]["line"] = "Labels: on"
        self.assertTrue(any("step 9: the line is 'Labels: on', not None" in problem for problem in expect(named, {}, None)))
        stale = self.good(); stale[10]["d03"]["c_views"]["layout_change"]["line"] = "Labels: off by Ctrl+Alt+Z; undo Ctrl+Alt+Z"
        self.assertTrue(any("step 10: the line is" in problem for problem in expect(stale, {}, None)))
        unmarked = self.good(); unmarked[2]["d03"]["c_views"]["layout_change"]["marked"] = []
        self.assertTrue(any("step 2: the two views do not carry the mark" in problem for problem in expect(unmarked, {}, None)))
        undrawn = self.good(); undrawn[6]["d03"]["c_views"]["layout_change"]["drawn"] = ["view:Global"]
        self.assertTrue(any("step 6: the marks drawn are ['view:Global']" in problem for problem in expect(undrawn, {}, None)))
        stray = self.good(); stray[8]["d03"]["c_views"]["layout_change"]["drawn"].append("pane:other")
        self.assertTrue(any("step 8: the marks drawn are" in problem for problem in expect(stray, {}, None)))
        kept = self.good(); kept[4]["d03"]["c_views"]["layout_change"]["marked"] = ["view:Global"]
        self.assertTrue(any("step 4: a cell carries the mark" in problem for problem in expect(kept, {}, None)))
        labels = self.good(); labels[10]["d03"]["c_views"]["layout_change"]["drawn"] = ["view:Local"]
        self.assertTrue(any("step 10: a cell carries the mark" in problem for problem in expect(labels, {}, None)))
        few = self.good(); few[1]["d03"]["c_views"]["layout_change"]["marked"] = ["view:Global", "view:Local"]; few[1]["d03"]["c_views"]["layout_change"]["drawn"] = ["view:Global", "view:Local"]
        self.assertTrue(any("step 1: another layout marks only" in problem for problem in expect(few, {}, None)))
        # After the shorter wait the marks may or may not have cleared: either reads as good.
        cleared = self.good(); cleared[7]["d03"]["c_views"]["layout_change"].update(marked=[], drawn=[])
        self.assertEqual(expect(cleared, {}, None), [])
        outside = self.good(); outside[1]["sample"] = False
        self.assertIn("a step ran outside sample mode", expect(outside, {}, None))
        missed = self.good(); missed[9]["do"] += " (not found)"
        self.assertTrue(any("the steps written were" in problem for problem in expect(missed, {}, None)))
        lamp = self.good(); lamp[3]["errors"]["count"] = 1
        self.assertTrue(any("step 3: the error lamp is" in problem for problem in expect(lamp, {}, None)))

    def test_the_words_the_script_expects_are_the_models(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "LayoutChanges.cs")
        self.assertIn('public const string Slot = "layout.change", UndoRow = "layout.undo";', model)
        self.assertIn('public const string LayoutKind = "Layout", FocusKind = "Focus", MaximiseKind = "Maximise", DensityKind = "Density", LabelsKind = "Labels";', model)
        self.assertIn('line.Kind + ": " + line.What + (line.Others > 0 ? " (+" + line.Others + " more)" : "") + (line.Key != null ? " by " + line.Key : "") + (undoKey is { Length: > 0 } ? "; undo " + undoKey : "");', model)
        self.assertIn("public string? Text(string? undoKey, bool newest) => Line is not { } line ? null : Words(line, line.Undoable && newest ? undoKey : null);", model)
        self.assertIn('public static string OnOff(bool on) => on ? "on" : "off";', model)
        self.assertIn('public static string CellId(LayoutBox box) => box.Kind + ":" + string.Join("+", box.Panes);', model)
        # The order of the facts: another layout, focus, maximise, the arrangement, density, labels. layout.undo takes
        # each back (maximise too: the outside review's A-8); density and labels mark no cell.
        order = ["if (now.Layout != before.Layout) return new Found(LayoutKind, now.Name, cells, true);",
                 "if (now.Focus != before.Focus) return new Found(FocusKind, OnOff(now.Focus), cells, true);",
                 "if (now.Maximised != before.Maximised) return new Found(MaximiseKind, OnOff(now.Maximised), cells, true);",
                 "if (now.Arrangement != before.Arrangement) return new Found(LayoutKind, Arranged(before, now), cells, true);",
                 "if (now.Density != before.Density) return new Found(DensityKind, now.Density, Array.Empty<string>(), true);",
                 "if (now.Labels != before.Labels) return new Found(LabelsKind, OnOff(now.Labels), Array.Empty<string>(), true);"]
        places = [model.index(line) for line in order]
        self.assertEqual(places, sorted(places))
        # Who made a change is read at the change: a key's row is the key's, and only a change with no key under
        # the pointer is the pointer's. The pointer's own step is not named and clears the line.
        self.assertIn("if (By != null) { named++; notedKey = By; }\n        else if (!Pointer && !held) named++;", model)
        self.assertIn("bool pointer = notes > 0 && named == 0; string? key = notedKey;", model)
        self.assertIn("if (pointer) return Clear();", model)
        self.assertIn("bool burst = Line != null && sinceChange <= BurstSeconds;", model)
        # The maximised pair takes the centre in the cells; a stored layout never holds it.
        boxes = text(LAB / "app" / "Chrome" / "Model" / "LayoutPreviews.cs")
        self.assertIn("if (shown.PairMaximised) Views(shown, left, 0, 1 - left - right, 1 - bottom, boxes);\n        else Walk(shown, shown.Centre, left, 0, 1 - left - right, 1 - bottom, boxes);", boxes)

    def test_review_a8_maximise_is_a_step_of_the_layout_history(self):
        """The outside review of 8 December 2026, A-8 (ADR-D03.7, CR-D03-5): maximise made no step of the layout
        history, so layout.undo after it took back the step before. The maximised pair is the history's sixth part;
        the console test D03ReviewA8MaximiseIsAStepOfTheLayoutHistory runs the model, the lane check runs the frame,
        and these lines hold the frame's glue to it."""
        glue = text(LAB / "app" / "Chrome" / "Ui" / "FrameLayout.cs")
        self.assertIn('() => new[] { appearance(), frame.Workspace, frame.Model.Store(), frame.Labels ? "on" : "off", keys(), '
                      'LayoutTracker.MaximisedPart(frame.Model) };', glue)
        self.assertIn("        LayoutTracker.ApplyPanes(frame.Model, parts);\n", glue)
        self.assertNotIn("frame.Model.Apply(", glue)
        tracker = text(LAB / "app" / "Chrome" / "Model" / "LayoutTracker.cs")
        self.assertIn('public static string MaximisedPart(FrameModel model) => model.PairMaximised ? Maximised : "";', tracker)
        self.assertIn("public static bool ApplyPanes(FrameModel model, IReadOnlyList<string> parts) => "
                      "model.Apply(parts[2], parts.Count > 5 && parts[5] == Maximised);", tracker)
        self.assertIn("else if (now.Count > 5 && before.Length > 5 && now[5] != before[5] && now[2] == before[2]) "
                      "name = now[5] == Maximised ? MaximiseStep : RestoreStep;", tracker)
        frame = text(LAB / "app" / "Chrome" / "Model" / "Frame.cs")
        self.assertIn("    public bool Apply(string stored) => Put(stored, false, true);\n", frame)
        self.assertIn("    public bool Apply(string stored, bool maximised) => Put(stored, maximised, false);\n", frame)
        self.assertIn("FocusMode = focus; PairMaximised = maximised;", frame)
        tests = text(LAB / "tests" / "D03CTests.cs")
        self.assertIn("(nameof(D03ReviewA8MaximiseIsAStepOfTheLayoutHistory), D03ReviewA8MaximiseIsAStepOfTheLayoutHistory),", tests)
        lane = text(LAB / "app" / "Live" / "D03UiC.cs")
        self.assertIn('fault, "maximise is not a step of the layout history");', lane)
        self.assertIn('fault, "layout.undo after maximise did not restore the panes, or took back the layout switch: " + frame.Workspace);', lane)
        # The shell's two hosts of the history take the glue as it is, so the product's history has the part too.
        chrome = text(SHELL / "project" / "ShellChrome.cs")
        self.assertIn("tracker.Track(FrameLayout.State(frame, ", chrome)
        self.assertIn("FrameLayout.Apply(frame, ", chrome)
        self.assertEqual(self.c.CHANGE_LINES[5], "Maximise: on by M; undo Ctrl+Alt+Z")
        self.assertEqual(self.c.CHANGE_LINES[6], "Maximise: off (+1 more) by M; undo Ctrl+Alt+Z")

    def test_the_frame_names_a_change_only_for_a_host_that_gives_it_the_model(self):
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        self.assertIn("private LayoutChanges? changes;", frame)
        # Each route of a change notes it at the change: the model, the labels, and a density of the tokens.
        self.assertIn("FollowDocks(); dirty = true; NoteLayoutChange();", frame)
        self.assertIn("set { if (labels != value) { labels = value; dirty = true; NoteLayoutChange(); Safe.Raise(LabelsChanged); } } }", frame)
        self.assertIn("if (tokens.Density != Tokens.Density) NoteLayoutChange();\n        Tokens = tokens;", frame)
        self.assertIn("private void NoteLayoutChange() { changes?.Note(IsInsideTree() && Input.GetMouseButtonMask() != 0); previews?.Look(); }", frame)
        # The change is seen before the bar that says it is made, and the marks are shown once the cells are.
        build = frame[frame.index("    private void Build()"):frame.index("    private void ShowActivity()")]
        self.assertLess(build.index("changes?.See(LayoutFacts());"), build.index("column.AddChild(TopBar());"))
        self.assertLess(build.index("Safe.Raise(Rebuilt);"), build.index("ShowLayoutMarks();"))
        self.assertIn("if (LayoutLine is { } changed)\n", frame)
        self.assertIn('layoutLine = ChromeWidgets.Text(changed, "DimLabel", true); layoutLine.Name = LayoutLineName;', frame)
        self.assertIn("public string? LayoutLine => changes?.Text(keys?.KeysFor(LayoutChanges.UndoRow, null), LayoutStepNewest?.Invoke() ?? false);", frame)
        # The pointer acts at a button and at a drag, until the frame's next process step; a key ends it.
        self.assertIn("if (input is InputEventMouseButton { ButtonIndex: MouseButton.Left or MouseButton.Right or MouseButton.Middle } || input is InputEventMouseMotion { ButtonMask: not 0 }) changes.Pointer = true;", frame)
        self.assertIn("else if (input is InputEventKey { Pressed: true }) changes.Pointer = false;", frame)
        self.assertIn("changes.Pointer = false; changes.Tick(delta);", frame)
        self.assertEqual(frame.count("if (changes == null) return;"), 3)   # the input, the process step and the marks
        # The cells are the views, each open dock panel and each group of panes, by the schematic's ids.
        for cell in ('layoutCells[LayoutPreviews.ViewKind + ":" + LayoutPreviews.Global] = Global; layoutCells[LayoutPreviews.ViewKind + ":" + LayoutPreviews.Local] = Local;',
                     'layoutCells[LayoutPreviews.PaneKind + ":" + string.Join("+", node.Tabs)] = group;'):
            self.assertIn(cell, frame)
        self.assertEqual(frame.count('layoutCells[LayoutPreviews.DockKind + ":" + open.Id] = holder;'), 2)
        # The drop that ends a pane drag is the pointer's own step: its layer hears the release before the frame.
        drag = text(LAB / "app" / "Chrome" / "Ui" / "PaneDrag.cs")
        self.assertIn("if (drop) frame.PointerActs();\n        return drop && pane != null && target != null && zone is { } to && (with != null ? with.Drop(target, to) : frame.Model.Drop(pane, target, to));", drag)
        # The mark is one layer over the frame, under the overlays: it draws an edge and takes no pointer.
        layer = text(LAB / "app" / "Chrome" / "Ui" / "LayoutChangeMarks.cs")
        self.assertIn('SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect); SetMeta("slot", LayoutChanges.Slot);', layer)
        self.assertIn('Color ink = frame.Tokens.C("state.preview");', layer)
        self.assertIn("MouseFilter = MouseFilterEnum.Ignore; Visible = false;", layer)
        self.assertIn("AddChild(changeMarks); MoveChild(changeMarks, Overlays.GetIndex());", frame)
        self.assertNotIn("Tween", layer)   # it appears and clears with no curve
        # Look Lab's own hosts give the frame no model.
        for host in ("LabFrame.cs", "SampleMount.cs", "LabDemo.cs"):
            self.assertNotIn("Changes =", text(LAB / "app" / "Live" / host), host)

    def test_the_shell_names_the_key_and_says_when_the_step_is_the_newest(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("if (frame.Changes is { } keyed) keyed.By = key;", chrome)
        self.assertIn("finally { if (_strip != null) _strip.By = null; if (frame.Changes is { } ran) ran.By = null; }", chrome)
        self.assertIn("frame.LayoutStepNewest = () => (sample != null ? sample.Demo.Tracker : layoutTracker) is { Layout: { Cursor: > 0 } stepped } && stepped.Cursor == stepped.Steps.Count - 1;", chrome)
        # On with D02 only, and once the window's first arrangement stands.
        self.assertIn("Callable.From(() => { if (GodotObject.IsInstanceValid(frame)) frame.Changes = new LayoutChanges(); }).CallDeferred();", chrome)
        block = chrome[chrome.index("        // C21 (ADR-D03.8): with D02 on a layout change"):chrome.index("        RowsA.Owner = frame;")]
        self.assertIn("if (ShellJumble.On)\n        {", block)
        self.assertEqual(chrome.count("new LayoutChanges()"), 1)
        c = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn('["layout_change"] = Frame?.Invoke() is { Changes: { } changes } changing && GodotObject.IsInstanceValid(changing) ? new SortedDictionary<string, object?>(StringComparer.Ordinal)', c)
        self.assertIn('["line"] = changing.LayoutLine, ["kind"] = changes.Line?.Kind, ["what"] = changes.Line?.What, ["others"] = changes.Line?.Others, ["key"] = changes.Line?.Key,', c)
        self.assertIn('["marked"] = changes.Marked.ToArray(), ["drawn"] = changing.ChangeMarks is { Visible: true } layer ? layer.Cells.ToArray() : System.Array.Empty<string>(),', c)

    def test_the_console_tests_and_the_lane_check_are_registered(self):
        tests = text(LAB / "tests" / "D03CTests.cs")
        for name in ("D03C21AChangeThePointerDidNotMakeIsNamed", "D03C21ABurstIsOneLineAndTheUndoKeyShowsWhileNewest"):
            self.assertEqual(tests.count(f'("{name}", {name}),'), 1, name)
        lane = text(LAB / "app" / "Live" / "D03UiC.cs")
        self.assertIn("        ALayoutChangeSaysWhatChanged(frame, fault);\n", lane)
        self.assertIn('GD.Print("LOOKLAB_D03_LAYOUT_CHANGE named=4 pointer=3 marks=2");', lane)
        # The slot is the ADR's and the art hooks': the edge state.preview gives, with no curve.
        adr = text(ROOT / "docs" / "architecture" / "1.0" / "design" / "adr" / "ADR-D03-canvas-ui-ux.md")
        self.assertIn("- `layout.change` (ADR-D03.8); `strip.change` (ADR-D03.29); `pick.layer` (ADR-D03.19).", adr)
        hooks = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-art-hooks.md")
        self.assertIn("| `layout.change` | The one-time edge `state.preview` gives, on each changed layout cell | C21 | .8 |", hooks)


class C25LookRows(unittest.TestCase):
    """C25 (the learning sequence's LV1; D03-C-17): the table's camera.zoom and camera.center in the shell, through the
    wheel's own zoom steps and the pan's reset, and object.locate, object.inspect and object.inspect.clear on sample
    data. The behaviour is the console tests' and the Look Lab check's; these pin the lines they stand on, the dump
    fields a run reads, and that no key is bound."""

    def test_the_model_reads_both_camera_rows_and_the_object_rows(self):
        rows = text(LAB / "app" / "Chrome" / "Model" / "LookRows.cs")
        for line in ('public const string ZoomRow = "camera.zoom", CenterRow = "camera.center";',
                     'public const string LocateRow = "object.locate", InspectRow = "object.inspect", ClearRow = "object.inspect.clear";',
                     'if (scale == "in") return new ZoomAsk(view, 1, null);', 'if (scale == "out") return new ZoomAsk(view, -1, null);',
                     "public static double Notches(ZoomAsk ask, double present, double step) => ask.Factor is double factor ? Math.Log(factor / present) / Math.Log(step) : ask.Notch;",
                     'public const string Mark = ":located";',
                     "located != null && project?.Invoke(located.Orbit, located.Place(state)) is { } at ? new BlockMark(Mark, BlockKind.Named, true, located.Index, at.X, at.Y) : null;",
                     "public int Place(SolvingState state) => IsPiece ? BlockPlaces.Where(state, Orbit, Index) : Index;"):
            self.assertIn(line, rows)
        # The model reads and computes; it moves no view and touches no state.
        for word in ("Godot", "Demo.", ".Commit(", "SetTarget", "Shell"):
            self.assertNotIn(word, rows)

    def test_the_shell_zooms_by_the_wheels_steps_and_centres_by_the_pans_reset(self):
        c = text(PROJECT / "D03" / "RowsC.cs")
        for line in ("|| command == CameraRows.ZoomRow || command == CameraRows.CenterRow",
                     "CameraRows.ZoomRow => CameraRows.ZoomReason(argument, Routed().Id, ZoomOf, ShellZoom.MinFactor, ShellZoom.MaxFactor),",
                     "CameraRows.CenterRow => CameraRows.CenterReason(argument, Routed().Id, Panned),",
                     "private static ulong CoreView(string view) => view == ViewPresets.Local ? HostLibrary.Local : HostLibrary.View;",
                     "if (ShellJumble.Zoom.Wheel(CoreView(view), CameraRows.Notches(ask, ZoomOf(view), ShellZoom.Step)))",
                     "Frame?.Invoke()?.Say(CameraRows.Zoomed(view, ZoomOf(view)));",
                     "ShellJumble.Pan.Reset(CoreView(view));",
                     '["zoom"] = new SortedDictionary<string, object?>(StringComparer.Ordinal) { ["Global"] = ZoomOf(ViewPresets.Global), ["Local"] = ZoomOf(ViewPresets.Local) },',
                     '["panned"] = new[] { ViewPresets.Global, ViewPresets.Local }.Where(Panned).Select(CameraRows.Title).ToArray(),',
                     'views["located"] = looking.Solve.Located is { } located ? new SortedDictionary<string, object?>(StringComparer.Ordinal)',
                     '["object"] = located.Name, ["orbit"] = OrbitAtlas.Name(located.Orbit), ["at"] = OrbitAtlas.Position(located.Place(solving)),'):
            self.assertIn(line, c)
        # The row zooms through the wheel's own step, so it keeps the wheel's limits and its transition; the zoom and
        # the pan stay view only (ShellZoom and ShellPan send nothing to the session).
        zoom = text(PROJECT / "D02" / "ShellZoom.cs")
        self.assertIn("public double Target(ulong view) => _views.TryGetValue(view, out var ease) ? ease.Target : 1;", zoom)
        self.assertIn("double after = Math.Clamp(before * Math.Pow(Step, notches), MinFactor, MaxFactor);", zoom)
        self.assertIn("public void Reset(ulong view) => _offsets.Remove(view);", text(PROJECT / "D02" / "ShellPan.cs"))
        # With D02 on Local is open from the start, so a zoom of Local by a row has a view to go to.
        shell = text(PROJECT / "Shell.cs")
        self.assertIn("        if (D02.ShellJumble.On)\n        {\n            OpenLocal(hostLibrary);\n        }", shell)

    def test_the_sample_locates_inspects_and_clears(self):
        lab = text(LAB / "app" / "Live" / "LabSolve.cs")
        for line in ("public LocatedObject? Located { get; private set; }",
                     "WithLocated(BlockPlaces.Of(Blocks.Global(Blocks.Active(Library.Selected, Demo.State.Orbit)), Demo.State, globalPlace), globalPlace);",
                     "ObjectRows.MarkOf(Demo.State, Located, project) is { } mark ? marks.Append(mark).ToArray() : marks;",
                     "ObjectRows.LocateRow => ObjectRows.Reason(Demo.State, argument),",
                     "ObjectRows.InspectRow => argument != null ? ObjectRows.Reason(Demo.State, argument) : Located == null ? ObjectRows.Nothing : null,",
                     "if (why == null) { Located = ObjectRows.Read(Demo.State, argument); said = ObjectRows.Said(Demo.State, Located!); GlobalBlocks?.Again(); LocalBlocks?.Again(); }",
                     'if (why == null) { said = "No longer selected: " + Located!.Name; Located = null; GlobalBlocks?.Again(); LocalBlocks?.Again(); }'):
            self.assertIn(line, lab)
        # Both hosts read the rows' reasons before the press; the shell's research pane keeps object.inspect with a
        # research reference, which is asked first.
        self.assertIn("ObjectRows.LocateRow or ObjectRows.InspectRow or ObjectRows.ClearRow => Solve.ObjectReason(command, argument),", text(LAB / "app" / "Live" / "SampleMount.cs"))
        self.assertIn("ObjectRows.LocateRow or ObjectRows.InspectRow or ObjectRows.ClearRow => Solves.TryGetValue(frame, out LabSolve? looking) ? looking.ObjectReason(command, argument) : NotInSample,",
                      text(LAB / "app" / "Live" / "LabFrame.cs"))
        chrome = text(PROJECT / "ShellChrome.cs")
        research = chrome.index("_ when ShellResearch.Model is { } research && ResearchModel.Handles(command, argument) => research.Unavailable(command, argument),")
        self.assertLess(research, chrome.index("ShellRows.Answers(command, argument)"))
        self.assertIn('public const string Open = "object.inspect", RecordRead = "research.record.read";', text(LAB / "app" / "Chrome" / "Model" / "Research.cs"))

    def test_no_key_is_bound_and_the_rows_are_the_tables(self):
        table = {row["id"]: row for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        self.assertEqual(table["camera.zoom"]["arguments"], {"view": "ViewId", "scale": "DisplayScale"})
        self.assertEqual(table["camera.center"]["arguments"], {"view": "ViewId", "cell": "CellId"})
        self.assertEqual(table["object.locate"]["arguments"], {"object": "CanonicalObjectRef", "view": "ViewId"})
        keymap = json.loads(text(LAB / "data" / "design" / "keymap.json"))
        bound = {binding["command"] for binding in keymap["bindings"]}
        for row in ("camera.zoom", "camera.center", "object.locate", "object.inspect", "object.inspect.clear"):
            with self.subTest(row=row):
                self.assertNotIn(row, bound)
        # The five are table rows: none is a draft row of this track.
        drafts = {row["id"] for row in json.loads(text(LAB / "data" / "design" / "command-rows-d03.json"))["commands"]}
        self.assertFalse(drafts & {"camera.zoom", "camera.center", "object.locate", "object.inspect", "object.inspect.clear"})

    def test_the_console_tests_and_the_lane_check_are_registered(self):
        tests = text(LAB / "tests" / "D03CTests.cs")
        for name in ("D03C25TheCameraRowsReadAZoomAndACentre", "D03C25LocateSelectsAPieceOrAPositionOfTheWorkingOrbit"):
            self.assertEqual(tests.count(f'("{name}", {name}),'), 1, name)
        lane = text(LAB / "app" / "Live" / "D03UiC.cs")
        self.assertIn("        LocateSelectsAndOutlinesAnObject(frame, fault);\n", lane)
        self.assertIn('GD.Print("LOOKLAB_D03_LOCATE refused=4 global=" + (inGlobal ? 1 : 0) + " local=" + (inLocal ? 1 : 0));', lane)
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        entry = framework[framework.index("**C25. LV1's camera rows.**"):framework.index("**B17. The Timer's one row.**")]
        for words in ("- **As built:**", "`lv1-locate` is built", "ref21", "LOOKLAB_D03_LOCATE", "no Windows evidence"):
            self.assertIn(words, entry)


class AfterTheReadOfBlock4(unittest.TestCase):
    """The minors of the read of 2424184f (the integrator, 7 December 2026)."""

    def test_a_map_with_no_moves_names_no_moved_piece(self):
        views = text(LAB / "app" / "Chrome" / "Model" / "HistoryViews.cs")
        self.assertIn("if (map == null || map.Moves.Count == 0 || Span(moves, selected) is not { } span) return null;", views)
        self.assertIn('"a moved set from a map with no moves"', text(LAB / "tests" / "D03CTests.cs"))

    def test_the_canvas_rows_frame_state_is_dropped_with_the_frame(self):
        c = text(PROJECT / "D03" / "RowsC.cs")
        forget = c[c.index("internal static void Forget()"):]
        self.assertIn("HistoryView = null; Views = null; Presets = null;", forget[:200])
        a = text(PROJECT / "D03" / "RowsA.cs")
        forgot = a[a.index("internal static void Forget(object frame)"):]
        forgot = forgot[:forgot.index("\n    }\n")]
        # RowsA's owner check comes first, so an older frame leaving the tree leaves a newer shell's state alone.
        self.assertLess(forgot.index("if (!ReferenceEquals(Owner, frame))"), forgot.index("RowsC.Forget();"))
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("frame.TreeExiting += () => RowsA.Forget(frame);", chrome)
        for line in ("RowsC.Views = freeViews;", "RowsC.HistoryView = HistoryViewPanel.Follow(", "RowsC.Presets = _presets = presets;"):
            self.assertIn(line, chrome)


class CaptureFindingsOfBlock5(unittest.TestCase):
    """The capture lane's play of block 5 on a real window (7 December 2026) failed three scenes. The smoke scene
    never left its start: a session with no core has no preview, the flip row's stage was read from none, so every
    dump threw and the run stood until the runner's whole-run stop. In d03-c-panels a click on Cancel beside the
    busy tab stopped nothing: the press let the stop arm go, which made Cancel anew before the release. In
    d03-c-layout-preview the expectation was wrong: the stale preview would open the history view again."""

    def test_a_dump_that_fails_ends_the_run_with_its_reason(self):
        driver = text(PROJECT / "D02" / "ShellJumble.cs")
        # Dump is called in one place; both of the player's dumps go through TryDump, which ends the run on a throw.
        self.assertEqual(len(re.findall(r"(?<![\w.])Dump\(\);", driver)), 1)
        self.assertEqual(driver.count("if (!TryDump()) return;"), 2)
        guard = driver[driver.index("private bool TryDump()"):driver.index("private void Stop(string reason)")]
        self.assertIn("catch (Exception error)", guard)
        self.assertIn('Stop("the dump failed: " + error.GetType().Name + ": " + error.Message', guard)
        stop = driver[driver.index("private void Stop(string reason)"):driver.index("private void Dump()")]
        self.assertIn('json.WriteString("stopped", reason);', stop)
        self.assertIn("_next = -1;", stop)
        # A stopped run exits nonzero, and it ends whatever the write of its reason threw (the read of 04e491dc).
        self.assertIn("catch (Exception error) when (error is IOException or UnauthorizedAccessException)", stop)
        self.assertRegex(stop, r"finally\s*\{[^}]*GetTree\(\)\.Quit\(1\);\s*\}")
        self.assertNotIn("GetTree().Quit();", stop)

    def test_a_step_that_stands_too_long_ends_the_run_with_its_reason(self):
        driver = text(PROJECT / "D02" / "ShellJumble.cs")
        self.assertIn("private const double StallSeconds = 60;", driver)
        play = driver[driver.index("private void Play(double delta)"):driver.index("private bool TryDump()")]
        # The script's own waits are not counted; a long frame counts for a second; a step's start and its dump reset it.
        self.assertLess(play.index("_sleep -= delta;"), play.index("if ((_stalled += Math.Min(delta, 1)) > StallSeconds)"))
        self.assertIn('(ShellMotion.Posted > 0 ? "the answer to a posted key" : "its frames")', play)
        self.assertIn("var step = _steps[_next++];\n        _stalled = 0;", play)
        self.assertIn("Dump();\n            _stalled = 0;", driver)

    def test_the_runner_names_where_a_run_stood_last(self):
        run = imported("d02_run")
        dumps = [{"step": 0, "do": "start"}, {"step": 1, "do": "chord F1"}]
        self.assertEqual(run.stall_problems(dumps, [], False), [])
        self.assertEqual(run.stall_problems(dumps, [], True),
                         ["the run stood still after step 1 (chord F1); no later dump was written in 240 s"])
        self.assertEqual(run.stall_problems([], [], True),
                         ["the run stood still after no step: the start was not dumped; no later dump was written in 240 s"])
        stop = {"script": "smoke", "step": 0, "do": "start", "stopped": "the dump failed: NullReferenceException: no stage"}
        self.assertEqual(run.stall_problems([], [stop], False),
                         ["step 0 (start): the shell stopped the run: the dump failed: NullReferenceException: no stage"])
        source = text(SHELL / "d02_run.py")
        # A stop line is no dump: the expectations read the dumps alone, and the stop is the run's last mismatch.
        self.assertIn("stops = [line for line in written_lines if STOPPED in line]", source)
        self.assertIn("dumps = [line for line in written_lines if STOPPED not in line]", source)
        checks = source.index("problems += FOLDER_CHECKS[script](out)")
        self.assertLess(checks, source.index("problems += stall_problems(dumps, stops, timed_out)"))
        self.assertLess(source.index("problems += stall_problems(dumps, stops, timed_out)"), source.index('record = {"format": FORMAT, "script": script'))

    def test_the_standing_cancel_stays_the_same_button(self):
        box = text(LAB / "app" / "Chrome" / "Ui" / "PanelStateBox.cs")
        show = box[box.index("public static void Show(Button tab, string id, string title, PanelStates states, Func<TokenSet> tokens)"):]
        self.assertIn("Button? standing = beside?.GetNodeOrNull<Button>(CancelName(id));", show)
        self.assertIn("if (standing != null) { beside!.RemoveChild(standing); standing.QueueFree(); }", show)
        self.assertIn("if (standing != null) { standing.TooltipText = stops; return; }", show)
        # Cancel is removed only when its panel is no longer busy: one removal, under the idle branch.
        self.assertEqual(show.count("RemoveChild(standing)"), 1)
        self.assertLess(show.index("if (busy == null)"), show.index("RemoveChild(standing)"))
        self.assertLess(show.index("RemoveChild(standing)"), show.index("bool armed = states.Armed(id);"))
        # The press that lets the arm go is the shell's (ShellChrome.SawInput), before the button sees the release.
        self.assertIn("if (input is InputEventMouseButton { Pressed: true }) { jobs.Disarm(); return; }", text(PROJECT / "ShellChrome.cs"))
        ui = text(LAB / "app" / "Live" / "D03UiC.cs")
        self.assertIn('"arming the stop made Cancel anew"', ui)
        self.assertIn('"letting the arm go made Cancel anew, or doubled it"', ui)


class C22BlockMarks(unittest.TestCase):
    """C22 (ADR-D03.23; ADR-D01.69; D03-C-14, the marks): a block's attained, protected and selected marks, beside the
    block in each view's block map and before the name on the Library's block rows. The behaviour is the console
    test's and the Look Lab check's; these pin the lines they stand on, that only the shell's sample mode turns the
    marks on, and what a window run reads of them."""

    def test_the_three_facts_are_read_from_what_the_sample_says(self):
        states = text(LAB / "app" / "Chrome" / "Model" / "BlockStates.cs")
        for line in ("[Flags] public enum BlockState { None = 0, Attained = 1, Protected = 2, Selected = 4 }",
                     'public const string Group = "block.mark";',
                     '(BlockState.Attained, Group + ".attained", "attained"),',
                     '(BlockState.Protected, Group + ".protected", "protected"),',
                     '(BlockState.Selected, Group + ".selected", "selected"),',
                     # Attained: a Home block, every member home, the orbit's orientation and frame counts known and zero.
                     "if (block.Kind != BlockKind.Home || block.Members.Count == 0) return false;",
                     "return residual.Orientation == 0 && residual.UnknownFrames == 0",
                     "&& block.Members.All(piece => BlockPlaces.Where(state, block.Orbit, piece) == piece);",
                     # Protected: the orbit locked whole, or every position the members sit at now held by the solver.
                     "if (state.Residuals[block.Orbit].Protection.HasFlag(ProtectionKinds.Orbit)) return true;",
                     "return held.Count > 0 && block.Members.All(piece => held.Contains(BlockPlaces.Where(state, block.Orbit, piece)));",
                     # Selected: the active block.
                     "| (ReferenceEquals(block, active) ? BlockState.Selected : BlockState.None);"):
            self.assertIn(line, states)
        # The model reads the solver's lists and the sample's state, and nothing else: no row, no search, no ranking.
        for word in ("Registry", "Command", "OrderBy", "Residual.Level", "Next"):
            self.assertNotIn(word, states)
        # The three roles are the design system's placeholders, and both themes colour them.
        system = json.loads(text(LAB / "data" / "design" / "system.json"))
        roles = text(LAB / "app" / "Chrome" / "Model" / "InstrumentPlaceholders.cs")
        self.assertIn('("block.mark", "block-marks", PlaceholderForm.Glyph, new[] { ("attained", "A"), ("protected", "P"), ("selected", "S") }),', roles)
        for theme in ("graphite", "paper"):
            colours = text(LAB / "data" / "design" / "themes" / f"{theme}.json")
            for mark in ("attained", "protected", "selected"):
                self.assertIn(f'"block.mark.{mark}": ', colours)
                self.assertIn(f'"block.mark.{mark}"', json.dumps(system))

    def test_the_marks_are_drawn_through_the_placeholders_one_call(self):
        layer = text(LAB / "app" / "Chrome" / "Ui" / "BlockLayer.cs")
        for line in ("public Func<string, BlockState>? States { get; set; }",
                     "public IReadOnlyList<(string Block, string Role, Vector2 At)> StateMarks()",
                     "if (States is not { } states) return beside;",
                     "foreach (string role in BlockStates.Roles(states(block))) beside.Add((block, role, square + new Vector2(step * place++, 0)));",
                     "foreach ((_, string role, Vector2 at) in StateMarks()) InstrumentGlyphs.Draw(this, at, role, t);"):
            self.assertIn(line, layer)
        # A state that changes draws the layer again: the placed text carries each block's state.
        self.assertIn("{(States is { } states ? (int)states(mark.Block) : 0)}", layer)
        draw = layer[layer.index("public override void _Draw()"):]
        self.assertLess(draw.index("InstrumentGlyphs.Anchor("), draw.index("in StateMarks()"))
        panel = text(LAB / "app" / "Chrome" / "Ui" / "LibraryPanel.cs")
        for line in ("public Func<string, BlockState>? BlockMarks { get => blockMarks; set { if (blockMarks == value) return; blockMarks = value; Refresh(); } }",
                     "public override void _Process(double delta) { if (blockMarks != null && IsVisibleInTree() && Marked() != marked) Refresh(); }",
                     "public IReadOnlyList<(string Record, string Role)> ShownBlockMarks()",
                     "if (record.Kind == LibraryKind.Block && blockMarks is { } states)",
                     "if (states(record.Name).HasFlag(state)) line.AddChild(new InstrumentMark(role, word, tokens));"):
            self.assertIn(line, panel)
        row = panel[panel.index("private Control Row(TokenSet t, LibraryRecord record)"):]
        # The marks stand before the name.
        self.assertLess(row.index("new InstrumentMark(role, word, tokens)"), row.index("Button name = ChromeWidgets.Tool(record.Name"))
        # One control draws every placeholder glyph of a row, through the same drawing call.
        mark = text(LAB / "app" / "Chrome" / "Ui" / "InstrumentMark.cs")
        self.assertIn("public override void _Draw() => InstrumentGlyphs.Draw(this, ", mark)

    def test_only_the_shell_turns_the_block_marks_on(self):
        solve = text(LAB / "app" / "Live" / "LabSolve.cs")
        for line in ("public bool DrawsBlockMarks",
                     "Blocks.Find(name) is { } block ? BlockStates.Of(block, Demo.State, Locks, Blocks.Active(Library.Selected, Demo.State.Orbit)) : BlockState.None;",
                     "if (layer != null && GodotObject.IsInstanceValid(layer)) { layer.States = value ? BlockStateOf : null; layer.Again(); }",
                     "LibraryView.BlockMarks = value ? BlockStateOf : null;",
                     "{ Visible = DrawsBlocks, States = DrawsBlockMarks ? BlockStateOf : null };"):
            self.assertIn(line, solve)
        chrome = text(PROJECT / "ShellChrome.cs")
        on = chrome.index("if (ShellJumble.On && sample != null)")
        self.assertIn("sample.Solve.DrawsBlockMarks = true;", chrome[on:on + 2700])
        # In Look Lab only the check turns the marks on, and it turns them off again.
        users = sorted(path.name for path in (LAB / "app").rglob("*.cs") if "DrawsBlockMarks = true" in text(path))
        self.assertEqual(users, ["D03UiC.cs"])
        lane = text(LAB / "app" / "Live" / "D03UiC.cs")
        check = lane[lane.index("private static void BlockMarksFollowWhatTheSampleSays("):]
        check = check[:check.index("private static void Require(")]
        self.assertIn("solve.DrawsBlockMarks = false;", check[check.index("finally"):])
        self.assertIn('GD.Print("LOOKLAB_D03_BLOCK_MARKS marks=3 global=" + (global ? 1 : 0) + " local=" + (local ? 1 : 0));', check)
        self.assertIn("BlockMarksFollowWhatTheSampleSays(frame, fault);", lane)
        name = "D03C22BlockMarksAreThreeSeparateFacts"
        self.assertIn(f'("{name}", {name}),', text(LAB / "tests" / "D03CTests.cs"))

    def test_the_dump_lists_the_marks_each_place_draws(self):
        c = imported("d03_c")
        self.assertEqual(c.BLOCK_MARKS, ("attained", "protected", "selected"))
        self.assertEqual(c.BLOCK_MARK_DRAWN, {"block", "mark"})
        rows = text(PROJECT / "D03" / "RowsC.cs")
        for line in ('views["block_marks"] = new SortedDictionary<string, object?>(StringComparer.Ordinal)',
                     '["Global"] = BlockMarks(sample.Solve.GlobalBlocks),', '["Local"] = BlockMarks(sample.Solve.LocalBlocks),',
                     "? sample.Solve.LibraryView.ShownBlockMarks().Select(mark => Marked(mark.Record, mark.Role)).ToArray() : null,",
                     ": layer.StateMarks().Select(mark => Marked(mark.Block, mark.Role)).ToArray();",
                     '["mark"] = role[(BlockStates.Group.Length + 1)..],'):
            self.assertIn(line, rows)
        marked = rows[rows.index("private static object? Marked(string block, string role)"):]
        marked = marked[:marked.index("};")]
        self.assertEqual(set(re.findall(r'\["([a-z_]+)"\]\s*=', marked)), c.BLOCK_MARK_DRAWN)

    def test_the_run_checks_the_block_marks(self):
        c = imported("d03_c")
        corner = {"block": "Corner block", "outlined": True, "piece": "pc0000", "x": .4, "y": .6}
        home = dict(corner, block="O07 Home block", outlined=False, piece="pc0009")

        def dump(blocks=None, **marks):
            return {"d03": {"c_views": {"blocks": blocks or {"Global": [corner, home], "Local": [corner]},
                                        "block_marks": {"Global": [], "Local": [], "Library": None, **marks}}}}

        def mark(kind, block="Corner block"):
            return {"block": block, "mark": kind}

        self.assertEqual(c.block_mark_problems(1, dump()), [])
        good = dump(Global=[mark("protected"), mark("selected"), mark("attained", "O07 Home block")], Local=[mark("protected"), mark("selected")],
                    Library=[mark("protected"), mark("selected")])
        self.assertEqual(c.block_mark_problems(1, good), [])
        cases = {
            "carries no block marks": {"d03": {"c_views": {}}},
            "Local has no block marks": dump(Local=None),
            "not drawn on screen": dump(Library=[dict(mark("selected"), piece="pc0000")]),
            "none of the three": dump(Library=[mark("active")]),
            "a block's mark twice": dump(Global=[mark("selected"), mark("selected")]),
            "more than one block as selected": dump(Library=[mark("selected"), mark("selected", "Edge block")]),
            "its block map does not draw": dump(Local=[mark("attained", "O07 Home block")]),
            "not on the block it outlines": dump(Global=[mark("selected", "O07 Home block")]),
        }
        for words, spoiled in cases.items():
            with self.subTest(words):
                found = c.block_mark_problems(1, spoiled)
                self.assertEqual(len(found), 1, found)
                self.assertIn(words, found[0])
        # The base-pick run checks the marks at every step it checks the block map.
        sidecar = text(SHELL / "d03_c.py")
        self.assertEqual(sidecar.count("problems += block_mark_problems(step, dumps[step])"), 1)
        self.assertLess(sidecar.index("problems += block_problems(step, dumps[step])"), sidecar.index("problems += block_mark_problems(step, dumps[step])"))


class C24LinkMarkClick(unittest.TestCase):
    """C24 (ADR-D01.41; D03-C-04): the camera link's mark takes a click, on either frame, and the click runs the row
    camera.link. The behaviour is the Look Lab check's and the console test's; these pin the lines they stand on,
    that only a host that carries the row turns the click on, and what a window run reads of it."""

    def test_a_view_mark_takes_a_click_only_where_the_frame_names_its_glyph(self):
        frame = text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        for line in ("public Func<string, bool>? Presses { get; set; }", "public event Action<ViewMark>? MarkPressed;",
                     """public static string MarkName(string view, string glyph) => view + "Mark_" + glyph.Replace('.', '_');""",
                     "if (Presses?.Invoke(mark.Glyph) != true) return;",
                     "chip.MouseFilter = MouseFilterEnum.Stop; chip.MouseDefaultCursorShape = CursorShape.PointingHand;",
                     "if (input is not InputEventMouseButton { Pressed: true, ButtonIndex: MouseButton.Left }) return;",
                     "chip.AcceptEvent(); Safe.Raise(MarkPressed, mark);",
                     # The main views are made again at every rebuild, so the frame keeps the glyphs and the press.
                     "public ISet<string> PressMarks { get; } = new HashSet<string>(StringComparer.Ordinal);",
                     "public event Action<string, ViewMark>? MarkPressed;",
                     "view.Presses = PressMarks.Contains; view.MarkPressed += mark => Safe.Raise(MarkPressed, name, mark);"):
            self.assertIn(line, frame)
        # Both ways a mark reaches a frame wire it: a mark added, and a mark replaced in place (the row's own way).
        self.assertEqual(frame.count("Wire(chip, "), 2)
        self.assertIn("        Wire(chip, new ViewMark(glyph, text, colourToken, tooltip));\n        Marks.AddChild(chip);\n", frame)
        self.assertIn("            Wire(chip, with);\n            Marks.AddChild(chip);", frame)
        # A free pane's head repeats Global's frame-wide marks with the plain chip: no copy takes a click.
        fill = frame[frame.index("private void FillPaneMarks("):]
        self.assertNotIn("Wire(", fill)
        # Nothing in the shared library names a glyph: a host asks.
        self.assertEqual(frame.count("PressMarks.Add("), 0)

    def test_the_links_tooltip_says_the_click_and_only_a_host_with_the_row_asks(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "ViewLink.cs")
        self.assertIn('public const string ClickUnlinks = " Click to unlink.", ClickLinks = " Click to link.";', model)
        self.assertIn("public static LinkMark? Of(bool? linked, bool clicks = false) => linked switch", model)
        self.assertIn('"Rotation linked: one camera turns Global and Local together." + (clicks ? ClickUnlinks : "")),', model)
        self.assertIn('"Rotation unlinked: Global and Local each turn with their own camera." + (clicks ? ClickLinks : "")),', model)
        marks = text(LAB / "app" / "Chrome" / "Ui" / "ViewLinkMarks.cs")
        self.assertIn("if (Of(linked(), view.Presses?.Invoke(Glyph) == true) is { } mark) view.AddMark(mark.Glyph, mark.Text, mark.Colour, mark.Tip);", marks)
        self.assertIn("public static void TakeClicks(ChromeFrame frame, Action run)", marks)
        self.assertIn("frame.PressMarks.Add(Glyph);\n        frame.MarkPressed += (_, mark) => { if (mark.Glyph == Glyph) run(); };", marks)
        # The shell asks where the row is registered (D02 on), and the click runs the row with no argument.
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("if (d03Drafts.Contains(ViewLink.Row)) ViewLink.TakeClicks(frame, () => Execute(ViewLink.Row, null));", chrome)
        self.assertLess(chrome.index("void Execute(string command, string? argument) => ExecuteAt(command, argument, null);"),
                        chrome.index("ViewLink.TakeClicks(frame"))
        # Look Lab carries no camera.link row and asks for no click: its only TakeClicks is none, and the check that
        # stands in for a host takes its glyph back.
        for path in sorted((LAB / "app" / "Live").glob("*.cs")):
            self.assertNotIn("ViewLink.TakeClicks(", text(path), path.name)
        check = text(LAB / "app" / "Live" / "D03UiC.cs")
        self.assertIn("        TheLinkMarkTakesAClick(frame, fault);\n", check)
        self.assertIn("frame.MarkPressed -= hear; frame.PressMarks.Remove(ViewLink.Glyph);", check)
        self.assertIn('GD.Print($"LOOKLAB_D03_LINK_MARK clicks={heard.Count} views={heard.Distinct().Count()}");', check)
        # The row keeps no key.
        for keymap in sorted((LAB / "data" / "design").glob("keymap*.json")):
            self.assertNotIn('"camera.link"', text(keymap), keymap.name)

    def dumps(self) -> list[dict]:
        c = imported("d03_c")
        linked, out = True, []
        for step, do in enumerate(c.LINK_STEPS):
            linked = c.LINK_AT.get(step, linked)
            mark = c.LINK_WORDS[linked] + " | " + c.LINK_SAID[linked] + c.LINK_CLICK[linked]
            out.append({"do": do, "d03": {"c_views": {"linked": linked}},
                        "global_marks": ["committed | This view shows the committed state.", mark],
                        "local_marks": [mark],
                        "lines": [["frame", c.LINK_SAID[linked] if step > 1 else "Ready"], ["view", c.LINK_WORDS[linked]]]})
        return out

    def test_the_script_and_its_expectation(self):
        c = imported("d03_c")
        script = json.loads(text(SHELL / "d02_scripts" / "d03-c-link-mark.json"))
        self.assertEqual((script["name"], script["puzzle"], script["format"]), (c.LINK_MARK, "jumble-off", "magic600-d02-script/1"))
        steps = ["start"] + [f"wait {step['wait_ms']} ms" if "wait_ms" in step else f"click {step['click_control']}" if "click_control" in step
                             else " ".join(filter(None, ("command", step["command"], step.get("argument")))) for step in script["steps"]]
        self.assertEqual(steps, c.LINK_STEPS)
        self.assertIn(c.LINK_MARK, c.IN_SAMPLE_MODE)
        self.assertNotIn(c.LINK_MARK, c.ON_FIXTURE)
        self.assertIs(c.EXPECT[c.LINK_MARK], c.expect_link_mark)
        run = imported("d02_run")
        self.assertEqual(run.EXPECT[c.LINK_MARK].__code__.co_code, c.expect_link_mark.__code__.co_code)
        self.assertIn(c.LINK_MARK, run.IN_SAMPLE_MODE)
        # The names the script clicks are the frame's names for the link's mark on each view, and its words are the
        # model's; the driver's click on a named control is a left click at its centre.
        self.assertEqual((c.LINK_GLOBAL, c.LINK_LOCAL), ("GlobalMark_mark_link", "LocalMark_mark_link"))
        model = text(LAB / "app" / "Chrome" / "Model" / "ViewLink.cs")
        self.assertIn('public const string Glyph = "mark.link";', model)
        self.assertIn('public const string Linked = "rotation", Unlinked = "rotation unlinked";', model)
        for linked in (True, False):
            self.assertIn('"' + c.LINK_SAID[linked] + '"', model)
            self.assertIn('"' + c.LINK_CLICK[linked] + '"', model)
        self.assertIn('Global = View("Global", globalContent); Local = View("Local", ', text(LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs"))
        driver = text(PROJECT / "D02" / "ShellJumble.cs")
        self.assertIn('if (_frame.FindChild(clicked.GetString()!, true, false) is Control control && control.IsVisibleInTree())', driver)
        self.assertIn('json.WriteStringValue(string.Join(" ", words) + " | " + chip.TooltipText);', driver)
        self.assertIn('["linked"] = ShellLocal.Linked,', text(PROJECT / "D03" / "RowsC.cs"))

        self.assertEqual(c.expect_link_mark(self.dumps(), {}, None), [])
        # With labels off a chip's words lie in its tooltip: the dump writes " | <word>: <tooltip>".
        hidden = self.dumps()
        for dump in hidden:
            for place in ("global_marks", "local_marks"):
                dump[place] = [" | " + mark.replace(" | ", ": ", 1) if "Rotation" in mark else mark for mark in dump[place]]
        self.assertEqual(c.expect_link_mark(hidden, {}, None), [])

        def fault(change) -> list[str]:
            dumps = self.dumps()
            change(dumps)
            return c.expect_link_mark(dumps, {}, None)
        self.assertTrue(fault(lambda d: d.pop())[0].startswith("the steps written were"))
        # A click that changed nothing: the link, the marks and the frame's line all say so.
        stuck = fault(lambda d: d.__setitem__(3, {**self.dumps()[1], "do": d[3]["do"]}))
        self.assertTrue(any("step 3: the rotation's link is True, not False" in p for p in stuck))
        self.assertTrue(any("step 3: global_marks names the link as" in p for p in stuck))
        self.assertTrue(any("step 3: local_marks names the link as" in p for p in stuck))
        self.assertTrue(any("step 3: the frame does not say" in p for p in stuck))
        # A mark whose tooltip names no click, a frame with no link mark or two, and a mark with the other word.
        self.assertTrue(any("step 0: local_marks names the link" in p
                            for p in fault(lambda d: d[0].update(local_marks=[c.LINK_WORDS[True] + " | " + c.LINK_SAID[True]]))))
        self.assertTrue(any("step 5: global_marks names the link as []" in p for p in fault(lambda d: d[5].update(global_marks=[]))))
        self.assertTrue(any("step 7: local_marks names the link" in p for p in fault(lambda d: d[7]["local_marks"].append(d[7]["local_marks"][0]))))
        self.assertTrue(any("step 9: global_marks names the link" in p
                            for p in fault(lambda d: d[9].update(global_marks=["rotation unlinked | " + c.LINK_SAID[True] + c.LINK_CLICK[True]]))))
        # The frame's line says the link alone: the click's words are the tooltip's.
        self.assertTrue(any("step 3: the frame does not say" in p
                            for p in fault(lambda d: d[3].update(lines=[["frame", c.LINK_SAID[False] + c.LINK_CLICK[False]]]))))
        # A mark the driver did not find is a step the script did not write: the run fails on its steps.
        missed = fault(lambda d: d[2].update(do="click GlobalMark_mark_link (not found)"))
        self.assertEqual(len(missed), 1)
        self.assertIn("click GlobalMark_mark_link (not found)", missed[0])

    def test_the_checks_are_registered_and_the_step_is_recorded(self):
        self.assertIn("ViewLink.Of(linked, true)!", text(LAB / "tests" / "D03CTests.cs"))
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        step = framework[framework.index("**C24. The camera link's mark takes a click.**"):framework.index("**A23. ")]
        for words in ("ADR-D01.41; D03-C-04", "- **As built:**", "`camera.link`", "`d03-c-link-mark`", "The row keeps no key", "Not built"):
            self.assertIn(words, step)
        self.assertIn("| 79 | With `--d02 --sample`: put the pointer on the mark \"rotation\" on Global's border", framework)


class C23ViewLines(unittest.TestCase):
    """C23 (ADR-D01.36, .45; D03-F-02): each main view's line shows its gestures as icons with their words, on a row
    under the status line, and the view's zoom as a set and an effective value where the two differ. The behaviour is
    the console test's and the Look Lab check's; these pin the lines they stand on, that the shell names the gestures
    it really takes, and what a window run reads."""

    FRAME = LAB / "app" / "Chrome" / "Ui" / "ChromeFrame.cs"

    def test_the_model_names_the_hands_act_and_keeps_gestures_under_the_cap(self):
        model = text(LAB / "app" / "Chrome" / "Model" / "ViewGestures.cs")
        for line in ('public sealed record ViewGesture(string Icon, string Words);',
                     'public const string Drag = "gesture.drag", Wheel = "gesture.wheel", Click = "gesture.click", Keys = "bind.key";',
                     'string icon = act.EndsWith("drag", StringComparison.Ordinal) ? Drag : act.EndsWith("click", StringComparison.Ordinal) ? Click : act == "wheel" ? Wheel : Keys;',
                     "public static int Kept(IReadOnlyList<ViewGesture> gestures, int cap = StatusLine.Cap)",
                     "length += (kept == 0 ? 0 : StatusLine.Separator.Length) + gesture.Words.Length;",
                     "double drawn = limit is double most && most < asked ? most : asked;",
                     "if (Math.Abs(asked - 1) < Slack && Math.Abs(drawn - 1) < Slack) return null;",
                     'return Math.Abs(asked - drawn) < Slack ? "zoom " + Times(asked) : $"zoom {Times(asked)} asked, {Times(drawn)} drawn";'):
            self.assertIn(line, model)
        # The three icons are the icon set's, each with a glyph no other icon has; a key has the key binding's icon.
        icons = json.loads(text(LAB / "data" / "design" / "icons.json"))["icons"]
        self.assertEqual(icons["gesture.drag"], {"glyph": "hand-grab", "fallback": "d"})
        self.assertEqual(icons["gesture.wheel"], {"glyph": "mouse", "fallback": "w"})
        self.assertEqual(icons["gesture.click"], {"glyph": "pointer", "fallback": "c"})
        self.assertIn("bind.key", icons)
        self.assertEqual(len({entry["glyph"] for entry in icons.values()}), len(icons))
        # The Python mirror the window run uses agrees with the model's rules.
        c = imported("d03_c")
        self.assertEqual((c.LINES_CAP, c.LINES_JOIN), (96, "  \u00b7  "))
        self.assertEqual((c.gestures_kept(c.LINES_POINTER + c.LINES_KEYS), c.gestures_kept(c.LINES_POINTER)), (5, 5))
        self.assertEqual((c.gestures_kept(c.LINES_POINTER, 15), c.gestures_kept(c.LINES_POINTER, 14), c.gestures_kept([])), (1, 0, 0))
        self.assertEqual([c.gesture_icon(words) for words in c.LINES_POINTER + c.LINES_KEYS],
                         ["gesture.drag", "gesture.drag", "gesture.wheel", "gesture.drag", "gesture.click", "gesture.click",
                          "gesture.drag", "bind.key", "bind.key"])
        self.assertEqual([c.zoom_words(1, None), c.zoom_words(1, 14.2), c.zoom_words(2, None), c.zoom_words(1.1 ** 3, 55.65),
                          c.zoom_words(.5, 14.2), c.zoom_words(16, 14.222), c.zoom_words(16, 18), c.zoom_words(1, .5)],
                         [None, None, "zoom \u00d72", "zoom \u00d71.33", "zoom \u00d70.5", "zoom \u00d716 asked, \u00d714.2 drawn",
                          "zoom \u00d716", "zoom \u00d71 asked, \u00d70.5 drawn"])

    def test_the_frame_has_a_row_of_gestures_and_a_status_line_without_them(self):
        frame = text(self.FRAME)
        for line in ('public HFlowContainer Gestures { get; } = new() { Name = "GestureRow", SizeFlagsHorizontal = SizeFlags.ExpandFill };',
                     'var gestureRow = new MarginContainer { Name = "GestureMargin", Visible = false };',
                     "gestureRow.AddChild(Gestures); lines.AddChild(gestureRow);",
                     # The hosts' written gestures go through the model; the same gestures again build nothing.
                     "public void SetStatus(string? hovered, IReadOnlyList<string> gestures, string? values) => SetStatus(hovered, ViewGestures.Of(gestures), values);",
                     "bool same = status.Gestures.SequenceEqual(gestures);", "if (!same) ShowGestures();",
                     "int kept = ViewGestures.Kept(status.Gestures);",
                     "foreach (ViewGesture gesture in status.Gestures.Take(kept))",
                     # An icon only where the icon font has its glyph; the words are there always.
                     'if (ChromeIcons.Glyph(gesture.Icon) != null) { Label icon = ChromeWidgets.Text("", "DimLabel"); ChromeIcons.Apply(icon, gesture.Icon, tokens.Px("icon.small")); chip.AddChild(icon); }',
                     'Label words = ChromeWidgets.Text(gesture.Words, "DimLabel"); words.SetMeta("gesture", gesture.Icon); chip.AddChild(words);',
                     "Gestures.TooltipText = ViewGestures.Line(status.Gestures);",
                     "if (Gestures.GetParent() is Control row) row.Visible = kept > 0;",
                     "Status.Text = FullText.Line(keyNote, fullText, StatusLine.Compose(head, named, status.Values));"):
            self.assertIn(line, frame)
        # The row sits between the status line and the name's row.
        self.assertLess(frame.index("statusRow.AddChild(Status); lines.AddChild(statusRow);"), frame.index("gestureRow.AddChild(Gestures); lines.AddChild(gestureRow);"))
        self.assertLess(frame.index("gestureRow.AddChild(Gestures); lines.AddChild(gestureRow);"), frame.index("var row = new HBoxContainer(); lines.AddChild(row);"))
        self.assertNotIn("status.Gestures.Append(", frame)
        # Look Lab's own host writes its gestures as before, and they become drags.
        lab = text(LAB / "app" / "Live" / "LabFrame.cs")
        self.assertIn('frame.Global.SetStatus(null, new[] { "drag: rotate 4D" },', lab)
        self.assertIn('new[] { "drag: turn" }, null);', lab)

    def test_the_shell_names_the_gestures_it_takes_and_follows_the_zoom(self):
        c = imported("d03_c")
        lines = text(PROJECT / "D03" / "ViewLines.cs")
        quoted = lambda words: "{ " + ", ".join(f'"{word}"' for word in words) + " }"
        self.assertIn("public static readonly string[] Pointer = " + quoted(c.LINES_POINTER[:4]) + ";", lines)
        self.assertIn("public static readonly string[] WithSession = " + quoted(c.LINES_POINTER[4:]) + ";", lines)
        self.assertIn("public static readonly string[] TwistKeys = " + quoted(c.LINES_KEYS) + ";", lines)
        self.assertIn("(pointer ? Pointer : Array.Empty<string>()).Concat(pointer && session ? WithSession : Array.Empty<string>()).Concat(keys ? TwistKeys : Array.Empty<string>()));", lines)
        self.assertIn("ShellJumble.On ? (ShellJumble.Zoom.Target(view), ShellShape.ZoomLimit(view)) : (1, null);", lines)
        # The words are true to the shell's input: the drags' bindings, the pan, the wheel, the pick and the menu.
        camera = text(PROJECT / "D02" / "ShellCamera.cs")
        self.assertIn("(MouseButton.Right, false) => DragKind.Turn4D,", camera)
        self.assertIn("(MouseButton.Left, false) => DragKind.Spin3D,", camera)
        self.assertIn("_view = button.CtrlPressed ? viewAt(button.Position) : null;", text(PROJECT / "D02" / "ShellPan.cs"))
        zoom = text(PROJECT / "D02" / "ShellZoom.cs")
        self.assertIn("public const double MaxFactor = 16;", zoom)
        self.assertIn("public const double Step = 1.1;", zoom)
        self.assertEqual((c.LINES_NOTCH, c.LINES_MOST), (1.1, 16))
        shell = text(PROJECT / "Shell.cs")
        self.assertIn("if (D02.ShellJumble.On && _session && !menuPointer)", shell)
        self.assertIn("else D02.ShellPick.Click(at.X, at.Y, ViewAt(up.Position));", shell)
        self.assertIn("menuChrome.OpenContextMenu(right.Position);", shell)
        self.assertIn("if (D02.ShellJumble.On && D02.ShellJumble.Zoom.Follow(@event, ViewAt))", shell)
        # The session's flag reaches the lines, and the lines follow the zoom once a frame.
        self.assertIn("D03.ViewLines.Session = () => _session;", shell)
        self.assertIn("D03.ViewLines.Session = null;", shell)
        self.assertEqual(shell.count("_chrome?.FollowViewLines();"), 1)
        # The limit is the core's largest zoom over the view's opening zoom, the same product ApplyZoom caps.
        shape = text(PROJECT / "D02" / "ShellShape.cs")
        self.assertIn("public static double? ZoomLimit(ulong view) =>", shape)
        self.assertIn("? CoreZoomMax / zoom : null;", shape)
        self.assertIn("shape[3] = (float)Math.Min(zoom * factor, CoreZoomMax);", shape)
        chrome = text(PROJECT / "ShellChrome.cs")
        describe = chrome[chrome.index("    private void DescribeViewLines()"):chrome.index("    private void Describe()")]
        for line in ("Frame.Global.SetStatus(null, ViewLines.Gestures(ShellJumble.On, session, true),",
                     'ViewValues.Join(Revision is { } shown ? "revision " + shown.ToString(CultureInfo.InvariantCulture) : null, '
                     'ViewLines.Zoom(HostLibrary.View)));',
                     'Frame.Global.SetStatus("not drawn", Array.Empty<ViewGesture>(), null);',
                     "Frame.Local.SetStatus(null, ViewLines.Gestures(ShellJumble.On, session, false), ViewLines.Zoom(HostLibrary.Local));",
                     'Frame.Local.SetStatus("not drawn yet", Array.Empty<ViewGesture>(), null);',
                     "if (_linesSaid == LinesNow()) return;"):
            self.assertIn(line, describe)
        # K2 P2: the revision is the one on the screen, and only the open solve's (K2P2CommittedNeedsAnOpenSolve).
        self.assertIn("private ulong? Revision => Feed.Shows(_shown);", chrome)
        self.assertEqual(chrome.count(".SetStatus("), 4)
        self.assertIn("        Frame.Local.ClearMarks();\n        DescribeViewLines();\n", chrome)
        # The dump and the script's wheel in Local.
        rows = text(PROJECT / "D03" / "RowsC.cs")
        self.assertIn('views["view_lines"] = new SortedDictionary<string, object?>(StringComparer.Ordinal)', rows)
        for field in ('["row"] = view.Gestures.IsVisibleInTree(),', '["shown"] = view.GesturesShown.Select(gesture => new[] { gesture.Icon, gesture.Words }).ToArray(),',
                      '["all"] = view.Gestures.TooltipText,', '["asked"] = asked, ["limit"] = limit'):
            self.assertIn(field, rows)
        driver = text(PROJECT / "D02" / "ShellJumble.cs")
        self.assertIn('var wheelInLocal = step.TryGetProperty("in", out var wheelView) && wheelView.GetString() == "local";', driver)
        self.assertIn('_doing = "wheel " + notches.ToString(CultureInfo.InvariantCulture) + (wheelInLocal ? " in local" : "");', driver)
        self.assertIn("var wheelOpening = wheelInLocal ? _frame.LocalOpening : _frame.Opening;", driver)

    def dumps(self, limit: float = 14.222, glyphs: bool = True) -> list[dict]:
        c = imported("d03_c")
        out = []
        for step, do in enumerate(c.LINES_STEPS):
            asked = c.LINES_ASKED.get(step) or c.LINES_ASKED.get(step + 1) or (1, 1)
            lines, status, screen = {}, {}, []
            for view, factor, keys, most in (("Global", asked[0], c.LINES_KEYS, 55.65), ("Local", asked[1], [], limit)):
                every = c.LINES_POINTER + keys
                shown = [[c.gesture_icon(words), words] for words in every[:c.gestures_kept(every)]]
                lines[view] = {"row": True, "shown": shown, "glyphs": len(shown) if glyphs else 0, "all": c.LINES_JOIN.join(every),
                               "zoom": {"asked": factor, "limit": most}}
                values = "  ".join(filter(None, ("revision 0" if view == "Global" else None, c.zoom_words(factor, most))))
                status[view] = "nothing hovered" + (c.LINES_JOIN + values if values else "")
                screen += [["view:" + view, status[view]]] + [["view:" + view, words] for _, words in shown]
            out.append({"do": do, "sample": True, "lines": screen, "d03": {"c_views": {"view_lines": lines, "status_lines": status}}})
        return out

    def test_the_script_and_its_expectation(self):
        c = imported("d03_c")
        script = json.loads(text(SHELL / "d02_scripts" / "d03-c-view-lines.json"))
        self.assertEqual((script["name"], script["puzzle"], script["format"], script["resolution"]),
                         (c.LINES, "jumble-off", "magic600-d02-script/1", "2000x1200"))
        steps = ["start"] + [f"wait {step['wait_ms']} ms" if "wait_ms" in step
                             else f"wheel {step['wheel']}" + (" in local" if step.get("in") == "local" else "") for step in script["steps"]]
        self.assertEqual(steps, c.LINES_STEPS)
        self.assertIn(c.LINES, c.IN_SAMPLE_MODE)
        self.assertIs(c.EXPECT[c.LINES], c.expect_view_lines)
        expect = c.expect_view_lines
        # Good runs: the limit cuts Local's largest zoom, or does not; with the icon font, or without.
        for good in (self.dumps(), self.dumps(limit=18.3), self.dumps(glyphs=False)):
            self.assertEqual(expect(good, {}, None), [])
        said = self.dumps()[5]["d03"]["c_views"]["status_lines"]["Local"]
        self.assertTrue(said.endswith("zoom \u00d716 asked, \u00d714.2 drawn"), said)
        self.assertTrue(self.dumps(limit=18.3)[5]["d03"]["c_views"]["status_lines"]["Local"].endswith(c.LINES_JOIN + "zoom \u00d716"))

        def broken(change) -> list[str]:
            dumps = self.dumps()
            change(dumps)
            return expect(dumps, {}, None)

        def lines(dumps, step, view):
            return dumps[step]["d03"]["c_views"]["view_lines"][view]

        def status(dumps, step):
            return dumps[step]["d03"]["c_views"]["status_lines"]

        self.assertTrue(any("the steps written were" in problem for problem in broken(lambda d: d[4].update(do="wheel 40"))))
        self.assertIn("a step ran outside sample mode", broken(lambda d: d[3].update(sample=False)))
        self.assertTrue(any(problem.startswith("step 1: Local's gesture row shows") for problem in broken(lambda d: lines(d, 1, "Local").update(row=False))))
        self.assertTrue(any(problem.startswith("step 3: Global's gesture row shows")
                            for problem in broken(lambda d: lines(d, 3, "Global")["shown"].append(["gesture.click", "right click: menu"]))))
        self.assertTrue(any(problem.startswith("step 3: Global's row names")
                            for problem in broken(lambda d: lines(d, 3, "Global").update(all=c.LINES_JOIN.join(c.LINES_POINTER)))))
        self.assertTrue(any(problem.startswith("step 7: Local's row draws 3 glyphs") for problem in broken(lambda d: lines(d, 7, "Local").update(glyphs=3))))
        self.assertTrue(any(problem.startswith("step 9: Global's status line still carries ['drag: turn view']")
                            for problem in broken(lambda d: status(d, 9).update(Global="nothing hovered" + c.LINES_JOIN + "drag: turn view" + c.LINES_JOIN + "revision 0"))))
        self.assertTrue(any(problem.startswith("step 5: Local's wheel asked for 1") for problem in broken(lambda d: lines(d, 5, "Local")["zoom"].update(asked=1))))
        self.assertTrue(any(problem.startswith("step 5: Local's status line reads") for problem in broken(lambda d: status(d, 5).update(Local="nothing hovered"))))
        self.assertTrue(any(problem.startswith("step 5: Local's status line reads")
                            for problem in broken(lambda d: status(d, 5).update(Local="nothing hovered" + c.LINES_JOIN + "zoom \u00d716"))))
        self.assertTrue(any(problem.startswith("step 9: Global's status line ends")
                            for problem in broken(lambda d: status(d, 9).update(Global="nothing hovered" + c.LINES_JOIN + "revision 0  zoom \u00d71.33"))))
        self.assertTrue(any(problem.startswith("step 3: Global's status line ends") for problem in broken(lambda d: status(d, 3).update(Global="nothing hovered"))))
        self.assertTrue(any(problem.startswith("step 1: Local's status line reads")
                            for problem in broken(lambda d: status(d, 1).update(Local="nothing hovered" + c.LINES_JOIN + "zoom \u00d72"))))

    def test_the_checks_and_the_framework_record_the_step(self):
        self.assertIn('("D03C23TheViewLinesGesturesAndValues", D03C23TheViewLinesGesturesAndValues),', text(LAB / "tests" / "D03CTests.cs"))
        check = text(LAB / "app" / "Live" / "D03UiC.cs")
        self.assertIn("        AViewsLineShowsItsGesturesAsIcons(frame, fault);\n", check)
        self.assertIn('GD.Print($"LOOKLAB_D03_VIEW_LINES shown=5 of=8 glyphs={glyphs} none=1");', check)
        self.assertIn("finally { shown.SetStatus(before.Host, before.Gestures, before.Values); }", check)
        framework = text(ROOT / "docs" / "progress" / "1.0" / "adr-d03-build-framework.md")
        step = framework[framework.index("**C23. The view status line's gestures and values.**"):framework.index("**D18. ")]
        for words in ("ADR-D01.36, .45; D03-F-02", "- **As built:**", "`d03-c-view-lines`", "`gesture.drag`", "Not built"):
            self.assertIn(words, step)
        self.assertIn("| 83 | With `--d02 --sample`: look under each view's status line.", framework)


if __name__ == "__main__":
    unittest.main()
