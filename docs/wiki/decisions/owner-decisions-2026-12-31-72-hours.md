---
id: owner-decisions-2026-12-31-72-hours
type: decision
status: verified
visibility: public
summary: Owner decisions of 31 December 2026 for the 72 hours up to 3 January 2027 - the order of the work, who takes what share, cloud sessions for headless work, how the Claude API credit is used, and that the formal run 2 moves to the owner's RTX 4070 laptop
related: [owner-decisions-2026-12-31-styles, owner-decisions-2026-12-31-second-picks, owner-decisions-2026-12-29-after-run-1, owner-decisions-2026-12-27-solver-runs, owner-decisions-2026-12-24-no-deadline]
supersedes: []
claims:
  - {id: hours-order, evidence_kind: decision, checked_at: 2026-12-31}
  - {id: hours-shares, evidence_kind: decision, checked_at: 2026-12-31}
  - {id: hours-api, evidence_kind: decision, checked_at: 2026-12-31}
  - {id: hours-run-2, evidence_kind: decision, checked_at: 2026-12-31}
---

# Owner decisions: 72 hours of full work (31 December 2026)

The development PC with the RTX 4080 Super is available until 3 January 2027. The owner asked for full work until then. This is a wish for speed and lowers no bar: no check, read or acceptance condition is dropped ([decision](owner-decisions-2026-12-24-no-deadline.md)).

## The order (hours-order)

1. The last drawings of the four new styles, so that the owner can fix the direction.
2. The repair groups A to D, the shader work, the additions to 600 Cell Script, and their tests.
3. The ADR changes.
4. The art round's colouring.
5. The driver for the second solver run, with every effort that the run passes.
6. Wiring round 2, as far as it goes.
7. Stage 3 written out as task packages.

## Who takes what (hours-shares)

Claude takes about 80 % of the work, Antigravity 15 % and Astra 5 %. When the PC's processor is full, headless work goes to cloud sessions, each on a branch of its own that the integrator reads and merges.

## The Claude API credit (hours-api)

USD 223 of credit, each item under a hard cap in code. Run 2 itself runs on the subscription.

| Use | USD |
| --- | --- |
| Carry run 2 on when the subscription's quota ends in the middle of it | 80 |
| Batch reads of the code and the scenarios in stage 3 | 50 |
| A second model that checks run 2's pictures | 40 |
| Practice plays of short units, to find the driver's faults before run 2 | 30 |
| Reserve | 23 |

The Gemini and ChatGPT ceilings of [27 December](owner-decisions-2026-12-27-solver-runs.md) stay as they are.

## Where run 2 runs (hours-run-2)

The formal run 2 runs on the owner's own laptop (RTX 4070 Laptop GPU), after these 72 hours. This changes the place that was set on 23 December. The PC with the RTX 4080 Super runs the unscored trials: parts of both long units, played by the frozen driver.
