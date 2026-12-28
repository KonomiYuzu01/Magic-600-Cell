---
id: owner-decisions-2026-12-28-run-1-order
type: decision
status: verified
visibility: public
summary: Owner decision of 28 December 2026 on the order before the first solver-agent run - the program is finished first, the run may start before the remaining automatic judges stand, and they judge afterwards from the kept record.
related: [owner-decisions-2026-12-27-solver-runs, owner-decisions-2026-12-26-wiring-priority, owner-decisions-2026-12-24-no-deadline]
supersedes: []
claims:
  - {id: program-first, evidence_kind: decision, checked_at: 2026-12-28}
  - {id: judges-may-follow, evidence_kind: decision, checked_at: 2026-12-28}
---

# Owner decision: the order before the first solver-agent run (28 December 2026)

A reading of the code against the reference scripts of the eleven short tasks found parts that no package owned. Most of them lay between two packages: an
engine half and a window half were each tested, and nobody had played the task from start to end.

## The program comes first (program-first)

The first run does not start before the program's own parts for it are finished. A task counts as playable when a script plays its reference from
start to end in the real window and its private record is whole. This is done without a paid model, for each of the eleven short tasks, before the run.

## The remaining judges may follow (judges-may-follow)

The first run may be played before the automatic judges of M5, M6, M9, M10 and M11 and the checkers of the two expert units stand. They judge
afterwards from the kept record. The bar of each task stays as it is, and a unit without a verdict is reported as not judged, never as passed. A unit whose record lacks a
fact that its judge needs is played again within the first run's budget. For the second run every judge stands beforehand.
