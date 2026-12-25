---
id: owner-decisions-2026-12-24-solver-run-expert
type: decision
status: verified
visibility: public
summary: Owner decision of 24 December 2026 - what the expert level of the solver-agent runs must do; the standard puzzle is solved orbit first with as much scripted automation as the human-solve boundary allows and passes on automation and total time; the jumbling puzzle is studied at heights 4, 6 and 8 with the canvas and 600 Cell Script and passes on a result that generalises; the standard puzzle's thresholds are at least 95% prepared by the solver's own scripts, at most 900 commits and at most 100 hours.
related: [owner-decisions-2026-12-06-solving-aid-boundary, owner-decisions-2026-11-26-adr-d02-a4, owner-decisions-2026-12-24-k2-start]
supersedes: []
claims:
  - {id: expert-both-units, evidence_kind: decision, checked_at: 2026-12-24}
  - {id: expert-standard, evidence_kind: decision, checked_at: 2026-12-24}
  - {id: expert-standard-thresholds, evidence_kind: decision, checked_at: 2026-12-24}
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

## The standard puzzle's thresholds (expert-standard-thresholds)

Set by the owner later the same evening, as recommended. One played solve passes when all three hold:

- the solver's own scripts prepared at least 95% of the factors, which are the conjugated three-cycles and frame corrections;
- the whole solve took at most 900 commits;
- the total time of a person, thinking and scripting included, is at most 100 hours.

The numbers were calculated, not measured. A test on the real host comes first, whether one preview can hold enough factors.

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

How the time of a person is modelled, how the rest of the solve is repeated from what the agent has shown, and the exact pass list of the
jumbling puzzle are the integrator's draft in the working document. The upper bound of 3,000 hours of
[26 November](owner-decisions-2026-11-26-adr-d02-a4.md) is not changed; the 100 hours are the test of this unit.
