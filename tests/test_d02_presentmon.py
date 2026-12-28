"""ADR-D02's PresentMon route (R5 section 4): tools/perf/d02/presentmon_gate.py, gate_conditions.py and presentmon_run.py,
and the route's gate scripts. Headless and synthetic: no test starts a process but one Python child, a window, a GPU device or a capture.
The PresentMon CSVs carry the header of a real PresentMon 2.6 capture (tests/fixtures/c9_measure/e2-run)."""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

import contextlib
import io
import json
import re
import subprocess
import tempfile
import time
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'tools' / 'perf' / 'd02'))
sys.path.insert(0, str(ROOT / 'renderer' / 'shell'))
import gate_conditions  # noqa: E402
import gate_d02  # noqa: E402
import presentmon_gate  # noqa: E402
import presentmon_run  # noqa: E402

F = 10_000_000
REFRESH_MS = 1000 / 60
BUILD = 'c9-product-0000000000000001'
PID, CHAIN, UI_CHAIN = 4242, '0x00000200AB12CD00', '0x00000200AB12EF00'
DGPU, IGPU = '0x00000000_0x0000D1A2', '0x00000000_0x0000A001'
C9_CAPTURE = ROOT / 'tests' / 'fixtures' / 'c9_measure' / 'e2-run' / 'presentmon.csv'
HEADER = C9_CAPTURE.read_text(encoding='utf-8-sig').splitlines()[0].split(',')
CLOCK_HEADER = ('timestamp, name, driver_version, pstate, clocks.current.graphics [MHz], clocks.current.memory [MHz], '
                'clocks.max.graphics [MHz], clocks.max.memory [MHz], utilization.gpu [%], power.draw [W], '
                'temperature.gpu')
GATE_PAGE = ROOT / 'docs' / 'progress' / '1.0' / 'adr-d02-gate-results.md'


def forbidden(*args, **kwargs):
    raise AssertionError('a test tried to start a process')


def capture_row(qpc, ms, *, process=PID, chain=CHAIN, sync='1'):
    values = dict.fromkeys(HEADER, '0')
    values.update(Application='Godot_v4.7.2-stable_mono_win64.exe', ProcessID=str(process), SwapChainAddress=chain,
                  Runtime='DXGI', SyncInterval=sync, Dropped='1', msBetweenPresents=f'{ms:.4f}',
                  PresentMode='Composed: Flip', msUntilDisplayed='NA', QPCTime=str(qpc))
    return ','.join(values[name] for name in HEADER)


def clock_rows(count=10, memory=8001, memory_max=8001, name='NVIDIA GeForce RTX 4070 Laptop GPU'):
    rows = [CLOCK_HEADER]
    for index in range(count):
        rows.append(f'2026/11/30 20:00:{index * 5:02d}.000, {name}, 566.14, P0, 2175, '
                    f'{memory}, 3105, {memory_max}, 97, 72.40, 68')
    return '\n'.join(rows) + '\n'


def conditions(**changes):
    start = {'utc': '2026-11-30T20:00:00.00Z', 'power': {'source': 'mains', 'battery_percent': 100,
                                                         'mode': {'guid': 'ded574b5-45a0-4f42-8737-46345c09c238',
                                                                  'name': 'best performance'}},
             'display': {'width': 2560, 'height': 1600, 'refresh_hz': 60, 'bits_per_pixel': 32},
             'gpu': {'adapters': [{'name': 'AMD Radeon(TM) Graphics', 'vendor_id': '0x1002', 'luid': IGPU,
                                   'dedicated_video_memory': 512 << 20, 'software': False},
                                  {'name': 'NVIDIA GeForce RTX 4070 Laptop GPU', 'vendor_id': '0x10DE', 'luid': DGPU,
                                   'dedicated_video_memory': 8 << 30, 'software': False},
                                  {'name': 'Microsoft Basic Render Driver', 'vendor_id': '0x1414',
                                   'luid': '0x00000000_0x0000B002', 'dedicated_video_memory': 16 << 30,
                                   'software': True}]},
             'driver': {'gpus': [{'name': 'NVIDIA GeForce RTX 4070 Laptop GPU', 'driver_version': '566.14'}]}}
    record = {'format': presentmon_gate.CONDITIONS_FORMAT, 'row': 'G5S', 'script': 'gate-g5s',
              'state': 'wj-ia-300', 'state_overridden': False,
              'trace': presentmon_run.trace(), 'declared': {'overclock': 'off', 'frame_generation': False},
              'window': {'resolution': '2560x1600', 'source': 'native'}, 'start': start,
              'end': {'utc': '2026-11-30T20:14:00.00Z', 'power': dict(start['power'])},
              'run': {'code': 0, 'mismatches': []}, 'capture': {'complete': True}, 'gpu_events': [],
              'gpu_events_unread': []}
    record.update(changes)
    return record


def write_run(folder, *, seconds=200.0, panes=2, twist_every_s=1.0, turns=30, vram=True, vram_luid=DGPU,
              stall=None, drop_capture=None, capture_from_s=0.0, build=BUILD, chain=CHAIN, cold=None, clocks=None,
              conditions_record=None, synthetic=False, slow_every=None, tint=None, simulation=None, drawn=True,
              row='G5S', turn_at_s=None):
    """A run folder as presentmon_run.py and the product leave it: 60 Hz presents for `seconds`, the core confirming
    each one two refreshes later. `stall` = (time s, ms) puts one long interval there; `drop_capture` = (from s, to s)
    leaves PresentMon rows out; `slow_every` = n makes every n-th interval three refreshes. `tint` = a mode: each twist
    adopts a new head whose tint row the shell writes (`drawn` says whether the per-piece tint was drawn), and the
    dumps show the mode selected and held; `simulation` = a held simulation whose matrix reached the core."""
    folder.mkdir(parents=True)
    rows = [{'t': 'run', 'format': 'magic600-c9-shell-events-v1', 'run_id': folder.name, 'build_identity': build,
             'qpc_frequency': F, 'synthetic': synthetic, 'foreground_throughout': False, 'correctness': 'pass',
             'process_id': PID, 'swap_chain': chain, 'ui_swap_chain': None}]
    capture = [','.join(HEADER)]
    qpc, index, now_ms, next_twist = 50 * F, 0, 0.0, twist_every_s * 1000
    revision, tinted_revision = 302, None
    while now_ms < seconds * 1000:
        interval = REFRESH_MS
        if stall and abs(now_ms - stall[0] * 1000) < REFRESH_MS / 2:
            interval = stall[1]
        if slow_every and index and index % slow_every == 0:
            interval = 3 * REFRESH_MS
        now_ms += interval
        qpc += round(interval * F / 1000)
        index += 1
        frame = {'t': 'frame', 'frame_id': index, 'qpc': qpc - F // 1000}
        if panes > 1:
            frame['panes'] = panes
        if tint:
            frame['engine_revision'] = revision
            if tinted_revision != revision:
                rows.append({'t': 'tint', 'qpc': qpc - F // 800, 'revision': revision, 'mode': tint, 'bound': 'deep-2',
                             'head': f'h{revision}', 'style': f'h{revision}', 'applied_revision': revision, 'drawn': drawn,
                             'tinted': 2400 if drawn else 0, 'global_legend': True, 'local_legend': True})
                tinted_revision = revision
        rows.append(frame)
        rows.append({'t': 'presented', 'frame_id': index, 'device_epoch': 1, 'surface': 1, 'sequence': index,
                     'display_qpc': qpc + round(2 * REFRESH_MS * F / 1000)})
        if twist_every_s and now_ms >= next_twist:
            rows.append({'t': 'key', 'seq': len(rows), 'qpc': qpc - F // 500, 'frame_id': index})
            next_twist += twist_every_s * 1000
            revision += 1
        dropped = drop_capture and drop_capture[0] * 1000 <= now_ms < drop_capture[1] * 1000
        if now_ms >= capture_from_s * 1000 and not dropped:
            capture.append(capture_row(qpc, interval, chain=chain))
            capture.append(capture_row(qpc + 1000, REFRESH_MS, chain=UI_CHAIN))
            capture.append(capture_row(qpc + 2000, REFRESH_MS, process=777))
    end = qpc + round(2 * REFRESH_MS * F / 1000)
    for i in range(turns):
        at = 50 * F + round(turn_at_s * F) if turn_at_s is not None else end - (i + 1) * F // 2
        rows.append({'t': 'steps', 'what': 'camera_turn', 'qpc': at})
    (folder / 'events.jsonl').write_text(''.join(json.dumps(r) + '\n' for r in rows), encoding='utf-8')
    (folder / 'presentmon.csv').write_text('\ufeff' + '\n'.join(capture) + '\n', encoding='utf-8')
    if vram:
        samples = [{'qpc': 50 * F + i * F // 4, 'dedicated_bytes': (300 << 20) + i, 'luid': vram_luid}
                   for i in range(int((end - 50 * F) / (F / 4)) + 1)]
        (folder / 'gate-vram.jsonl').write_text(''.join(json.dumps(s) + '\n' for s in samples), encoding='utf-8')
    dumps = [{'step': 1, 'do': 'start', 'camera_turns': 0}, {'step': 12, 'do': 'wait 1500 ms', 'camera_turns': 0},
             {'step': 900, 'do': 'wait 250 ms', 'camera_turns': turns}]
    if tint or simulation:
        shown = {'mode': tint, 'bound': 'deep-2', 'revision': revision, 'global_legend': 'Contact class',
                 'local_legend': 'Contact class'}
        held = ({'simulating': simulation, 'core_simulation': True,
                 'core_matrix': list(gate_d02.SIMULATIONS[simulation])} if simulation else {})
        selected = [{'step': 3, 'do': f'text > jumble.tint.mode {tint}'}, {'step': 4, 'do': 'chord Enter'}] if tint else []
        hold = [{'step': 8, 'do': f'command tuning.simulate.hold {simulation}', 'tint': shown}] if simulation else []
        dumps = [dumps[0]] + selected + hold + [{**dump, 'tint': shown, 'tuning': held} for dump in dumps[1:]]
    (folder / 'd02-screen.jsonl').write_text(''.join(json.dumps(d) + '\n' for d in dumps), encoding='utf-8')
    flags = cold or {'new_process': True, 'no_product_process_at_launch': True, 'fresh_session_copy': True,
                     'seconds_since_previous_exit': 25.0}
    (folder / 'startup.jsonl').write_text(json.dumps({'t': 'run', 'format': 'magic600-c9-startup-v1', 'cold': flags})
                                          + '\n' + json.dumps({'t': 'process_start', 'qpc': F}) + '\n', encoding='utf-8')
    (folder / 'launch.json').write_text(json.dumps({'build_identity': build, 'run_id': folder.name}), encoding='utf-8')
    (folder / 'clocks.csv').write_text(clock_rows() if clocks is None else clocks, encoding='utf-8')
    spec = presentmon_gate.ROWS[row]
    data = conditions_record or conditions(row=row, script=spec['script'], state=spec['state'])
    (folder / 'pm-conditions.json').write_text(json.dumps(data), encoding='utf-8')
    return folder


class Temp(unittest.TestCase):
    def setUp(self):
        patcher = mock.patch.multiple(subprocess, Popen=forbidden, run=forbidden)
        patcher.start()
        self.addCleanup(patcher.stop)
        self.temp = Path(self.enterContext(tempfile.TemporaryDirectory(prefix='d02-pm-')))
        self.spec = presentmon_gate.ROWS['G5S']


class CaptureShape(Temp):
    def test_the_real_c9_capture_header_is_read(self):
        # The C9 fixture's real PresentMon 2.6 columns: the core chain's presents of process 4242, Dropped or not.
        times, ticks, facts, reasons = presentmon_gate.read_capture(C9_CAPTURE, 4242, '0x200ab12cd00', 1_000_000,
                                                                    3_000_000, F)
        self.assertEqual(len(times), len(ticks))
        self.assertGreaterEqual(len(times), 4)
        self.assertTrue(all(abs(value - 16.67) < 0.01 for value in times))
        self.assertEqual(facts['sync_interval'], {'1': len(times)})
        self.assertIn('present_mode', facts)
        self.assertEqual(presentmon_gate.read_capture(C9_CAPTURE, 9999, CHAIN, 0, 10 * F, F)[3], ['presentmon-no-rows'])

    def test_a_capture_without_the_columns_is_refused(self):
        path = self.temp / 'bad.csv'
        path.write_text('ProcessID,QPCTime\n4242,10\n', encoding='utf-8')
        with self.assertRaises(presentmon_gate.RunError):
            presentmon_gate.read_capture(path, PID, CHAIN, 0, F, F)


class ScoreRun(Temp):
    def test_a_steady_run_is_valid_and_reads_one_refresh(self):
        run = presentmon_gate.score_run(write_run(self.temp / 'run-1'), self.spec)
        self.assertEqual(run['reasons'], [])
        self.assertAlmostEqual(run['presentmon']['fps'], 60.0, places=1)
        self.assertAlmostEqual(run['presentmon']['p99_ms'], REFRESH_MS, places=2)
        self.assertGreater(run['presentmon']['n'], 10_000)
        self.assertTrue(run['met'])
        self.assertTrue(run['cross_check']['agrees'])
        self.assertEqual(run['workload']['pane_counts'], {'2': run['workload']['frames']})
        self.assertGreater(run['workload']['committed_twists'], 150)
        self.assertEqual(run['workload']['camera_turns_in_motion'], 30)
        self.assertLess(run['vram']['peak_gib'], 1.0)
        recorded = run['conditions']
        self.assertEqual(recorded['gpu']['discrete']['luid'], DGPU)
        self.assertEqual(recorded['vsync']['sync_interval'], {'1': run['presentmon']['n']})
        self.assertEqual(recorded['clock_log']['memory_clock_max_mhz'], 8001)
        self.assertFalse(recorded['clock_log']['above_stock'])

    def test_a_stall_across_the_window_start_is_counted(self):
        # D02-14: the window is the last 180 s before the last confirmed presentation; a 250 ms stall whose present
        # lands just inside the start must reach the score.
        folder = write_run(self.temp / 'run-1', seconds=200.0)
        rows = presentmon_gate.read_jsonl(folder / 'events.jsonl')
        times = presentmon_gate.confirmed(rows)
        start, _ = presentmon_gate.window_bounds(times, F, 180, 12)
        start_s = (start - round(2 * REFRESH_MS * F / 1000) - 50 * F) / F + 0.1
        stalled = write_run(self.temp / 'run-2', seconds=200.0, stall=(start_s, 250.0))
        run = presentmon_gate.score_run(stalled, self.spec)
        self.assertEqual(run['presentmon']['max_ms'], 250.0)
        self.assertGreaterEqual(run['core']['max_ms'], 249.0)

    def test_short_runs_and_gaps_in_the_capture_are_refused(self):
        short = presentmon_gate.score_run(write_run(self.temp / 'short', seconds=100.0), self.spec)
        self.assertEqual(short['reasons'], ['run-too-short'])
        gap = presentmon_gate.score_run(write_run(self.temp / 'gap', drop_capture=(100.0, 101.0)), self.spec)
        self.assertIn('presentmon-rows-missing', gap['reasons'])
        late = presentmon_gate.score_run(write_run(self.temp / 'late', capture_from_s=40.0), self.spec)
        self.assertIn('capture-not-covered', late['reasons'])
        unknown = presentmon_gate.score_run(write_run(self.temp / 'chain', chain=''), self.spec)
        self.assertIn('core-swap-chain-unknown', unknown['reasons'])

    def test_a_run_without_an_in_window_vram_reading_is_invalid(self):
        run = presentmon_gate.score_run(write_run(self.temp / 'run-1', vram=False), self.spec)
        self.assertIn('vram-not-measured', run['reasons'])
        self.assertFalse(run['met'])

    def test_the_workload_must_be_the_rows(self):
        cases = {'panes-not-the-rows': {'panes': 3}, 'no-twist-in-window': {'twist_every_s': 0},
                 'camera-did-not-turn': {'turns': 0}}
        for reason, change in cases.items():
            with self.subTest(reason=reason):
                run = presentmon_gate.score_run(write_run(self.temp / reason, **change), self.spec)
                self.assertIn(reason, run['reasons'])
        still = presentmon_gate.score_run(write_run(self.temp / 'g3', row='G3', twist_every_s=0, turns=0),
                                          presentmon_gate.ROWS['G3'])
        self.assertEqual(still['reasons'], [])

    def test_g7t_turns_only_during_warmup_do_not_count(self):
        folder = write_run(self.temp / 'warm', row='G7T', seconds=193, turns=1, turn_at_s=6)
        run = presentmon_gate.score_run(folder, presentmon_gate.ROWS['G7T'])
        self.assertEqual(run['reasons'], ['camera-did-not-turn'])
        self.assertEqual(run['workload']['camera_turns_in_motion'], 0)
        source = (ROOT / 'renderer/shell/project/Shell.cs').read_text(encoding='utf-8')
        self.assertIn('if (_camera.Turns > beforeTurns)', source)
        self.assertIn('_log?.Steps("camera_turn", qpc);', source)

    def test_missing_r5_observations_invalidate_the_run(self):
        folder = write_run(self.temp / 'observations')
        for moment in ('start', 'end'):
            with self.subTest(moment=moment):
                data = conditions()
                del data[moment]['power']['mode']
                (folder / presentmon_gate.CONDITIONS).write_text(json.dumps(data), encoding='utf-8')
                self.assertIn('power-mode-unrecorded', presentmon_gate.score_run(folder, self.spec)['reasons'])
        (folder / presentmon_gate.CONDITIONS).write_text(json.dumps(conditions()), encoding='utf-8')
        path = folder / presentmon_gate.CAPTURE
        capture = path.read_text(encoding='utf-8-sig')
        for column in ('SyncInterval', 'PresentMode', 'AllowsTearing'):
            with self.subTest(column=column):
                path.write_text(capture.replace(column, 'Absent', 1), encoding='utf-8')
                self.assertIn('vsync-unrecorded', presentmon_gate.score_run(folder, self.spec)['reasons'])
        path.write_text(capture.replace('Composed: Flip', 'N/A'), encoding='utf-8')
        self.assertIn('vsync-unrecorded', presentmon_gate.score_run(folder, self.spec)['reasons'])
        path.write_text(capture, encoding='utf-8')
        for field in ('memory', 'memory_max'):
            with self.subTest(field=field):
                (folder / presentmon_gate.CLOCKS).write_text(clock_rows(**{field: 'N/A'}), encoding='utf-8')
                self.assertIn('clock-log-memory-unrecorded', presentmon_gate.score_run(folder, self.spec)['reasons'])

    def test_tint_and_simulation_rows_check_the_tint_and_the_matrix(self):
        # The fix round's read, R-G2: the rows with the contact tint (G1, G9, G8, RPI79) and the held simulation (G8,
        # RPI79) apply renderer/shell/gate_d02.py's checks: the tint held in the dumps, drawn at every head the sweeps
        # adopt, and the simulation's matrix in the core.
        for row in ('G1', 'G9', 'G8', 'RPI79'):
            spec = presentmon_gate.ROWS[row]
            with self.subTest(row=row):
                self.assertEqual(spec.get('tint'), 'contact')
                kept = presentmon_gate.score_run(write_run(self.temp / f'{row}-kept', row=row, panes=spec['panes'],
                                                           tint='contact', simulation=spec.get('simulation')), spec)
                self.assertEqual(kept['reasons'], [])
                self.assertEqual(kept['tint'], {'held': [], 'adopted': [], 'simulation': []})
                lost = presentmon_gate.score_run(write_run(self.temp / f'{row}-lost', row=row, panes=spec['panes']), spec)
                want = {'tint-not-held', 'tint-not-drawn-at-heads'} | ({'simulation-not-in-core'}
                                                                       if spec.get('simulation') else set())
                self.assertEqual(set(lost['reasons']), want)
        self.assertEqual([row for row, spec in presentmon_gate.ROWS.items() if spec.get('simulation') == 'deutan'],
                         ['G8', 'RPI79'])
        undrawn = presentmon_gate.score_run(write_run(self.temp / 'undrawn', row='G9', tint='contact', drawn=False),
                                            presentmon_gate.ROWS['G9'])
        self.assertEqual(undrawn['reasons'], ['tint-not-drawn-at-heads'])
        plain = presentmon_gate.score_run(write_run(self.temp / 'plain'), self.spec)
        self.assertNotIn('tint', plain)

    def test_conditions_that_are_not_the_gates_invalidate_the_run(self):
        base = conditions()
        battery = conditions(end={'power': {'source': 'battery'}})
        declared_on = conditions(declared={'overclock': 'on', 'frame_generation': False})
        generation = conditions(declared={'overclock': 'off', 'frame_generation': True})
        windowed = conditions(window={'resolution': '2000x1200'})
        event = conditions(gpu_events=[{'log': 'System', 'provider': 'nvlddmkm', 'id': 153, 'time': 'x'}])
        failed = conditions(run={'code': 1, 'mismatches': []})
        short_capture = conditions(capture={'complete': False})
        no_driver = conditions(start={**base['start'], 'driver': {'error': 'nvidia-smi is missing'}})
        cases = {'not-on-mains': {'conditions_record': battery},
                 'overclock-not-declared-off': {'conditions_record': declared_on},
                 'frame-generation-not-declared-off': {'conditions_record': generation},
                 'not-native-resolution': {'conditions_record': windowed},
                 'gpu-driver-event': {'conditions_record': event},
                 'run-failed': {'conditions_record': failed},
                 'capture-incomplete': {'conditions_record': short_capture},
                 'driver-unrecorded': {'conditions_record': no_driver},
                 'not-discrete-gpu': {'vram_luid': IGPU},
                 'clock-log-above-stock': {'clocks': clock_rows(memory=8501)},
                 'clock-log-stock-unknown': {'clocks': clock_rows(name='NVIDIA GeForce RTX 9999')},
                 'clock-log-missing': {'clocks': CLOCK_HEADER + '\n'},
                 'not-cold': {'cold': {'new_process': True, 'no_product_process_at_launch': True,
                                       'fresh_session_copy': True, 'seconds_since_previous_exit': 5.0}},
                 'build-identity-differs': None}
        for reason, change in cases.items():
            with self.subTest(reason=reason):
                folder = write_run(self.temp / reason, **(change or {}))
                if change is None:
                    (folder / 'launch.json').write_text(json.dumps({'build_identity': 'another'}), encoding='utf-8')
                run = presentmon_gate.score_run(folder, self.spec)
                self.assertIn(reason, run['reasons'])
        (self.temp / 'bare').mkdir()
        missing = write_run(self.temp / 'bare' / 'run', conditions_record={'format': 'other'})
        self.assertIn('conditions-missing', presentmon_gate.score_run(missing, self.spec)['reasons'])


class Judge(Temp):
    def runs(self, count, **change):
        return [presentmon_gate.score_run(write_run(self.temp / f'run-{i}', **change), self.spec)
                for i in range(1, count + 1)]

    def test_three_valid_runs_meet_and_fewer_are_insufficient(self):
        runs = self.runs(3)
        verdict, reasons, pooled = presentmon_gate.judge(runs)
        self.assertEqual((verdict, reasons), ('met', []))
        self.assertEqual(pooled['n'], sum(run['presentmon']['n'] for run in runs))
        self.assertEqual(presentmon_gate.judge(runs[:2])[:2], ('insufficient', ['insufficient-runs']))

    def test_slice_captures_cannot_award_the_ring_sheet_row(self):
        folders = [write_run(self.temp / f'slice-{i}', row='G4', turns=0) for i in range(3)]
        self.assertEqual(presentmon_gate.build('G4', folders, [])[0]['verdict'], 'met')
        record, runs = presentmon_gate.build('G6', folders, [])
        self.assertEqual(record['verdict'], 'invalid')
        for run in runs:
            self.assertEqual(run['reasons'], ['row-mismatch', 'script-mismatch'])
        for field in ('row', 'script', 'state'):
            with self.subTest(field=field):
                data = conditions(row='G4', script='gate-g4')
                data[field] = 'other'
                (folders[0] / presentmon_gate.CONDITIONS).write_text(json.dumps(data), encoding='utf-8')
                run = presentmon_gate.score_run(folders[0], presentmon_gate.ROWS['G4'])
                self.assertEqual(run['reasons'], [f'{field}-mismatch'])

    def test_three_logs_without_memory_readings_are_invalid(self):
        runs = self.runs(3, clocks=clock_rows(memory='N/A', memory_max='N/A'))
        self.assertEqual(presentmon_gate.judge(runs)[0], 'invalid')
        for run in runs:
            self.assertEqual(run['reasons'], ['clock-log-memory-unrecorded'])

    def test_a_few_memory_readings_do_not_cover_the_run(self):
        header, *rows = clock_rows(40).splitlines(keepends=True)
        unread = clock_rows(40, memory='N/A', memory_max='N/A').splitlines(keepends=True)[1:]
        run = self.runs(1, clocks=''.join([header, *unread[:39], rows[39]]))[0]
        self.assertTrue(run['reasons'], 'one reading among forty says nothing about the other samples')
        nearly = write_run(self.temp / 'nearly', clocks=''.join([header, *unread[:2], *rows[2:]]))
        self.assertEqual(presentmon_gate.score_run(nearly, self.spec)['reasons'], [])

    def test_another_gpu_cannot_supply_the_missing_memory_readings(self):
        clocks = clock_rows(memory='N/A', memory_max='N/A') + clock_rows(name='NVIDIA GeForce RTX 4080 SUPER')
        run = self.runs(1, clocks=clocks)[0]
        self.assertEqual(run['reasons'], ['clock-log-memory-unrecorded'])

    def test_g3_record_is_count_only(self):
        folder = write_run(self.temp / 'g3', row='G3', twist_every_s=0, turns=0)
        record, runs = presentmon_gate.build('G3', [folder], [])
        self.assertEqual(runs[0]['reasons'], [])
        self.assertNotIn('glyphs', record['result']['views'])
        self.assertIn('count', record['result']['views'])
        self.assertEqual(record['result']['count_only'], gate_d02.ROWS['G3']['count_only'])

    def test_a_failing_run_fails_the_row_and_builds_must_agree(self):
        runs = self.runs(2)
        slow = presentmon_gate.score_run(write_run(self.temp / 'slow', slow_every=50), self.spec)
        self.assertGreater(slow['presentmon']['p99_ms'], 49.0)
        self.assertFalse(slow['met'])
        self.assertEqual(presentmon_gate.judge(runs + [slow])[0], 'not-met')
        other = presentmon_gate.score_run(write_run(self.temp / 'other', build='c9-product-0000000000000002'),
                                          self.spec)
        self.assertEqual(presentmon_gate.judge(runs + [other])[:2], ('invalid', ['mixed-builds']))
        self.assertEqual(presentmon_gate.judge([])[0], 'invalid')

    def test_repeated_extra_or_invalid_runs_make_the_row_invalid(self):
        # The fix round's read, R-G1: a row is judged on its own three runs. A folder or a run id given twice, a fourth
        # folder or an invalid run makes the row invalid; no run is left out so that the others pass.
        runs = [presentmon_gate.score_run(write_run(self.temp / 'a' / f'run-{i}'), self.spec) for i in (1, 2, 3)]
        self.assertEqual(presentmon_gate.judge(runs)[:2], ('met', []))
        again = presentmon_gate.score_run(self.temp / 'a' / 'run-1', self.spec)
        self.assertEqual(presentmon_gate.judge(runs[:2] + [again])[:2], ('invalid', ['duplicate-run']))
        same_id = presentmon_gate.score_run(write_run(self.temp / 'b' / 'run-1'), self.spec)
        self.assertEqual(presentmon_gate.judge(runs[:2] + [same_id])[:2], ('invalid', ['duplicate-run']))
        fourth = presentmon_gate.score_run(write_run(self.temp / 'a' / 'run-4'), self.spec)
        self.assertEqual(presentmon_gate.judge(runs + [fourth])[:2], ('invalid', ['too-many-runs']))
        bad = presentmon_gate.score_run(write_run(self.temp / 'a' / 'run-5', vram=False), self.spec)
        self.assertEqual(presentmon_gate.judge(runs[:2] + [bad])[:2], ('invalid', ['invalid-run']))
        folders = [self.temp / 'a' / 'run-1', self.temp / 'a' / '.' / 'run-1', self.temp / 'a' / 'run-2']
        printed = []
        with contextlib.redirect_stdout(io.StringIO()):
            code = presentmon_gate.main(['--row', 'G5S', *map(str, folders)], out=printed.append)
        self.assertEqual(code, 4)
        self.assertTrue(printed[0].endswith('verdict=invalid'))

    def test_two_refreshes_pass_under_the_owner_reading(self):
        # Owner, 27 November 2026: 33.3 ms is 1/30 s, so a p99 of two 60 Hz refreshes passes.
        run = presentmon_gate.score_run(write_run(self.temp / 'two', stall=None, slow_every=None), self.spec)
        values = [2 * REFRESH_MS + 0.002] * 100
        self.assertLessEqual(presentmon_gate.statistics(values)['p99_ms'], presentmon_gate.P99_MAX_MS)
        self.assertGreater(presentmon_gate.statistics(values)['p99_ms'], presentmon_gate.P99_LITERAL_MS)
        self.assertTrue(run['p99_literal_met'])

    def test_a_short_trace_or_another_state_is_never_met(self):
        short = conditions(trace=presentmon_run.trace(short=True))
        runs = [presentmon_gate.score_run(write_run(self.temp / f's{i}', seconds=40.0, conditions_record=short),
                                          self.spec) for i in range(3)]
        self.assertEqual([run['reasons'] for run in runs], [[], [], []])
        self.assertEqual(presentmon_gate.judge(runs)[:2], ('insufficient', ['short-trace']))
        moved = conditions(state='deep-1', state_overridden=True)  # as the runner records a --state dry run
        runs = [presentmon_gate.score_run(write_run(self.temp / f'm{i}', conditions_record=moved), self.spec)
                for i in range(3)]
        self.assertEqual(presentmon_gate.judge(runs)[:2], ('insufficient', ['state-overridden']))
        # The fix round's read, R-G4: a gate run is scored on the gate's own window and warm-up whatever its record says.
        wide = conditions(trace={'seconds': 192.0, 'warmup': 0.0, 'window': 192.0, 'short': False})
        run = presentmon_gate.score_run(write_run(self.temp / 'wide', conditions_record=wide), self.spec)
        self.assertEqual((run['window_s'], run['warmup_s'], run['reasons']), (180.0, 12.0, []))
        narrow = conditions(trace={'seconds': 40.0, 'warmup': 10.0, 'window': 30.0, 'short': False})
        run = presentmon_gate.score_run(write_run(self.temp / 'narrow', seconds=45.0, conditions_record=narrow),
                                        self.spec)
        self.assertIn('window-shorter-than-gate', run['reasons'])

    def test_the_record_and_its_line(self):
        folders = [write_run(self.temp / f'run-{i}') for i in (1, 2, 3)]
        printed = []
        with contextlib.redirect_stdout(io.StringIO()):
            code = presentmon_gate.main(['--row', 'G5S', *map(str, folders), '--out', str(self.temp / 'row.json')],
                                        out=printed.append)
        self.assertEqual(code, 0)
        self.assertRegex(printed[0], r'^D02_PM_GATE row=G5S runs=3/3 fps_avg=60\.00 p99_ms=16\.67 vram_gb=0\.29 '
                                     r'verdict=met$')
        self.assertTrue(all(line.startswith('  run run-') and 'valid=true' in line for line in printed[1:]))
        record = json.loads((self.temp / 'row.json').read_text(encoding='utf-8'))
        self.assertEqual((record['format'], record['verdict'], record['passes_bar']),
                         ('magic600-c9-measure-record-v1', 'met', True))
        self.assertEqual(record['build_identity'], BUILD)
        self.assertEqual(record['result']['r5_rows'], [2])
        self.assertTrue(all('/' not in entry['name'] and '\\' not in entry['name'] for entry in record['inputs']))
        self.assertNotIn('_frame_times', json.dumps(record))
        with contextlib.redirect_stdout(io.StringIO()):
            again = presentmon_gate.main(['--row', 'G5S', *map(str, folders), '--out', str(self.temp / 'row.json')],
                                         out=printed.append)
        self.assertEqual(again, 1, 'a record is never replaced')
        with contextlib.redirect_stdout(io.StringIO()):
            synthetic = presentmon_gate.main(['--row', 'G5S', *map(str, folders), '--synthetic'], out=printed.append)
        self.assertEqual(synthetic, 5)


class Conditions(unittest.TestCase):
    def test_structures_have_the_windows_sizes(self):
        import ctypes
        kinds = gate_conditions._structures()
        self.assertEqual(ctypes.sizeof(kinds['PowerStatus']), 12)
        self.assertEqual(ctypes.sizeof(kinds['DevMode']), 220)
        if ctypes.sizeof(ctypes.c_void_p) == 8:
            self.assertEqual(ctypes.sizeof(kinds['AdapterDesc1']), 312)
            self.assertEqual(kinds['AdapterDesc1'].AdapterLuid.offset, 296)

    def test_luids_read_as_the_vram_sampler_names_them(self):
        self.assertEqual(gate_conditions.luid_text(0, 0xD1A2), DGPU)
        self.assertEqual(gate_conditions.luid_text(-1, 0xA), '0xFFFFFFFF_0x0000000A')
        picked = gate_conditions.discrete_adapter(conditions()['start']['gpu']['adapters'])
        self.assertEqual(picked['luid'], DGPU)
        self.assertIsNone(gate_conditions.discrete_adapter([]))

    def test_the_clock_log_summary(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'clocks.csv'
            path.write_text(clock_rows(6) + CLOCK_HEADER + '\n', encoding='utf-8')
            summary = gate_conditions.summarize_clocks(path)
            self.assertEqual((summary['samples'], summary['memory_clock_peak_mhz'], summary['p0_samples']), (6, 8001, 6))
            self.assertFalse(summary['above_stock'])
            path.write_text(clock_rows(3, memory_max=8501), encoding='utf-8')
            self.assertTrue(gate_conditions.summarize_clocks(path)['above_stock'])
            self.assertEqual(gate_conditions.summarize_clocks(Path(folder) / 'none.csv')['samples'], 0)

    def test_each_gpu_is_held_to_its_own_stock_memory_clock(self):
        super_4080 = 'NVIDIA GeForce RTX 4080 SUPER'
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'clocks.csv'

            def summary(*parts):
                path.write_text(''.join(parts), encoding='utf-8')
                return gate_conditions.summarize_clocks(path)

            stock = summary(clock_rows(3, 11501, 11501, super_4080))
            self.assertEqual((stock['above_stock'], stock['stock_unknown'], stock['stock_memory_mhz']),
                             (False, [], {super_4080: 11501}))
            self.assertTrue(summary(clock_rows(3, 11502, 11501, super_4080))['above_stock'])
            self.assertTrue(summary(clock_rows(3, 11501, 12001, super_4080))['above_stock'])
            # A second GPU's higher stock value must not hide the first one's overclock.
            self.assertTrue(summary(clock_rows(2, 8501, 8501), clock_rows(2, 11501, 11501, super_4080))['above_stock'])
            unknown = summary(clock_rows(3, 9000, 9000, 'NVIDIA GeForce RTX 9999'))
            self.assertEqual((unknown['above_stock'], unknown['stock_unknown']), (False, ['NVIDIA GeForce RTX 9999']))

    def test_the_clock_and_driver_commands(self):
        command = gate_conditions.clock_command(Path('nvidia-smi.exe'))
        self.assertEqual(command[1], '--query-gpu=' + ','.join(gate_conditions.CLOCK_QUERY))
        self.assertEqual(command[2:], ['--format=csv,nounits', '-lms', '5000'])
        answered = SimpleNamespace(returncode=0, stdout='NVIDIA GeForce RTX 4070 Laptop GPU, 566.14, 00000000:01:00.0, '
                                                        '8188\n')
        self.assertEqual(gate_conditions.driver(Path('nvidia-smi.exe'), run=lambda *a, **k: answered)['gpus'][0]
                         ['driver_version'], '566.14')
        self.assertIn('error', gate_conditions.driver(None))
        folder = Path(self.enterContext(tempfile.TemporaryDirectory(prefix='d02-clocks-')))
        started = []
        log = gate_conditions.ClockLog(Path('nvidia-smi.exe'), folder / 'c.csv',
                                       popen=lambda command, **options: started.append(command) or
                                       SimpleNamespace(poll=lambda: 0))
        self.assertTrue(log.start())
        log.stop()
        self.assertEqual(started, [command])
        self.assertFalse(gate_conditions.ClockLog(None, Path('c.csv')).start())

    def test_the_clock_log_keeps_its_rows_when_the_process_is_ended(self):
        # The first run on the RTX 4080 SUPER, 27 December 2026: nvidia-smi's own `-f` file was empty after stop().
        # The child here writes its rows as nvidia-smi does on its standard output, and then never ends by itself.
        folder = Path(self.enterContext(tempfile.TemporaryDirectory(prefix='d02-clocks-')))
        child = 'import sys, time; sys.stdout.write(sys.argv[1]); sys.stdout.flush(); time.sleep(120)'
        log = gate_conditions.ClockLog(
            Path('nvidia-smi.exe'), folder / 'clocks.csv',
            popen=lambda command, **options: subprocess.Popen([sys.executable, '-c', child, clock_rows(3)], **options))
        self.assertTrue(log.start())
        self.addCleanup(log.stop)
        deadline = time.monotonic() + 60
        while not (folder / 'clocks.csv').stat().st_size and time.monotonic() < deadline:
            time.sleep(0.05)
        self.assertIsNone(log.process.poll(), 'the process still runs when stop() is called')
        log.stop()
        self.assertEqual(gate_conditions.summarize_clocks(folder / 'clocks.csv')['samples'], 3)

    def test_gpu_driver_events_are_read_from_wevtutil_text(self):
        text = ('Event[0]:\n  Log Name: System\n  Source: nvlddmkm\n  Date: 2026-11-26T21:13:05.1230000Z\n'
                '  Event ID: 153\n  Description: \nThe description for Event ID 153 from source nvlddmkm\n'
                'Event[1]:\n  Log Name: System\n  Source: nvlddmkm\n  Date: 2026-11-26T21:13:06.0000000Z\n'
                '  Event ID: 14\n')
        events = gate_conditions.parse_events(text, 'System')
        self.assertEqual([(e['provider'], e['id']) for e in events], [('nvlddmkm', 153), ('nvlddmkm', 14)])
        wer = ('Event[0]:\n  Source: Windows Error Reporting\n  Date: x\n  Event ID: 1001\n  Description:\n'
               'Event Name: LiveKernelEvent\nEvent[1]:\n  Source: Windows Error Reporting\n  Date: y\n'
               '  Event ID: 1001\n  Description:\nEvent Name: APPCRASH\n')
        self.assertEqual(len(gate_conditions.parse_events(wer, 'Application', 'LiveKernelEvent')), 1)
        query = gate_conditions.event_query('nvlddmkm', (14, 153), '2026-11-30T19:48:00Z')
        self.assertIn("Provider[@Name='nvlddmkm']", query)
        self.assertIn('(EventID=14 or EventID=153)', query)
        with self.assertRaises(ValueError):
            gate_conditions.event_query('nvlddmkm', (14,), "2026'; drop")

    def test_gpu_driver_events_are_read_from_wevtutil_xml_in_any_language(self):
        # The fix round's read, R-G5: wevtutil's text form names its fields in the display language, so a German
        # Windows would read as clean. The XML form is the same in every language.
        ns = "xmlns='http://schemas.microsoft.com/win/2004/08/events/event'"
        xml = (f"<Event {ns}><System><Provider Name='nvlddmkm'/><EventID Qualifiers='49322'>153</EventID>"
               "<TimeCreated SystemTime='2026-11-26T21:13:05.1230000Z'/></System>"
               "<EventData><Data>Device Video3</Data></EventData></Event>\r\n"
               f"<Event {ns}><System><Provider Name='nvlddmkm'/><EventID>14</EventID>"
               "<TimeCreated SystemTime='2026-11-26T21:13:06.0000000Z'/></System></Event>\r\n")
        events = gate_conditions.parse_events_xml(xml, 'System')
        self.assertEqual([(e['log'], e['provider'], e['id'], e['time']) for e in events],
                         [('System', 'nvlddmkm', 153, '2026-11-26T21:13:05.1230000Z'),
                          ('System', 'nvlddmkm', 14, '2026-11-26T21:13:06.0000000Z')])
        german = 'Ereignis[0]:\n  Protokollname: System\n  Quelle: nvlddmkm\n  Datum: x\n  Ereignis-ID: 153\n'
        self.assertEqual(gate_conditions.parse_events(german, 'System'), [], 'the text form cannot read it')
        wer = (f"<Event {ns}><System><Provider Name='Windows Error Reporting'/><EventID>1001</EventID>"
               "<TimeCreated SystemTime='x'/></System><EventData><Data>LiveKernelEvent</Data></EventData></Event>"
               f"<Event {ns}><System><Provider Name='Windows Error Reporting'/><EventID>1001</EventID>"
               "<TimeCreated SystemTime='y'/></System><EventData><Data>APPCRASH</Data></EventData></Event>")
        self.assertEqual(len(gate_conditions.parse_events_xml(wer, 'Application', 'LiveKernelEvent')), 1)
        with self.assertRaises(ValueError):
            gate_conditions.parse_events_xml(f"<Event {ns}><System><EventID>153", 'System')
        seen = []

        def wevtutil(command, **options):
            seen.append(command)
            return SimpleNamespace(returncode=0, stdout=xml if 'System' in command and 'nvlddmkm' in command[3] else '')
        found, problems = gate_conditions.gpu_events('2026-11-30T19:48:00Z', run=wevtutil)
        self.assertEqual((len(found), problems), (2, []))
        self.assertEqual([command[2] for command in seen], ['System', 'System', 'Application'])
        self.assertTrue(all('/f:xml' in command for command in seen))

        def garbled(command, **options):
            cut = '<Event><System><EventID>153'
            return SimpleNamespace(returncode=0, stdout=cut if 'nvlddmkm' in command[3] else '')
        found, problems = gate_conditions.gpu_events('2026-11-30T19:48:00Z', run=garbled)
        self.assertEqual(len(found), 0)
        self.assertTrue(problems and 'unreadable' in problems[0])


class Runner(Temp):
    def test_a_passing_row_must_be_saved(self):
        args = SimpleNamespace(build=self.temp, short_trace=False, out_root=self.temp, runs=3,
                               state=None, resolution='2560x1600', foreground=True)
        lines = []
        passed = {'verdict': 'met', 'measurement': 'G4', 'passes_bar': True, 'reasons': [], 'result': {'line': 'met'}}
        with mock.patch.object(presentmon_run, 'product_build', return_value=(self.temp, {})), \
                mock.patch.object(presentmon_run, 'run_once', return_value=({}, [])), \
                mock.patch.object(presentmon_gate, 'run_line', return_value='ok'), \
                mock.patch.object(presentmon_gate, 'build', return_value=(passed, [])), \
                mock.patch.object(presentmon_gate.evidence, 'write_record', side_effect=OSError('disk full')):
            code = presentmon_run.run_rows(['G4'], args, {}, presentmon_run.Hooks(out=lines.append),
                                           presentmon='fake', smi='fake')
        self.assertTrue(any('disk full' in line for line in lines))
        self.assertEqual(code, 1)

    def test_declared_values_are_required(self):
        declared = presentmon_run.parse_declared(['overclock=off', 'frame_generation=false', 'vantage=performance'])
        self.assertEqual(declared, {'overclock': 'off', 'frame_generation': False, 'vantage': 'performance'})
        for values in ([], ['overclock=off'], ['overclock=maybe', 'frame_generation=false'], ['overclock']):
            with self.subTest(values=values), self.assertRaises(ValueError):
                presentmon_run.parse_declared(values)

    def test_trace_and_capture_lengths(self):
        self.assertEqual(presentmon_run.trace(), {'seconds': 192.0, 'warmup': 12.0, 'window': 180.0, 'short': False})
        self.assertEqual(presentmon_run.trace(True)['window'], 20.0)
        deep = presentmon_run.capture_seconds('deep-2', presentmon_run.trace())
        self.assertGreater(deep, 420 + 192 + 480)
        self.assertLessEqual(deep, presentmon_run.presentmon_capture.SECONDS_MAX)
        command = presentmon_run.presentmon_command(Path('PresentMon-2.6.0-x64.exe'), Path('run-1.presentmon.csv'),
                                                    deep, 'Godot_v4.7.2-stable_mono_win64.exe')
        self.assertEqual(command[command.index('--session_name') + 1], 'magic600-d02-capture')
        self.assertEqual(command[command.index('--process_name') + 1], 'Godot_v4.7.2-stable_mono_win64.exe')
        self.assertEqual(presentmon_run.presentmon_capture.check_command(command), [])
        self.assertEqual(presentmon_run.portable(['C:/x/PresentMon.exe', '--output_file', 'C:/y/a.csv']),
                         ['PresentMon.exe', '--output_file', 'a.csv'])

    def test_the_plan_and_the_gate_page_agree(self):
        entries, total, with_occlusion = presentmon_run.sitting_plan()
        self.assertEqual([row for row, _, _ in entries], list(presentmon_run.PLAN))
        self.assertTrue(all(runs == 3 for _, runs, _ in entries))
        page = GATE_PAGE.read_text(encoding='utf-8')
        section = page[page.index('## Rerun sitting plan'):]
        listed = re.findall(r'^\| (\d+) \| (G\d+[ST]?|RPI79) \|', section, re.M)
        self.assertEqual([row for _, row in listed], list(presentmon_run.PLAN))
        for row in presentmon_run.PLAN:
            self.assertIn(f'`{presentmon_run.command(row)}`', section)
        self.assertIn(presentmon_run.hours(total), section)
        self.assertIn(presentmon_run.hours(with_occlusion), section)
        self.assertIn('to be settled by the rescore', section)
        for item in ('mains power', 'discrete GPU', 'nvlddmkm', 'LiveKernelEvent', 'overclock'):
            self.assertIn(item, section)

    def test_check_starts_nothing(self):
        printed = []
        code = presentmon_run.check(['G3'], out=printed.append,
                                    installed=lambda: {'path': None, 'found': 'missing', 'version': None,
                                                       'version_ok': False},
                                    is_admin=lambda: False, smi_finder=lambda: None, newest=lambda: None)
        self.assertEqual(code, 1)
        self.assertIn('check: ', printed[-1])
        self.assertTrue(any('PresentMon 2.6.0.0 is missing' in line for line in printed))
        self.assertTrue(any(line.startswith('G3: gate-g3 at wj-ia-300') for line in printed))

    def test_one_cold_run_end_to_end_with_the_world_faked(self):
        build = self.temp / 'build'
        build.mkdir()
        (build / 'product.json').write_text(json.dumps({'identity': BUILD, 'godot': {
            'executable': 'C:/godot/Godot_v4.7.2-stable_mono_win64.exe'}}), encoding='utf-8')
        started, ran = [], []

        class Process:
            def __init__(self, command):
                self.command, self.code = command, None

            def poll(self):
                return self.code

            def wait(self, timeout=None):
                self.code = 0
                return 0

            def terminate(self):
                self.code = 0

            kill = terminate

        def popen(command, **options):
            started.append(command)
            if command[0] == 'nvidia-smi.exe':
                options['stdout'].write(clock_rows().encode())
            return Process(command)

        def launch(name, path, out, state, build_folder, limit, foreground, env_extra):
            self.assertEqual((name, state, foreground, env_extra), ('gate-rpi79', 'deep-2', True,
                                                                     {'M600_D02_CORE_SIMULATION': '1'}))
            self.assertTrue(path.is_file())
            expanded = json.loads(path.read_text(encoding='utf-8'))
            self.assertGreaterEqual(expanded['expanded_seconds'], 192)
            write_run(out, panes=3, tint='contact', simulation='deutan')
            (out / 'presentmon.csv').replace(out.parent / f'{out.name}.presentmon.csv')
            (out / 'clocks.csv').unlink()
            (out / 'pm-conditions.json').unlink()
            return 0, {'mismatches': []}, None

        snapshot = conditions()['start']
        events = [[], [{'log': 'System', 'provider': 'nvlddmkm', 'id': 153, 'time': 't'}]]
        hooks = presentmon_run.Hooks(popen=popen, run=lambda command, **options: ran.append(command),
                                     sleep=lambda seconds: None, snapshot=lambda smi: snapshot,
                                     moment=lambda: conditions()['end'],
                                     gpu_events=lambda since: (events.pop(0), []), utc_now=lambda: '2026-11-30T20:00:00Z',
                                     launch=launch, cold=lambda: 0.0, out=lambda text: None)
        args = SimpleNamespace(build=build, short_trace=False, out_root=self.temp / 'rows', runs=3, state=None,
                               resolution='2560x1600', foreground=True)
        declared = presentmon_run.parse_declared(['overclock=off', 'frame_generation=false'])
        lines = []
        hooks.out = lines.append
        code = presentmon_run.run_rows(['RPI79'], args, declared, hooks, presentmon=Path('PresentMon-2.6.0-x64.exe'),
                                       smi=Path('nvidia-smi.exe'))
        self.assertEqual(code, presentmon_run.GPU_EVENT_EXIT, 'the second run raised a GPU event: the sitting stops')
        self.assertTrue(lines[-1].startswith('D02_PM_STOP row=RPI79 run=2'))
        row = next((self.temp / 'rows').iterdir())
        first = row / 'run-1'
        self.assertEqual(sorted(p.name for p in row.iterdir()), ['run-1', 'run-2'])
        self.assertTrue((first / 'presentmon.csv').is_file() and (first / 'clocks.csv').is_file())
        self.assertTrue((first / 'run-1.gate-rpi79.json').is_file(), 'the expanded script stays with its run')
        record = json.loads((first / 'pm-conditions.json').read_text(encoding='utf-8'))
        self.assertEqual((record['row'], record['grip_cap'], record['environment_added']),
                         ('RPI79', 2, ['M600_D02_CORE_SIMULATION']))
        self.assertEqual(record['capture']['command'][0], 'PresentMon-2.6.0-x64.exe')
        self.assertTrue(record['capture']['complete'])
        score = presentmon_gate.score_run(first, presentmon_gate.ROWS['RPI79'])
        self.assertEqual(score['reasons'], [])
        second = presentmon_gate.score_run(row / 'run-2', presentmon_gate.ROWS['RPI79'])
        self.assertIn('gpu-driver-event', second['reasons'])
        captures = [c for c in started if c[0] == 'PresentMon-2.6.0-x64.exe']
        self.assertEqual(len(captures), 2)
        self.assertTrue(all(c[0] == 'PresentMon-2.6.0-x64.exe' and '--terminate_existing_session' in c for c in ran))

    def test_launch_shell_starts_the_shell_through_launch_with_the_gate_and_row_env(self):
        # The sitting rehearsal of 9 December 2026: launch.main calls popen with cwd and env as keywords, and
        # gate_d02's launcher took env under another name, so every PresentMon run stopped before the shell started.
        # The test above fakes launch_shell whole; this one runs its launcher with launch.main's own call shape.
        import d02_run
        started, memories = {}, []

        class Memory:
            def __init__(self):
                self.samples, self.error, self.pids = [], None, []
                memories.append(self)

            def start(self, pid):
                self.pids.append(pid)

            def stop(self):
                pass

        class Process:
            pid = 9

        def popen(args, cwd, env, **options):
            started.update(args=args, cwd=cwd, env=env, options=options)
            return Process()

        def fake_main(arguments, popen, out_stream):
            popen(['shell'], cwd='project', env={'M600_D02': '1'}, startupinfo='no activation')
            return 0

        def fake_run(name, out, build, state, launcher, path, foreground):
            return launcher(['--d02'], popen=popen, out_stream=lambda line: None), {'mismatches': []}

        out = self.temp / 'run-1'
        for env_extra, simulation in (({'M600_D02_CORE_SIMULATION': '1'}, '1'), ({}, None)):
            with self.subTest(env_extra=env_extra), mock.patch.object(gate_d02, 'GpuMemory', Memory), \
                    mock.patch.object(gate_d02.launch, 'main', fake_main), mock.patch.object(d02_run, 'run', fake_run), \
                    mock.patch.object(d02_run, 'RUN_TIMEOUT_S', d02_run.RUN_TIMEOUT_S):
                started.clear()
                code, record, error = presentmon_run.launch_shell('gate-rpi79', self.temp / 'script.json', out, 'deep-2',
                                                                  None, 10, False, env_extra)
                self.assertEqual((code, error), (0, None))
                env = started['env']
                self.assertEqual((env['M600_D02'], env['M600_D02_GATE'], env.get('M600_D02_CORE_SIMULATION')),
                                 ('1', '1', simulation))
                self.assertEqual((started['cwd'], started['options']), ('project', {'startupinfo': 'no activation'}))
                self.assertEqual(memories[-1].pids, [9])


class Scripts(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        import d02_run
        import gate_d02
        cls.d02_run, cls.gate_d02 = d02_run, gate_d02

    def script(self, row):
        name = presentmon_gate.ROWS[row]['script']
        return json.loads((self.d02_run.SCRIPTS / f'{name}.json').read_text(encoding='utf-8'))

    def test_every_route_row_has_a_registered_script_that_holds_the_trace(self):
        states = set(self.d02_run.data()['states'])
        for row, spec in presentmon_gate.ROWS.items():
            with self.subTest(row=row):
                script = self.script(row)
                self.assertEqual((script['name'], script['state']), (spec['script'], spec['state']))
                self.assertIn(spec['state'], states)
                self.assertIn(spec['script'], self.d02_run.EXPECT)
                self.assertIn(spec['script'], self.d02_run.ON_FIXTURE)
                steps = self.d02_run.expand_repeat(script, presentmon_gate.TRACE_S)['steps']
                self.assertGreaterEqual(sum(s.get('wait_ms', 0) for s in steps if s.get('quiet')), 191_000)
                self.assertNotIn('quiet', steps[-1])

    def test_shared_rows_match_gate_d02(self):
        for row, spec in presentmon_gate.ROWS.items():
            if row in self.gate_d02.ROWS:
                theirs = self.gate_d02.ROWS[row]
                self.assertEqual((spec['state'], spec['panes'], spec['sweeps'], spec['script']),
                                 (theirs['state'], theirs['panes'], theirs['sweeps'], f'gate-{row.lower()}'), row)

    def test_only_the_heaviest_row_runs_at_the_deep_state(self):
        # Owner, 27 December 2026 (docs/progress/1.0/k2-plan.md, "Less time for the frame-rate gate"): the other rows
        # run at wj-ia-300. The bars, the three cold runs and the 180 s window stay.
        rows = presentmon_gate.ROWS
        self.assertEqual({row for row, spec in rows.items() if spec['state'] == 'deep-2'}, {'RPI79'})
        self.assertEqual({spec['state'] for spec in rows.values()}, {'deep-2', 'wj-ia-300'})
        for row, spec in rows.items():
            self.assertEqual(self.script(row)['state'], spec['state'], row)
            if row in self.gate_d02.ROWS:
                self.assertEqual(self.gate_d02.ROWS[row]['state'], spec['state'], row)
        self.assertEqual((presentmon_gate.RUNS_MIN, presentmon_gate.TRACE_S - presentmon_gate.WARMUP_S), (3, 180.0))

    def test_new_scripts_sweep_the_named_cap_and_turn_where_the_view_turns(self):
        new = {row for row in presentmon_gate.ROWS if row not in self.gate_d02.ROWS}
        self.assertEqual(new, {'G5S', 'G10S', 'G11S', 'G7T', 'RPI79'})
        for row in sorted(new):
            with self.subTest(row=row):
                spec, script = presentmon_gate.ROWS[row], self.script(row)
                steps = script['steps']
                block = next(i for i, s in enumerate(steps) if 'repeat' in s)
                self.assertEqual(block, len(steps) - 1)
                body = steps[block]['repeat']['steps']
                self.assertEqual(sum(s.get('wait_ms', 0) for s in body), 1000)
                self.assertEqual([s for s in body if 'chord' in s], [{'chord': 'K'}])
                cap = 'C3' if row == 'RPI79' else 'C92'
                self.assertIn(self.gate_d02.d02_run.cap_of(cap), self.gate_d02.admissible_caps(spec['state']))
                named = [i for i, s in enumerate(steps) if s.get('text') == f'> jumble.cap.name {cap}']
                selected = [i for i, s in enumerate(steps) if s.get('command') == 'grip.select']
                self.assertEqual(len(named), 1)
                self.assertEqual([steps[i]['argument'] for i in selected], [cap])
                self.assertTrue(named[0] < selected[0] < block)
                drags = [s for s in body if 'drag' in s]
                self.assertEqual(bool(drags), spec['turns'])
                self.assertTrue(all(s['drag'][0] >= 3 * 10 and 'in' not in s for s in drags), 'drags turn Global')
                moved = self.gate_d02.at_cap(script, 150)['steps']
                self.assertIn('> jumble.cap.name C151', [s.get('text') for s in moved])
        combination = [s.get('command') or s.get('chord') or s.get('text') for s in self.script('RPI79')['steps'][:-1]]
        for needed in ('view.preset.global.hopf_rings', '> jumble.tint.mode contact', 'Home', 'End',
                       'tuning.simulate.hold'):
            self.assertIn(needed, combination)
        self.assertLess(combination.index('End'), combination.index('tuning.open'))
        self.assertIn({'hold': 'Backslash'}, self.script('G10S')['steps'])
        self.assertEqual(presentmon_gate.ROWS['G8']['env'], presentmon_gate.ROWS['RPI79']['env'])


if __name__ == '__main__':
    unittest.main()
