# State of the cloud queue

**Stopped: nothing is in work.**

What the builder in the cloud has done of [DUET.md](DUET.md). It stands on `duet/joined` alone.

## In the program

Built, with the window that shows it where the number has one. None of them was tried in the real window, on Windows, with DirectX or with the real engine here: the PC tries them and enters them in `state.tsv`. W3 and P2 stand there since `7f36762a`; the others do not yet.

- **W3.1 to W3.6:** the marks of the pieces that are left.
- **P2.21, P2.22, P2.26, P2.27, P2.29:** what the stickers say.
- **P3.1 to P3.33:** the time line, the history, the record and the list of solves.
- **P4.1 to P4.7, P4.9, P4.11, P4.13 to P4.17, P4.20, P4.21:** the map of the orbits, the page of an orbit and the plan.
- **P6.1 to P6.28:** the desk of macros: the shelf, the sockets, the macro in hand over the views, the source, a copy kept, combining, comparing, checking, a reference (also from a stretch of the history), the certificate, the last buffer.
- **P7.1 to P7.31, P7.33 to P7.49:** the notebook, the box of files, the small editor, the library of modules, the scripts of other authors with the consent sheet.
- **W4.1 to W4.14:** the window of the practice copy; for W4.9 and W4.10 see "Half".
- **W12.1 to W12.3:** the rescue of a damaged solve, from the list, from the start and from an opening that fails; its question stands on the sheet that the program has.

## Half: model or host only

- **P2.24:** in the program and switched off (`ShellPreview.PicksDimmed` is false), because the core takes no pick on a dimmed sticker. On the PC `styledIdPs` in `styled.hlsl` must change and pass the frame-rate gate; then the switch is set to true.
- **P4.8:** own tools with versions cannot be listed. **P4.10:** the plan's bar beside the gauges under Jumble waits for P8, and an unknown frame has no mark in a real solve. **P4.12:** three old commands point to the page in words only. **P4.18:** the rule of the opening is tested, and was never opened with the real engine. **P4.19:** the page of the day waits for P11.
- **P6, the shelves "Blocks" and "Sets":** they list only the groups of the layers of locks, since the engine has no reading that lists the others.
- **W4.9, W4.10:** they stand in the docks of today (own changes, looks, key map) and move when P11's pages are built.
- **P7.32:** the caret does not move the slider, since the engine does not say which step comes from which line. Beside it: Shift+F5 and Ctrl+Shift+S work and cannot be bound to other keys.
- **P11.14:** the engine and the keys. **P11.15 to P11.18:** the kept sets of keys, as models.
- **W12.7, W12.25:** the host.

## Faults by module

Met on the way, each repaired once when everything that the round builds in its module is built. What a piece left open stands with the piece below as well.

- **Saves and documents:** closed with `duet/repair-saves`, see "Repairs" below.
- **Log and policy:** `c600-session/src/documents/passing.rs:98`, a word in the draft still takes its name and digest into an exported log; `:62`, the same of a macro's origin (only read).
- **Blocks:** `c600-command/src/layer/blocks.rs:105`, `block.add_current` on a member that a word carried; `c600-command/src/layer/block_reference.rs:202`, members stand by place and not by the order of joining.
- **Check and run of scripts:** closed with `duet/repair-boundary`, see "Repairs" below. Once red there and not looked into: the backup test `a_stop_leaves_the_folder_as_it_was`; it was green in the joined tree.
- **Notebook, tree and plan:** `duet/repair-models`, `2360ccd0`, is joined with `p4-window`. Every row of DUET.md on them was real and is repaired, and seven findings of two readers too; those seven were not read again.
- **The page of an orbit:** `tools/looklab/app/Chrome/Ui/OrbitPage.cs:131` says "4 other piece".
- **Stage 3's players:** `docs/progress/1.0/stage3-scenarios.json:281` and `:282` have no example for `target.frame.set` and `block.reference.set`.
- **Engine, timing:** `a_stop_is_heard_inside_one_word_of_100_000_turns` (`c600-command/tests/replay_film.rs:2226`) is red when much runs beside it and was green alone, seven times of seven.
- **Host, timing:** `evidence`, `a_full_queue_loses_the_record_and_keeps_nobody_waiting` is red three times of ten alone; red once at the last join.
- **Keyboard after a rebuild of the window:** `OrbitMapView.cs:177`, `HistoryList.cs:155` and `TimeLine.cs:133` lose it; the builder of P7 proposes `IPartList` in place of `IKeepsKeys`.
- **Notebook, to be tried with the real engine:** "run from here" may stop after the first cell; a cell that was never run may read as another author's after a restart. Both are suspected and not seen.
- **Sheets:** `CommandPalette.cs`, `ChromeOverlay.Sheet`: other sheets may take Space and Tab wrongly, as the sheet of the practice copy did before its repair. Inferred, not tried.

## Go on from here

State of 2 January 2027, 06:35 Pacific time. The queue is built in Claude Duet. One task there joins: it alone writes `duet/joined` and this file and builds no piece. Each piece has a task and a branch `duet/<piece>` of its own. **Nothing is in building, and no branch waits for its join.** The pieces that the owner gave are done; nothing else was begun (DUET.md, "finish what is in hand, begin nothing new").

1. Set up as "Machine" says. Fetch, and read [DUET.md](DUET.md) again from `claude/k2-round`, first "The owner's rule of 2 January 2027": building goes first.
2. Joined in `duet/joined`: the first five pieces, `w3-marks`, `p6-desk`, `p6-compare`, `p2-held`, `p11-kept`, `w12-host`, `p4-window`, `p6-window`, `p3-window`, `w4-copy`, `p7-window`, and the repairs `repair-boundary`, `repair-models` and `repair-saves`. `claude/k2-round` is merged in up to `adc6c0f7`, its newest state.
3. **For the PC now:** build the program, and try the list "In the program" in the real window with the real engine, at 1280 and 1920: the notebook first (run from here, a restart with a cell that was never run, 200 cells scrolled, the consent sheet and the column of own tools, of which there is no picture), then the opening of P4's plan, one rescue of a damaged solve, and the colours of the locks. Then the shader of P2.24.
4. Not begun, and for later: the window of P11, whose models are here, and what follows `w4-copy` in the queue of DUET.md (`w5-facts`, `p10-pane` and on).
5. A join is: merge, compile, the piece's own tests and the window tests, push. After `renew.py` on Linux put `RepairsAdapter._owner` back into `renderer/shell/solve-state.json`; `test_renderer_shell.py` then has one red more here (`test_every_member_that_can_keep_a_solve_is_named`), and is right on Windows.

Until Monday 4 January 2027, 06:00 Pacific time, or until the queue is done.

## Machine

- Pushing to `duet/*` works.
- Ubuntu 24.04, 4 cores, 15 GB. Rust 1.100.1, Python 3.13.18, NumPy 2.5.3 (the pinned engine environment has CPython 3.14.7 and NumPy 2.3.5).
- .NET SDK 10.0.116 with the 8.0.34 runtime, from Ubuntu's archive. Set up the same way in Claude Duet on 1 January, and the tests are the same. SDK 8.0.134 installs, but its compiler crashes on `LookLab.Tests` (NullReferenceException in Roslyn), before any change of ours. SDK 10 accepts calls that .NET 8 lacks: the list in README.md is checked by eye.
- Rust runs with `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0`; with the defaults the workspace's tests fill the disk.
- Long in the debug build, over 25 minutes when much runs beside them: `jumble_scramble` and `replay_film` of `c600-command`, `lifecycle` of the host, `unit` of `c600-k2-judge`. `CARGO_PROFILE_TEST_OPT_LEVEL=2` helps with the first two. `lifecycle` took 11 GB with two test threads and was killed for it: run it alone. `RUST_TEST_THREADS=1` is not enough when other tests run beside it: one test of a practice copy takes 8.6 GB.
- As root, tests that make a file nobody may read or write fail. Without root's file rights: `setpriv --bounding-set -dac_override,-dac_read_search --inh-caps -dac_override,-dac_read_search <program>`.
- To set up: `apt-get update && apt-get install -y dotnet-sdk-8.0 dotnet-sdk-10.0`. Microsoft's and Godot's own hosts are refused here; GitHub's release files and nuget.org answer.
- To compile the shell: `build_shell.stage(<new folder>)`, then `dotnet build` there with `M600_GODOT_NUPKGS` set to the folder `nupkgs` of Godot's release file. In the checkout itself it does not compile, since the frame's sources are copied in.
- Godot 4.7.2 (.NET, the release file from GitHub) starts with `--headless --version`; the project and a virtual screen were not tried. No Windows, DirectX or real window.

## Base on Linux

Of `claude/k2-round` at `ce742cff`, 2 January 2027 (UTC).

**Window tests:** 2504 run in 226 s; 2492 passed, 0 skipped, 12 failed. By the messages and the code of the tests, all 12 are differences between Linux and Windows:

- Windows paths, which Linux does not take apart: `K2P2TheNoticeOfACutStepIsSaidOnce`, `K2P2ARowSaysTheHostsReason`, `K2P2ARecoveryCopyBelongsToItsSolve`, `K2P2ACloseThatWasNotWholeIsTold`, `K2P2OneFunctionFollowsTheHost`, `K2P2ACloseTellsOfTheSolveThatWasOpen`, `K2EditorTheMissingFileIsNamed`, `K2ResumeOpensBesideTheFrame`, `K2ResumeThatFailsChangesNothing`.
- Sharing of an open file, which Linux does not enforce the same way: `K2UnitPreviewWriteNeverOpensOrFlushesToPlatter`, `Places: never half a list, and a reader costs nothing but a moment`.
- The order in which the system lists files: `K2FinishAChoiceMovesOnlyTheFrame` (the same three lines, in another order).

**`python tools/ci/renew.py --check`:** one file out of date before any join of ours: `renderer/shell/solve-state.json`, `RepairsAdapter._owner (window)` is gone.

**`docs/progress/1.0/k2-round/check.py`** and **`tools/wiki/lint.py`:** green.

**Rust:** all 242 test programs of `rust/` ran: 3,185 tests passed, 2 failed. All 58 of `c600-shell-host` ran: 1,125 passed, 12 failed. Each red test with its cause stands under "The failures" below. `c600-render-ffi`, `c600-shell-editor` and `c600-shell-lx4` are green. `independent_audit` leaves a folder whose name begins with `\\?\` in `renderer/bridge/host/`: do not commit it.

## Pieces

Joined means: read by somebody who did not write it, merged into `duet/joined`, and the tests named under "After the joins" ran there. None of them was seen in the real window. `state.tsv` is not written here: the integrator writes it when a piece was tried in the window.

### `p7-window`: joined (branch `duet/p7-window`, 26078120)

- Done and half: the numbers stand in the two lists at the top.
- Ran on its branch, by its builder: the window tests whole once, 2827 with 20 red, 12 of them the base's; the other 8 were put right and run again by themselves. Its lab page at 1280 and 1920, 15 states each; the consent sheet and the column of own tools were not pictured.
- Ran at the join: "After the joins", last line. No conflict.
- In the engine only the question whether an entry only reads moved, unchanged, from the host into `c600-check`, where the editor asks it too. The editor library's version is 6 now.
- Nobody else read it, as the owner's rule says; the joining task read its change of the engine.

### `p3-window`: joined (branch `duet/p3-window`, 65699f78)

- Done: all numbers of P3.md, in the program; the old History panel is out.
- Ran on its branch, by its builder: 2781 window tests, the 12 of the base red and two counts of colours, both put right; 889 checks of its lab page under a virtual screen, with the sample window and an imitated record of the solve. The engine's tests ran before its last merge only.
- Ran at the join: "After the joins", last line. Nine conflicts, all in lists and counts: both sides stay.
- A first trial here at `13dfd261` had nine new reds in the window tests; its builder has put them right.

### `w4-copy`: joined (branch `duet/w4-copy`, 8e895a13)

- Done: W4.1 to W4.14, in the program; W4.9 and W4.10 in the docks of today.
- Ran on its branch, by its builder: 2782 window tests, the 12 of the base red; its lab page, 99 checks at three sizes, 11 of 30 pictures looked at. **Its new tests were not seen red first.** It changed no Rust.

### `p4-window`: joined (branch `duet/p4-window`, 7220d582)

- Done and half: the numbers stand in the two lists at the top. It brought `duet/repair-models` in.
- Ran on its branch, by its builder, with `duet/joined` merged in: 2762 window tests, the 12 of the base red.
- Ran at the join: "After the joins", last lines. One conflict, in `ShellAdapters.Modules.cs`: both sides stay.
- To look at on the PC: three colours for locks are new in plain and in two themes, and the lock on the plan's bar turns from amber to green in a real solve; the opening with the real engine.

### `p6-window`: joined (branch `duet/p6-window`, d6807ddd)

- Done and half: the numbers stand in the two lists at the top.
- The page "hand" failed three checks at 1280 for a while. The page was wrong and not the hand: it took its places in the one frame in which the views have no size while the frame is built anew. It is put right, and the pages of the hand, the shelf and the sockets pass at 1280 and 1920 after the last merge.
- Ran on its branch, by its builder: 2777 window tests, the 12 of the base red; the lab's page in Godot at 1280x720 and 1920x1080 with a stand-in for the engine.
- Ran at the join: "After the joins", last lines. Two checks of the source were red at the first part and were put right.
- Nobody read it, as the owner's rule says.
- To look at on the PC: at 1280 the drawer of the shelf covers a part of Global.

### Repairs: `repair-saves` is joined (branch `duet/repair-saves`, c6eec8f9)

- All its rows of DUET.md, each seen red first, with the row on `links.rs`: a kept text belongs to one file, and there is one way to change `places.json`. No new field in a file. One reader; the repairs of that reader's three findings were not read again.
- Ran on the last commit, by its builder, all green: `c600-session` 675, the command layer 1,238, the editor 262, the other crates that use them 553, the judge 401. The host ran at `a19605e2`, before the last three repairs: 976 green and 9 red as on the base, `lifecycle` 171 green. In the joined tree (`0e0088ba`) 104 tests of `lifecycle` ended, one at a time: 103 green and the 1 red of the base; then the machine stopped the program for its memory, and the rest did not run.

### Repairs: `repair-boundary` is joined (branch `duet/repair-boundary`, 552af4b7)

- All seven rows of DUET.md on `c600-check` and `c600-run`, each seen red first, and read by a fresh reader.
- Ran in the joined tree (`f95efe91` with the branch): `c600-check`, `c600-run`, `c600-debug` and `c600-editor` 579 passed; `c600-shell-editor` 262 passed, so the two reds that were seen on an earlier commit are gone; `c600-session` 634 passed and the 2 known red; `c600-command` but for `jumble_scramble` and `replay_film` 1,187 passed; the host but for `lifecycle` 975 passed, 10 red as on the base.

### `w12-host`: joined (branch `duet/w12-host`, 8e089e55)

- Done: W12.1 to W12.3; the host's halves of W12.7 and W12.25. Not done: their windows.
- Ran on its branch, by its builder: 2482 window tests, the 12 of the base red, before its last commit, which changed no window; the host's `lifecycle`, `seams`, `solves` red only as the base, `long_solves` green; 46 of the 86 programs of the command layer, green. Not run: `c600-log` and the judge after the last change.
- Ran at the join: "After the joins", last lines.
- Read by five fresh readers, each of whom found something; the last commit, two repairs as the last reader proposed them, was read by nobody. The five rows of DUET.md on it are repaired, each seen red first: an unsaved text that the solver gives up goes only when nothing can refuse the switch any more.
- Its file is `layer/block_reference.rs`, since the macros have a `layer/reference.rs`.
- The window still needs: the two ticks of the export, the controls for the Target's frame and for the carried block, a key and a row of the finder for the next place, and one rescue in the real window.

### `p11-kept`: joined (branch `duet/p11-kept`, 3e65d153)

- Done: P11.14 (the engine: nobody takes Escape, Shift at the start, or Alt+F4) and the models of P11.15 to P11.18, among them the page of the day with the line for tomorrow. `claude/k2-round` has the repaired state too.
- Ran on its branch, by its builder: 2519 window tests, the 12 of the base red; the shell's scripts with the 2 known errors. Its repairs after the first state changed no Rust; P11.14 had changed `c600-overlay` and the host's `turns.rs`.
- Ran at the join, together with `p2-held`: "After the joins", last line.
- Read by fresh readers, one after another. The third and the fourth reading, here, held the join back: closing the page could write over the stored line of another solve. The saving was built anew, each order of events seen red first; the last reader found nothing that blocks. The four small changes after that were read by the joining task: nothing blocks.
- The window still needs: an `IDayHost`, with the new `Prepare()`, which works off the waiting keys before the line is read or written.
- For the list of stage 3, no stored text is lost: an emptied field is not remembered as a deletion when nobody knows whether its save arrived; a space at the end can go when typing meets a reading; a typed line equal to the one just named is still called another.

### `p2-held`: joined (branch `duet/p2-held`, c41e3ab9)

- Done: P2.21, P2.22, P2.26, P2.27, P2.29. **Not done: P2.24**, which is written and switched off; see "Half".
- Ran on its branch, by its builder: 2593 window tests, the 12 of the base red; 68 of the host, 30 of `lock_rows`; the shell compiles; the page `p2-held` of the lab without a picture, 328 checks. Two later assertions were not seen red by themselves: the pages of "N more lines", and the refusing of an outdated answer. Its pictures were taken before the last two repairs.
- Ran at the join, together with `p11-kept`: "After the joins", last line.
- Read three times by fresh readers; two findings had to be repaired, one repair was found without effect and repaired again; the last reading of the code found nothing that blocks.
- The window still needs a look: whether "just moved" can be told from a preview, since only the colour differs; a word that a cut stops may name only the cap while a key is being worked on; at most 8 pieces of a layer light up.
- To know: the lab's page crashes on Linux when its window shrinks from 1920 to 1280, and the older page `k0-over` does so too.

### `p6-compare`: joined (branch `duet/p6-compare`, 8d6e6b33)

- Done: the engine's and the host's halves of P6.22 to P6.25: comparing two macros, a check against a reference, the kept reference word, and the certificate of a check.
- Ran on its branch, by its builder: the 15 crates that depend on the command layer, 2,966 passed and 3 red (two by root's rights; `keeper` once under full load, three times green alone); all 58 programs of the host at some time, red only as the base.
- Ran at the join (`c786cd4f`, over `64a001f7`): `c600-command` whole, 1,220 passed and 1 red; `c600-kernel` and `c600-session` whole, in a trial join over `874af8f5`, red only the two of `k2_store`; 2638 window tests, the same 12 red; the shell compiles; `renew.py` made the language inventory anew; the quick Python suites green. The one red, `a_stop_is_heard_inside_one_word_of_100_000_turns` of `replay_film`, holds a silence against a measured time (63 ms against 59 ms) and ran while other tests did; alone it passed three times. Not run at this join: the host's tests, which follow with `w12-host`.
- Read by a fresh reader, and the repairs once more: nothing blocks.
- Open: (1) a second question of the same kind marks the older, still right answer as out of date, a false alarm that came with a repair; (2) a reference typed first and then given with the same turns by a program is kept without the program's name; (3) after undo and redo the check of a variant gives the source macro with its old version, and using it is refused.
- The window still needs: controls for compare, check, reference and certificate; `reference.word` and the three new results read; the reference of a practice copy known; the lines of `Instead.cs` that still point elsewhere.

### `p6-desk`: joined (branch `duet/p6-desk`, bfa57cbf)

- Done, as models without a window: P6.1, P6.2, the model halves of P6.11 to P6.13 and P6.19 to P6.21 (`Model/MacroDesk.cs` and four beside it). Nothing in the program makes them yet.
- Ran on its branch, by its builder: the window tests with the 12 of the base red, and single changes of the code that the tests caught. Only P6.2 and the repairs were written test first; the rest was proved by breaking the code afterwards.
- Ran at the join, over `874af8f5`: 2638 window tests, the same 12 red; `test_renderer_shell` its 2 errors; `test_language_scans`, `test_d03_a`, `test_shared_chrome`, `check.py`, `lint.py` and `renew.py` green; the shell compiles. No Rust came with it.
- Read five times by fresh readers, each time the repairs after the first; the third found a press that acted on the macro chosen before, which is repaired. The last change (`79b7f1e0`, `bfa57cbf`) was read by the joining task: nothing blocks. The joining task rebuilt the last commit from its patch; it has another number than at its builder's, and the same change.
- The window still needs: `IMacroDeskHost` in `ShellAdapters.Macros.cs`; the four views (shelf, sockets, the macro in hand, source); a step back on the shelf and the sockets; a block dragged onto a socket.
- Open: when a choice made elsewhere while a macro is being saved loses its result, the saved macro still becomes the chosen one. P6.md says that `macro.word` gives the text; the code gives the count alone, so the source's text is read from `macro.placed`.

### `w3-marks`: joined (branch `duet/w3-marks`, 64a1308b)

- Done: W3.1 to W3.6, in the program: the marks of the pieces left when only the colours are restored, the place where a piece belongs, the line of the view, the row `view.left_pieces`.
- Ran on its branch, by its builder: `K2Left` 22 of 22, each check seen red once; the window tests with the 12 of the base red; `test_renderer_shell` with its known errors; the shell compiles; one picture of the marks by Godot without the program's window, in which dark, light and high contrast can be told apart; placing the marks anew for 2,000 pieces took 0.6 to 1.4 ms in the model alone.
- Ran at the join (`39498425`, with `claude/k2-round` at `d1477add`): 2601 window tests, the same 12 red; `test_renderer_shell` its 2 errors; `test_language_scans`, `test_d03_a`, `test_shared_chrome`, `check.py`, `lint.py` and `renew.py` green; the shell compiles. No Rust came with it.
- Read by a fresh reader: one finding that had to be repaired (marks stood on other pieces while a turn was shown at the ring or under the hand) and smaller ones; repaired, and the repairs looked at again: nothing blocks.
- The window still needs: a look at the marks in the real program, and the time of a picture with them.

### `p7-notebook`: joined (branch `duet/p7-notebook`, 7ee61aaa)

- Done: P7.13, P7.14, P7.15, P7.26, P7.28, P7.29; of P7.30 the model and the setting. Not done: P7.30's visible half (the Pause switch and the finder's row).
- Ran on its branch: the window tests, 2512 of 2524, the 12 of the base red; the reader's 10 Rust tests; the C# binding against the real library; the shell compiles against Godot.NET.Sdk 4.7.2.
- Read by a fresh reader: 6 findings, all repaired with a test each, and the repairs read again.
- The window still needs: the editor library's version number (still 5, with six new exports); an owner that makes and disposes `NotebookPage`; an `ICellHost`; `Turned` on each change of the solve, `Tick` per frame, `ChecksGone` when an import changes, `Checked` with the Imports number of the same page. `m6h_program_result` does not name the step and state that a run read, and `m6h_set_program` does not say whether an entry only reads: both are needed.
- Open: after a restart only text, step and state decide whether a result is fresh, because the file keeps no revision, so a lock made since is not seen. One step back after 3,001 keystrokes in one stay in a cell of 200 kB took 5.5 s in the debug library.

### `p3-tree`: joined (branch `duet/p3-tree`, 73694311)

- Done: P3.1, P3.2, P3.3; the model halves of P3.10, P3.11, P3.12; P3.26 as `SolveTree.Open` and `Knows`.
- Ran on its branch: the window tests, 2529 of 2541, the 12 of the base red; 45 tests of the host's readings; of `c600-command` branches, goals and stretches; the shell compiles. Each test seen red once but `P3TheHostTellsWhatTheEngineTells`, which tests only the port.
- Read by a fresh reader: 1 blocker and 9 smaller, repaired, and the repairs read again. The last small repair (a refused distance is asked once) and two guard tests brought up to date were read later by the thread that joined: nothing blocks.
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
- After `claude/k2-round` at `84dad278` was merged in (`95d82c78`, no conflict): 2549 window tests in 144 s, the same 12 failed; `tests/test_style_sounds.py` 15 of 15; `test_language_scans`, `test_wiki_lint`, `check.py`, `tools/wiki/lint.py` and `renew.py` green; `test_renderer_shell` 194 run, the 2 errors named below. It brought no change in Rust.
- `tests/test_renderer_shell.py`: 2 errors after each join, `D02Launch.test_a_d02_launch_shows_without_activation_and_records_no_private_path` and `K2P2Lifecycle.test_a_solver_s_start_brings_no_session`; the builders of `p7-notebook` saw both without the piece too.
- `tests/test_language_scans.py`, after all five: 12 of 12.
- `python tools/ci/renew.py`: up to date. `--answers`, which needs cargo (`cargo fetch --locked` in `rust/` and `renderer/bridge/` first), found one file out of date: `host_strip_answers.json` names the digest of the kernel's sources, which `p6-last-buffer` changed, so `strip_answers` was red in the joined tree. Written anew; only that digest differs, and the test and the 23 of `K2Strip` pass. No saved solve is held against the digest. `--answers` belongs to each join that changes Rust.
- The shell, staged as `build_shell.py` does it, compiles on Linux against Godot.NET.Sdk 4.7.2 (`84dad278` merged in).
- `c600-shell-editor` whole, with `p7-notebook` and `p3-tree` joined: 1 red, `mixed_answers`, whose kept answer holds how far a computation had come when it was asked (`done` 0 against 379). Run alone it passed three times: it depends on how busy the machine is.
- The Rust tests of the five changed crates in the joined tree at `4ac96c31`, all 234 programs (branch `duet/handover-tests`, `d33011fe`): `c600-kernel` 102 passed; `c600-session` 624 passed, 2 red; `c600-command` 1201 passed; `c600-shell-host` 1130 passed, 12 red; `c600-shell-editor` 261 passed, 1 red. Of the 15 red, 14 are red on the base too, with the causes told under "The failures"; the fifteenth is `strip_answers`, repaired above. The tests marked `#[ignore]` did not run.
- `claude/k2-round` at `1a70d7df` was merged in after that (pages of preparation and two Python lists): `test_d03_a` 119 and `test_shared_chrome` 18 green, `renew.py`, `check.py` and `lint.py` green. No C# and no Rust came with it, so the window tests were not run again.
- The 23 crates of `rust/` that use the kernel, the session or the command layer and did not change themselves, in the joined tree at `b6b01e97`: 287 test programs, 2,184 passed, none red.
- `claude/k2-round` at `2589e6cd` was merged in after that (`88ef9859`, no conflict; the preview in the program, GRAPHITE 1c, the five pieces): 2578 window tests, the same 12 red; the shell compiles; `test_renderer_shell` the 2 known errors; `test_language_scans` green; the host's library 142 passed, 2 red as on the base, `preview_commit` and `view` green; `renew.py` took out `RepairsAdapter._owner`, `--answers` up to date. The core's C++ and its shaders came with it and were not built or run here.
- `p2-held` and `p11-kept`, over `claude/k2-round` at `44f634e1` (no conflict but in a generated file): 2688 window tests before the two pieces and 2703 with them, each time the same 12 red; the shell compiles; `test_renderer_shell` its 2 errors; `test_language_scans`, `test_d03_a`, `test_shared_chrome`, `check.py`, `lint.py` and `renew.py` green. Rust: `c600-overlay` whole, 182 passed; of `c600-command` the programs `lock_rows`, `locks` and `kn5`, 51 passed; of the host `held`, 3 passed. After the join was pushed, both suites ran to their end: `c600-command` 1,220 passed and 1 red, the timing test named under "Faults by module"; the host but for `lifecycle` 971 passed and 10 red, the same as on the base; `lifecycle`, one test at a time, 154 of 169 ended, 1 red as on the base, and was stopped then. `renew.py --check --answers`: up to date.
- `w12-host`, over `claude/k2-round` at `ecf23db2`: 2716 window tests, the same 12 red; the shell compiles; `test_renderer_shell` its 2 errors and the one on `_owner`; `test_d03_a` to `test_d03_e`, `test_shared_chrome`, `test_language_scans`, `test_stage3_player`, `check.py` and `lint.py` green; eight programs of the command layer and the session, 254 passed; of the host the library, `long_solves`, `services`, `solves`, `seams`, `roles` and `lesson_deeds`, 257 passed and 6 red, the same as on the base.
- `claude/k2-round` at `7f36762a` was merged in after that: 2729 window tests, the same 12 red; the shell compiles; the Python suites as in the line before. What it changed in `c600-k2-judge` was not run here.
- `p6-window` at `beac6229` and then `repair-boundary`: 2736 window tests, the same 12 red after the two checks were put right; the shell compiles; the Python suites as before.
- `p4-window` at `7220d582`: 2769 window tests, the same 12 red; `S7bNothingIsWrittenOrMadeInAPlay` was red once in that run, beside a build of Rust (3,240 bytes in the frames of a play), and green three times alone; the shell compiles; the Python suites as before. `c600-shell-editor`, whose `notebook.rs` changed: 264 passed.
- `repair-saves`, the rest of `p6-window`, `w4-copy` and `p3-window`, tried together once (`0e0088ba`): 2802 window tests, the same 12 red; the shell compiles; `test_renderer_shell` its 2 errors and the one on `_owner`; `test_d03_a` to `test_d03_e`, `test_shared_chrome`, `test_language_scans`, `check.py`, `lint.py` and `renew.py` green; `repair-saves` alone before that, 2769 window tests, the same 12 red. Of the host the library, `piece` and `solves`: 167 passed, 6 red, 5 of them as on the base and `a_full_queue_loses_the_record_and_keeps_nobody_waiting`, named under "Faults by module". The other tests of the host, and those of the command layer for the reading `history.moved` and the record, were not run in the joined tree.
- The last part of `p6-window` at `d6807ddd`: 2803 window tests, the same 12 red; the shell compiles; the Python suites as before.
- `p7-window` at `26078120`, with `claude/k2-round` at `adc6c0f7`, the last run over everything that is joined: 2829 window tests, the same 12 red; the shell compiles; `test_renderer_shell` its 2 errors and the one on `_owner`; `test_d03_a` to `test_d03_e`, `test_shared_chrome`, `test_language_scans`, `check.py`, `lint.py` and `renew.py` green. `c600-check` whole 197 passed; `c600-shell-editor` the library, `flow`, `imports` and `reads_and_prepares` 36 passed; the library of the host 147 passed and the 2 known red. The other Rust tests were not run again after this join.

## The reading of the day's change

**Result: no finding.** Nothing was found of the five kinds (lost work, wrong result, crash, a solving macro chosen or
proposed by the program, a test made weaker). That is a statement about what was read and run below, not about the rest.

Scope: `claude/k2-round` at `ce742cffd` against its merge base with main, `77643bb6b`: 573 commits, 1,126 files,
+253,319 / -11,775 lines. Only read: no code was changed and nothing was pushed.

### Tried (Linux, headless; no window, no Direct3D)

- **Mixed random rows, then a strict reopening.** About 40 kinds of rows (commits, undo and redo of the three histories,
  partial undo, lock layers, orbit locks, policy, macros, blocks, plan, branches, checkpoints, draft, Jumble, recordings,
  goals): 40 seeds of 160 acts, 40 of 250, and 19 more with recordings and goals. The reopened solve was always the same.
- **The same with backup, restore and log:** 6 seeds of 120 acts; 74 backups were restored and 48 logs compiled, all to the
  same state.
- **Solves and backups written by main's build, opened by this branch:** 11 seeds of 90 to 100 acts; the same state,
  records, locks and undo steps (17 to 45 steps back each), and the old backups restored to the same.
- **Window model tests** (`LookLab.Tests`, all 2,504 entries): 2,492 passed, 12 failed.
- **Rust workspace**, 242 test programs: all ran through. 3,185 tests passed, 2 failed, 36 are ignored. Two
  programs (`jumble_scramble`, `replay_film`) were over 25 minutes in the debug build and ran in an optimized one; `unit` of
  the judge was cut at 25 minutes, and its last 25 tests ran after that.
- **Host** (`c600-shell-host`), 58 test programs: all ran through. 1,125 tests passed, 12 failed, 39 are ignored. `lifecycle` was cut
  at 25 minutes, and its last 67 tests ran after that.

### The failures: each has a cause in this machine (Linux, root), none was traced to the change

- Window tests (12), by their messages: Windows paths, Windows file sharing, and the order of `Directory.GetFiles` (the last
  one). Not run on Windows:
  - `K2EditorTheMissingFileIsNamed`
  - `K2P2ACloseTellsOfTheSolveThatWasOpen`
  - `K2P2ACloseThatWasNotWholeIsTold`
  - `K2P2ARecoveryCopyBelongsToItsSolve`
  - `K2P2ARowSaysTheHostsReason`
  - `K2P2OneFunctionFollowsTheHost`
  - `K2P2TheNoticeOfACutStepIsSaidOnce`
  - `K2ResumeOpensBesideTheFrame`
  - `K2ResumeThatFailsChangesNothing`
  - `K2UnitPreviewWriteNeverOpensOrFlushesToPlatter`
  - `Places: never half a list, and a reader costs nothing but a moment` (`PlacesTests.cs:115`)
  - `K2FinishAChoiceMovesOnlyTheFrame`
- Root's rights (5). These tests make a file that may not be read or written, and this machine runs as root. Tried again
  without root's file rights, each passes:
  - `k2_store`: `r2_1_recover_refuses_io_or_newer_version_and_renames_damaged_selected_texts`,
    `r2_3_recover_refuses_unreadable_log_instead_of_ignoring_it`
  - `independent_audit`: `audit_a_failed_opening_changes_nothing`
  - `lifecycle`: `a_session_in_recovery_keeps_its_unsaved_documents`, `session_in_recovery_can_close_and_releases_lock`
- They ask for Windows or its paths (5), by their messages:
  - the host's unit tests: `program_initial_start_requires_checked_runtime`, `program_restart_requires_checked_runtime`
  - `pose_tree_live`: `a_script_that_draws_nothing_leaves_the_panel_to_a_tree`,
    `repair6_script_holds_panel_and_takes_over_from_tree`
  - `independent_audit`: `audit_p8_02_bridge_paths_post_grant_session_and_nested_open`
- `solves` (3): `a_solve_that_is_open_somewhere_is_marked`, since `solves.rs:175` looks for an open solve only on Windows
  (`cfg!(windows)`); `last::a_solve_that_does_not_open_is_told_and_nothing_takes_its_place` and
  `only_the_folder_of_the_solves_is_read`, which take a link away with `remove_dir`, what Linux refuses.
- `services` `the_saves_are_a_folder_of_the_session_and_no_other` (`host/tests/services.rs:1367`): on its Linux-only branch
  the save is refused with `KN7:busy.lane_full` (`documents/backup.rs:24`) where the test expects
  `KN4:resource_limit.disk_full`. The save is refused either way and nothing is lost. Whether main does the same was not
  tried.

### Only read

- Tests made weaker: the names of all tests were compared. 26 Rust, 1 window and 3 Python names are gone; those looked into
  are renames or have a replacement. New `#[ignore]`s are measurements and long runs. The judge's line 2 (`paused`,
  `finished`) goes from unprovable to passed only for long units with an exit code that the driver knows; its other changes
  are stricter.
- The human-solve boundary: a word search over all added lines and every sort, minimum and maximum in the command, session
  and host crates. None ranks or picks a macro. Scripts of other authors run only after the solver's consent, and show
  nothing of a state that they read.

### Not read

- `c600-command`: `tree.rs` but for a few functions, `layer/kept.rs` and `layer/piece.rs`; `c600-session`: a part of
  `documents.rs` and `documents/jumble.rs`, the end of `documents/summary.rs`.
- `c600-k2-judge/src` but for `es.rs` and a part of `unit.rs`; `c600-migrate`; `c600-editor/notebook.rs`;
  `c600-research/claims.rs` and its panel; `c600-log` `mpult.rs`, `notebooks.rs` and the second half of `jumble.rs`.
- Host: most of `lessons/*`, `readings/*` (but the first part of `piece.rs`), `pictures.rs`, `solve_pictures*`,
  `research.rs`, the later parts of `films.rs`, `own_stage.rs` and `lifecycle.rs`.
- Nearly all new C# models and controls of the window (among them LockLayers, FloorPlan, PiecePage, ClaimPage, PreviewPair,
  Stencil, Player, `Style/*`); their tests ran.
- `tools/ci/renew.py`, `renderer/shell/walk.py`, `tools/design/*`, `tools/stage3/*` and the design data.

### Did not run

Anything on Windows or Direct3D, the program's real window, the Python tests, the ignored long tests and measurements.
