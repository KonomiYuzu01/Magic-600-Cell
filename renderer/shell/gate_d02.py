"""Run one ADR-D02 gate row in the product and print its D02_GATE line (build steps B19 and B24).

  python -B renderer/shell/gate_d02.py --row ID [--out NEW_FOLDER] [--seconds 60] [--warmup 10] [--state ID]
                                       [--build DIR] [--resolution WxH] [--foreground]
  python -B renderer/shell/gate_d02.py --occlusion [--out NEW_FOLDER] [--state ID] [--grid 24x14] [--region x0,y0,x1,y1]
                                       [--resolution WxH] [--foreground]
  python -B renderer/shell/gate_d02.py --row ID --rescore RUN_FOLDER | --occlusion --rescore RUN_FOLDER [--grid 24x14]
  python -B renderer/shell/gate_d02.py --list

A row launches the product through d02_run.py's launcher and player (`--frame --puzzle jumble-on --d02`, the row's
state's session fixture, its script and the event log), with M600_D02_GATE=1 so that every frame row carries the core's
counters (CoreSurface.GateFields). The row's script (renderer/shell/d02_scripts/gate-<id>.json) sets its views and
holds one repeat block, which d02_run.expand_repeat unrolls for warm-up plus window seconds as quiet steps (no screen
dump in the timed frames). While the shell runs, the shell process's dedicated GPU memory is sampled every 0.25 s
from outside (the GPU Process Memory counters' Dedicated Usage, through PDH; the figure Task Manager shows), into
gate-vram.jsonl. Then tools/perf/d02/gate_row.py reads events.jsonl and the samples and prints

  D02_GATE row=<id> panes=<n> view_vertex_evals=<v> fps_avg=<x> p99_ms=<y> vram_gb=<z> pass=<bool>

and gate.json in the run folder holds the line, the record and the row's validity. A row is invalid (exit 3, never a
pass) when the window's pane count is not the row's, a row whose script sweeps committed no twist in the window, the
window holds no VRAM sample (D02-15), a row that draws the contact tint (G1, G9, G8) shows it without its bound sample
or legend at any dump from its selection through the last one, after the sweeps (D02-18), or without a tint event row
showing it drawn, with its bound sample and legend, at every head its sweeps adopted in the window (R5 row 4), or
G8's held deutan matrix is not the matrix the shell sent the core (D02-17; G8 runs with M600_D02_CORE_SIMULATION=1).
A failing row is recorded as it is and goes to the owner; it is never tuned away (docs/progress/1.0/adr-d02-gate-results.md).

ADR-D03's gate rows run the same way and against the same bars: D11 (the build framework's GS row 11: the full chrome,
two views and the preview), D24 (section 12.6 row 24) and D13 (row 13: the pan drawn on a view zoomed to 16 times). Since
K2 P2-F a preview is drawn in Global and Local themselves, so D11 and D24 draw two panes: After in both, and Before in
both. Row 24 asks for four panes; that part stays open until the third view is there. Such a run is also invalid when its dumps do not show the row's
workload: Global's camera turning in the motion, the preview ready on its side, or the pan's steps with no turn and
the zoom held (d03_problems).

`--occlusion` (B24) opens the state at the default camera under both chart presets (ring sheet, then Hopf rings) and
clicks a grid over Global's part of the window; each click is one pick pass, and the distinct pieces the picks select
give a sampled count of the pieces each preset shows, printed as one D02_OCCLUSION line per preset. The run is valid
only when every click step landed in Global's opening, which the run's dumps record (opening_clicks), and (D02-13)
each preset's clicks are exactly the grid's centres in order while Global's border names that preset's chart
(grid_problems).
`--occlusion --rescore <folder>` and `--row ID --rescore <folder>` score a run folder again under the current
checkers into gate-rescored.json (gate-rescored-<n>.json after an earlier rescore) and keep its earlier records; they
launch nothing.

Every record carries the run id and the build identity of the run's launch record (launch.json), and a run is invalid
when its event log's run row, its dumps' build, the script it played or (rescoring) its first record do not belong to
that launch (D02-23). G3's record says it measured the certificate count only: the core draws no certificate glyph
(D02-16).

A sweeping row's script selects its grip cap (grip.select) before the repeat block; the run moves that selection and
the cap naming to an admissible cap of the run's state (its sample rim.json) when the script's cap is not one, and
gate.json records the cap. The window is the display's native size, read at run time (`--resolution` overrides), and
gate.json records it with its source. `--foreground` (the owner's sitting only) lets the window take the foreground
once at the start, never topmost; without it the owner's window rule holds as in every run (d02_run.py), and gate.json
records which.

Windows only; a run opens the product window on the GPU (machine mark W). A deep state takes about four minutes to
reopen. Exit 0 pass, 1 fail, 2 usage or refused, 3 invalid.
"""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

import argparse
import hashlib
import json
import threading
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import d02_run  # noqa: E402
import launch  # noqa: E402

ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "tools" / "perf" / "d02"))
import gate_row  # noqa: E402

RECORD = "gate.json"
RESCORED = "gate-rescored.json"
VRAM = "gate-vram.jsonl"
FORMAT = "magic600-d02-gate-v1"
# Row -> sitting, default state, panes the window must show, and whether its script sweeps (framework B19 and B24).
# "local" (LF1): the jumble.slice.shell argument the row's script sets before its repeat block, the Local mode the
# row names: `default` for Local's slice, the shell's limit 3.14 for Local's whole chain (G6's carries the sweeps,
# G7's does not; LF2 set G7's).
# "tint" (D02-18): the tint mode the row's script selects, which every dump from the selection through the last one
# must show with its bound sample and legend (tint_problems), and every head its sweeps adopt in the window shows
# drawn (adoption_problems, R5 row 4). "simulation" and "env" (D02-17): the held simulation
# whose matrix must reach the core, and the shell environment that sends it there (ShellStyle.CoreSimulation).
# The state of G1, G9, G4, G6, G8 and ADR-D03's rows is wj-ia-300 since 27 December 2026 (owner: a short gate state,
# docs/progress/1.0/k2-plan.md); G5, G7, G10 and G11 keep deep-2: the PresentMon route's rows replaced them.
ROWS = {
    "G1": {"sitting": 1, "state": "wj-ia-300", "panes": 1, "sweeps": True, "tint": "contact",
           "views": "Local hidden, Global with the contact-class tint, twist sweeps repeating: the one-view baseline"},
    "G9": {"sitting": 1, "state": "wj-ia-300", "panes": 2, "sweeps": True, "tint": "contact",
           "views": "G1's script with Local shown"},
    "G2": {"sitting": 1, "state": "wj-ia-end", "panes": 2, "sweeps": False,
           "views": "two views, a blocked cap named (cap 0), with all line layers"},
    "G3": {"sitting": 1, "state": "wj-ia-300", "panes": 2, "sweeps": False,
           "views": "two views, the blocked grip with the most recorded certificate points (cap 0, 462), counted",
           "count_only": "D02-16: the row counts the blocked grip's certificate points (462 on the border line) and draws "
                         "none of them: the core has no call that draws a point glyph on the product's frame path "
                         "(sa2_interop.h; its draws keep W-J's overlay 'none'). B19's glyph workload, at least S1's "
                         "1,654 points in both views, is not measured here; it is the owner's item"},
    "G4": {"sitting": 2, "state": "wj-ia-300", "panes": 2, "sweeps": True, "local": "default",
           "views": "Global chain, Local slice, twists of the named cap"},
    "G5": {"sitting": 2, "state": "deep-2", "panes": 2, "sweeps": False, "views": "Global chain, Local raw"},
    "G6": {"sitting": 2, "state": "wj-ia-300", "panes": 2, "sweeps": True, "local": "3.14",
           "views": "Global ring sheet, Local chain carrying the sweeps"},
    "G7": {"sitting": 2, "state": "deep-2", "panes": 2, "sweeps": False, "local": "3.14",
           "views": "Global Hopf rings, Local chain"},
    "G10": {"sitting": 2, "state": "deep-2", "panes": 3, "sweeps": False,
            "views": "Global chain, Local slice with the split held: three panes"},
    "G11": {"sitting": 2, "state": "deep-2", "panes": 3, "sweeps": False,
            "views": "Global ring sheet, Local raw with the antipode: three panes, the heaviest case"},
    "G8": {"sitting": 2, "state": "wj-ia-300", "panes": 2, "sweeps": True, "tint": "contact", "simulation": "deutan",
           "env": {"M600_D02_CORE_SIMULATION": "1"},
           "views": "the simulation matrix held (B14's view style), on G9's two views"},
}
# ADR-D03's gate rows on this method (docs/progress/1.0/adr-d03-build-framework.md: section 2's GS row 11 and section
# 12.6's rows 24 and 13; ADR-D03 section 9 owes the four-pane row). The full chrome is the --d02 flag every row runs
# with (framework F4). "d03": the framework row. "preview" (ADR-D01.10, ADR-D03.17; K2 P2-F): the end of the preview that
# the script sets (preview.side.*) after it stages repair row 2 at cap 150 (jumble.repair.focus, then the digit), which
# the last dump must show, the preview ready and drawn in both views, which are the row's two panes. "turns": Global's
# camera turns during the motion (left drags in Global, as gate-g5s.json's). "pan" (ADR-D03.13, .14): the motion is a Ctrl+left drag
# pan in Global, zoomed to "zoom" times its opening, and the camera does not turn.
ROWS.update({
    "D11": {"sitting": "D03", "state": "wj-ia-300", "panes": 2, "sweeps": False, "d03": "GS 11", "preview": "After",
            "turns": True,
            "views": "the full chrome and two views that draw the preview's After, Global's camera turning"},
    "D24": {"sitting": "D03", "state": "wj-ia-300", "panes": 2, "sweeps": False, "d03": "12.6 row 24", "preview": "Before",
            "turns": True,
            "views": "the full chrome and two views that draw the preview's Before, Global's camera turning"},
    "D13": {"sitting": "D03", "state": "wj-ia-300", "panes": 2, "sweeps": False, "d03": "12.6 row 13", "pan": True,
            "zoom": 16.0,
            "views": "the full chrome and two views, Global zoomed to 16 times and panned by Ctrl+left drags"},
})
# B31's held simulations (ColourMetric in tools/looklab/app/Chrome/Model/Gallery.cs: Machado, Oliveira and Fernandes
# 2009, severity 1), row-major 3x3; the shell sends them to the core as single-precision floats.
SIMULATIONS = {"deutan": (.367322, .860646, -.227968, .280085, .672501, .047413, -.011820, .042940, .968881)}
MATRIX_TOLERANCE = 1e-5
ORDER = ["G1", "G9", "G2", "G3", "G4", "G5", "G6", "G7", "G10", "G11", "G8", "D11", "D24", "D13"]
# A deep state reopens in about four minutes (B5's index); the run's limit leaves room for it.
REOPEN_S = {"deep-1": 420.0, "deep-2": 420.0}
# The measurement's close reopens the journal and replays the presses independently (about 400 s at deep-2).
CLOSE_S = {"deep-1": 480.0, "deep-2": 480.0}
OCCLUSION_PRESETS = ("ring_sheet", "hopf_rings")
# D02-13: the name of the chart mark Global's border shows under each preset (JumbleViews.RingSheet and HopfRings).
CHARTS = {"ring_sheet": "ring sheet", "hopf_rings": "Hopf rings"}
SAMPLES = ROOT / "tools" / "looklab" / "data" / "samples" / "jumble"


def dedicated_peak(items: list[tuple[str, int]], pid: int):
    """(luid, bytes): the adapter with the most dedicated memory of process `pid`, from the counter array's
    instances ("pid_<pid>_luid_<hi>_<lo>_phys_<n>"), summed per adapter; None when the process has none yet."""
    prefix = f"pid_{pid}_luid_"
    per: dict[str, int] = {}
    for name, value in items:
        if name.startswith(prefix):
            luid = name[len(prefix):].split("_phys_")[0]
            per[luid] = per.get(luid, 0) + int(value)
    if not per:
        return None
    luid = max(per, key=per.get)
    return luid, per[luid]


class GpuMemory:
    """Samples a process's dedicated GPU memory from outside through PDH (Windows), with the QPC of each sample."""

    COUNTER = "\\GPU Process Memory(*)\\Dedicated Usage"

    def __init__(self, period: float = 0.25):
        self.period, self.samples, self.error = period, [], None
        self._stop = threading.Event()
        self._thread: threading.Thread | None = None

    def start(self, pid: int):
        self._thread = threading.Thread(target=self._run, args=(pid,), daemon=True)
        self._thread.start()

    def stop(self):
        self._stop.set()
        if self._thread is not None:
            self._thread.join(5)

    def _run(self, pid: int):
        try:
            import ctypes
            from ctypes import wintypes

            class Value(ctypes.Structure):
                _fields_ = [("status", wintypes.DWORD), ("large", ctypes.c_longlong)]

            class Item(ctypes.Structure):
                _fields_ = [("name", wintypes.LPWSTR), ("value", Value)]

            pdh, kernel32 = ctypes.WinDLL("pdh"), ctypes.WinDLL("kernel32")
            handle = ctypes.c_void_p
            pdh.PdhOpenQueryW.argtypes = (wintypes.LPCWSTR, ctypes.c_size_t, ctypes.POINTER(handle))
            pdh.PdhAddEnglishCounterW.argtypes = (handle, wintypes.LPCWSTR, ctypes.c_size_t, ctypes.POINTER(handle))
            pdh.PdhCollectQueryData.argtypes = (handle,)
            pdh.PdhGetFormattedCounterArrayW.argtypes = (handle, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD),
                                                         ctypes.POINTER(wintypes.DWORD), ctypes.c_void_p)
            pdh.PdhCloseQuery.argtypes = (handle,)
            query, counter = handle(), handle()
            for name, status in (("PdhOpenQueryW", pdh.PdhOpenQueryW(None, 0, ctypes.byref(query))),
                                 ("PdhAddEnglishCounterW", pdh.PdhAddEnglishCounterW(query, self.COUNTER, 0, ctypes.byref(counter)))):
                if status != 0:
                    raise OSError(f"{name} answered 0x{status & 0xFFFFFFFF:08x}")
            while not self._stop.is_set():
                if pdh.PdhCollectQueryData(query) == 0:
                    size, count = wintypes.DWORD(0), wintypes.DWORD(0)
                    pdh.PdhGetFormattedCounterArrayW(counter, 0x400, ctypes.byref(size), ctypes.byref(count), None)
                    buffer = (ctypes.c_byte * max(size.value, 1))()
                    if size.value and pdh.PdhGetFormattedCounterArrayW(counter, 0x400, ctypes.byref(size),
                                                                       ctypes.byref(count), buffer) == 0:
                        rows = ctypes.cast(buffer, ctypes.POINTER(Item))
                        items = [(rows[i].name or "", rows[i].value.large) for i in range(count.value) if rows[i].value.status in (0, 1)]
                        qpc = ctypes.c_int64()
                        kernel32.QueryPerformanceCounter(ctypes.byref(qpc))
                        peak = dedicated_peak(items, pid)
                        if peak is not None:
                            self.samples.append({"qpc": qpc.value, "dedicated_bytes": peak[1], "luid": peak[0]})
                self._stop.wait(self.period)
            pdh.PdhCloseQuery(query)
        except (OSError, AttributeError, ValueError) as error:
            self.error = str(error)


def gated_launcher(on_start, env: dict | None = None):
    """d02_run's launcher with M600_D02_GATE=1 and the row's own `env` (G8's core switch, D02-17) in the shell's
    environment; `on_start` gets the shell's process. launch.main calls its popen with cwd and env as keywords
    (popen(arguments, cwd=..., env=..., startupinfo=...)), so `gated` takes them by those names."""
    row_env = dict(env or {})

    def launcher(arguments, popen, out_stream):
        def gated(args, cwd, env, **options):
            process = popen(args, cwd, {**env, **row_env, "M600_D02_GATE": "1"}, **options)
            on_start(process)
            return process
        return launch.main(arguments, popen=gated, out_stream=out_stream)
    return launcher


def read_dumps(out: Path) -> list[dict]:
    """The run folder's screen dumps (d02-screen.jsonl), none when it has no such file."""
    screen = out / d02_run.SCREEN
    if not screen.is_file():
        return []
    return [json.loads(text) for text in screen.read_text(encoding="utf-8").splitlines() if text.strip()]


def tint_problems(dumps: list[dict], row: str, spec: dict | None = None) -> list[str]:
    """D02-18: why the row's tint did not hold across its sweeps (empty when it did, or when the row names none). From
    the dump after the Enter of the row's tint selection (`> jumble.tint.mode <mode>`) through the last dump (after
    the repeat block), every dump's tint must show the mode, its bound sample and Global's legend, and Local's legend
    when the row draws Local. The sweeps themselves write no dump (quiet steps), so the check sees the tint before the
    window and after it, not between. `spec` is the row's entry when another route runs the row (tools/perf/d02/presentmon_gate.py's ROWS);
    it defaults to this file's."""
    spec = spec or ROWS[row]
    mode = spec.get("tint")
    if mode is None:
        return []
    asked = f"text > jumble.tint.mode {mode}"
    picked = next((i for i, dump in enumerate(dumps) if dump.get("do") == asked), None)
    enter = None if picked is None else next((i for i in range(picked + 1, len(dumps)) if dumps[i].get("do") == "chord Enter"), None)
    if enter is None or enter + 1 >= len(dumps):
        return [f"the dumps show no {mode} tint selection ({asked}, then Enter) followed by a dump"]
    lost = []
    for dump in dumps[enter + 1:]:
        tint = dump.get("tint") if isinstance(dump.get("tint"), dict) else {}
        missing = [what for what, shown in ((f"mode {mode}", tint.get("mode") == mode),
                                            ("bound sample", bool(tint.get("bound"))),
                                            ("Global legend", bool(tint.get("global_legend"))),
                                            ("Local legend", spec["panes"] == 1 or bool(tint.get("local_legend"))))
                   if not shown]
        if missing:
            lost.append(f"step {dump.get('step')} ({dump.get('do')}, revision {tint.get('revision')}): no {', no '.join(missing)}")
    if not lost:
        return []
    return [f"the {mode} tint did not hold across the sweeps at {len(lost)} dump(s): " + "; ".join(lost[:3])]


def adoption_problems(rows: list[dict], row: str, start: int, end: int, spec: dict | None = None) -> list[str]:
    """D02-18 and R5 row 4: why the row's tint was not drawn at every head its sweeps adopted (empty when it was, or
    when the row names no tint). The shell writes one "tint" event row at each newly adopted revision
    (ShellTint.Adopted): the mode, the bound sample, the head's digest and the bound style's, whether a per-piece tint
    was drawn, its tinted piece count and whether each view's legend shows the drawn tint. Each committed twist in the
    window [start, end] (QPC) needs the row of the revision its frame drew, and each such row and each tint row in the
    window must show the row's mode drawn on the bound sample of that head, with Global's legend and, when the row
    draws Local, Local's. A missing row is invalid, never a pass. `spec` as in tint_problems."""
    spec = spec or ROWS[row]
    mode = spec.get("tint")
    if mode is None:
        return []
    frames = {r["frame_id"]: r for r in rows if r.get("t") == "frame" and isinstance(r.get("frame_id"), int)}
    tints: dict[int, dict] = {}
    for r in rows:
        if r.get("t") == "tint" and isinstance(r.get("revision"), int):
            tints.setdefault(r["revision"], r)
    asked: dict[int, dict] = {r["revision"]: r for r in tints.values()
                              if isinstance(r.get("qpc"), int) and start <= r["qpc"] <= end}
    missing = []
    for key in rows:
        if key.get("t") != "key" or key.get("frame_id") is None or not isinstance(key.get("qpc"), int):
            continue
        if not start <= key["qpc"] <= end:
            continue
        revision = frames.get(key["frame_id"], {}).get("engine_revision")
        if not isinstance(revision, int) or revision not in tints:
            missing.append(f"key {key.get('seq')} (frame {key['frame_id']}, revision {revision})")
        else:
            asked[revision] = tints[revision]
    problems = []
    if missing:
        problems.append(f"no tint row for the head of {len(missing)} committed twist(s) in the window: "
                        + "; ".join(missing[:3]))
    if not asked:
        problems.append("no tint row in the window: the tint at the sweeps' heads is unknown, never a pass")
    lost = []
    for revision in sorted(asked):
        r = asked[revision]
        tinted = r.get("tinted")
        missed = [what for what, shown in (
            (f"mode {mode}", r.get("mode") == mode),
            ("bound sample", isinstance(r.get("bound"), str) and bool(r["bound"])),
            ("style of this head", isinstance(r.get("head"), str) and bool(r["head"]) and r.get("style") == r["head"]),
            ("style applied to this head", type(r.get("applied_revision")) is int and r["applied_revision"] == revision),
            ("per-piece tint drawn", r.get("drawn") is True),
            ("tinted pieces", isinstance(tinted, int) and not isinstance(tinted, bool) and tinted > 0),
            ("Global legend", r.get("global_legend") is True),
            ("Local legend", spec["panes"] == 1 or r.get("local_legend") is True)) if not shown]
        if missed:
            lost.append(f"revision {revision} (bound {r.get('bound')!r}): no {', no '.join(missed)}")
    if lost:
        problems.append(f"the {mode} tint was not drawn at {len(lost)} adopted head(s) in the window: "
                        + "; ".join(lost[:3]))
    return problems


def simulation_problems(dumps: list[dict], row: str, spec: dict | None = None) -> list[str]:
    """D02-17: why the row's held simulation did not reach the core (empty when it did, or when the row names none).
    Every dump after the hold step must report the simulation held, core_simulation true (the shell ran with
    M600_D02_CORE_SIMULATION=1) and the matrix the shell sent the core (core_matrix) equal to the simulation's. `spec` as in tint_problems."""
    name = (spec or ROWS[row]).get("simulation")
    if name is None:
        return []
    want = SIMULATIONS[name]
    held = next((i for i, dump in enumerate(dumps) if dump.get("do") == f"command tuning.simulate.hold {name}"), None)
    if held is None or held + 1 >= len(dumps):
        return [f"the dumps show no held {name} simulation followed by a dump"]
    wrong = []
    for dump in dumps[held + 1:]:
        tuning = dump.get("tuning") if isinstance(dump.get("tuning"), dict) else {}
        matrix = tuning.get("core_matrix")
        sent = (isinstance(matrix, list) and len(matrix) == 9 and all(isinstance(v, (int, float)) for v in matrix)
                and all(abs(v - w) <= MATRIX_TOLERANCE for v, w in zip(matrix, want)))
        if tuning.get("simulating") != name or tuning.get("core_simulation") is not True or not sent:
            wrong.append(f"step {dump.get('step')}: simulating {tuning.get('simulating')!r}, core_simulation "
                         f"{tuning.get('core_simulation')}, core_matrix {matrix}")
    if not wrong:
        return []
    return [f"the {name} matrix did not reach the core at {len(wrong)} dump(s): " + "; ".join(wrong[:2])]


def motion_change(dumps: list[dict], read) -> int | None:
    """How much `read(dump)` grew over the motion: from the dump before the repeat block (the motion's steps are
    quiet, so it is the last but one) to the last dump, after the block. None when either is not a whole number."""
    if len(dumps) < 2:
        return None
    before, last = read(dumps[-2]), read(dumps[-1])
    if type(before) is not int or type(last) is not int:
        return None
    return last - before


def pan_steps(dump: dict):
    """The pan's steps so far (track C's c_views.pan_steps: one per Ctrl+left drag that moved the picture)."""
    return ((dump.get("d03") or {}).get("c_views") or {}).get("pan_steps")


def d03_problems(dumps: list[dict], row: str, spec: dict | None = None) -> list[str]:
    """ADR-D03's gate rows: why the run did not hold the row's workload (empty when it did, or for a row that is not
    ADR-D03's). A row with "turns": Global's camera turned during the motion. A row with "preview": the last dump shows
    the preview staged, ready and drawn in the views, at the row's end of it. A row with "pan": the pan took steps
    during the motion, the camera did not turn, and Global's zoom at the last dump is the row's. `spec` as in
    tint_problems."""
    spec = spec or ROWS[row]
    if not spec.get("d03"):
        return []
    if len(dumps) < 2:
        return ["the dumps do not show the views before and after the motion"]
    problems = []
    turned = motion_change(dumps, lambda dump: dump.get("camera_turns"))
    if spec.get("turns") and not (turned or 0) > 0:
        problems.append(f"Global's camera did not turn during the motion (camera_turns grew by {turned})")
    side = spec.get("preview")
    if side:
        preview = dumps[-1].get("preview") if isinstance(dumps[-1].get("preview"), dict) else {}
        shown = (preview.get("pane") is True, bool(preview.get("id")), preview.get("status"), preview.get("side"))
        if shown != (True, True, "ready", side):
            problems.append(f"the last dump shows no ready preview in the views on its {side} side "
                            f"(drawn {shown[0]}, staged {shown[1]}, status {shown[2]!r}, side {shown[3]!r})")
    if spec.get("pan"):
        panned = motion_change(dumps, pan_steps)
        if not (panned or 0) > 0:
            problems.append(f"the pan took no step during the motion (pan_steps grew by {panned})")
        if turned:
            problems.append(f"the pan turned the camera by {turned} steps; a Ctrl+left drag only moves the picture")
        zoom = (dumps[-1].get("zoom") or {}).get("factor") if isinstance(dumps[-1].get("zoom"), dict) else None
        if not isinstance(zoom, (int, float)) or zoom < spec["zoom"] - 1e-6:
            problems.append(f"Global's zoom at the last dump is {zoom!r}, not {spec['zoom']:g} times its opening")
    return problems


def window_checks(row: str, events: Path, result: dict, dumps: list[dict] | None = None) -> list[str]:
    """Why the run is not a valid run of this row (empty when it is). With the run's dumps, also the row's tint
    (D02-18), its held simulation (D02-17) and an ADR-D03 row's workload (d03_problems). A sweeping row's tint at each
    head it adopts in the window comes from the event log's tint rows (adoption_problems, R5 row 4)."""
    problems = []
    want = ROWS[row]["panes"]
    if result["panes"] != want or set(result["pane_counts"]) != {str(want)}:
        problems.append(f"row {row} draws {want} pane(s); the window's frames drew {result['pane_counts']}")
    if not result.get("complete"):
        problems.append("no VRAM sample in the window: the measurement is incomplete, never a pass (D02-15)")
    if ROWS[row]["sweeps"]:
        rows = gate_row.read_rows(events)
        freq = gate_row.frequency(rows)
        end = max(r["display_qpc"] for r in rows if r.get("t") == "presented")
        start = end - round(result["window_s"] * freq)
        committed = [r for r in rows if r.get("t") == "key" and r.get("frame_id") is not None
                     and isinstance(r.get("qpc"), int) and start <= r["qpc"] <= end]
        if not committed:
            problems.append("no twist committed in the window: the row's sweeps did not run (a blocked grip refuses them)")
        result["committed_twists"] = len(committed)
        problems += adoption_problems(rows, row, start, end)
    if dumps is not None:
        problems += tint_problems(dumps, row) + simulation_problems(dumps, row) + d03_problems(dumps, row)
    return problems


def native_resolution() -> str:
    """The primary display's size in physical pixels at run time (DESKTOPHORZRES and DESKTOPVERTRES, which ignore
    the process's DPI scaling), as WxH."""
    import ctypes
    user32, gdi32 = ctypes.WinDLL("user32"), ctypes.WinDLL("gdi32")
    user32.GetDC.restype = ctypes.c_void_p
    user32.GetDC.argtypes = (ctypes.c_void_p,)
    user32.ReleaseDC.argtypes = (ctypes.c_void_p, ctypes.c_void_p)
    gdi32.GetDeviceCaps.argtypes = (ctypes.c_void_p, ctypes.c_int)
    dc = user32.GetDC(None)
    if not dc:
        raise OSError("the display's device context is not available")
    try:
        width, height = gdi32.GetDeviceCaps(dc, 118), gdi32.GetDeviceCaps(dc, 117)  # DESKTOPHORZRES, DESKTOPVERTRES
    finally:
        user32.ReleaseDC(None, dc)
    if width <= 0 or height <= 0:
        raise OSError("the display reported no size")
    return f"{width}x{height}"


def window_size(resolution: str | None, read=native_resolution) -> dict:
    """The window's size and where it came from: `--resolution`, else the display's native size read now."""
    if resolution:
        return {"resolution": resolution, "source": "--resolution"}
    return {"resolution": read(), "source": "native display size (DESKTOPHORZRES x DESKTOPVERTRES at run time)"}


def admissible_caps(state: str) -> list[int]:
    """The state's admissible caps, lowest first, from its sample rim (tools/looklab/data/samples/jumble/<state>/rim.json)."""
    rim = SAMPLES / state / "rim.json"
    if not rim.is_file():
        raise ValueError(f"state {state} has no sample rim.json: its admissible caps are unknown")
    rows = json.loads(rim.read_text(encoding="utf-8"))["rows"]
    return sorted(row["cap"] for row in rows if row.get("status") == "admissible" and not row.get("blocked"))


def sweep_cap(state: str, written: int) -> int:
    """The cap a sweeping row selects at `state`: the script's own when it is admissible there, else the lowest
    admissible cap with its own sample file (cap-<n>.json), else the lowest admissible cap."""
    caps = admissible_caps(state)
    if not caps:
        raise ValueError(f"state {state} has no admissible cap to sweep")
    if written in caps:
        return written
    sampled = [cap for cap in caps if (SAMPLES / state / f"cap-{cap}.json").is_file()]
    return (sampled or caps)[0]


def at_cap(script: dict, cap: int) -> dict:
    """The script with its grip selection and its cap naming (a command step or a palette line) at `cap`."""
    steps = []
    for step in script["steps"]:
        if step.get("command") in ("grip.select", "jumble.cap.name") and "argument" in step:
            step = {**step, "argument": d02_run.cell_name(cap)}
        elif str(step.get("text", "")).startswith("> jumble.cap.name "):
            step = {**step, "text": f"> jumble.cap.name {d02_run.cell_name(cap)}"}
        steps.append(step)
    return {**script, "steps": steps}


def prepare(name: str, out: Path, seconds: float, resolution: str, state: str | None = None,
            sweeps: bool = False) -> tuple[dict, Path]:
    written = json.loads((d02_run.SCRIPTS / f"{name}.json").read_text(encoding="utf-8"))
    if sweeps:
        selected = [step for step in written["steps"] if step.get("command") == "grip.select" and "argument" in step]
        if not selected:
            raise ValueError(f"{name} sweeps but selects no grip cap before its repeat block")
        cap = sweep_cap(state or written["state"], d02_run.cap_of(selected[0]["argument"]))
        written = {**at_cap(written, cap), "grip_cap": cap}
    script = d02_run.expand_repeat(written, seconds)
    script["resolution"] = resolution
    path = out.parent / f"{out.name}.{name}.json"
    path.write_text(json.dumps(script, indent=1) + "\n", encoding="utf-8", newline="\n")
    return script, path


def launch_run(name: str, path: Path, out: Path, state: str, build: Path | None, limit: float, foreground: bool = False,
               env: dict | None = None):
    memory = GpuMemory()
    d02_run.RUN_TIMEOUT_S = max(d02_run.RUN_TIMEOUT_S, limit)
    try:
        code, record = d02_run.run(name, out, build, state, launcher=gated_launcher(lambda p: memory.start(p.pid), env),
                                   path=path, foreground=gate_row.take_foreground if foreground else None)
    finally:
        memory.stop()
    if out.is_dir():
        (out / VRAM).write_text("".join(json.dumps(s) + "\n" for s in memory.samples), encoding="utf-8", newline="\n")
        path.replace(out / path.name)
    return code, record, memory


def session_facts(dump: dict) -> list[dict]:
    """The session cell's facts of a dump (name, value), where the shell names its build."""
    cell = (dump.get("session") or {}).get("cell") if isinstance(dump.get("session"), dict) else None
    facts = cell.get("facts") if isinstance(cell, dict) else None
    return [fact for fact in facts or [] if isinstance(fact, dict)]


def first_run_row(events: Path):
    """The event log's run row (the shell writes it first, at its close), or None."""
    if not events.is_file():
        return None
    with events.open(encoding="utf-8") as stream:
        for text in stream:
            if '"t":"run"' in text.replace(" ", ""):
                try:
                    row = json.loads(text)
                except json.JSONDecodeError:
                    return None
                if row.get("t") == "run":
                    return row
    return None


def run_identity(out: Path, dumps: list[dict], first: dict | None = None) -> tuple[dict, list[str]]:
    """D02-23: the run's id and build identity, from its launch record (launch.py's launch.json), and why the folder's
    evidence may not belong to that launch: the event log's run row must name the same run and build; every dump's
    session cell the same build; the script the launch record names must be in the folder with its SHA-256; the last
    dump's bound state must be the one the run row says the shell showed at its close (the dumps carry no run id, so
    this is what ties them to the run); and a first record that names a run or a build must name these."""
    identity = {"run_id": None, "build_identity": None}
    path = out / launch.RECORD
    if not path.is_file():
        return identity, [f"the run folder has no {launch.RECORD}: its run and build are unknown"]
    record = json.loads(path.read_text(encoding="utf-8"))
    identity = {"run_id": record.get("run_id"), "build_identity": record.get("build_identity")}
    problems = []
    if not identity["run_id"] or not identity["build_identity"]:
        problems.append(f"{launch.RECORD} names no run id or no build identity")
    script = ((record.get("d02") or {}).get("script") or {}) if isinstance(record.get("d02"), dict) else {}
    played = out / str(script.get("name") or "")
    if (not script.get("name") or not played.is_file()
            or hashlib.sha256(played.read_bytes()).hexdigest() != script.get("sha256")):
        problems.append(f"the script {launch.RECORD} names ({script.get('name')}) is not in the folder with its SHA-256")
    run = first_run_row(out / "events.jsonl")
    if run is None:
        problems.append("events.jsonl has no run row")
    elif (run.get("run_id"), run.get("build_identity")) != (identity["run_id"], identity["build_identity"]):
        problems.append(f"events.jsonl's run row names run {run.get('run_id')} of build {run.get('build_identity')}, "
                        f"not the launch record's run {identity['run_id']} of build {identity['build_identity']}")
    builds = {str(fact.get("value")) for dump in dumps for fact in session_facts(dump) if fact.get("name") == "build"}
    if builds != {identity["build_identity"]}:
        problems.append(f"the screen dumps name build {sorted(builds) or 'none'}, not the launch record's "
                        f"{identity['build_identity']}")
    detail = (run or {}).get("correctness_detail") or {}
    bound = (dumps[-1].get("bound") or {}) if dumps and isinstance(dumps[-1].get("bound"), dict) else {}
    if detail.get("shown") and bound.get("digest") and \
            (bound["digest"], bound.get("revision")) != (detail["shown"], detail.get("shown_revision")):
        problems.append(f"the last dump's bound state (revision {bound.get('revision')}) is not the one the run row "
                        f"says the shell showed at its close (revision {detail.get('shown_revision')})")
    for key, value in identity.items():
        if first is not None and first.get(key) is not None and first[key] != value:
            problems.append(f"the first record's {key} {first[key]} is not the launch record's {value}")
    return identity, problems


def rescored_name(out: Path) -> str:
    """RESCORED, or gate-rescored-<n>.json after earlier rescores: a rescore overwrites no record of the run."""
    name, number = RESCORED, 1
    while (out / name).exists():
        number += 1
        name = f"gate-rescored-{number}.json"
    return name


def score_row(row: str, out: Path, gate: dict, samples: list[dict] | None, first: dict | None = None) -> dict:
    """Scores a row's run folder into its record `gate` (which holds the run's seconds, warm-up and outcome): the
    numbers (gate_row.measure), the row's checks with its dumps (window_checks) and the run's identity (run_identity,
    D02-23). G3's record says it measured the certificate count only (D02-16)."""
    dumps = read_dumps(out)
    identity, problems = run_identity(out, dumps, first)
    gate.update(identity)
    if "count_only" in ROWS[row]:
        gate["count_only"] = ROWS[row]["count_only"]
    try:
        result = gate_row.measure(gate_row.read_rows(out / "events.jsonl"), gate["seconds"], gate["warmup"], samples)
        problems = window_checks(row, out / "events.jsonl", result, dumps) + problems
        gate["line"] = gate_row.line(row, result)
        gate["result"] = result
    except gate_row.Refused as error:
        gate["refused"] = str(error)
    gate["problems"] = problems
    gate["valid"] = "line" in gate and not problems and gate["run"]["code"] == 0
    return gate


def report_row(row: str, gate: dict, show=print) -> int:
    if "line" not in gate:
        show(f"D02_GATE_REFUSED row={row}: {gate.get('refused')}")
        return 2
    show(gate["line"])
    for problem in gate["run"]["mismatches"] + gate["problems"]:
        show("  not a valid run: " + problem)
    if not gate["valid"]:
        return 3
    return 0 if gate["result"]["pass"] else 1


def run_row(row: str, out: Path, seconds: float, warmup: float, state: str | None, build: Path | None,
            resolution: str | None, show=print, foreground: bool = False) -> int:
    state = state or ROWS[row]["state"]
    name = f"gate-{row.lower()}"
    window = window_size(resolution)
    script, path = prepare(name, out, seconds + warmup, window["resolution"], state, ROWS[row]["sweeps"])
    limit = REOPEN_S.get(state, 120.0) + seconds + warmup + CLOSE_S.get(state, 90.0)
    env = ROWS[row].get("env")
    code, record, memory = launch_run(name, path, out, state, build, limit, foreground, env=env)
    gate = {"format": FORMAT, "row": row, "state": state, "script": name, "seconds": seconds, "warmup": warmup,
            "window": window, "foreground": foreground, "grip_cap": script.get("grip_cap"), "env": env,
            "views": ROWS[row]["views"], "run": {"code": code, "mismatches": record["mismatches"]},
            "vram_samples": len(memory.samples), "vram_error": memory.error,
            "evidence": "actual Windows/DirectX on this machine; gate evidence only from the owner's sitting"}
    score_row(row, out, gate, memory.samples or None)
    if out.is_dir():
        (out / RECORD).write_text(json.dumps(gate, indent=2) + "\n", encoding="utf-8", newline="\n")
    return report_row(row, gate, show)


def rescore_row(out: Path, row: str, show=print) -> int:
    """Scores a row's run folder again under the current checkers, from its event log, VRAM samples, dumps and launch
    record, with its first record's seconds, warm-up, window and run outcome, into a new rescored record beside the
    kept first one (rescored_name). Launches nothing."""
    first_path = out / RECORD
    if not first_path.is_file() or not (out / "events.jsonl").is_file():
        show(f"gate_d02: {out.name} has no {RECORD} or no events.jsonl")
        return 2
    first = json.loads(first_path.read_text(encoding="utf-8"))
    if first.get("row") != row or "occlusion" in first:
        show(f"gate_d02: {out.name} is not a run of row {row}")
        return 2
    try:
        samples = gate_row.read_rows(out / VRAM) if (out / VRAM).is_file() else []
    except gate_row.Refused as error:
        show(f"gate_d02: {out.name}: {error}")
        return 2
    keep = ("row", "state", "script", "seconds", "warmup", "window", "foreground", "grip_cap", "env", "views", "run",
            "vram_samples", "vram_error", "evidence")
    gate = {"format": FORMAT, **{key: first[key] for key in keep if key in first}}
    score_row(row, out, gate, samples or None, first)
    name = rescored_name(out)
    gate["rescored"] = {"from": RECORD, "record": name,
                        "reading": "the same run's records scored again by gate_d02.py --rescore under the current "
                                   "checkers; the run itself is unchanged and its earlier records are kept"}
    (out / name).write_text(json.dumps(gate, indent=2) + "\n", encoding="utf-8", newline="\n")
    return report_row(row, gate, show)


GLOBAL_VIEW = 1  # HostLibrary.View: the view a pick reply names for Global
PICK_COUNTERS = ("asked", "hits", "misses", "stale", "dropped")  # ShellPick.Dump's click counters


def click_outcome(dumps: list[dict], index: int):
    """D02-12: what the click step at `index` got, from the pick counters of the dump before the step and the dump
    after its wait (ShellPick.Dump). Answers ("hit", piece), ("miss", None), or (None, why) when no completed reply is
    attributable to this click: it must ask exactly one pick and complete exactly one hit or miss, with no stale or
    dropped reply and none still pending or lost. A hit's piece is the selection the hit set, which must name Global;
    a retained earlier selection never counts."""
    before = (dumps[index - 1].get("pick") or {}) if index else {}
    after = (dumps[index + 1].get("pick") or {}) if index + 1 < len(dumps) else {}
    if index == 0 or any(not isinstance(p.get(k), int) for p in (before, after) for k in PICK_COUNTERS):
        return None, "the dumps around the click carry no pick counters"
    delta = {k: after[k] - before[k] for k in PICK_COUNTERS}
    if delta["asked"] != 1:
        return None, f"the click asked {delta['asked']} picks"
    if delta["stale"] or delta["dropped"]:
        return None, "the click's reply was stale or dropped"
    if delta["hits"] + delta["misses"] != 1:
        return None, "the click's reply is pending or lost"
    ticket = after.get("asked_ticket")
    if (type(ticket) is not int or ticket < 0 or ticket == before.get("asked_ticket")
            or type(after.get("completed_ticket")) is not int or after["completed_ticket"] != ticket):
        return None, "the completed pick ticket cannot be tied to this click"
    selection = after.get("selection")
    if delta["hits"] == 1:
        if not isinstance(selection, dict) or selection.get("view") != GLOBAL_VIEW:
            return None, "the hit set no Global selection"
        return "hit", selection.get("piece")
    if selection is not None:
        return None, "the miss left a selection"
    return "miss", None


def opening_clicks(dumps: list[dict]) -> dict:
    """Where Global's opening sat, as the shell reports it (the dump's frame.global_opening, window pixels: the slot that
    ShellPick.ScriptClick resolves a click step's fractions against), and how many of the run's click steps landed
    inside it. The dumps are the record: the shell writes no click row to events.jsonl (its input echo writes
    input.jsonl, and only under M600_INPUT_ECHO, with a panel over the view). A click step is inside when its dump
    reports the opening with a positive size, its fractions lie in [0, 1] and the click got its own completed reply in
    the view under it (click_outcome: one pick asked, one hit naming Global or one miss, nothing stale, dropped,
    pending or lost)."""
    rects = []
    clicks = inside = 0
    for index, dump in enumerate(dumps):
        rect = dump["frame"].get("global_opening") if isinstance(dump.get("frame"), dict) else None
        if rect is not None:
            rects.append(tuple(rect))
        do = dump.get("do", "")
        if not do.startswith("click ") or do.endswith(" in local"):
            continue
        clicks += 1
        try:
            fx, fy = (float(v) for v in do.split()[1:3])
        except ValueError:
            continue
        if (rect is not None and rect[2] > 0 and rect[3] > 0 and 0 <= fx <= 1 and 0 <= fy <= 1
                and click_outcome(dumps, index)[0] is not None):
            inside += 1
    if not rects:
        return {"global_opening": None, "clicks": clicks, "inside": 0}
    return {"global_opening": list(rects[-1]), "moved": len(set(rects)) > 1, "clicks": clicks, "inside": inside}


def grid_centres(grid: tuple[int, int], region) -> list[tuple[float, float]]:
    """The occlusion grid's click fractions, row by row, as the script writes them (rounded to four places)."""
    columns, rows = grid
    x0, y0, x1, y1 = region
    return [(round(x0 + (x1 - x0) * (i + 0.5) / columns, 4), round(y0 + (y1 - y0) * (j + 0.5) / rows, 4))
            for j in range(rows) for i in range(columns)]


def occlusion_script(state: str, grid: tuple[int, int], region: tuple[float, float, float, float],
                     resolution: str = "2000x1200") -> dict:
    steps: list[dict] = [{"wait_ms": 4000}]
    for preset in OCCLUSION_PRESETS:
        steps += [{"command": f"view.preset.global.{preset}"}, {"wait_ms": 3000}]
        for x, y in grid_centres(grid, region):
            steps += [{"click": [x, y]}, {"wait_ms": 250}]
    return {"format": "magic600-d02-script/1", "name": d02_run.GATE_OCCLUSION, "state": state, "resolution": resolution,
            "note": "B24's occlusion measure, written by gate_d02.py: both chart presets at the default camera, a grid "
                    "of clicks over Global, one pick pass each; the distinct selected pieces are counted per preset. "
                    "A click step's fractions are of Global's opening as the shell lays it out at run time "
                    "(ShellPick.ScriptClick), so the grid follows Global's pane; the run checks each click against the "
                    "opening the dump reports.",
            "steps": steps}


def count_picks(dumps: list[dict]) -> dict:
    """Per preset: clicks, hits, distinct pieces and unresolved clicks. A hit counts only when the click's own reply
    completed as a hit (click_outcome, D02-12); a click with no attributable reply counts as unresolved, never as a
    hit on the selection it left in place."""
    found: dict[str, dict] = {}
    preset = None
    for index, dump in enumerate(dumps):
        do = dump.get("do", "")
        if do.startswith("command view.preset.global."):
            preset = do.split("view.preset.global.")[1].split()[0]
            found[preset] = {"clicks": 0, "hits": 0, "pieces": set(), "unresolved": 0}
        elif do.startswith("click") and preset is not None:
            found[preset]["clicks"] += 1
            outcome, piece = click_outcome(dumps, index)
            if outcome == "hit":
                found[preset]["hits"] += 1
                found[preset]["pieces"].add(piece)
            elif outcome is None:
                found[preset]["unresolved"] += 1
    return found


def mark_names(marks) -> list[str]:
    """The names of a view border's marks as a dump writes them ("<glyph> | <name>: <words>")."""
    return [str(line).split(" | ", 1)[-1].split(": ", 1)[0] for line in marks or []]


def drawn_chart(dump: dict):
    """The chart preset Global draws in a dump, from its border's chart mark (JumbleViews.ChartMarks: the ring sheet
    and the Hopf rings name themselves); None when the border names neither or both."""
    names = set(mark_names(dump.get("global_marks")))
    drawn = [preset for preset, name in CHARTS.items() if name in names]
    return drawn[0] if len(drawn) == 1 else None


def grid_problems(dumps: list[dict], grid: tuple[int, int], region) -> list[str]:
    """D02-13: why the run's clicks are not the grid under each preset the product drew. The presets are switched once
    each, in OCCLUSION_PRESETS order; each preset's click steps are exactly the grid's centres in the script's order
    (grid_centres); and Global's border (the dump's global_marks) names the preset's chart in each click's dump and in
    the dump after it, where the click's reply is read."""
    want = grid_centres(grid, region)
    problems = []
    order = [d["do"].split("view.preset.global.")[1].split()[0] for d in dumps
             if str(d.get("do", "")).startswith("command view.preset.global.")]
    if order != list(OCCLUSION_PRESETS):
        problems.append(f"the run switched the presets {order}, not {list(OCCLUSION_PRESETS)} once each")
    seen: dict[str, list] = {preset: [] for preset in OCCLUSION_PRESETS}
    other = dict.fromkeys(OCCLUSION_PRESETS, 0)
    unmarked = stray = 0
    preset = None
    for index, dump in enumerate(dumps):
        do = str(dump.get("do", ""))
        if do.startswith("command view.preset.global."):
            preset = do.split("view.preset.global.")[1].split()[0]
            continue
        if not do.startswith("click "):
            continue
        if preset not in seen:
            stray += 1
            continue
        try:
            seen[preset].append(tuple(float(v) for v in do.split()[1:3]))
        except ValueError:
            seen[preset].append(None)
        for shown in dumps[index:index + 2]:
            if "global_marks" not in shown:
                unmarked += 1
            elif drawn_chart(shown) != preset:
                other[preset] += 1
    if stray:
        problems.append(f"{stray} click step(s) came before any chart preset or under another one")
    for name in OCCLUSION_PRESETS:
        got = seen[name]
        wrong = next((n for n, (g, w) in enumerate(zip(got, want))
                      if g is None or len(g) != 2 or abs(g[0] - w[0]) > 5e-5 or abs(g[1] - w[1]) > 5e-5), None)
        if len(got) != len(want) or wrong is not None:
            where = f"; click {wrong + 1} was {got[wrong]}, not {want[wrong]}" if wrong is not None else ""
            problems.append(f"preset {name}: {len(got)} clicks, not the {grid[0]}x{grid[1]} grid's {len(want)} "
                            f"centres in order{where}")
        if other[name]:
            problems.append(f"preset {name}: {other[name]} click dump(s) show Global drawing another chart")
    if unmarked:
        problems.append(f"{unmarked} click dump(s) carry no global_marks: which chart the product drew is unknown")
    return problems


def run_occlusion(out: Path, state: str, build: Path | None, grid: tuple[int, int], region, show=print,
                  resolution: str | None = None, foreground: bool = False) -> int:
    window = window_size(resolution)
    script = occlusion_script(state, grid, region, window["resolution"])
    path = out.parent / f"{out.name}.{d02_run.GATE_OCCLUSION}.json"
    path.write_text(json.dumps(script, indent=1) + "\n", encoding="utf-8", newline="\n")
    clicks = grid[0] * grid[1] * len(OCCLUSION_PRESETS)
    code, record, _ = launch_run(d02_run.GATE_OCCLUSION, path, out, state, build, REOPEN_S.get(state, 120.0) + clicks + 120,
                                 foreground)
    return score_occlusion(out, state, grid, region, window, foreground, code, record["mismatches"], show)


def score_occlusion(out: Path, state: str, grid: tuple[int, int], region, window: dict, foreground: bool, code: int,
                    mismatches: list, show=print, record_name: str = RECORD, first: dict | None = None) -> int:
    """Counts an occlusion run folder's picks and checks its click placement, its grid under the drawn presets and its
    identity (D02-23); writes the record and answers the code."""
    clicks = grid[0] * grid[1] * len(OCCLUSION_PRESETS)
    dumps = read_dumps(out)
    identity, unbound = run_identity(out, dumps, first)
    pieces = len(set(d02_run.slot_pieces()))
    found = count_picks(dumps)
    lines = []
    for preset in OCCLUSION_PRESETS:
        f = found.get(preset, {"clicks": 0, "hits": 0, "pieces": set(), "unresolved": 0})
        seen = len(f["pieces"])
        lines.append(f"D02_OCCLUSION preset={preset} grid={grid[0]}x{grid[1]} clicks={f['clicks']} hits={f['hits']} "
                     f"distinct_pieces={seen} pieces={pieces} seen_fraction={seen / pieces:.4f}")
    placed = opening_clicks(dumps)
    problems = []
    if placed["global_opening"] is None:
        problems.append("the dumps report no Global opening")
    elif placed["inside"] != placed["clicks"] or placed["clicks"] < clicks:
        problems.append(f"{placed['inside']} of {placed['clicks']} clicks (of {clicks}) landed in Global's opening")
    problems += grid_problems(dumps, grid, region) + unbound
    record_out = {"format": FORMAT, **identity, "occlusion": lines, "state": state, "region": list(region),
                  "region_of": "fractions of Global's opening as the shell lays it out", "placement": placed,
                  "window": window, "foreground": foreground, "problems": problems,
                  "run": {"code": code, "mismatches": mismatches},
                  "reading": "a sampled count: pieces no grid pick reached may still show between the grid points"}
    if record_name != RECORD:
        record_out["rescored"] = {"from": RECORD, "record": record_name,
                                  "reading": "the same run's dumps scored again by gate_d02.py --rescore under the "
                                             "current checkers; the run itself is unchanged and its earlier records "
                                             "are kept"}
    if out.is_dir():
        (out / record_name).write_text(json.dumps(record_out, indent=2) + "\n", encoding="utf-8", newline="\n")
    for text in lines:
        show(text)
    for problem in problems:
        show("  not a valid run: " + problem)
    return 0 if code == 0 and not problems else 3


def rescore_occlusion(out: Path, grid: tuple[int, int], show=print) -> int:
    """Scores an occlusion run folder again from its dumps and its first record (state, region, window, foreground,
    the run's code and mismatches), into a new rescored record (rescored_name) beside the kept earlier ones."""
    first = out / RECORD
    if not first.is_file() or not (out / d02_run.SCREEN).is_file():
        show(f"gate_d02: {out.name} has no {RECORD} or no {d02_run.SCREEN}")
        return 2
    record = json.loads(first.read_text(encoding="utf-8"))
    if "occlusion" not in record or any(f"grid={grid[0]}x{grid[1]} " not in line for line in record["occlusion"]):
        show(f"gate_d02: {out.name} is not an occlusion run on a {grid[0]}x{grid[1]} grid")
        return 2
    return score_occlusion(out, record["state"], grid, record["region"], record["window"], record["foreground"],
                           record["run"]["code"], record["run"]["mismatches"], show, rescored_name(out), record)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--row", choices=ORDER, help="the gate row")
    mode.add_argument("--occlusion", action="store_true", help="B24's occlusion measure of both chart presets")
    mode.add_argument("--list", action="store_true", help="print the rows and their commands")
    parser.add_argument("--out", type=Path, help="the run folder, which must not exist yet (default under work/gate-d02/)")
    parser.add_argument("--seconds", type=float, default=gate_row.DEFAULT_SECONDS, help="the measured window (60)")
    parser.add_argument("--warmup", type=float, default=gate_row.DEFAULT_WARMUP, help="motion dropped before it (10)")
    parser.add_argument("--state", help="override the row's sample state (a dry run; never gate evidence)")
    parser.add_argument("--build", type=Path, help="the product build (default: the newest)")
    parser.add_argument("--resolution", help="the window size, WxH (default: the display's native size, read at run time)")
    parser.add_argument("--foreground", action="store_true",
                        help="the window takes the foreground once at the start, never topmost (the owner's sitting only)")
    parser.add_argument("--grid", default="24x14", help="the occlusion grid, columns x rows")
    parser.add_argument("--region", default="0,0,1,1",
                        help="the occlusion grid's fractions of Global's opening as the shell lays it out (default: all of it)")
    parser.add_argument("--rescore", type=Path,
                        help="with --occlusion or --row: score an existing run folder again under the current checkers, "
                             f"into {RESCORED} (or gate-rescored-<n>.json); its records are kept; nothing is launched")
    args = parser.parse_args(argv)
    if args.rescore is not None:
        if args.occlusion:
            return rescore_occlusion(args.rescore.resolve(), tuple(int(v) for v in args.grid.lower().split("x")))
        if args.row:
            return rescore_row(args.rescore.resolve(), args.row)
        print("gate_d02: --rescore takes --occlusion or --row")
        return 2
    if args.list:
        for row in ORDER:
            spec = ROWS[row]
            print(f"{row} (sitting {spec['sitting']}, {spec['state']}, {spec['panes']} pane(s)): {spec['views']}\n"
                  f"  python -B renderer/shell/gate_d02.py --row {row} --out work/gate-d02/{row.lower()}")
        return 0
    import time
    out = (args.out or ROOT / "work" / "gate-d02" / f"{(args.row or 'occlusion').lower()}-{time.strftime('%Y%m%dT%H%M%S')}").resolve()
    if out.exists():
        print(f"gate_d02: {out.name} exists; a run folder must be new")
        return 2
    out.parent.mkdir(parents=True, exist_ok=True)
    try:
        if args.occlusion:
            columns, rows = (int(v) for v in args.grid.lower().split("x"))
            region = tuple(float(v) for v in args.region.split(","))
            if len(region) != 4:
                raise ValueError("--region takes x0,y0,x1,y1")
            return run_occlusion(out, args.state or "deep-2", args.build, (columns, rows), region,
                                 resolution=args.resolution, foreground=args.foreground)
        return run_row(args.row, out, args.seconds, args.warmup, args.state, args.build, args.resolution,
                       foreground=args.foreground)
    except (ValueError, OSError) as error:
        print(f"gate_d02: {error}")
        return 2


if __name__ == "__main__":
    sys.exit(main())
