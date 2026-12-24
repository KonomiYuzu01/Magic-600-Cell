"""Run ADR-D02 gate rows on the PresentMon route: three cold runs per row with PresentMon, the conditions and a clock log.

  python -B tools/perf/d02/presentmon_run.py check [--row ID ...]
  python -B tools/perf/d02/presentmon_run.py plan
  python -B tools/perf/d02/presentmon_run.py run --row ID [--row ID ...] --declare overclock=off
        --declare frame_generation=false [--runs 3] [--short-trace] [--state ID] [--build DIR] [--resolution WxH]
        [--foreground] [--out-root DIR]
  python -B tools/perf/d02/presentmon_run.py sitting --declare overclock=off --declare frame_generation=false
        [--foreground] [--out-root DIR]

R5 section 4 (docs/architecture/1.0/renderer/ADR-R01-R5-jumble-rows.md) is what each run carries out:
- the row's script (renderer/shell/d02_scripts/<script>.json, tools/perf/d02/presentmon_gate.py's ROWS) runs its
  motion for a 192 s trace (12 s of warm-up and a 180 s window), through renderer/shell/gate_d02.py's preparation
  (the grip cap moved to an admissible cap of the run's state), its launcher (M600_D02_GATE=1, plus the row's own
  environment: M600_D02_CORE_SIMULATION=1 for the rows that hold the simulation matrix) and its VRAM sampler;
- PresentMon 2.6 (tools/perf/c9/presentmon_capture.py's command, session magic600-d02-capture) captures the pinned
  Godot by process name, started before the shell so that the shell takes the focus last (C9, 20 November 2026), and
  is stopped once the shell has exited;
- nvidia-smi logs the clocks every 5 s for the whole run (tools/perf/d02/gate_conditions.py), and the conditions are
  recorded at the start and the end: the power source and mode, the display mode, DXGI's adapters, the driver
  version, the declared frame generation and overclock states (`--declare`; this tool changes no setting);
- each run is cold: it waits until no product process runs and 20 s have passed since the previous product exit
  (renderer/shell/launch.py's record), and launch.py copies the state's session fixture fresh;
- after each run the System and Application logs are read for nvlddmkm 14 and 153, Display 4101 and LiveKernelEvent
  since the run started. At the first such event the tool stops: no further run or row (exit 6).

Each row gets a new folder under `--out-root` (default work/gate-d02-pm/): `run-<n>` per run, which
presentmon_gate.py scores, and the row's record `pm-row.json`. `--short-trace` runs a 30 s trace (10 s of warm-up, a
20 s window) for the integrator's dry run: its record reads insufficient and is never gate evidence, as is any run with
`--state` overridden. `sitting` runs the sitting plan's rows (PLAN, docs/progress/1.0/adr-d02-gate-results.md
"Rerun sitting plan") in order. `check` and `plan` start nothing.

Windows and an administrator PowerShell started on the desktop (PresentMon needs both); the product window opens on
the GPU. Exit codes: presentmon_gate.py's for the last row (0 met, 3 not met or insufficient, 4 invalid, 5 synthetic),
1 a prerequisite is missing (check), 2 usage or refused, 6 stopped at a GPU driver event.
"""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

import argparse
import json
import os
import subprocess
import time
from dataclasses import dataclass
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
SHELL = ROOT / 'renderer' / 'shell'
sys.path.insert(0, str(HERE.parent / 'c9'))
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(SHELL))
import gate_conditions  # noqa: E402
import presentmon_capture  # noqa: E402
import presentmon_gate  # noqa: E402

SESSION = 'magic600-d02-capture'
OUT_ROOT = ROOT / 'work' / 'gate-d02-pm'
ROW_RECORD = 'pm-row.json'
PRESENTMON_SETTLE_S = 3.0
COLD_WAIT_MAX_S = 600.0
GPU_EVENT_EXIT = 6
# The motion runs longer than its written waits: each non-wait step takes a frame and each wait ends on a frame. The
# repeat blocks of the gate scripts stretch by about 3 % (one twist per second) and 10 % (a twist and three camera
# drags per second); the run's time limit allows 20 %.
STRETCH = {False: 1.03, True: 1.10}
LIMIT_STRETCH = 1.2
# Minutes per run outside the motion, from the sitting of 27 November 2026 (docs/progress/1.0/adr-d02-gate-results.md:
# each deep-2 row took about 11.1 minutes for 70 s of motion, mostly the reopen and the close; G3 at wj-ia-300 about
# 1.6 minutes), and the route's own extra (the cold pause, PresentMon's start and stop, the clock log, the event read).
OVERHEAD_MIN = {'deep-2': 9.9, 'wj-ia-300': 0.5, 'wj-ia-end': 0.5}
ROUTE_EXTRA_MIN = 0.5
# The sitting plan (adr-d02-gate-results.md "Rerun sitting plan"): the D02 reruns, then R5's admission runs for rows 1
# to 4, the heaviest last. Occlusion is not here: whether it runs again is settled by the rescore (gate_d02.py).
PLAN = ('G3', 'G1', 'G9', 'G8', 'G4', 'G6', 'G11S', 'G5S', 'G10S', 'G7T', 'RPI79')
OCCLUSION_MIN = 17.0
REQUIRED_DECLARED = {'overclock': ('off', 'on'), 'frame_generation': ('false', 'true')}


def trace(short=False):
    seconds, warmup = ((presentmon_gate.SHORT_TRACE_S, presentmon_gate.SHORT_WARMUP_S) if short
                       else (presentmon_gate.TRACE_S, presentmon_gate.WARMUP_S))
    return {'seconds': seconds, 'warmup': warmup, 'window': seconds - warmup, 'short': bool(short)}


def run_minutes(row, short=False):
    """The estimated minutes of one run of `row` (DRAFT: from the 27 November sitting's pace)."""
    spec = presentmon_gate.ROWS[row]
    motion = trace(short)['seconds'] * STRETCH[spec['turns']] / 60
    return OVERHEAD_MIN.get(spec['state'], OVERHEAD_MIN['deep-2']) + motion + ROUTE_EXTRA_MIN


def sitting_plan(rows=PLAN, runs=presentmon_gate.RUNS_MIN):
    """[(row, runs, minutes for the row)], and the total minutes without and with an occlusion rerun."""
    entries = [(row, runs, round(run_minutes(row) * runs, 1)) for row in rows]
    total = round(sum(minutes for _, _, minutes in entries), 1)
    return entries, total, round(total + OCCLUSION_MIN, 1)


def hours(minutes):
    whole = int(round(minutes))
    return f'{whole // 60} h {whole % 60:02d} min'


def command(row, foreground=True):
    return (f"python -B tools/perf/d02/presentmon_run.py run --row {row}{' --foreground' if foreground else ''} "
            '--declare overclock=off --declare frame_generation=false')


def parse_declared(values):
    """--declare KEY=VALUE pairs; the required keys with their allowed values; frame_generation as a bool."""
    declared = {}
    for value in values or ():
        key, sep, text = value.partition('=')
        if not sep or not key.strip() or not text.strip():
            raise ValueError(f'--declare takes KEY=VALUE, not {value!r}')
        declared[key.strip()] = text.strip().lower()
    for key, allowed in REQUIRED_DECLARED.items():
        if declared.get(key) not in allowed:
            raise ValueError(f"--declare {key}={'|'.join(allowed)} is required (the owner's statement; this tool "
                             'changes no setting)')
    declared['frame_generation'] = declared['frame_generation'] == 'true'
    return declared


def capture_seconds(state, trace_spec):
    """PresentMon's timed length: the reopen, the motion, the close and two minutes, within the wrapper's maximum."""
    import gate_d02
    limit = run_limit(state, trace_spec, gate_d02)
    return min(int(limit + 120), presentmon_capture.SECONDS_MAX)


def run_limit(state, trace_spec, gate_d02):
    return (gate_d02.REOPEN_S.get(state, 120.0) + trace_spec['seconds'] * LIMIT_STRETCH
            + gate_d02.CLOSE_S.get(state, 90.0))


def presentmon_command(executable, output, seconds, process_name):
    command_line = presentmon_capture.build_command(executable, output, seconds, process_name=process_name,
                                                    session=SESSION)
    problems = presentmon_capture.check_command(command_line)
    if problems:
        raise ValueError('the PresentMon command is not acceptable: ' + '; '.join(problems))
    return command_line


def stop_command(executable):
    return [str(executable), '--session_name', SESSION, '--terminate_existing_session']


def portable(command_line):
    """A command line without private paths: every path reduced to its name."""
    return [Path(part).name if index == 0 or '/' in part or '\\' in part else part
            for index, part in enumerate(map(str, command_line))]


@dataclass
class Hooks:
    """The outside world of a run; the tests replace every member."""
    popen: object = subprocess.Popen
    run: object = subprocess.run
    sleep: object = time.sleep
    monotonic: object = time.monotonic
    snapshot: object = gate_conditions.snapshot
    moment: object = gate_conditions.moment
    gpu_events: object = gate_conditions.gpu_events
    utc_now: object = gate_conditions.utc_now
    launch: object = None
    cold: object = None
    out: object = print


def launch_shell(name, path, out, state, build, limit, foreground, env_extra):
    """d02_run's run through gate_d02's launcher and VRAM sampler, with the row's own environment added."""
    import d02_run
    import gate_d02
    memory = gate_d02.GpuMemory()
    d02_run.RUN_TIMEOUT_S = max(d02_run.RUN_TIMEOUT_S, limit)
    base = gate_d02.gated_launcher(lambda process: memory.start(process.pid))

    def launcher(arguments, popen, out_stream):
        def extra(args, cwd, env, **options):
            return popen(args, cwd, {**env, **env_extra}, **options)
        return base(arguments, popen=extra if env_extra else popen, out_stream=out_stream)

    try:
        code, record = d02_run.run(name, out, build, state, launcher=launcher, path=path,
                                   foreground=gate_d02.gate_row.take_foreground if foreground else None)
    finally:
        memory.stop()
    if out.is_dir():
        (out / gate_d02.VRAM).write_text(''.join(json.dumps(s) + '\n' for s in memory.samples), encoding='utf-8',
                                         newline='\n')
    return code, record, memory.error


def wait_cold(product, build, hooks):
    """Waits until no product process runs and PAUSE_S have passed since the previous exit; the seconds waited, or
    None when the machine did not become cold within COLD_WAIT_MAX_S."""
    if hooks.cold is not None:
        return hooks.cold()
    import build_product
    import launch
    machine = launch.Machine()
    images = {product['godot']['executable'], str(build / build_product.RUNTIME)}
    began = hooks.monotonic()
    while hooks.monotonic() - began < COLD_WAIT_MAX_S:
        gap = launch.seconds_since_previous_exit(machine, launch.LAST_EXIT)
        if (gap is None or gap >= presentmon_gate.PAUSE_S) and not launch.product_running(machine, images):
            return round(hooks.monotonic() - began, 1)
        hooks.sleep(1.0)
    return None


def product_build(build):
    """The product build folder and its record (renderer/shell/build_product.py's product.json)."""
    import build_product
    folder = build.resolve() if build else build_product.newest()
    if folder is None:
        raise ValueError(f'no product build under {build_product.BUILD_ROOT}; run renderer/shell/build_product.py')
    record = json.loads((folder / build_product.RECORD).read_text(encoding='utf-8'))
    return folder, record


def stop_presentmon(process, executable, hooks):
    """Ends the capture: the session is terminated if PresentMon still runs; its exit code, or None if killed."""
    if process.poll() is None:
        try:
            hooks.run(stop_command(executable), stdin=subprocess.DEVNULL, capture_output=True, timeout=60, check=False,
                      creationflags=gate_conditions.CREATE_NO_WINDOW if os.name == 'nt' else 0)
        except (OSError, subprocess.SubprocessError):
            pass
        try:
            process.wait(30)
        except subprocess.TimeoutExpired:
            process.kill()
            return None
    return process.poll()


def run_once(row, out, trace_spec, declared, *, state, build, product, resolution, foreground, presentmon,
             smi, hooks):
    """One cold run of `row` into the new folder `out`: (its score, the GPU driver events after it)."""
    import gate_d02
    spec = presentmon_gate.ROWS[row]
    state = state or spec['state']
    waited = wait_cold(product, build, hooks)
    if waited is None:
        raise ValueError('the machine did not become cold: a product process still runs, or the previous exit is '
                         f'less than {presentmon_gate.PAUSE_S} s ago, after {COLD_WAIT_MAX_S:.0f} s')
    window = gate_d02.window_size(resolution)
    script, path = gate_d02.prepare(spec['script'], out, trace_spec['seconds'], window['resolution'], state,
                                    spec['sweeps'])
    limit = run_limit(state, trace_spec, gate_d02)
    since = hooks.utc_now()
    start = hooks.snapshot(smi)
    capture = out.parent / f'{out.name}.presentmon.csv'
    clocks_file = out.parent / f'{out.name}.clocks.csv'
    clock = gate_conditions.ClockLog(smi, clocks_file, popen=hooks.popen)
    clock.start()
    godot = Path(product['godot']['executable']).name
    command_line = presentmon_command(presentmon, capture, capture_seconds(state, trace_spec), godot)
    hooks.run(stop_command(presentmon), stdin=subprocess.DEVNULL, capture_output=True, timeout=60, check=False,
              creationflags=gate_conditions.CREATE_NO_WINDOW if os.name == 'nt' else 0)
    process = hooks.popen(command_line, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                          creationflags=gate_conditions.CREATE_NO_WINDOW if os.name == 'nt' else 0)
    hooks.sleep(PRESENTMON_SETTLE_S)
    code, record, vram_error = (2, {'mismatches': ['PresentMon exited at its start']}, None)
    try:
        if process.poll() is None:
            code, record, vram_error = (hooks.launch or launch_shell)(
                spec['script'], path, out, state, build, limit, foreground, dict(spec.get('env') or {}))
    finally:
        presentmon_code = stop_presentmon(process, presentmon, hooks)
        clock.stop()
    finish = hooks.moment()
    events, unread = hooks.gpu_events(since)
    out.mkdir(parents=True, exist_ok=True)
    for source, name in ((capture, presentmon_gate.CAPTURE), (clocks_file, presentmon_gate.CLOCKS),
                         (path, path.name)):
        if source.is_file():
            source.replace(out / name)
    conditions = {
        'format': presentmon_gate.CONDITIONS_FORMAT, 'row': row, 'script': spec['script'], 'state': state,
        'state_overridden': state != spec['state'], 'trace': trace_spec, 'declared': declared,
        'window': window, 'foreground': foreground, 'grip_cap': script.get('grip_cap'),
        'environment_added': sorted(spec.get('env') or {}), 'cold_wait_s': waited,
        'build': {'folder': build.name, 'identity': product.get('identity')},
        'start': start, 'end': finish, 'run': {'code': code, 'mismatches': list(record.get('mismatches') or [])},
        'vram_error': vram_error,
        'capture': {'command': portable(command_line), 'exit_code': presentmon_code, 'process_name': godot,
                    'complete': presentmon_capture.complete_csv(out / presentmon_gate.CAPTURE)},
        'clock_log': {'command': None if clock.command is None else portable(clock.command), 'error': clock.error},
        'gpu_events': events, 'gpu_events_unread': unread,
        'evidence': ('actual Windows/DirectX on this machine; gate evidence only from the owner\'s sitting, a full '
                     'trace and the row\'s own state')}
    (out / presentmon_gate.CONDITIONS).write_text(json.dumps(conditions, indent=2) + '\n', encoding='utf-8',
                                                  newline='\n')
    return presentmon_gate.score_run(out, spec), events


def run_rows(rows, args, declared, hooks, presentmon=None, smi=None):
    """Runs each row's cold runs in order; the exit code of the last row, or GPU_EVENT_EXIT at the first event."""
    build, product = product_build(args.build)
    if presentmon is None:
        found = presentmon_capture.installed()
        if found['path'] is None or not found['version_ok']:
            raise ValueError('PresentMon 2.6.0.0 is not installed at its pinned version (presentmon_capture.py)')
        if not presentmon_capture.administrator():
            raise ValueError('a capture needs an administrator PowerShell started on the desktop')
        presentmon = found['path']
    smi = gate_conditions.nvidia_smi() if smi is None else smi
    if smi is None:
        raise ValueError('nvidia-smi is missing: the clock log and the driver version cannot be recorded')
    trace_spec = trace(args.short_trace)
    root = Path(args.out_root).resolve()
    code = 0
    for row in rows:
        folder = root / f"{row.lower()}-{time.strftime('%Y%m%dT%H%M%S')}"
        if folder.exists():
            raise ValueError(f'{folder.name} exists; a row folder must be new')
        folder.mkdir(parents=True)
        folders, runs = [], []
        for index in range(1, args.runs + 1):
            out = folder / f'run-{index}'
            hooks.out(f'D02_PM_RUN row={row} run={index}/{args.runs} folder={out.name}')
            score, events = run_once(row, out, trace_spec, declared, state=args.state, build=build, product=product,
                                     resolution=args.resolution, foreground=args.foreground, presentmon=presentmon,
                                     smi=smi, hooks=hooks)
            folders.append(out)
            runs.append(score)
            hooks.out(presentmon_gate.run_line(score))
            if events:
                hooks.out(f'D02_PM_STOP row={row} run={index}: GPU driver event(s) '
                          + '; '.join(f"{e['log']} {e['provider']} {e['id']} at {e['time']}" for e in events)
                          + ': the sitting stops here')
                return GPU_EVENT_EXIT
        record, _ = presentmon_gate.build(row, folders, [str(f) for f in folders])
        try:
            presentmon_gate.evidence.write_record(folder / ROW_RECORD, record)
        except OSError as error:
            hooks.out(f'presentmon_run: the row record was not written: {error}')
            return 1
        hooks.out(record['result']['line'])
        presentmon_gate.evidence.report(record, sys.stdout if hooks.out is print else _Writer(hooks.out))
        code = presentmon_gate.evidence.exit_code(record)
    return code


class _Writer:
    def __init__(self, out):
        self.out = out

    def write(self, text):
        if text.strip():
            self.out(text.rstrip('\n'))

    def flush(self):
        pass


def check(rows, out=print, installed=presentmon_capture.installed, is_admin=presentmon_capture.administrator,
          smi_finder=gate_conditions.nvidia_smi, newest=None):
    """The prerequisites a sitting needs, checked without starting anything; 0 when all hold, else 1."""
    import d02_run
    import gate_d02
    problems = []
    found = installed()
    out(f"PresentMon: {found['found']}; version {found['version'] or 'unknown'} (pinned "
        f'{presentmon_capture.PINNED_VERSION})')
    if found['path'] is None or not found['version_ok']:
        problems.append('PresentMon 2.6.0.0 is missing or not the pinned version')
    admin = is_admin()
    out(f"administrator: {'yes' if admin else 'no'} (a capture needs it)")
    if not admin:
        problems.append('not an administrator shell')
    smi = smi_finder()
    out(f"nvidia-smi: {smi.name if smi else 'missing'}")
    if smi is None:
        problems.append('nvidia-smi is missing')
    else:
        out('clock log: ' + subprocess.list2cmdline(portable(gate_conditions.clock_command(smi, 'clocks.csv'))))
    if newest is None:
        import build_product
        newest = build_product.newest
    build = newest()
    out(f"product build: {build.name if build else 'none'}")
    if build is None:
        problems.append('no product build (renderer/shell/build_product.py)')
    for row in rows:
        spec = presentmon_gate.ROWS[row]
        path = d02_run.SCRIPTS / f"{spec['script']}.json"
        if not path.is_file():
            problems.append(f'{row}: no script {path.name}')
            continue
        script = json.loads(path.read_text(encoding='utf-8'))
        try:
            d02_run.expand_repeat(script, presentmon_gate.TRACE_S)
        except ValueError as error:
            problems.append(f'{row}: {error}')
        if spec['sweeps'] and not any(s.get('command') == 'grip.select' for s in script['steps']):
            problems.append(f'{row}: sweeps but selects no grip cap')
        if spec['script'] not in d02_run.EXPECT:
            problems.append(f'{row}: d02_run does not know {spec["script"]}')
        if not (d02_run.FIXTURES / spec['state'] / 'fixture.json').is_file():
            problems.append(f"{row}: no session fixture of {spec['state']} (renderer/shell/build_d02_fixtures.py "
                            f"--state {spec['state']})")
        seconds = capture_seconds(spec['state'], trace())
        out(f"{row}: {spec['script']} at {spec['state']}, {spec['panes']} pane(s), sweeps {spec['sweeps']}, "
            f"turns {spec['turns']}, capture {seconds} s, about {run_minutes(row):.1f} min per run")
    out('presentmon: ' + subprocess.list2cmdline(portable(presentmon_command(
        found['path'] or Path('PresentMon-2.6.0-x64.exe'), Path('run-1.presentmon.csv'), 600,
        'Godot_v4.7.2-stable_mono_win64.exe'))))
    for problem in problems:
        out('  missing: ' + problem)
    out(f"check: {'ok' if not problems else f'{len(problems)} problem(s)'}")
    return 0 if not problems else 1


def plan(out=print):
    entries, total, with_occlusion = sitting_plan()
    for index, (row, runs, minutes) in enumerate(entries, 1):
        spec = presentmon_gate.ROWS[row]
        out(f"{index}. {row} ({spec['state']}, {runs} cold runs, about {minutes:.1f} min): {command(row)}")
    out(f'total: about {total:.0f} min ({hours(total)}); with an occlusion rerun about {with_occlusion:.0f} min '
        f'({hours(with_occlusion)})')
    return 0


def main(argv=None, hooks=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest='mode', required=True)
    checking = sub.add_parser('check', help='check the prerequisites; start nothing')
    checking.add_argument('--row', action='append', choices=sorted(presentmon_gate.ROWS))
    sub.add_parser('plan', help='print the sitting plan; start nothing')
    for name in ('run', 'sitting'):
        mode = sub.add_parser(name)
        if name == 'run':
            mode.add_argument('--row', action='append', required=True, choices=sorted(presentmon_gate.ROWS))
            mode.add_argument('--runs', type=int, default=presentmon_gate.RUNS_MIN, choices=(1, 2, 3))
            mode.add_argument('--short-trace', action='store_true',
                              help='a 30 s trace for a dry run; never gate evidence')
            mode.add_argument('--state', help="override the row's state (a dry run; never gate evidence)")
            mode.add_argument('--resolution', help="the window size, WxH (default: the display's native size)")
        mode.add_argument('--declare', action='append', default=[], metavar='KEY=VALUE',
                          help='overclock=off|on and frame_generation=false|true are required')
        mode.add_argument('--build', type=Path, help='the product build (default: the newest)')
        mode.add_argument('--foreground', action='store_true',
                          help='the window takes the foreground once at the start, never topmost (the sitting only)')
        mode.add_argument('--out-root', type=Path, default=OUT_ROOT, help='the folder for the rows\' folders')
    args = parser.parse_args(argv)
    if args.mode == 'check':
        return check(args.row or list(PLAN))
    if args.mode == 'plan':
        return plan()
    if args.mode == 'sitting':
        args.row, args.runs, args.short_trace, args.state, args.resolution = list(PLAN), presentmon_gate.RUNS_MIN, \
            False, None, None
    try:
        declared = parse_declared(args.declare)
        return run_rows(args.row, args, declared, hooks or Hooks())
    except (ValueError, OSError) as error:
        print(f'presentmon_run: {error}')
        return 2


if __name__ == '__main__':
    sys.exit(main())
