---
id: owner-decisions-2027-01-02-build-first
type: decision
status: verified
visibility: public
summary: Owner decisions of the night of 2 January 2027 - until the project is finished a round builds first and repairs only when its building is completely done, repairs are written and compiled before anything is tested, stage 3 goes area by area, and a pull request that is red only because a check script itself is wrong is merged first
related: [owner-decisions-2027-01-01-workflow, owner-decisions-2026-12-31-72-hours]
supersedes: []
claims:
  - {id: build-first, evidence_kind: decision, checked_at: 2027-01-02}
  - {id: build-limits, evidence_kind: decision, checked_at: 2027-01-02}
  - {id: build-merge, evidence_kind: decision, checked_at: 2027-01-02}
---

# Owner decisions: build first, repair after, 2 January 2027

## The rule (build-first)

The owner set it in force until the project is completely finished. In this round almost all work builds the real product. Only lost work, wrong results, crashes, a crossed solve boundary and what blocks the second solver run are looked at. Any repair starts only when the building of the round is completely done. After that the repairs are written first, and every check and test runs only when the code is compiled. Stage 3 above all repairs first and tests after.

The reason: in the night before, hours went into small repairs, into looking for faults and into repeated checks, and the list of the product hardly moved.

## Three clarifications, approved by the owner (build-limits)

1. A program that does not compile or does not start is repaired at once, since nothing can be built on it. It is the only exception.
2. To make a new piece work in the program before it is joined is building, with one try after it compiles. What is wrong in parts that were joined earlier is repair and waits.
3. Stage 3 goes area by area: all repairs of one area, compile, test once, then the next area. Hundreds of repairs tested together at the end would not show which one turned a test red.

The price was named: faults pile up, so the plan keeps time for a block of repairs after the building, and the full run on main may be red meanwhile; it is noted, not chased. The rule stands in `AGENTS.md`, "Reads and repairs", item 6.

## A check script that is wrong itself (build-merge)

Where a pull request is red only because a check script is wrong, for example a count or a time limit, and no test of the program failed, it is merged first and the script is repaired with a later batch. The pull request names the red check and its cause. A failed test of the program still holds the merge.
