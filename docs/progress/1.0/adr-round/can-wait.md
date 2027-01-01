# ADR round: what can wait

Points from the reads of the engine halves before their join and from the joins. None of them loses work, gives a wrong result, crashes, lets the program choose a solving step or stands in the way of solver run 2. By the owner's rule of the night of 31 December 2026, as the integrator passed it on, they are repaired together in stage 3, and nobody works on them one by one before that. A heading names the commit that was read.

## P5-H, part 4 (`5438e195`, `14d169b0`)

- `rust/c600-command/src/layer/filter_eval.rs`, `situation()`: it works out the protected places for every filter, also for one that never reads `protected`. With a closed layer that is a walk over all 259,800 slots for each input. The cost is not measured.
- `renderer/bridge/host/src/lib.rs`, `black`: it wants every live and reference pane in the last frame's seats. When another pane is added or moved while a preview is replaced, the preview's view is left out of that one frame.
- `rust/c600-command/src/layer/kept.rs`, the reading of a lock record: orbits, places and pieces are not checked against their ranges. A damaged record that still parses, with an orbit of 35 or more, would panic in `of_whole_orbits` and not hold everything. The rows cannot write such a record.
- `rust/c600-command/src/layer/locks.rs`, `judge_word`: the whole list of letters is made before the first question whether to stop.

## P4-H (`b0a9be90`)

- `renderer/bridge/host/src/results.rs`: a take of the tool alone has the outcome "no effect", since no position changes. Whoever draws the sheet takes the tool from `tool` and the status, not from the outcome. For the window package.
- `rust/c600-command/src/layer/plan.rs`, `solve_plan`: each reading walks all pieces for the shares of the locks. It matters only if the window reads it often.
- `rust/c600-command/tests/plan.rs` needs debug assertions or the feature `test-hooks`, as other test files do. A release test of the whole package without the feature does not compile it.

## P3-H (`53077ca4`)

- `rust/c600-command/src/layer/history.rs`: each entry of a page asks for its way through the tree, so an old page of a long solve costs entries times distance, and a practice copy makes its start anew for each entry. Not measured.
- `rust/c600-session/src/persist/backup.rs`, `way()`: the ways between steps count toward `archive_replay` (100,000,000). Very many long ways back and forth could make a backup refuse.

Its second half (`f043764f`):

- `rust/c600-command/src/layer/solve_record.rs`: on another line, the record of a solve counts the line that stands up to its stored head, with the turns that the solver took back there. After A, B, C, an undo of C and a new line at B, C counts again; if C had finished the solve, the record can show it as finished. The header says "up to its end", so it may be meant. **For the owner to look at.**
- `rust/c600-command/src/layer/stretches.rs`, `recordings` and `playable`: all stretches are built anew for each name, and each step of a playback walks the whole stretch again. It costs the square of their number.
- A "step back" on the word that a return to a mark committed gives a step that neither a stretch nor the counts include. Suspicion only: a recording across it might be played without those turns.
- `rust/c600-session/src/documents/lines.rs`: a Jumble scramble is not taken as the beginning of a solve there, and the command layer takes it as one. It matters only if such a history can give a log, which it cannot today.
- After the repair here (`b5d43bf7`): a journal of a build with P3-H's second half before the repair, in which a recording ends with a turn that was taken back whole, is refused at its opening. This session knows of no such solve. A log import that was stepped back to no turn is walked past as well; no test covers that.
- An earlier recording that is literally named `stretch/<n>` would hide the stretch n.
- A journal that a build with P3-H's first half only has written: the repaired redo rule changes which line stands after "go, turn, undo, undo, redo, redo", so a line that was taken, hidden or named after that could be refused at the opening. Suspicion only, and this session knows of no solve that was made with such a build.

## P7-H2, second part (`02f246f3`)

- `renderer/bridge/host/src/programs/lines.rs` and `overlay/copies/packages.rs`: a text of which the program knows nothing (its record cannot be read, or two different copies were typed into one document) is refused with the words "another author wrote it", and neither the sheet nor a consent can settle it.
- `overlay/copies/packages.rs`, `look`: a package may take the name of an own module whose versions were all removed, and then stands as its newest version.
- `overlay/copies/packages.rs`, `Permits::text`: a consent that was taken back stops also an own version with the same text. The save keeps the two apart, so it takes the solver's own module first and the same text from somebody else after it.
- `renderer/bridge/host/src/programs.rs`, `follow`: a consent that is taken back in another window of the program does not end a run that is already going here.
- `renderer/bridge/host/src/overlay/copies.rs`, `Overlay::known`: the first lay reads the whole library on the frame's thread, and a reading that failed stays until the next `list`.
- `rust/c600-overlay/src/own.rs`, `room_for`: each save counts toward 512 files. The refusal says what to remove.
- `renderer/bridge/host/src/services.rs`, `script_of`: a script cell of an own notebook that was typed, saved and never run is refused as another author's after a restart, and there is no sheet for it. The cells of a notebook of somebody else have no sheet either. **It blocks as soon as cells run.**
- Stages that ship (`fourth.6cs` of P13, the examples) count as another author's until the host is told of their text (`m6h_program_text` before `m6h_own_stage_check`) or knows their digests. P7's author makes the second. P13's own test types its text, so it stays green and hides this. The gate must not be loosened for it.
- Scripts that are opened from files are refused until the window has the sheet of the consent.
- A script that was written in a practice copy asks for one consent in the solver's own solve.
- After the repair here (`c7152b98`): where the solver has a text as their own and the same text came from somebody else too, the list may still offer a consent for the second. An own text needs none; one that is given and taken back stops both (the point above).

Its newest commit (`073cea74`), which lets a text of another author draw after the consent where it reads nothing of the state:

- A drawing that is on the screen stays after the consent was taken back, or after its file changed, until its row is pressed again or the drawing is cleared (`overlay/copies.rs:483` only recalls the permit).
- **For the owner:** such a drawing may name pieces, and the host marks where they stand now (`own_views.rs:306`). The text itself learns nothing of it, and OV-5 as it is worded allows it.
- The sheet does not say that an entry which draws and also returns a value is refused when it is pressed. The solver's own scripts behave alike.
- The comment at `draw` in `programs.rs` says that no drawing begins without a consent. A solver's own text in a practice copy needs none, and that is right.

## P7-H3 (`07df0279`), as its reader has it

- 64 pictures that wait may hold 1 GB.
- Two windows over one notebook: read, not tried.

Its other two points (no limit to the size of a file that is opened; a picture refused while the drive is gone) are repaired in `0977948c` and `eb68a2ae`.

## P7, the notebooks in the log (`8db32b9c`, `0977948c`, `eb68a2ae`)

- `documents/travel.rs`, `arrive`: a notebook that the solve has already is skipped with its pictures, so the solver's own log cannot bring lost pictures back. Smallest repair: keep the pictures of such notebooks too.
- `documents/backup.rs`: a notebook that is in the box and not open is neither in the backup nor named in its message. Smallest repair: name it.
- `rust/c600-log/src/notebooks.rs`, `read`: no limit to the number of notebooks, so a strange log of 64 MB could open very many documents. Smallest repair: a fixed count.
- The same file, `put`: a log within a few bytes of its limit could fail to be saved when the sentence about left-out notebooks is added. Smallest repair: take the room as 0 and check what is written at the end.
- `rust/c600-session/src/documents.rs`, `most`: a script above 8 MB can be saved and not opened again. Smallest repair: refuse it when it is saved.
- `documents/links.rs`, `present`: if another program lets a file grow above its limit, "keep my text" fails too and only Save As is left. Smallest repair: take the solver's text by the digest alone.

## Long solves, W16 and W17 (`03039f91`)

- A new solve, a practice copy and a rescued solve get no mark, because their disk cannot tell (`fresh.rs:810`), so their takeover still reads the whole journal. The author names further places where the window's thread does work that grows with the solve, in the message of `031fffdd`.
- `rust/c600-command/src/tree.rs`, `counts`: a record of a solve builds three maps over all steps of the line, also where the solve has one line only and nothing can have been tried beside it. About 370 bytes an action, and a few milliseconds at 5,000 actions, on the frame's thread.
- `renderer/bridge/host/src/films.rs`, `Job::build`: a record that is stopped while it compares the journal might say "could not be read" instead of "stopped". Suspicion only.

## Two rules for one question (`docs/progress/1.0/adr-round/reads/joins.md`)

They agree wherever the program asks them today.

- **In which solve is a step?** `layer/completion.rs`, `solve_at`, goes by the turnovers on the line, and `tree.rs`, `solve_of`, by the tree. They differ for a step of a solve that only a redo could reach. It would become a fault if going into another solve were ever allowed.
- **Which orbits are held whole?** `layer/lock_rows.rs`, `shares()`, says `whole` also where layers hold every piece of an orbit one by one. `layer/locks.rs`, `whole_orbits()`, lists only orbits that a lock names. What is held is the same.
- **Where does a practice copy begin?** `past_the_start` in the host's `lifecycle.rs` compares the numbers of actions, and `layer/branches.rs` has a rule of its own.

## The limits of the language's reader and checker (`c7152b98`, `1f3f7f32`)

- **A text that was written for it can still let the checker run out of memory**, and the program ends. The plain ways are closed, and the second look names three that are not (read in the code, not tried):
  - `rust/c600-check/src/stage.rs`, the types of a stage: each line `let a2 = record { x = a1, y = a1 };` doubles the type, and nothing counts there. A package with a stage is refused before that, so it takes a file that the solver opens in the editor.
  - `rust/c600-check/src/lib.rs`, `binding_conflict`: it writes a large argument into each place of a parameter's type before the count of `c600-check` is asked.
  - The same file, `Val::callable`: what a function value may call is copied with the value and is not counted.

  All of it is older than the round, and only an invented text reaches it, so it waits by the owner's rule. It has been the same kind of fault several times, so no further limit should be added one by one. **The remedy is one structure:** a text that is not the solver's own is checked in a process of its own with a cap on its memory, and what ends there is refused in words.
- The syntax `6cs-1` is frozen and has limits now (see `joined.md`). An own script from before that goes beyond one of them is refused. None is known.
- The limit on types counts types and not bytes, and it begins anew with each function.

From the read of `3411c112`, which mended two of these limits:

- `rust/c600-syntax/tests/depth.rs`: no case joins 400 `let` lines, 47 calls and a type of 78 levels on a stack of 1 MiB. By the measured parts it fits. CI runs this file only in a debug build, where the stack is not as tight: one run with `--release` in the full tier would show it.

## R0, part 3 and its points on the logs

- `renderer/bridge/host/src/overlay.rs`, `inspect`: it returns early while the journal is recovered and does not take the keys in force away, so an export or a check of a key set in that moment might still see the keys of before. Not traced to a case that reaches it.
- `docs/progress/1.0` command table: `file.keymap.export` and `.check` stand there as no job and on no lane, and the code runs them as jobs on the exclusive lane, as the other small file rows.
- `rust/c600-session/src/documents.rs`: a solve of which no log can be made leaves the log of an earlier save at its place when it is left. The answer says so (`no_log`), and the file itself does not.

## The rescue line (`1767d610`) and P13's Rust half (`5cf9c36a`)

First, two that somebody will meet:

- `renderer/shell/project/Shell.Acts.cs`, `Told` and `Refused`: an undo that would leave the solve is refused until the solver agrees, and the window shows this refusal only as a line in its log and has no way to send the yes. So Ctrl+Z at the start of a solve seems to do nothing, and an undo over a new solve's start is not possible from the window. Nothing is lost. For the window package.
- `renderer/bridge/host/src/readings/fourth.rs` counts by the middle of a cell, as its brief decides, and the picture bends each corner over 0.25. At an early stop 2 cells are counted and 20 move. The window's line must not say that the others stand still.

The others:

- `rust/c600-session/src/command_store.rs`, `newer`: a new member or value in a known kind of action is called damaged and not newer, so a rescue is offered, and its copy has none of the newer steps. The original stays whole. The rule that avoids it: whoever adds to an action gives it a kind of its own, as the locks did.
- `command_store/whole.rs`, `behind`: a newer record behind the last step is left out of the copy, while the sentence says that no step after it is lost; a lost state of a playback is not named, only recordings are.
- `command_store/whole.rs`, `says`: after a record that does not read, later steps that do read are told as steps that do not.
- `command_store/whole.rs`, `whole`: a note of an action that the undo at an opening took back could count as lost. Not traced to a case.
- `lifecycle.rs` of the host, `prepare`: a rescued first solve counts as one with an earlier solve behind it. With Jumble on, an undo over its two first steps is refused as "no recovery point", which the original allowed.
- `lifecycle/rescue.rs`, `replay`: every refusal that only a recovery can lift is told as a full disk. `texts` and `files`: a saved text that does not read is left out of the copy, and the sentence does not name it. `free_place`: a yes given twice makes two copies, and nothing is written over.
- `lifecycle.rs`, `copied_objects`: one object that cannot be read ends the whole rescue, also when no whole step needs it.
- `solves.rs`, `damage`: an error of reading other than a full disk is told as damage, though the journal may not have been read to its end. `look` reads up to 64 MB of journals again for each page.
- `rust/c600-command/src/layer/documents.rs`, `end_document_jobs`: an export whose end was not known when its session closed stays so, though its file is there whole.
- `rust/c600-command/src/layer/plan.rs`, `solve_plan`: a closed layer that cannot be judged stops every turn, and a tile of the plan can still say `none`.
- `rust/c600-session/src/fresh.rs`, `State::fail`: a full disk after an error that has a code already gives a sentence with two codes.
- Without a test: an undo and a redo in a rescued solve; a rescue that is refused for a record name that this version does not know.
- `readings/fourth.rs`, `read`: each call goes through all 177,120 pieces on the frame's thread, and with Jumble on the first call after a turn makes the matrices anew. Not measured.
- `readings/fourth.6cs`: the distance of the eye, 1.18, is written into the text, and nothing ties it to the one of the window.

## K2's judge (`c600-k2-judge`, hardened, with the layers of locks; P5-H up to `904f4c5c`)

- `src/unit.rs` and `src/stream.rs`, `Kept::add`: the record of a long unit has no upper bound in memory. Rows of the screen are dropped while they are read, every other row stays. A real run keeps about 27 KB for each input (1.9 GB at 60,000 inputs, by the author's figures). A record of several gigabytes of other rows, which neither our driver nor our program writes, would end the judge without an answer, never with a pass. The reader called this a fault that blocks. It stands here because only an invented file reaches it. A bound over the bytes that stay, answered as "not provable", would close it.
- `src/locks.rs`, `Layers::held`: with any lock closed, all 259,800 slots are gone through for every step of a journal. Slow for a long one.
- `src/locks.rs`, `Layers::orbits`: an orbit that a closed layer holds piece by piece, or through a set or a block, is not counted as locked where the task asks for a locked orbit (ES, line 4). A solver who unlocks an orbit of the start state and then closes it again piece by piece would be told that it is not locked. The start state locks its orbits by themselves, and a layer with the whole orbit counts. Not tried.
- `src/bin/c600-k2-drill/main.rs`: a share of the drill in which nothing was left to run ends as good with `cases=0`. It prints the number.
- `src/es/next.rs`, `Words::stood`: an index without a check; no input is known that reaches it.
- From the leads of `claude/k2-judge-lines` (`f8dba473`), which its author puts on the list for stage 3: starts without a launch in the short units (harmless); M1, M7 and M8 when the program was closed and opened again with steps on both sides; a sound that is heard one second late (the limit is meant, and run 1 had 393 ms at most).

## The run-2 seam and the join of `main` (`6124e2ef`, `96210a9b`)

- `renderer/shell/k2_reference/tasks.json:15`, the packet's words for a prepared action: they still call saved macros and locks entries of the move history. Since R0 a save is a step of the desk, which counts as prepared all the same, and a lock stands in no history. Only the words are old, the judge and the start states are right.
- `rust/c600-session/src/documents/keeper.rs`: the kept texts follow a save within about a quarter of a second (`Pace::look`). A program that is killed in that moment shows the older unsaved text again at the next start, beside the file with the saved one, and asks which of the two counts; the script of another author then needs a new consent. Nothing is lost. Smallest repair: a save rings the keeper's bell.
- `rust/c600-render/src/fake.rs`, `prepared` (line 157): the tests' stand-in for the renderer keeps every picture of every opening. Three walks of `renderer/bridge/host/tests/lifecycle.rs` (their names begin with `every_step_of_`) take up to 11 GB together and were ended by the system here. Each of them alone passes. Smallest repair: keep the last few pictures. It was so before this join, and the program does not use this stand-in.

## The small repairs of the session that joined (`fb916a6a`, `d093c31a`, `68535831`)

- The check before an import is still silent about some things that stay in the file: the scripts and notebooks that were open in the log, the orbits that are locked by themselves and the policy of the locks, the draft, the Target, the buffers, the keys and the panels. Nothing is lost, the file has them. **The first two are the ones that somebody will miss**: a log whose layer is closed is refused for just this reason, and one with a locked orbit opens unlocked without a word. The remedy is a list like the one in `documents/passing.rs`, by which every kind is named or has its reason.
- The same check: a block whose last place was taken out keeps an empty record and is still counted as a block.
- `rust/c600-command/tests/lock_rows.rs`: with Jumble on, `Locks::watch` goes over all pieces and is not counted, so the test would not see that walk while nothing is closed.
- `rust/c600-session/src/documents/generation.rs`, `scan_saves`: a flipped byte that looks like a later version, in kept texts that the selection does not name, still stops the recovery. It needs a second fault to get there. For texts kept in a zip the digest is not asked first; not traced further.
- `renderer/bridge/host/tests/services.rs`: the first export of the rewritten test may end as `unknown_outcome`, which is true under load. That an export is answered as completed is tested in `rust/c600-command/tests/documents.rs`.
