# Two leads on the import from 0.4

Branch `claude/k2-import-leads`, from the joined line of wiring round 2. Everything here ran on Linux, without the window and without 0.4's own host.

## A damaged frame in the middle of the log: repaired

0.4 writes its turns to SQLite's log (`session.sqlite3-wal`) before they reach the main file. SQLite reads that log up to the first frame that does not check, and leaves the rest out without a word. The import did the same, so a single damaged frame could cost every later turn, and the import still reported success.

**What counts as a loss.** Behind the first frame that does not check stands a frame with this log's salts, a page number and a commit mark. Two kinds of frames that SQLite itself leaves behind are no damage, and each has a fixture made by SQLite:

| Left behind | Salts | Commit mark | Fixture |
| --- | --- | --- | --- |
| A transaction that was written out and taken back | this log's, or zero where a page had been written twice | none | `wal-rolled-back` |
| The log before a restart | others | some | `wal-restarted` |

**What happens now.** The reader refuses such a log (`sqlite::LATER_COMMIT`). The look and the import answer with the code `PS1:input.persistence_format` and the word `damaged`, and the import says the sentence `import::TORN` too. The look has no place for a sentence, so a solver who only looks reads "damaged" and not what to do. No solve is made, and the 0.4 folder stays as it was.

**Where a sound solve is refused.** A power loss while 0.4 wrote a commit can leave its first frames bad and its mark good. 0.4 had not confirmed that commit, so nothing is missing. Its mark can even stand behind newer commits, when 0.4 went on in the same log with a shorter commit and then ended without closing. The import refuses both, because nothing in the file tells them from a commit that is missing. So the sentence says "may", and it says the way on: copy the folder, then open and close the solve in 0.4, which removes the log, and look whether the last turns are there. The fresh reader of this change found the second case and showed it with SQLite.

**What is still silent.** A damaged last commit whose own mark is in the damaged frame looks like a commit that was never finished. Nothing behind it proves otherwise.

## A very long solve: refused at once now, and the format forbids more

`rust/c600-migrate/fixtures/legacy/long_solve.py` made two solves with 0.4's own session, and `tests/long.rs` (`where_the_limits_of_the_format_end_a_long_solve`, run by hand, in release) converts them.

| Commits, checkpoints, file | With the copy of the file, as the program imports | Without it (`--no-raw-copy`) |
| --- | --- | --- |
| 6,000, 137, 104 MB | refused: `record_stored`, after 0.05 s (before: 44 s) | converts in 94 s to a package of 467 MB |
| 20,000, 457, 352 MB | refused: `record_stored`, after 0.2 s | refused: `graph_edges`, 8,820,240 references, after 102 s with at most 4.8 GB of memory (before: 13.5 GB, and the system killed it) |

**Repaired: the crash.** The sizes were looked at only when the package was written, after the whole replay and after the path of every checkpoint. A solve of 20,000 commits took more memory than this machine has (15 GB) before it came to its refusal, and the program would have ended with it. Now `convert.rs` asks for the size of the copy before the replay, and for the references before it writes the paths. The refusal is the same, `size`, and names `raw_copy` or `checkpoints` as its item. The test `c1_a_raw_copy_over_the_limit_is_refused_before_the_replay` was red before.

**Not repaired: a long solve still cannot be imported.** Nothing is taken over in part, and the 0.4 folder stays as it was. Two clauses of the frozen format stand in the way.

**The first limit, the copy of the 0.4 file.** The member `raw/session.sqlite3` is bound to the rows `record_stored` (71,303,168 bytes) and `record_decoded` (67,108,864 bytes). Almost all of the file is checkpoints, which 0.4 makes at every fiftieth step.

- **FP.9**: "Per-member stored/decoded limits are the record rows, not a second table", and a larger profile needs "their own version and evidence, not an automatic split or retry".
- Leaving the copy out is an option of the package, but not for most real solves. **FP.25**: "Unknown workspace data needs the retained raw database or the entire import refuses". The owner's reading 5 of 6 December 2026 (`docs/wiki/decisions/owner-decisions-2026-12-06-lp6-freeze.md`) says it of a solve that stored a camera, and 0.4 stores one. The two solves here have none, because no window made them.

**The second limit, the paths of the checkpoints.** **FP.24**: "Each offered checkpoint's path record has the same `root` and `events` and selects its own `head`". So each path names every event, and the references grow with commits times checkpoints. The row `graph_edges` of FP.9 ends that at 4,000,000. One shared list with an end for each checkpoint is no valid package; `package.rs` enforces the clause.

Both need a change of the frozen migration format, which is the owner's to decide. The smallest one for the first limit is a row of its own for the raw copy, as `bundle_stored` (2 GiB) already bounds the package. For the second it is a path record that refers to one shared list of events.
