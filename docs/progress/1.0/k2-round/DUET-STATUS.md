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
- `independent_audit`: `audit_a_failed_opening_changes_nothing` (root writes into a read-only file, so the opening does not fail) and `audit_p8_02_bridge_paths_post_grant_session_and_nested_open` (a path that begins with `\\\\?\\` is an ordinary name on Linux). The second leaves a folder of that name in `renderer/bridge/host/`: do not commit it.

For the integrator: `tools/looklab/tests/Program.cs` adds the tests of S2, S3, GB1 and S4 three times (and S5 twice), so they run three times over. It looks like what a join left; not changed here.

## Pieces

| Piece | Branch | Commit | State |
| --- | --- | --- | --- |
| `p6-last-buffer` | `duet/p6-last-buffer` | none yet | started |
| `small-engine` | `duet/small-engine` | none yet | started |
| `p3-tree` | `duet/p3-tree` | none yet | started |
| `p7-notebook` | `duet/p7-notebook` | none yet | started |

## Findings in the day's change on `claude/k2-round`

Being read; none reported yet.
