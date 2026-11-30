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


LEGEND = "Contact classes · 1 34,913 · 2 26,109 · 3 19,199 · 4 23,675 · lattice neutral 73,224"
# The tint object of G1's dumps at deep-2 before the sweeps, and the one its last dump wrote after them (27 November).
TINT_BOUND = {"mode": "contact", "line": LEGEND, "bound": "deep-2",
              "classes": [1, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 1, 1, 2, 2, 3, 1, 1, 1, 0, 1, 1, 1, 1, 2, 1, 4, 1, 3, 3,
                          4, 4, 2, 2],
              "moved": [], "remembered": 35,
              "outline_sha256": "e56f2d8b7c0e70ca4fb8f738a1dbecb85a64fc39364c6c64c73a2cfe5d7a2ab0", "fill_sha256": "",
              "palette_sha256": "7072a581a9d3d307a650c18fe676956b7f3980a597b2304a71b677125f348851", "hover": None,
              "selection": None, "focus": "none", "revision": 3323, "modes": ["none", "none"], "dims": [False, False],
              "global_legend": LEGEND, "local_legend": LEGEND}
TINT_LOST = {**TINT_BOUND, "line": "", "bound": "", "classes": [], "revision": 3393,
             "outline_sha256": "b1a2a2db4539cbb75565b56629f6b3e9ebd471f7173a9de3220f25b5c26c1c01",
             "global_legend": "", "local_legend": ""}
IDENTITY = [1, 0, 0, 0, 1, 0, 0, 0, 1]
# The deutan matrix as the shell writes the floats it sent (ShellStyle.SentMatrix, single precision).
DEUTAN_SENT = [0.367322, 0.860646, -0.227968, 0.280085, 0.672501, 0.047413, -0.01182, 0.04294, 0.968881]


def tuning(simulating: str = "", core: bool = False, matrix=None) -> dict:
    """The tuning object of a dump (ShellJumble's dump), with the B31 fields of G8's dumps."""
    return {"right_dock": "tuning", "shown": True, "preset": "paper", "simulating": simulating, "filter": True,
            "simulation_line": "Holding deutan: the pieces and the chrome." if core else
            ("Holding deutan: the chrome only; the pieces wait for the core stage's look-cost row (G8)." if simulating
             else ""),
            "core_simulation": core, "core_matrix": list(matrix or IDENTITY), "window_simulated": "#f9f7f0"}


def step_text(step: dict) -> str:
    """The `do` a dump writes for a script step (the player's own words)."""
    if "wait_ms" in step:
        return f"wait {step['wait_ms']} ms"
    if "chord" in step:
        return f"chord {step['chord']}"
    if "text" in step:
        return f"text {step['text']}"
    if "command" in step:
        return f"command {step['command']}" + (f" {step['argument']}" if "argument" in step else "")
    raise ValueError(step)


def row_dumps(row: str, tint_after: dict | None = None, tuning_after: dict | None = None,
              build: str = BUILD) -> list[dict]:
    """A gate row's dumps as the shell writes them: one at the start and one after each step that is not quiet (the
    setup steps and the repeat block's last step, after the sweeps), from the row's script expanded for 70 s.
    `tint_after` is the tint object of the last dump (default: kept as bound); `tuning_after` the tuning object of
    every dump after a held simulation."""
    script = json.loads((d02_run.SCRIPTS / f"gate-{row.lower()}.json").read_text(encoding="utf-8"))
    steps = [step for step in d02_run.expand_repeat(script, 70)["steps"] if not step.get("quiet")]
    dumps, held = [], False
    for index, do in enumerate(["start"] + [step_text(step) for step in steps]):
        if do.startswith("command tuning.simulate.hold"):
            held = True
        last = index == len(steps)
        dumps.append({"script": f"gate-{row.lower()}", "step": index, "do": do,
                      "window": {"foreground": True, "topmost": False, "gave_back": 0, "owner_acted": index > 0},
                      "frame": {"window": [2560, 1570], "global_opening": list(OPENING)},
                      "tint": dict(tint_after if last and tint_after is not None else TINT_BOUND),
                      "tuning": dict(tuning_after if held and tuning_after is not None else tuning()),
                      "session": session(build),
                      "bound": {"digest": "5800244bef1ee96736caa6f1484c9e75314d0863361ffbcb0bfb28e59c0c7ec8" if last
                                else "bbef1c8ec0de78dead1473322a8c1236e48f9ccfe0017ce724461bb7f37ae299",
                                "revision": 3393 if last else 3323}})
    return dumps


class TintTest(unittest.TestCase):
    """D02-18, validity side: a row that draws the contact tint (G1, G9 and G8 on G9's views) shows it, with its bound
    sample and its legend, at every dump from the tint's selection through the last one, after the sweeps."""

    def test_the_rows_that_name_the_tint(self):
        self.assertEqual({row for row, spec in gate_d02.ROWS.items() if spec.get("tint")}, {"G1", "G9", "G8"})

    def test_a_tint_lost_after_the_sweeps_is_invalid(self):
        for row in ("G1", "G9", "G8"):
            with self.subTest(row=row):
                self.assertEqual(gate_d02.tint_problems(row_dumps(row), row), [])
                problems = gate_d02.tint_problems(row_dumps(row, tint_after=TINT_LOST), row)
                self.assertEqual(len(problems), 1)
                self.assertIn("revision 3393", problems[0])

    def test_the_bound_sample_and_the_legends_must_be_present(self):
        for name, tint in (("no bound sample", {**TINT_BOUND, "bound": ""}),
                           ("no Global legend", {**TINT_BOUND, "global_legend": ""}),
                           ("another mode", {**TINT_BOUND, "mode": "none"})):
            with self.subTest(tint=name):
                self.assertTrue(gate_d02.tint_problems(row_dumps("G1", tint_after=tint), "G1"))
        no_local = {**TINT_BOUND, "local_legend": ""}
        self.assertTrue(gate_d02.tint_problems(row_dumps("G9", tint_after=no_local), "G9"))
        self.assertEqual(gate_d02.tint_problems(row_dumps("G1", tint_after=no_local), "G1"), [],
                         "G1 hides Local: only Global's legend is asked")

    def test_a_row_without_the_tint_is_not_asked(self):
        self.assertEqual(gate_d02.tint_problems(row_dumps("G2", tint_after=TINT_LOST), "G2"), [])
        self.assertTrue(gate_d02.tint_problems([], "G1"))


class SimulationTest(unittest.TestCase):
    """D02-17: G8 launches with M600_D02_CORE_SIMULATION=1 and its dumps after the hold show the deutan matrix sent to
    the core (not the identity)."""

    def test_the_deutan_matrix_is_colour_metric_s(self):
        source = (ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model" / "Gallery.cs").read_text(encoding="utf-8")
        line = next(text for text in source.splitlines() if '["deutan"] = new[]' in text)
        values = [float(v) for v in line.split("{")[1].split("}")[0].split(",")]
        self.assertEqual(list(gate_d02.SIMULATIONS["deutan"]), values)
        self.assertEqual(gate_d02.ROWS["G8"]["env"], {"M600_D02_CORE_SIMULATION": "1"})

    def test_g8_needs_the_matrix_in_the_core(self):
        sent = tuning("deutan", True, DEUTAN_SENT)
        self.assertEqual(gate_d02.simulation_problems(row_dumps("G8", tuning_after=sent), "G8"), [])
        for name, after in (("the 27 November dumps: switch off, identity", tuning("deutan", False, IDENTITY)),
                            ("switch on, identity", tuning("deutan", True, IDENTITY)),
                            ("another matrix", tuning("deutan", True, [v * 0.5 for v in DEUTAN_SENT])),
                            ("released", tuning("", True, DEUTAN_SENT))):
            with self.subTest(after=name):
                self.assertEqual(len(gate_d02.simulation_problems(row_dumps("G8", tuning_after=after), "G8")), 1)
        self.assertEqual(gate_d02.simulation_problems(row_dumps("G9"), "G9"), [])

    def test_g8_launches_with_the_core_switch(self):
        seen = {}

        def fake_main(arguments, popen, out_stream):
            popen(["shell"], "cwd", {"M600_D02_FOREGROUND": "1"})
            return 0

        from unittest.mock import patch
        with patch.object(gate_d02.launch, "main", fake_main):
            launcher = gate_d02.gated_launcher(lambda process: None, {"M600_D02_CORE_SIMULATION": "1"})
            launcher([], lambda args, cwd, env, **options: seen.update(env) or object(), print)
        self.assertEqual((seen.get("M600_D02_GATE"), seen.get("M600_D02_CORE_SIMULATION")), ("1", "1"))
        with workspace_fixture("d02-gate-check-") as folder:
            with patch.object(gate_d02, "launch_run", side_effect=RuntimeError("stop at launch")) as launch:
                with self.assertRaisesRegex(RuntimeError, "stop at launch"):
                    gate_d02.run_row("G8", folder / "g8", 10, 10, None, None, "2560x1600")
            self.assertEqual(launch.call_args.kwargs.get("env"), {"M600_D02_CORE_SIMULATION": "1"})
            with patch.object(gate_d02, "launch_run", side_effect=RuntimeError("stop at launch")) as launch:
                with self.assertRaisesRegex(RuntimeError, "stop at launch"):
                    gate_d02.run_row("G9", folder / "g9", 10, 10, None, None, "2560x1600")
            self.assertIsNone(launch.call_args.kwargs.get("env"))


if __name__ == "__main__":
    unittest.main()
