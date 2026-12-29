# The four small tests before run 1

They come before more is built for the long units ([k2-expert-units.md](k2-expert-units.md), section 4). None needs a model or money, and none is a
scored run. **None has been run yet.** Where a time is known, its source stands beside it; every other time is a limit at which the test stops and
is reported as it is. Each runs on made data in a new folder, never on a person's session. What a test makes from the reference restoration is a
solution and reaches no solver.

| | What it shows | Can start | Machine |
| --- | --- | --- | --- |
| A | How many factors one preview holds | the part without a window now; the picture when scripts prepare previews in the window | owner's machine, release build |
| B | That a whole solve is closed, resumed, backed up, exported and replayed without a loss | now, as far as the parts are served (see B) | any, release build |
| C | That a script draws points and lines, and that a mark leads to its piece | the host's half now; the window's half with the panel of V1 | owner's machine |
| D | That the driver plays the real window | when the program writes `ready.json` and `previews` | owner's machine, with nobody at it |

## A. Factors in one preview

- **What it does.** One script prepares one preview from 100, 150 and 500 factors, on the orbit with the shortest factors and on the one with the
  longest, in the lengths of the reference (`restore-summary.json` of the round 11 schedule, first state):

  | Orbit | Turns a factor | 100 factors | 150 factors | 500 factors |
  | --- | --- | --- | --- | --- |
  | O20 | 61 | 6,066 | 9,098 | 30,328 |
  | O28 | 1,595 | 159,499 | 239,248 | 797,494 |

  For each it writes down the steps, kernel cost, memory and output of the run, the time from the start of the script to the preview, from the
  commit to the new state, and the most memory that the process used.
- **What it needs.** A script that builds conjugated three-cycles from words that are given to it, and the ceilings as they are: 2^21 steps, 2^40
  kernel cost, 2^27 memory, 2^24 output; 100,000 turns in one word, 3,000,000 in one recipe. On O28 even 100 factors are a recipe.
- **How long.** Not measured. A preview that is not there after 10 minutes counts as not reached; six of them take at most an hour.
- **What passes.** With 150 factors, on both orbits: the preview is there within the ceilings; its effect on all 259,800 stickers is that of the
  factors applied one after another; and one commit leads to exactly that state. 500 is measured and reported and need not pass.
- **What follows.** At 100 factors a preview the reference needs 913 commits, at 101 it needs 885, and the owner's limit is 900, before any
  correction or direct turn. If 150 fails, the largest number that passes goes to the owner with the commits that it means. Nobody else changes
  a threshold or a ceiling.
- **Measured (2026-12-28, measured in a release build, without a window, while other builds ran).** Run via
  `renderer/bridge/host/tests/k2_factors.rs` (`test_a_factors_in_one_preview`) over `ShellHost` with the real `c600-shell-runtime` child and
  fake core, using certified round-11 seeds (`realign.json.gz`) conjugated by paths from `assets/execution_trees.json.gz` padded to the table's
  lengths (reference words from `restore_schedule11.py` could not be generated here because `numpy` is not installed). Before repairing
  `rust/c600-command/src/layer/run_preview.rs` (which packed script words with `kernel.word` instead of `word_steps`, capping script
  previews at 100,000 turns), all three O28 cases failed with `KN2:input.recipe_shape`. After that 5-line repair (keeping the 100,000-turn
  word-step and 3,000,000-turn recipe ceilings unchanged), all six cases passed and matched the factor-by-factor reference on all 259,800
  stickers both before and after commit:

  | Orbit | Factors | Turns | Steps | Kernel cost | Memory | Output | Script to preview | Commit to state | Peak RAM (process) | Result |
  | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
  | O20 | 100 | 6,066 | 7,924 | 97,902 | 64,943 | 22,813 | 158.1 ms | 49.1 ms | 284.0 MiB | pass (259,800 ok) |
  | O20 | 150 | 9,098 | 11,774 | 158,785 | 97,195 | 33,947 | 121.5 ms | 33.1 ms | 287.0 MiB | pass (259,800 ok) |
  | O20 | 500 | 30,328 | 38,346 | 686,062 | 323,025 | 112,054 | 219.9 ms | 45.6 ms | 287.0 MiB | pass (259,800 ok) |
  | O28 | 100 | 159,500 | 7,924 | 2,381,004 | 1,605,717 | 470,190 | 920.3 ms | 66.7 ms | 287.8 MiB | pass (259,800 ok) |
  | O28 | 150 | 239,248 | 11,774 | 3,761,417 | 2,406,845 | 706,448 | 1,280.3 ms | 79.5 ms | 298.5 MiB | pass (259,800 ok) |
  | O28 | 500 | 797,494 | 38,346 | 13,715,612 | 8,014,851 | 2,356,533 | 4,114.3 ms | 171.5 ms | 375.9 MiB | pass (259,800 ok) |

## B. A whole solve, kept

- **What it does.** It applies the reference restoration of the first state to a new session, 150 factors to a commit: 15,761,436 turns, 88,352
  factors, 618 commits. Then it closes the session, resumes it, makes a backup and unpacks it elsewhere, exports the 1.0 archive, and has
  `c600-k2-judge` replay the closed copy.
- **What it needs.** The words, made again with the commands in section 6.4 and at the end of
  `research/jumbling/restoration/09-general-method/METHOD.md`, because only their summary is stored. The start state as a session. An
  export of a live session as a 1.0 archive: whether a row serves it has to be looked up first; the backup (P9, first part) and the replay
  are on main. The expected values for the replay come from the writer of the session, never from the copy.
- **How long.** Making the words takes about two minutes and the research checker's replay about 40 seconds, both for two states (METHOD.md).
  The session, the backup, the export and the judge's replay are not measured; each stops after an hour.
- **What passes.** After the resume the state digest, the number of entries and the history are those before the closing. The unpacked backup
  resumes to the same. The archive's replay and the judge (exit 0) end at the solved state on all 259,800 stickers. The old log form, which ends
  at 2,000,000 turns and 10,000 entries, refuses in plain words and leaves the session unchanged.
- **Written down besides.** The size of the session, and the time of a resume: a long unit pauses and goes on often.
- **Measured (2026-12-28, measured in a release build, without a window, while other builds ran).** Run via
  `renderer/bridge/host/tests/k2_factors.rs` (`test_b_whole_solve_kept`) on a made schedule of the exact round-11 first-state size
  (88,352 factors, 15,761,436 turns, 618 commits of at most 150 factors per orbit from `realign.json.gz` and `assets/execution_trees.json.gz`,
  inverted to start state `cdbf44a1c65665bb...` and ending solved `88cc6e6609641450...` on all 259,800 stickers; `restore_schedule11.py`
  could not run because `numpy` is not installed). Row lookup: `file.log.export` (`format: "c600log"`) exports the 1.0 log and `file.log.check`
  replays it; `file.proof.export` is not built (`KN5:input.row_not_built`); `file.session.backup` (P9, first part) runs via
  `c600_session::persist::backup::Backup` (not yet wired into `ShellHost`'s `services.rs`). Repairing
  `rust/c600-session/src/documents.rs:1780` to check 0.4 limits before calling `compile()` cut the refused `c600` export from 86.31 s to
  5.63 s.

  | Step | Time | Size on disk | Peak RAM (process) | Result |
  | --- | ---: | ---: | ---: | --- |
  | 618 commits (88,352 factors, 15,761,436 turns) | 86.73 s | 50.27 MiB (52,717,108 B) | 768.6 MiB | pass (solved on 259,800 stickers) |
  | Close and resume live session | 0.08 s / 83.33 s | 50.28 MiB (52,717,202 B) | 1,126.1 MiB | pass (digest, 618 entries, history match) |
  | Backup (P9), unpack, and resume unpacked copy | 5.18 s / 3.39 s / 74.82 s | 50.29 MiB (52,732,293 B) | 1,678.8 MiB | pass (digest, 618 entries, history match) |
  | Export 1.0 log (`file.log.export`, `c600log`) | 2.12 s | 50.26 MiB (52,700,445 B) | 1,678.8 MiB | pass (session unchanged) |
  | Replay exported 1.0 log (`file.log.check`) | 78.57 s | 50.26 MiB | 2,158.7 MiB | pass (`passed=true`, solved on 259,800 stickers) |
  | Old 0.4 log (`file.log.export`, `c600`) | 5.63 s | none | 2,158.7 MiB | refused in plain words, session unchanged (also verified 2,000,000-turn cap on solved start) |
  | `file.proof.export` | < 0.01 s | none | 2,158.7 MiB | refused `KN5:input.row_not_built`, session unchanged |
  | `c600-k2-judge replay` (closed copy, writer `--expect`) | 87.96 s | 50.28 MiB (unchanged) | 2,692.0 MiB | pass (exit 0, 618 actions, solved on 259,800 stickers) |

## C. A view that a script draws

- **What it does.** One script draws the 600 cells as points, placed by an exact quantity and coloured by another, with a line between
  neighbours (1,200 lines), labels, and a link from each point to its cell; then a second one at the limits of a view, 4,096 points and
  8,192 lines; then one with a point more.
- **What it needs.** Package V1. Its host half is on main, with tests of the record (`renderer/bridge/host/tests/view_record.rs`). The panel in
  the window is missing.
- **How long.** At most an hour of looking and pressing, once the panel is there. The time from the start of the script to the
  picture is measured, and has no limit yet.
- **What passes.** Every point is where a separate calculation puts it; a press on a mark selects its cell, and nothing else; a value that is not
  known is shown as not known, and never as a zero; the view above the limits is refused in plain words, and the one before it stays. Drawing changes no state and
  no history.

## D. The driver on the real window

- **What it does.** The driver plays M1 with a fixed list of inputs in place of a solver, with its entry, on the sealed build: a turn, a preview,
  its commit, an undo, a camera step, a list that asks for a preview and commits it at once, and a clean end. Then it is stopped once in the
  middle of a held key.
- **What it needs.** The program's two files (`packet.md` in `renderer/shell/k2_reference`, section 2); M1's start state from `fixtures.py`; a
  small caller that gives the driver the list, not written yet, because its places are pixels of the real window; the machine as section 9 of the
  packet wants it. The keys and the pointer are real, so the owner says when. No model is asked.
- **How long.** At most 25 minutes for a play: 10 for the entry and 15 for M1, by their limits.
- **What passes.** Every line of the table in section 2 of the packet that needs no client is shown and written down. The list that asks for a
  preview ends there, the commit is in the row `left out`, and the next picture shows the preview. The journal holds exactly the inputs of
  the list. After the stop no key and no button is down, and the program has ended.
- **What it does not show.** Whether a solver understands the window, and what the subscription's client adds to a conversation: that is the
  measured unit's.
