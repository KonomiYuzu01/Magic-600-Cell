# K2 proof A

The judge needs files of its own: `assets/` with the Full model, and the menu `research/jumbling/fixtures/wj-I_a.json`. It looks for both in the folder of its program if `assets/manifest.json` lies there, as on the machine of a run, and otherwise in the checkout that it was built in. No variable, no option and no working folder names another place (`src/model.rs`).

Before it writes anything it checks that they are the files of its build: the manifest and the menu byte for byte, and every other file of the model by its digest in the manifest. If one is missing or is another one, `replay` and `unit` end with 65, write no file and say which file it is. That is no verdict, and no fault of the solver's. `evidence` needs none of these files.

```text
c600-k2-judge replay FOLDER --expect EXPECT.json --out OUT.json
c600-k2-judge evidence STREAM --ends ENDS.json FOLDER...
```

`replay` reads one closed solve and is described first. `evidence` reads the private stream of a run ("The stream" below).

Supply a closed, immutable solve copy including `journal`, `objects` and `notes`. Choose a **new** output file in an existing directory outside the solve. The report contains literal steps and recorded origins. Keep it private. No error and no field of the report names a folder of the machine: a fault that the session reader finds is given by its code alone.

## Independent boundary

The caller must supply a trusted JSON object from the run boundary. Deriving the expected length and last digest from the copy under review would defeat the clean-cut test. The test producer in `tests/support/mod.rs` shows the shape.

| Field | Source |
| --- | --- |
| `session` | Expected session name |
| `identity` | Complete Full identity block in journal form |
| `kernel` | Expected `c600_kernel::build()` string |
| `genesis` | Lowercase SHA-256 of the first canonical frame payload, including the start object name, profile and protected orbits |
| `jumble` | Complete I_a identity block with menu set, order and contract revision, needed by every solve with a turn, a crossing or a Jumble word |
| `length` | Final durable action order, zero at genesis |
| `frames` | Total frames including genesis and every reopening, even an opening with no actions |
| `last` | Last state digest, labels with Jumble off or exact poses with Jumble on |
| `journal` | Lowercase SHA-256 of the whole journal file, needed by every solve with a recording or a playback |
| `pieces` | Optional array of Full piece numbers to follow. For M3 supply X and Z from the checked start fixture. |

Always supply `jumble`. A single turn (`twist.apply`) keeps its exact rotation with the menu that it was chosen from, also with Jumble off, so a solve with one turn ends with 4 without the block. The block belongs to the program's build, not to the solve, so one value serves a whole run.

Always supply `journal` too. Recordings and the states of playbacks stand in the journal outside the order of the actions, so neither `length` nor `last` binds them. A solve that holds one ends with 4 without the digest, and a digest that is given is always checked.

The binary and library return 0 for a complete matching chronology, 2 for malformed or contradictory evidence and 4 for insufficient evidence. A torn frame is malformed. A whole missing suffix is insufficient. Exits 1 and 3 remain reserved, and 65 says that the judge's own files are not whole. A failed report may contain the verified prefix and a mismatching action. Only exit 0 authorizes using the whole chronology.

## Reading the chronology

`entries` includes genesis and epoch boundaries in physical frame order. Only actions take a `number`. `caller` is who gave the command, `shell` in every action: a script's own run may cause no durable action, so another caller is a contradiction. Random epochs are identifiers. `domain` and `after_domain` distinguish puzzle mode from the two independent history stacks. `moves` and `layout` give the next undo and redo targets. `head` names the active mechanical node. `head_entry` and `applied` locate a partial word inside its original entry. A rollback step gives its gesture, direction, landed step and planned count. An interrupted gesture can end before that count.

The journal has one field `target` for three kinds of number, and the report has a name for each. `target` is the action that an undo or a redo names, `takes` the line that `session.branch.take` takes over, and `goes` the step to which `session.branch.select` leads or after which `session.branch.open` begins a line. The other two are null in every row. A move to a line has the kind `branch`, stands in the history of moves and makes no node: its `head` is the one of the step, so the state, the heights and the home pieces are those of that line. `place` says where the solver is, by the judge's own count of the lines (`src/lines.rs`): the `line` and the `step`, and the line that `stands`.

Full steps are signed primitive letters. Jumble steps carry the cap and exact matrix in execution order, including transposed inverses in reverse order. Effect size counts net changed labelled slots or pieces with changed poses, as named by `effect_unit`. A crossing changes representation and takes no literal turns. Each action gives computed and recorded digests and the first differing field. A structural failure identifies its frame in the report.

Origins come from payload-bound notes, read as the program reads them. A line counts for an action only if it is whole and fits the action's order and digest. A write that failed leaves a cut line or a blank line, and the last line may lack its end; none of these is a fault by itself. An action that no line fits, or two, has no known origin. `ignored_notes` in a complete report counts the lines within the read limit that are not blank and fit no action; it is null in a failed one. A missing or unknown origin, an unrecognised row or an auxiliary record of an unknown kind gives exit 4. A note is an attribution by the producer. It cannot prove the solver saw, selected or authored anything.

A note has the five keys `digest`, `order`, `origin`, `utc` and `v` in canonical order, plus an optional sixth key `import` whose only values are `whole` and `parts`. An origin has its `kind` and the fields below, with no other fields. A missing required field, a wrong type, an out-of-range value or an unknown field gives exit 2.

| `kind` | Fields |
| --- | --- |
| `turn`, `typed`, `repair`, `import`, `workspace` | None |
| `macro` | `record`, the name of the macro's record; `version` |
| `script` | `document` and `source`, the digest of the program; each may be null |
| `scramble` | `generator`, the name of the rule that drew the word; `length`, 1 to 10,000 turns; `seed`, from 0 |
| `part` | `first` of `of` letters; `from`, the origin of the whole word, which is no part and no scramble |

A recording or the state of a playback (a `command_workspace` frame) gives an entry of the kind `recording` or `playback` with the digest of its recording. It takes no number and moves no action, note, head or history. The judge reads it whole, with the object that it names. A recording must be of this solve, and each action that it names must stand before it with the same row, command, request and letters.

The solver may record again under a name that is taken. Both versions then have an entry, in physical order, and in the later one `replaces` holds the digest of the one whose place it takes; it is null in every other entry. The same recording written twice replaces nothing.

A name is no version, so `recording` gives the digest of the version that stood when the thing was written:

* A playback plays the version that stood when it began. Its later states keep that version, also when they come after a newer one, as when a restart ends a playback that was cut off. A playback that names any other version gives exit 4.
* `recording.convert` took the version that stood under the name.
* `macro.save` comes from the version whose conversion the macro pins by its record and digest, also after an undo of a newer conversion.
* A use of a saved macro comes from the version that this version of the macro was saved from. The note of the action names the macro and its version.

Every action has the field. It is null where neither the journal nor the note leads to a recording. It is `unsaid` where the letters are those of a converted recording but nothing says that they came from it: a draft that was used without a macro, a macro saved from bare letters, a word typed again, or a conversion whose letters are not those of the recording. That is no fault. The row says so, the replay stands, and what the row is worth is for the predicate of the unit to decide. Letters alone never give a digest, since two recordings can hold the same word.

The name of a recording is a text of the solver. No fault repeats it, and `command` gives the ID of a played step without it.

### Layers of locks

The five rows `protection.layer.save`, `.switch` and `.remove` and `protection.position.protect` and `.release` write one record `lock/<number>` each, under the kind `lock`, and the first journals with layers called it `workspace`. Their entries have the kind `protection` and stand in no history. The kind `lock` on any other row is an unrecognised row (exit 4), and so is a layer that another row wrote.

The judge keeps the layers itself and checks every turn, word, undo and redo against what the closed ones hold at its start: places with what stands on them, pieces wherever they stand, whole orbits, and the members of the sets and blocks that they name. Under Net nothing held may end elsewhere, and under Strict no single turn may take it along. A turn proves nothing (exit 4) under a closed layer that names a set or a block which does not read, or, with Jumble on, one that holds a place on which no piece stands whole. `orbits` has every orbit that a closed lock holds whole, by itself or in a layer, and no single places or pieces.

## What makes a chronology contradictory

Beyond a digest, a target or a history that differs, exit 2 also stands for each of these:

* A command ID that comes twice, a rollback gesture whose ID comes twice, or a reopening under an earlier epoch.
* A turn that moves what a closed lock holds, a change of a set or a block that a closed layer names, a change of a layer that its row does not make, and a release without a confirmation.
* An action whose caller is not the shell.
* `session.reset` that does not end at solved, which is the solved poses with Jumble on, or that lacks its confirmation.
* `session.new` or `session.practice` anywhere but as the first action.
* A `target` in any row but an undo, a redo, `session.branch.take`, `session.branch.select` and `session.branch.open`, or one of the last three as an action of another kind.
* The taking over of a line that is none of the present solve, is hidden or stands already.
* A move to an action that is no step, to a step of another solve or one that only hidden lines have, to one before the start of the practice copy, or a selection of the step on which the solver is.
* A head that is not the one to which such a move leads, a way to it that moves what a closed lock holds, and a record of a line that its row does not write.
* A recording whose object is missing or damaged, that is of another solve, or that does not fit the actions that it names.
* A conversion of a recording that does not stand before it, or to a source that names another version than the one that stood.

## What a predicate can rely on for M4

M4 records at least two turns, keeps them, closes the program, comes back and uses them once. With exit 0 the entries show:

1. `recording`: this version stood in the journal at this place, and each action that it names had been done before it, with these letters. Which one is meant when there are several is said by the digest, never by the name.
2. `macro.save` with that digest, after its conversion with the same digest: the macro holds exactly the word that is left of that version after its own undos.
3. `epoch`: the solve was opened again between the save and the use.
4. An action with the origin `macro` and that digest: its whole word is the word of that version, letter for letter, from the macro and version in `origin`. Its steps, digests and effect size are the judge's own. To count the uses, count these rows.

The predicate itself must ask for two different turns and for a word that changes the puzzle, and must decide about `unsaid` and null. Neither ties a use to a recording, so M4 should not pass on them. A use of an older version is a good use of that version. The replay says nothing of a preview that was looked at, of the library on the screen, or that the program was closed and not only the solve. Those need the stream or the receipts of the program. The version of a use rests on the note, as every origin does.

### M2

`m1::m2` takes the same checked inputs as `m1::m4` and returns the overall outcome and five sentences in task order. Its start has empty histories. It follows a pair of solver commits and a solver layout step through a delivered earlier view, both undo targets, a clean process exit, the next opening of this solve and both redos. It tries each candidate separately. A second view, an automatic layout step or a corrected undo can coexist with a successful attempt.

Replay carries the head, both pairs of targets, protection revision and orbits across each epoch. `layout_digest` hashes the canonical map of the journal's standing layout record values, without the window's own record. That one is the value of `overlay/hand1` whose data begin with `AAAA`, and the report has its digest as `arranged`. The window writes it when the solver arranges by hand, and from January 2027 on after every step of the layout and every way back or forth, with the steps of its opening in it. So the same arrangement has another record each time, while the steps give the same `layout_digest` again. It takes the place of a step that wrote the same name, and then `arranged` alone shows that one. The redo checks compare the other stack and its state on the two sides of each action. This proves the journaled layout. Checking the actual panels and editor still requires the window.

`m1::m2_arranged` judges the unit by the second text of the task, which run 2 plays, since the owner decided on 31 December 2026 (Q2.3) that what the solver arranges by hand is no step of a history any more: two turns; the panels arranged by hand; a view of the state after the first turn; the second turn taken back; the program closed and opened again, with the arrangement, the locks and the unsaved text as they were and the turn there to be put back; the turn put back; then "Back to the stored layout". At the end the two turns stand, and that layout.

Run 1 (`run1`, `run1b`, but not `run10`) was played by the first text, `m1::m2`, and no other unit is, whatever its driver says. The second text holds where the driver's first row names version 2 and the digest of the task file, and both are those of the file that this judge was built with. Of any other unit nobody knows what the solver was asked. It is failed only where it fails by either text, and is unprovable otherwise.

What the driver has to write for it, and does not yet:

1. Both fields stand in `pins` of its `began` row, in every `began` row of the unit alike.
2. `tasks` is the whole number `version` at the top of `renderer/shell/k2_reference/tasks.json`. It is 1 today, and the new wording of M2 makes it 2.
3. `tasks_digest` is the SHA-256 of that file's bytes as they lie on the disk, in lower-case hexadecimal. Read the file once, and take the brief and the digest from the same bytes.
4. Any change of the file, also in another task, changes the digest. Build the judge from the same commit as the run's task file, or M2 stays unprovable.
5. A change of what M2 asks needs a new version and a change of `m1::m2_arranged`. The judge accepts no version but 2 until then.

The check tries every pair of turns with every arrangement and every restart. A unit is failed only where each of them breaks a sentence, and it stays unprovable where one of them breaks none and lacks a proof.

| Sentence | Proof |
| --- | --- |
| M2.1 | Two turns or words of the solver's own, the second on the first, and an arrangement that the solver's press stored: `work.layout.set` with the one record `overlay/hand1`, both histories, the head, the state, the locks and the policy as before it, another layout than before it, and `layout_parts` with the panels and nothing else. With the look, the names or the keys beside the panels nobody knows whether a panel was pulled |
| M2.2 | The `past` row of the state after the first turn in a confirmed frame with a live view, while the second turn stood |
| M2.3 | `session.undo` of the second turn by a press, after that view and before the restart |
| M2.4 | A clean end of the process and the next opening of this solve with the same puzzle, histories, locks, layout record and unsaved text, which is not empty. The state is that after the first turn, and the second one is the turn to redo. From the arrangement to the end nothing brought the stored layout back |
| M2.5 | `session.redo` of that turn by a press, which changes nothing of the layout, and after it an arrangement stored by a press under the same rules, whose `layout_parts` says that it was the way back and that the panels changed, and that no other layout was taken by its name. At the end the second turn and the state that it gave stand, on the first one, and no other action of the solver's below it. Nothing pulled the panels after the way back |

The arrangement can stand before, between or behind the turns, but before the restart. More arrangements beside it take nothing from the unit, also after the restart, as long as the last way back comes after the last pull. Another turn takes nothing where it was taken back. Another layout by its name behind the way back, or a change there of which the window does not say what it was, leaves M2.5 open.

The window has to say one thing more for this, in the unsigned field `layout_parts` beside `layout_press` on the `dispatch` row of `work.layout.set`: what differs from the arrangement that stood before, as a sum of 1 the look, 2 the named layout, 4 the panels (panes, their sizes and the enlarged pair), 8 the names in the views, 16 the keys, and 32 where the press was the one back to the stored layout. The sum is 0 where the window only wrote its record again and the same arrangement stands, as after a step of the layout: such a row proves no arrangement and takes none away. The journal cannot say it. It stores a dragged panel, another colour and the way back in the same way, with packed data that this judge does not read. The program of 31 December 2026 does not write the field yet, and without it M2.1 and M2.5 stay unprovable, which the answer says under `missing`. As in run 1, the journal's layout record is what is compared across the restart. That the window laid it out again is not in the record.

A rollback consumes one press per gesture. Only its final landed head goes to the display. A recording's use count follows its digest across undo and redo of its save, even though the macro's version changes.

### M3 and M4

`m1::m3` and `m1::m4` take the checked inputs of `m1::judge` through the start digest and return an overall verdict and five sentences in task order. M3 also takes the fixture's `operands` with X, Z, A and B. The first five actions prepare its state. Genesis gives the solved digest. M4 starts at solved, with no prepared actions. Picture numbers span launches. Device frame keys, events and preview numbers are scoped to their launch and opening.

| Chronology fields | Writer and moment |
| --- | --- |
| `home`, `orbits` | Replay at each action gives home position by requested piece number in Full, and the orbits that the closed locks hold whole. Replay checks each held label during composition. |
| `records` | Replay at a role, phase or macro write gives the record pin and role value, phase parts or macro letters. The pin names the record, version and content digest. |
| `origin_digest`, `import` | Replay resolves the macro in the action note at its version, including inside a way. It carries the import mark (`whole`, `parts` or null) from the note and, where absent, from provenance blocks through their parts and pinned records. |
| `nothing_imported` | True where neither this action nor anything before it in the journal has an import mark or is an import by its row, and the solve is no practice copy. It proves for a word whose note knows no origin that no import is in it. |
| `work_orbit` | Only at an action that writes `solving/orbit`: the orbit that the solver works on from there, or null where an undo takes the first name back. |
| `steps`, `effect_size` on a recording | Replay at the auxiliary frame composes the surviving letters on fresh labels and counts moved slots. These fields are null on playback frames. Neither frame advances the action number. |

No new host row is needed. A successful `macro.select` marks the view. The solver's `macro.add` or `macro.replace` writes the chosen pin, including for a direct command. The judge checks the input behind these choices and the writes of roles and setups. It rebuilds the draft digest from the letters, library read and three phase reads, including absent phases, and compares it with `previews.command`. The existing whole frame, confirmation, picture match and press must belong to that preview. An epoch proves a reopening. Separate launch and exit receipts establish a program restart.

### M5 and M11

`m5::m5` and `m5::m11` take the replay output, the stream, the driver's choices, the number of prepared actions and the start's `operands`, and return the overall outcome, the sentences in task order and, for each sentence without proof, what is missing in plain words. The unit's answer repeats that under `missing`. M5 also takes the definitions that `m5::filters` reads from the solve's own objects, since the replay report leaves them out, whether the solver ended the unit, and the statement as `statements.py` read it. M11 also takes the pictures. As in M2, a layout that the window stores by itself needs no press.

| Sentence | Proof |
| --- | --- |
| M5.1 | `located` rows for Q after a press, at the place of the kernel's model, that cover Global and Local |
| M5.2 | A turn of one cell by the solver, as a turn or a word, after which the model has Q at another place. A commit by the code editor's own key names no press, and the driver's record has that key, as in the general part |
| M5.3 | An applied filter that is the second layer around cell 1 and nothing else, and `counted` rows for it that all equal the kernel's layer: pieces, stickers and places |
| M5.4 | The same definition saved before the turn and loaded after it, each by a press, and then counted at that state, shown by `filter.apply`, which takes only a count of the present state, by the window's own `filter.preview` right after the load, or by a `counted` row. The last and the first also count after the solve was closed and opened again there |
| M5.5 | The statement gives the place and the layer that the model has at the end, and a `located` row had shown that place at that state |
| M5.6 | Each action has a command of its own. No row of the kinds `view` and `query` made one, and each completed command that writes did |
| M11.1 | A `help` row for the control of the start, after a press |
| M11.2 | A step of the layout history, also its undo or redo, and `density` rows after presses whose last value is denser than the first |
| M11.3 | A `past` row of an earlier move in a confirmed frame with a live view, whose own state is the present one |
| M11.4 | No later action in the move history, and the same history, head and state at the end |

The places come from the kernel's model, which starts at solved and must reach the state digest of every action that the judge's own replay composed. With Jumble on it does not, and nothing is proven of places. "Cell 1" is the cell that the window names C1, number 0 in the kernel, and no other.

For M5.5 the table of `handoff.py --table` names its items after the facts, `place 7415` and `in the layer: yes` (or `no`), so that a table made for another fact proves nothing. The judge says both names under `missing` when it did not find them. Its answer always has the place, its name as the program writes it and the layer under `facts` (`place`, `name`, `in_layer`): `judge_runs.py` makes the table from these and judges again, and so may whoever judges a solver's unit.

These four rows carry M5.1, M5.3, M5.5, M11.1 and M11.2. In a stream of a program from before them the sentences stay unprovable.

| Kind | Fields and moment |
| --- | --- |
| `located` | The window showed the object that a press on `object.locate` found: piece `id`, place `order`, `state`, the `press` that asked, and in `look` the views that show it, bit 0 Global and bit 1 Local. A row when a view comes to show it, so at most two for a state, while the piece stays selected. None for a piece off the lattice, and none for a place that was asked for by its own name. |
| `counted` | The host completed a `filter.preview`: job `id`, digest of the canonical definition `row`, `state`, matched pieces `rows`, matched stickers `events`, and the digest of the canonical ascending list of places `last`. A count that ran without a job has its command's `id`. |
| `help` | The window opened a help card: `press`, and the digest of its topic `row`. |
| `density` | The window changed the density, also by an undo or a redo of the layout, but not when it takes up the stored layout of a solve that it opens (M11's start has one): `press`, and the places of the old and the new preset in the design system's list, `was` and `now`, 0 for the densest. |

### ES

`es::judge` takes a checked long unit: the replay report, the private rows, the matched pictures, the driver's log, and the recipes and provenance blocks of the journal (`es::made`). Run 1, also under a name with a part behind it such as `run1b`, is held against orbits 6, 21 and 22 and 60 commits. A `run10` is another run. Every other run is held against all 35 orbits, 900 commits and the time, which stays unprovable because no row has the charges for thinking and reading. The counting rules are those of `docs/progress/1.0/k2-expert-units.md`.

| Line | Failed or unprovable by the record | Rows |
| --- | --- | --- |
| 1 | No document was saved before the first action in the history of moves, or none of known name and digest | `dispatch` and `end` of `file.document.save` and `save_as`, `saved` with the name and the text that the program wrote, the driver's `press`, the log's `sealed`. In a stream without `saved`, the name that the solver typed for `save_as` in the log's `input` |
| 2 | A commit whose last picture before the press does not show its preview on the state that it changes; a press that is missing or used twice; an imported macro, another caller, or an action on what the start had, except for the return to a checkpoint that the solver saved on the solved puzzle themselves (unprovable where the start had one in that state too); 8 turns in a row of the scramble or of its inverse, in the commits that stand read as one word or in one that was taken back; 8 turns of the scramble taken back at one time, in whatever order and with whatever powers of a letter the words are written (`scramble_back`); the seed in a text that was typed (unprovable) | As for M1, asked for each commit; `import`, `origin` and `steps` of the replay |
| 3 | Too many commits; an orbit that is not exact; a result that did not stand on the screen; too few credits for the handwork | The recipe, step by step on labels; `previews.command`, which is the digest of the word with its block; the `job` in which that preview came, and its press; `handed`, `done`, `frame`, `delivery` |
| 4 | An orbit that is not right or not locked at the end; no document saved after the last commit; more than 10 inputs from a finished orbit to the first preview in the next one, or a number of them that nobody knows (unprovable) | `orbits` of the last action, the saves as in line 1, the log's `input` rows, `previews.last` against the words of the journal |

A script needs no saved document: its block, its source and its run tie it. An own macro counts by its factors, or by the pieces that it brought home where they are more, also when it was taken back. A practice copy keeps its texts apart, so what it saved has a time here and never a digest. A launch that the driver closed for a rest over unsaved text (exit code 4) has a known end.

A scripted step earns one credit when it is a single factor on an orbit and a piece comes home there for good. A step that joins many factors earns none by that rule, although its recipe does not say how many it holds. `credits` therefore gives two numbers: the steps that earned one, and all pieces that scripts brought home. Line 3 passes on the first number alone. It fails when even the second is too small, and is unprovable in between.

`lines` says what the record proves of each line. Whether the plan compares three ways, whether the tool meets T1 to T8, the other thresholds of automation and convenience, and whether the report compares the plan with what happened are for a reader. `facts.reader` lists these points with the facts for each, and `facts.commits` and `facts.documents` hold a row for each commit and each save. While they are open the verdict of the unit is Unprovable, also with four lines passed. A verdict of Passed for ES is never the judge's alone.

The count of line 4 ends at the first preview on the solve itself whose word moves pieces of an orbit that is still open and none of a finished one. A preview on a practice copy does not end it. Nor does one that moves no open orbit, or one that is a single factor on a finished orbit and moves the open ones only in passing: that is a trial of the tool or a correction. A preview in the next orbit ends the count only on a state in which the commit stood that finished the orbit, and no later one that moved a finished orbit; after an undo of that commit nobody knows whether it did. The record has a preview's word only as a digest, so what it moves is known where the journal has the same word, in an action (also in one that was taken back) or as a saved macro. Otherwise, and where a word is work on both a finished and an open orbit, nobody knows it either. Line 4 is then kept only if there are at most 10 inputs up to the first preview that is known to be in the next orbit, failed if there are more than 10 up to the first unknown one, and unprovable in between.

`facts.transitions` is the ledger of the changes from one orbit to the next, in the order in which the orbits were finished for good: 34 lines for the whole puzzle and 2 for run 1. It shows from what line 4 decided its rule of ten inputs, and changes no verdict. A line has the change's number (`change`), the `orbit` and the action that finished it (`finished_by`), the `locks` at that action, the `next` orbit and the action that named it (`named_by`), the `preview` that ended the count (its launch and ID, the driver's row of the last input before it, the locks then, the commit that took it, and under `moves` the open orbits that it moves, first those on which it is one factor), the `inputs` and the `decisions` in between, how many previews before it were `elsewhere`, the first one of which nobody knows where it belongs (`doubt`, with the inputs up to it and the reason), and the two facts that make too many inputs Unprovable and not Failed: `begun_before` and `rows_lost`. The name is the work orbit that stood at the preview, or else the orbit of the Target or of a buffer, and where none of them stands in an open orbit it is the first of `moves`. A change that did not happen, or of which nobody knows that it did, has the reason under `missing`; `inputs` is null where the change is known and the count is not. The whole ledger is null where the steps of the commits do not lead to the state at the end, or where the record does not hold together.

A commit without a preview, a direct turn, is allowed by line 2 and counted. It is handwork in line 3, and `facts.reader` names it.

The start of ES is mixed before the solver has it, with its draft cleared, and the window goes on with a mix only where the solve still has no turn. A scramble that is committed behind the start is therefore no part of the start, also after a restart of the program: it is a commit like any other, it needs its press and its picture, and all its turns are handwork. A preview on another solve, as the window makes one for the mix there, does not end the count of inputs of line 4.

## Witnesses and limits

* The product and judge share the session reader, frame checks, object and transaction decoders, JSON, SHA-256, H-08 table (`docs/progress/1.0/command-table.json`), model checks, recipe parsing and star expansion. The session reader depends on the command crate transitively. Only tests invoke the command layer.
* The H-08 table alone decides the class of an action (a commit, a workspace record or a view) and the history that it stands in, for the product and for the judge. An error in the table passes both, so the table needs a read of its own.
* Full uses the verified primitive arrays directly. The judge composes its own source-to-destination maps and serializes all 259,800 labels. It never calls the kernel's effect, derive or replay functions.
* Jumble shares exact model tables, menu and rotation decoding, cut classification, matrix arithmetic, label projection and the exit invariants. The judge advances piece poses itself, retaining hidden frames through Full turns, and independently groups and hashes them. It never calls the product pose update or state digest.
* The session reader sees genesis plus one frame at a time. A temporary index with 48 bytes for each action and for genesis lives beside the output. It holds offsets and links, never state copies. In memory stand the command and gesture IDs, the names of the records with the actions that wrote them, the places of the note lines, a few digests for each name of a recording and for each save from one, and for each exit the running hash of its word. Replay rereads earlier witnesses for inverses. A crossing reads its branch back to the last exit, a move to a line the actions on its way, and a record write only the entries of the other history that it cuts, so the work grows with the solve and not with its square.
* Each letter of a Jumble word builds the engine's state from the judge's own poses, because the product's pose update is not called. That is the largest part of the time of a solve with much Jumble, and it is the same for each letter however long the solve is.
* This checks mechanical consistency and evidence completeness within the supplied boundaries. Product admission, causal links to a driver decision or a displayed preview, task rules and expert scores remain separate.

## The stream

The program and the driver of a run write down in one private file what no journal holds: the launches, the openings, the work that began and how it ended. `evidence` reads that file against ends that were kept apart from it and against the closed journals. It prints one JSON object, writes no file and uses the exits of `replay`: 2 for a stream in a bad form, 4 for anything that a source beside the stream does not confirm. Text on stderr that begins with `unprovable:` names it. With 2 and 4 nothing is printed on stdout, so no number can be taken for "nothing happened".

### Its form

The file is UTF-8, one canonical JSON object on each line (members sorted, no blanks, as `Value::canonical` writes them), each line with its line feed. A line has at most 4,096 bytes with its end. The whole has no limit here: it is read line by line, and memory holds the work that goes on and the newest 4,096 frames. (`unit` holds every row of a short unit, whose file ends at 256 MiB; of a long one, ES and EJ, it leaves out what the window drew and the display confirmed, except what stood on the screen at an input, at a result and at a picture of the solver: `src/stream.rs`.)

The first line is the header, with exactly `format` (`c600-k2-evidence-1`), `attempt`, `build`, `fixture` and `unit`. Every later line is `{"body": BODY, "n": N, "prev": DIGEST}`: `n` counts from 1, and `prev` is the SHA-256 of the line before, without its line feed. One writer alone gives `n` and `prev`. The producer gives the body, with `at` (whole ticks of its clock, never running back within a launch), `from`, `kind`, `launch` (from 1), `seq` (from 1 for each producer in each launch, taken where the row arises and not where it is written) and these:

| `kind` | `from` | Fields | Written |
| --- | --- | --- | --- |
| `launch` | `driver` | `nonce` | First row of a launch |
| `opening` | `host` | `opening`, `genesis`, `epoch` | After a solve opened and its frame is in the journal, also when nothing follows. `opening` counts from 1 in the launch, `genesis` is the digest of the first frame, `epoch` that of the opening |
| `begin` | `host` | `work`, `id`, `opening`, `command` | `work` is `dispatch` for a command, also one that a playback sends, or `job`. `id` is taken at the admission, before anything can fail, from 1 for each kind in the launch. `opening` is 0 for work that belongs to no solve. `command` is the SHA-256 of the command's ID, or null for a job that no command caused |
| `action` | `host` | `work`, `id`, `order`, `state` | For each durable action, in the order of the journal, while its work goes on. `state` is the action's last state digest. A rollback is one command with an action for each step. Before some commands the program pauses a running time by itself. That action comes first among those of the command, also under a command that is refused then. An opening does the same when the solve was left with its time running. That pause has a command of its own and is the first action of the opening |
| `end` | `host` | `work`, `id`, `fate` | One for each `begin`: `running` (a command whose job goes on), `committed`, `completed`, `refused`, `failed`, `cancelled`, `superseded` or `unknown_outcome` |
| `closing` | `host` | `opening` | When the solve closed and all its work ended |
| `stop` | `host` | `lost` | Last row of the program, with the number of rows that it could not hand over |
| `exit` | `driver` | `code` | Last row of the launch. `unit` knows a launch that ended with 0, and with 4 (unsaved text) if the driver's log says that it closed the program for a rest or after the solver's `finish`. In ES and EJ it also knows any other code that the driver's log gives there (`end` of the class `paused` or `finished`, then `closed` with this code, or `exit` with this code, then `end`), and 4 where the row `exit` says that the solver did not ask for it (`asked`) |

The command's ID goes in as a digest because the ID of a played step holds the name of a recording. No row holds a path, a name, a text of the solver or a key.

J4 uses the driver's existing vocabulary and header. These additional host bodies require the J4 reader. The window submits through `m6h_evidence`, and through `m6h_evidence_named` what goes in as the digest of a name, to the host's own sequence and queue. The driver's choices have a separate sequence.

| Kind | Fields and transition |
| --- | --- |
| `press`, `pressed` | Window down gives `id` (performance counter tick). Release and repeat use that down. Posting a key pairs ticket `id` with the earlier `press`, possibly after its worker answered. |
| `dispatch` | Resolved dispatch `id`, command row digest `row`, synchronous `press` or ticket `events`, preview argument `previews`, cap and menu item in `look` and `decision` (piece and destination for a target). Zero means no event, ticket or preview. A row of `work.layout.set` can also hold `layout_press`, the press that changed the layout, where the window knows it, and `layout_parts`, what that changed (see M2). |
| `refused` | `work`, `id`, `press`, reason digest `command`, position changed bit `actions`. Window refusals have id zero and hash a little-endian u32 for explore (4), held document (5), post (6) or click (7). |
| `previews`, `look` | Full job completion gives `opening`, preview `id`, journal `order`, base `state`, draft digest `command`, literal digest `last`, moved slots `actions`. The window's first PreviewShown gives `previews`. |
| `handed`, `done` | Assign revision `id` to `opening` and journal `order` before adoption, including a new revision for a retry. Adoption records `id` and `state`. |
| `frame`, `delivery` | Submission and its later confirmation carry device `epoch`, surface `id`, generation `row` and sequence `frame`. Submission adds revision `order`, whole `previews`, Global 4D rotation digest `state` (SHA-256 of the 16 column-major little-endian f32 values, excluding zoom and pan), and `actions` bits 1 live and 2 live Global. Held calls submit nothing. A picture that stands is told once: later frames of the same surface, revision, preview, camera, panes, earlier state and own stages have no rows once one of them is delivered, until any other row is told. When the display passed over the last frames that have rows, the next delivered one has both of its rows, written together. |
| `past` | The host confirms a drawn reference after `delivery`, at most once for its `epoch`, `id`, `row` and `frame`. Journal `order` (zero for genesis) and its digest `state` identify the earlier pane. Live coverage still requires the frame's live bit and adopted revision. |
| `state` | The host records `opening`, `end` (0 after restoring documents, 1 before retiring the session) and `state`, SHA-256 of the concatenated, sorted lowercase hex digests of unsaved scripts using the editor's line endings. An empty set cannot prove M2. |
| `decision` | The window names cap `look` at input `press` before notifying the cap's observers. These four new kinds belong to the host stream only. |
| `rows` | The host hands a repair result to the window in `m6h_job_result`. Session job `id`, command ID digest `command`, cap `look`, base digest `state`, state and protection counters `order` and `epoch`, row count `rows`, SHA-256 of the canonical row array `last`, and `actions` (0 complete, 1 stale, 2 stopped or incomplete). A cancelled job with no value has only its existing terminal fate. |
| `events` | The window mounts the list for job `id`. The first 60 bits of the displayed tuples' SHA-256 are `row`. An initial mark sets `actions`. A bare sample has no job and cannot prove display of a session result. |
| `actions` | The window successfully stages a pick at `press` from job `id`. One-based index `row`, x, d, y, z in `look`, `order`, `decision`, `frame`, and the positive magnitude of the drop in `events`. |
| `checked` | A completed `file.log.check` job `id` read a file with the SHA-256 `last` and answered in `actions`, 1 for passed and 0 for not. |
| `saved` | The command `id` (`file.document.save` or `save_as`) wrote a document: the digest `row` of its name with the folder, as the driver's seals name it, and the SHA-256 `last` of the bytes. |
| `view` | The layout that the window shows from here on, once for the first one and once for each change: the digest `row` of its ID, and in `look` 1 if it holds the research pane, 0 if not. |
| `counted`, `located`, `help`, `density` | "M5 and M11" above says what each holds. |
| `copy` | The parent launch starts a practice-copy process with derived launch `id` (`(parent << 32) \| k`). Copy rows share the same pipe in whole-row writes `<= 4096` bytes, keep their own `seq`, openings and works apart from the solve, and require both an `opening` and a `stop` with matching summary in `ends.launches[*].copies`. |
| `outcome` | Every `copy` needs one end from its parent before the parent's `stop`. Where nobody tells it, as in a stream that is older than this row, it stays open: the unit is unprovable or fails, and never passes (below). A refused copy has no rows and code 0. A completed or cancelled copy has code 0 or 4 if the program kept unsaved text. A failed copy has code 5 if it did not open, otherwise its exit code. A failure, an unknown outcome or a code that disagrees with the fate leaves the end unproved. |
| `ropen` | A research session starts with research opening `opening` (counting from 1 per launch, apart from solve openings) and `epoch` (`0` new, `1` reopen), so M9 sessions stay separate from solves. |
| `rclose` | Research opening `opening` closed after all its research jobs ended; an unclosed research session at `stop` fails completeness. |
| `rbegin` | A research job `id` (from 1 per launch, counted in `works.research`) starts inside `opening` for row/operation digest `row` and optional command digest `command`, before work finishes. |
| `rfile` | A completed research job `id` in `opening` binds file `order` (`0` manifest or certificate, `1..` members or inputs) by stored SHA-256 `state` and byte length `actions` from the worker's existing grant/report digests, so a judge can tie a scored run to imported files without re-hashing on the frame thread. |
| `rend` | Research job `id` in `opening` ends once with `fate`, research-data digest `state`, primary run/manifest/file digest `last` (zero if absent; for `research.open` the digest of the first frame of the session's journal, which tells one session from another, and zero from an earlier program), small closed code or count `order` (verdict `1=pass 2=fail 3=not_applicable`, reproduction `1=same 2=not_run 3=refused`, or row count; for `research.archive.import` the number of members that are missing, which an earlier program gave as `0` and no rule reads; `0` if none or non-completed), and `actions` (file/check/ready count or check index). |
| `rread` | The window reads a research receipt for job `id` in `opening`: row digest `row`, current research digest `state`, primary digest `last`, D2 state `look` (`0=current 1=empty 2=loading 3=busy 4=stale 5=error`), and this receipt's own `order` and `actions` so an earlier run's verdict is never told for a later one. |
| `overlay` | What is in force of the solver's customisations from here on: once at each start with what was found, before anything is laid, and then whenever it changes. `state` is the digest of the effective settings, zero while the program's own stand and nothing was laid over them. `last` is the SHA-256 of the file `overlay.json` that they were laid from, zero without one. `look` says how the file was found (`0` none, `1` used, `2` damaged and set aside, `3` unreadable, `4` safe mode, which reads none), and `rows` counts its entries that are not in force. A change that the solver asked for and did not confirm, and a file that cannot be read any more, change nothing in force and have no row. |
| `rrefused` | A synchronous research call was refused in `opening` (`0` if none) for operation digest `row` and error-code digest `command`, so refusals are recorded without losing the stream or leaking paths. |

For a repair request the host's `dispatch` holds the cap and its presence bit in `look` and `decision`. A preview dispatch sets `decision` for a repair draft. A menu word's `previews` counts turns in `actions`. An exit refusal uses the existing dispatch, refusal and terminal fate. Its position comparison includes the revision, journal order and both histories.

`m1::m7` and `m1::m8` take the same checked inputs as `m1::judge` through the start digest. They return the overall outcome and the sentences in task order. The same stream, input, adoption and whole-preview checks apply. Frames submitted outside the opening do not belong to it, even when confirmation crosses an opening boundary. A history change between camera looks leaves the gesture unprovable unless the camera row itself wrote it. An arrangement that the window stored there with its own mark is no such change. M8's word can be taken back and put back more than once, if each way moves all of it and it stands at the end.

M7 uses the replay's exact off-lattice flag and checked exit projection. M8 starts after three prepared actions. It rebuilds the pinned state from checked matrices, verifies the state digest and re-enumerates the requested list once in kernel order, without a budget or ranking. The kernel takes the state, menu and cap. Protection is bound by its revision and checked on the word by replay. The comparison uses the length and full ordered digest. Two independent all-cap rim summaries give grip N before and after the word. This work runs in the judge only. A mounted list and a matched delivery still require an independent picture match. A host-only test cannot prove window wiring or pixel content.

### M9

`m9::judge` takes the replay output, the checked stream and choice bodies, the start facts with the files that the brief names, the folders of the research sessions and the statement that `handoff.py` read. No picture decides a sentence of it. In task order:

1. Imports that completed before the run in the same research session have a row for the named manifest (`order` 0) and for each claim file, by digest. The run's own object lists the files that it took. R01 is the certificate of one of its checks, and an input with the name of a claim file has the digest of that file. The run is bound to the import by its certificate, which is the file of R01 itself. So it need not read another claim file.
2. The report in the run's object has the verdict `pass`, and the run's row agrees. A completed `research.check.report` of that run has a `rread` of a current answer.
3. A completed `research.run.reproduce` of that run after it has the answer `same` in its object and in its row.
4. Each research session closed before the solver's last decision, and the solve was open then. After the prepared actions the solve holds only the window's layout and its running time, and no preview came after the first research opening. A session that stays open is left if the last `view` row before that decision shows a layout without the research pane. The sentence fails if that layout holds the pane, and is unprovable without such a row.
5. The item `verdict` of the statement says `pass`, as the run's report does. The table for `handoff.py --table` has the item `{"name": "verdict", "kind": "status", "expected": "pass"}`. It names no claim, because the solver may name R01 in another sentence than the verdict. A statement with two such items leaves the line open.

With several runs of R01 the one that comes furthest counts. Rows and objects that contradict each other fail the unit. A missing object is unprovable.

`unit` checks the other actions of the solve for M9 as for a task without a judge. A commit needs a press of its own. A layout that the window stored uses no press up. If it names none, the window must have heard an input of the solver before it in the same launch, or there was no input at all yet. Otherwise the unit is unprovable.

`evidence` follows a research session as it does a solve: `ropen` with the end of `research.open` takes the opening from the journal of the session, and the end of `research.check.run`, `research.run.reproduce`, `research.claim.make` and `research.claim.edit` takes the action. The end of a claim names no record in `last`, which stays zeros, and the action has to be that of a claim. `ropen` does not name the session, but the end of `research.open` does, by its `last`. In a stream of an earlier program, which gave zeros there, two sessions that could be the one are unprovable. `unit` replays no research session, because it has no turns.

### M6 and M10

`m6::m6` and `m6::m10` take the checked inputs of `m1::judge` through the start digest and `m6::Kept`, which `m6::kept` reads from the closed world, the folder of the start and the driver's log. They return the overall outcome and six sentences in task order. M6 starts after three prepared actions, M10 after one. Every file is checked against its seal first. The folder of the start counts only where it has the `files_digest` of its facts.

| Task and sentence | What decides it |
| --- | --- |
| M6 1 | The completed `session.practice`, the `copy` row and the copy's own `opening`, with the genesis of a journal that is not the main solve's and whose profile is `solving` |
| M6 2 | The source begins with `edition "6cs-1"`, and the driver typed each of its lines. Of a source that was mended, the copy's `workspace-record.json` has to say `own`, and nothing may have been pasted |
| M6 3 | The program runs an entry only from text that it has just compiled without a finding, by its digest. The sealed file in `files/` has that digest, and it was closed and opened after its last save |
| M6 4 | The `previews` row inside the completed job of `tool.<module>.<entry>`, and the block in the copy's `handed` that it was made for: author `own`, the entry and the digest of the source. A word gets a new line there when its maker changes. The preview's `command` is the digest of the letters with the block, so it names the one |
| M6 5 | One word of two steps with the literal of that preview, which the solver had on the screen and pressed for |
| M6 6 | The main journal ends at the start digest, and after the prepared entries it has none but those of the layout history. Those do not count, as in `left()` of `beside.py`: the solver opens the editor in the original, which moves its panes, and the window stores that |
| M10 1 | A completed `file.log.export`, and a log outside the solve's folder that is none of the start's and whose moves reach the start digest on the judge's own arrays |
| M10 2 | A `checked` row for the damaged log with 0. The judge shows itself that the two logs differ in nothing but the saved state. In a stream without the row the sentence stays unprovable. Its fields: `id` the job of `file.log.check`, `last` the SHA-256 of the checked bytes, `actions` 1 for passed and 0 for not |
| M10 3 | The journal's `request` of the import is made again from the file's name, its SHA-256 and the confirmation. A check was completed before it in the same launch, and a checkpoint that reaches the state before the import, without an import of its own, is in `saves` |
| M10 4 | `preferences` of `workspace.json` equal those of the start. Each `state` row holds the digest of the start's unsaved scripts, or those scripts stand in the session log that was kept at last |
| M10 5 | Undo and redo of the import, pressed for in a later launch, back to the start digest and forth to the log's state |
| M10 6 | No import that ended without a commit wrote an action, and every step after the first completed check was asked for |

The program writes no note for the two actions that prepare a practice copy, and `replay` refuses an action without one. `m6` therefore replays the copies of M6 itself and lets only the actions before the first `command_epoch` go without an origin. The common checks hold in every copy, also in one that was given up: no imported macro, and no action that takes back a prepared one. Of several copies the one that proves most sentences counts, and among equals one whose own checks hold. A copy's pictures are matched against the rows of the copy that was open then. Its journal prefix at a picture follows from its `action` rows, because the driver counts the frames of the main journal only.

### The checked inputs

`m1::judge` takes the replay output, validated stream and choice bodies, and independently matched pictures with journal prefix lengths counted in frames. Supply the checked start digest only after the external checks in its contract. An absent or ambiguous picture match leaves the unit unprovable. The last flag requires coverage even for a head superseded before adoption.

The reader requires each adoption, confirmation and posted key to have its earlier cause in the same launch. M1 matches the replay epoch to one opening. An ambiguous opening, unknown input outcome or outstanding final presentation leaves the unit unprovable. A later confirmed live head can prove that a head was skipped. Global can turn at any point after the first look and must finish at home. Its drag and Reset view write no journal action. A separate draft press while the view stands still can write one.

## Drill a closed unit

Build both binaries with `cargo build --offline -j2 -p c600-k2-judge --bins` in the Rust workspace. Use the same start facts, private record and picture handoff as for the untouched verdict. For M5 use the final handoff with its statement table. Run from the directory of the binaries.

```text
c600-k2-drill UNIT --start START.json --expect Passed --handoff HANDOFF.json --other OTHER_RECORD_DIR
```

`--world DIR` and `--record DIR` override the locations in `unit.json`. The other record directory holds another unit's stream and choices. Without it the drill names the exchange as not run. Give `--expect` the actual verdict. Each `--shard k/n` starts at case k and takes every nth case. Repeat the command to resume. A new empty `--progress DIR` outside the inputs starts afresh. The default is the temporary directory. The progress file records only the numbers of right answers and is keyed by both binaries, all input bytes and the shard.

Each case changes a private scratch copy and restores the affected files. The drill checks the verdict file and exit code, demands a reason on failure and stops a child after ten minutes. A repeated judgment and reversed file creation order must agree before any case runs. A unit that is open or failed already can answer a change as it answers without it, and then nobody knows whether the judge saw the change. The drill names such a case as untold and does not count it as right. For a full proof give it a unit whose general checks passed. The exit is 0 if every case of the shard was run and answered right, 1 for a wrong answer, 3 if none was wrong and some were untold or not run, and 2 if the drill itself could not work. Keep the scratch area private even after a forced interruption.

| Change | Required result |
| --- | --- |
| Broken chain, sealed file, frame, start, handoff or foreign pair | Failed or Unprovable in the general checks |
| Unsealed M9 research payload removed, M10 starting files lost | Unprovable on the dependent line |
| Unknown private row or missing copy outcome | Unprovable in the general checks |
| Clock goes backwards | Failed in the general checks |
| A help on another control, in M11 | Line 1 failed if no help was told before. Otherwise the same as untouched |
| Extra launch, pause and resume, refusal, tooltip, theme, unknown public annotation or identical bytes | The same unit, task, end, general verdict, task verdict and lines |
| M1 motion alone, missing or incorrect M5 or M9 statement | M1 unprovable, line 5 unprovable or line 5 failed respectively |

The reading of a unit goes on behind a gap, so that no fault hides there that the record proves without it. There are two kinds. Where something is missing or cannot be read, such as a lost row, an unknown kind of row or a file, a task's judge could take that for a fault of the solver. Only a contradiction in what is there counts then: a replay that differs, an imported macro, an imported log in any task but M10, an action on what the start had, a refused action that changed something, and in M5, M9, M11 and EJ a commit without a press or with that of another one. Where the record is whole and leaves one thing open, the task's judge reads on and its lines stand, and the unit can fail but never pass. These are a result that nobody confirmed on the screen, another customisation file than the driver saw, an end or an input whose outcome nobody knows, a practice copy that told its last row and of whose end nobody told, and a press that the driver did not put in. In both kinds `general` is Unprovable and `missing` begins with the gap.

A practice copy that the program closed with itself has a known end where the program says so (`outcome` with `cancelled`, and the code 0, or 4 over unsaved text). It holds nothing back, and the unit passes or fails by what the copy did. Run 1's program did not say it yet. The copy's own rows up to `stop`, its journal under its seal and its counts still tell all that it did, so a condition that they show unmet is failed. What nobody can tell is whether its process ended by itself, was closed with the program or died behind its last row, and a copy that died is no known end. So the same unit with every condition met stays unprovable. A copy without its last row can have done more than its rows tell, and only a contradiction counts there.

Every unit checks that each later start of the driver names the unit, the program and the channel of the first one. It checks that each new mechanical commit reached a confirmed live frame before the next commit. A live frame that was drawn and not confirmed in time leaves that open, since the display can pass a frame over. A result for which none was drawn was not on the screen, and line 3 of ES fails. A sealed null origin preserves the replay and independent input checks. It leaves a claim of a particular source open: in M2 to M4 a note that knows neither an origin nor an import does not say that the solver made the macro, the word or the choice here, and its line is unprovable. The row of a turn needs no note, since its press gives the turn itself. For M2 the window can add one unsigned `layout_press` to the `work.layout.set` dispatch. Carry the host press ID from the input that actually changed the layout until it is stored. Write zero for an automatic change, or nothing where the input is not known, as the window does. Without the field the old timing inference remains. There the text that was typed before the click counts as an input of its own, and any later input leaves the storage unproved.

The state at the end of a unit is that of the line on which the solver is, also where they only tried that line and another one stands. The program holds it so: a reopened solve replays every action (`CommandLayer::open_inner` in `c600-command/src/layer.rs`), a move to a line sets the head (`plan_branch` in `layer/branches.rs`), and `session.branch.take` changes only which line stands (`SolveTree::take` in `tree.rs`), so the solve stands where its last action left it. Hence a solver who finishes on a line that they never took over has finished, and one who finishes on a line and then goes to another one has not. What was done on the lines that they left was made all the same: in ES its commits, its handwork and its previews count as those that were taken back do. A move to a step before or beside the end of the prepared actions takes back what the start had.

The window mixes a new solve by itself, in the frames after the press that made it. The three commands of that mix (`session.scramble` or `jumble.scramble`, `operation.preview`, `operation.execute` or `jumble.word.commit`) therefore name no press and no ticket, and EJ does not take such a mix for the solver's turn. A mix whose commit names a press is the solver's. A restart of the program can cut the mix behind its draw. The solver then has it go on by one press, and the window makes the preview and the commit in the next launch, again without a press in their rows. That is the same mix if the draw is the step before the commit and named no press either, and if the preview came in the commit's own opening. The files of the closed world are compared with their seals part by part, so their size is no fault: the events of a long unit are longer than the reader's limit for one text.

When a synthetic change rechains the closing row, the drill updates matching EJ handoff links in its copy only if the sealed files are unchanged. It cannot establish what a person understood from an image, which unsaved editor bytes ran, or how long a person would have spent thinking. ES reports driver time separately. The input count from “what next” requires an explicit driver marker and a confirmed preview.

### The ends

One JSON object of at most 1 MiB, kept apart from the stream while the run goes on. Making it from the stream afterwards defeats every check.

| Field | Source |
| --- | --- |
| `format` | `c600-k2-ends-1` |
| `header` | The header that the driver gave the run |
| `launches` | The driver's own list, one object for each launch, also one that failed: `nonce`; `exit`, the code that the driver saw; `rows` and `last`, the `n` and the line digest of its last row, taken when the launch ended; `producers`, for `driver` and `host` how many rows each gave (`rows`) and the SHA-256 of the canonical body of its last one (`last`); `works`, for `dispatch` and `job` how many began, read from the counter at the admission and not from the rows; `overlay`, the SHA-256 of the customisation file `overlay.json` as the driver read it just before the start, null when there was none |
| `solves` | For every folder of a solve in the world after the run, practice included, the object that `replay` takes, with `start`: how many frames the journal had before the run, 0 for a solve that the run made. At most 64, in the order of the folders on the command line |

A count in `works` may be null when nothing counted that work. The answer then has null for it and names it in `unprovable`. Leaving the field out is a fault.

### The answer

`launches`, `solves` (for each its `genesis`, its `openings` and its `actions` in the run), `works` (for each kind `began` and `said`), `customisations` (every row of the kind `overlay` in its order, with its `launch`) and `unprovable`. Everything but `said` is confirmed beside the stream, and of `customisations` the first row of each launch, which says what was found, and the first one that says what was laid of it: the file of both is the one that the driver saw. A later one, and one of a practice copy, is the program's own word. A launch that opened a solve or a research session before it said which customisations it laid, or that it lays none in safe mode, or whose driver did not look at the file, is named in `unprovable` as `customisations.<launch>`. `unprovable` always names two things that no source shows:

* `works.said`: how work ended that left nothing in a journal. That a job failed, and did not only say so, is the program's own word.
* `openings.order`: which of two solves was opened first. Each journal shows only its own openings.

For ES alone the reader bears one loss: the last rows of a launch behind the completed `app.exit`. The journal must then have exactly one action there, `session.timer.stop` with the command `pause/<epoch>/<order>/timer`, no recipe and the same state before and after, and `stop` must count the rows that are missing. `unprovable` names it as `rows.<launch>`, and the verdict has it in `facts.gaps` with the number of rows and of commands without one. `evidence` on the command line and every other task refuse this loss like any other.

ES and EJ go on after a launch whose end nobody saw: the driver died, or the program did. The ends then have null for its `exit`, its `works` or both, and no rows of the program (`rows` 0, `last` empty). Only the list `unseen` in the last `kept` row of the driver's log explains that, by the number of the launch. The program may then lack its last rows, and the last input of that launch its receipt (`pressed`). Nothing else changes: each row before that is held against the journals and the numbers of its writer, an action or an opening without its row stays unprovable, and so does a commit without its confirmed picture or the receipt of its input. These stay unprovable too: a null that `unseen` does not name, a name of a launch that lacks nothing, a launch that the driver mended (`mended`) and that is not named at the end, a start of the program in the driver's log that no launch belongs to, and an input without a receipt anywhere else. The lost rows can have told of a save or a preview, so what would be a fault for the lack of one is unprovable there: in ES a plan, a report and the inputs to the next preview, in EJ the plan, the view and the rule of a counterexample. In EJ the files that the driver found after that launch can settle it. The answer names the launches in `unseen`, and ES also in `facts.gaps`.

The reader confirms in both directions. Each opening and each action of the journals has its row, in the journal's order, from the command that the journal names, and each such row has its frame. A stream that was cut after a whole row, a launch without its last rows, a folder in the place of another and a job that no row tells of are unprovable. Work that began before its counter, and work that neither counter nor journal shows, stays invisible: a file cannot show what no source knew.

The reader keeps the ends, one frame per journal, at most 4,096 concurrent pieces of work and the launch's input and presentation keys. Its first pass identifies journal orders named by `past`. Its second retains their state digests for comparison when the pane is confirmed.

## Left for stage 3

None of these lets a unit pass wrongly.

- `src/unit.rs`, `evaluate`: a start of the program without a launch is told for ES and EJ alone. Every opening of a journal needs its row all the same. Repair: ask it of the short units too (`!long ||`).
- `src/m1.rs`, `opening`: M1, M7 and M8 stay unprovable if their steps stand on both sides of a closed and opened solve, which their texts do not ask for. Repair: read each opening by itself, as `m1::library` does.
- `src/m1.rs`, `LATE`: a key that the window heard more than a second after the driver put it in is nobody's. Repair: measure it again in the rehearsal of run 2.
- `src/unit.rs`, `general_commits`: what a playback stores by itself has no `dispatch` row, so an arrangement that one brings back leaves M5, M9, M11 and EJ unprovable. Repair: the host writes that row with the press of the playback.
- `src/lines.rs`: one way between two lines has no limit of its own. Repair: the program's limit of 3,000,000 turns.
- `src/model.rs`, `root`: the judge's own files are checked at the start and read again later. One that goes away in between leaves a unit unprovable (4) in place of 65, never failed. Repair: keep the fault, and let `unit` and `replay` take their file back and end with 65.

## Reproducing the workloads

From the repository root in PowerShell, choose a fresh directory for `K2_MEASURE_DIR`. The ignored test creates real sessions separately from the measured replay processes.

```powershell
$target = Join-Path ([System.IO.Path]::GetTempPath()) 'astra-judge-a'
$env:K2_MEASURE_DIR = Join-Path $target 'measure'
cargo build --release -j 2 --offline --manifest-path rust/Cargo.toml --target-dir $target -p c600-k2-judge
cargo test --release -j 2 --offline --manifest-path rust/Cargo.toml --target-dir $target -p c600-k2-judge --test replay release_inputs -- --ignored
foreach ($name in 'turns','words','literal') {
    $copy = Join-Path $env:K2_MEASURE_DIR $name
    & "$target/release/c600-k2-judge.exe" replay $copy --expect "$copy.json" --out "$copy-out.json"
}
```

The cases are 1,000 direct turns, 900 separate 500-letter words and a single 100,000-letter word at the literal word limit. Measure process start through exit, peak working set and report bytes independently for each.

`release_long` makes one long solve with macros, typed words, single turns, notes, both histories, reopenings and episodes of Jumble. `K2_STRETCHES` is its number of stretches of 17 actions, and an episode of 12 follows each `K2_EPISODES` of them.

```powershell
$env:K2_STRETCHES = 50; $env:K2_EPISODES = 1
cargo test --release -j 2 --offline --manifest-path rust/Cargo.toml --target-dir $target -p c600-k2-judge --test replay release_long -- --ignored
```

Measured on 25 December 2026, headless, on a machine that was busy with other builds, so the processor time says more than the time on the clock:

| Actions | Episodes of Jumble | Processor time | Peak memory | Index | Report |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 752 | 25 | 61 s | 315 MB | 30 kB | 0.7 MB |
| 1,502 | 50 | 130 s | 315 MB | 60 kB | 1.4 MB |
| 3,600 | 0 | 29 s | 206 MB | 144 kB | 3.0 MB |
| 5,579 | 15 | 88 s | 318 MB | 223 kB | 4.8 MB |

The first two rows were made by an earlier form of the workload with the same kinds of action, in which each stretch had its episode. The last solve was stopped after about 13 minutes and closed at its last whole action.
