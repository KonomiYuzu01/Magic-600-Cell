# Judging one played K2 unit (`c600-k2-judge unit`)

`c600-k2-judge unit` judges one closed solver unit from the files that `play.py` leaves behind and writes one canonical JSON verdict outside the unit folder.

## Command

```text
python -B renderer/shell/k2_reference/handoff.py UNIT_FOLDER --out HANDOFF.json
c600-k2-judge unit UNIT_FOLDER --start START_FACTS --out OUT.json [--handoff HANDOFF.json] [--world WORLD_DIR] [--record RECORD_DIR]
```

Why the optional flags exist: `play.py` keeps the program's `world` and the private `record` folder outside `UNIT_FOLDER` so the solver cannot reach them, and `handoff.py` writes `HANDOFF.json` outside `UNIT_FOLDER` so the unit folder stays untouched. When `unit.json` stands in `UNIT_FOLDER`, `--world` and `--record` default from it (or from `world/` and `record/` inside `UNIT_FOLDER`). `--handoff` has no default: without it a task with a judge is `Unprovable`. For the units that `rehearse.py` played, `python -B renderer/shell/k2_reference/judge_runs.py PLAYED_FOLDER... --judge EXE` does both for `M1` to `M11` and writes each verdict into `report.md`. It also makes the wanted table of `M9`, whose item is `verdict`, and that of `M5` from the `facts` of a first judging (`place`, `name`, `in_layer`), so `M5` is judged twice.

## What goes in

- `UNIT_FOLDER`: the driver's `evidence/log-*.jsonl` hash chain, `evidence/ends-1.json`, `evidence/frames/`, and optionally `unit.json`.
- `START_FACTS` (`--start`): the `m600-k2-fixture/1` JSON written by `fixtures.py` (`task`, `state_digest`, `history`, `prepared`, `files_digest`, and `operands` for M3, M5 and M11). G3 protects the first `history` entries, the moves. The solver's own entries follow all of `prepared`, so M11 may undo the layout step of its start.
- `HANDOFF.json` (`--handoff`): the `c600-k2-handoff-1` JSON written by `handoff.py` from `pictures.py` and (when a wanted table is given) `statements.py`, carrying each `seen` row's `[journal_bytes, journal_sha256]` prefix so frame counts come from verified journal bytes rather than proximity.
- The closed solve folder(s) under `WORLD_DIR` and `stream.jsonl` + `choices.jsonl` under `RECORD_DIR`.
- The judge builds every `EXPECT.json` for `replay` strictly from `ends-1.json` (checked against the driver's `record` `kept` file seals and closing `sealed` row) and `START_FACTS`, never from the judged solve copy.

## What comes out

`OUT.json` is one canonical JSON object (`format: "c600-k2-unit-1"`) with no machine paths:

- `unit`, `task`: unit name and task ID (or `null` if unreadable); `channel`: who played it, by the log's `pins` (`script`, `paid` or `subscription`; a rehearsal from before the log said it has it from `unit.json`); `end`: the reason that ended the unit, as `driver.py` names it, or `null` if nobody can trust the evidence.
- `verdict`: `"Passed"`, `"Failed"`, or `"Unprovable"`.
- `general`: verdict of the common checks (log chain, private record, `evidence`, `replay`, start binding, G3 prepared-entry protection, solver presses, no imported macro).
- `task_judge`: `"M1"` to `"M11"`, `"ES"`, or `"none"` for `EJ`; `lines`: its verdict for each sentence of the task (`[]` for M1 or `"none"`).
- `reasons` and `missing`: in plain English, why the unit is `"Failed"` and what is missing.
- `statement`: `null` or the `statements.py` item verdicts from `HANDOFF.json`.

## What each verdict means

| Verdict | Exit | Meaning |
| --- | ---: | --- |
| `Passed` | 0 | The solver ended the unit with `finish`, and every general check and the task's own judge passed with complete, matching evidence. |
| `Failed` | 2 | Two sources contradict each other, a file was altered, a commit has no press of the solver, a macro was imported, G3 is broken, a sentence of the task does not hold, or the unit ended before its `finish`. |
| `Unprovable` | 4 | Something is missing, null, cut or not confirmed, a given file belongs to another unit or start, a script played a unit with the name of a solver's run (or a model a rehearsal, or nobody says who), or the task (`EJ`, whose result two readers judge) has no judge of its own (its general part is still judged). |
| none | 64 | The call was wrong: usage, or an output file that exists or cannot be made. Nothing was judged and no `OUT.json` was written. |

## How the unit ended

The log must close with the driver's `end` and `result`, with the private record kept. Every reason in them counts, those under `also` too.
- `finish` alone: the unit can pass.
- An end by the solver (a limit used up, two replies without a call, the program closed) or by the product (a crash, no answer): `Failed`, also if every sentence of the task holds. No task names another end than `finish`, and `packet.md` section 6 counts a stopped unit as failed until its class is proven. `lines` still says what was reached.
- Everything else, a pause and an unknown reason included: `Unprovable`. This goes before the solver's and the product's ends.

## Presses and pictures

- `Shell.Presses.cs` line 54: the code editor takes its commit key before the window hears it. An `operation.execute` with `press == 0` and `events == 0` belongs to the one press of the solver between the last look and the commit that put down more keys than the window heard (of Ctrl+Shift+Enter it hears two). No press there at all is `Failed`. Any other press there is `Unprovable`.
- The window stores its own layout (`work.layout.set`) after the press that changed it and often names none. For `M5`, `M9`, `M11` and `EJ` such a step holds if the window heard an input of the solver before it in the same launch, and is `Unprovable` without one. The judges of `M1` to `M4`, `M7` and `M8` call it `Unprovable`, never `Failed`, if the solver pressed something before it. `M6` and `M10` do not count it, and `ES` counts only what changes the puzzle. So a layout that names no press is no gap in `M5`, `M9`, `M10`, `M11` or a long unit once the solver has pressed something.
- The rows `counted`, `checked`, `saved`, `located`, `help`, `view` and `density` hold what `M5`, `M9`, `M10`, `M11` and `ES` need beside the journals (the judge's README has their fields). A unit from a program without them stays `Unprovable` in those sentences.
- A decision names the last picture that the solver had for certain (`delivery`) and the last one handed over (`handed`). A preview or list that only the second one shows is `Unprovable`. A rehearsal's script confirms its pictures as a paid request does (`asked`); one played before that cannot pass M1, M3, M4 or M8. The same four need the window's `look` row, which says that the preview was shown whole.
- M1, M7 and M8 are judged in the launch that holds their steps. A later launch without a step changes nothing. The driver calls a press `unknown` if the program closed before all of its key events went in (Alt+F4); it counts as known if it is the launch's last press and a completed `app.exit` names it.

## M1 rules decided

- Camera looks and history: any `camera.*` or `view.*` journal row fails; a stream-attributed non-camera `moves` or `layout` action between camera looks is allowed; an unattributed history entry remains `Unprovable`.
- Outside frames: frames before `opening`, after `closing`, for another opening, or with `order == 0` before `handed` are excluded; unmatched looks strictly outside `[opening.at, close.at]` and unused by any decision in the opening are ignored.
- A turned camera: a frame's `state` is the digest of Global's 4D rotation alone (`Host::drawn`), without zoom and pan. Panels, density and Local's view leave it as it is, so a layout step there and back is no turn. Only Global's chart sends another rotation, and from the first orientation every chart sends the same one.
