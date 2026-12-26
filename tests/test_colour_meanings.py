"""The table of what every colour means (tools/design/colour_meanings.py): it holds, its page is current, and each rule
of the check refuses a planted fault. Computed from colour values only, so it is no evidence about a screen."""
from __future__ import annotations

import contextlib
import copy
import importlib.util
import io
import sys
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("colour_meanings", ROOT / "tools/design/colour_meanings.py")
cm = importlib.util.module_from_spec(spec)
sys.modules["colour_meanings"] = cm
spec.loader.exec_module(cm)

SHIPPED = cm.load()


class ColourMeanings(unittest.TestCase):
    def setUp(self):
        self.table = cm.Table(copy.deepcopy(SHIPPED.data), copy.deepcopy(SHIPPED.files), SHIPPED.rules)

    def row(self, name: str) -> dict:
        return self.table.by_id[name]

    def propose(self, name: str, theme: str, colour: str) -> None:
        self.row(name)[theme].update(proposed=colour, why="A planted fault.", state="open")

    def refused(self, *words: str) -> None:
        """Exactly this fault, not merely some fault: one line of the refusals holds all the words."""
        found = cm.refusals(self.table)
        self.assertTrue(any(all(w in line for w in words) for line in found), f"{words} not in {found[:8]}")

    # ---- the table as it stands
    def test_the_table_holds_and_its_page_is_current(self):
        self.assertEqual([], cm.refusals(SHIPPED))
        self.assertEqual(cm.page(SHIPPED), cm.PAGE.read_text(encoding="utf-8"))
        self.assertEqual(cm.dumped(SHIPPED.data), cm.TABLE.read_text(encoding="utf-8"))

    def test_no_look_is_settled_by_the_table(self):
        """A proposal and a colour that is only read from a drawing wait for the owner, and the page says so."""
        for row in SHIPPED.rows:
            for theme in cm.THEMES:
                if row[theme].get("proposed"):
                    self.assertIn("open, proposed", cm.shown(SHIPPED, row, theme)[1], row["id"])
                elif row[theme].get("basis") == "drawing":
                    self.assertIn("open, from the option's drawing", cm.shown(SHIPPED, row, theme)[1], row["id"])

    def test_the_picked_stickers_stay(self):
        for i in range(1, 9):
            for theme in cm.THEMES:
                entry = SHIPPED.by_id[f"sticker.{i}"][theme]
                self.assertEqual("stated", entry["basis"])
                self.assertNotIn("proposed", entry)

    # ---- the measures
    def test_the_colour_maths_is_the_products(self):
        files = SHIPPED.files["graphite"]
        self.assertEqual(["#04060a", "#549de5", "#c28e24"],
                         [files[t] for t in ("scene.solving", "strip.cell.target", "state.preview")])
        self.assertAlmostEqual(21, cm.contrast("#000000", "#ffffff"), 6)
        self.assertAlmostEqual(4.48, cm.contrast("#777777", "#ffffff"), 2)
        self.assertAlmostEqual(1, cm.distances("#000000", "#ffffff")["normal"], 3)
        for vision in cm.VISIONS:       # grey stays grey in every simulated sight
            self.assertEqual("#808080", cm.hexed(cm.simulate(cm.rgb("#808080"), vision)))
        gallery = (ROOT / "tools/looklab/app/Chrome/Model/Gallery.cs").read_text(encoding="utf-8")
        self.assertRegex(gallery, r"Needed = 0?\.09, NeededSimulated = 0?\.045")

    # ---- each rule refuses its fault
    def test_a_colour_of_the_theme_files_without_a_row(self):
        self.table.files["graphite"]["state.new"] = "#123456"
        self.refused("graphite: state.new (#123456) has no row")

    def test_a_class_of_a_new_palette_needs_no_new_row_but_a_ninth_class_does(self):
        self.table.files["paper"].update({f"paper.new/{i}": "#123456" for i in range(1, 9)})
        self.assertEqual([], cm.refusals(self.table))
        self.table.files["paper"]["paper.new/9"] = "#123456"
        self.refused("paper.new/9", "has no row")

    def test_a_colour_in_two_rows_or_in_no_file(self):
        self.row("mark.target")["tokens"].append("state.preview")
        self.refused("graphite: state.preview is in 2 rows: mark.target, state.preview")
        self.row("mark.target")["tokens"][-1] = "state.gone"
        self.refused("mark.target: paper has no colour state.gone")

    def test_a_theme_file_that_changed_under_the_table(self):
        self.table.files["paper"]["state.selected"] = "#010203"
        self.refused("mark.selected, paper: today's colour is not the files'")

    def test_two_meanings_that_look_alike(self):
        self.row("mark.target")["carrier"] = None
        self.propose("mark.target", "paper", "hue:magenta")
        self.refused("paper: mark.target", "mark.wanted", "too close in view", "normal 0.000")

    def test_the_same_carrier_tells_nothing_apart(self):
        self.propose("mark.target", "paper", "hue:magenta")
        self.assertEqual([], cm.refusals(self.table))
        self.row("mark.target")["carrier"] = dict(self.row("mark.wanted")["carrier"])
        self.refused("paper: mark.target", "mark.wanted", "too close")

    def test_each_simulated_sight_counts(self):
        """The colours of the option's drawing: apart in normal sight, and not for the colour-blind."""
        for theme, a, b, sight in (("graphite", "history", "script", "deutan"), ("graphite", "history", "script", "protan"),
                                   ("graphite", "look", "protect", "tritan"), ("paper", "library", "look", "deutan")):
            with self.subTest(theme=theme, sight=sight):
                self.setUp()
                for kind in (a, b):
                    row = self.row("kind." + kind)
                    row.pop("same_as", None)
                    self.propose(row["id"], theme, row[theme]["picked"])
                self.refused(f"{theme}: kind.{a}", f"kind.{b}", f"{sight} 0.0")
                pair = next(p for p in cm.near_pairs(self.table, theme, "next")
                            if (p["a"], p["b"]) == ("kind." + a, "kind." + b))
                self.assertNotIn("normal", pair["sights"])

    def test_colour_alone_tells_a_family_apart(self):
        """Other shapes excuse two marks, but never two classes of words."""
        self.propose("word.type", "graphite", "hue:green")
        self.assertNotEqual(self.row("word.type")["carrier"], self.row("word.value")["carrier"])
        self.refused("graphite: word.type", "word.value", "too close in script")

    def test_a_sticker_in_light_and_another_in_shade(self):
        table = self.table
        self.assertEqual([], cm.shade_problems(table, "paper", "next"))
        table.families["stickers"]["keeps"]["paper"] = .5
        self.refused("paper: sticker.", "at 50% look alike")

    def test_text_and_marks_need_contrast(self):
        self.propose("ink.secondary", "graphite", self.row("ink.secondary")["graphite"]["today"][0])
        self.propose("ink.sign", "graphite", self.row("ink.secondary")["graphite"]["today"][0])
        self.refused("ink.secondary #acb2b9 on ground.body #46484b has 4.29:1 of 4.5:1")
        self.propose("ink.primary", "graphite", "#c0c0c0")
        self.refused("ink.primary #c0c0c0 on ground.body", "of 7:1")
        self.propose("state.route_draft", "paper", "#d0c0f0")
        self.refused("paper: state.route_draft #d0c0f0", "of 3:1 (border)")

    def test_a_borrowed_colour_needs_contrast_too(self):
        self.row("accent.line")["places"].append("button")
        self.refused("graphite: accent.line #59a0f5 on ground.control #54575a has 2.69:1 of 3:1")

    def test_a_mark_on_stickers_needs_an_edge(self):
        del self.row("mark.target")["edge"]
        self.refused("graphite: marks without an edge", "in view", "mark.target #59a0f5")

    def test_a_proposal_says_why_and_stays_open(self):
        del self.row("mark.target")["paper"]["why"]
        self.refused("mark.target, paper: a proposal needs a reason")
        self.row("mark.target")["paper"].update(why="x", state="done")
        self.refused("mark.target, paper: a proposal is open until the owner accepts it")

    def test_the_minerals_lose_at_most_four_percent(self):
        picked = cm.rgb(self.row("sticker.4")["graphite"]["picked"])
        for keeps, refused in ((.97, False), (.90, True), (1.05, True)):
            with self.subTest(keeps=keeps):
                self.propose("sticker.4", "graphite", cm.hexed([v * keeps for v in picked]))
                self.assertEqual(refused, any("at most 4%" in p for p in cm.proposal_problems(self.table)))

    def test_one_meaning_keeps_one_colour(self):
        self.propose("kind.protect", "paper", "#00704a")
        self.refused("paper: kind.protect means what mark.protected means and has another colour")

    def test_a_row_that_cannot_be_read(self):
        for change, words in ((lambda r: r["places"].append("nowhere"), "no place is named nowhere"),
                              (lambda r: r.update(use="paint"), "paint is no use of a colour"),
                              (lambda r: r.update(family="none"), "no family is named none"),
                              (lambda r: r.update(same_as="none"), "no row is named none"),
                              (lambda r: r.update(takes=["none"]), "no row is named none"),
                              (lambda r: r.update(carrier={"by": "colour", "is": "red"}), "a carrier is one of"),
                              (lambda r: r.update(source=[]), "names no clause or pick"),
                              (lambda r: r["paper"].update(proposed="hue:none"), "hue:none is no colour"),
                              (lambda r: r["paper"].update(picked="#000000"), "states the picked colour or only draws it")):
            with self.subTest(words=words):
                self.setUp()
                change(self.row("mark.target"))
                self.refused("mark.target", words)

    def test_the_command_line(self):
        """--check says 1 for a fault and for a page that is not current, and it writes nothing."""
        def run(table) -> tuple[int, str]:
            out = io.StringIO()
            with mock.patch.object(cm, "load", lambda: table), contextlib.redirect_stdout(out), \
                    mock.patch.object(Path, "write_text", side_effect=AssertionError("--check wrote a file")):
                return cm.main(["--check"]), out.getvalue()
        self.assertEqual(0, run(self.table)[0])
        self.row("mark.target")["meaning"] = "Another meaning."
        code, text = run(self.table)
        self.assertEqual(1, code)
        self.assertIn("colour-meanings.md: not current", text)
        self.row("mark.target")["source"] = []
        self.assertEqual(1, run(self.table)[0])


if __name__ == "__main__":
    unittest.main()
