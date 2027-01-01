# Wiring round 2: where the joined state stands

This page says, for each state that was pushed, what is in it, what ran and what did not. All of it is Linux and headless. The branch is `claude/k2-wiring-2-joins`; it starts at `99dc8a96` of `claude/k2-wiring-2` and can be taken over there with a fast-forward. The draft of the final page is [joined-draft.md](joined-draft.md); its fields in angle brackets wait for the green line of R0.

## What is in

`git log --first-parent` shows the joins in their order: R0 (`196cc763`), W8 (`8813e51c`), W9 with the stage 3 player (`077e8679`), W13 (`5a36febf`), the rest of W9 (`2c02f055`), W4 (`4a0ce3ff`, the join is `771674c7`). The two repairs of the import from 0.4 are on `claude/k2-import-leads` (`ea57f9f7`), described in `import-leads.md` there, and come after R0. R0 itself is joined up to `722ac9a3` (the join is `7bc376fc`), which its author had pushed without the word that it is green.

Faults that only the joined state showed, each repaired with a test that was red:

- **The slot map in a practice copy** (W9 and W4): written twice, and also after a no to the keys. The things of the copy alone decide now ([W4](reads/W4.md)).
- **The frame's stack** (W9 and the round): `Turns` had grown over its bound of 10 KiB. The answers of the reads lie in a box now.
- **The records that say where a copy's things come from** (W4 and R0): R0's walk over every kind of action, which proves that each one reads back from the journal, did not know them. It writes them and reads them back now.
- **A log that leads through Jumble and carries a notebook** (W13 and R0): the check says why it cannot be imported, so it promises no notebooks of an import. A new test, not red before, since the two were settled so at once.
- **The language product's inventory** lacked `film.rs` (W8), `jumble_engine.rs` (W13) and `layer/things.rs` (W4). `language_package.py check` was red and is green.
- **The names of a lesson's start** (W9 and the round): `host/src/lessons/start.rs` read the history as a slice; it asks the history's own reader now.

## What ran

| State | Green | Red |
| --- | --- | --- |
| `b70b39f5`, the rest of W9 joined | host: `lesson_jumble`, `lesson_deeds`, `lesson_branches`, `reads`, `seams`, `turns`, `results`, and `lifecycle` with `lesson`. Python: `test_d03_e`, `test_language_scans`, `test_ci_headless` | `test_renderer_shell`, five, the same as before the join |
| `771674c7`, W4 joined | host `lifecycle`: things, slot map, answers (8) | none |
| The same without the last repair, which is two lines in `plan()` of `lifecycle.rs` | host `lifecycle` whole, in parts (166 tests, 2 ignored), lib 138, `k2_fixtures` 21, `overlay` 114, `backup` 25; shell editor 248; `c600-session` 587; `c600-overlay` 167 (with R0's next state beside it); `c600-k2-judge` 192 and `c600-command` 615, both stopped before their end because R0's line moved | `lifecycle`, two, as root; lib, two; editor, four; session `r2_1`, `r2_3` |
| `7bc376fc`, R0 joined up to `722ac9a3` | `c600-log` 70, `c600-overlay` 167, `c600-session` 603, `c600-command` 1168 (whole, 15 slow ones ignored). At `2d57906f`, which adds only the inventory: `language_package.py check`, `docs.py --check`, `test_command_table`, `test_d03_e`, `test_language_scans`, `test_ci_headless`. **Still running when this was written: the host whole, the shell editor, `c600-k2-judge`** | session `r2_1`, `r2_3` |
| `ea57f9f7`, the import | `c600-migrate` whole, 180 | none. The host's `import` is not run |

Host `lifecycle` needs more than 11 GB in one process, and the system ended it once. In parts of seven tests, each part a process, it takes under 1 GB and a fraction of the time.

Not run: the other suites of the host on `771674c7`, clippy, anything that needs Windows, PowerShell or .NET.

## Red, and why

- As root only, where a file that may not be written is written all the same: `a_session_in_recovery_keeps_its_unsaved_documents`, `session_in_recovery_can_close_and_releases_lock`, `audit_a_failed_opening_changes_nothing`, session `r2_1` and `r2_3`. All five are green on the join of R0 when an ordinary user runs them (1 January 2027).
- Without Windows: `audit_p8_02_bridge_paths_post_grant_session_and_nested_open` (it tries the long form of a Windows path), host lib `program_initial_start_requires_checked_runtime` and `program_restart_requires_checked_runtime`; `test_renderer_shell` `test_a_d02_launch…` and `test_a_solver_s_start_brings_no_session` (PowerShell).
- Recorded answers of the editor (`imports`, `filter_answers`, `preview_answers`, `research_answers`): R0's line has them anew.
- For the window's half: `test_the_host_library_calls_match_its_rust_source` misses W8's `m6h_film_seek`, `_play` and `_stop` in the C# list, and two tests of `solve-state.json` miss a verdict for 180 members of the window that came with the round.

## Who read what

- W8, W9, W13, W16, W17, W4: [reads/](reads/). The repair of W4's hang: read by the joining session, which did not write it.
- What the merge of W4 settled by hand (`bf21c369`): a fresh reader, MERGE. The locks of LV4 and LV10 (`bc4fdf32`) and the stage 3 rule on undo (`fcc64bdc`): this session, which did not write them, nothing blocks.
- The two repairs of the import: a fresh reader, one finding on the wording, repaired, then MERGE.
- What this session settled by hand in `b70b39f5`, `771674c7` and the join of R0: a fresh reader, MERGE, nothing blocks. Two changes of tests came after that read: the records of a copy's things in R0's walk, and the inventory.

## For stage 3

- A rescue of a practice copy (`lifecycle/rescue.rs`, `texts()`) leaves the copy's own customisations and script files in the old folder. They are not lost there. Smallest repair: copy `overlay/`, `files/`, the record of the texts and `scripts.json` as well.
- A consent that the solver takes back in the solve while a practice copy is being made is not in `Carried::ended`, which is read when the copy is asked for (`lifecycle.rs`, `present`), so the copy may still run that text. Suspected from the source; whether the window lets one take it back then was not looked at. Smallest repair: read it when the copy takes its place.
- The end of a consent that the disk refused in a copy is forgotten when the copy is left (`overlay/copies.rs`, `memory_of`). It needs a disk that fails. Smallest repair: hand it to the next opening of that copy.
- A take-back that still waits when a copy is left and opened again at once may be read too late (`overlay/copies.rs`). Suspected from the source. Smallest repair: let the opening wait for the jobs of its archive.
- A log that cannot be imported because its way leads through Jumble says nothing of the notebooks that it lacks (`c600-session/src/documents.rs`, `check`). Smallest repair: tell what it lacks also there.
- The lists of the packages: `reads/W4.md`, `reads/W8.md`, `reads/W9.md`, `reads/W13.md`, `reads/W16.md`, `reads/W17.md`.
