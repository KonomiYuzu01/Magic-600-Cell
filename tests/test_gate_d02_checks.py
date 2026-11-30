"""ADR-D02 Astra round 1, group C1: the gate checkers' fixes (renderer/shell/gate_d02.py and d02_run.py's window
checks), on dumps, launch records and event rows in the shapes the product writes (the 27 November 2026 sitting's
records under work/gate-d02/ were the model: the dump keys, the mark strings, the tint and tuning objects).
Headless; nothing launches."""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

import json
import unittest
from pathlib import Path

from test_d02_drawing import workspace_fixture

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools" / "perf" / "d02"))
sys.path.insert(0, str(ROOT / "renderer" / "shell"))
import d02_run  # noqa: E402
import gate_d02  # noqa: E402

BUILD = "c9-product-1a6a967326354a35"
# Global's border marks as the shell's dumps write them (glyph, " | ", the mark's name, ": ", its words).
MARKS_HEAD = [" | committed: This view shows the committed state.",
              " | rotation: Rotation linked: one camera turns Global and Local together.",
              " | jumble: Jumble is on: this view shows the jumbled puzzle"]
EXPOSED = (" | exposed faces unavailable: Nothing is drawn in a hole: the exposed-face geometry does not exist yet "
           "(input.exposed_geometry_unavailable)")
CHART_MARKS = {
    "ring_sheet": MARKS_HEAD + [
        " | ring sheet: Global draws the ring sheet: the 20 Hopf rings as 20 rows of 30 cell charts",
        " | columns wrap: Each row is one Hopf ring of 30 cells: its last column meets its first",
        " | only row neighbours are face neighbours: A cell's left and right neighbours on the sheet share a face "
        "with it; the cells above and below need not", EXPOSED],
    "hopf_rings": MARKS_HEAD + [
        " | Hopf rings: Global draws the Hopf rings: 20 circles of 30 cells, turning with the camera", EXPOSED],
}
OPENING = [327, 110, 946, 1093]


def pick(asked: int, hits: int, misses: int, piece: int | None) -> dict:
    """ShellPick.Dump's object: the selection (or null), the hover and the click counters."""
    selection = None if piece is None else {"piece": piece, "sticker": piece * 10, "slot": None, "lattice": False,
                                            "view": gate_d02.GLOBAL_VIEW, "revision": 3323}
    return {"selection": selection, "hover": None, "asked": asked, "hits": hits, "misses": misses, "stale": 0,
            "dropped": 0}


def session(build: str = BUILD) -> dict:
    """The session cell's facts as a dump writes them (the build fact names the product build)."""
    return {"cell": {"present": True, "facts": [{"name": "revision", "value": "3323", "waiting": False},
                                                 {"name": "model", "value": "600-cell-Full", "waiting": False},
                                                 {"name": "build", "value": build, "waiting": False}]}}


def occlusion_dumps(grid=(2, 1), region=(0.0, 0.0, 1.0, 1.0), clicks=None, drawn=None, build: str = BUILD) -> list[dict]:
    """The dumps of an occlusion run as the shell writes them: one per script step (start, its waits, each preset's
    command, each click and its 250 ms wait), every one carrying the step, the frame's Global opening, the window rule,
    the pick object, Global's border marks and the session cell. `clicks` overrides the click fractions per preset;
    `drawn` the chart each preset's dumps show (default: the preset itself). Even clicks hit piece 100 + n, odd ones
    miss."""
    script = gate_d02.occlusion_script("deep-2", grid, region)
    if clicks is None:
        clicks, preset = {}, None
        for step in script["steps"]:
            if "command" in step:
                preset = step["command"].split("view.preset.global.")[1]
                clicks[preset] = []
            elif "click" in step:
                clicks[preset].append(tuple(step["click"]))
    drawn = drawn or {}
    dumps: list[dict] = []
    counters = {"asked": 0, "hits": 0, "misses": 0, "piece": None}
    chart = "hopf_rings"

    def dump(do: str) -> None:
        dumps.append({"script": "gate-occlusion", "step": len(dumps), "do": do,
                      "window": {"foreground": True, "topmost": False, "gave_back": 0, "owner_acted": True},
                      "frame": {"window": [2560, 1570], "global_opening": list(OPENING)},
                      "pick": pick(counters["asked"], counters["hits"], counters["misses"], counters["piece"]),
                      "global_marks": list(CHART_MARKS[chart]), "session": session(build)})

    dump("start")
    dump("wait 4000 ms")
    for preset in gate_d02.OCCLUSION_PRESETS:
        chart = drawn.get(preset, preset)
        dump(f"command view.preset.global.{preset}")
        dump("wait 3000 ms")
        for n, (x, y) in enumerate(clicks[preset]):
            counters["asked"] += 1
            if n % 2 == 0:
                counters["hits"] += 1
                counters["piece"] = 100 + len(dumps)
            else:
                counters["misses"] += 1
                counters["piece"] = None
            dump(f"click {x:g} {y:g}")
            dump("wait 250 ms")
    return dumps


def first_occlusion_record(grid=(2, 1)) -> dict:
    """The 27 November occlusion run's first gate.json, in its shape (the checker fault's "0 of 0 clicks")."""
    return {"format": gate_d02.FORMAT, "state": "deep-2", "region": [0.0, 0.0, 1.0, 1.0],
            "region_of": "fractions of Global's opening as the shell lays it out",
            "window": {"resolution": "2560x1600", "source": "native display size"}, "foreground": True,
            "problems": [f"0 of 0 clicks (of {grid[0] * grid[1] * 2}) landed in Global's opening"],
            "run": {"code": 0, "mismatches": []},
            "occlusion": [f"D02_OCCLUSION preset={p} grid={grid[0]}x{grid[1]} clicks=0 hits=0 distinct_pieces=0 "
                          f"pieces=177120 seen_fraction=0.0000" for p in gate_d02.OCCLUSION_PRESETS]}


def write_occlusion_run(out: Path, dumps: list[dict], grid=(2, 1)) -> None:
    out.mkdir()
    (out / d02_run.SCREEN).write_text("".join(json.dumps(d) + "\n" for d in dumps), encoding="utf-8", newline="\n")
    (out / gate_d02.RECORD).write_text(json.dumps(first_occlusion_record(grid)), encoding="utf-8", newline="\n")


class OcclusionGridTest(unittest.TestCase):
    """D02-13: the rescore compares each preset's clicks with the grid's centres in order and checks, from Global's
    border marks, that the product drew the preset's chart at every click."""

    def rescore(self, dumps: list[dict], grid=(2, 1)) -> tuple[int, dict]:
        with workspace_fixture("d02-gate-check-") as folder:
            out = folder / "occlusion"
            write_occlusion_run(out, dumps, grid)
            code = gate_d02.rescore_occlusion(out, grid, lambda text: None)
            return code, json.loads((out / gate_d02.RESCORED).read_text(encoding="utf-8"))

    def test_a_complete_grid_under_each_drawn_preset_rescores(self):
        code, record = self.rescore(occlusion_dumps())
        self.assertEqual((code, record["problems"]), (0, []))
        self.assertEqual((record["placement"]["clicks"], record["placement"]["inside"]), (4, 4))
        self.assertTrue(all("clicks=2 hits=1 distinct_pieces=1" in line for line in record["occlusion"]))

    def test_a_repeated_centre_is_invalid(self):
        # The old positive test's shape: (0.25, 0.5) twice per preset, (0.75, 0.5) never.
        repeated = {preset: [(0.25, 0.5), (0.25, 0.5)] for preset in gate_d02.OCCLUSION_PRESETS}
        code, record = self.rescore(occlusion_dumps(clicks=repeated))
        self.assertEqual(code, 3)
        self.assertTrue(any("grid" in problem for problem in record["problems"]), record["problems"])

    def test_a_click_moved_to_the_other_preset_is_invalid(self):
        moved = {"ring_sheet": [(0.25, 0.5)], "hopf_rings": [(0.75, 0.5), (0.25, 0.5), (0.75, 0.5)]}
        code, record = self.rescore(occlusion_dumps(clicks=moved))
        self.assertEqual(code, 3)
        self.assertTrue(any("ring_sheet" in problem for problem in record["problems"]), record["problems"])

    def test_a_retained_preset_after_a_switch_is_invalid(self):
        # The hopf_rings command was asked, but Global's border still names the ring sheet.
        code, record = self.rescore(occlusion_dumps(drawn={"hopf_rings": "ring_sheet"}))
        self.assertEqual(code, 3)
        self.assertTrue(any("hopf_rings" in problem and "chart" in problem for problem in record["problems"]),
                        record["problems"])

    def test_dumps_without_border_marks_cannot_say_which_preset_was_drawn(self):
        dumps = occlusion_dumps()
        for dump in dumps:
            del dump["global_marks"]
        code, record = self.rescore(dumps)
        self.assertEqual(code, 3)
        self.assertTrue(any("global_marks" in problem for problem in record["problems"]), record["problems"])

    def test_the_grid_is_the_scripts(self):
        script = gate_d02.occlusion_script("deep-2", (24, 14), (0.0, 0.0, 1.0, 1.0))
        written = [tuple(step["click"]) for step in script["steps"] if "click" in step]
        self.assertEqual(written, gate_d02.grid_centres((24, 14), (0.0, 0.0, 1.0, 1.0)) * 2)
        self.assertEqual(written[0], (0.0208, 0.0357))
        self.assertEqual(gate_d02.drawn_chart({"global_marks": CHART_MARKS["ring_sheet"]}), "ring_sheet")
        self.assertEqual(gate_d02.drawn_chart({"global_marks": CHART_MARKS["hopf_rings"]}), "hopf_rings")
        self.assertIsNone(gate_d02.drawn_chart({"global_marks": MARKS_HEAD}))


if __name__ == "__main__":
    unittest.main()
