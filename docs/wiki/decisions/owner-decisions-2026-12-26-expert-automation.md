---
id: owner-decisions-2026-12-26-expert-automation
type: decision
status: verified
visibility: public
summary: Owner decision of 26 December 2026 on the standard expert unit of the solver runs - an orbit tool of the solver's own with eight requirements, thresholds for automation and convenience, and the weights of the benchmark's parts.
related: [owner-decisions-2026-12-24-solver-run-expert, owner-decisions-2026-12-06-solving-aid-boundary, owner-decisions-2026-12-26-wiring-priority]
supersedes: []
claims:
  - {id: orbit-tool, evidence_kind: decision, checked_at: 2026-12-26}
  - {id: automation-and-convenience, evidence_kind: decision, checked_at: 2026-12-26}
  - {id: benchmark-weights, evidence_kind: decision, checked_at: 2026-12-26}
---

# Owner decision: automation and convenience of the standard expert unit (26 December 2026)

## The orbit tool (orbit-tool)

The owner asked for measures of automation and convenience and gave an example: one extension in 600 Cell Script for restoring an orbit, with the
program's buffers and protection in view, a base of macros with a test of star operations, several ways to join them, and the way of each piece to
its place shown on the puzzle. It fits the program, works for every piece and makes finding one's way easier, above all for the eye. Other tools and
ways are welcome. The integrator wrote this down as eight requirements, T1 to T8, and the owner confirmed them.

## Automation and convenience (automation-and-convenience)

The three thresholds of [24 December](owner-decisions-2026-12-24-solver-run-expert.md) stay. The owner confirmed two more for automation and seven for
convenience. They stand in [k2-expert-units.md](../../progress/1.0/k2-expert-units.md), section 2. The solver has to think like a person who restores
the puzzle and to pass the benchmark; one script that runs through the puzzle without the solver looking is no pass.

## The weights (benchmark-weights)

The standard expert unit weighs 40 of 100, the jumbling expert unit 25, the solver and expert tasks 20 and the others 15. The points compare run 1 with
run 2 and order the findings. They never make up for a missed threshold.
