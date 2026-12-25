---
id: owner-decisions-2026-12-24-solver-run-expert
type: decision
status: verified
visibility: public
summary: Owner decision of 24 December 2026 - what the expert level of the solver-agent runs must do; the standard puzzle is solved orbit first with as much scripted automation as the human-solve boundary allows and passes on automation and total time; the jumbling puzzle is studied at heights 4, 6 and 8 with the canvas and 600 Cell Script and passes on a result that generalises; the thresholds are still to be set.
related: [owner-decisions-2026-12-06-solving-aid-boundary, owner-decisions-2026-11-26-adr-d02-a4, owner-decisions-2026-12-24-k2-start]
supersedes: []
claims:
  - {id: expert-both-units, evidence_kind: decision, checked_at: 2026-12-24}
  - {id: expert-standard, evidence_kind: decision, checked_at: 2026-12-24}
  - {id: expert-jumbling, evidence_kind: decision, checked_at: 2026-12-24}
  - {id: expert-step-count-base, evidence_kind: decision, checked_at: 2026-12-24}
---

# Owner decision: the expert level of the solver runs (24 December 2026)

The owner set what the expert level of the two solver-agent runs has to show. The working form, with everything that is still a draft, is
[k2-expert-units.md](../../progress/1.0/k2-expert-units.md).

## Both puzzles (expert-both-units)

- The solver thinks thoroughly about the best way before it acts.
- It is a person who uses the program; the run is judged that way.

## The standard puzzle (expert-standard)

- The method is the existing one for the 600-cell, orbit-first block building.
- It tests how the present layout and the real functions automate the solve and shorten its time inside the present
  [human-solve boundary](owner-decisions-2026-12-06-solving-aid-boundary.md). Scripts may be written as freely as needed.
- The simpler functions are not neglected: direct twists, the advanced piece filter, and macros for the different cases.
- It passes when both the degree of automation and the total time reach their thresholds.

## The jumbling puzzle (expert-jumbling)

- The present research framework is used on fully scrambled states of different heights, such as 4, 6 and 8.
- The program's functions, the canvas above all, are used to observe; mathematical tools, which should be those of 600 Cell Script, and
  custom visual rendering turn the object of study into a mathematical problem. The run also shows how far the program carries the research.
- It passes only with research results at a particular height that have some generalising value.

## The number of steps (expert-step-count-base)

The integrator had used 194 million twists, the count of 0.4's own planner, as the size of a whole solve. The owner answered that the earlier
complete reproduction of the 600-cell solve already needs far fewer. The count is therefore not the base for the time or for the thresholds.
Which record the owner means is the integrator's reading, named in the working document.

## Still open

The thresholds for automation and total time. The working document holds a draft with a recommended, a stricter and a milder column; the owner
decides. The upper bound of 3,000 hours of [26 November](owner-decisions-2026-11-26-adr-d02-a4.md) stays until then.
