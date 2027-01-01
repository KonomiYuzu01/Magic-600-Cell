# Wiring round 2: the rehearsed joins, for the session that goes on

This branch is a rehearsal. It is pushed so that nothing of it is lost; nobody has to take it whole. It starts at `5c18da1a` of `claude/k2-wiring-2`, where only reads came since. The draft of the final page is [joined-draft.md](joined-draft.md); its fields in angle brackets are open.

## The commits, in the order of the real joins

`git log --first-parent` shows them: R0 (`196cc763`), W8 (`8813e51c` with the host's module renamed to `solve_pictures`), W9 with the stage 3 player (`077e8679`), the locks of LV4 and LV10 (`bc4fdf32`), the stage 3 rule on undo (`fcc64bdc`), W13 (`5a36febf`), and last W4 (`3492f856`), which is not finished. If R0's line has not moved, this history can be taken as it is. If it has, `git checkout <commit> -- <file>` gives each settled file.

My own code in it, which nobody else has read: `bc4fdf32`, `fcc64bdc`, and all of the last commit that is not W4's (below).

## What ran, and where

| State | Green | Red |
| --- | --- | --- |
| `bc4fdf32`, Rust workspace, each touched crate | command 1151, session 575, overlay 158, jumble-tool 119, render 53, research 142, k2-judge 363, migrate 177, editor 56 and the small ones | session `k2_store` r2_1 and r2_3 (only as root); research `panel_driver_end_to_end` (mended by `b0752871`, which comes with W13) |
| `bc4fdf32`, host without `lifecycle` | all but the list in the draft | `research` `all_eleven_built_rows_run_live_and_unbuilt_rows_say_so_plainly`: not on any earlier list, perhaps mended by `b0752871` too; look at it |
| `bc4fdf32`, shell editor | 246 | four, explained below |
| `bc4fdf32`, host `lifecycle` | 113 of 142; I stopped the run before the last 25 | `a_caller_gets_what_it_got_before` twice and `a_session_in_recovery_keeps_its_unsaved_documents`, all known; `an_undo_goes_back_over_a_start_with_a_slot_map`, new, below |
| `5a36febf`, log and session | 69 and 584 | r2_1 and r2_3 |
| The last commit, `c600-overlay --test own` | 43 | none |
| The last commit, `c600-shell-editor --test packages` | 64, two of them new | none |

Nothing else ran on the last commit: no other suite of the host, no `c600-command`, no clippy.

`an_undo_goes_back_over_a_start_with_a_slot_map` is a seam of W9 with the round. It undoes a new solve without the solver's yes, by the row and by the key, and the round refuses both now. So the test is most likely older than the rule. I read only the test; its message was not seen.

The four reds of the shell editor are no faults of the program:

- `imports`, `a_script_without_an_import_is_checked_as_it_always_was`: `CHECKED` pins the digest of `rust/c600-check/src/lib.rs`, which `1f3f7f32` changed. The new one is `d1dc3bf2f1614d51a9e29ea30840a3e63d61087dd1e7e54b9a61697f502e8d7a`.
- `filter_answers`, `preview_answers`, `research_answers`: the generated files `tools/looklab/tests/host_*_answers.json` are older than the round. Write them anew on the joined state with `C600_WRITE_ANSWERS=1`; the window's tests have to run with them.

## W4: what is settled, what is open

W4 was built before the library of saved versions and the consents for the texts of other authors came with R0. Both are settled so that a practice copy has its own, as it has its keys and modules: `c600-overlay/src/own.rs` (`Archive::copied`, `mine`), `own/consent.rs`, and in the host `overlay/copies.rs` (`Memory`, one for each archive), `overlay/practice.rs`, `lifecycle/things.rs`. The two new tests at the end of `editor/tests/packages.rs` say what must not happen.

Open, in this order:

1. **Merge `claude/bold-ptolemy-6aszia` at `4a0ce3ff`.** It holds three commits after `3492f856`.
   - `4a0ce3ff` repairs the hang that the read of W4 found: the end of the program waits only while the worker still has an answer to give. I read its whole difference, and nothing blocks. Its author reports the new test red without the repair, and green with it together with the two tests beside it (Linux); I have not run them. With it [reads/W4.md](reads/W4.md) can say MERGE.
   - `f99ec102`: I read it, and nothing blocks. `f4f82341` changes tests and a page only.
2. My own test of the hang, `the_end_of_the_program_waits_for_no_copy_that_waits_for_the_window` in `host/tests/openings/practice.rs`, never ran. Take it out at that merge: `the_window_closes_before_it_goes_to_the_copy` tests the same and more.
3. Name the kind `consent` and the library in `W4-window.md`.
4. Unused imports in `host/src/lifecycle.rs`: `Revision`, `SET_SAVE_ROW`, `saved_set_record`.
5. R0's tests that take a rescue once with `run.take(job)` need `run.enters(job)` now, since a copy is taken in two steps.
6. Run `c600-command`, `c600-session`, `c600-k2-judge`, and the host's lib, `openings`, `lifecycle`, `overlay`, `k2_fixtures`, and the editor's `library` and `record`.

For stage 3: a rescue of a practice copy (`lifecycle/rescue.rs`, `texts()`) leaves the copy's own customisations and script files in the old folder. They are not lost there. Smallest repair: copy `overlay/`, `files/`, the record of the texts and `scripts.json` as well.

## The two leads on the import from 0.4: nothing is changed, nothing ran

What follows comes from reading the source.

1. **A damaged log in the middle** (`c600-migrate/src/sqlite.rs`, `committed_pages`): looks right. The loop ends at the first bad frame and says nothing. The fixture `wal-bad-checksum` and the test `wal_salt_mismatch_discards_frame_and_suffix` expect that today.
   - A later frame can be checked with the stored checksum of the frame before it as the seed.
   - Valid frames behind the bad one prove nothing by themselves: a transaction that was spilled and rolled back leaves such frames. They have no commit mark.
   - One commit mark behind the bad frame is not proof either: when the last commit is torn, its first frames may be bad and its mark good. Two marks behind it prove that a whole commit is missing. What to say at exactly one has to be decided.
   - The reason does not reach the solver: the host's `import.rs` turns the error into the one word `damaged`.
2. **A long solve** (`convert.rs`, `store_path`): the limits look right, the numbers are not confirmed, and no fixture was built. The frozen format seems to forbid the full repair, in `docs/architecture/1.0/language/format-packet/README.md`:
   - line 545: each checkpoint's path record has the same `root` and `events` and selects its own `head`, so a shared path with an end for each checkpoint is no valid package; `package.rs:817` enforces it;
   - lines 179 to 196: the limits of a member are the limits of a record, and a larger profile needs its own version, "not an automatic split or retry".

   The converter can leave the raw copy out (`Options::raw_copy`), but the host always takes it (`import.rs:359`), and some data that the converter does not know needs it. This is a question of the format, so the owner decides it.
