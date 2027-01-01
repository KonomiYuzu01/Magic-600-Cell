# ADR round: what is joined

For the integrator. The joined line is `claude/k2-adr-r0`. It contains `claude/k2-adr-round` (`61f3c37b`) whole, so the round can be moved to it without a merge. `claude/k2-adr-round` itself was not pushed: the session that joined may push to `claude/k2-adr-r0` only. What can wait is in `can-wait.md` beside this page.

**The state that was tested is `80f2a4a5`: green with the rescue.** Green means that each test that is red there has its reason, and the reasons stand below. The commits after it change only the two pages. All that you named is in, the two repairs of P7 for lost work too.

## What is in it

| Line | Up to | Read by somebody else | After the read |
| --- | --- | --- | --- |
| `main` | `98a87b38` | | twelve conflicts, settled by hand in `96210a9b`; the C# of it is listed under "For the PC" |
| `claude/k2-adr-round` | `61f3c37b` | | two red host tests and one thing that `b2e50720` had lost are put right (`22ac0435`, `a32a3ce5`) |
| P4-H, `claude/k2-adr-p4h` | `aa8350e3` | `7e1afeb8`, `4bf9aef1`, `b0a9be90`: merge | the rest was read by the session that joined |
| P5-H part 4, `claude/k2-adr-p5h4` | `904f4c5c` | `5438e195`, `14d169b0`, `fdc062bf`: merge | the counter in `lock_rows.rs` needed unsafe code and is now one like the filter's (`fb916a6a`). `904f4c5c` changes tests only and was read here: a kind of action that the judge does not know stays "not provable" |
| K2's judge, `claude/k2-judge-harden`, which came with P5-H | `3688d1ac` | no wrong pass, no wrong failure; one fault that the reader said blocks | not repaired: it needs a record of several gigabytes that nothing of ours writes, and ends the judge without an answer. First in the judge's list in `can-wait.md`, with its remedy |
| P3-H, `claude/k2-adr-p3h`, first half | `53077ca4` | do not merge, two faults | repaired in `3aa49918`; second read: repaired, nothing else broken |
| P3-H, second half | `b0752871` | do not merge, one fault (`f043764f`) | repaired in `b5d43bf7`; second read: repaired, nothing else broken. `b0752871` repairs what this line had repaired too; the author's text stands |
| P7-H2, second part, `claude/k2-adr-p7h2b` | `02f246f3` | merge (your reader); do not merge, three faults (the reader here) | repaired in `c7152b98` and `1f3f7f32`; second read: the consent is repaired, and the nesting. The memory of the checker is bounded for the plain ways and **not for every invented text**: first in its list in `can-wait.md`, with the remedy |
| Its newest commit | `073cea74` | merge: a run that read the state is held back before every drawing | a stranger's drawing that reads nothing may name pieces: for the owner, in `can-wait.md` |
| P7-H3, `claude/k2-adr-p7h3` | `07df0279` | merge (your reader) | |
| Long solves, `claude/bold-ptolemy-6aszia` | `03039f91` | merge, with the five places that a hand settled | |
| P7, the notebooks in the log, `claude/k2-adr-p7log` | `dafe5d63` | the first three commits: merge; the last one was read by the session that joined: nothing that blocks | the author and this line had made the same guard in the store; the author's stands, with the tests of both |
| K2's judge reads lines, `claude/k2-judge-lines` | `f8dba473` | do not merge, one fault (read here, in the joined state) | repaired in `a99bcea0`; second read: repaired, nothing else broken. One conflict, in the function that the run-2 seam below repairs (`c275417d`) |
| The seam tests, `claude/k2-adr-seam-tests` | `cbcf82d9` | the one change that is no test was read here | its two ignored tests run now, since P3-H's second half repairs what they show |
| The rescue line, `claude/k2-rescue`, with P13's Rust half | `f6924a38` | merge, in three reads (engine, host, P13) | three places mended in `68535831` |
| R0, part 3 and the three points | `3803bf4e`, `ff56e651`, `ee088b60`, `0cc18227` | merge | |
| The run-2 seam and the join of `main` | `6124e2ef`, `96210a9b` | merge | |
| The limits of the language's reader, once more | `3411c112` | merge | |
| R0, small repairs | `fb916a6a`, `d093c31a`, `68535831` | nothing that blocks; the rest is in `can-wait.md` | |

Conflicts were settled by meaning, and each merge commit says how. Where three lines had each repaired the same thing (the lock on a tile of `solve.plan`, the sample of `solving/next`, the adopted files of a solve), one repair stays and the tests of all.

## The three places of the rescue line that you asked about

1. **Newer or damaged.** In the journal the two cannot be mixed up by damage: a record that was cut or flipped fails its checksum, and only one that is whole can be called newer. A newer solve is refused and stays as it is. In the kept texts there was one hole the other way round: a flipped byte in the version or in the kind of a document made them look newer, and then nobody could have them back. Repaired with a test that was red first. What stays: a new member in a *known* kind of action reads as damaged and not as newer. So whoever adds to an action gives it a kind of its own.
2. **`solve.plan`** counts the same as the judge of the locks. One difference: a closed layer that cannot be judged stops every turn, and a tile may still say `none` (in `can-wait.md`).
3. **The export when its session ends.** The answer is never wrong: the export decides by one swap whether it writes or is stopped, and each order of events ends in a true answer. Only the test was wrong. It now sends the second export so that its thread has not begun, and waits for no clock.

## The faults that the reads found, and what was done

- **P3-H.** The trend of a solve did not follow the solver to another line. The film judged a long way back step by step, where the program judges it as one word, so a solve that the program had allowed was refused in the film. A recording could not be played past a turn that the solver had taken back whole, nor past a commit of more than 100,000 turns. All have tests that were red first.
- **P7-H2, consent.** An own module asked for a consent as soon as the same text came from somebody else, and after it had been saved from a practice copy. Both have tests in the editor's `library` and `record` that were red first.
- **P7-H2, a text that ends the program.** A package is read and checked when it is received, before any consent. A text that is nested very deep let the stack run over, and one whose lines build on each other let the memory run out. It is the same kind of fault several times, so the limits are in the language's reader and checker and not in the package: **at most 48 levels of expressions, where the value of a `let` line is a level, at most 80 levels of a type that is written out, at most 400 `let` lines that lead up to one place, and at most 1,048,576 types, none nested more than 256 deep, in the values of one function** (`rust/c600-syntax/src/parse.rs`, `rust/c600-check/src/lib.rs`, `rust/c600-syntax/tests/depth.rs`). The shipped scripts nest 12 deep, have at most 80 `let` lines in a file and take about 8,300 types in their largest function. What goes beyond is refused in words. The full suites found two mistakes in these limits, both repaired in `3411c112`: types counted like expressions, so the language lost types of 49 to 64 levels that an answer may have; and a `let` line was not counted, so 45 closures that bind one another still took 1.36 MiB of the stack. **The syntax `6cs-1` is frozen, so the owner has to know of these limits.**
- **K2's judge, going back in a practice copy** (from `claude/k2-judge-lines`). It asked of each step of a copy alone whether a move to a line had left the prepared steps, and then did not know where the solver had begun. **A solver who went back to where the practice began, or started a line there, would have failed M6.** The copy is asked as a whole now, as the solve is. The test was red first.
- **K2's rescue, P13.** The list of named pieces that `view.fourth` takes had no upper bound. It has one.

## The faults that the joined suites found

- **A record that no reader takes.** `file.box.set` with an empty shelf wrote one, and the solve lost every later turn at its next opening. P7's author repaired it. The structure is the repair: a store writes only what reads back as the same action (`Transaction::to_journal`), and everything else is refused at its first press and writes nothing. The walk over every kind of action takes the kinds of records from the command layer's own list, so it covers the kinds of all packages that are in this line, and whatever a later package adds.
- **A backup of a solve with notebooks** had a version that the host did not take back. The versions stand in one place now, for writer, reader and host.
- **The record of a solve** (`asking_for_a_record_reads_and_copies_no_more_of_a_long_solve`) took 373 bytes an action where the test allowed 200: P3-H counts the turns of the other lines, which W17 did not know. The solve is not copied, for which the test stands (that would be about 10,000). The test allows 500 now, and a cheaper count is in `can-wait.md`.
- **The palette of the research panel** called `session.branch.select` available, and a press of it was refused. It says `KN5:input.row_not_built` now.
- **Recorded answers** were renewed once: `tools/looklab/tests/host_filter_answers.json` (the new empty member `layers`), `host_preview_answers.json` and `CHECKED` in `renderer/bridge/editor/tests/imports.rs` (both name the source of the checker, which has the limits above).
- **Unsaved scripts come back after a kill since `main` was joined**, and two tests of the consents did not know it (`a6fb1f04`). The program was right in both: where the file was changed meanwhile, it asks which text counts before it takes a consent.
- **`a_caller_gets_what_it_got_before`** holds without an exception for the research data: a session without a claim has its old digest again (`53b4b2a7`).

## The seam that stood in the way of run 2

Saves, roles and scrambles are steps of the desk since R0, and a lock stands in no history. **The generator of the start states was right, and three others counted wrongly** (`6124e2ef`):

- `renderer/shell/k2_reference/fixtures.py` refused ES, because it wanted every prepared action in the move history. It asks the command table now: of ES's three actions one is a move.
- The script of M3 had its lock on the desk, and `tests/test_k2_fixtures.py` looked for M11's layout step by the class of its row, which says `none` of an arrangement by hand.
- **The judge would have missed a forbidden undo.** It took the first `history` actions as the ones to leave alone. In M3 the prepared move comes after three saves and a lock, so an undo of it would have passed. Now every prepared action counts but a step of the layout history, as the packet says. The test was red first.

## My three points, and what I decided otherwise

1. The answer of an ordinary export says how many closed layers it dropped (`closed_locks`). A caller that wants to ask the solver first says `"without_locks": false` in the expectation: the export is refused with `closed_locks`, and sent again with `true`. Without that word nothing is refused, so today's window can export.
2. Only the ids of the six shipped layouts pass into a log (`passing.rs`). The sockets of a macro go with their macro.
3. An unreadable lock blocks neither save nor exit. **Decided otherwise:** it does not vanish from the log but stands there as a closed lock without contents, and is counted (`unread_locks`). If it were missing, a later import would open the solve unlocked. Whatever else no log can say gives `no_log` with the reason; the save and the exit go by the journal. A log that is asked for by name is then refused with that reason.

Beside them: the check before the import of a log named goals, lines, stretches, plans and open locks that stay in the file. It now also names macros, sets, blocks, saved filters and recordings (seam fault 2 of `seam-faults.md`, repaired in `d093c31a`).

## What is not joined

- `claude/k2-adr-k0`, which you join with this line. Both touch `ViewSeats.cs`, `InputRoutes.cs`, `ChromeFrame.cs` and `FrameParts.cs`.
- `claude/k2-adr-p7cells`, a notebook's own cells.

## What passed on the tested state, on Linux

The whole Rust and Python suites ran on `c275417d`. The commits after it are repairs of what they showed, and each says what ran on it: the judge (`a99bcea0`), which nothing else uses; three test files (`bce487e0`, `031fd079`, `a6fb1f04`); and the limits of the language's reader (`3411c112`), after which every crate of the language and the editor ran again.

**How it was built:** the runs above `80f2a4a5` in this table used `CARGO_PROFILE_DEV_OPT_LEVEL=1`, to save time. That hid one thing: in a debug build without optimization three tests of the checker overflowed the 2 MiB of a test's own thread and ended their test programs (`c600-syntax` `depth`, `c600-module` `kept` and `replacement`). The session that joins wiring round 2 found it and wrote the repair, which changes tests only (`80f2a4a5`). In a release build the three pass with 1 MiB, so the program is not touched. After it the crates that use the checker ran again without optimization; `c600-command`, `c600-overlay`, the judge, the host's `lifecycle` and the crates without the checker did not.

| What | Result |
| --- | --- |
| `c600-command`, `c600-session`, `c600-overlay`, `c600-log`, `c600-research` | 2097 passed, 2 failed, 21 ignored |
| The other crates of `rust/` without the judge | 2415 passed, 1 failed (repaired in `3411c112`), 38 ignored |
| `c600-k2-judge`, whole, on `a99bcea0` | 386 passed, 0 failed, 4 ignored |
| The host (`c600-shell-host`): `backup`, `seams`, `services` | 88 passed, 1 failed |
| The host: `lifecycle`, its three longest walks one after another | 133 passed, 2 failed, 1 ignored |
| The host: everything else | 767 passed, 9 failed, 36 ignored |
| `renderer/bridge` without the host | 270 passed, 2 failed (repaired in `a6fb1f04`), 4 ignored |
| On `3411c112`: the fourteen crates of the language (`c600-syntax` to `c600-module`) | 1324 passed, 0 failed, 2 ignored |
| On `3411c112`: the editor (`c600-shell-editor`), whole | 250 passed, 0 failed, 4 ignored |
| On `3411c112`: the host's library tests | 122 passed, 2 failed, 3 ignored |
| On `80f2a4a5`, **without optimization, as CI builds**: the fourteen crates of the language | 1324 passed, 0 failed, 2 ignored |
| The same: the editor | 250 passed, 0 failed, 4 ignored |
| The same: `c600-session`, `c600-log`, `c600-research` | 801 passed, 2 failed, 7 ignored |
| The same: the host without `lifecycle` | 853 passed, 10 failed, 36 ignored |
| The walk over every kind of record (`every_kind_of_action_reads_back_or_is_not_written`) | passed, in the first row |
| `tests/test_k2_fixtures.py` with the generator built here | 25, the long ES case skipped; on `6124e2ef` all 25 with it |
| `test_command_table` 53, `test_agent_rules_sync` 11, `test_language_scans` 12, `test_language_docs` 13, `test_language_package` 15, `test_d03_b` 62, `test_d03_d` 106, `test_d03_e` 57, `test_k2_start` 8, `test_stage3_scenarios` 23, `test_k2_feel` 48, `test_solve_test` 84, `test_k2_rehearse` 50, `test_k2_driver` 268, `test_shared_chrome` 18, `test_d02_words` 9, `test_error_registry` 16, `test_ci_headless` 76, `test_wiki_lint` 6, and the wiki lint | passed |
| `test_k2_reference`, `test_k2_cuts`, `test_k2_drill`, `test_k2_handson`, `test_k2_hidden_states`, `test_k2_pictures`, `test_d03_owner_items` (on `a99bcea0`), `test_k2_handoff` 5 (on `bce487e0`) | passed |
| `test_core`, `test_reference_maps`, `test_crash`, `test_engine_lifecycle` (the 0.4 backend, which this line does not change), on `3411c112` | passed |
| With `--check` or its like, on `a99bcea0`: the language's documents and package, the skills, the closure (`check_p7`, `check_closure`, `check_annex`), the glossary, the rows of D03, the scenarios of stage 3, the meanings of colours | passed |

Not run: every C# test, and everything under "For the PC".

## What is red, and why

This is what is red at the end. None is repaired by loosening a test.

**They fail here because the session runs as root, or because there is no Windows. They were red before the join too:**

- `c600-session`, `k2_store`: `r2_1_recover_refuses_io_or_newer_version_and_renames_damaged_selected_texts`, `r2_3_recover_refuses_unreadable_log_instead_of_ignoring_it`.
- The host, library: `program_initial_start_requires_checked_runtime`, `program_restart_requires_checked_runtime`. `lifecycle`: `a_session_in_recovery_keeps_its_unsaved_documents`, `session_in_recovery_can_close_and_releases_lock`. `pose_tree_live`: `a_script_that_draws_nothing_leaves_the_panel_to_a_tree`, `repair6_script_holds_panel_and_takes_over_from_tree`. `services`: `the_saves_are_a_folder_of_the_session_and_no_other`. `independent_audit`: `audit_a_failed_opening_changes_nothing`, `audit_p8_02_bridge_paths_post_grant_session_and_nested_open`. `solves`: `a_solve_that_is_open_somewhere_is_marked`, `a_solve_that_does_not_open_is_told_and_nothing_takes_its_place`, `only_the_folder_of_the_solves_is_read`.
- `tests/test_renderer_shell.py`: `test_a_d02_launch_shows_without_activation_and_records_no_private_path`, `test_a_solver_s_start_brings_no_session` (both need `subprocess.STARTUPINFO`).

**They came with the round's window packages and are green on `main`. Yours, since the C# lies with you:**

- `tests/test_d03_a.py`, `test_the_frame_holds_a_key_back_and_leaves_a_typed_key_to_a_text_field`: looks for the old text of `Claims` in `ChromeFrame.cs`.
- `tests/test_d03_c.py`, `test_the_frame_names_a_change_only_for_a_host_that_gives_it_the_model`: looks for `column.AddChild(TopBar());`.
- `tests/test_d02_drawing.py`, `test_the_slot_and_the_ground`: looks for `PlansOf = ShellParts.PlansFrom(folder)` in `ShellChrome.cs`, which is `PlanSet.From(folder, Safe.Report)` now.
- `tests/test_renderer_shell.py`, `SolveState`, two tests: 178 members of window classes are not named in `renderer/shell/solve-state.json`. **Each of these has to be looked at**, since this is the guard against a window that keeps something of the solve before.

**Red only under load:** `a_typed_change_that_asks_for_more_asks_again` in the editor's `packages`, once. It is repaired in `a6fb1f04`.

**Ended by the system for want of memory:** the host's `lifecycle` in one process, once. Run in parts it has the result above; the reason is a stand-in of the tests (`can-wait.md`).

Also red on `main` itself, so not of this line: `test_inventory_check` (the screening map), `test_renderer_acceptance` (three tests), `test_d02_presentmon` (sizes of Windows structures), `test_lp5_acceptance_inputs` (a commit that a shallow clone lacks). `test_render_ffi` and `test_lp3_source_route` took longer than the 150 seconds that they were given, and have no result.

## For the PC: only Windows can show it

- The window's build and all C# tests (`python tools/looklab/check.py --godot`), and the product-window scripts. No C# was built or run here. After `22ac0435` this line changes C# only in the join of `main` (the next point); the rescue line brings a comment in `OwnStageView.cs` and P7-H3 its author's `HostLibrary.Pictures.cs` and `HostLibrary.cs`.
- **The C# that a hand settled in `96210a9b`, unbuilt.** The round's one table of panes stays, and `main`'s way from a further pane to Global's view goes over it:
  - `renderer/shell/project/ViewSeats.cs:209-210`, new: whether a point is in one of an owner's openings. `ShellAdapters.Past.cs:78, 90` asks it for the panes of a preview.
  - `ShellAdapters.Own.cs:103-106, 112, 128, 140-145, 148`: the own view follows the pan too.
  - `tools/looklab/app/Chrome/Model/InputRoutes.cs:222, 227-231`: Esc knows the loose step and the orbit's page. `page` is the tenth argument now and was the ninth on `main`, so `tools/looklab/tests/Window3Tests.cs:61` names it.
  - `tools/looklab/app/Chrome/Ui/ChromeFrame.cs:1358-1368`: the row of key hints gives way in a low window, also one that a package brought. `FrameParts.cs:20-22`: the band takes any control, as the round needs it.
  - `tools/looklab/tests/K2PastViewTests.cs:246-259`: the round's text for the pane, `main`'s for what the pointer does over it.
  Please look at a drag, a pan and the wheel over the earlier state, the own view and a preview, and at Esc with an orbit's page open.
- The host tests that need a Windows runtime, a drive or Direct3D 12 (listed above as Linux only).
- The library and editor of the host as the window loads them (`m6h_*`): `m6h_overlay_preview` takes `{"keys": {"file", "sha256"}}`, and the overlay's state has the new member `keymap`.
- The limit of the nesting was measured on Linux with a stack of 1 MiB. The main thread has as much on Windows, so `cargo test -p c600-syntax --release --test depth` should run there once.
- K2's judge and its drill on the records of a real run.
- The C# tests `AdrP2Tests.cs`, `K2DraftTests.cs`, `K2P4AnswerTests.cs`, `K2P5Tests.cs` and `K2StripTests.cs` read the two renewed files of recorded answers.

## For the window packages

- **First, because it blocks M2 of run 2:** no branch of the window writes `layout_parts` on the `dispatch` rows of `work.layout.set` yet. The judge's author says that M2.1 and M2.5 stay "not provable" until it does, with 0 where the arrangement did not change (`f8dba473`).
- **The window must say what the new answers say.** In `renderer/shell/project/ServiceAnswers.cs`, `Without`: `closed_locks` n as ", without its closed locks (n)"; `unread_locks` n as ", with closed locks that this version cannot read (n)"; `no_log` as ", and no log can be made of it: " and its `message`. `Exited` has to take `no_log` in place of `unwritten`. No C# reads `unread_locks` or `no_log` yet, so a solver is not told. That is the first thing to do there.
- **Ctrl+Z that would leave the solve** is refused until the solver agrees. The window writes the refusal only into its log and cannot send the yes, so the key seems to do nothing (`Shell.Acts.cs`, `Told` and `Refused`).
- **P5, when a preview ends:** set the panes of a view anew without the flags of the preview, and keep the plain panes while a long preview is worked out. `solve.locks` may be read for every picture. `hidden_marks.protected` has `layers`, a mark may have `then.layers`, and a tile of `solve.plan` answers `lock` as `none`, `partial` or `whole`. With "Places" open, show the refusal's own words. A practice copy gets layers of its own. After a change of the locks or of the policy the preview of a repair has to be staged again.
- P13: the line of `view.fourth` must not say that the cells that it does not count stand still. It counts by the middle of a cell, and the picture bends the corners of more of them.
- P7: no script of somebody else runs until the window has the sheet of the consent. The host has to be told how a text of a stage came (`m6h_program_text`) before `m6h_own_stage_check`. A text that the host was not told of counts as another author's.
- **The owner's answer 11 of 1 January 2027 is not built on this line yet** (`docs/wiki/decisions/owner-decisions-2027-01-01-card.md` on `main` since `f664ff14`, which is not joined): the export of the log leaves the notebook and the plan's remarks out unless the solver ticks them. Here `file.log.export` takes the notebooks along where the argument is missing (`rust/c600-command/src/layer/documents.rs:582`), so an export without the tick sends them. Until the default is turned there, the window has to send `"notebooks": false`. The plan's remarks are always left out and counted, and nothing can take them along yet (`rust/c600-log/src/solve.rs`).
- P7, the notebooks: `file.log.export` has the argument `notebooks` (true where it is left out), and its answer counts them and names each one that stays behind, with why. A backup says in `message` which pictures it lacks (`pictures_left`). The window has to show both.
- P4: a take of the tool alone has the outcome "no effect"; the sheet takes the tool from `tool` and the status.
- P11: the keys as files are `file.keymap.export`, `.check` and `.apply`. Escape, Shift alone and Alt+F4 are always refused. A hand edit or a script can still take Escape: that is P11's to settle.
