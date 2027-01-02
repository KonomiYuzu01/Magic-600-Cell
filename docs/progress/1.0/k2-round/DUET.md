# The queue for a builder in the cloud

For Claude working on a Linux machine of its own, without this project's Windows PC, its graphics card or its window. The integrator (Claude Opus, on the PC) keeps this page, takes what is finished into `claude/k2-round`, tries it in the real window and merges it into `main`. Fetch this page again before each piece: it may have changed.

## Set up once

- Clone the repository, branch `claude/k2-round`. Rust 1.100.1, .NET SDK 8 or newer (the projects are `net8.0`), Python 3.12 or newer with NumPy. What cannot be installed: say so in the status and take the pieces that do not need it.
- Window tests without a window, about three minutes: `dotnet build tools/looklab/tests/LookLab.Tests.csproj`, then the built `LookLab.Tests.dll` with the checkout's path and, for a part of them, beginnings of names (`AdrP3,K2Names`). Run all once before you change anything and write down what is red on Linux: that is your base.
- Rust: `cargo test --locked -p <crate>` in `rust/`, or `--manifest-path renderer/bridge/Cargo.toml -p c600-shell-host --test <file>` for the host. Tests behind `OS == windows` do not run here: name them.
- `renew.py` says on your machine that `RepairsAdapter._owner` in `renderer/shell/solve-state.json` is gone. It is there (`ShellAdapters.Repairs.cs`), and on Windows the test is red without it: leave it in. Beside the window tests run `tests/test_renderer_shell.py`, `tests/test_shared_chrome.py` and `tests/test_d03_a.py` to `test_d03_e.py` after each join: they read the sources of the window.
- Drafts for six pieces: branch `claude/k2-drafts`, for example `git show origin/claude/k2-drafts:P3.patch > P3.patch`. They were written against older states and never joined, and may be wrong: take them in by `git apply --3way` or by hand, read them, and test them as your own code. A package that says `private:` beside one of these six means this file. Never merge that branch.

## How to work

1. Read `AGENTS.md`, [README.md](README.md) ("Rules for every piece") and the piece's package: "Stands already", your numbers, "Must never happen", "Meets others". Paths such as `M/`, `U/`, `S/` are explained at the head of each package. A package that names a private note: go on without it and say what is missing.
2. One piece, one branch `duet/<piece>` from the newest `claude/k2-round`, one fresh task of yours. Up to four pieces at a time, never two that write the same file.
3. Tests for what must never happen first, 5 to 15 for a piece, each seen red once. Then the code. Commit when a part is whole, with what ran and what did not.
4. Then a fresh task that wrote none of it reads the piece: lost work, a wrong result, a crash, a crossed human-solve boundary, a test made weaker. The author repairs; the reader looks at the repairs once more.
5. What was read goes into `duet/joined` (a branch from `claude/k2-round`, which you merge in again at the start of each day). There all window tests and the tests of the changed crates run, and `python tools/ci/renew.py`. Lists that two pieces extend (`renderer/shell/solve-state.json`, `tools/looklab/tests/Program.cs`, `data/design/keymap.json`, `tests/kn5.rs`) keep both sides.
6. `duet/joined` has one file of yours, `docs/progress/1.0/k2-round/DUET-STATUS.md`: for each piece its branch, commit, numbers done and not done, what ran, what did not, who read it, what the window still needs. Keep it true after each step, so that a new conversation can go on from it.
7. Then the next piece, without asking. A piece that is stuck after three real tries: write down why, leave it, take the next.

## Never

- The program chooses, ranks, filters or proposes a solving macro or a value for one, or acts without the solver's press.
- A change of `assets/`, cuts, IDs, seeds, frames, the format of a save, or what counts as solved.
- A look decided by you: no colour, size, corner or time of your own. Controls take them from `PartStyles`; what has no number in a package stays as `plain` has it.
- A push to `main`, `claude/k2-round` or any branch that does not begin with `duet/`; a pull request, a comment, an issue; a force push.
- "Works in the window" or "fast": you cannot see it. Say what was tested.
- Writing in what the PC builds at the same time: `S7`, `GRAPHITE*`, `PAPER*`, and the signs in `tools/design/signs/`; `Ui/Style/`, `Model/Style/` (but for the sound, below), `ShellChrome.cs` beyond the one line that a piece needs.

## Since 2 January 2027, 04:05 Pacific: finish what is in hand, begin nothing new

The owner's word. It wins over the queues and over "Build" in the next section.

1. **Begin no new piece on your own. What the owner gives you in your chat is the exception and goes first:** build it, finish it, join it, then stop. A piece counts as begun when its branch has a commit of its own. What is not begun stays in the queue for later.
2. Finish what is begun, in this order: `repair-saves` first, with the row on a text that gets the path of another file of the same name; then the windows that are begun, each to the numbers that already work. A number that cannot be finished is left out cleanly: nothing half switched on, and its line under "Half".
3. Push after each part, so that nothing is lost if the work ends early. What compiles and works is joined into `duet/joined`; what does not stays on its branch, named in the status.
4. At the end, after the pieces that the owner gave too, `duet/joined` compiles, its window tests are green but for the known differences of Linux, and the status is up to date. Then write this line at the very top of the status, under its title, and stop: `**Stopped: nothing is in work.**`

The PC waits for that line, then builds the program and tries the joined pieces in the real window.

## The owner's rule of 2 January 2027, in force until the project is finished

It wins over every order further down. In this round almost all work builds the real product. Only lost work, wrong results, crashes, a crossed solve boundary and what blocks the second solver run are looked at. **A module is repaired once: when everything that the round builds in it is built.** Then all its repairs are written first, the code is compiled, the module is tested once, and it is left alone. So, from now on:

1. **The saves close first**, with one builder: finish `w12-host` (its two open rows), then what is open of `repair-saves`, in one go; compile; test the saves once; one read; join; done. Then the same with `repair-boundary`, whose module, the check and the run of scripts, gets nothing new in this round. `repair-models` stops now: commit and push what is there. Its rows are repaired with the window of P3, P4 or P7, when that window is built.
2. **Build.** Take `w4-copy` and what follows it in the queue below, and the windows of the second queue whose models are in `duet/joined` (P3, P4, P6, P7, P11). Keep at least three pieces in work at once, each on a branch of its own that touches no file of another.
3. Nobody looks for faults in what stands. A fault that somebody meets on the way goes as one line into the status, under "Faults by module", with its file and line, and the building goes on. The one exception is a fault that keeps the program from compiling or starting, since nothing can be built on it.
4. A piece is written to its end, compiled, and then tried once: its own tests and the page or window that shows it. What does not work in the piece itself is put right before it is joined: that is building, not repair.
5. A piece is whole when its numbers work **in the program**, with the window. A model without its window is no finished number; build no further models ahead of the windows.
6. At the top of the status stand two lists of numbers, kept after each join: "in the program" and "half: model or host only". The PC tries the first list in the real window and enters it in `state.tsv`.

## The queue

In this order. "Model" means the classes without Godot and their tests; the control is then built from them.

| Piece | Numbers | From |
| --- | --- | --- |
| `p6-last-buffer` | P6.26, the engine of the last buffer; recorded answers of `work/experiments/magic600-04/endgame_library.py` as the fixture | [P6](P6.md) |
| `small-engine` | P3.27; P7.12 (test first, perhaps nothing to do); P7.43 | [P3](P3.md), [P7](P7.md) |
| `p3-tree` | P3.1 to P3.3, then the model halves of P3.10 to P3.12 and P3.26 | P3, draft `P3.patch` |
| `p7-notebook` | P7.13, P7.15, then P7.14, P7.26, P7.28 to P7.30 | P7, draft `P7.patch` |
| `p4-plan` | P4.1 to P4.3, P4.19 | [P4](P4.md) |
| `p6-desk` | P6.1, P6.2, the model halves of P6.11 to P6.13 and P6.19 to P6.21 | P6 |
| `p6-compare` | the engine halves of P6.22 to P6.25 | P6 |
| `p11-kept` | the kept models compile, their tests are seen red; P11.14; the models of P11.15 to P11.18 | [P11](P11.md), draft `P11.patch` |
| `w12-host` | the host halves of W12.7 and W12.25; W12.1 to W12.3 as far as no window is needed | [W12](W12.md) |
| `w3-marks` | W3.1 to W3.6 | [W3](W3.md), draft `k2-left.patch` |
| `w4-copy` | W4.4 to W4.7, then W4.1 to W4.3 and W4.13 | [W4](W4.md) |
| `w5-facts` | W5.1 to W5.8 | [W5](W5.md) |
| `p10-pane` | P10.1 to P10.6 and P10.14, then the model of the rings P10.21 to P10.23 | [P10](P10.md) |
| `p12-model` | P12.4, P12.6 to P12.8, P12.10 | [P12](P12.md) |
| `p13-model` | P13.2, P13.5 to P13.7 | [P13](P13.md) |
| `w6-w7` | W6.1 to W6.10 and W7.1 to W7.9, as far as no window is needed | [W6](W6.md), [W7](W7.md), draft `w2-window.patch` |
| `w8-pictures` | W8.1 to W8.6, then the model of the replay | [W8](W8.md) |
| `w9-lessons` | W9.1 to W9.3, the host halves of W9.14 and W9.22 with their tests | [W9](W9.md) |
| `ll` | LL.1 to LL.14, in the three pieces of the package; last, since it deletes much | [LL](LL.md) |

## Repairs that come before the next piece

Since 1 January 2027, 22:30 Pacific. Two checks by other models found these in the joined line, each with a test that fails. They are of the kinds that are repaired at once: text lost, a wrong result, an end of the program, the human-solve boundary. Finish the piece in hand, then do them in two branches, `duet/repair-boundary` and `duet/repair-saves`. For each one write the failing test first, see it fail, repair at the one place that all callers go through, and look whether the same mistake stands elsewhere. The files of the format stay as they are unless the line says so; where a repair needs another field in a file, an older file must still read.

| Branch | Where | What happens | What must hold |
| --- | --- | --- | --- |
| `repair-boundary` | `c600-check/src/policy.rs`, `admit_on` (`unattributed`, `reads_state_alone`) | a read through a callable whose row nobody could name (`Row::Unknown`, `StateRead::Callable`) is admitted for every kind of author | what cannot be attributed is refused, as every other read that is not granted. Look at `Row::Declassified` and `Row::Outcome` in the same place |
| `repair-boundary` | `c600-run/src/value.rs`, `holds_end_test`, `holds_unequal` | a deeply nested value ends the process (stack overflow) | no walk over a value uses the native stack; look for other recursive walks over values |
| `repair-boundary` | `c600-check/src/stage.rs`, `Counter::function` | helpers that call each other, called inside a loop, are counted for ever | the check of a stage ends in time that grows with its text |
| `repair-boundary` | `c600-run/src/interp.rs`, `Machine::accounting` | `unused_steps` and `used_steps` panic or answer wrongly when the solver grants one more share at that step | the limit is read after the share |
| `repair-saves` | `c600-session/src/documents/generation.rs`, `look` | an exit wrote newer drafts into `saves/session.c600log` and was cut before `saves/recovery.json`; where the last selection is an archive, the next opening says nothing and the next exit writes over them | a log that no selection names is set aside and told, whatever kind the last selection is |
| `repair-saves` | `c600-session/src/documents/keeper.rs`, `Keeping::same`, with `links.rs` | a clean script is saved under the same name in another folder, the program is killed, and the document opens again tied to the old file, which the next save writes over | a changed path of an open document is written to `saves/places.json`, also where the texts are the same |
| `repair-saves` | `c600-session/src/command_store.rs`, `Inner::settle` | after a write whose fate was unknown the running timer is dropped, and a later kill loses the time of the solve | the timer's thread and its unsynced line go over to what was read again, unless the journal now ends with a stop |
| `repair-saves` | `c600-session/src/documents.rs` (near 2261), `documents/travel.rs` (near 146) | several large open notebooks (over 64 MB together) stop the log's export and leave the saved-as file old at the exit | an exit always leaves what is open; a limit refuses the export with its own words and loses nothing |
| `repair-saves` | `c600-session/src/command_store/whole.rs`, `Reading::whole`, `may_have_changed` | the rescue tells too few lost steps, or no change of the locks, where the damage lies in certain places | what it cannot know it calls "at least" and "perhaps". It belongs to W12.1 to W12.3 |

Say in the status page of each what you repaired and which test was red before. The PC reads both before they are joined.

### What one more reading of these branches found

Since 1 January 2027, 23:58 Pacific. Codex Astra read `repair-boundary` (8cbc09cc), `repair-saves` (35a5d45a) and `w12-host` (1699b569) together. It ran no test, so each row is a lead until your failing test confirms it. **None of the three branches is joined before its rows are done.** Go on in the same branches; these come before every window.

| Branch | Where | What happens | What must hold |
| --- | --- | --- | --- |
| `repair-saves` | `documents/generation.rs` near 940, `documents/keeper.rs` near 175 | `places.json` cannot be written, the texts can; after a kill the old path stands beside the new text, the document counts as clean there, and a save writes into the wrong file | a document whose path is not known to belong to its text opens without a file |
| `repair-saves` | `documents/keeper.rs` near 146 to 155 | between the look at the paths and the writing of them a "Save as" changes a path; the keeper remembers what it looked at and not what it wrote | it remembers exactly the picture that it wrote |
| `repair-saves` | `documents/links.rs`, `remember` (near 132), and `keep` (near 121) | seen on GitHub on 2 January 2027 (`keeper.rs`, `case_4_every_act_that_ends_an_unsaved_text_is_written_at_once`, "save an untitled text": `newer* (unknown)`): `remember` runs after a "Save as" on the thread of the command, reads `places.json` and writes it back with the documents that it read, while the keeper, woken by the same "Save as", writes the new path between the two. The older path, or none, then stands until the next writing | there is one way to change `places.json`, and reading, changing and writing are one step that nobody else comes between; a test holds `remember` between its reading and its writing |
| `w12-host` | `SessionLifecycle.cs` near 526 and 729, `Takes`, `Carried`, `Closes` | a text typed while the rescue reads is given up after the second question, before the copy is published; a stop or a full disk then leaves the old solve open without the text | no text is closed before the other solve stands; the yes waits with it |
| `w12-host` | `SessionLifecycle.cs` near 534 and 749, with the host's opening | the same on the plain way: the texts are closed, then the first line of the new opening cannot be written, and the old solve stays without them | as above. These two are one kind: one handing-over for both, and no second patch |
| `w12-host` | `layer/block_reference.rs` near 148 and 217, `last_word` | a macro is saved anew with other turns; the page of the block goes on naming its old version, which nothing finds any more | a reference that leads nowhere is not given, or is called gone |
| `w12-host` | `layer/solving.rs` near 743, the export of a log | a block carried by a word that stays at home takes the name and the digest of that word into the log | what stays at home is not named in what goes out |
| `w12-host` | `SessionLifecycle.cs` near 567 and 677 | the question of the rescue says the number of whole steps of the last look, which may be too many by now | the number is read again before it is said, or it is not said as sure |
| `repair-boundary` | `policy.rs` near 613 and 664 to 705 | a helper whose parameter has a fixed reading effect hides what its own closure reads: a declassified read or an outcome in it is not seen and not refused | what a closure reads is known wherever it is called |
| `repair-boundary` | `stage.rs` near 49 and 398 | forty short `let` lines, each a record of the line before twice, need more memory than there is before the counter can refuse | types are shared, or their size is bounded before they are copied |
| `repair-boundary` | `policy.rs` near 613 and 806 | an unused parameter that is a callable makes a harmless call of a closure of its own refused | small: take it along if the repair of the row before it makes it easy, else write it down |

In `duet/joined` the file `layer/reference.rs` of the blocks is called `layer/block_reference.rs` in the PC's trial join, since the macros have a file of the first name. Take that name over, and put it at its place by the alphabet in the list of `rust/c600-command/src/lib.rs`.

## Repairs of the joined models, before their windows are built

Since 1 January 2027, 23:55 Pacific. Another model read the models of the notebook, the tree of the history and the solver's plan against hostile orders of events. No window uses them yet, so nothing is broken in the program, but P3, P4 and P7 would bring all of it to the solver. Branch `duet/repair-models`, after `repair-saves` and before the first window of P3, P4 or P7. As above: for each one the failing test first, then the smallest repair; what you cannot make happen, say so and leave it.

| Where | What happens | What must hold |
| --- | --- | --- |
| `renderer/bridge/editor/src/notebook.rs`, `take` and the joined step | typing of one stay is kept as one inverse for each key, and one undo answers with the whole cell for each of them: hundreds of megabytes after 3,000 keys in a cell of 200 KiB | the inverses of one stay grow together, and an undo names each cell that it touched once |
| `tools/looklab/app/Chrome/Model/OrbitPlan.cs`, `Goes`, `Sends`, `Reads` | a note is on its way; the solver types the old words again or cancels; the words on their way are saved all the same, and nothing is unsaved | what is sent is what stands in the field at the moment of sending, and a draft that is on its way is not taken out |
| `tools/looklab/app/Chrome/Model/OrbitPlan.cs`, `Type`, `PlanEdit` | half a letter from a broken paste (an unpaired UTF-16 half) is stored otherwise than typed, and the note stays unsaved for ever | it becomes the same sign as in `NotebookPage.Whole` when it is typed |
| `tools/looklab/app/Chrome/Model/OrbitPlan.cs`, `PlanText`, `Of`, `Sends`, `Set` | a backup that was brought back, or a rescued copy, has the same session and plan as its original, so a note or an order of the one goes into the other | a text and an edit belong to one opened solve |
| `tools/looklab/app/Chrome/Model/CellRuns.cs`, `ChecksGone` | after a change of an imported module the results made with the old one look fresh, and a run on its way lands as fresh | they are old, and the run on its way is stopped |
| `tools/looklab/app/Chrome/Model/CellRuns.cs`, `Flies`, `Of`, `Ended`, `Turned`, `Close` | Run after a turn is dropped while the run of the step before still goes; a result that comes after Stop lands; a run that was put aside says "stopped" as a fault | a run belongs to its step; after Stop nothing lands |
| `tools/looklab/app/Chrome/Model/NotebookPage.cs`, `Type`; `CellRuns.cs` | an edit that was refused as too long does not stop the run of its cell, whose result then lands; a closed page still takes text | a refused edit ends the run as every other edit; a closed page refuses |
| `tools/looklab/app/Chrome/Model/SolveTree.cs`, `CountsOf` | a goal with a fork inside is counted without its steps before the fork | the count is that of its rows |
| `tools/looklab/app/Chrome/Model/SolveTree.cs`, `StandOf`, `OpenLine` | right after a line was opened, before the history is read, "here" is the act of opening, and another line from there is refused | "here" is a step of the solver, or not known yet |
| `tools/looklab/app/Chrome/Model/SolveTree.cs`, `Step`, `Take`, `Settled` | 20,000 steps are walked again for each page and seven times for each commit, also when nobody sees the list; a press is refused when more than 12 pages are missing | a page costs its own rows, an unseen list costs nothing at a commit, and a valid press is not refused for its length |
| `tools/looklab/app/Chrome/Model/SolveTree.cs`, the order of the forks | lines three deep stand under the wrong line, and the row of the line in hand is not marked when it is folded | each line stands under its own |
| `tools/looklab/app/Chrome/Model/OrbitPlan.cs`, `PlanForm.Follows` | "nothing follows" is believed although an orbit in the order is known to be unfinished | it is refused as a wrong answer |

## The second queue: the controls of the windows

Since 1 January 2027, 19:30 Pacific. The first five pieces came much faster than planned, so the windows themselves come to you too; the PC keeps everything of the looks. Begin with it as soon as a window's model half is in `duet/joined`: nobody waits for the end of the first queue. Cut as the package says ("Cut into pieces"), without the numbers that the first queue has done. Before you begin a window, look into [prep/](prep/): for some windows a page stands there that says what exists already, what the integrator decided, and where the traps are (P3, P4 and P6 to P13).

| In this order | What | To know |
| --- | --- | --- |
| P2 | the rest of the preview: `p2-held` (P2.21, .22, .24, .26, .27, .29), then `p2-whole` (P2.28, .30, .34, .35). First in the order: the second solver run needs it | entry points: `ShellPreview.Pair`, `PartsOf`, `Goal`, `Moved`, `Back`, `Stand`; the adapters answer in the order history, preview, steps, draft; `Picked.InPreview` means that the pick has no place in the state; `SolveEvents.Shadow(row, state)` raises `ShadowShown` and `ShadowKept`; a preview pane draws the style words of the state and its own outline, so the dimming of P2.24 goes through the ordinary style. Nothing here may change which turn or macro a commit makes, nor refuse a commit for a filter |
| SOUND | `sound-player`: the sounds of the six styles in the program (the numbers after SOUND.5). `SoundSet` and the files are there and chosen; build the player and the table that says which event has which cue. On for turns, jobs and finished things, off for the rest; each can be heard and switched in the settings; the more turns in a row, the softer; no sound twice in a row. Hear nothing yourself: test the calls, the levels and the order | `Model/Style/SoundSet.cs`, `data/design/styles/<style>/sounds.json`; `route.switched` is not an event of this package |
| P6 | the desk, the tiles, compose and compare, the shelf of the last buffer (P6.27) | `Instead.cs` lines 80 to 82 end with it |
| P4 | the page of the orbits, the day, the adapter of `IPlanHost` | no field to write in while `Stored` is null |
| P3 | the time line, the list, goals, recordings | `ShellPreview.Goal` is there |
| P7 | the notebook, the box, the small editor, the sheet of consents | the version number of the editor's library goes up once, with the first of them |
| P8 | the gauges and the lanes of Jumble, from piece a | its models are joined; `P8` is yours from now on. `P8.patch` on `claude/k2-drafts` holds the frame half (the table and five controls) and applies to `claude/k2-round` of this evening |
| P9, P10, P13, P12 | claims, the third pane with the rings and the cap map, the fourth direction, the second window | P12 last of the four: what leaves must stand first |
| P11 | settings, day page, keys, export | its sounds: `Model/Style/SoundSet.cs` and `styles/*/sounds.json` are joined |
| W3, W4, W5, W12, then W6, W7, W8, W9 | the windows of their host halves | W4 and W12 before the others: run 2 needs them |

For every control:

- It stands in the program, not beside it: the adapter is registered where `ShellParts.Bring` makes the others, the part has its seat, its keys and its words are in the design files, and a search for its class from the start of the program finds the line that makes it. A control that nothing makes is not done.
- In `plain` and at 1280 x 720 as well as 1920 x 1080: nothing cut off, nothing over another part, every button with a name. A style changes its ground later by the name of the part; take grounds, signs and inks from the calls that the newest parts use (`PartGround`, `ChromeIcons.Apply`, `PartStyles`).
- Nothing is made anew when nothing changed, and nothing asks the host in every picture: a change of a room must stay under 33 ms in the real window.
- Look at it: Godot 4.7.2 (.NET) under a virtual screen with a software driver, the lab's page or the program with the stand-in host of the tests, one picture of each state. Keep the pictures out of the branches; write in the status what you saw and repaired.
- What an older part does already goes away in the same piece, with its entry in `renderer/shell/start-surfaces.json`.

Answers to the status of 19:15: the engine stays as it is: where it begins a new solve at an import, the line begins anew too and shows the import as its first step; the sentence of P3.23 about what stays in the file is unchanged. The tests that stood twice in `Program.cs` are out, and it refuses them now. The five joined pieces are read on the PC and then taken into `claude/k2-round`.
