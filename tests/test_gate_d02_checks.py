"""ADR-D02 Astra round 1, group C1: the gate checkers' fixes (renderer/shell/gate_d02.py and d02_run.py's window
checks), on dumps, launch records and event rows in the shapes the product writes (the 27 November 2026 sitting's
records under work/gate-d02/ were the model: the dump keys, the mark strings, the tint and tuning objects).
Headless; nothing launches."""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

import hashlib
import json
import re
import shutil
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from test_d02_drawing import workspace_fixture
from test_gate_row import events, in_window_vram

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
EXPOSED = (" | exposed faces unavailable: A hole stays empty: its inner faces are not known. Turn the view to see past it "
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
            "dropped": 0, "asked_ticket": asked, "completed_ticket": hits + misses}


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


RUN_ID = "20261127T213337Z"
SHOWN = "5800244bef1ee96736caa6f1484c9e75314d0863361ffbcb0bfb28e59c0c7ec8"


def run_row(run_id: str = RUN_ID, build: str = BUILD, shown: str = SHOWN, revision: int = 3393) -> dict:
    """The event log's run row as the shell writes it at its close (no process id, window or swap chain here)."""
    return {"t": "run", "format": "magic600-c9-shell-events-v1", "run_id": run_id, "build_identity": build,
            "qpc_frequency": 10_000_000, "synthetic": False, "foreground_throughout": True, "correctness": "pass",
            "correctness_control": "journal-reopen-and-kernel-replay",
            "correctness_detail": {"committed": 3391, "control": "journal-reopen-and-kernel-replay",
                                   "expected_shown": shown, "live": shown, "other_changes": 0, "pass": True,
                                   "refused": 0, "reopen_error": None, "reopened": shown, "replay_error": None,
                                   "replayed": shown, "shown": shown, "shown_revision": revision},
            "puzzle": "jumble-on"}


def write_launch(out: Path, script: dict, run_id: str = RUN_ID, build: str = BUILD) -> None:
    """The expanded script the run played (beside its records, as gate_d02.launch_run leaves it) and launch.py's
    launch.json naming it with its SHA-256."""
    name = f"{out.name}.{script['name']}.json"
    data = (json.dumps(script, indent=1) + "\n").encode("utf-8")
    (out / name).write_bytes(data)
    record = {"format": "magic600-c9-launch-v1", "run_id": run_id, "build_identity": build, "echo": False,
              "puzzle": "jumble-on", "lx4": False, "editor": False, "sample": False,
              "d02": {"state": script["state"], "fixture": {"sha256": "fc45d20d38b3d512e061ca8fc9176c44060077d480fa631512ffe63474c655c2"},
                      "script": {"name": name, "sha256": hashlib.sha256(data).hexdigest()}, "data_reload": False},
              "cold_start": False,
              "command": ["Godot_v4.7.2-stable_mono_win64.exe", "--path", "<build>/shell/project", "--rendering-driver",
                          "d3d12", "--windowed", "--log-file", "<out>/godot.log", "--resolution", "2560x1600"],
              "started_utc": "2026-11-27T21:33:37Z", "seconds": 1003.5, "exit_code": 0}
    (out / "launch.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8", newline="\n")


def write_events(out: Path, rows: list[dict]) -> None:
    (out / "events.jsonl").write_text("".join(json.dumps(r) + "\n" for r in rows), encoding="utf-8", newline="\n")


def write_occlusion_run(out: Path, dumps: list[dict], grid=(2, 1), run_id: str = RUN_ID, build: str = BUILD) -> None:
    out.mkdir()
    (out / d02_run.SCREEN).write_text("".join(json.dumps(d) + "\n" for d in dumps), encoding="utf-8", newline="\n")
    (out / gate_d02.RECORD).write_text(json.dumps(first_occlusion_record(grid)), encoding="utf-8", newline="\n")
    write_launch(out, gate_d02.occlusion_script("deep-2", grid, (0.0, 0.0, 1.0, 1.0), "2560x1600"), run_id, build)
    write_events(out, [run_row(run_id, build)])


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


SHELL_TINT = ROOT / "renderer" / "shell" / "project" / "D02" / "ShellTint.cs"
# The heads G1's sweeps adopt at deep-2's cap 2, in press order (K has order 3 there: k1, k2, then deep-2 again), with
# their digests (make_d02_samples.py's SWEEP_DIGEST and DEEP_DIGEST).
SWEEP_HEADS = [("deep-2-k1", "5800244bef1ee96736caa6f1484c9e75314d0863361ffbcb0bfb28e59c0c7ec8"),
               ("deep-2-k2", "0f036ea7b5a8b121f6d5bdb8cf8527430a432639b4a6435bc2fa1de530630f45"),
               ("deep-2", "bbef1c8ec0de78dead1473322a8c1236e48f9ccfe0017ce724461bb7f37ae299")]
FIRST_REVISION = 3323


def tint_row(revision: int, qpc: int, state: str, digest: str, **change) -> dict:
    """An adoption's tint event row as ShellTint.Adopted writes it: drawn on its bound sample, with both legends."""
    row = {"t": "tint", "qpc": qpc, "revision": revision, "mode": "contact", "bound": state, "head": digest,
           "style": digest, "applied_revision": revision, "drawn": True, "tinted": 103896,
           "global_legend": True, "local_legend": True}
    row.update(change)
    return row


def sweep_log(panes: int = 1, seconds: int = 30, change: dict | None = None, drop: set | None = None) -> list[dict]:
    """A sweeping row's event log in the shapes the shell writes: the run row, then 60 frames a second, each a frame row
    with its engine revision and its presented row; a committed K press every second, drawn by the next frame (its key
    row follows that frame's), whose adoption the shell's bind follows with a tint row. `change` alters the tint rows of
    the given revisions; `drop` leaves out the tint rows of those revisions."""
    stream = events([1000 / 60] * 60 * seconds, panes=panes)
    rows, revision, seq = [stream[0]], FIRST_REVISION, 0
    for row in stream[1:]:
        if row["t"] != "frame":
            rows.append(row)
            continue
        index = row["frame_id"]
        pressed = index > 0 and index % 60 == 0
        if pressed:
            revision += 1
        rows.append({**row, "engine_revision": revision, "publication_revision": revision})
        if pressed:
            rows.append({"t": "key", "seq": seq, "qpc": row["qpc"] - 20_000, "handled_qpc": row["qpc"] - 10_000,
                         "frame_id": index})
            seq += 1
            if revision not in (drop or set()):
                state, digest = SWEEP_HEADS[(revision - FIRST_REVISION - 1) % 3]
                rows.append(tint_row(revision, row["qpc"] + 2_000, state, digest, **(change or {}).get(revision, {})))
    return rows


# A head in the window (the last 20 of 30 seconds) and one in the warm-up before it.
IN_WINDOW, WARM_UP = FIRST_REVISION + 25, FIRST_REVISION + 3
UNBOUND = {"bound": "", "style": "", "drawn": False, "tinted": 0, "global_legend": False, "local_legend": False}


class AdoptionTest(unittest.TestCase):
    """R5 row 4 (D02-18), validity side: a row that draws the contact tint has the shell's tint row at every head its
    sweeps adopt in the window, each showing the tint drawn on that head's bound sample with its legend; a head with no
    row is invalid, never a pass."""

    def problems(self, row: str, rows: list[dict]) -> list[str]:
        with workspace_fixture("d02-adoption-") as folder:
            path = folder / "events.jsonl"
            path.write_text("".join(json.dumps(r) + "\n" for r in rows), encoding="utf-8", newline="\n")
            panes = gate_d02.ROWS[row]["panes"]
            result = {"panes": panes, "pane_counts": {str(panes): 1}, "complete": True, "window_s": 20.0}
            return gate_d02.window_checks(row, path, result)

    def test_the_shell_writes_the_fields_the_check_reads(self):
        text = SHELL_TINT.read_text(encoding="utf-8")
        adopted = text[text.index("public static void Adopted("):text.index("public static int Tinted(")]
        written = re.findall(r'json\.Write\w+\("(\w+)"', adopted)
        self.assertEqual(written, list(tint_row(1, 1, "s", "d").keys()))
        self.assertIn('json.WriteString("t", "tint");', adopted)
        shell = (ROOT / "renderer" / "shell" / "project" / "Shell.cs").read_text(encoding="utf-8")
        bind = shell[shell.index("if (D02.ShellJumble.On && _session && _adoptedRevision != _boundRevision)"):
                     shell.index("Note(Mark.Bind);")]
        self.assertIn("_tintAdoptedAt = EventLog.Now();", bind)
        self.assertNotIn("ShellTint.Adopted(", bind)
        self.assertLess(shell.index("D02.ShellStyle.Apply("), shell.index("D02.ShellTint.Adopted("))
        self.assertIn("ShellStyle.AppliedTint", adopted)

    def test_refused_style_invalidates_each_tinted_row(self):
        # Contact bytes and legends are ready, but this head's native outline was refused.
        for row in ("G1", "G9", "G8"):
            for applied in (-1, IN_WINDOW - 1, None):
                with self.subTest(row=row, applied=applied):
                    rows = sweep_log(panes=gate_d02.ROWS[row]["panes"])
                    head = next(r for r in rows if r["t"] == "tint" and r["revision"] == IN_WINDOW)
                    if applied is None:
                        del head["applied_revision"]  # old event, no evidence of a send
                    else:
                        head["applied_revision"] = applied
                    problems = self.problems(row, rows)
                    self.assertTrue(any(f"revision {IN_WINDOW}" in p and "style applied" in p for p in problems),
                                    problems)

    def test_a_tint_drawn_at_every_adopted_head_is_valid(self):
        for row in ("G1", "G9", "G8"):
            with self.subTest(row=row):
                self.assertEqual(self.problems(row, sweep_log(panes=gate_d02.ROWS[row]["panes"])), [])

    def test_a_head_the_samples_do_not_hold_is_invalid(self):
        for row in ("G1", "G9", "G8"):
            with self.subTest(row=row):
                problems = self.problems(row, sweep_log(panes=gate_d02.ROWS[row]["panes"], change={IN_WINDOW: UNBOUND}))
                self.assertEqual(len(problems), 1, problems)
                self.assertIn(f"revision {IN_WINDOW}", problems[0])
                for missing in ("bound sample", "style of this head", "per-piece tint drawn", "tinted pieces",
                                "Global legend"):
                    self.assertIn(missing, problems[0])

    def test_each_field_is_asked(self):
        for name, change in (("another mode", {"mode": "none"}), ("no bound sample", {"bound": ""}),
                             ("another head's style", {"style": SWEEP_HEADS[2][1]}), ("not drawn", {"drawn": False}),
                             ("no tinted piece", {"tinted": 0}), ("a count that is not one", {"tinted": True}),
                             ("no Global legend", {"global_legend": False})):
            with self.subTest(field=name):
                self.assertTrue(self.problems("G1", sweep_log(change={IN_WINDOW: change})))
        no_local = {IN_WINDOW: {"local_legend": False}}
        self.assertEqual(self.problems("G1", sweep_log(change=no_local)), [], "G1 hides Local: only Global's legend")
        self.assertTrue(self.problems("G9", sweep_log(panes=2, change=no_local)))

    def test_a_missing_row_is_invalid(self):
        problems = self.problems("G1", sweep_log(drop={IN_WINDOW}))
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("no tint row for the head of 1 committed twist", problems[0])
        rows = [r for r in sweep_log() if r.get("t") != "tint"]
        problems = self.problems("G1", rows)
        self.assertTrue(any("no tint row in the window" in p for p in problems), problems)
        self.assertTrue(any("committed twist" in p for p in problems), problems)

    def test_only_the_window_is_asked(self):
        self.assertEqual(self.problems("G1", sweep_log(change={WARM_UP: UNBOUND})), [])
        self.assertEqual(self.problems("G1", sweep_log(drop={WARM_UP})), [])

    def test_a_row_without_the_tint_is_not_asked(self):
        rows = [r for r in sweep_log(panes=2) if r.get("t") != "tint"]
        self.assertEqual(gate_d02.adoption_problems(rows, "G4", 0, 10 ** 12), [])
        self.assertEqual(self.problems("G4", rows), [])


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
            # launch.main's own call shape: cwd and env as keywords, and the d02 runs' startupinfo. The rehearsal of
            # 9 December 2026 found that a positional call here had hidden a launcher that refused it.
            popen(["shell"], cwd="cwd", env={"M600_D02_FOREGROUND": "1"}, startupinfo=None)
            return 0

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


def first_row_record(row: str = "G2") -> dict:
    """A row's first gate.json in the 27 November shape: no run id and no build identity."""
    return {"format": gate_d02.FORMAT, "row": row, "state": gate_d02.ROWS[row]["state"], "script": f"gate-{row.lower()}",
            "seconds": 20.0, "warmup": 5.0, "window": {"resolution": "2560x1600", "source": "native display size"},
            "foreground": True, "grip_cap": None, "views": gate_d02.ROWS[row]["views"],
            "run": {"code": 0, "mismatches": []}, "vram_samples": 1, "vram_error": None,
            "evidence": "actual Windows/DirectX on this machine; gate evidence only from the owner's sitting"}


def write_row_run(out: Path, row: str = "G2", run_id: str = RUN_ID, build: str = BUILD, first: bool = True) -> None:
    """A non-sweeping row's run folder as the gate leaves it: the expanded script and launch.json, the event log
    (the run row, then a steady two-pane stream), the VRAM samples, the screen dumps and, with `first`, gate.json."""
    out.mkdir()
    script = json.loads((d02_run.SCRIPTS / f"gate-{row.lower()}.json").read_text(encoding="utf-8"))
    write_launch(out, {**d02_run.expand_repeat(script, 25), "resolution": "2560x1600"}, run_id, build)
    stream = events([1000 / 60] * 60 * 30, panes=gate_d02.ROWS[row]["panes"], evals=36576000)
    write_events(out, [run_row(run_id, build)] + stream[1:])
    (out / gate_d02.VRAM).write_text("".join(json.dumps(s) + "\n" for s in in_window_vram(stream)), encoding="utf-8",
                                     newline="\n")
    (out / d02_run.SCREEN).write_text("".join(json.dumps(d) + "\n" for d in row_dumps(row, build=build)),
                                      encoding="utf-8", newline="\n")
    if first:
        (out / gate_d02.RECORD).write_text(json.dumps(first_row_record(row), indent=2) + "\n", encoding="utf-8",
                                           newline="\n")


class IdentityTest(unittest.TestCase):
    """D02-23: every gate record carries the run id and the build identity of its launch record (launch.json), and a
    rescore checks the event log, the screen dumps, the played script and the first record against it."""

    def test_a_row_rescore_carries_and_checks_the_identity(self):
        with workspace_fixture("d02-gate-check-") as folder:
            out = folder / "g2"
            write_row_run(out)
            kept = (out / gate_d02.RECORD).read_text(encoding="utf-8")
            said: list[str] = []
            self.assertEqual(gate_d02.rescore_row(out, "G2", said.append), 0, said)
            again = json.loads((out / gate_d02.RESCORED).read_text(encoding="utf-8"))
            self.assertEqual((again["run_id"], again["build_identity"], again["problems"], again["valid"]),
                             (RUN_ID, BUILD, [], True))
            self.assertEqual(again["rescored"]["from"], gate_d02.RECORD)
            self.assertEqual((out / gate_d02.RECORD).read_text(encoding="utf-8"), kept)
            # A second rescore keeps the first one.
            self.assertEqual(gate_d02.rescore_row(out, "G2", said.append), 0)
            self.assertEqual(json.loads((out / "gate-rescored-2.json").read_text(encoding="utf-8"))["rescored"]["record"],
                             "gate-rescored-2.json")
            self.assertEqual(gate_d02.rescore_row(out, "G5", said.append), 2, "the folder is G2's run")

    def test_evidence_from_another_run_is_refused(self):
        def swap_events(out, other):
            shutil.copyfile(other / "events.jsonl", out / "events.jsonl")

        def swap_screen(out, other):
            shutil.copyfile(other / d02_run.SCREEN, out / d02_run.SCREEN)

        def other_first_record(out, other):
            record = json.loads((out / gate_d02.RECORD).read_text(encoding="utf-8"))
            (out / gate_d02.RECORD).write_text(json.dumps({**record, "run_id": "20261127T201114Z"}), encoding="utf-8")

        def edited_script(out, other):
            name = json.loads((out / "launch.json").read_text(encoding="utf-8"))["d02"]["script"]["name"]
            (out / name).write_text("{}\n", encoding="utf-8")

        def no_launch_record(out, other):
            (out / "launch.json").unlink()

        for name, change, said in (("another run's event log", swap_events, "events.jsonl"),
                                   ("another build's screen dumps", swap_screen, "build"),
                                   ("a first record of another run", other_first_record, "run_id"),
                                   ("an edited script", edited_script, "script"),
                                   ("no launch record", no_launch_record, "launch.json")):
            with self.subTest(change=name):
                with workspace_fixture("d02-gate-check-") as folder:
                    out, other = folder / "g2", folder / "other"
                    write_row_run(out)
                    write_row_run(other, run_id="20261127T201114Z", build="c9-product-0000000000000000")
                    change(out, other)
                    self.assertEqual(gate_d02.rescore_row(out, "G2", lambda text: None), 3)
                    again = json.loads((out / gate_d02.RESCORED).read_text(encoding="utf-8"))
                    self.assertFalse(again["valid"])
                    self.assertTrue(any(said in problem for problem in again["problems"]), again["problems"])

    def test_the_last_dump_must_show_the_state_the_run_closed_on(self):
        with workspace_fixture("d02-gate-check-") as folder:
            out = folder / "g2"
            write_row_run(out)
            write_events(out, [run_row(revision=3394)] + gate_d02.gate_row.read_rows(out / "events.jsonl")[1:])
            self.assertEqual(gate_d02.rescore_row(out, "G2", lambda text: None), 3)
            again = json.loads((out / gate_d02.RESCORED).read_text(encoding="utf-8"))
            self.assertTrue(any("bound state" in problem for problem in again["problems"]), again["problems"])

    def test_an_occlusion_rescore_checks_the_identity(self):
        with workspace_fixture("d02-gate-check-") as folder:
            out = folder / "occlusion"
            write_occlusion_run(out, occlusion_dumps())
            self.assertEqual(gate_d02.rescore_occlusion(out, (2, 1), lambda text: None), 0)
            again = json.loads((out / gate_d02.RESCORED).read_text(encoding="utf-8"))
            self.assertEqual((again["run_id"], again["build_identity"]), (RUN_ID, BUILD))
            write_events(out, [run_row("20261127T201114Z")])
            self.assertEqual(gate_d02.rescore_occlusion(out, (2, 1), lambda text: None), 3)
            again = json.loads((out / "gate-rescored-2.json").read_text(encoding="utf-8"))
            self.assertTrue(any("events.jsonl" in problem for problem in again["problems"]), again["problems"])

    def test_the_official_runner_records_the_identity(self):
        def launched(name, path, out, state, build, limit, foreground=False, env=None):
            write_row_run(out, first=False)
            path.unlink()
            return 0, {"mismatches": []}, SimpleNamespace(samples=gate_d02.gate_row.read_rows(out / gate_d02.VRAM), error=None)

        with workspace_fixture("d02-gate-check-") as folder:
            with patch.object(gate_d02, "launch_run", launched):
                code = gate_d02.run_row("G2", folder / "g2", 20, 5, None, None, "2560x1600", show=lambda text: None)
            record = json.loads((folder / "g2" / gate_d02.RECORD).read_text(encoding="utf-8"))
            self.assertEqual((code, record["run_id"], record["build_identity"], record["valid"]), (0, RUN_ID, BUILD, True))


class CountOnlyTest(unittest.TestCase):
    """D02-16: the core draws no certificate glyph, so G3 measures the certificate count only and says so."""

    def test_g3_is_recorded_as_count_only(self):
        self.assertIn("count_only", gate_d02.ROWS["G3"])
        self.assertNotIn("glyphs", gate_d02.ROWS["G3"]["views"])
        self.assertIn("1,654", gate_d02.ROWS["G3"]["count_only"])
        with workspace_fixture("d02-gate-check-") as folder:
            out = folder / "g3"
            write_row_run(out, "G3")
            self.assertEqual(gate_d02.rescore_row(out, "G3", lambda text: None), 0)
            again = json.loads((out / gate_d02.RESCORED).read_text(encoding="utf-8"))
            self.assertEqual(again["count_only"], gate_d02.ROWS["G3"]["count_only"])
            write_row_run(folder / "g2")
            gate_d02.rescore_row(folder / "g2", "G2", lambda text: None)
            self.assertNotIn("count_only", json.loads((folder / "g2" / gate_d02.RESCORED).read_text(encoding="utf-8")))


class TopmostWatchTest(unittest.TestCase):
    """D02-24: d02_run samples the shell's window style from outside through the run, so a topmost transition that
    begins and ends between two screen dumps (every dump reporting topmost false) is seen."""

    def test_a_topmost_transition_between_dumps_is_seen(self):
        asked = []

        class Desktop:
            def foreground(self):
                return 5

            def windows_of(self, pid):
                return [77]

            def topmost(self, window):
                asked.append(window)
                return len(asked) == 3  # after the start check, at one sample only

        dumps = row_dumps("G2")
        self.assertTrue(all(dump["window"]["topmost"] is False for dump in dumps))

        def launcher(arguments, popen, out_stream):
            out = Path(arguments[arguments.index("--out") + 1])
            out.mkdir()
            popen([sys.executable, "-c", "import time; time.sleep(0.8)"], cwd=str(out), env=None).wait()
            (out / d02_run.SCREEN).write_text("".join(json.dumps(d) + "\n" for d in dumps), encoding="utf-8")
            return 0

        ticks = iter(range(10 ** 6))
        with workspace_fixture("d02-gate-check-") as folder:
            (folder / "wj-ia-end").mkdir()
            (folder / "wj-ia-end" / "fixture.json").write_text("{}", encoding="utf-8")
            with patch.object(d02_run, "FIXTURES", folder), patch.object(d02_run, "TOPMOST_PERIOD_S", 0.05):
                code, record = d02_run.run("gate-g2", folder / "run", None, "wj-ia-end", desktop=Desktop(),
                                           launcher=launcher, clock=lambda: next(ticks), sleep=lambda seconds: None)
        watch = record["topmost_watch"]
        self.assertGreaterEqual(watch["samples"], 3)
        self.assertEqual(watch["topmost_samples"], 1)
        self.assertTrue(record["topmost"])
        self.assertEqual(code, 1)
        self.assertTrue(any("WS_EX_TOPMOST" in problem and "sample" in problem for problem in record["mismatches"]),
                        record["mismatches"])


if __name__ == "__main__":
    unittest.main()
