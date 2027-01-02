# Wiring round 2: where the joined state stands

This page says, for each state that was pushed, what is in it, what ran and what did not. All of it is Linux and headless. The branch is `claude/k2-wiring-2-joins`; it starts at `99dc8a96` of `claude/k2-wiring-2` and can be taken over there with a fast-forward. The final page is [joined.md](joined.md); this one keeps the way there.

## What is in

`git log --first-parent` shows the joins in their order: R0 (`196cc763`), W8 (`8813e51c`), W9 with the stage 3 player (`077e8679`), W13 (`5a36febf`), the rest of W9 (`2c02f055`), W4 (`4a0ce3ff`, the join is `771674c7`). Last came the two repairs of the import from 0.4 (`ea57f9f7`, [import-leads.md](import-leads.md)). R0 is joined in three steps: up to `722ac9a3` (`7bc376fc`), up to `bce487e0` with `main` (`0e3dd428`), and up to `a6fb1f04`, which is two tests. After that came `3411c112`, which its author calls green, and its pages (`f268d4cf`).

Faults that only the joined state showed, each repaired with a test that was red:

- **The slot map in a practice copy** (W9 and W4): written twice, and also after a no to the keys. The things of the copy alone decide now ([W4](reads/W4.md)).
- **The frame's stack** (W9 and the round): `Turns` had grown over its bound of 10 KiB. The answers of the reads lie in a box now.
- **The records that say where a copy's things come from** (W4 and R0): R0's walk over every kind of action, which proves that each one reads back from the journal, did not know them. It writes them and reads them back now.
- **A log that leads through Jumble and carries a notebook** (W13 and R0): the check says why it cannot be imported, so it promises no notebooks of an import. A new test, not red before, since the two were settled so at once.
- **The language product's inventory** lacked `film.rs` (W8), `jumble_engine.rs` (W13) and `layer/things.rs` (W4). `language_package.py check` was red and is green.
- **A practice copy and the seam tests** (W4 and the round): the copy takes the macros along, so a tool that the plan names is there; the tests said that it is missing. They check both ways now what stays in the solve.
- **The recorded answers of the research window** said "not built" of `job.stop`; the program says that no job is running since `97ceed60`. One word of the file changed.
- **The folder of the lessons** (W9): `test_d03_a` read the line of `build_shell.py` from before W9.
- **One name for two test helpers** (W4 and `main`): both had added `kept` to the same type of the host's tests, which did not build. W4's is `own_modules` now.
- **The names of a lesson's start** (W9 and the round): `host/src/lessons/start.rs` read the history as a slice; it asks the history's own reader now.

## What ran

| State | Green | Red |
| --- | --- | --- |
| `b70b39f5`, the rest of W9 joined | host: `lesson_jumble`, `lesson_deeds`, `lesson_branches`, `reads`, `seams`, `turns`, `results`, and `lifecycle` with `lesson`. Python: `test_d03_e`, `test_language_scans`, `test_ci_headless` | `test_renderer_shell`, five, the same as before the join |
| `771674c7`, W4 joined | host `lifecycle`: things, slot map, answers (8) | none |
| The same without the last repair, which is two lines in `plan()` of `lifecycle.rs` | host `lifecycle` whole, in parts (166 tests, 2 ignored), lib 138, `k2_fixtures` 21, `overlay` 114, `backup` 25; shell editor 248; `c600-session` 587; `c600-overlay` 167 (with R0's next state beside it); `c600-k2-judge` 192 and `c600-command` 615, both stopped before their end because R0's line moved | `lifecycle`, two, as root; lib, two; editor, four; session `r2_1`, `r2_3` |
| `7bc376fc`, R0 joined up to `722ac9a3` | `c600-log` 70, `c600-overlay` 167, `c600-session` 603, `c600-command` 1168 (whole, 15 slow ones ignored). At `2d57906f`, which adds only the inventory: `language_package.py check`, `docs.py --check`, `test_command_table`, `test_d03_e`, `test_language_scans`, `test_ci_headless`. The host whole: 56 programs, 936 passed with the repaired `seams`, 37 ignored; `lifecycle` in parts, 162 passed, 2 ignored. The shell editor whole, 26 programs, with the repaired `research_answers`. `c600-k2-judge` 364. The other 32 crates of `rust/`: 2,527 passed, and all but three of them green. Python: `test_d03_d`, `test_d03_owner_items`, `test_k2_feel`, `test_k2_reference`, `test_k2_rehearse`, `test_shared_chrome`, `test_stage3_player`, `test_stage3_scenarios`, `test_agent_rules_sync` | session `r2_1`, `r2_3`; host, 10 and `lifecycle`, 2, all of them in the next section; `test_renderer_shell`, five as before; from R0's line `c600-module` 2, `c600-syntax` 1, `c600-runtime` 1, `test_d02_drawing` 2, `test_d03_a` 1, `test_d03_c` 1, `test_k2_fixtures` 3 |
| The two repairs of the import joined (the commit that says so) | `c600-migrate` whole, 180; the host's `import` whole, 26; `language_package.py check`. Nothing else uses the crate | none. `a_log_that_is_damaged_before_later_turns_gives_no_solve` had never run and was red: it wanted the sentence in the look, where there is none. The program was right, and the test and the page are mended |
| `0e3dd428`, R0 joined up to `bce487e0` with `main`, and `88008ccd`, which adds R0's two tests and one of this line | `c600-session` 621, `c600-k2-judge` 387, and the other crates that use the session: `c600-log` 70, `c600-migrate` 180, `c600-research` 143, `c600-lx2` 20, `c600-durable` 27, `c600-runtime` 112. The host whole: 56 programs, 939 passed, 37 ignored; `lifecycle` in parts, 164 passed, 2 ignored, and the new test. The shell editor whole, 252, on `d1b26dea`. `test_k2_fixtures` (25, one skipped: EJ). `language_package.py check` and every Python test of the row above with `test_command_table` and `test_k2_handoff`. The crates that neither changed nor use the session were not run again | session, two, as root; host, 10, and `lifecycle`, 2, the same as before; `c600-runtime`, one; `test_d02_drawing`, `test_d03_a` and `test_d03_c`, one each; `test_renderer_shell`, five |
| `67e3a6f7`, R0's green state `3411c112` joined, with three tests of the checker repaired | the whole run, in [joined.md](joined.md) | there too |

Host `lifecycle` needs more than 11 GB in one process, and the system ended it once. In parts of seven tests, each part a process, it takes under 1 GB and a fraction of the time.

Not run: the other suites of the host on `771674c7`, clippy, anything that needs Windows, PowerShell or .NET.

## Red, and why

- As root only, where a file that may not be written is written all the same: `a_session_in_recovery_keeps_its_unsaved_documents`, `session_in_recovery_can_close_and_releases_lock`, `audit_a_failed_opening_changes_nothing`, session `r2_1` and `r2_3`. All five are green on the join of R0 when an ordinary user runs them (1 January 2027).
- Without Windows: `audit_p8_02_bridge_paths_post_grant_session_and_nested_open` (it tries the long form of a Windows path), host lib `program_initial_start_requires_checked_runtime` and `program_restart_requires_checked_runtime`; `pose_tree_live` `a_script_that_draws_nothing_leaves_the_panel_to_a_tree` and `repair6_script_holds_panel_and_takes_over_from_tree` (they start a program of Windows); `solves` `a_solve_that_is_open_somewhere_is_marked`, `only_the_folder_of_the_solves_is_read` and `a_solve_that_does_not_open_is_told_and_nothing_takes_its_place` (a mark that only Windows gives, and links taken away in its way); `services` `the_saves_are_a_folder_of_the_session_and_no_other` (another reason in the refusal; `../adr-round/reads/P7-H2.md` has it too); `test_renderer_shell` `test_a_d02_launch…` and `test_a_solver_s_start_brings_no_session` (PowerShell).
- Recorded answers of the editor on W4's state (`imports`, `filter_answers`, `preview_answers`, `research_answers`): green since the join of R0.
- `test_k2_fixtures` (the start state ES, and the records of M3 and M11), red on the join up to `722ac9a3`: green since R0's `6124e2ef`. Nothing here blocks solver run 2 any more.
- From R0's line, each run at `722ac9a3` itself and red there too, and red still; its session has the list:
  - Green on `main`, red since R0's line: `test_d02_drawing` `test_the_slot_and_the_ground`, `test_d03_a` `test_the_frame_holds_a_key_back_and_leaves_a_typed_key_to_a_text_field`, `test_d03_c` `test_the_frame_names_a_change_only_for_a_host_that_gives_it_the_model`.
- Repaired since: `c600-runtime` `a_host_rows_type_past_the_depth_bound…` and, in a release build, `the_deepest_text_that_is_read_is_lowered_and_checked` by R0's `3411c112`; three stack overflows in a debug build, in `c600-syntax` and `c600-module`, by `67e3a6f7`, which changes tests only.
- For the window's half: `test_the_host_library_calls_match_its_rust_source` misses W8's `m6h_film_seek`, `_play` and `_stop` in the C# list, and two tests of `solve-state.json` miss a verdict for 180 members of the window that came with the round.

## Who read what

- W8, W9, W13, W16, W17, W4: [reads/](reads/). The repair of W4's hang: read by the joining session, which did not write it.
- What the merge of W4 settled by hand (`bf21c369`): a fresh reader, MERGE. The locks of LV4 and LV10 (`bc4fdf32`) and the stage 3 rule on undo (`fcc64bdc`): this session, which did not write them, nothing blocks.
- The two repairs of the import: a fresh reader, one finding on the wording, repaired, then MERGE.
- What this session settled by hand in `b70b39f5`, `771674c7` and the join of R0: a fresh reader, MERGE, nothing blocks. After that read came changes of tests and of lists only: the records of a copy's things in R0's walk, the inventory, the seam tests, one recorded answer, one line in `test_d03_a`.
- What it settled by hand in `0e3dd428`, where the keeper of the unsaved texts (`main`) meets the practice copies (W4): a fresh reader, MERGE, nothing blocks. The reader missed one test of the two together, and it is there now and green: `what_is_typed_in_a_copy_outlives_a_kill`.

## For stage 3

- A rescue of a practice copy (`lifecycle/rescue.rs`, `texts()`) leaves the copy's own customisations and script files in the old folder. They are not lost there. Smallest repair: copy `overlay/`, `files/`, the record of the texts and `scripts.json` as well.
- A consent that the solver takes back in the solve while a practice copy is being made is not in `Carried::ended`, which is read when the copy is asked for (`lifecycle.rs`, `present`), so the copy may still run that text. Suspected from the source; whether the window lets one take it back then was not looked at. Smallest repair: read it when the copy takes its place.
- The end of a consent that the disk refused in a copy is forgotten when the copy is left (`overlay/copies.rs`, `memory_of`). It needs a disk that fails. Smallest repair: hand it to the next opening of that copy.
- A take-back that still waits when a copy is left and opened again at once may be read too late (`overlay/copies.rs`). Suspected from the source. Smallest repair: let the opening wait for the jobs of its archive.
- A log that cannot be imported because its way leads through Jumble says nothing of the notebooks that it lacks (`c600-session/src/documents.rs`, `check`). Smallest repair: tell what it lacks also there.
- The look before an import calls a 0.4 solve with a torn log only "damaged"; what the solver can do stands in the refusal of the import itself (`lifecycle/import.rs`, `Unlike::Torn`). Smallest repair: a word of its own, such as "torn", which the window says in its own words.
- 210 Rust files are not as `cargo fmt` writes them, most of them from before this round. Smallest repair: one run of it over both workspaces.
- A script with Windows line ends that goes into a practice copy is looked up there by the digest of its raw bytes, and the host knows texts with plain line ends (`lifecycle/things/scripts.rs:176`). Suspected from the source: it loses its place among the texts that are kept longest, which matters only when the copy's record is full. Smallest repair: the host's `text_digest` there too.
- The host library's test `a_full_queue_loses_the_record_and_keeps_nobody_waiting` is red now and then, on `main` too (`renderer/bridge/host/src/evidence/tests.rs:82`; why, in [joined.md](joined.md)). Smallest repair: it takes a last row that tells the lost rows as well as none.
- The lists of the packages: `reads/W4.md`, `reads/W8.md`, `reads/W9.md`, `reads/W13.md`, `reads/W16.md`, `reads/W17.md`.
