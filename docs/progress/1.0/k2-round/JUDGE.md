# JUDGE. What is left of the judge of solver run 2, and of its seams to the program

Purpose: every one of the 24 units of run 2 can be judged on the day it ends, a unit that was played well is never "unprovable" for a reason of ours, and no unit passes wrongly.

Needs: every package of the round joined, DRIVER pieces 1 to 6, branch `claude/k2-judge-lines` (`b29327f92`) | Before: all packages of the round come first (README.md step 5; owner, 1 January 2027); no piece of this page starts earlier | Size: L | Pieces: 12

Only one thing is not put off: a fault of the PROGRAM or of its private record is repaired where it is found (JUDGE.7 to JUDGE.15 are such places; whoever meets one earlier repairs it and writes the line in `state.tsv`).

## 2. Stands already

- `rust/c600-k2-judge`: `unit` judges M1 to M11, ES and EJ from the evidence, the private record and the solves; ends with 0 Passed, 2 Failed, 4 Unprovable, 64 wrong call. Hardened, knows lines of the history, layers of locks, practice copies and claims. The rules stand in its `README.md` and in `k2-judge-unit.md`.
- `b29327f92`, not joined: the model's files are looked for beside the program first (`src/model.rs`), and exit 65 says that one is missing or another. 387 tests on Linux, nothing on Windows.
- `renderer/shell/k2_reference/`: `judge_runs.py` (`go judge`, short units only), `hidden_states.py` with two reader files and `settle.json` (EJ only), `pictures.py`, `statements.py`.
- W15: the window says what a stored arrangement changed (`layout_parts`: sum of 1 look, 2 another layout by name, 4 panels, 8 names in the views, 16 keys, 32 the press back to the stored layout). Read and found good.
- The first save of a file under a name and the opening of a file write an action of their own (`file.box.set`, command `<command>#box`). The record knew no work for it and was lost from there on. Repaired beside W15 (`CommandLayer::box_step`, `Solve::answer` in the host's `evidence.rs`, `command()` in the judge's).

## 3. To build

### The judge on Windows
- **JUDGE.1** `b29327f92` is merged, and the judge is built in release on Windows from the commit that the program is built from. Its tests pass there, `tests/packed` too: with the model's files beside it, with one missing and with one changed (65, and nothing written). On the same day `cargo test -p c600-syntax --release --test depth` runs there once: the limit of nesting was measured on Linux only.
- **JUDGE.2** The judge holds the unit's pins `tasks` and `tasks_digest` against the `tasks.json` it was built with. Each change of a solver's text needs a new build; another digest is refused before anything is read, with both digests in the message.
- **JUDGE.3** Its drill (`src/bin/c600-k2-drill`) runs on Windows over real records of the sealed build: one record of each of M1 to M11 and the two trials of ES and EJ from REHEARSAL. Records of run 1 do not count: their kernel is an older one and is refused. [joined.md, "For the PC"]
- **JUDGE.4** A share of the drill in which nothing was left to run (`cases=0`) ends red. Today it ends good and prints the number.

### Arrangements
- **JUDGE.5** A customisation's commit is no arrangement of M2 and no gap. Both go by the row `work.layout.set`; only an arrangement writes the record `overlay/hand1`. In `src/unit.rs`, `gaps` (about line 604), a stored row counts as "the window did not say what changed" only if its action writes `overlay/hand1`; the action is found by the work and id of the `dispatch` row. A row whose action nobody finds stays a gap.
- **JUDGE.6** The same for the sentences of M2 (`src/m1/library/arranged.rs`, `changed`, `by_hand`, `leaves`): cases with a customisation before the first turn, between the arrangement and the exit, and after the way back. One that changed neither the stored layout nor the panels leaves all five sentences provable; one that laid another layout makes only the sentences on panels unprovable.
- **JUDGE.7** In the window: an automatic change of the arrangement before the first input is folded into the first stored row (`OverlaySession.Layout.cs`, `Waits` and `Lies`, about lines 98, 132 and 168), so the solver's first pull at a divider tells more than panels and M2's first sentence is "unprovable". At the first input the window takes what stands then as the ground (`_stands`), so the row says only what the input did. Test in `LayoutPartsTests.cs`: an automatic change, then a divider: the row says 4 and nothing else.
- **JUDGE.8** In the program: after a restart an arrangement by hand or by a script can come back wrongly (panes only; no turn is lost). M2 asks for exactly that. The repair stands on `claude/k2-abcd-layout` (`19b468997`) and was left out of the round; it is joined here. The judge already keeps the window's own record out of `layout_digest` (`replay.rs`, `own_record`); its M2 scenes run again on the joined line, with a restart between.

### The program's record never ends in the middle
- **JUDGE.9** Every row that writes an action beside its receipt has a named case in the host's `--test evidence`. The list is made from the 45 calls of `self.transact(` in `rust/c600-command/src/layer.rs` and `layer/*.rs`: for each its row, its scene, and that the record says `lost` 0 and has one `action` row for each action of the journal. Known to write more than the receipt says: a rollback (`#k/n`), the box (`#box`, `#box-n`), the pause of the time (`pause/<epoch>/<order>/timer`), a playback (its state, and each step), a scramble's job, the things that a practice copy brings along, an action taken up after a doubtful write. A test counts the calls, so a new one without a case is red.
- **JUDGE.10** The record says at once that it is lost: one row `lost` from the host at the first loss (`State::tell`, `Record::lose`, tried again at the next row if there was no room), then silence as today. The judge knows the kind (`KINDS`) and calls such a unit unprovable. Today only the last row at the exit says it. [for DRIVER.12]
- **JUDGE.11** The record lives through a save in the editor: `what_was_found_shown_and_saved_has_a_row` (`renderer/bridge/host/tests/evidence/main.rs`) holds it in the test. Once in the real window with the driver's pipe: open a file, save it under a new name, save again, commit a turn, close; the last row says `lost` 0.
- **JUDGE.12** What a playback stores by itself gets a `dispatch` row with the press that started the playback. Without it an arrangement that a playback brings back leaves M5, M9, M11 and EJ unprovable (`general_commits` in `src/unit.rs`).
- **JUDGE.13** Presses inside the part Steps are tied to what they send (`StepsRowView.cs`, about line 67): each click on a tile, a cross, Commit and the keys there name their press in the record. Without it the judge can bind no commit that was made in Steps.
- **JUDGE.14** Every kind of row and every command of the round is known to the judge. A test goes through `docs/progress/1.0/command-table.json`: each row that writes has a reading in the judge or stands in a list with the sentence that it leaves open. `foreign()` finds nothing in a record of each window's play. Known to be new: layers of locks, lines and marks, goals, notebooks, saved filters, plans, blocks, roles and sockets, films and pictures, own modules.
- **JUDGE.15** A frame that the program tells late has its row, and the judge does not take a picture of that moment for the later state (old point: "no `past`").

### Presses, and what is counted
- **JUDGE.16** A turn by key is two presses: the first is bound to its preview and the second to the commit, and the picture before the second shows that preview. A held key (`repeat`) commits nothing. In every count these are two inputs. The word of M3 comes from the row of steps, no longer from three phases; its sentence is read by what the steps give together. [card 5; P1]
- **JUDGE.17** The ten inputs (`src/es.rs`, `passages`, `NEXT_ORBIT`): the count begins at the driver's row `what next` of the commit that finished the orbit, no longer at its press. No row: unprovable, never a guess. [card 3]
- **JUDGE.18** The inputs to each preview (`src/es/reader.rs`, `timeline`) begin at the same row. The judge works out the median (at most 4) and the nine of ten (at most 8) and says them as a finding of its own; today it only lists the numbers. [card 3]
- **JUDGE.19** Looking around counts (`effort` in `src/es/record.rs`): a drag of the camera, a turn of the wheel, a held key, a change of view are one input each; moving the pointer and waiting are none; a text typed into a field and confirmed is one. One test for each kind of action in `tools.json`. [card 3; 28 December]

### Long records
- **JUDGE.20** A unit of 60,000 inputs is judged on the laptop. A real run keeps about 27 KB for each input, which is 1.9 GB in memory (`Kept::add` in `src/stream.rs`). A made record of 11,000 decisions and 60,000 inputs is judged below 4 GB and in at most 30 minutes; above a fixed bound the answer is "unprovable: the record is larger than this judge reads", and no crash.
- **JUDGE.21** `Layers::held` no longer goes through all 259,800 slots for each step while a lock is closed: the places held are worked out once for each change of the layers. Measured on the record of JUDGE.20 with 20 locked orbits.
- **JUDGE.22** An orbit whose pieces a closed layer holds one by one, or through a set or a block, counts as locked where ES asks for a locked orbit (`Layers::orbits`).
- **JUDGE.23** What the README leaves for stage 3 and could still spoil a good unit is done now: M1, M7 and M8 with steps on both sides of a closed and opened solve (`m1::opening`); a start of the program without a launch in the short units (`evaluate`); the limit for one way between two lines (3,000,000 turns); the index in `es/next.rs`, `Words::stood`.
- **JUDGE.46** A unit may hold at most 64 solves (README, "The ends"), practice copies and trial solves counted. The made record of JUDGE.20 has 64 and then 65: the second ends as unprovable with that reason. The trials of ES and EJ tell how many a whole run makes (REHEARSAL.28); if it can come near 64, the number is raised before run 2.

### The verdict on ES
- **JUDGE.24** ES takes readers as EJ does. Today the judge alone never says more than "unprovable" of ES. New: `es_readers.py UNIT --judge JUDGE --work PRIVATE --out VERDICT.json` lays out what each reader gets; `reader-1.json`, `reader-2.json` and `settle.json` have EJ's shape (`src/ej.rs`, `reader`, `readers`); the judge reads them and gives one verdict. Two models that did not play read alone first; where they differ a computation decides, never a vote.
- **JUDGE.25** The samples are drawn by the digest of the sealed evidence, so nobody chooses them: 50 commits, 50 previews, 20 places in each of the 35 orbits.
- **JUDGE.26** Worked out by the judge from the exact states: T1 (both buffers, what stands in them, how it is turned) at the 50 commits; T2 (every locked thing that a word would move is named before the preview, none missed) at every commit.
- **JUDGE.27** T4: 200 words, half of them stars, go to the solver's own tool as it was saved (its text and its modules by digest), run by the host without a window; all 200 answers right.
- **JUDGE.28** T7: the same tool on 20 places in each orbit: a right preview, or the right reason why there is none. 700 calls, measured once on a trial.
- **JUDGE.29** What only a reader can say, each as one question with yes, no or not shown, and the row or picture that shows it: T3 (finds the macros that fit), T5 (joins in four ways, each used once), T6 (the way of a chosen piece in both views, 50 pictures), T8 (opened by name, colours, keys, undo, there after a restart); the plan compares three ways and was saved first; a reason was written before each orbit; the report compares the plan with what happened; no script ran through the puzzle without looking.
- **JUDGE.30** "Before a commit I say what will move where": at the 50 commits the solver's sentence is held against the exact effect by the judge, the reader only turns the sentence into places. At least 95%.
- **JUDGE.31** `sight.py`: a second model (Claude, another one than the solver's) gets the picture before a commit and nothing else, and answers four questions: are the piece and its goal in sight; how many panels does one have to look at; how many words have to be read; is the way drawn. It is paid from the pool `pictures` (USD 40, hard in code), names its estimate first, and stops at the cap with what it has. [28 December; 72 hours]
- **JUDGE.32** It is held against a person's eye before run 2: 40 pictures of the trial, answered by hand first; at least 38 of 40 the same on "in sight", otherwise the question is worded anew and tried on 40 others.
- **JUDGE.47** The bars for what JUDGE.29 and 31 ask: the piece and its goal in sight at 95% of the commits at least; at most 2 panels looked at before a commit; a median of at most 20 words read before a commit; of the 50 pictures of T6 at least 95% with the right places named. Each is a finding of its own, as in JUDGE.18. [26 December; `k2-expert-units.md`, 2]
- **JUDGE.48** Two more questions to the reader: were direct turns, the piece filter, macros of different kinds for different cases, own scripts and the check of the locks each used where they are the best tool, with the reason in the report; and did the solver look at the result of an orbit and change the way where another one was better. [`k2-expert-units.md`, "What must be used", "Like a person"]
- **JUDGE.33** A person's hours (at most 100): one file of charges, made from the owner's 30 minutes of play (REHEARSAL) and frozen before run 2: seconds for each kind of input, for each word read, each new preview, each line of script, and the waits as they were. `person_seconds` is worked out from the record with it; today it is always empty.
- **JUDGE.34** The same ten pieces in each of three orbits, by hand on a practice copy and with the tool: the judge takes both stretches from the record and compares them by the charges of JUDGE.33; at most one tenth.
- **JUDGE.35** The last ten orbits against the first five: time for each piece, over factors of like length (the same quarter of the lengths); at most half.
- **JUDGE.36** After each break: from the first picture of the sitting to the next preview, at most 2 minutes, by the driver's rows.
- **JUDGE.37** 95% by own scripts, with modules that import each other: a word counts for the solver's scripts if the script and every module under it are the solver's or the program's. One module that is a changed copy, imported or unknown takes the word out. A macro without a version in the record is nobody's. [P7-H2; 28 December]
- **JUDGE.38** The moment at which the colours alone were right stands beside the result and decides nothing. [25 December]
- **JUDGE.49** Beside the verdict stands one table: for each of the 35 orbits its inputs, commits, turns and time, so that one sees whether it grows easier; and the turns of the whole against the reference (15,761,436 turns, 88,352 factors). It decides nothing. [`k2-expert-units.md`, 2, "How the whole solve is measured"]
- **JUDGE.50** Where a charge of JUDGE.33 is a range, the upper end counts. Time that neither the record nor the owner's 30 minutes supports is "not provable", and that is no pass. [`k2-expert-units.md`, counting 9]

### The verdict on EJ, and the end
- **JUDGE.39** Twelve more hidden states of height 4 are made beforehand (`fixtures.py --ej`, new seeds, digests written down, kept apart from every folder that travels), because at least three must meet the solver's conditions and today three exist. They are used in a fixed order, and only after the result was sealed.
- **JUDGE.40** What a research session does is told whole: a run of several checks tells each verdict and not only the first, and an import tells how many members it lacks (`renderer/bridge/host/src/research.rs`).
- **JUDGE.41** The whole way of EJ is gone once on the trial unit, in which a claim is made and edited in the program (`DURABLE` in `src/evidence.rs` knows both rows, and no run with a claim was ever judged): `hidden_states.py`, two readers, one difference settled by a computation, the verdict.
- **JUDGE.51** What the two readers of EJ answer is written down before the trial: the six points of `k2-judge-unit.md` (plan, statement, scope, proof, repeatability, addition), and beside them: were the program's own observation, 600 Cell Script and the canvas used; was each view saved with the question that it was made for and the statement that it led to or refuted; is "found nothing" nowhere told as "there is none"; and which step the program did, which the person, and which was not possible. [`k2-expert-units.md`, 3]
- **JUDGE.42** `go judge` names ES and EJ too. On the laptop it says of each: what the judge alone can say, and `needs readers: take the folder UNIT home`. `judge_runs.py --final` at home puts the 24 verdicts on one page: run 2 is passed only if all 22 short units and both long ones are Passed, each by itself. [27 December]
- **JUDGE.43** The papers: the README's list "What the driver has to write" and its list for stage 3, `k2-judge-unit.md` (state of 28 December), both with ES's readers and the exit 65.
- **JUDGE.44** A list of repairs that the solver cancelled leaves the screen, and the record says so. It could stay there, and then M8's third sentence fails a good unit. Tried in the real window with Jumble on: ask for repairs, cancel, ask again, pick, preview, commit.
- **JUDGE.45** Four measures of the first ten minutes that no record holds, unscored: words on the screen and words that had to be read before the first action, and look-ups, from the pictures by `sight.py`; the time to the first result that was wanted, and what had to be kept in mind, from the solver's answers by a reader. [`k2-first-feel.md`, 3 and 7]

## 4. Must never happen (tests first)

- A unit passes because a row is missing, unknown or late; a gap is called a fault of the solver; a unit that was played well is unprovable because the program wrote something that we did not teach the judge.
- The record ends in the middle of a unit and nobody is told. An action without a row. A row that names another press than the one that caused it.
- An automatic change is told as the solver's, or the solver's as automatic.
- A count that begins at a guessed moment. A wait or a move of the pointer that counts. A held key that counts as a commit.
- A word of a stranger's or a changed module counts as the solver's own.
- A reader sees the other's answer, the hidden states reach a solver or a folder that travels, a sample is chosen by hand, or a call goes past the pool.
- The judge of another commit, model or menu gives a verdict.

## 5. Meets others

- DRIVER writes `what next` and stops at `lost`; `tasks.json` and the other texts are DRIVER's, and the judge is built after their last change.
- P1 (`StepsRowView.cs`), K0's frame and `OverlaySession.Layout.cs`: one writer at a time. The host's `evidence.rs`, the judge's `KINDS` and `private_record.py` belong together: who adds a row changes all three in one commit.
- `renderer/shell/solve-state.json`, `rust/c600-command/tests/kn5.rs`, `tools/ci/run_headless.py` are shared registries.
- REHEARSAL gives the records, the owner's 30 minutes and the trials; JUDGE.3, 11, 32, 33 and 41 are ticked there.

## 6. Done when

- `cargo test -p c600-k2-judge` on Windows and Linux, the host library with `--lib --test evidence`, `python tools/looklab/check.py`, `tests/test_k2_hidden_states.py`, `test_k2_pictures.py` and the new `test_k2_es_readers.py` and `test_k2_sight.py` end without a failure, and the drill does over all its shares.
- In the real window, with the driver: a file is opened, saved under a name and saved again; a divider is pulled before anything else; a turn is made by key and one in Steps; a recording is played; a customisation is stored; the program is closed and opened. The judge names no gap and no unknown row.
- The scripted plays of M1 to M11, with the overlay and in safe mode, are all 22 Passed. The trials of ES and EJ give a verdict on every sentence, none "unprovable" for want of a row, a tool or a reader.

## 7. Cut into pieces

1. Windows and pins: JUDGE.1, JUDGE.2, JUDGE.4
2. Arrangements in the judge: JUDGE.5, JUDGE.6
3. Arrangements in the program: JUDGE.7, JUDGE.8; C# and Rust, in the real window.
4. The record that never ends: JUDGE.9 to JUDGE.11
5. Rows that are missing: JUDGE.12, JUDGE.13, JUDGE.15, JUDGE.40, JUDGE.44
6. What the round brought: JUDGE.14, JUDGE.16
7. Counts: JUDGE.17 to JUDGE.19
8. Long records: JUDGE.20 to JUDGE.23, JUDGE.46
9. ES by computation: JUDGE.25 to JUDGE.28, JUDGE.37; may take two contexts: first samples and T1/T2, then the tool's calls.
10. ES by readers and by the second model: JUDGE.24, JUDGE.29 to JUDGE.32, JUDGE.45, JUDGE.47, JUDGE.48
11. ES in time: JUDGE.33 to JUDGE.36, JUDGE.38, JUDGE.49, JUDGE.50
12. EJ, the end and the papers: JUDGE.3, JUDGE.39, JUDGE.41 to JUDGE.43, JUDGE.51

## 8. Not here

- Stage 3: constructed notes, origins and backups that nobody meets by playing; the camera's digest that holds zoom and pan; two runs with identical journals; the cost of many partial undos; the second witness for a whole solve.
- Keys that the window hears more than a second late (`LATE`) are measured in REHEARSAL, and only a number above half a second changes the code.
- Contradiction: README and `k2-judge-unit.md` call the limits of the long units open and say that the program does not write `layout_parts`. Both are old; the card of 1 January and W15 win.
- Contradiction: the plan lets run 1's judge come later; for run 2 every judge stands beforehand (owner, 28 December), and that wins.

## For the owner

1. A macro of the solver's own that a program changed afterwards: whose word is it? Recommended: the solver's scripts' if one of their own scripts changed it, otherwise nobody's. It touches only the 95% of ES.
2. EJ in run 2 at height 4 alone? The card of 28 December fixes height 4 for run 1, the decision of 27 December wants both long units whole in run 2, and the first draft had heights 6 and 8 as well. The benchmark, the limits of 1 January and this page are made for height 4. Recommended: height 4.
