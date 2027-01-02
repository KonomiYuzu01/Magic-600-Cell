# The joins of the ADR round that a hand settled

Read on `claude/k2-adr-r0` in two parts: the merges from `61f3c37b` to `fa269627`, then those to `196cc763`, which bring P7, P3-H's second half, the seam tests and the long solves (W16, W17). This session settled none of them but `8a598b12` and `3e56a8c8`, its own, which somebody else has to read.

**No rule, test, guard or member of an answer got lost or doubled by a hand.**

**One fault at a seam gives a wrong result, and has to be repaired before run 2.** The judge calls an honest solve contradictory (exit 2) when the solver keeps an older line:

- `rust/c600-command/src/layer/branches.rs:186`: `session.branch.take` is an action of the kind `workspace` that has the line in `target`.
- `rust/c600-k2-judge/src/history.rs:297`: only an undo or a redo may have a `target`.

Tried with the judge's own test solve at `fa269627` and `196cc763`: a word, undo, another word, `session.branch.take` of line 0. The judge says "unexpected inverse target", exit 2. The same solve with `session.branch.name` or `.drop` passes. The judge has to let this one row name a line. That alone is not enough: `es.rs:278` and `unit.rs:337` read every `target` as an action that was taken back, so a line whose number is that of a prepared action would then count as "took back what the start had" (read, not tried).

Next to it, known to R0: going to a line (`session.branch.select`, `.open`) has the kind `branch`, which the judge does not know (`replay.rs`, `class`). It answers "not provable" (exit 4), so nothing of a run that uses the tree of the solve can be proven. This is no wrong result, and belongs before run 2 too.

Both still stand at `196cc763`. A recording (`recording.start`, `.stop`), a goal and the steps between them pass there.

The program itself is not touched by either: its own replay, the film, the backup and the log read both (`layer.rs:2011`, `replay.rs:824`, `backup.rs:779`, `documents.rs:1273`).

**Two tests of the host are red at `196cc763` because of the joining, and the program is right in both:**

- `a_caller_gets_what_it_got_before`, in both copies. `renderer/bridge/host/tests/lifecycle.rs:2715` (`CLAIMS`, from `1767d610`) expects the digest that a research session without a claim had for a while. `rust/c600-research/src/panel/host.rs:385` (`53b4b2a7`) gives the older one again, which the stored answer has. The constant and its two lines (2766 to 2768) go.
- `asking_for_a_record_reads_and_copies_no_more_of_a_long_solve`. `renderer/bridge/host/tests/long_solves.rs:455` (W17) allows 200 bytes of memory for each action; it is 373 now (100 and 5,000 actions, 120 bytes read for both). By reading: `rust/c600-command/src/layer/solve_record.rs:316` to `318` (P3-H) counts the turns of the other lines too and walks the way a second time. The solve is not copied, for which the test stands: an action has about 10,000 bytes. Can wait, but somebody has to decide between a cheaper count and a new number with its reason.

## Merge by merge

| Merge | What the hand decided | Finding |
| --- | --- | --- |
| `fe04f6b5`, `4f2d8f2e`, `c7946833`, `78af7948`, `59a15ffe` | nothing, git joined them | none |
| `becf4e08` main into the round | two evidence digests | both hold at the tip (wiki lint) |
| `49e36b47` round into P4-H | `plan.rs` asks `shares()` in place of its own `lock_of`; `results.rs` keeps `tool` of the one side and `block` of the other | both sides there; the map now sees a lock that holds a part of an orbit |
| `141c8cd7` | order and comments, two test files | none |
| `bdc7d005`, `af12801b` | imports; `marks.rs` keeps `saved_at` and `returns` | none |
| `9e0dff72` | `documents.rs`: the move of the head beside R0's layout history | none |
| `66f450a8` | `adopt_records` and `follow_locks` together; `judged.touched()` in place of an own text | every check and replay stands once |
| `99d99f2c` | order only | none |
| `5ff2c3fb`, `53077ca4` | imports, tracked readings, `backup.rs` | `way` and `place` stand once |
| `b81d912a` P3-H into the round | the film judges a way under `Locks`, closed layers too; the plan and the notes ask the tree for the solve of a step | none |
| `1d96f598` | tests of both sides in `solve_record.rs` | both sets there |
| `01963d4d` | the versions of a macro are kept in `adopt_records` (`layer.rs:4805`), which the layer and the film call | one place, where there were two |
| `edf87e4e` | `links.rs` `follow`: P5-H's repair (`fdc062bf`) stays, R0's (`a32a3ce5`) goes | one rule; the tests of both stand |
| `b324f186` the rescue line | `links.rs` `follow` again P5-H's; `plan.rs` asks `shares()` once; the rescue line's cases in two tests; its digest of the claims beside R0's of the overlay | one rule each; the row that called `solve.tree` not built is rightly gone |
| `e0fa8470`, `89cb7af1` inside P5-H | the judge's locks join its hardened line; `forge` moves to the tests' support | both sides there |
| `fa269627` P5-H with the judge | `solve.plan`'s third copy of the same call goes; its test has the cases of both; the overlay's `origin` in the judge's test | one rule |
| `f729fa08`, `0d675061`, `fce1dd1a` | nothing, git joined them | none |
| `6551f967`, `eb20b84e`, `528918e8`, `48f6813c` inside P7-H2 | a script with imports is checked under the host's own table and with the class of its least trusted text; a run that a consent's end stops is not "stopped" by the solver; the test of an own module says OV-9's rule | both sides there |
| `68acdea5` P7-H2's second part | an own stage has its stop count and its consent; imports of both | both there. The host did not compile until `f638c83c` gave P7's `stage_in` the stop count, which is right: that request is only checked, never drawn |
| `c293cde6` P7-H3 | `links.rs` `follow`: P5-H's rule a third time, P7-H3's own goes; its test in `k2_store.rs` stays; the worker of the documents has both calls | one rule, the tests of all three stand |
| `97c39631` inside P3-H | the film judges a way by the one judge of the locks, closed layers too; the list of rows that no recording keeps goes with its test | right: a recording is a stretch now and holds turns alone |
| `fb31b1ed` P3-H's second half | a stretch is checked and replayed beside the locks and goals; `parts.rs`: a layer that does not read stays closed and is counted (R0), the lines as P3-H writes them | every check and replay stands once |
| `b52230bf` the seam tests | two tests are no longer ignored | right, what they wait for is in |
| `0667f8ab`, `c19b78f1` inside W17 | the shared list of actions in two tests, imports | none |
| `196cc763` the long solves | the film asks an action what it takes back (`steps_over`) on the shared list; the end of the last record that reads stays for the rescue; the opening writes behind the end that was looked at and says why it was rolled back | all three rules there |

`68535831`, an ordinary commit between them, asks a text's digest before its version. Right: a text of a later version with its own digest is still refused as later.

## Two rules for one question: all can wait

They agree wherever the program asks them today.

1. **In which solve is a step?** `layer/completion.rs:321` `solve_at` goes by the turnovers on the line, `tree.rs:448` `solve_of` by the tree. A new move drops the turnovers that only a redo could reach, and the tree keeps their steps, so the two differ for a step of such a solve. Nobody asks that today: nobody can go to another solve, a record of the desk carries its solve (`beside`), and an undo takes the others back. P3-H's second half asks the tree for the record of a solve, so only `completion.rs` itself still asks the first one.
2. **Which orbits are held whole?** `layer/lock_rows.rs:619` `shares()` (the plan's map) says `whole` also where layers hold every piece of an orbit one by one. `layer/locks.rs:631` `whole_orbits()` (the filter's hidden marks, the tools' `replay`) lists only orbits that a lock names. What is held is the same in both, only the word differs.
3. **Where does a practice copy begin?** `host/src/lifecycle.rs:1507` `past_the_start` compares action numbers for an undo of many or of a part, and asks the layer for a way. The layer has its own (`layer/branches.rs:404`). They agree, since every turn after the start has a higher number.

## How it was looked for

- `git show --remerge-diff` of every merge, read whole.
- Every line that a merge, and no ordinary commit, took out since `c334d20b`: only older forms of what stands.
- Every test name that a parent of a merge had and the tip has not: each was taken out by an ordinary commit (`6f85d92a`, `073cea74`, `b6522f8f`, `795717f4`, `5b4cea73`, `c37275e0`, `15df0e95`, `ee088b60`, `0cd6d2c4`, `d6a3a1da`, `39eed3ef`, `3473a6e0`), none by a merge. No test name stands twice because of one.
- Every list of the kinds of an action (`TransactionKind`): the move of the head is in each one that needs it.

## What ran (Linux, headless)

- At `9a41d58a`, all of c600-command, c600-session and c600-log: 1726 passed, 16 ignored, 2 failed. The two are `r2_1` and `r2_3` of `k2_store`, which always fail as root.
- At `196cc763`:
  - all of c600-k2-judge: passed; and the solves named above, by a test that is not committed;
  - `k2_store`, `long_solves`, `solve_record` and `log_solve` of c600-session: passed but for `r2_1` and `r2_3`;
  - `locks`, `round_rows`, `replay_film` and `plan` of c600-command: passed;
  - `seams` and `own_stage` of the host: passed; `long_solves`: the one failure above; `lifecycle`: 129 passed, 1 ignored, 4 failed. Two are the copies of the test above; `a_session_in_recovery_keeps_its_unsaved_documents` and `session_in_recovery_can_close_and_releases_lock` always fail as root.
- `tests/test_language_scans.py` and the wiki's lint ran at `9a41d58a` only.
- Not run: the other suites, the editor, the window, anything on Windows.

## Not read

`8a598b12` and `3e56a8c8`, this session's own. `docs/progress/1.0/adr-round/can-wait.md` and `joined.md`, which the messages of the merges name, are not on the line yet.
