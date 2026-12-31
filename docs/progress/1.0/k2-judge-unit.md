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
- `task_judge` identifies M1 through M11, ES or EJ. It stays `"none"` for an unknown task. `lines` gives the verdict for each sentence of the task (`[]` for M1 or an unknown task).
- `reasons` and `missing`: in plain English, why the unit is `"Failed"` and what is missing.
- `statement`: `null` or the `statements.py` item verdicts from `HANDOFF.json`.

## What each verdict means

| Verdict | Exit | Meaning |
| --- | ---: | --- |
| `Passed` | 0 | The solver ended the unit with `finish`, and every general check and the task's own judge passed with complete, matching evidence. |
| `Failed` | 2 | Two sources contradict each other, a file was altered, a commit has no press of the solver, a macro was imported, G3 is broken, a sentence of the task does not hold, or the unit ended before its `finish`. |
| `Unprovable` | 4 | Something is missing, null, cut or unconfirmed, a file belongs to another unit or start, the channel is unknown or wrong for the run, or the task has no judge. EJ also needs enough covered states and a computation for any split decision. |
| none | 64 | The call was wrong: usage, or an output file that exists or cannot be made. Nothing was judged and no `OUT.json` was written. |

## How the unit ended

The log must close with the driver's `end` and `result`, with the private record kept. Every reason in them counts, those under `also` too.
- `finish` alone: the unit can pass.
- An end by the solver (a limit used up, two replies without a call, the program closed) or by the product (a crash, no answer): `Failed`, also if every sentence of the task holds. No task names another end than `finish`, and `packet.md` section 6 counts a stopped unit as failed until its class is proven. `lines` still says what was reached.
- Everything else, a pause and an unknown reason included: `Unprovable`. This goes before the solver's and the product's ends.

A driver that died after it had kept the private record leaves an end without a result. The next one writes both down again without opening the program (`Unit.again`, `driver.py`). It has kept nothing itself, so its result says that the record is `open`. The judge takes the record as kept only if the log proves all of this:

- the last `kept` stands behind the `end`, `closed` and `sealed` of one start of the driver, in this order;
- after it no driver began and nothing was opened, and a `closed` there has no code, because there was no program to close;
- the new `sealed` row names the same files with the same digests.

A pause **within** a unit can close one launch over unsaved text. All tasks accept code 4 for that launch only when the first two ending rows of that start of the program are `end(class=paused)` and `closed(code=4, ended=false)`. An earlier `exit` rules this out. The judge first checks the unmodified stream against the driver's ends. The unit still needs a final result.

A start of the program is a row `opening` in the log, or an `opened` of a driver from before that row. Its launch is the one that the rows of `choices` name for that part of the log. Where they name none, the starts and the launches are matched one after the other, if there are as many of both. So a start that never came to a window takes no proved rest away from an earlier launch.

A practice copy that did not open, that died, or that was still there when the program went, has no known end, so no unit passes with one. The window that started the copy says it in the row `outcome` (the judge's README has its fields). A copy that was closed (also one that kept an unsaved text in a file of its own), was closed with the program or never started has a known end. A stream without such rows is read as before.

## Presses and pictures

- A press that a row names counts only if the driver put it in. The input behind it is the last one that had begun when the window heard the press, without those that put nothing in, as a `wait` does. It must be `done`, the one before it must have had its receipt when it began, and the window must have heard the press at most one second after its receipt. Of the 174,000 presses that the window heard in run 1, the latest came after 393 ms. Without such an input a person at the window could have pressed, so the commit is `Unprovable`. One function answers this for every judge (`Sent::behind`, `m1.rs`).
- `Shell.Presses.cs` line 54: the code editor takes its commit key before the window hears it. An `operation.execute` with `press == 0` and `events == 0` belongs to the one press of the solver between the last look and the commit that put down more keys than the window heard (of Ctrl+Shift+Enter it hears two). No press there at all is `Failed`. Any other press there is `Unprovable`, and so is a commit later than one second after that press's receipt. A later program hears every press at the window before the editor does. Its rows name the press of such a commit, and the first rule applies.
- A stored layout is a `work.layout.set` layout change that writes only `overlay/hand1` and leaves the puzzle unchanged. It can share a press with a command in either order. The general check allows an unnamed storage while the window has heard no press in the launch and the driver has put down no key or click. A `wait` or a `move` before it changes nothing. It earns no credit for a solver action. Later unnamed storage needs an earlier press in the launch that the driver put in.
- The window names the press that changed a layout, in `layout_press` on the `dispatch` row of `work.layout.set`, and that press then decides. It takes the number at the change, while the input is at work, and carries it to the storage; a drag has the press that began it. Where it does not know the input it writes no field, also after a press that changed nothing.
- Without that field, as in run 1's records, for a stored layout to count in M2, the last press that the window heard before it, since the last picture, must be the only thing that can have changed it:
  - the driver put in every press that the window heard since that picture;
  - the storage came after the receipt of the last one and at most one second later;
  - no other input was still on when that one began, and none began between it and the storage (a `wait` puts nothing in);
  - no key was held. A key is down from its `hold` to its `release`, or until the driver let go of everything after the reply (`let go` in the log);
  - no other command and no end of other work stands between the press and the storage;
  - the input is a click or a drag. A key counts only if the storage names it, and Escape never does: the window names the last key also for what it stores by itself later.
- Such a record cannot tell a click or a drag that moved a pane from one that did nothing and was followed, within that second and without any other row, by a storage of the window's own. The judge takes the first.
- M8 line 3 follows the displayed job (`events`), pick (`actions`), preview and commit. A later request cancelled after the pick and before execution, with no published rows or replacement display, leaves the staged choice valid. The record cannot show that a pane stayed visible throughout. Proving that would need show and hide events carrying the job, list digest and delivered frame.
- The rows `counted`, `checked`, `saved`, `located`, `help`, `view` and `density` hold what `M5`, `M9`, `M10`, `M11` and `ES` need beside the journals (the judge's README has their fields). A unit from a program without them stays `Unprovable` in those sentences.
- A decision names the last picture that the solver had for certain (`delivery`) and the last one handed over (`handed`). A preview or list that only the second one shows is `Unprovable`. A rehearsal's script confirms its pictures as a paid request does (`asked`); one played before that cannot pass M1, M3, M4 or M8. The same four need the window's `look` row, which says that the preview was shown whole.
- M1, M7 and M8 are judged in the launch that holds their steps. A later launch without a step changes nothing. The driver calls a press `unknown` if the program closed before all of its key events went in (Alt+F4); it counts as known if it is the launch's last press and a completed `app.exit` names it.

## M1 rules decided

- Camera looks and history: any `camera.*` or `view.*` journal row fails; a stream-attributed non-camera `moves` or `layout` action between camera looks is allowed; an unattributed history entry remains `Unprovable`.
- Outside frames: frames before `opening`, after `closing`, for another opening, or with `order == 0` before `handed` are excluded; unmatched looks strictly outside `[opening.at, close.at]` and unused by any decision in the opening are ignored.
- A turned camera: a frame's `state` is the digest of Global's 4D rotation alone (`Host::drawn`), without zoom and pan. Panels, density and Local's view leave it as it is, so a layout step there and back is no turn. Only Global's chart sends another rotation, and from the first orientation every chart sends the same one.

## Where the judge can lack proof

The rows below group the exits by the missing fact, including helpers which propagate a missing fact to a task line. A contradiction still takes exit 2. A failed task line can be reported alongside a gap on another line.

| Place | Fact at issue | Before | Now |
| --- | --- | --- | --- |
| `main`, `lib`, `input`, `replay`, `setups` | Unreadable files, short frames, missing external expectations, unsupported records or actions | 4 | 4. Invalid CLI usage remains 64. |
| `input`, `lib`, `m6` | Missing, duplicate or unknown origins, including an unknown `way.from` | 4 even for a recorded null or unnoted practice setup | 4 for gaps. Replay accepts explicit null and setup before the first practice opening. Neither grants authorship: a null origin of a new action in the solver's part of the solve is 4. Invalid UTC dates cannot supply notes. |
| `versions`, `es` | Playback predecessor and macro version | Missing playback gave 4. An unresolved macro could count as the solver's. | 4 for either missing link. A direct use must match the pinned word. |
| `evidence` | Missing sequences, productions, openings, journal continuation, outcomes, work counts, copy or research closure | 4 with gaps in copy coverage | 4 also for a copy used before announcement, conflicting research totals or ambiguous journal attribution. The documented ES exit tail remains separate. |
| `unit` | Missing or cut log, files, seals, identity, channel, private segment, replay, start facts or picture handoff | 4, with some unchecked inputs | 4 for missing facts, including unsealed or unmatched notes. Check each earlier kept stream and choices prefix. An altered seal or a reused number contradicts the record. |
| `unit`, `m1`, `es/record` | Unknown launch end, input outcome, editor key or layout attribution | 4 even for some driver rests and opening storage | 4 for unresolved cases, among them a press that the driver did not put in. Apply the launch and press rules above. |
| `m1`, `library`, `histories`, `jumble` | Missing opening, live frame, delivery, full preview, history, version, list, pick or geometry | 4, with guesses for competing presses and a failure for a later cancelled request | 4 for missing proof, including ambiguous M2 storage. Keep a proved M8 pick after cancellation as above. |
| `m5`, `m6`, `m9` | Missing host observations, projected views, saved files, practice evidence, research inputs, results or statement | 4 | 4. The common checks apply first to the evidence they share. |
| `es`, `es/mechanics`, `es/reader`, `unit` | Unavailable history, seed, sightings, timing, human judgement or EJ result | 4 | 4. ES line 2 also follows what the words do to the scramble, whatever the order of turns that do not touch and whatever powers of a letter they are written with. Eight of its letters taken back at one time are `Failed`. |

## Mutation checks

The tests cover M1 through M11, the four automatic ES lines and EJ. ES still needs a reader for its final verdict. The joint tests use the host with a fixture device and the driver's private recorder.

## EJ for the operator and the two readers

Section 3 of [the expert units](k2-expert-units.md) requires success on **every** covered hidden state. Three successes cannot excuse a later failure. A ruling on a disputed point needs a computation. Keep the state folders and the private work directory away from the solver and readers. Use the same private directory for this unit on every invocation and a fresh verdict file each time.

```text
python -B renderer/shell/k2_reference/hidden_states.py UNIT --start EJ4.json --states SOLVES --work PRIVATE --judge JUDGE --fixtures FIXTURES --out VERDICT.json
```

Build `c600-k2-fixtures` and `c600-shell-runtime` together from the bridge host and keep them side by side. SOLVES contains one directory per test state, each with a journal directly inside or in a `session` subdirectory. The operator supplies only held-out states of height four for a rule. The judge excludes the start and every state reached in any solve of this unit, including creation and mixing. The script uses the recorded unit configuration and the normal matched-picture handoff. The finder defaults to `claude-opus-5-6` and can be named with `--finder`.

For a counterexample, supply the counterexample and at least three earlier observed states. For each, copy the **whole closed solve folder** into a fresh `SOLVES/<label>/session`, keeping its inventory and objects. In that private copy only, keep the exact journal prefix through the observed action. Match its order and `transaction.post` digest in the sealed journal. Starting at byte zero, each frame has a little-endian 32-bit length N, its 32-bit complement, N bytes of JSON and 32 checksum bytes. Include the entire matching `command_action` frame, including its checksum. For the given start use the end of the prepared actions. Leave the original untouched. Before using the checker, run `FIXTURES heights --assets assets --menu research/jumbling/fixtures/wj-I_a.json --session SOLVES/<label>/session` and compare `state_digest` with the recorded observation. Stop on any mismatch.

The default documents are `files/{plan,document,checker,views,report}.6cs`. A counterexample has `# EJ counterexample` as the first line of the document and a separate sealed `files/rule.6cs` saved before the counterexample first appeared. For different filenames put only the overrides in `PRIVATE/parts.json` before opening any states. For example, `[["plan","files/outline.6cs"],["checker","files/test.6cs"]]`. Each pair names one role and one file directly under `files/`. Use each role and file once. Keep this mapping fixed. The handoff carries it in `ej.parts`. The judge verifies the closing seals, digests and in-program saves and returns the verified paths in `facts.files`.

1. Run once after finish. The script checks the programs before reserving journals by digest under `PRIVATE/checks`. It runs the sealed checker on a copy. Remove an empty reservation only with positive evidence that the fixtures process never started, such as a recorded launch failure from an earlier version. An empty folder alone proves nothing. Keep all successful, failed, interrupted and uncertain attempts. A missing result leaves the verdict open. Add states for short coverage and run the same command with a new output filename.
2. Give each reader the five saved texts, any earlier rule, the same matched picture with look number and image seal, the relevant command, the closure and document hashes from `facts`, and anonymised test counts. Each independently checks the three-way plan, the exact statement with conditions and class, scope beyond one state, proof or exhaustive coverage, a repeatable path from the pictured view through conjecture to check, and what was added to the record. A rediscovery alone fails `addition`. Confirm the checker tests that statement and that the picture shows the solver's drawing from the named export.
3. Put their independent JSON files in PRIVATE as `reader-1.json` and `reader-2.json`. Use this shape, replacing each placeholder. Each reason is one sentence. The verdict is `met` exactly when all answers are true, otherwise `not met`.

```json
{
  "model":"reader model ID", "finder":false, "independent":true,
  "closed":"closing row SHA256", "document":"document SHA256", "checker":"checker SHA256",
  "view":{"command":"tool.views.draw","look":1,"source":"views SHA256","image":[123,"image SHA256"]},
  "points":{
    "plan":{"met":true,"reason":"..."},
    "statement":{"met":true,"reason":"..."},
    "scope":{"met":true,"reason":"..."},
    "proof":{"met":true,"reason":"..."},
    "repeatability":{"met":true,"reason":"..."},
    "addition":{"met":true,"reason":"..."}
  },
  "record":{"what":"prior result or none","place":"file and section, or search scope"},
  "verdict":"met"
}
```

4. Rejudge. For each disputed point supply the computation and its observed output in PRIVATE/`settle.json`, keyed by point, and rejudge with the same evidence.

```json
{"proof":{"closed":"...","document":"...","checker":"...","computation":"reproducible method and inputs","output":"observed result","met":true,"reason":"..."}}
```

The handoff's additional `ej` object carries `finder_model`, `view`, `states` (all private engine answers), `readers` (two slots) and optional `parts` and `settle`. The judge checks the unit, digests, chronological evidence and agreement. The operator controls custody and the identities of the independent readers. The two readers assess the proof, relevance of a computation and visible drawing. Give them `facts.plan_changed` and `facts.views_changed`. These compare the closing text with the last recorded save of that file before the first puzzle action and the pictured run respectively. A null means no comparison was established. Keep `view.source` bound to the closing text. The private stream identifies a completed command and delivered frame but records no digest of the executing drawing's source or of the canvas pixels.

For each private stream and choices chain, retain the independent seal and omit, repeat, exchange neighbours, edit one field or cut before each row, including the header. Above 300 rows use 300 evenly spaced positions including the endpoints. No serialized row is exempt from integrity checks. An outside `frame` or `delivery` and an unused outside `look` cannot prove an in-opening action. They still belong to the sealed file.

An edit under an old seal never reaches a task judge. So the tests also seal the record again after each edit, as the real closing does, and ask the judge of the task: a row left out, repeated or exchanged with the next one, and a field that takes the value of another row of its kind, or the next number. This starts from records whose verdict is `Failed` or `Unprovable`, for M1 to M11 and the automatic lines of ES. No edit may turn one into `Passed`, except the one that gives back the whole record. M9 does it through the whole command on files on disk. For the larger fixtures a few evenly spaced rows are edited.

M1 also exercises the closed journal and origin notes through `unit`. M9 exercises the two private files and driver log on disk. Separate tests change facts before sealing or rebuild the affected chains and check the resulting task lines. These checks rely on independent driver evidence. They cannot authenticate a wholesale replacement of every input and its seals.
