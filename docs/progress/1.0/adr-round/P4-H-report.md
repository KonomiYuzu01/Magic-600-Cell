# P4-H, closing report: the plan, the time on each orbit, the page of a day, and Next

The report that [the brief](P4-H.md) asks for. P4-H ended at `41a724330` on `claude/k2-adr-p4h`, and R0 has joined it. What
stands here was compared with the code of `claude/k2-adr-r0` at `196cc763f` on 1 January 2027. All checks ran headless on Linux.

## Where the answers differ from the brief

**`solve.plan`**
- It also has `plan: {record, version}`, which the take-over names. Version 0 means that the solver has written no plan yet.
- `tiles` are in the order of the orbit numbers. The window puts them in the solver's order.
- `told` is null while the solver has not said it. `seconds` is null, on every tile, while no time was ever taken in the solve.
- A tool has the version that stands now, not the one that the plan was written with: a step back and again brings the same
  macro back at a later version. The same holds for the result of a take-over.
- `missing` is null for a version of an own module (`name@3`), since the host cannot say yet whether it is there. The line to
  change once P7-H2 is joined is `Versions::there` in `renderer/bridge/host/src/services.rs`.
- An edit may name a tool that is not there. The plan keeps it and tells it as missing.

**`solve.day`**
- It counts all solves of the session, and of commits, turns and macros only what still stands.
- `goals` are the goals that ended since `since`, and `marks` the marks that were saved since then.
- `macros` has at most 10 entries. The new member `macros_omitted` counts the others.
- `finished` leaves out the orbits that were at home from the beginning of the solve.

**`solve.plan.take`**
- The result of a receipt is the digest of `{"orbit", "plan", "tool"}`. `tool` is null exactly when the press had `tool: false`.
- Where only the tool is taken and no role changes, the press completes without an action, so no redo is lost.

**Next**
- `solve.roles` has `next: {"piece", "destination", "orbit", "at", "version"}`, or null.
- A fixed centre cannot be Next: it has no orbit to work on.
- `target.next.set` takes a destination where a buffer stands. `target.next.activate` refuses it on the present orbit, as the
  Target's own row does; on another orbit the switch lets the buffers go first.

**A practice copy** takes the plan and Next along, but not the macros, and it counts its own time.

## How the time is taken

- The journal has the whole seconds of each stretch between a start and a pause. A change of the working orbit cuts the stretch
  at the time of day of its action, counted from the start and kept inside the stretch. So the parts always add up to the
  seconds of the solve, and a cut is right to one second.
- An action without a known time is cut where the one before it was.
- If the computer's clock is set during a stretch, the sum stays right and only the shares of the orbits shift.
- A gap of more than 60 seconds, such as sleep, ends the count at the last sample. A sample is taken every 30 seconds, so a
  program that is killed loses at most about 30 seconds.
- In a debug build on a small solve, `solve.plan` took 0.29 ms and `solve.day` 0.016 ms. That is no performance evidence.

## A fault at a seam that P4-H repaired

An exported log left out the Target, the orbit, the buffers and the draft phases when `solve.plan.take`, `target.next.activate`,
`macro.compose`, `setup.row.use` or `setup.search` had set them (`7e1afeb81`).

## Open

- **The window:** `tools/looklab/app/Chrome/Model/Instead.cs` still lists `target.next.set`, `.clear` and `.activate` among the
  rows that the build does not answer. They leave the list with the package that binds them.
- **The judge:** `DURABLE` in `rust/c600-k2-judge/src/evidence.rs` names two research rows that leave an action in the journal.
  `research.claim.make` and `research.claim.edit` (P9-H) write one too and are not in it. No run with a claim was judged.

## Checks

| State | What ran | Result |
| --- | --- | --- |
| `41a724330` | c600-command: `--lib`, `plan`, `round_rows`, `solve_record`, `roles`, `kept` | 118 passed |
| `41a724330` | c600-session: `solve_record`, `log_solve`, `log_parts` | 12 passed |
| `49e36b47f` | all tests of c600-command and c600-session | 1595 passed, 3 failed: two also fail on the base, one failed under load |
| `ccb507e42` | all tests of the host | 21 failed, the same 21 as on the base |

With their guards taken out, 72 variants were run. Those that no test caught change nothing, or a second guard stops them.

**Not run:** the host's whole suite and the whole engine suite on the last state, the bridge's other crates, the window, and
anything on Windows.
