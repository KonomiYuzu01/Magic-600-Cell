# The last tests of the joined tree

For whoever goes on with the queue from `duet/joined` at `4ac96c31`. The run has ended. Written by the thread that joined the five pieces; it writes nothing more.

## One red test is new: a kept answer is out of date

`the_ways_of_the_strip_from_the_target_to_the_undo` (`renderer/bridge/editor/tests/strip_answers.rs`) is red in the joined tree, each of four times, and green on the base and with `p7-notebook` and `p3-tree` joined.

- **Cause:** `tools/looklab/tests/host_strip_answers.json` keeps the digest of the kernel's sources (`entry` of a way, `rust/c600-command/src/layer/setups.rs:319`). `p6-last-buffer` changed `rust/c600-kernel/src/lib.rs`, so the digest is another one.
- **Not a wrong answer:** the file was written anew for a trial and compared. It differs in the two `entry` digests and in nothing else. The trial was taken back; the file in the tree is the old one.
- **Repair, not done here:** `C600_WRITE_ANSWERS=1 cargo test --manifest-path renderer/bridge/Cargo.toml -p c600-shell-editor --test strip_answers`, then the window tests (`K2Strip`). `python tools/ci/renew.py --answers` also looks for other files of this kind; it did not run.

## What ran

Linux, as root, without a window: every test program of the five crates that the pieces changed, 234 in all, built from the joined tree. 15 tests are red, the one above and 14 that are red on the base too.

| Crate | Programs | Passed | Red | Of these red on the base |
| --- | --- | --- | --- | --- |
| `c600-kernel` | 10 | 102 | 0 | 0 |
| `c600-session` | 52 | 624 | 2 | 2 |
| `c600-command` | 87 | 1201 | 0 | 0 |
| `c600-shell-host` | 58 | 1130 | 12 | 12 |
| `c600-shell-editor` | 27 | 261 | 1 | 0 |

`lifecycle` of the host was killed for lack of memory in `openings::practice::every_step_of_a_copy_of_the_present_state`. That test and the others left ran again, each in a process of its own: it passed, with a peak of 8.6 GB. The base run was killed in the same program.

Before this, on the same code: the window tests, 2530, with the 12 red of the base; `tests/test_renderer_shell.py`, 2 errors as before; `tests/test_language_scans.py`, green; `renew.py` without `--answers`, up to date.

## Red here and on the base

- As root a file that nobody may read or write is open all the same. Run without root's file rights, all five pass in the joined tree: `k2_store` `r2_1_recover_refuses_io_or_newer_version_and_renames_damaged_selected_texts` and `r2_3_recover_refuses_unreadable_log_instead_of_ignoring_it`; `independent_audit` `audit_a_failed_opening_changes_nothing`; `lifecycle` `a_session_in_recovery_keeps_its_unsaved_documents` and `session_in_recovery_can_close_and_releases_lock`.
- They need Windows or its paths: `program_initial_start_requires_checked_runtime` and `program_restart_requires_checked_runtime` (the host's unit tests); `pose_tree_live` `a_script_that_draws_nothing_leaves_the_panel_to_a_tree` and `repair6_script_holds_panel_and_takes_over_from_tree`; `independent_audit` `audit_p8_02_bridge_paths_post_grant_session_and_nested_open`.
- `solves`, Linux only: `a_solve_that_is_open_somewhere_is_marked`, `last::a_solve_that_does_not_open_is_told_and_nothing_takes_its_place`, `only_the_folder_of_the_solves_is_read`.
- `services` `the_saves_are_a_folder_of_the_session_and_no_other`: the save is refused with `KN7:busy.lane_full` where the test expects `KN4:resource_limit.disk_full`; nothing is lost.

The causes are told at more length in DUET-STATUS.md, "The failures".

## Did not run

- The other crates of `rust/` in the joined tree, also those that use the kernel, the session or the command layer (`c600-tools`, `c600-docs`, `c600-k2-judge`, `c600-overlay`, `c600-research` and more). On the base all were green but for the two of `k2_store`.
- The tests marked `#[ignore]`, the other Python tests, `renew.py --answers`.
- Anything on Windows or DirectX, and the real window.

## A correction to DUET-STATUS.md

It says that the Rust tests of the changed crates are still to run: this page is their result. `RUST_TEST_THREADS=1` does not save `lifecycle` from the lack of memory when other tests run beside it: run it alone. And of `p3-tree` it says that the last small repair and two guard tests were not read: the thread that joined has read them since (`73694311`), and nothing blocks. One guard now allows two places that send to the session, the history panel's and the tree's, both by a press.
