# The seams of the ADR round: what the tests between the packages found

The tests are `renderer/bridge/host/tests/seams.rs` (branch `claude/k2-adr-seam-tests`). One solve holds everything that the
round adds and goes through each way out of a solve and back into one; afterwards every record and every reading of the
window is compared with what stood before. All of it is headless: no window, no Windows, no frame rate.

A test of a fault that stands is `#[ignore = "red: seam fault <n>"]`, so that the joined line stays readable. Run them with
`cargo test -p c600-shell-host --test seams -- --ignored`. Whoever repairs the fault takes the mark away.

## Faults

### 1. A macro that a step back and again brought back was "missing" in the plan (P4-H, repaired)

- **What happens:** the plan names a macro as the tool of an orbit. Desk steps are taken back past `macro.save` and taken
  again. The same macro stands there again, at a later version, since versions only go up. The plan said that its tool is
  missing, and `solve.plan.take` refused it.
- **Test:** `undone_and_done_again`, and in the package `a_tool_that_came_back_is_the_tool_of_the_plan`.
- **Repaired** in `41a724330` on `claude/k2-adr-p4h`, which this branch has joined. The round needs that commit.

### 2. An import did not say that macros, sets, blocks and marks stay in the file (the logs, R0; repaired)

- **What happened:** `file.log.import` takes the turns of a log over and nothing else. The check before it said "2 goals, 1
  plan and 3 open locks stay in the file." The same file also holds macros with their sockets, sets and blocks, and nobody
  said that these stay there too. Nothing was lost for good: the file has them.
- **Test:** `an_import_names_what_stays_in_the_file`.
- **Repaired** in `d093c31ab` on `claude/k2-adr-r0`, which this branch has joined.

### 3. A research session without a claim had another digest than before (P9-H, repaired)

- **What happens:** the digest of the research data (`research` in the answers of the research host) names the solver's own
  claims since P9-H, also where there are none. So a caller got another digest for a session that had not changed. It tells
  only whether an answer is stale, is compared within one run of the program and is kept in no solve, so nothing was lost.
- **Test:** `a_caller_gets_what_it_got_before` and its copy beside an opening (`tests/lifecycle.rs`), red in the round.
- **Repaired** here in `Host::research` (`rust/c600-research/src/panel/host.rs`): claims count once there is one. The stored
  answer stays as it was.

### 4. An import does not say that further lines stay in the file (the logs, R0, with the lines, P3-H; stands)

- **What happens:** the solve of these tests has three lines, each with a name of the solver's, and one of them is hidden. An
  import takes the line over on which the solver stood. The check before it answers `"lines": 0` and its sentence has no
  word of the two others, which stay in the file with their turns.
- **Why:** the log's part `solve.lines` has only hidden lines, and only those that a turn opened. A line that
  `session.branch.open` began has no entry of its own, so `Entries::hidden` (`rust/c600-session/src/documents/parts.rs`)
  finds none and says nothing, also of a hidden one. The form of the log has places for it (`opened` of a line, and
  `stands`), and nothing fills them yet, so a log does not say either which line the solver chose to keep.
- **Test:** `an_import_names_the_lines_that_stay_in_the_file` (red, ignored).

### 5. An export does not say that a recording stays in the solve (the logs, R0; stands, and is older than the round)

- **What happens:** a recording that was stopped and not made into a draft or a script is no record of an action. It stands
  in the journal beside them, so no log and no file of 0.4 has it, and `left_out` in the answer of the export does not count
  it. It stays in the solve, in its backup and in the copy before a reset.
- **Test:** `an_export_counts_a_recording_that_it_leaves_out` (red, ignored).
- **What would repair it:** `Passing::left_out` (`rust/c600-session/src/documents/passing.rs`) also counts the recordings of
  the store.

## Open points, no faults

- **Stretches are not in the solve of these tests.** `recording.stretch.set` is not built on the line that this
  branch stands on. Once it is, `the_solve_holds_everything` turns red and names the row: then the solve has to get a
  stretch, and every way is walked with it.

- **A practice copy does not say what it leaves out.** It has the locks, the plan, Next, the roles and the drafts of its
  solve, and not the macros, sockets, blocks, goals, marks, recordings, words, box and hand layout. The solve keeps all of
  it, and a tool of the plan is told as missing in the copy. The list is fixed in `a_practice_copy_and_back`, so a new kind
  of record has to be decided on.
- **An export as MPUlt's own log is refused here**, since a headless host has no native profile. Not tested.
- **A solve that ever had Jumble on gives no log**, also when it is off again: "a session with Jumble on converts to no log
  (LP4-14: not built)". The answer is clear about it, so nothing is lost in silence.
- **A newer action that has only one more member, and no kind of its own, is refused as "journal record 38 does not
  read".** The solve is safe, but the words do not name a newer version. So whoever adds to an action gives it a kind of its
  own, as the locks did.

- **The sentence of a rescue says "The 31 steps after it do not read" where one step is damaged** and the 30 behind it do
  read, but have nothing to stand on. That they are lost is right (`says` in
  `rust/c600-session/src/command_store/whole.rs`, on `claude/k2-rescue`).

## The older program itself

On 31 December 2026 the program of `main` (`fe04f6b5f`) was given the solve of these tests, once. It refused the solve, with
layers closed and with layers open ("journal record 6 does not read"), and changed no byte of the journal. It refused the log
with a closed layer ("an unknown required extension") and read the log without one. This was done by hand and is no test.

## Joins that were tried here, and pushed nowhere

- **P4-H (`41a724330`) with `claude/k2-rescue` (`1767d6101`):** three places conflict, since both lines repaired the same two
  things by themselves (the lock on a tile of the plan, the sample of `solving/next`). In
  `rust/c600-command/src/layer/plan.rs` and `rust/c600-session/tests/solve_record.rs` take P4-H's side, and remove the line
  `let shares = self.shares()?;`, which is then left over. In `rust/c600-command/tests/plan.rs` keep both blocks. Joined like
  this, `plan` (34), `solve_record` of c600-session (4) and the tests here (17, with the rescue) passed.
- **`claude/k2-rescue` (`f6924a381`, which has taken more in since) with `claude/k2-adr-p7h2b` (`02f246f39`):** five files
  conflict, `imports.rs` and two tests of the editor, and `own_stage.rs` of the host with its test. Not resolved here.
- **`claude/k2-adr-p7h2b` with `claude/k2-adr-p7h3` (`07df02790`):** one place in `rust/c600-session/src/documents.rs`, where
  both add functions to `DocumentWorker`. Both stay. Not built here.

## Ways

| Way | Test | State |
| --- | --- | --- |
| The solve holds every kind of record, and a recording, and further lines | `the_solve_holds_everything` | green; stretches wait |
| Closed and opened again | `closed_and_opened_again` | green |
| A backup, and bringing it back | `a_backup_brought_back` | green |
| Undo and redo of the turns and of the desk | `undone_and_done_again` | green |
| A practice copy and back | `a_practice_copy_and_back` | green |
| Reset, its copy and its undo | `a_reset_and_its_undo` | green |
| Jumble on and off | `jumble_on_and_off` | green |
| Ways round a closed layer | `no_way_round_a_closed_layer`, `a_jumble_scramble_stops_at_a_closed_layer` | green |
| The log out and in again | `a_log_out_and_in_again`, `an_import_names_what_stays_in_the_file`, `an_import_names_the_lines_that_stay_in_the_file` | green, green, red (fault 4) |
| An export for an older reader | `an_export_for_an_older_reader`, `an_export_counts_a_recording_that_it_leaves_out` | green, red (fault 5) |
| A close in the middle of a commit | `a_close_in_the_middle_of_a_commit` | green |
| An older file opens, a newer one is refused | `an_older_solve_opens_and_takes_the_round`, `a_newer_solve_is_refused` | green |
| Claims with evidence beside the solve | `a_claim_stays_through_the_ways_of_its_solve` | green |
| Nothing chooses a solving step | `nothing_is_chosen` | green |
| The rescue of a damaged solve | `a_damaged_solve_is_rescued` | green on the join with `claude/k2-rescue`; without it the test sees only that the row is not known |
