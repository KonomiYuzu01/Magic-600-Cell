"""One ADR-D02 gate row on the PresentMon route: three cold runs judged against the unchanged renderer gate.

    python -B tools/perf/d02/presentmon_gate.py --row ID RUN_DIR [RUN_DIR ...] [--out RECORD.json] [--synthetic]

R5 (docs/architecture/1.0/renderer/ADR-R01-R5-jumble-rows.md, section 4) says what every rerun of ADR-D02's gate rows
needs: frame times from PresentMon (the time between the core chain's presents), several minutes per run and three
cold runs per row, the gate's conditions recorded with each run, a build that carries Astra round 1's fixes with the
build identity in every record, and the gate's workload in the row. tools/perf/d02/presentmon_run.py runs a row that
way; this tool scores its run folders, and it scores them again from their files at any time.

Each run folder holds:
- `events.jsonl`: the shell's event log (magic600-c9-shell-events-v1); its run row gives the run id, the build
  identity, the QPC frequency, the shell's process id and the core's composition swap chain;
- `presentmon.csv`: PresentMon 2.6 with `--v1_metrics --qpc_time` (tools/perf/c9/presentmon_capture.py's command);
- `gate-vram.jsonl`: the shell's dedicated GPU memory, sampled from outside (renderer/shell/gate_d02.py's GpuMemory);
- `d02-screen.jsonl`: the player's dumps (their `camera_turns`);
- `startup.jsonl`: renderer/shell/launch.py's run row with the cold flags;
- `pm-conditions.json` and `clocks.csv`: presentmon_run.py's record of the run's conditions and its clock log.

The window: the last `window` seconds before the core's last confirmed presentation (as tools/perf/d02/gate_row.py
places it). The run must have presented for at least warm-up plus window seconds.
- Frame times: PresentMon's msBetweenPresents of the rows of the shell's process and the core's swap chain whose
  QPCTime lies in the window. The first of them spans the window's start, so a stall across the start is counted
  (Astra round 1, D02-14). The capture must cover the window (its first and last kept present within 0.5 s of the
  edges) without missing rows (renderer_gate.py's rule: no step between kept presents longer than the later frame's
  own interval plus 1 % and 1 ms). PresentMon marks every present of the core's composition chain Dropped (C9, 20
  November 2026), so the Dropped and display columns are not read.
- Cross-check: the intervals between the core's own confirmed presentations (`presented` rows, display_qpc) ending in
  the window, with their rate and p99 beside PresentMon's. It is reported, never a pass or a fail; a rate more than 1 %
  apart reads `cross_check=differs`.
- Workload checks: every frame row in the window draws the row's panes; a sweeping row commits at least one twist in
  the window (key rows with a frame); a turning row has a camera_turn step in that window.
  A row with the contact tint (G1, G9, G8, RPI79) or a held
  simulation (G8, RPI79) applies renderer/shell/gate_d02.py's checks (the fix round's read, R-G2): the tint held in the
  dumps, the tint drawn at every head the sweeps adopt in the window (R5 row 4), and the simulation's matrix in the core.
  ADR-D03's rows (D11, D24, D13) apply gate_d02.py's d03_problems: the preview ready on the row's side, or the pan's
  steps with no camera turn and Global's zoom held.
- VRAM: the peak of the samples in the window, in GiB. A run without an in-window reading is invalid: a row without
  one does not pass (Astra round 1, D02-15).
- Conditions: on mains at the start and the end (read only then: a run unplugged and plugged in again between them
  reads as on mains, so the sitting keeps the charger in; the fix round's read, R-G3); the shell's GPU memory on the
  discrete adapter (the hardware adapter with the most dedicated memory); a driver version; the window at the display's native size, with its refresh rate;
  frame generation declared off; the overclock declared off with a clock log whose memory clock never reads above
  the stock maximum; no GPU driver event during the run; the run cold (launch.py's flags, at least 20 s after the
  previous product exit); the run exited 0 with no mismatch; the capture complete; one build identity in the run row
  and launch.json. Vertical sync is read from the capture (SyncInterval, PresentMode, AllowsTearing) and recorded.

The window and the warm-up are the gate's (192 s, 12 s), or the short trace's for a dry run, whatever the conditions
record says; a recorded window shorter than the gate's is named (the fix round's read, R-G4).

A row is judged on its own runs, at most three (the fix round's read, R-G1): a folder or a run id given twice, more
than three folders, or an invalid run makes the row invalid; no run is left out so that the others pass.

Verdict (the gate as written; renderer_gate.py's rule): met only if at least three valid runs of one build each meet
an average of at least 30 fps, a p99 of at most 33.3 ms and a peak VRAM of at most 7.0 GiB, and their pooled frames
meet the rate and the p99 as well. The p99 bar is applied as gate_row.py applies the owner's reading of 27 November
2026 (33.3 ms is 1/30 s, so two 60 Hz refreshes pass: docs/wiki/decisions/owner-decisions-2026-11-27-gate-reading.md):
at most 33.4 ms; the record also says whether the literal 33.3 ms holds. A short trace (presentmon_run.py
--short-trace) or a run at another state than the row's (--state) is a dry run: its record reads insufficient, never
met. The record is tools/perf/c9/evidence.py's
(magic600-c9-measure-record-v1); exit codes as there: 0 met, 1 not written, 2 usage, 3 not met or insufficient,
4 invalid, 5 synthetic.
"""
from __future__ import annotations

import argparse
import csv
import json
import math
import sys
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / 'c9'))
sys.path.insert(0, str(HERE.parent))
sys.path.insert(0, str(HERE))
import evidence  # noqa: E402
import gate_conditions  # noqa: E402
from b412_summary import RunError, csv_integer, csv_interval, nearest_rank  # noqa: E402
from renderer_gate import CAPTURE_COLUMNS, EDGE_S, GAP_SLACK_MS  # noqa: E402
from ui_skew import chain_key  # noqa: E402

FORMAT = 'magic600-d02-pm-row-v1'
CONDITIONS = 'pm-conditions.json'
CONDITIONS_FORMAT = 'magic600-d02-pm-conditions-v1'
CLOCKS = 'clocks.csv'
EVENTS, CAPTURE, VRAM, SCREEN, STARTUP, LAUNCH = ('events.jsonl', 'presentmon.csv', 'gate-vram.jsonl',
                                                  'd02-screen.jsonl', 'startup.jsonl', 'launch.json')
FPS_MIN = 30.0
P99_MAX_MS = 33.4          # the owner's reading of the 33.3 ms bar (gate_row.py's value)
P99_LITERAL_MS = 33.3
VRAM_MAX_GIB = 7.0
GIB = 1 << 30
RUNS_MIN = 3
PAUSE_S = 20               # launch.py's cold pause since the previous product exit
CROSS_CHECK_TOLERANCE = 0.01
# The gate trace (R5 section 4, item 2; tools/perf/c9/runbook.py's 192 s per cold run): 12 s of warm-up and a 180 s
# window, renderer_gate.py's interval. The short trace is a dry run only.
TRACE_S, WARMUP_S = 192.0, 12.0
SHORT_TRACE_S, SHORT_WARMUP_S = 30.0, 10.0
SIMULATION = {'M600_D02_CORE_SIMULATION': '1'}
# The rows this route runs. state, panes and sweeps match renderer/shell/gate_d02.py's ROWS for the rows it shares;
# `turns`: the script turns the camera during the motion (drag steps in Global); `tint` and `simulation`: the tint
# mode and the held simulation the script selects, checked as gate_d02.py checks them; `env`: added to the shell's
# environment; `r5`: the R5 rows the run covers; `d02`: one of the D02 reruns. Every row but RPI79, the heaviest, runs
# at wj-ia-300 since 27 December 2026 (owner: a short gate state, docs/progress/1.0/k2-plan.md).
ROWS = {
    'G1': {'script': 'gate-g1', 'state': 'wj-ia-300', 'panes': 1, 'sweeps': True, 'turns': False, 'r5': (4,),
           'd02': True, 'tint': 'contact',
           'views': 'Local hidden, Global with the contact-class tint, twist sweeps repeating'},
    'G9': {'script': 'gate-g9', 'state': 'wj-ia-300', 'panes': 2, 'sweeps': True, 'turns': False, 'r5': (4,),
           'd02': True, 'tint': 'contact', 'views': "G1's script with Local shown"},
    'G8': {'script': 'gate-g8', 'state': 'wj-ia-300', 'panes': 2, 'sweeps': True, 'turns': False, 'r5': (4,),
           'd02': True, 'tint': 'contact', 'simulation': 'deutan', 'env': SIMULATION,
           'views': "the simulation matrix held (B14's view style) on G9's two views, the core's matrix on"},
    'G3': {'script': 'gate-g3', 'state': 'wj-ia-300', 'panes': 2, 'sweeps': False, 'turns': False, 'r5': (),
           'd02': True, 'views': 'two views, the blocked grip with the most recorded certificate points, count only'},
    'G4': {'script': 'gate-g4', 'state': 'wj-ia-300', 'panes': 2, 'sweeps': True, 'turns': False, 'r5': (2,),
           'd02': False, 'views': 'Global chain, Local slice, twists of the named cap'},
    'G6': {'script': 'gate-g6', 'state': 'wj-ia-300', 'panes': 2, 'sweeps': True, 'turns': False, 'r5': (1,),
           'd02': False, 'views': 'Global ring sheet, Local chain carrying the sweeps'},
    'G5S': {'script': 'gate-g5s', 'state': 'wj-ia-300', 'panes': 2, 'sweeps': True, 'turns': True, 'r5': (2,),
            'd02': False, 'views': 'Global chain, Local raw view, twists of the named cap swept, the camera turning'},
    'G10S': {'script': 'gate-g10s', 'state': 'wj-ia-300', 'panes': 3, 'sweeps': True, 'turns': True, 'r5': (2,),
             'd02': False, 'views': 'Global chain, Local slice with the split held, twists swept, the camera turning'},
    'G11S': {'script': 'gate-g11s', 'state': 'wj-ia-300', 'panes': 3, 'sweeps': True, 'turns': False, 'r5': (1, 2),
             'd02': False, 'views': 'Global ring sheet, Local raw view with the antipode, twists swept'},
    'G7T': {'script': 'gate-g7t', 'state': 'wj-ia-300', 'panes': 2, 'sweeps': True, 'turns': True, 'r5': (3,),
            'd02': False, 'views': 'Global Hopf rings turning with the camera, Local chain carrying the sweeps'},
    'RPI79': {'script': 'gate-rpi79', 'state': 'deep-2', 'panes': 3, 'sweeps': True, 'turns': True, 'r5': (1, 2, 3, 4),
              'd02': False, 'tint': 'contact', 'simulation': 'deutan', 'env': SIMULATION,
              'views': ('the advertised combination in one run (RPI.79): Global Hopf rings turning with the camera, '
                        'Local raw view with the antipode, the contact-class tint, the simulation matrix held, '
                        'twists swept')},
    # ADR-D03's gate rows (renderer/shell/gate_d02.py's D11, D24 and D13; ADR-D03 section 9 owes the four-pane row on
    # this route, three cold runs): `d03`, `preview`, `pan` and `zoom` as there, checked by gate_d02.d03_problems.
    'D11': {'script': 'gate-d11', 'state': 'wj-ia-300', 'panes': 3, 'sweeps': False, 'turns': True, 'r5': (),
            'd02': False, 'd03': 'GS 11', 'preview': 'After',
            'views': 'the full chrome, two views and the preview view (its After side), Global turning with the camera'},
    'D24': {'script': 'gate-d24', 'state': 'wj-ia-300', 'panes': 4, 'sweeps': False, 'turns': True, 'r5': (),
            'd02': False, 'd03': '12.6 row 24', 'preview': 'Both',
            'views': ("the full chrome, two views and the preview view's Before and After: four panes, Global turning "
                      'with the camera')},
    'D13': {'script': 'gate-d13', 'state': 'wj-ia-300', 'panes': 2, 'sweeps': False, 'turns': False, 'r5': (),
            'd02': False, 'd03': '12.6 row 13', 'pan': True, 'zoom': 16.0,
            'views': 'the full chrome and two views, Global zoomed to 16 times and panned by Ctrl+left drags'},
}
BAR = {'text': ('The renderer selection gate (docs/wiki/decisions/renderer-candidates.md; RPI.60, RPI.79): an average '
                'of at least 30 fps and a 99th-percentile frame time of at most 33.3 ms, from PresentMon, each scene '
                'running for several minutes and repeated three times, at native resolution with no frame generation, '
                'peak VRAM at most about 7 GB.'),
       'rule': ('PresentMon msBetweenPresents of the core swap chain over the last 180 s of a 192 s trace; nearest-rank '
                'p99; met only if at least three valid cold runs of one build and their pooled frames meet fps >= 30 '
                'and p99 <= 33.4 ms (the owner reading of 33.3 ms as two 60 Hz refreshes), every run with an '
                'in-window VRAM peak <= 7.0 GiB and the conditions of R5 section 4 recorded and met'),
       'limit_fps': FPS_MIN, 'limit_p99_ms': P99_MAX_MS, 'limit_vram_gib': VRAM_MAX_GIB, 'runs_min': RUNS_MIN,
       'source': ['renderer-candidates', 'RPI.60', 'RPI.79', 'ADR-R01 R5 section 4',
                  'owner decision 2026-11-27 (gate reading)', 'owner decision 2026-11-20 (LP3 exit, item 9)']}
DRAFTS = ['window = the last 180 s before the last confirmed presentation (gate_row.py)',
          'discrete GPU = the hardware adapter with the most dedicated video memory',
          'overclock check = no memory clock reading above the GPU\'s stock value (gate_conditions.STOCK_MEMORY_MHZ)',
          'cross-check tolerance 1 % in rate, reported only']


def read_jsonl(path):
    """The rows of a JSONL file; RunError when it is missing or not JSON."""
    try:
        text = Path(path).read_text(encoding='utf-8')
    except OSError:
        raise RunError('missing-file') from None
    try:
        return [json.loads(line) for line in text.splitlines() if line.strip()]
    except ValueError:
        raise RunError('bad-json') from None


def read_json(path):
    try:
        return json.loads(Path(path).read_text(encoding='utf-8'))
    except OSError:
        return None
    except ValueError:
        raise RunError('bad-json') from None


def run_row(rows):
    """The event log's run row: run id, build identity, QPC frequency, process id and the core's swap chain."""
    runs = [row for row in rows if isinstance(row, dict) and row.get('t') == 'run']
    if len(runs) != 1:
        raise RunError('bad-header')
    head = runs[0]
    if not (type(head.get('qpc_frequency')) is int and head['qpc_frequency'] > 0):
        raise RunError('bad-header')
    if not (type(head.get('process_id')) is int and head['process_id'] > 0):
        raise RunError('missing-process-id')
    return head


def confirmed(rows):
    """The core's confirmed presentations (display_qpc), sorted."""
    times = sorted(row['display_qpc'] for row in rows if row.get('t') == 'presented'
                   and type(row.get('display_qpc')) is int and row['display_qpc'] > 0)
    if len(times) < 2:
        raise RunError('too-few-presentations')
    return times


def window_bounds(times, frequency, window_s, warmup_s):
    """(start, end) of the window on the QPC clock, or RunError when the run presented too briefly."""
    if (times[-1] - times[0]) / frequency + 1e-9 < window_s + warmup_s:
        raise RunError('run-too-short')
    end = times[-1]
    return end - round(window_s * frequency), end


def statistics(intervals):
    total = math.fsum(intervals)
    if not intervals or total <= 0:
        return None
    return {'n': len(intervals), 'fps': len(intervals) * 1000 / total, 'p99_ms': nearest_rank(intervals, 99),
            'max_ms': max(intervals)}


def core_intervals(times, start, end, frequency):
    """The confirmed-presentation intervals that end in (start, end], the one across the start included."""
    return [(after - before) * 1000 / frequency for before, after in zip(times, times[1:]) if start < after <= end]


def read_capture(path, process_id, swap_chain, start, end, frequency):
    """PresentMon's presents of the core chain in [start, end]: (frame times in ms, present ticks, sync facts, reasons)."""
    columns = CAPTURE_COLUMNS
    kept, sync = [], {'sync_interval': Counter(), 'present_mode': Counter(), 'allows_tearing': Counter()}
    chain = chain_key(swap_chain)
    try:
        with Path(path).open(encoding='utf-8-sig', newline='') as stream:
            reader = csv.DictReader(stream, strict=True)
            header = reader.fieldnames or []
            if not all(columns[key] in header for key in ('process', 'swap_chain', 'time', 'frame_interval')):
                raise RunError('presentmon-missing-column')
            for row in reader:
                if csv_integer(row.get(columns['process'])) != process_id:
                    continue
                if chain_key(row.get(columns['swap_chain'])) != chain:
                    continue
                ticks = csv_integer(row.get(columns['time']))
                if not start <= ticks <= end:
                    continue
                kept.append((ticks, csv_interval(row.get(columns['frame_interval']))))
                for key, column in (('sync_interval', 'SyncInterval'), ('present_mode', 'PresentMode'),
                                    ('allows_tearing', 'AllowsTearing')):
                    if column in header:
                        sync[key][(row.get(column) or '').strip()] += 1
    except OSError:
        raise RunError('missing-file') from None
    except (csv.Error, UnicodeError):
        raise RunError('bad-field') from None
    reasons = []
    if not kept:
        return [], [], {}, ['presentmon-no-rows']
    kept.sort()
    edge = EDGE_S * frequency
    if kept[0][0] > start + edge or kept[-1][0] < end - edge:
        reasons.append('capture-not-covered')
    to_ms = 1000 / frequency
    if any((after - before) * to_ms > interval * 1.01 + GAP_SLACK_MS
           for (before, _), (after, interval) in zip(kept, kept[1:])):
        reasons.append('presentmon-rows-missing')
    facts = {key: dict(sorted(counter.items())) for key, counter in sync.items() if counter}
    return [interval for _, interval in kept], [ticks for ticks, _ in kept], facts, reasons


def workload(rows, spec, start, end, dumps):
    """The workload in the window: pane counts, committed twists, camera turns; and the reasons it is not the row's."""
    frames = [row for row in rows if row.get('t') == 'frame' and type(row.get('qpc')) is int and start <= row['qpc'] <= end]
    counts = Counter(str(row.get('panes') or 1) for row in frames)
    twists = sum(1 for row in rows if row.get('t') == 'key' and row.get('frame_id') is not None
                 and type(row.get('qpc')) is int and start <= row['qpc'] <= end)
    turns = None
    if spec['turns']:
        turns = sum(1 for row in rows if row.get('t') == 'steps' and row.get('what') == 'camera_turn'
                    and type(row.get('qpc')) is int and start <= row['qpc'] <= end)
    elif dumps is not None and len(dumps) >= 2:
        before, last = dumps[-2].get('camera_turns'), dumps[-1].get('camera_turns')
        if type(before) is int and type(last) is int:
            turns = last - before
    reasons = []
    if not frames:
        reasons.append('no-frames-in-window')
    elif set(counts) != {str(spec['panes'])}:
        reasons.append('panes-not-the-rows')
    if spec['sweeps'] and twists == 0:
        reasons.append('no-twist-in-window')
    if spec['turns'] and not (turns or 0) > 0:
        reasons.append('camera-did-not-turn')
    return {'frames': len(frames), 'pane_counts': dict(sorted(counts.items())), 'committed_twists': twists,
            'camera_turns_in_motion': turns, 'held_frames': sum(1 for row in frames if row.get('held'))}, reasons


def tint_checks(rows, spec, start, end, dumps):
    """renderer/shell/gate_d02.py's tint, adoption and simulation checks for a row that names a tint or a simulation
    (the fix round's read, R-G2): ({held, adopted, simulation: their problems}, reasons), or (None, []) for other rows."""
    if not spec.get('tint') and not spec.get('simulation'):
        return None, []
    shell = str(HERE.parents[2] / 'renderer' / 'shell')
    if shell not in sys.path:
        sys.path.insert(0, shell)
    import gate_d02
    dumps = dumps or []
    found = {'held': gate_d02.tint_problems(dumps, spec['script'], spec),
             'adopted': gate_d02.adoption_problems(rows, spec['script'], start, end, spec) if spec['sweeps'] else [],
             'simulation': gate_d02.simulation_problems(dumps, spec['script'], spec)}
    names = {'held': 'tint-not-held', 'adopted': 'tint-not-drawn-at-heads', 'simulation': 'simulation-not-in-core'}
    return found, [names[key] for key, problems in found.items() if problems]


def d03_checks(spec, dumps):
    """renderer/shell/gate_d02.py's check of an ADR-D03 row's workload (the preview on its side, the pan with no turn
    and the zoom held): (its problems, reasons), or (None, []) for other rows."""
    if not spec.get('d03'):
        return None, []
    shell = str(HERE.parents[2] / 'renderer' / 'shell')
    if shell not in sys.path:
        sys.path.insert(0, shell)
    import gate_d02
    problems = gate_d02.d03_problems(dumps or [], spec['script'], spec)
    return problems, ['d03-workload-not-the-rows'] if problems else []


def vram(samples, start, end):
    """The in-window and whole-run peaks (GiB) and the adapter the peak samples name."""
    inside = [s for s in samples if type(s.get('qpc')) is int and type(s.get('dedicated_bytes')) is int
              and start <= s['qpc'] <= end]
    whole = [s['dedicated_bytes'] for s in samples if type(s.get('dedicated_bytes')) is int]
    luids = Counter(s.get('luid') for s in inside if isinstance(s.get('luid'), str))
    return {'samples_in_window': len(inside),
            'peak_gib': max(s['dedicated_bytes'] for s in inside) / GIB if inside else None,
            'peak_gib_whole_run': max(whole) / GIB if whole else None,
            'luid': luids.most_common(1)[0][0] if luids else None}


def cold_reasons(startup):
    """launch.py's cold flags: a new process, no product process at launch, a fresh session copy, the pause kept."""
    if startup is None:
        return ['not-cold-unrecorded']
    heads = [row for row in startup if row.get('t') == 'run']
    cold = heads[0].get('cold') if heads else None
    if not isinstance(cold, dict):
        return ['not-cold-unrecorded']
    gap = cold.get('seconds_since_previous_exit')
    if not (cold.get('new_process') is True and cold.get('no_product_process_at_launch') is True
            and cold.get('fresh_session_copy') is True and (gap is None or (isinstance(gap, (int, float))
                                                                             and gap >= PAUSE_S))):
        return ['not-cold']
    return []


def condition_reasons(conditions, clocks, vram_luid, capture_facts):
    """Why the recorded conditions do not make the run gate evidence (empty when they do), and what they record."""
    if not isinstance(conditions, dict) or conditions.get('format') != CONDITIONS_FORMAT:
        return ['conditions-missing'], {}
    reasons = set()
    start, finish = conditions.get('start') or {}, conditions.get('end') or {}
    sources = [((moment.get('power') or {}).get('source')) for moment in (start, finish)]
    if any(source is None for source in sources):
        reasons.add('power-unrecorded')
    elif any(source != 'mains' for source in sources):
        reasons.add('not-on-mains')
    for moment in (start, finish):
        mode = (moment.get('power') or {}).get('mode')
        if not isinstance(mode, dict) or not isinstance(mode.get('guid'), str) or not mode['guid'].strip():
            reasons.add('power-mode-unrecorded')
    if (not all(capture_facts.get(key) for key in ('sync_interval', 'present_mode', 'allows_tearing'))
            or any(not value.isdecimal() for value in capture_facts['sync_interval'])
            or any(value not in ('0', '1') for value in capture_facts['allows_tearing'])
            or any(value.casefold() in ('', 'na', 'n/a', 'unknown') for value in capture_facts['present_mode'])):
        reasons.add('vsync-unrecorded')
    listed = ((start.get('gpu') or {}).get('adapters'))
    discrete = gate_conditions.discrete_adapter(listed)
    if discrete is None or vram_luid is None:
        reasons.add('gpu-unconfirmed')
    elif discrete['luid'].casefold() != vram_luid.casefold():
        reasons.add('not-discrete-gpu')
    gpus = (start.get('driver') or {}).get('gpus') or []
    if not any(gpu.get('driver_version') for gpu in gpus):
        reasons.add('driver-unrecorded')
    shown = start.get('display') or {}
    if not all(type(shown.get(key)) is int and shown[key] > 0 for key in ('width', 'height', 'refresh_hz')):
        reasons.add('display-unrecorded')
    elif (conditions.get('window') or {}).get('resolution') != f"{shown['width']}x{shown['height']}":
        reasons.add('not-native-resolution')
    declared = conditions.get('declared') or {}
    if declared.get('frame_generation') is not False:
        reasons.add('frame-generation-not-declared-off')
    if declared.get('overclock') != 'off':
        reasons.add('overclock-not-declared-off')
    if not clocks or not clocks.get('samples'):
        reasons.add('clock-log-missing')
    elif clocks.get('above_stock'):
        reasons.add('clock-log-above-stock')
    elif clocks.get('stock_unknown'):
        reasons.add('clock-log-stock-unknown')
    elif (clocks.get('memory_unrecorded') or not clocks.get('memory_clock_peak_mhz')
          or not clocks.get('memory_clock_max_mhz')):
        reasons.add('clock-log-memory-unrecorded')
    if conditions.get('gpu_events'):
        reasons.add('gpu-driver-event')
    if conditions.get('gpu_events_unread'):
        reasons.add('gpu-events-unread')
    run = conditions.get('run') or {}
    if run.get('code') != 0 or run.get('mismatches'):
        reasons.add('run-failed')
    if not (conditions.get('capture') or {}).get('complete'):
        reasons.add('capture-incomplete')
    recorded = {'power': {'start': start.get('power'), 'end': finish.get('power')},
                'gpu': {'discrete': None if discrete is None else {k: discrete.get(k) for k in
                                                                   ('name', 'vendor_id', 'luid')},
                        'shell_luid': vram_luid,
                        'drivers': [{'name': g.get('name'), 'driver_version': g.get('driver_version')} for g in gpus]},
                'display': {'mode': shown, 'window': conditions.get('window')},
                'vsync': capture_facts, 'declared': declared, 'clock_log': clocks,
                'gpu_events': conditions.get('gpu_events') or []}
    return sorted(reasons), recorded


def score_run(directory, spec):
    """One run folder's numbers, conditions and validity (reasons empty when it is a valid run)."""
    directory = Path(directory)
    result = {'folder': directory.name, 'reasons': [], '_path': str(directory.resolve())}
    reasons = set()
    try:
        rows = read_jsonl(directory / EVENTS)
        head = run_row(rows)
        result['run_id'] = head.get('run_id')
        frequency = head['qpc_frequency']
        conditions = read_json(directory / CONDITIONS)
        if not isinstance(conditions, dict):
            raise RunError('conditions-missing')
        row = conditions.get('row')
        if not isinstance(row, str) or ROWS.get(row) != spec:
            reasons.add('row-mismatch')
        if conditions.get('script') != spec['script']:
            reasons.add('script-mismatch')
        # A declared --state dry run is a valid run of another state: judge() holds its row insufficient, never met.
        if conditions.get('state') != spec['state'] and conditions.get('state_overridden') is not True:
            reasons.add('state-mismatch')
        trace = (conditions or {}).get('trace') or {}
        short = trace.get('short') is True
        # The gate's window and warm-up, or the short trace's; the record names the trace but never moves the window.
        window_s, warmup_s = ((SHORT_TRACE_S - SHORT_WARMUP_S, SHORT_WARMUP_S) if short
                              else (TRACE_S - WARMUP_S, WARMUP_S))
        recorded = trace.get('window')
        if not short and isinstance(recorded, (int, float)) and recorded + 1e-9 < TRACE_S - WARMUP_S:
            reasons.add('window-shorter-than-gate')
        times = confirmed(rows)
        start, end = window_bounds(times, frequency, window_s, warmup_s)
    except RunError as error:
        result['reasons'] = sorted(reasons | {str(error)})
        return result
    result.update(run_id=head.get('run_id'), build_identity=head.get('build_identity'),
                  synthetic=head.get('synthetic') is True, window_s=window_s, warmup_s=warmup_s,
                  short_trace=short, state_overridden=(conditions or {}).get('state_overridden') is True)
    try:
        launch = read_json(directory / LAUNCH)
    except RunError:
        launch = {}
    if not (isinstance(head.get('build_identity'), str) and head['build_identity'].strip()):
        reasons.add('missing-build-identity')
    elif not isinstance(launch, dict):
        reasons.add('launch-record-missing')
    elif launch.get('build_identity') != head['build_identity']:
        reasons.add('build-identity-differs')
    if not (isinstance(head.get('run_id'), str) and head['run_id'].strip()):
        reasons.add('missing-run-id')
    if not isinstance(head.get('swap_chain'), str) or not head['swap_chain'].strip():
        reasons.add('core-swap-chain-unknown')
        frame_times, facts = [], {}
    else:
        try:
            frame_times, _, facts, capture_reasons = read_capture(directory / CAPTURE, head['process_id'],
                                                                  head['swap_chain'], start, end, frequency)
            reasons.update(capture_reasons)
        except RunError as error:
            frame_times, facts = [], {}
            reasons.add(f'presentmon-{error}' if not str(error).startswith('presentmon') else str(error))
    result['presentmon'] = statistics(frame_times)
    core = statistics(core_intervals(times, start, end, frequency))
    result['core'] = core
    if result['presentmon'] and core:
        apart = abs(result['presentmon']['fps'] - core['fps']) / result['presentmon']['fps']
        result['cross_check'] = {'agrees': apart <= CROSS_CHECK_TOLERANCE, 'rate_apart': apart,
                                 'presents': result['presentmon']['n'], 'confirmed': core['n']}
    try:
        dumps = read_jsonl(directory / SCREEN)
    except RunError:
        dumps = None
    result['workload'], workload_reasons = workload(rows, spec, start, end, dumps)
    reasons.update(workload_reasons)
    tint, tint_reasons = tint_checks(rows, spec, start, end, dumps)
    if tint is not None:
        result['tint'] = tint
        reasons.update(tint_reasons)
    d03, d03_reasons = d03_checks(spec, dumps)
    if d03 is not None:
        result['d03'] = d03
        reasons.update(d03_reasons)
    try:
        samples = read_jsonl(directory / VRAM)
    except RunError:
        samples = []
    result['vram'] = vram(samples, start, end)
    if result['vram']['peak_gib'] is None:
        reasons.add('vram-not-measured')
    try:
        startup = read_jsonl(directory / STARTUP)
    except RunError:
        startup = None
    reasons.update(cold_reasons(startup))
    clocks = gate_conditions.summarize_clocks(directory / CLOCKS) if (directory / CLOCKS).is_file() else None
    condition_problems, result['conditions'] = condition_reasons(conditions, clocks, result['vram']['luid'], facts)
    reasons.update(condition_problems)
    pm = result['presentmon']
    if pm is not None:
        result['met'] = (pm['fps'] >= FPS_MIN and pm['p99_ms'] <= P99_MAX_MS
                         and result['vram']['peak_gib'] is not None and result['vram']['peak_gib'] <= VRAM_MAX_GIB)
        result['p99_literal_met'] = pm['p99_ms'] <= P99_LITERAL_MS
    elif not reasons:
        reasons.add('presentmon-no-rows')
    result['reasons'] = sorted(reasons)
    result['_frame_times'] = frame_times
    return result


def judge(runs):
    """The row's verdict, reasons and pooled numbers (renderer_gate.py's rule). The row is judged on its own runs, at
    most RUNS_MIN of them, each given once and each valid (the fix round's read, R-G1)."""
    paths = [run.get('_path') for run in runs if run.get('_path')]
    ids = [run.get('run_id') for run in runs if isinstance(run.get('run_id'), str) and run['run_id'].strip()]
    refused = set()
    if len(set(paths)) != len(paths) or len(set(ids)) != len(ids):
        refused.add('duplicate-run')
    if len(runs) > RUNS_MIN:
        refused.add('too-many-runs')
    if refused:
        return 'invalid', sorted(refused), None
    if any(run['reasons'] for run in runs):
        return 'invalid', ['invalid-run'], None
    valid = list(runs)
    reasons = set()
    if any(run.get('short_trace') for run in runs):
        reasons.add('short-trace')
    if any(run.get('state_overridden') for run in runs):
        reasons.add('state-overridden')
    dry = bool(reasons)
    if not valid:
        return 'invalid', sorted(reasons | {'no-valid-run'}), None
    builds = {run['build_identity'] for run in valid}
    if len(builds) != 1:
        return 'invalid', sorted(reasons | {'mixed-builds'}), None
    pooled = statistics([value for run in valid for value in run['_frame_times']])
    pooled_met = pooled is not None and pooled['fps'] >= FPS_MIN and pooled['p99_ms'] <= P99_MAX_MS
    if not all(run.get('met') for run in valid) or not pooled_met:
        return 'not-met', sorted(reasons | {'bar-not-met'}), pooled
    if len(valid) < RUNS_MIN:
        return 'insufficient', sorted(reasons | {'insufficient-runs'}), pooled
    if dry:
        return 'insufficient', sorted(reasons), pooled
    return 'met', sorted(reasons), pooled


def line(row, verdict, runs, pooled):
    valid = sum(1 for run in runs if not run['reasons'])
    peaks = [run['vram']['peak_gib'] for run in runs if not run['reasons'] and run.get('vram')]
    fps = 'none' if pooled is None else f"{pooled['fps']:.2f}"
    p99 = 'none' if pooled is None else f"{pooled['p99_ms']:.2f}"
    vram_text = f'{max(peaks):.2f}' if peaks else 'none'
    return f'D02_PM_GATE row={row} runs={valid}/{len(runs)} fps_avg={fps} p99_ms={p99} vram_gb={vram_text} verdict={verdict}'


def run_line(run):
    pm, core, check = run.get('presentmon'), run.get('core'), run.get('cross_check')
    numbers = (f"fps_avg={pm['fps']:.2f} p99_ms={pm['p99_ms']:.2f}" if pm else 'fps_avg=none p99_ms=none')
    peak = (run.get('vram') or {}).get('peak_gib')
    core_text = f" core_fps={core['fps']:.2f} core_p99_ms={core['p99_ms']:.2f}" if core else ''
    check_text = '' if check is None else f" cross_check={'agrees' if check['agrees'] else 'differs'}"
    reasons = ','.join(run['reasons']) or 'none'
    return (f"  run {run.get('run_id') or run['folder']}: {numbers} vram_gb={'none' if peak is None else f'{peak:.2f}'}"
            f"{core_text}{check_text} valid={'true' if not run['reasons'] else 'false'} reasons={reasons}")


def build(row, directories, argv, synthetic_flag=False):
    """The row's evidence record from its run folders."""
    spec = ROWS[row]
    runs = [score_run(directory, spec) for directory in directories]
    verdict, reasons, pooled = judge(runs)
    builds = {run.get('build_identity') for run in runs if not run['reasons']}
    inputs = []
    for index, directory in enumerate(directories, 1):
        for name in (EVENTS, CAPTURE, VRAM, SCREEN, STARTUP, CONDITIONS, CLOCKS):
            if (Path(directory) / name).is_file():
                inputs.append(evidence.file_entry(f'run-{index}:{Path(name).stem}', Path(directory) / name))
    paths = [Path(directory) / EVENTS for directory in directories]
    synthetic = evidence.is_synthetic(paths, [run.get('synthetic') for run in runs], synthetic_flag)
    public_runs = [{key: value for key, value in run.items() if not key.startswith('_')} for run in runs]
    result = {'format': FORMAT, 'row': row, 'views': spec['views'], 'script': spec['script'], 'state': spec['state'],
              'r5_rows': list(spec['r5']), 'runs': public_runs, 'pooled': pooled,
              'line': line(row, verdict, runs, pooled)}
    if row == 'G3':
        shell = str(HERE.parents[2] / 'renderer' / 'shell')
        if shell not in sys.path:
            sys.path.insert(0, shell)
        import gate_d02
        result['count_only'] = gate_d02.ROWS[row]['count_only']
    record = evidence.make_record(
        f'ADR-D02 gate row {row} (PresentMon route)', 'performance', synthetic=synthetic,
        build_identity=next(iter(builds)) if len(builds) == 1 else None, inputs=inputs,
        tools=evidence.tool_versions(__file__, helpers=('c9/ui_skew.py', 'renderer_gate.py', 'd02/gate_conditions.py')),
        command=evidence.portable_command(__file__, argv), bar=BAR, result=result, verdict=verdict, reasons=reasons,
        drafts=DRAFTS)
    return record, runs


def main(argv=None, out=print):
    argv = sys.argv[1:] if argv is None else argv
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('--row', required=True, choices=sorted(ROWS), help='the gate row')
    parser.add_argument('runs', nargs='+', type=Path, help='the row\'s run folders')
    parser.add_argument('--out', type=Path, help='write the record here (a new file)')
    parser.add_argument('--synthetic', action='store_true', help='the inputs are synthetic fixtures')
    args = parser.parse_args(argv)
    record, runs = build(args.row, args.runs, argv, args.synthetic)
    out(record['result']['line'])
    for run in runs:
        out(run_line(run))
    if args.out is not None:
        try:
            evidence.write_record(args.out, record)
        except OSError as error:
            out(f'presentmon_gate: the record was not written: {error}')
            return 1
    evidence.report(record)
    return evidence.exit_code(record)


if __name__ == '__main__':
    sys.exit(main())
