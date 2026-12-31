# Stage 3 scenario catalogue

Built by `tools/stage3/build_scenarios.py`; do not edit this page by hand. The catalogue itself is
[stage3-scenarios.json](stage3-scenarios.json), its form is [stage3-scenarios.schema.json](stage3-scenarios.schema.json),
and what it says about each command comes from [scenario_rules.json](../../../tools/stage3/scenario_rules.json). The work
that uses it is in [stage3-packages.md](stage3-packages.md).

The catalogue says what should happen. It holds no result: no scenario in it has been run.

## What it holds

| Part | Entries | What an entry is |
| --- | --- | --- |
| `command_scenarios` | 1936 | One of the 242 commands in one of the 8 contexts, with the expected outcome |
| `row_scenarios` | 1359 | One check of one command that its own row in the command table calls for |
| `read_scenarios` | 83 | One check of one of a program's reads |
| `engine_rows` | 18 | A service or kernel row of the command table. It has no control on the screen; the Rust tests in the full regression cover it |
| `items` | 411 | An item of ADR-D01, ADR-D02 or ADR-D03, or a row of a build framework: 84 ADR-D01, 56 ADR-D02, 63 ADR-D03, 56 D02 rows, 152 D03 rows. Each needs at least one check |

An entry names its rule, and `rules`, `effects`, `row_checks` and `read_checks` hold each rule once, with its text and
its sources. A source is a clause (`KN5.6`), an ADR item, the note on a row of the command table (`table:session.reset`),
an error code of chapter 13 (`code:...`) or a file.

- `completes`: the command ends with the receipt in `terminal`.
- `refused`: it is refused with one of `codes` and changes nothing.
- `depends`: the rule's text says when it does which.
- `unstated`: neither the command table nor an accepted ADR says. `asks` names the question.
- `effect` (two contexts): what becomes of the open preview or of the running program.

Whatever the outcome: the invocation gets exactly one typed terminal receipt, a refusal carries a typed reason and changes nothing, the control's availability on the screen agrees with the answer, and the full-state hash changes only with a committed receipt.

## Expected outcomes by context

| Context | completes | refused | depends | unstated | Stated, with an open part |
| --- | --- | --- | --- | --- | --- |
| `standard` | 219 | 3 | 2 | 18 | 0 |
| `jumble_off` | 219 | 3 | 2 | 18 | 0 |
| `jumble_on` | 179 | 3 | 4 | 56 | 3 |
| `no_solve` | 0 | 0 | 0 | 242 | 0 |
| `read_only` | 35 | 24 | 0 | 183 | 0 |
| `preview_open` | 223 | 2 | 2 | 15 | 3 |
| `program_running` | 214 | 3 | 8 | 17 | 4 |
| `safe_mode` | 0 | 0 | 0 | 242 | 0 |

How to set each context up:

| Context | Set-up |
| --- | --- |
| `standard` | A saved solve of 600-cell-Full that never had Jumble on. No preview is pending, no job and no recording runs, no customisation overlay is loaded. The move history, the desk's history and the layout history each hold a step to undo and a step to redo. |
| `jumble_off` | A solve that had Jumble on and left it through jumble.off at a label checkpoint, so that it carries an exit record. Mode is jumble_off; everything else as in the standard context. |
| `jumble_on` | A solve with Jumble on after some jumble turns: pieces are off the lattice, and one blocked and one free cap are known. No preview is pending, no job and no recording runs. Give rows that take a word a menu word. |
| `no_solve` | The program is started, its start page stands, and no solve is open. |
| `read_only` | The session is in read-only recovery: the fate of a commit could not be established, so recovery allows only reads. Take a copy of a solve whose last journal record is cut off; never a solve of the owner's. |
| `preview_open` | As the standard context, with one preview pending: built from the present draft, presented on the screen, fresh, and past its settle interval. |
| `program_running` | As the standard context, with one job of the solver's own program running in the program lane. It reads the present revision and is not pinned by digest. |
| `safe_mode` | The program is started in safe mode on the solve of the standard context, with a customisation overlay on the disk that a usual start would load. |

## Questions for the integrator

801 of the 1936 command scenarios and 24 of the 1359 row checks wait for one of these 26 answers. None has
been guessed.
"See" names what bears on the question without settling it.

| Question | Scenarios | Contexts | What is asked | See |
| --- | --- | --- | --- | --- |
| `refusal-code` | 25 | jumble_on 3, row checks 22 | Which code does the refusal carry: a file that was not checked or has changed since, a commit while the explore state is on, a history view in a Jumble session? | The refusals are stated and chapter 13 has no row for any of the three. For the explore state the command layer uses the draft code KN5:capability.commits_paused (rust/c600-command/src/receipt.rs). |
| `undo-of-a-new-session` | 2 | row checks 2 | What does session.undo do right after session.new or session.practice? | The table gives both rows the undo class journal. No clause says whether the undo returns to the session that was open before, or stays in the new one with nothing to undo. |
| `no-preview` | 12 | standard 3, jumble_off 3, jumble_on 3, program_running 3 | What does a row that acts on a preview answer when none is pending? | KN5.11 and ONE.38 say that one preview at most is pending; no clause names the refusal for cancelling, opening or scrubbing a preview that is not there. KN5:stale.preview_replaced is defined for a commit token only. |
| `no-job` | 4 | standard 1, jumble_off 1, jumble_on 1, preview_open 1 | What does job.stop answer when no job runs, or when the job it names has ended? | The note on the row says only that acceptance is not completion. ADR-D03.53 arms the stop only while a job runs, which covers Esc and not the row. |
| `mode-already-set` | 5 | standard 1, jumble_off 1, jumble_on 1, preview_open 1, program_running 1 | What does jumble.on answer when Jumble is on, and jumble.off when it is off? | JI.27 gives the transitions between the modes and none within one. |
| `jumble-rows-with-jumble-off` | 63 | standard 13, jumble_off 13, read_only 11, preview_open 13, program_running 13 | With Jumble off, are the jumble queries, jumble.twist.append and jumble.scramble refused, and with which code? | LG2.8 requires Jumble on for applying or proposing a menu word. The table's `reads.codes` gives a program's jumbling reads KN5:input.menu_word_needs_jumble_on in this mode; no clause says that the command rows share it. jumble.correction.lookup reads fixed model data and may need no mode. |
| `retained-tools-with-jumble-on` | 47 | jumble_on 47 | Which of these rows are the retained workflow tools that require Jumble off, and which stay open with Jumble on? | LB2.1 names the tools by library entry (orbit catalogue, guarded setups and buffers, residuals and completion, blocks and work sheets, macro analysis, protection) and not by command row. Those that count are refused with KN5:input.retained_tool_needs_jumble_off. ADR-D02.6 draws the strip and the rail as undefined while N > 0, which speaks for some rows staying open. |
| `retained-turns-with-jumble-on` | 4 | jumble_on 4 | With Jumble on, does a retained turn, a retained draft step, the retained scramble or a step back inside an entry go through, and as what journal action? | JI.35 routes the retained items of jumble.twist.menu by mode. JI.27 says that no word made with Jumble on is tagged as a retained move, and the note on session.undo.partial says that it journals as one. |
| `no-solve-start` | 7 | no_solve 7 | Which rows does the start page offer, and what do they answer with no session to name? | The table gives session.new, session.resume and session.practice a session argument. CM.21 and ADR-D01.79 say that the live session is always open, so neither describes a program without one. |
| `no-solve-documents` | 6 | no_solve 6 | Can a document be opened, edited, saved and compiled while no solve is open? | ADR-D01.79 describes documents as tabs beside the live session's tab. |
| `no-solve-design` | 22 | no_solve 22 | Do the settings of the look, the keys, the layout and the sound work before a solve is open, and which layout history do they enter? | ADR-D01.14 keeps the layout history in the session store. |
| `no-solve-commit` | 18 | no_solve 18 | With which code is a commit row refused when no solve is open? | KN4:input.unknown_session is defined for a session that does not exist, not for none being open. |
| `no-solve-workspace` | 85 | no_solve 85 | With which code is a workspace row refused when no solve is open, and does any stay open? | The workspace belongs to the session (KN0.2). |
| `no-solve-query` | 45 | no_solve 45 | Which queries read model data only and stay open, and with which code are the others refused? | The table marks no row as reading model data only. structure.find, structure.compare and grip.members look like candidates. |
| `no-solve-view` | 47 | no_solve 47 | Which view rows stay open when no solve is open? | ADR-D02.12 gives Local an empty state while no state is bound. help.open and command.find look like candidates. |
| `no-solve-file-app` | 12 | no_solve 12 | What do the export rows, job.stop and object.copy answer when no solve is open? | No clause found. |
| `read-only-resume` | 1 | read_only 1 | What does session.resume answer in read-only recovery, and what ends the recovery? | The note on the row says that it owns recovery admission. LI.30 lists what a lookup answers and not how the state is left. |
| `read-only-workspace` | 105 | read_only 105 | Is a workspace row refused in read-only recovery, and with KN5:unknown_outcome.read_only_recovery? | ONE.70 and KN5.23 allow only reads. Chapter 13 gives the code for a proposal or a commit and does not name workspace edits. |
| `read-only-view` | 47 | read_only 47 | Do view rows go on in read-only recovery? | ONE.70 says that reads go on and names no views. |
| `read-only-file-app` | 19 | read_only 19 | Can the solver export, back up, save a document or exit in read-only recovery? | ONE.70 admits jobs only for reads. An export reads the session and writes another file. |
| `preview-at-session-switch` | 3 | preview_open 3 | What becomes of the pending preview when another session is opened, and does the program ask first? | ONE.40 discards a preview when its own session's state revision moves. ONE.43 ends it with the engine epoch. A change of session is named in neither. |
| `job-at-session-switch` | 3 | program_running 3 | What becomes of a running program when another session is opened? | ONE.49 covers a change of the state revision within one session. |
| `exit-with-a-job` | 1 | program_running 1 | Does app.exit wait for a running program, stop it, or ask? | KN7.6 makes cancellation cooperative; no clause ties it to the exit. |
| `safe-mode-own-code` | 10 | safe_mode 10 | In safe mode, are the solver's scripts, recordings and panels refused, or only not loaded at the start? | ADR-D01.30 makes a safe-mode start part of the contract and says no more. The owner decision of 11 December 2026 (docs/wiki/decisions/owner-decisions-2026-12-11-customisation-overlay.md) and docs/progress/1.0/k2-plan.md, "With wiring round 1: the customisation overlay", say more. |
| `safe-mode-own-settings` | 20 | safe_mode 20 | In safe mode, can the look, the keys and the layout be changed, and is the change written to the overlay that was left out? | As safe-mode-own-code. ADR-D01.30 does not say. |
| `safe-mode-rest` | 212 | safe_mode 212 | Does every other row answer in safe mode as it does in the standard context, with the shipped settings? | docs/progress/1.0/k2-plan.md, "With wiring round 1: the customisation overlay", wants the six flows and every reference script to pass in safe mode, which suggests yes. No ADR states it. |

To answer one, edit `tools/stage3/scenario_rules.json`: in every rule that asks it, put `expect`, `says` and `sources` in
the place of `ask`, delete the question, and build again. The source is the clause, ADR item or decision page that settles
it, so an answer that stands nowhere needs its decision page first.

## Checks of a command's own row

| Check | Commands | What has to hold | Code |
| --- | --- | --- | --- |
| `palette` | 242 | The palette finds the row by its label and by its id. While the row is unavailable it keeps its place and shows the full typed reason. |  |
| `form` | 242 | With an argument that the row does not have, it is refused and nothing runs. | `KN5:input.argument_form` |
| `confirm` | 19 | Without the solver's explicit confirmation the row is refused and changes nothing. | `KN5:input.confirmation_required` |
| `file-check` | 3 | The row is refused if the file was not checked, or if its bytes changed after the check. |  |
| `model-match` | 22 | With another model, menu, order digest or contract revision the row is refused. | `KN1:input.identity_mismatch` |
| `protection` | 7 | With an orbit or a piece protected that the operation would move, the row is refused and head and state stay. | `KN2:protection.orbit_would_move`, `KN2:protection.piece_would_move` |
| `fresh-preview` | 1 | After a change of protection or of a record that the preview read, the commit is refused. | `KN5:stale.revision_changed` |
| `fresh-filter-preview` | 1 | After the state revision moved, or a record that the filter read changed, the row is refused. An unread workspace edit does not stop it. | `KN5:stale.filter_preview` |
| `token-once` | 23 | The same solver-action token does not commit twice: a new invocation with a used token is refused. | `KN5:stale.token_used` |
| `not-from-a-run` | 23 | A running program that asks for the row is refused. | `KN5:capability.commit_row_refused` |
| `explore-pauses` | 19 | While the explore state is on, the row is refused before its token is spent. |  |
| `hint` | 7 | If another durable action came after the hint was read, the row is refused. | `KN5:stale.undo_superseded` |
| `undo-new-session` | 2 | Open: `undo-of-a-new-session` |  |
| `undo-journal` | 13 | One session.undo takes the whole action back to the full-state hash before it, and one session.redo restores it. Neither desk.undo nor layout.undo reaches it. |  |
| `undo-workspace` | 52 | One desk.undo takes the edit back with head, state revision and puzzle hash unchanged. Neither session.undo nor layout.undo reaches it. |  |
| `undo-layout` | 20 | One layout.undo takes the change back. Neither session.undo nor desk.undo reaches it. |  |
| `undo-none` | 145 | The row adds no step to any history: all undo targets are the same before and after. |  |
| `undo-arrangement` | 1 | An arrangement by hand is kept and adds no step to any history. A run of a script that the window keeps is one step of the layout history, and one layout.undo takes it back. |  |
| `job` | 36 | The row runs as a job: the program stays responsive, job.stop can stop it, and a stopped job makes no negative claim. |  |
| `slot-map-kept` | 238 | The grip's slot map is the same before and after. |  |
| `slot-map-new` | 1 | The row installs the new slot map, and desk.undo brings the old one back. |  |
| `held-key-repeats` | 4 | A held key repeats the row. |  |
| `held-key-once` | 238 | A held key invokes the row once. |  |

## Checks of a program's reads

| Check | Reads | What has to hold | Code |
| --- | --- | --- | --- |
| `served` | 30 | A program with the read grant gets the answer in the form that the table gives, at the declared tariff. |  |
| `argument` | 24 | A malformed argument is refused before the tariff is charged. | `KN5:input.argument_form` |
| `needs-jumble-off` | 10 | With Jumble on the read is refused. | `KN5:input.retained_tool_needs_jumble_off` |
| `needs-jumble-on` | 19 | With Jumble off the read is refused. | `KN5:input.menu_word_needs_jumble_on` |

## Building it again

```bash
python -B tools/stage3/build_scenarios.py
python -B tests/test_stage3_scenarios.py
```

Build it after every change to the command table. The build stops when a command has no rule in a context, when a rule
covers no command, and when a source or a code stands in no document. A new command can fall under a general rule: read
its eight new lines in the diff, above all the one for `jumble_on`, where a new retained tool needs a rule of its own.

`--gaps` lists the items that no window script, sitting row, test or journey names and that have no reason in the ledger's
list `without_check`. The scenario writer starts from that list, and the command exits 1 until it is empty.
