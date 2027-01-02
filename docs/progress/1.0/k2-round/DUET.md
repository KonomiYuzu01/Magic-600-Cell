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
