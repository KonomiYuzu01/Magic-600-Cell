# Stage 3: what the catalogue player found (S3-05, lane A)

The player presses every entry of the scenario catalogue in the real host, without a window and with the fake render core. This page reports its round of 1 January 2027 on the join of the player with the repairs of `claude/k2-player-repairs` (release build, Linux, 413 s beside another suite; 291 s alone in an earlier round). Against the round of 31 December 2026 on `d1adc39f`, 19 entries of five repaired findings go as stated now, and no other entry changed its result. It is headless evidence: it says nothing about Windows, DirectX, the picture or the input. The rules of a result line stand in [the package](stage3-packages.md) S3-05; the catalogue is [stage3-scenarios.md](stage3-scenarios.md). A run writes `work/stage3/<round>/results.jsonl`, and it is red for every entry that goes otherwise than stated and stands in no finding of `tools/stage3/player_findings.json`, for every finding that no longer holds, and for every entry that is not played or shows nothing without a stated reason or for a reason that does not hold.

```bash
cd renderer/bridge && C600_STAGE3_ROUND=<round> C600_STAGE3_ENTRIES=, cargo test --release --locked --offline -p c600-shell-host --test stage3_catalogue -- the_catalogue --nocapture
```

Without the two variables it plays five entries. `C600_STAGE3_FRESH=1` gives each entry a program of its own.

**On the round of the ADR changes.** The counts below are from before that round. On 1 January 2027 the whole catalogue (3,378 entries) was also played on the join with the round at `61f3c37b`, after the player had learned the history of the desk and that a solve keeps the folders of its documents. Of the 1,525 entries that had gone as stated none goes against it now; 33 no longer show it. The run is red all the same: 264 entries are not as the findings know them. They are rows that the round has not built, rows that it has built and for which the player has no sample, and findings that are repaired. The samples and `tools/stage3/player_findings.json` have to follow once the round is whole.

## Counts

| Part | as stated | not as stated | seen | not shown | not played | all |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `standard` | 83 | 58 | 7 | 1 | 73 | 222 |
| `jumble_off` | 81 | 60 | 7 | 1 | 73 | 222 |
| `jumble_on` | 72 | 57 | 16 | 1 | 76 | 222 |
| `no_solve` | 11 | 98 | 26 | 0 | 87 | 222 |
| `read_only` | 102 | 36 | 10 | 1 | 73 | 222 |
| `preview_open` | 83 | 58 | 7 | 1 | 73 | 222 |
| `program_running` | 83 | 58 | 7 | 1 | 73 | 222 |
| `safe_mode` | 83 | 58 | 7 | 1 | 73 | 222 |
| checks of the rows | 849 | 9 | 0 | 27 | 362 | 1247 |
| checks of the reads | 69 | 4 | 0 | 0 | 10 | 83 |
| **all** | **1516** | **496** | **87** | **34** | **973** | **3106** |

`seen`: the catalogue states no outcome there (its open questions), so the line tells what happened and judges nothing.

`not shown`: the entry was played, and nothing that a host without a window gives says whether it went as stated: the row never came to an end that the check could start from, its job gave nothing that shows of which kind it is, or an undo changed nothing that the player reads. No such line counts for an item of the catalogue. [stage3-gaps.md](stage3-gaps.md) section 5 explains them, and `not_shown` of `tools/stage3/player_findings.json` lists them, so a check that showed something and no longer does turns the run red; before the read of 31 December 2026 the player called 33 of them "as stated".

## What a host without a window can answer

It answers: receipts and their codes; undo and redo of both histories; the slot map; protection; what becomes of a preview; documents, exports and the import; jobs and their stop; the palette's availability; all 28 reads of a script with their price; the eleven research rows. It cannot answer: a row that the window carries out itself, focus, keys and the mouse, what a panel shows, and the picture.

**Not played: 973.** The player holds a reason with a code against the host's own palette; every other reason stands in `left_out` of `tools/stage3/player_findings.json`.

| Entries | Reason |
| ---: | --- |
| 325 | Lane B: the window carries the row out itself (next section). |
| 499 | No value for one of 35 argument types, which only rows that this build does not have take. |
| 120 | A check of a row that this build does not have: nothing comes to an end, so there is nothing to undo, stop or compare. |
| 10 | A Jumble read that only a program that ships gets (OV-5), asked of a script with Jumble off. |
| 19 | Single cases, each with its reason in its line: twelve rows that need something of a solve in `no_solve`, three filter and setup rows whose start needs Jumble off, three `model-match` checks of rows that name no model, and one token that only the host's file reader can start. |

## What only lane B can see

31 rows with 325 entries. Each stands in eight contexts and in the checks of its row.

| Area | Rows | Entries |
| --- | --- | ---: |
| view | `view.compare.wipe`, `view.global`, `view.local`, `view.pin`, `view.preview.open`, `view.preview.scrub`, `view.reset` | 78 |
| object | `object.inspect`, `object.locate` | 22 |
| camera | `camera.center`, `camera.zoom` | 22 |
| theme | `theme.select`, `theme.tune` | 22 |
| token | `token.override.reset`, `token.override.set` | 22 |
| file | `file.keymap.apply` | 13 |
| workspace | `workspace.reset` | 12 |
| app | `app.exit`, `app.reconnect` | 12 |
| macro | `macro.base.open` | 11 |
| grip | `grip.select` | 11 |
| help | `help.open` | 11 |
| work | `work.layout.reset` | 11 |
| transient | `transient.close` | 11 |
| list | `list.row.copy` | 11 |
| keyboard | `keyboard.disclosure.set` | 11 |
| density | `density.preset.set` | 11 |
| motion | `motion.reduced.set` | 11 |
| sound | `sound.set` | 11 |
| reward | `reward.set` | 11 |
| command | `command.find` | 1 |

Also lane B's, although lane A has a line for them: that the reason of a refusal is shown, that focus stays, the undo of the arrangement of the window, and every design item: the catalogue's 411 items are clauses of the three design records and their frameworks, and its entries name only 8 of them (all played). The other 403 belong to the journeys and the window's scripts; `python tools/stage3/build_scenarios.py --gaps` lists them (packages S3-03 and S3-16).

## Findings, worst first

496 entries in 20 findings. The entries of each are listed in `tools/stage3/player_findings.json`. The lines that say **Repaired** have left that list with their 19 entries; they stay here with the commit that repaired them.

| Id | n | Stated | What happened | Decided at | Weight |
| --- | ---: | --- | --- | --- | --- |
| F01 | 2 | `file.log.export` writes the solve's log, with Jumble on and after leaving it. | **A solve that ever had Jumble on has no log.** Failed: the session converts to no log. With the next finding, such a solve can leave the program in no file, and the window names this very export as the way when the backup is missing (`Instead.cs`). | `rust/c600-session/src/documents.rs:1058`, `tools/looklab/app/Chrome/Model/Instead.cs:21` | ordinary use; no copy of the work |
| F02 | 6 | `file.session.backup` writes a backup of the solve. | **The backup row makes no backup.** Refused in every context: the host's document service has none. | `rust/c600-command/src/documents.rs:324`, `rust/c600-command/src/documents.rs:370` | ordinary use; no copy of the work |
| F03 | 1 | `file.log.import` is committed with Jumble off, whether or not the solve has an exit. | **A log cannot be imported into a solve that crossed to Jumble and back.** Refused with `KN4:input.branch_path_unproved`: the crossing holds no retained recipe. | `rust/c600-command/src/layer/documents.rs:761`, `rust/c600-command/src/layer.rs:4865` | ordinary use |
| F04 | 5 | A row that the state refuses is unavailable in the palette, with its reason. | **The menu twist is offered while Jumble is off.** `jumble.twist.menu` is available with Jumble off, and the press is refused with `KN5:input.menu_word_needs_jumble_on`. | `rust/c600-command/src/layer.rs:3242` | ordinary use. **In part wrong, in part repaired** (`f942edba`): the row stays open on purpose, since a retained item of the menu turns with Jumble off (JI.35 in `docs/progress/1.0/jumbling-interfaces.md`). The palette knows the row and not the item, so these entries stay. What was wrong is the hint for one item, and it says now what the press says |
| F05 | 5 | A row that the state refuses is unavailable in the palette, and a refusal says why in its code. | **The stop of a job is offered with nothing to stop.** `job.stop` is available, and the press is refused with `KN5:input.row_not_built`, `job 1 is not live`. The window's own list says that no job is running. | `rust/c600-command/src/layer/playback.rs:855`, `rust/c600-command/src/layer.rs:3271` | misleading reason. **Repaired** (`97ceed60`): with no live job the row is unavailable, and both say `KN5:stale.job_not_live`, a draft code that chapter 13 does not have yet (open question no-job-code) |
| F06 | 6 | The palette's answer agrees with the row's. | **The layout row is listed as not built, and yet it works.** `work.layout.set` is listed with `KN5:input.row_not_built` until the host has staged a value for it, which it does at the press; the press completes. | `rust/c600-command/src/layer.rs:3292` | the list only: the window sends the row itself |
| F07 | 1 | The palette's answer agrees with the row's. | **In read-only recovery the solve's record is listed as closed, and yet it is written.** `file.solve.record.export` is listed with `KN5:unknown_outcome.commit_fate`, and the press completes. The files changed nothing in the solve. | `rust/c600-command/src/layer/documents.rs:474`, `rust/c600-command/src/layer/documents.rs:477`, `:511` | the list only |
| F08 | 269 | The row completes. | **Rows of the command table that this build does not have.** Refused with `KN5:input.row_not_built`. The program lists these rows with a reason and another way (`tools/looklab/app/Chrome/Model/Instead.cs`). | `rust/c600-command/src/layer.rs:994`, `tools/looklab/app/Chrome/Model/Instead.cs` | known gap; nothing is lost |
| F09 | 67 | Exactly one typed terminal receipt (KN5.21). | **Rows that never reach a terminal receipt.** The only receipt is `accepted`, which is no terminal: nobody can tell that the row has ended. | `rust/c600-command/src/receipt.rs:337`, `rust/c600-command/src/layer.rs:3629`, `rust/c600-command/src/layer.rs:3627`, `:3724`, `:3748`, `:5333`, `rust/c600-command/src/layer/library.rs:336`, `rust/c600-command/src/shell.rs:368` | contract; the effect itself happens |
| F10 | 96 | The row is refused with a typed code (KN5.6) and a receipt. | **With no solve open a row is refused without a receipt.** The host answers with its status 7 and the words `no session is open`: no receipt, no code. Chapter 13 has none for it either (open question no-solve-code). | `renderer/bridge/host/src/lib.rs:1160`, `:1167`, `:1301` | the window says it in words; a script or a journey cannot tell it from another failure. **Not repaired with the others:** chapter 13 has no code, about twenty places in the host answer so, several windows show the words as they are, and a receipt needs a session |
| F11 | 7 | The row completes with Jumble on. | **Solving rows that stay closed with Jumble on.** Refused or failed with `KN5:input.retained_tool_needs_jumble_off`: with Jumble on there is no draft, no filter count and no import. The table's `contexts` say `any` for them. | `rust/c600-command/src/layer.rs:2154`, `rust/c600-command/src/layer/filter_eval.rs:906` | table and build differ; nothing is lost |
| F12 | 1 | `operation.check` completes with Jumble on. | **The check of a draft is not built with Jumble on.** Refused with `KN5:input.row_not_built`. | `rust/c600-command/src/layer/check.rs:118` | known gap |
| F13 | 1 | `recording.convert` completes with Jumble on. | **A recording with a menu word does not convert.** Refused with `EV4:input.recording_not_convertible`: a menu word has no retained letters. | `rust/c600-command/src/recording.rs:751` | probably the catalogue's rule is too wide |
| F14 | 1 | The read `seam_facts` answers for one cap or for "all" in the table's form. | **The seam facts of one cap do not fit the table's answer.** For any cap that can turn the run stops with `LG2:type.mismatch` after it was charged: the engine's totals of one cap have other fields. Only "all" fits. | `rust/c600-jumble/src/observe.rs:1494`, `rust/c600-jumble-tool/src/rows.rs:945` | a read of the table that no program can use. **Repaired** (`74cb00d7`) |
| F15 | 7 | Refused with `KN5:input.menu_word_needs_jumble_on`. | **A script's Jumble read with Jumble off gets the wrong reason.** Refused with `LG3:capability.not_granted`, which says that the script may not read it at all. | `rust/c600-tools/src/bridge.rs:279` | misleading reason. **Repaired** (`f942edba`) |
| F16 | 4 | `replay` and `protection` for one puzzle are refused in the other mode with the reason that names Jumble. | **A read that both puzzles have gets a form error in the other mode.** Refused with `KN5:input.argument_form` or `LB1:input.incompatible_alphabet`: with Jumble on the other puzzle's read of the same name gets the argument, and with Jumble off the interpreter stops at the menu word. | `rust/c600-jumble-tool/src/rows.rs:346`, `rust/c600-run/src/interp.rs:1789` | misleading reason |
| F17 | 19 | `session.new`, `session.practice` and `session.checkpoint.save` are committed. | **Rows that begin or mark a solve end as workspace rows.** They end as completed(workspace). | `rust/c600-command/src/store.rs:249` | the table's kind and the receipt differ |
| F18 | 1 | A used token is refused with `KN5:stale.token_used`. | **The second use of a checkpoint's token gets another code.** Refused with `KN5:stale.revision_changed`: the checkpoint itself moved the revision, which is looked at first. | `rust/c600-command/src/forms.rs:170` | code only |
| F19 | 4 | A refusal carries a typed code; an unknown argument `KN5:input.argument_form`. | **The rows that open and close solves refuse without a typed code.** The call fails with `unknown lifecycle argument` and no code; a wrong session gets `another session is open` in the same way. | `renderer/bridge/host/src/lifecycle.rs:1608`, `renderer/bridge/host/src/lifecycle.rs:1656` | no reason for the solver. **Repaired** (`680e75e5`): `KN5:input.argument_form`, and `KN5:stale.revision_changed` for the reset of another session |
| F20 | 2 | The table's `slot_map` is `preserve` for `session.new` and `session.practice`. | **A new or a practice solve starts with the default slot map.** The map that the solver had set is gone in the new solve: only the preferences go with them. | `renderer/bridge/host/src/lifecycle.rs:1172` | ordinary use. **Repaired** (`ead49150`), as the table says |
| F21 | 1 | The protection gate stands in the table for `session.practice`. | **Practice opens with every orbit protected.** It completes: it leaves the solve and opens another one, and moves nothing in the first. | `renderer/bridge/host/src/lifecycle.rs:1254` | probably the table's gate is too wide |
| F22 | 2 | Refused with `KN5:unknown_outcome.read_only_recovery`. | **In read-only recovery two rows name another reason first.** `operation.execute` says `KN5:stale.no_fresh_preview` and `jumble.twist.menu` `KN5:input.menu_word_needs_jumble_on`. | `rust/c600-command/src/layer.rs:3561` | order of the gates; still refused |
| F23 | 5 | Refused with `KN1:input.identity_mismatch`. | **Another model in the revision is refused as stale.** The five Jumble rows say `KN5:stale.revision_changed`, or `KN2:input.menu_binding_mismatch` for a word. | `rust/c600-command/src/forms.rs:170`, `rust/c600-jumble/src/rotation.rs:498` | code only; still refused |
| F24 | 1 | Refused with the protection's own code. | **A protected menu word is refused as stale.** `KN5:stale.revision_changed`: a change of protection makes the word's revision stale, which is looked at first. | `rust/c600-command/src/forms.rs:170` | code only; still refused |
| F25 | 1 | Refused with `KN5:input.argument_form`. | **The setup search takes an argument that it does not have.** Completes: the host reads `for` and drops the rest. | `renderer/bridge/host/src/setups.rs:46` | form only |

## What the rounds showed beside the entries

- **Order.** A round with a program for each entry (27 minutes, before the last rules) gave the same line for 3,104 of 3,106 entries, so what stood open before an entry does not colour it. The two others were `jumble.scramble` with Jumble on: its job took 26 to 30 s here in a release build, for a length of 1, 5 or 10 alike, and under load it ran into the 40 s that a row then had. It has 150 s now. How long a solver waits for it on their own machine was not measured.
- **Read-only.** The catalogue makes this context from a journal whose last record is cut off. Such a solve opens writable: the host keeps a copy of the cut end and goes on (`renderer/bridge/host/src/lifecycle.rs:551`). The player loses the fate of a turn instead (the journal can neither be written nor cut back), which is what the contract's recovery is about.
- **`jumble.scramble`** takes `seed` and `length`; the table's argument is `policy` (`rust/c600-command/src/layer.rs:1014`).
- **A practice fixture** names no model in its record (`renderer/bridge/host/src/fixture.rs:225`), so `session.practice#model-match` is not played.
- **`app.exit` completes while a program runs**, and the host does not stop the program itself. The window asks first; that is lane B's.
- **The layout.** Since the owner's pick Q2.3 an arrangement by hand is no step of a history. The table still gives the row the undo class `layout`, so the player sends an arrangement that is a step, as a script's run leaves it.

