# Judging one played K2 unit (`c600-k2-judge unit`)

`c600-k2-judge unit` judges one closed solver unit from the files that `play.py` leaves behind and writes one canonical JSON verdict outside the unit folder.

## Command

```text
python -B renderer/shell/k2_reference/handoff.py UNIT_FOLDER --out HANDOFF.json
c600-k2-judge unit UNIT_FOLDER --start START_FACTS --out OUT.json [--handoff HANDOFF.json] [--world WORLD_DIR] [--record RECORD_DIR]
```

Why the optional flags exist: `play.py` keeps the program's `world` and the private `record` folder outside `UNIT_FOLDER` so the solver cannot reach them, and `handoff.py` writes `HANDOFF.json` outside `UNIT_FOLDER` so the unit folder stays untouched. When `unit.json` stands in `UNIT_FOLDER`, `--world` and `--record` default from it (or from `world/` and `record/` inside `UNIT_FOLDER`), and `--handoff` defaults to `UNIT_FOLDER/handoff.json`.

## What goes in

- `UNIT_FOLDER`: the driver's `evidence/log-*.jsonl` hash chain, `evidence/ends-1.json`, `evidence/frames/`, and optionally `unit.json`.
- `START_FACTS` (`--start`): the `m600-k2-fixture/1` JSON written by `fixtures.py` (`task`, `state_digest`, `history`, `files_digest`, and `operands` for M3).
- `HANDOFF.json` (`--handoff`): the `c600-k2-handoff-1` JSON written by `handoff.py` from `pictures.py` and (when a wanted table is given) `statements.py`, carrying each `seen` row's `[journal_bytes, journal_sha256]` prefix so frame counts come from verified journal bytes rather than proximity.
- The closed solve folder(s) under `WORLD_DIR` and `stream.jsonl` + `choices.jsonl` under `RECORD_DIR`.

The judge builds every `EXPECT.json` for `replay` strictly from `ends-1.json` (checked against the driver's `record` `kept` file seals and closing `sealed` row) and `START_FACTS`, never from the judged solve copy.

## What comes out

`OUT.json` is one canonical JSON object (`format: "c600-k2-unit-1"`) with no machine paths:

- `unit`, `task`: unit name and task ID (or `null` if unreadable).
- `verdict`: `"Passed"`, `"Failed"`, or `"Unprovable"`.
- `general`: verdict of the common checks (log chain, private record, `evidence`, `replay`, start binding, G3 prepared-entry protection, solver presses, no imported macro).
- `task_judge`: `"M1"`, `"M2"`, `"M3"`, `"M4"`, `"M7"`, `"M8"`, or `"none"`.
- `lines`: per-sentence verdicts for multi-line task judges (`[]` for M1 or `"none"`).
- `reasons`: plain-English failure causes when `verdict` is `"Failed"`.
- `missing`: plain-English missing items when `verdict` is `"Unprovable"`.
- `statement`: `null` or the `statements.py` item verdicts from `HANDOFF.json`.

## What each verdict means

| Verdict | Exit | Meaning |
| --- | ---: | --- |
| `Passed` | 0 | Every general check and the task's own judge passed with complete, matching evidence. |
| `Failed` | 2 | Contradiction, damaged/cut/altered record, foreign unit/start/run, unexplained commit, imported macro, G3 violation, or a task pass rule failed. |
| `Unprovable` | 4 | Required evidence is missing, null, or unconfirmed, or the task (`M5`, `M6`, `M9`, `M10`, `M11`, `ES`, `EJ`) has no task-specific judge yet (its general part is still judged and fails with exit 2 if broken). |

## M1 rules decided

- Camera looks and history: any `camera.*` or `view.*` journal row fails; a stream-attributed non-camera `moves` or `layout` action between camera looks is allowed; an unattributed history entry remains `Unprovable`.
- Outside frames: frames before `opening`, after `closing`, for another opening, or with `order == 0` before `handed` are excluded; unmatched looks strictly outside `[opening.at, close.at]` and unused by any decision in the opening are ignored.
- Editor commit key (`Shell.Presses.cs` line 54): `operation.execute` with `press == 0` and `events == 0` is accepted only when no host `press` row exists in `[lo, route.at]` and a unique, unused solver `press` + `pressed(done)` in `choices.jsonl` explains it.
