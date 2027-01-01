# Wiring round 2, back end: what is joined

For the integrator. The branch is `claude/k2-wiring-2`. It contains the joined line of the ADR round, `claude/k2-adr-r0`, whole, so what [its page](../adr-round/joined.md) says holds here too. The state that is tested is `67e3a6f7`, on Linux and headless. What comes after it changes documents only. Which state ran which suite on the way there, and what only the joined state showed, is in [HANDOVER.md](HANDOVER.md).

## What is in

| Line | Head | Read |
| --- | --- | --- |
| `main` | `98a87b38`, by way of R0 | merged there |
| R0, with the halves of the ADR round, the rescue line, P7, the judge, and W16 and W17 | `f0c2725e`, whose tested state is `3411c112` | [its page](../adr-round/joined.md), [W17](reads/W17.md), [W16](reads/W16.md) |
| W8, a picture as a file, the replay | `8813e51c`, and `b3dba7b2` (only names) | [W8](reads/W8.md) |
| W9, the starts and checks of the lessons, with the stage 3 player | `2c02f055` | [W9](reads/W9.md) |
| W13, the log of a solve that had Jumble on | `85e29e56` | [W13](reads/W13.md) |
| W4, things in a practice copy | `4a0ce3ff` | [W4](reads/W4.md): one hang, repaired in `4a0ce3ff` |
| Two repairs of the import from 0.4 | `ea57f9f7` | [import-leads.md](import-leads.md), one finding on the wording, repaired |

What the joins settled by hand was read by fresh readers in two steps, both times MERGE: the joins up to R0's `722ac9a3`, and the place where `main`'s keeper of the unsaved texts meets the practice copies of W4. W8's last commit, `8813e51c`, and W9's `077e8679` touch tests, sample arguments and a page only; the joining session read the whole difference.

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

## C# that was settled by hand and compiled by nobody

1. `renderer/shell/project/ShellAdapters.Services.cs`: `Losses(bool closes)` and `AtStake.Of(...)` of the round stay. The research claims that are not saved (`ShellAdapters.Research.Unsaved`) come first in `OfTheWindow()`, since only the end of the window loses them.
2. `tools/looklab/app/Chrome/Model/SolveStrip.cs`: both sets of constants stay (`EmptyCore`, `WaysOff`, `OnALine`; `KeepRow`, `ActivateRow`, `ClearNextRow`, `NoNext`).

`tools/looklab/tests/AdrP9Tests.cs:786` reads the source of the first file and still looks for the old form (`private IReadOnlyList<Loss> Losses()`, `lost.AddRange(ShellAdapters.Research.Unsaved);`). It has to look in `private static IEnumerable<Loss> OfTheWindow()` for `ShellAdapters.Research.Unsaved`. It was left, since no other C# was to be touched.

3. `tools/looklab/tests/K2P3Tests.cs`: the list of the runs has both sides' names. R0's page lists the C# that came with `main`.

## What passed on exactly that head

The run is under way. Until the numbers stand here, [HANDOVER.md](HANDOVER.md) has what ran on the states before.

## What is red, and why

Follows with the run.

## Open beside this join

- **Before run 2:** R0's page names what the window still has to write for M2 (`layout_parts` on the rows of `work.layout.set`), under "For the window packages".
- **The migration format stays as it is** (owner, 1 January 2027, `docs/wiki/decisions/owner-decisions-2027-01-01-card.md` on `main`). So a 0.4 solve of about 6,000 commits with the raw copy, or 20,000 without it, is refused in words, and the program no longer ends over it. What a change would take is in [import-leads.md](import-leads.md).
- **For stage 3:** the lists in [HANDOVER.md](HANDOVER.md), the [reads](reads/) and R0's [can-wait.md](../adr-round/can-wait.md).

## What the window halves must do

- **W13** ([W13.md](W13.md), "What the window has to do"): say `no_log` at a save and an exit, first of all: the program closes now where it refused before, and the chosen file is behind. Then `poses` and `no_import` in the check and the import's sheet.
- **W8** ([W8-window.md](W8-window.md)): `m6h_pictures_start`, `_state`, `_cancel`; `m6h_film_seek`, `_play`, `_stop`; `m6h_pick_record_request` and `_poll`, where `sticker` and `position` have a new meaning. No row of the command table was added; the page proposes some.
- **W9** ([W9.md](W9.md), section 7): declare `m6h_lesson` in the host library and in the table of `tests/test_renderer_shell.py`; take the list, the check and the marks from the host; give LV0, LV8, LV10, LV14 and LV15 their Try; open `worksheet.save`, `worksheet.load` and `set.save` in `Instead.cs`; show the review page.
- **W4** ([W4-window.md](W4-window.md)): the switches `things` of `session.practice`; the first taking over of a copy always answers busy, also where a rescue opens one (`session.rescue`); `practice` in `m6h_overlay_state`; `solve_history` in `SolveMacros.cs`; the list `things.came` and `things.stayed`. New since that page: the kind `consent` in both lists, under the switch `scripts`, and the library of saved versions, which comes with `own_module`.
- **The ADR round** (`../adr-round/WINDOW.md` and the briefs P1 to P13): the C interface is version 19.
- **P7-H2 and P7-H3** (`../adr-round/reads/`): a notebook's script cell needs its consent sheet; the stages that ship need `m6h_program_text` before the check.

## What only Windows can show

- That the window compiles at all, with the two files above.
- W8: the five points at the end of `W8-window.md` (a picture beside the same view, an even replay, a lost display, a refused file name and a full disk in words, the kept answers in C#).
- W16: that the handle which the mark keeps refuses other writers and is gone before a rename, a backup or a deletion.
- W9: where the marks of the lessons lie, and the two programs at once on that file.
- The frame rate with the record, the pair of views and the replay open.
