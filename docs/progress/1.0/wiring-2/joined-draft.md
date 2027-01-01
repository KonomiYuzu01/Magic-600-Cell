# Wiring round 2, back end: draft of joined.md

Branch `claude/k2-wiring-2`. Everything below was found on <HEAD>, on Linux and headless. The commit that holds this page comes after it and changes documents only.

## What is in

| Line | Head | Read |
| --- | --- | --- |
| main | <MAIN> | merged there |
| R0, with the halves of the ADR round, the rescue line, P7, and W16 and W17 | <R0> | `../adr-round/reads/`, [W17](reads/W17.md), [W16](reads/W16.md) |
| W8, a picture as a file, the replay | `8813e51c`, and `b3dba7b2` (only names) | [W8](reads/W8.md) |
| W9, the starts and checks of the lessons, with the stage 3 player | `077e8679` | [W9](reads/W9.md) |
| W13, the log of a solve that had Jumble on | `85e29e56` | [W13](reads/W13.md) |
| W4, things in a practice copy | `3492f856`; still to come: up to `4a0ce3ff` | [W4](reads/W4.md): one hang, repaired in `4a0ce3ff` |

After its read, the line of W9 got one more commit, `077e8679`. It touches the stage 3 player's tests, its sample arguments and its page only; I read the whole difference and nothing blocks. The same holds for W8's last commit, `8813e51c`.

## How the lines were settled where they met

- **W8 and W17.** W17's list of the actions, which only grows, is the one source. W8's tape and its plan of pictures stand on it. No file of the solve stays open for a record, and the copy under the store's lock is gone.
- **W8 and R0's lines of the solve.** A step to another line (`session.branch.select`, `session.branch.open`) is no undo, although it names a step. The film took it for one, and lacked states. Now its tape follows the head through the tree of steps. The test was red first.
- **W8 and P7-H3** both had a module `pictures` in the host. W8's is `solve_pictures.rs` now; the exports keep their names.
- **W9 and the question before an undo leaves the solve.** How many steps the start has comes from W9 (a start may have several), the question and the closed key from the rescue line.
- **W9 and the rescue of a damaged solve.** Both look at a new folder with `new_place`, and a new solve takes the slot map along.
- **W9 and the layers of locks.** LV4 knew only the orbits that are locked by themselves, and LV10 wanted one lock that holds the whole block. Both ask the program's one judge now, and the lock that stood at a refusal is read from the actions, layers included. Two new tests were red first.
- **W8 and W17 once more.** A picture of a solve takes the journal in W17's form, which gives nothing where the solve has no journal to read, and says so at the press.
- **The stage 3 player and the question before an undo leaves the solve.** The rule and the player's check said that one undo after `session.new` goes back. It is refused without the solver's yes now, and goes back with it; both say so. The check was red first. In `scenario_rules.json` a quoted line of the source had moved too.
- **W13 and the solve that no log can say.** Both lines had given the answers of a save and an exit a `no_log`. R0's rule stays on when a session may leave by its journal alone: whenever no log can be made and the journal itself reads. The answer has W13's form: the reason is always said, and `file` is the log that the solver had chosen, or null. So R0's test of it expects null now, where it had the default name `session.c600log`.
- **W16 and the full disk's reasons.** The cheap look stays, and each error of a file goes through the store's words.

## Two conflicts in C#, settled but compiled by nobody

1. `renderer/shell/project/ShellAdapters.Services.cs`: `Losses(bool closes)` and `AtStake.Of(...)` of the round stay. The research claims that are not saved (`ShellAdapters.Research.Unsaved`) come first in `OfTheWindow()`, since only the end of the window loses them.
2. `tools/looklab/app/Chrome/Model/SolveStrip.cs`: both sets of constants stay (`EmptyCore`, `WaysOff`, `OnALine`; `KeepRow`, `ActivateRow`, `ClearNextRow`, `NoNext`).

`tools/looklab/tests/AdrP9Tests.cs:786` reads the source of the first file and still looks for the old form (`private IReadOnlyList<Loss> Losses()`, `lost.AddRange(ShellAdapters.Research.Unsaved);`). It has to look in `private static IEnumerable<Loss> OfTheWindow()` for `ShellAdapters.Research.Unsaved`. I left it, since no other C# was to be touched.

## What passed on exactly that head

<RESULTS>

## Red on Linux, known before the join

<REDS>

## Open beside this join

The read of R0's joins (`../adr-round/reads/joins.md`, on `claude/k2-rescue`) found that the judge of run 2 calls a solve contradictory in which the solver kept an older line (`session.branch.take`), and cannot prove one that went to another line. `claude/k2-judge-lines` (`b7a811da`) is the work on it. I have not read it.

## What the window halves must do

- **W13** ([W13.md](W13.md), "What the window has to do"): say `no_log` at a save and an exit, first of all: the program closes now where it refused before, and the chosen file is behind. Then `poses` and `no_import` in the check and the import's sheet.
- **W8** ([W8-window.md](W8-window.md)): `m6h_pictures_start`, `_state`, `_cancel`; `m6h_film_seek`, `_play`, `_stop`; `m6h_pick_record_request` and `_poll`, where `sticker` and `position` have a new meaning. No row of the command table was added; the page proposes some.
- **W9** ([W9.md](W9.md), section 7): declare `m6h_lesson` in the host library and in the table of `tests/test_renderer_shell.py`; take the list, the check and the marks from the host; give LV0, LV8, LV10, LV14 and LV15 their Try; open `worksheet.save`, `worksheet.load` and `set.save` in `Instead.cs`; show the review page.
- **W4** ([W4-window.md](W4-window.md)): the switches `things` of `session.practice`; the first taking over of a copy always answers busy, also where a rescue opens one (`session.rescue`); `practice` in `m6h_overlay_state`; `solve_history` in `SolveMacros.cs`; the list `things.came` and `things.stayed`. New since that page: the kind `consent` in both lists, under the switch `scripts`, and the library of saved versions, which comes with `own_module`.
- **The ADR round** (`../adr-round/WINDOW.md` and the briefs P1 to P13): the C interface is <VERSION>.
- **P7-H2 and P7-H3** (`../adr-round/reads/`): a notebook's script cell needs its consent sheet; the stages that ship need `m6h_program_text` before the check.

## What only Windows can show

- That the window compiles at all, with the two files above.
- W8: the five points at the end of `W8-window.md` (a picture beside the same view, an even replay, a lost display, a refused file name and a full disk in words, the kept answers in C#).
- W16: that the handle which the mark keeps refuses other writers and is gone before a rename, a backup or a deletion.
- W9: where the marks of the lessons lie, and the two programs at once on that file.
- The frame rate with the record, the pair of views and the replay open.
