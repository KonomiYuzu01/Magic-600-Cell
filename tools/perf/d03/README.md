# ADR-D03's device sitting

The owner's sitting on the owner's machine (RTX 4070 Laptop), in order, with one command. The rows are the
framework's: `docs/progress/1.0/adr-d03-build-framework.md`, section 2 "GS. The gate sitting" (rows 1 to 11) and
section 12.6 "The owner's sitting" (rows 12 to 84). ADR-D02's open PresentMon reruns (R5 rows 1 to 3,
`docs/architecture/1.0/renderer/ADR-R01-R5-jumble-rows.md`, section 4) run in the same sitting, last, so that the
owner sits once.

## Start

From the repository root, in an administrator PowerShell started on the desktop:

    & tools\perf\d03\sitting.ps1

The wrapper runs `tools\perf\d03\sitting.py` with the engine environment's Python (`tools\.venv\engine`), keeps the
machine awake while it runs, and refuses a run that includes the gate rows or the D02 reruns from a PowerShell that
is not an administrator one (PresentMon needs it).

To go on with a sitting that stopped (`q`, Ctrl+C, a closed console), give its stamp, the folder name under
`work\d03-sitting\` that the sitting printed:

    & tools\perf\d03\sitting.ps1 -Resume 20261212T091500Z

A resumed sitting keeps its build (HEAD and the build identity must be the ones it started with) and skips every
row, script and run it already holds. A row answered `s` is asked again.

Other switches: `-Only scripted|hand|gate|d02-r5` (the build check and that phase), `-DryRun` (prints every command,
creates and launches nothing), `-Rehearse` (the build check and the scripted rows only, for a free GitHub Windows
runner: it has no GPU, so its results rehearse the flow and are never evidence), `-Build <folder>`,
`-SkipBuildCheck` (for a dry run off Windows) and `-Seed <n>` (row 2's draw).

## What happens, in order

1. **The build.** The newest product build under `work\build\c9-product\` whose `product.json` names HEAD and a
   clean tree, verified part by part (`renderer/shell/build_product.py`'s `verify`). With none, the sitting builds
   one with `build_product.py` (about half an hour). Changes under `renderer`, `rust` or `assets` refuse the sitting.
   Then the D02 session fixtures the scripted rows and the D02 reruns need (`build_d02_fixtures.py`; a matching
   fixture is kept).
2. **The scripted rows, unattended.** Each script once through `renderer/shell/d02_run.py`, about a minute each.
   Leave the machine alone: a click into the window fails that script's run (the owner's window rule).
3. **The walkthrough, attended.** The hand rows are grouped by the window they need, so each window opens once:
   `--d02 --sample` on the base puzzle at the project's size, then at 1280x720, 1600x900 and 1920x1080, `--d02`
   alone, then a Jumble session with and without sample data, and the live Jumble session at 1280x720. A row that
   names no flags opens in the first. A row that needs two windows is asked in each. The window opens without the
   focus: click into it to act, and back into the console to answer:

   | Type | Means |
   |---|---|
   | `p` or `p <note>` | pass |
   | `f` or `f <note>` | fail |
   | `n <note>` | a note: the answer to the row's "say whether" questions, or a finding |
   | `s` | skip for now (asked again on resume) |
   | `o` | open the window again, after it closed |
   | `w` | watch the row's script play (row 77) |
   | `q` | stop; resume later |

   Every answer is saved at once. Row 23 (the cold start) is shown before the first window opens: time that start.
   Row 2 prints ten commands drawn from the palette's command list; reach them with the keyboard only in five
   minutes, then switch high contrast on. At the end of each window, close it with its close button.
4. **The gate rows, then the D02 reruns, unattended.** After the owner's start (Enter) and the owner's two
   declarations (is the overclock off, is frame generation off; recorded as said), each measured run waits for the
   quiet-machine gate (`work/experiments/c9-present-probe/run_probe.py --check-only`, up to 30 minutes; a wait that
   runs out is logged and the run goes on). Leave the machine alone until the summary prints.
   - D03's gate rows (11, the frame-rate half of 13, and 24) run by the method of `renderer/shell/gate_d02.py` and
     `tools/perf/d02/gate_row.py` once `rows.json` names their `gate_d02.py` row. No gate script carries them yet, so
     today they are recorded as missing.
   - ADR-D02's R5 reruns: scenes G4, G5 (route row G5S), G6, G7 (G7T), G10 (G10S) and G11 (G11S), each three cold
     runs of `tools/perf/d02/presentmon_run.py run --runs 1` (a 192 s trace with PresentMon, the gate's conditions,
     a clock log and the build identity with each run), scored together by `presentmon_gate.py`. R5 row 4 (G1, G9,
     G8 and RPI79) waits for D02-18, and row 5 has no geometry; the sitting prints both reasons. A GPU driver event
     stops the D02 part. About four hours.

## Results

`work\d03-sitting\<stamp>\`:

- `answers.json`: every answer, script result, gate result and D02 run as it happens;
- `summary.md` and `summary.json`: every row 1 to 84 with its kind and its result (pass, fail, note, skip, missing,
  not run), the counts by kind and result, the D02 scenes with their verdict lines, the head and the build identity;
- `sitting.log`: one line per step (UTC time, step, exit code, run folder, note);
- `scripted\`, `hand\`, `gate\`, `d02-r5\`: each run's own folder and its console log.

The folder is under `work\`, which Git ignores. Scripted rows prove nothing about Windows input; a rehearsal or a
headless run proves nothing about the product.

## The rows

`rows.json` is generated: `python -B tools/perf/d03/make_rows.py` writes it from the framework, and `--check` says
whether it is current. Each row keeps the framework's text verbatim and is cut into parts at verbatim markers; each
part is `scripted` (scripts that exist in `renderer/shell/d02_scripts/`), `hand` (with the windows it needs),
`gate`, or `missing` (a named script that is not in the tree; nothing stands in for it). `tests/test_d03_sitting.py`
checks the rows against the framework and the runner's phases headless.

| File | What it is |
|---|---|
| `sitting.ps1` | The owner's one command: the engine environment's Python, the administrator check, no sleep |
| `sitting.py` | The runner: the build check, the scripted rows, the walkthrough, the gate rows, the D02 reruns, the summary |
| `rows.json` | The sitting's rows and windows, and the D02 scenes (generated) |
| `make_rows.py` | Writes and checks `rows.json` from the framework and `tools/perf/d02/presentmon_gate.py`'s rows |
