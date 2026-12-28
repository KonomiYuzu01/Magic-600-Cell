"""ADR-D03's gate rows on ADR-D02's gate method (renderer/shell/gate_d02.py's D11, D24 and D13, their scripts in
renderer/shell/d02_scripts/, and their PresentMon route rows in tools/perf/d02/presentmon_gate.py): the framework's
GS row 11 (the full chrome, two views and the preview view), section 12.6 row 24 (the full chrome, the preview view
and four panes) and row 13's gate half (the pan drawn on a zoomed view). On dumps, launch records and event rows in
the shapes the product writes (tests/test_gate_d02_checks.py's). Headless; nothing launches."""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

import json
import unittest
from pathlib import Path

from test_d02_drawing import workspace_fixture
from test_gate_d02_checks import BUILD, OPENING, SHOWN, first_row_record, run_row, session, write_events, write_launch
from test_gate_row import events, in_window_vram

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools" / "perf" / "d02"))
sys.path.insert(0, str(ROOT / "renderer" / "shell"))
import d02_run  # noqa: E402
import gate_d02  # noqa: E402
import presentmon_gate  # noqa: E402

D03_ROWS = {"D11": ("GS 11", 3, "After"), "D24": ("12.6 row 24", 4, "Both"), "D13": ("12.6 row 13", 2, None)}
# What a gate row's views may not do: hide pieces, filter them or hide Local (full detail, R5 section 4).
NOT_FULL_DETAIL = ("filter.", "hide", "view.local")


def script(row: str) -> dict:
    return json.loads((d02_run.SCRIPTS / f"gate-{row.lower()}.json").read_text(encoding="utf-8"))


def step_text(step: dict) -> str:
    """The `do` a dump writes for a script step (the player's own words, ShellJumble's _doing)."""
    if "wait_ms" in step:
        return f"wait {step['wait_ms']} ms"
    for key in ("chord", "text", "hold", "release", "wheel"):
        if key in step:
            return f"{key} {step[key]}"
    if "command" in step:
        return f"command {step['command']}" + (f" {step['argument']}" if "argument" in step else "")
    if "drag" in step:
        return f"drag {step['drag'][0]} {step['drag'][1]}" + (" ctrl" if step.get("ctrl") else "")
    raise ValueError(step)


def d03_dumps(row: str, side: str | None = "default", status: str = "ready", pane: bool = True, turns: int | None = None,
              pans: int | None = None, zoom: float = 16.0, build: str = BUILD) -> list[dict]:
    """A D03 gate row's dumps as the shell writes them: one at the start and one after each step that is not quiet
    (the setup steps and the repeat block's last step), from the row's script expanded for 70 s. The last dump (after
    the motion) carries `side`, `status`, `pane`, the camera turns and pan steps the motion added (`turns`, `pans`;
    by default what the row's motion does) and Global's zoom. A preview row's dumps show the preview from the digit
    that stages it on."""
    spec = gate_d02.ROWS[row]
    steps = [step for step in d02_run.expand_repeat(script(row), 70)["steps"] if not step.get("quiet")]
    turns = (70 * 4 if spec.get("turns") else 0) if turns is None else turns
    pans = (70 * 4 if spec.get("pan") else 0) if pans is None else pans
    side = spec.get("preview") if side == "default" else side
    dumps, staged = [], False
    for index, do in enumerate(["start"] + [step_text(step) for step in steps]):
        last = index == len(steps)
        staged = staged or do == "text 2"
        wheeled = any(text == "wheel 40" for text in [step_text(step) for step in steps[:index]])
        dump = {"script": f"gate-{row.lower()}", "step": index, "do": do,
                "window": {"foreground": True, "topmost": False, "gave_back": 0, "owner_acted": index > 0},
                "frame": {"window": [2560, 1570], "global_opening": list(OPENING)},
                "camera_turns": 12 + (turns if last else 0),
                "zoom": {"factor": zoom if wheeled else 1.0, "sent": 0.8 * (zoom if wheeled else 1.0),
                         "notches": 40 if wheeled else 0},
                "d03": {"c_views": {"pan_steps": 3 + (pans if last else 0)}},
                "session": session(build),
                "bound": {"digest": SHOWN if last else "bbef1c8ec0de78dead1473322a8c1236e48f9ccfe0017ce724461bb7f37ae299",
                          "revision": 3393 if last else 3323}}
        if spec.get("preview") is not None:
            dump["preview"] = {"pane": False, "overlay": False, "side": "Both", "scrub": 0, "word_commit": False}
            if staged:
                dump["preview"].update(pane=True, side=spec["preview"] if do != "text 2" else "Both", scrub=3,
                                       id=7, status="ready", protection="", conflicts=0)
            if last:
                dump["preview"].update(pane=pane, side=side, status=status)
        dumps.append(dump)
    return dumps


def write_d03_run(out: Path, row: str, dumps: list[dict] | None = None, panes: int | None = None) -> None:
    """A D03 row's run folder as the gate leaves it (tests/test_gate_d02_checks.py's write_row_run, with the row's
    pane count or `panes` in every frame and the row's dumps)."""
    out.mkdir()
    write_launch(out, {**d02_run.expand_repeat(script(row), 25), "resolution": "2560x1600"})
    stream = events([1000 / 60] * 60 * 30, panes=panes or gate_d02.ROWS[row]["panes"], evals=36576000)
    write_events(out, [run_row()] + stream[1:])
    (out / gate_d02.VRAM).write_text("".join(json.dumps(s) + "\n" for s in in_window_vram(stream)), encoding="utf-8",
                                     newline="\n")
    (out / d02_run.SCREEN).write_text("".join(json.dumps(d) + "\n" for d in (dumps or d03_dumps(row))),
                                      encoding="utf-8", newline="\n")
    (out / gate_d02.RECORD).write_text(json.dumps(first_row_record(row), indent=2) + "\n", encoding="utf-8",
                                       newline="\n")


class RowsTest(unittest.TestCase):
    def test_the_rows_are_gate_rows_with_registered_scripts(self):
        states = set(d02_run.data()["states"])
        for row, (framework, panes, side) in D03_ROWS.items():
            with self.subTest(row=row):
                spec = gate_d02.ROWS[row]
                self.assertIn(row, gate_d02.ORDER)
                self.assertEqual((spec["d03"], spec["panes"], spec.get("preview"), spec["sweeps"], spec["state"]),
                                 (framework, panes, side, False, "wj-ia-300"))
                written = script(row)
                self.assertEqual((written["name"], written["state"]), (f"gate-{row.lower()}", spec["state"]))
                self.assertIn(spec["state"], states)
                self.assertIs(d02_run.EXPECT[written["name"]], d02_run.expect_gate)
                self.assertIn(written["name"], d02_run.ON_FIXTURE)
                self.assertNotIn(written["name"], d02_run.IN_SAMPLE_MODE, "the core's preview panes are live mode's")
                steps = d02_run.expand_repeat(written, 70)["steps"]
                self.assertGreaterEqual(sum(s.get("wait_ms", 0) for s in steps if s.get("quiet")), 69_000)
                self.assertNotIn("quiet", steps[-1], f"{row}: no step may follow the repeat block")
                said = [step_text(step) for step in written["steps"][:-1]]
                self.assertFalse([text for text in said if any(word in text for word in NOT_FULL_DETAIL)],
                                 "the views stay at full detail")
                self.assertNotIn("command grip.select", said, "no row sweeps: a twist would make the preview stale")
        self.assertEqual(gate_d02.ORDER[-3:], ["D11", "D24", "D13"])
        self.assertEqual({row for row, spec in gate_d02.ROWS.items() if spec.get("d03")}, set(D03_ROWS))

    def test_the_preview_rows_stage_a_repair_and_set_its_side_before_the_turning(self):
        for row, command in (("D11", "command preview.side.after"), ("D24", "command preview.side.both")):
            with self.subTest(row=row):
                steps = script(row)["steps"]
                said = [step_text(step) for step in steps[:-1]]
                named = said.index("text > jumble.cap.name C151")
                focus = said.index("command jumble.repair.focus")
                digit = said.index("text 2")
                self.assertTrue(named < focus < digit < said.index(command), said)
                body = steps[-1]["repeat"]["steps"]
                self.assertEqual(sum(s.get("wait_ms", 0) for s in body), 1000)
                drags = [s for s in body if "drag" in s]
                self.assertEqual(drags, [{"drag": [30, 0]}] * 4, "left drags in Global turn its camera, no pan")
                self.assertTrue(gate_d02.ROWS[row]["turns"])

    def test_the_pan_row_zooms_to_the_limit_and_pans_round_a_square(self):
        steps = script("D13")["steps"]
        said = [step_text(step) for step in steps[:-1]]
        self.assertLess(said.index("wheel 40"), said.index("hold Ctrl"))
        self.assertNotIn("release Ctrl", said, "Ctrl stays down through the block, as G10 holds its key")
        self.assertGreaterEqual(d02_run.ZOOM_STEP ** 40, d02_run.ZOOM_MAX, "forty notches reach the 16-times limit")
        self.assertEqual(gate_d02.ROWS["D13"]["zoom"], d02_run.ZOOM_MAX)
        body = steps[-1]["repeat"]["steps"]
        self.assertEqual(sum(s.get("wait_ms", 0) for s in body), 1000)
        drags = [s for s in body if "drag" in s]
        self.assertEqual(len(drags), 4)
        self.assertTrue(all(s.get("ctrl") is True and "button" not in s and "in" not in s for s in drags),
                        "Ctrl+left drags in Global: the pan (ADR-D03.13)")
        self.assertEqual([sum(s["drag"][i] for s in drags) for i in (0, 1)], [0, 0], "the picture comes back each second")
        self.assertFalse(gate_d02.ROWS["D13"].get("turns"))

    def test_the_presentmon_route_runs_the_same_rows(self):
        for row in D03_ROWS:
            with self.subTest(row=row):
                ours, theirs = gate_d02.ROWS[row], presentmon_gate.ROWS[row]
                self.assertEqual({key: theirs.get(key) for key in ("state", "panes", "sweeps", "d03", "preview", "pan",
                                                                   "zoom")},
                                 {key: ours.get(key) for key in ("state", "panes", "sweeps", "d03", "preview", "pan",
                                                                 "zoom")})
                self.assertEqual((theirs["script"], theirs["turns"], theirs["r5"], theirs["d02"]),
                                 (f"gate-{row.lower()}", bool(ours.get("turns")), (), False))
                steps = d02_run.expand_repeat(script(row), presentmon_gate.TRACE_S)["steps"]
                self.assertGreaterEqual(sum(s.get("wait_ms", 0) for s in steps if s.get("quiet")), 191_000)


class WorkloadTest(unittest.TestCase):
    """gate_d02.d03_problems: the run's dumps must show the row's workload, or the run is invalid, never a pass."""

    def test_the_rows_workload_is_valid(self):
        for row in D03_ROWS:
            with self.subTest(row=row):
                self.assertEqual(gate_d02.d03_problems(d03_dumps(row), row), [])

    def test_a_preview_not_ready_on_its_side_is_invalid(self):
        for row in ("D11", "D24"):
            other = "Both" if row == "D11" else "After"
            for name, dumps in (("the other side", d03_dumps(row, side=other)),
                                ("stale", d03_dumps(row, status="stale")),
                                ("its pane closed", d03_dumps(row, pane=False)),
                                ("never staged", [{**dump, "preview": {"pane": False, "side": "Both", "scrub": 0}}
                                                  for dump in d03_dumps(row)])):
                with self.subTest(row=row, case=name):
                    problems = gate_d02.d03_problems(dumps, row)
                    self.assertEqual(len(problems), 1, problems)
                    self.assertIn("preview", problems[0])

    def test_a_turning_row_whose_camera_did_not_turn_is_invalid(self):
        for row in ("D11", "D24"):
            with self.subTest(row=row):
                problems = gate_d02.d03_problems(d03_dumps(row, turns=0), row)
                self.assertEqual(len(problems), 1, problems)
                self.assertIn("did not turn", problems[0])

    def test_the_pan_must_move_without_turning_on_the_zoomed_view(self):
        for name, dumps, words in (("no pan", d03_dumps("D13", pans=0), "no step"),
                                   ("a turn", d03_dumps("D13", turns=8), "turned the camera"),
                                   ("not zoomed", d03_dumps("D13", zoom=4.0), "zoom"),
                                   ("no zoom read", [{**dump, "zoom": None} for dump in d03_dumps("D13")], "zoom")):
            with self.subTest(case=name):
                problems = gate_d02.d03_problems(dumps, "D13")
                self.assertEqual(len(problems), 1, problems)
                self.assertIn(words, problems[0])

    def test_adr_d02_rows_are_not_asked(self):
        self.assertEqual(gate_d02.d03_problems([], "G11"), [])
        self.assertEqual(gate_d02.d03_problems([{}], "G2"), [])
        self.assertTrue(gate_d02.d03_problems([], "D24"), "a D03 row without dumps is never valid")

    def test_the_window_checks_and_the_rescore_apply_it(self):
        with workspace_fixture("d03-gate-rows-") as folder:
            out = folder / "d24"
            write_d03_run(out, "D24")
            said: list[str] = []
            self.assertEqual(gate_d02.rescore_row(out, "D24", said.append), 0, said)
            self.assertTrue(said[0].startswith("D02_GATE row=D24 panes=4 "), said)
            for name, (dumps, panes) in {"the After side only": (d03_dumps("D24", side="After"), None),
                                         "three panes drawn": (None, 3)}.items():
                with self.subTest(case=name):
                    out = folder / name.replace(" ", "-")
                    write_d03_run(out, "D24", dumps, panes)
                    said = []
                    self.assertEqual(gate_d02.rescore_row(out, "D24", said.append), 3, said)
                    again = json.loads((out / gate_d02.RESCORED).read_text(encoding="utf-8"))
                    self.assertFalse(again["valid"])
                    self.assertTrue(again["problems"])

    def test_the_presentmon_route_applies_it(self):
        for row in D03_ROWS:
            with self.subTest(row=row):
                spec = presentmon_gate.ROWS[row]
                self.assertEqual(presentmon_gate.d03_checks(spec, d03_dumps(row)), ([], []))
                problems, reasons = presentmon_gate.d03_checks(spec, d03_dumps(row, zoom=2.0, side="Before"))
                self.assertEqual(len(problems), 1, problems)
                self.assertEqual(reasons, ["d03-workload-not-the-rows"])
        self.assertEqual(presentmon_gate.d03_checks(presentmon_gate.ROWS["G4"], []), (None, []))


if __name__ == "__main__":
    unittest.main()
