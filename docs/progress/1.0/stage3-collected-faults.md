# S3-02 The collected faults

Status: a plan, written on 1 January 2027. Nothing of it has been run, and the list is not here yet: the integrator hands it over when the round of the ADR
changes is whole. This package takes the place of "The faults that can wait" in [stage3-packages.md](stage3-packages.md); hand it over with section 1 of
that page.

- **Goal.** Every fault that was put off until stage 3 is repaired in one go, each place of the window once.
- **Why.** Until stage 3 only five kinds are repaired: lost work, wrong results, crashes, a crossed human-solve boundary, and what would block the second
  solver run. Everything else waits for this package
  ([the owner's decision of 31 December 2026](../../wiki/decisions/owner-decisions-2026-12-31-lessons-and-faults.md); `AGENTS.md`, "Reads and repairs",
  rule 3). Until then nobody repairs a row singly, however small it is.
- **Minor faults too: a reading, to be confirmed.** Measure 3 in section 7 of [the plan](stage3-plan.md) lets the owner decide on each minor fault. The
  decision is newer and speaks of all the others together, so this page repairs the minor ones of this list too. The owner is asked only where a repair
  would change a look, a word or a sound that they chose, or a frozen contract. The integrator confirms or changes this with the list.

## When

| Step | When | What |
| --- | --- | --- |
| 1. Read in | The integrator hands the list over | The rows go into the ledger, sorted by place. No repair |
| 2. Look again | Stage 2 is frozen | Each row is tried on the frozen commit, since the art round and the second run lie between |
| 3. Repair | After step 2, before [S3-10](stage3-packages.md#s3-10-fix-the-build-under-test) | First behind the window, then the places side by side |

Round 1 then plays the repaired build and does not find the same faults again.

## How the list is read in

1. **One ledger.** Each row becomes a finding in `stage3-ledger.json` ([S3-20](stage3-packages.md#s3-20-the-daily-triage)), with three fields more: `place`,
   `smallest` (the smallest repair, in one line) and `from` (the read, run or page that found it). Whoever writes the ledger first adds its test. The list
   itself is not kept beside it.
2. **Nothing is lost.** A missing field is looked up in the source of the row, and the row is not sent back. The rows are counted: as many as were handed
   over, those marked `same as F-...` included.
3. **Compare** with what the repository holds: the small points in `wiring-2/reads/` and in section 6 of `wiring-2/W9.md`, the reads of the ADR round,
   [stage3-leads.md](stage3-leads.md), and `tools/stage3/player_findings.json` as renewed that day. What the list lacks is named to the integrator.
4. **Out of the list** go, on the same day and to the integrator: a row that is one of the five kinds after all (it is repaired at once), and a wish for
   something new (stage 3 adds no feature).
5. **One cause, one repair.** Rows with the same cause in several places become one repair in the layer that they share. When the same kind of fault has
   been patched before, the structure is changed (`AGENTS.md`, "Reads and repairs", rule 4).

## How it is split

**By place, not by kind of fault.** A place is a part of the window by its id in `Parts.All` (`tools/looklab/app/Chrome/Model/Parts.cs`). One helper has a
place with all its rows, and nobody else edits its files meanwhile. That file and `adr-round/WINDOW.md` come to main with the ADR round.

| Order | Helper for | Files | Tests |
| --- | --- | --- | --- |
| First | Behind the window: one for each crate with rows, one for the host | `rust/<crate>/`, `renderer/bridge/host/` | `cargo test` of that crate |
| First | The frame and all shared files, as `adr-round/WINDOW.md` lists them | the frame, the key map, the words, the command table | as the next line |
| Then, side by side | The parts, grouped as in the ADR round's P1 to P13 | the part's model, control and adapter | `python tools/looklab/check.py`; for what only the window shows, a script in `renderer/shell/d02_scripts/` |
| Beside them | Tools and texts outside the program | the tool's folder | its own test |

- A row that touches two places goes to the place where its cause lies. A line that a helper needs in a shared file goes to the helper of the frame.
- A place with many rows stays with one helper, in several steps. A place with one or two rows is joined to its neighbour.
- Each place joins the common branch as soon as it is green, and the others take it in. Nobody joins everything at the end.

**What a helper does,** for each row: write the test and see it red on the commit before the repair; make the smallest repair; see it green. A test for
what only the window shows is played on the unrepaired build first. Where no test can turn red, the row goes back to the integrator with the reason. A
repair that makes an entry of the catalogue player go as stated takes that entry out of `player_findings.json` in the same commit, or the player turns
red. Everything else is as in [S3-21](stage3-packages.md#s3-21-repair-one-fault): two tries, no feature, no change beside the row.

**One read for each place,** by somebody who did not write it, and a second one only for the repairs of what it found. Its small points go into the ledger
and do not send the place back.

## Done means

- Every row that was handed over has an end: `repaired`, `same as F-...`, `no fault` with the command that shows it, or `left by the owner`. None is
  `open`. A row that nobody could show after an hour stays `unconfirmed` and is named in the exit record.
- The counts agree: rows handed over, and rows with an end or named as unconfirmed.
- Every `repaired` row names its commit and its test, and the commit says that the test was red before.
- On the joined branch the checks of every area that was touched pass once, and the player has no line that it does not expect.
- What only the window can show is on the list of round 1's first night, by the name of its script. Until that night the row says so.
