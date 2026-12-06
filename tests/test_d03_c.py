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


def imported(name: str):
    sys.path.insert(0, str(SHELL))
    try:
        return __import__(name)
    finally:
        sys.path.remove(str(SHELL))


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
            anchors = {"Global": [{"name": "target", "x": .4, "y": .6, "slot": 1299, "on_piece": False}], "Local": []}
        return {"do": step, "sample": True, "lines": [["frame", words] for words in said],
                "pick": {"selection": sel, "hover": hov, "asked": 3, "hits": 2, "misses": 1, "stale": 0, "dropped": 0},
                "local_plan": {"jumble": False, "cap": -1, "framed": cell, "by_selection": selection is not None,
                               "words": ""},
                "d03": {"c_views": {"outline": {"hover": hover, "selection": selection, "revision": revision},
                                    "target": target, "orbit": 0, "anchors": anchors}}}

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
        played = ["start"]
        for step in self.script["steps"]:
            if "wait_ms" in step:
                played.append(f"wait {step['wait_ms']} ms")
            elif "click" in step:
                played.append("click " + " ".join(f"{v:g}" for v in step["click"]))
            elif "chord" in step:
                played.append("chord " + step["chord"])
            elif "drag" in step:
                played.append("drag " + " ".join(f"{v:g}" for v in step["drag"]))
        self.assertEqual(played, self.c.BASE_PICK_STEPS)
        run = imported("d02_run")
        self.assertEqual(run.EXPECT[self.SCRIPT].__name__, "expect_base_pick")
        self.assertIn(self.SCRIPT, run.IN_SAMPLE_MODE)
        self.assertNotIn(self.SCRIPT, run.ON_FIXTURE)

    def test_a_good_run_passes(self):
        self.assertEqual(self.problems(self.good()), [])

    def test_e_that_says_why_it_cannot_set_a_target_passes(self):
        dumps = self.good()
        for i in range(4, len(dumps)):
            dumps[i]["d03"]["c_views"]["target"] = 4
        dumps[5]["lines"] = [["frame", self.c.NO_TARGET]]
        self.assertEqual(self.problems(dumps), [])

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
            "the revision moved": lambda d: d[6]["d03"]["c_views"]["outline"].update(revision=8),
            "Global draws none of the strip's anchors": lambda d: d[1]["d03"]["c_views"]["anchors"].update(Global=[]),
            "off the view": lambda d: d[3]["d03"]["c_views"]["anchors"]["Global"][0].update(x=1.5),
            "Local has no anchor layer": lambda d: d[3]["d03"]["c_views"]["anchors"].update(Local=None),
            "carries no strip anchors": lambda d: d[3]["d03"]["c_views"].pop("anchors"),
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
        # RowsC carries no row yet, and its Dump writes nothing but its own key.
        self.assertIn("public bool Handles(string command, string? argument) => false;", rows)
        self.assertEqual(re.findall(r'line\["([a-z_]+)"\]', rows), ["c_views"])
        shell = text(PROJECT / "Shell.cs")
        self.assertEqual(shell.count("D03.RowsC.Sample = () => _chrome?.Sample;"), 1)
        model = text(LAB / "app" / "Chrome" / "Model" / "CorePlaces.cs")
        self.assertIn("public IReadOnlyList<AnchorPlace> AnchorPlaces(SolvingState state, Func<int, int, (double X, double Y)?>? project)", model)
        self.assertIn('("D03CAnchorPlacesFollowTheStrip", D03CAnchorPlacesFollowTheStrip)', text(LAB / "tests" / "D03CTests.cs"))


class DumpHoldsOnlyWhatIsDrawn(unittest.TestCase):
    """CS, Fable's M3: a dump holds only what is on screen. The anchor layer (Chrome/Ui/SolvingSurface.cs, AnchorLayer)
    draws each anchor's glyph (its name), at its place, larger when it sits on a piece; it draws no number, and the pick
    inspector strip is off in sample mode. So an anchor's dump fields are exactly name, x, y and on_piece."""

    DRAWN = {"name", "x", "y", "on_piece"}

    def test_rows_c_dumps_only_the_anchor_fields_the_layer_draws(self):
        rows = text(PROJECT / "D03" / "RowsC.cs")
        anchors = rows[rows.index("private static object?[]? Anchors("):]
        anchors = anchors[:anchors.index("}).ToArray();")]
        self.assertEqual(set(re.findall(r'\["([a-z_]+)"\] = anchor\.', anchors)), self.DRAWN)

    def test_the_expectation_refuses_an_anchor_field_nothing_draws(self):
        c = imported("d03_c")
        dump = {"d03": {"c_views": {"anchors": {
            "Global": [{"name": "target", "x": .4, "y": .6, "on_piece": False, "slot": 1299}], "Local": []}}}}
        found = c.anchor_problems(1, dump)
        self.assertTrue(any("not drawn" in problem for problem in found), found)
        drawn = {"d03": {"c_views": {"anchors": {
            "Global": [{"name": "target", "x": .4, "y": .6, "on_piece": False}], "Local": []}}}}
        self.assertEqual(c.anchor_problems(1, drawn), [])


if __name__ == "__main__":
    unittest.main()
