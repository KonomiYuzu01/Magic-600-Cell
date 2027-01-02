# State of the cloud queue

What the builder in the cloud has done of [DUET.md](DUET.md). Kept on `duet/joined` by one thread alone. To go on from here: read DUET.md again from `claude/k2-round`, then this page.

Runs until Monday 4 January 2027, 06:00 Pacific time, or until the queue is done.

## Machine

- Pushing to `duet/*` works.
- Ubuntu 24.04, 4 cores, 15 GB. Rust 1.100.1, Python 3.13.18, NumPy 2.5.3 (the pinned engine environment has CPython 3.14.7 and NumPy 2.3.5).
- .NET SDK 10.0.116 with the 8.0.34 runtime, from Ubuntu's archive. SDK 8.0.134 installs, but its compiler crashes on `LookLab.Tests` (NullReferenceException in Roslyn), before any change of ours. SDK 10 accepts calls that .NET 8 lacks: the list in README.md is checked by eye.
- Rust runs with `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0`; with the defaults the workspace's tests fill the disk.
- Godot 4.7.2 (.NET, the release file from GitHub) starts with `--headless --version`; the project and a virtual screen were not tried. No Windows, DirectX or real window.

## Base on Linux

Of `claude/k2-round` at `ce742cff`, 2 January 2027 (UTC).

**Window tests:** 2504 run in 226 s; 2492 passed, 0 skipped, 12 failed. By the messages and the code of the tests, all 12 are differences between Linux and Windows:

- Windows paths, which Linux does not take apart: `K2P2TheNoticeOfACutStepIsSaidOnce`, `K2P2ARowSaysTheHostsReason`, `K2P2ARecoveryCopyBelongsToItsSolve`, `K2P2ACloseThatWasNotWholeIsTold`, `K2P2OneFunctionFollowsTheHost`, `K2P2ACloseTellsOfTheSolveThatWasOpen`, `K2EditorTheMissingFileIsNamed`, `K2ResumeOpensBesideTheFrame`, `K2ResumeThatFailsChangesNothing`.
- Sharing of an open file, which Linux does not enforce the same way: `K2UnitPreviewWriteNeverOpensOrFlushesToPlatter`, `Places: never half a list, and a reader costs nothing but a moment`.
- The order in which the system lists files: `K2FinishAChoiceMovesOnlyTheFrame` (the same three lines, in another order).

**`python tools/ci/renew.py --check`:** one file out of date before any join of ours: `renderer/shell/solve-state.json`, `RepairsAdapter._owner (window)` is gone.

**`docs/progress/1.0/k2-round/check.py`** and **`tools/wiki/lint.py`:** green.

**Rust:** the workspace in `rust/` and the one in `renderer/bridge/` compile, tests included. Their tests are running, two crates at a time. Green so far: `c600-render-ffi`, `c600-shell-editor`, `c600-shell-lx4`. `c600-shell-host` is not through yet; red so far, each because the test needs Windows or a user who is not root:

- `programs::tests::program_initial_start_requires_checked_runtime` and `program_restart_requires_checked_runtime`: panic at `Windows`, `host/src/programs/tests.rs:47`.
- `independent_audit`: `audit_a_failed_opening_changes_nothing` (root writes into a read-only file, so the opening does not fail) and `audit_p8_02_bridge_paths_post_grant_session_and_nested_open` (a path that begins with `\\?\` is an ordinary name on Linux). The second leaves a folder of that name in `renderer/bridge/host/`: do not commit it.

For the integrator: `tools/looklab/tests/Program.cs` adds the tests of S2, S3, GB1 and S4 three times (and S5 twice), so they run three times over. It looks like what a join left; not changed here.

## Pieces

Joined means: read by somebody who did not write it, merged into `duet/joined`, and the tests named under "After the joins" ran there. None of them was seen in the real window. `state.tsv` is not written here: the integrator writes it when a piece was tried in the window.

### `p7-notebook`: joined (branch `duet/p7-notebook`, 7ee61aaa)

- Done: P7.13, P7.14, P7.15, P7.26, P7.28, P7.29; of P7.30 the model and the setting. Not done: P7.30's visible half (the Pause switch and the finder's row).
- Ran on its branch: the window tests, 2512 of 2524, the 12 of the base red; the reader's 10 Rust tests; the C# binding against the real library; the shell compiles against Godot.NET.Sdk 4.7.2.
- Read by a fresh reader: 6 findings, all repaired with a test each, and the repairs read again.
- The window still needs: the editor library's version number (still 5, with six new exports); an owner that makes and disposes `NotebookPage`; an `ICellHost`; `Turned` on each change of the solve, `Tick` per frame, `ChecksGone` when an import changes, `Checked` with the Imports number of the same page. `m6h_program_result` does not name the step and state that a run read, and `m6h_set_program` does not say whether an entry only reads: both are needed.
- Open: after a restart only text, step and state decide whether a result is fresh, because the file keeps no revision, so a lock made since is not seen. One step back after 3,001 keystrokes in one stay in a cell of 200 kB took 5.5 s in the debug library.

### `p3-tree`: joined (branch `duet/p3-tree`, 73694311)

- Done: P3.1, P3.2, P3.3; the model halves of P3.10, P3.11, P3.12; P3.26 as `SolveTree.Open` and `Knows`.
- Ran on its branch: the window tests, 2529 of 2541, the 12 of the base red; 45 tests of the host's readings; of `c600-command` branches, goals and stretches; the shell compiles. Each test seen red once but `P3TheHostTellsWhatTheEngineTells`, which tests only the port.
- Read by a fresh reader: 1 blocker and 9 smaller, repaired, and the repairs read again. Not read: the last small repair (a refused distance is asked once) and two guard tests brought up to date.
- The window still needs: the time line and the list (nothing draws the tree; `TreeSeen` and `GoalSeen` in `HistoryAdapter` are to be set); the keys G, F2, Shift+G, Delete; `ShellPreview.Goal`, which does not exist yet (P2.19).
- Open: the undo question over acts that changed lines gives the turns of the way and the count of acts, not the turns of the acts. `P3Host` does not port a partial undo out of a scramble, nor the limit of a page in bytes. The places on the time line are provisional until `Placed`. **For the integrator:** P3.23 calls an import one more step, but the engine begins a new solve there.

### `small-engine`: joined (branch `duet/small-engine`, e8097384)

- Done: P3.27, P7.12 (a real fault, repaired), P7.43.
- Ran on its branch: `c600-command`, `c600-session` and the editor crate whole; 15 parts of the host's tests; `test_language_scans`. Red there and on its base: 1 of the host's `services`, 3 of `solves`; 2 that need Windows; 3 on permissions, as root. Not run there: the other parts of the host, the window tests.
- Read by a fresh reader from the code alone: nothing blocks; two sentences repaired.
- The window still needs: P3.28 to show `finished_on`; `ServiceAnswers.cs` to read the line and cell of a compile problem; P7.39 for the words of the consent sheet.
- To know: while the solver stands back on the finished trial line itself, `finished_on` is null, by the package's words. P7.43 also refuses the marks place, stop and end, since a piece's number names them, and links in xy and table drawings; the older test that an imported drawing of a piece on the puzzle is shown was changed to that decision. P9 writes `own_views.rs` too.

### `p4-plan`: joined (branch `duet/p4-plan`, 59f410f8)

- Done: P4.1, P4.2, P4.3, P4.19, as models without a window (`Model/OrbitPlan.cs`). Not done: the other numbers of P4.
- Ran on its branch: its 23 tests; the window tests, 2471 run, the 12 of the base red. No Rust changed.
- Read by a fresh reader: five findings, three of them lost text; all repaired with tests, and looked at again.
- The window still needs: an adapter for `IPlanHost` (`Send` with `Expect`, the shared `Unsent`); calls of `Take`, `Step` and `Close`; `Unsaved` in the question before closing; no blank field to write in while `Stored` is null; counts only through `Tile`, `Next` and `SecondsElsewhere`. `K2InsteadNamed` holds `solve.plan.set` and `solve.plan.take` until P4.21. The tool in the receipt of `solve.plan.take` is not read yet (P4.14).
- For the list of stage 3: typing the old text back during the settling of the keys, or during the reading before a save, loses that step back (shown only with the fake host); a note with half a surrogate pair stays "unsaved".

### `p6-last-buffer`: joined (branch `duet/p6-last-buffer`, 4745ff58)

- Done: P6.26 whole. 452 constructions equal the recorded answers of 0.4. P6.27, its window, is another piece.
- Ran on its branch: `c600-kernel`, `c600-session` and `c600-command` whole, and after the last repairs the parts `things`, `endgame`, `making`, `kn5`, `build`, `round_rows`; the host's integration tests; three Python scans. Each "never" test of the engine seen red once.
- Read by a fresh reader, twice: nothing blocks. Minor and open: a forged write of `session.practice.things` may hold values that name nothing (`things.rs`, `reads`); `W4-window.md` line 34 does not list the kind `last_buffer`.
- The window still needs: the shelf of P6.27 with the readings `endgame.choices`, `endgame.word` and `endgame.values` and the result type `endgame_check`; `Instead.cs` lines 80 to 82 still send the solver elsewhere for these three rows; the kind `last_buffer` in the answer of a practice copy.

### After the joins

On Linux, each join after the one before, on `claude/k2-round` up to `001744d3`:

- The window tests: 2468 with `p7-notebook`, 2507 with `p3-tree`, 2507 with `small-engine`, 2530 with `p4-plan`, 2530 with `p6-last-buffer`; each time 12 failed, the same 12 as in the base. (The base had 2504 because some ran three times.)
- `tests/test_renderer_shell.py`: 2 errors after each join, `D02Launch.test_a_d02_launch_shows_without_activation_and_records_no_private_path` and `K2P2Lifecycle.test_a_solver_s_start_brings_no_session`; the builders of `p7-notebook` saw both without the piece too.
- `tests/test_language_scans.py`, after all five: 12 of 12.
- `python tools/ci/renew.py`: up to date. `--answers`, which needs cargo, did not run yet.
- `c600-shell-editor` whole, with `p7-notebook` and `p3-tree` joined: 1 red, `mixed_answers`, whose kept answer holds how far a computation had come when it was asked (`done` 0 against 379). Run alone it passed three times: it depends on how busy the machine is.
- The other Rust tests of the changed crates in the joined tree: still to run, after `p6-last-buffer`.

## Findings in the day's change on `claude/k2-round`

Being read; none reported yet.
