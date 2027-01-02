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
an error code of chapter 13 (`code:...`) or a file. Words after a `#` stand in the line of the file that decides; if the
file is code, they show what the program does today. Such a rule guards the behaviour against a change; no document has asked for it.

- `completes`: the command ends with the receipt in `terminal`.
- `refused`: it is refused with one of `codes` and changes nothing.
- `depends`: the rule's text says when it does which.
- `unstated`: neither the command table nor an accepted ADR says. `asks` names the question.
- `effect` (two contexts): what becomes of the open preview or of the running program.

Whatever the outcome: the invocation gets exactly one typed terminal receipt, a refusal carries a typed reason and changes nothing, the control's availability on the screen agrees with the answer, and the full-state hash changes only with a committed receipt.

## Expected outcomes by context

| Context | completes | refused | depends | unstated | Stated, with an open part |
| --- | --- | --- | --- | --- | --- |
| `standard` | 219 | 10 | 2 | 11 | 3 |
| `jumble_off` | 219 | 10 | 2 | 11 | 3 |
| `jumble_on` | 182 | 21 | 4 | 35 | 6 |
| `no_solve` | 35 | 152 | 0 | 55 | 152 |
| `read_only` | 97 | 116 | 0 | 29 | 2 |
| `preview_open` | 223 | 6 | 2 | 11 | 1 |
| `program_running` | 214 | 9 | 8 | 11 | 2 |
| `safe_mode` | 219 | 10 | 2 | 11 | 9 |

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

352 of the 1936 command scenarios and 20 of the 1359 row checks wait for one of these 14 answers. None has
been guessed.
"See" names what bears on the question without settling it. A proposal is nobody's decision: no rule states it, and no
scenario is judged by it.

| Question | Scenarios | Contexts | What is asked | See | Proposal |
| --- | --- | --- | --- | --- | --- |
| `explore-code` | 19 | row checks 19 | Which code refuses a commit while the explore state is on? | The command layer answers KN5:capability.commits_paused (rust/c600-command/src/receipt.rs), and chapter 13 has no such row. | Enter KN5:capability.commits_paused in chapter 13. |
| `history-views-with-jumble-on` | 3 | jumble_on 3 | With Jumble on, is a view of a history position refused, and with which code? | ADR-D03.16 says that it is unavailable in a Jumble session. The host opens it, and the window keeps the refusal for its sample only. One of the two has to move. See docs/progress/1.0/stage3-leads.md, lead 7. |  |
| `key-set-check` | 1 | row checks 1 | What is checked before file.keymap.apply? | The table gives the row the gates file_check and confirm. The window takes the name of a key set that it has loaded, and neither gate is asked. | The gates leave the row, since a loaded key set has been read already. |
| `no-preview-code` | 14 | standard 2, jumble_off 2, jumble_on 2, no_solve 2, read_only 2, program_running 2, safe_mode 2 | Which code does view.preview.open or view.preview.scrub carry when no preview is staged? | The window answers in words alone. The input router refuses a key for the same reason with KN5:stale.no_fresh_preview (rust/c600-input/src/lib.rs). | KN5:stale.no_fresh_preview. |
| `no-job-code` | 6 | standard 1, jumble_off 1, jumble_on 1, no_solve 1, preview_open 1, safe_mode 1 | Which code says that no job runs, or that the one named has ended? | The layer answers KN5:stale.job_not_live, a draft code that chapter 13 does not have. The host has m6h:job.not_live for the jobs of a view and of the research, which chapter 13 does not have. | One code of its own in chapter 13 for all three. |
| `jumble-rows-with-jumble-off` | 65 | standard 11, jumble_off 11, read_only 10, preview_open 11, program_running 11, safe_mode 11 | With Jumble off, are the jumble queries and jumble.twist.append refused, and with which code? | None of these rows is in the build. A program's reads of the same names are refused with KN5:input.menu_word_needs_jumble_on, that of the correction catalogue among them, although chapter 03 calls the catalogue pure library code. | Refused with KN5:input.menu_word_needs_jumble_on, except jumble.correction.lookup, which reads fixed model data. |
| `retained-tools-with-jumble-on` | 35 | jumble_on 35 | Which of these rows are retained workflow tools that require Jumble off, and which stay open with Jumble on? | LB2.1 names the tools by library entry and not by command row. All but session.completion are not in the build. The layer leaves session.completion open in both modes, while LB2.1 lists exact completion among the entries that need Jumble off. | session.completion and the two position locks stay open; the others are refused with KN5:input.retained_tool_needs_jumble_off. |
| `no-solve-code` | 149 | no_solve 149 | Which code says that no solve is open? | The host answers with its status 7 and the words "no session is open", without a receipt; the window shows the same words. KN4:input.unknown_session is defined for a session that does not exist. | A code of its own in chapter 13, given by the host in a receipt. |
| `no-solve-design` | 15 | no_solve 15 | Before a solve is open, what do the layout, its two undo rows and the key set files answer? | The window changes its arrangement without a session; the host's row of the same name asks for one. ADR-D01.14 as amended on 31 December 2026 has no layout history any more, and the code still has the two rows. The other rows are not in the build. | The arrangement changes in the window alone; the two undo rows go with the layout history. |
| `no-solve-window-rows` | 33 | no_solve 33 | Which of these rows of the window stay open when no solve is open? | ADR-D02.12 gives Local an empty state while no state is bound. The grip asks for a Jumble session, and object.inspect and list.row.copy also act in an open research folder. The other rows are not in the build. | The window's own controls stay open, and what shows a solve is refused. |
| `no-solve-model-queries` | 7 | no_solve 7 | Do the queries that read only the fixed model answer without a solve? | Today the host refuses them like every other row, because it asks for the session first (renderer/bridge/host/src/lib.rs). The table marks no row as reading model data only. | They stay open. |
| `read-only-window-rows` | 14 | read_only 14 | Do the settings of the look, the keys and the sound go on in read-only recovery? | The window carries these rows out itself and asks no recovery. No document names them. work.layout.set goes to the session and is refused. | They go on, since they write nothing of the solve. |
| `read-only-other-rows` | 5 | read_only 5 | In read-only recovery, can a job be stopped, an object be copied, and the proof, the certificate and the key set be exported? | The layer lets job.stop go on, but for a playback and the job it waits for, whose stop writes the session. It refuses the others with KN5:unknown_outcome.read_only_recovery because of their kind alone (rust/c600-command/src/layer.rs, `mutates`), and none of them writes the session. ONE.70 admits jobs for reads. See docs/progress/1.0/stage3-leads.md, lead 4. | They go on. |
| `safe-mode-own-settings` | 6 | safe_mode 6 | Does a change of the look or the keys that is made in safe mode last? | The code keeps it in the running window only. No document says whether that is meant. | It holds in the window only. |

To answer one, edit `tools/stage3/scenario_rules.json`: in every rule that asks it, put `expect`, `says` and `sources` in
the place of `ask`, delete the question, and build again. The source is the clause, ADR item or decision page that settles
it, so an answer that stands nowhere needs its decision page first.

## Checks of a command's own row

| Check | Commands | What has to hold | Code |
| --- | --- | --- | --- |
| `palette` | 242 | The palette finds the row by its label and by its id. While the row is unavailable it keeps its place and shows the full typed reason. |  |
| `form` | 242 | With an argument that the row does not have, it is refused and nothing runs. | `KN5:input.argument_form` |
| `confirm` | 19 | Without the solver's explicit confirmation the row is refused and changes nothing. | `KN5:input.confirmation_required` |
| `file-check` | 2 | The row is refused if the file was not checked, or if its bytes changed after the check. | `KN5:stale.result_gone`, `PS1:input.digest_mismatch` |
| `key-set-check` | 1 | Open: `key-set-check` |  |
| `model-match` | 22 | With another model, menu, order digest or contract revision the row is refused. | `KN1:input.identity_mismatch` |
| `protection` | 7 | With an orbit or a piece protected that the operation would move, the row is refused and head and state stay. | `KN2:protection.orbit_would_move`, `KN2:protection.piece_would_move` |
| `fresh-preview` | 1 | After a change of protection or of a record that the preview read, the commit is refused. | `KN5:stale.revision_changed` |
| `fresh-filter-preview` | 1 | After the state revision moved, or a record that the filter read changed, the row is refused. An unread workspace edit does not stop it. | `KN5:stale.filter_preview` |
| `token-once` | 23 | The same solver-action token does not commit twice: a new invocation with a used token is refused. | `KN5:stale.token_used` |
| `not-from-a-run` | 23 | A running program that asks for the row is refused. | `KN5:capability.commit_row_refused` |
| `explore-pauses` | 19 | While the explore state is on, the row is refused before its token is spent. |  |
| `hint` | 7 | If another durable action came after the hint was read, the row is refused. | `KN5:stale.undo_superseded` |
| `undo-new-session` | 2 | After session.new one session.undo would leave the new solve: without the solver's yes it is refused and changes nothing, and with it the solve that was open before opens again. A practice copy ends where it began: there the undo is refused. | `KN5:input.confirmation_required`, `KN5:stale.undo_superseded` |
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
