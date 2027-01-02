---
id: owner-decisions-2027-01-01-workflow
type: decision
status: verified
visibility: public
summary: Owner decisions of the afternoon of 1 January 2027 - the release is wanted before the end of the week to 10 January, fresh models reviewed the whole workflow and the owner set a new way of working, 1.0 comes out in one release with its full scope, what is left is written down as task packages, the rest of the solver driver waits for the round, and Astra is used as little as possible.
related: [owner-decisions-2027-01-01-card, owner-decisions-2026-12-31-72-hours, owner-decisions-2026-12-24-no-deadline, owner-decisions-2026-12-23-final-sprint]
supersedes: []
claims:
  - {id: flow-target, evidence_kind: decision, checked_at: 2027-01-01}
  - {id: flow-review, evidence_kind: decision, checked_at: 2027-01-01}
  - {id: flow-way, evidence_kind: decision, checked_at: 2027-01-01}
  - {id: flow-one-release, evidence_kind: decision, checked_at: 2027-01-01}
  - {id: flow-packages, evidence_kind: decision, checked_at: 2027-01-01}
  - {id: flow-astra, evidence_kind: decision, checked_at: 2027-01-01}
  - {id: flow-fable, evidence_kind: decision, checked_at: 2027-01-01}
---

# Owner decisions: the workflow and the release, 1 January 2027

## The target (flow-target)

The owner wants stage 4, packaging and releasing the whole program, to happen before the end of next week, Sunday 10 January 2027. This takes up a date again; [the decision of 24 December](owner-decisions-2026-12-24-no-deadline.md) had set dates aside. The owner has not cut the scope or lowered a bar with it.

## The review of the workflow (flow-review)

The owner finds the inner loop broken: far more time goes into testing and debugging than into writing. A fresh Gemini Neon, in the Antigravity app, and a fresh Astra, in the Codex app, each review the whole workflow alone, from the same folder of facts. Time and cost must fall substantially, even if the way of working changes completely. The integrator compared the answers and brought one plan.

## The new way of working (flow-way)

The owner decided it on the same afternoon. It holds from now on, and `AGENTS.md` "Sprint rules" has it as a rule:

- A piece of work takes at most 3 hours and is joined on the same day. At most three agents write at the same time.
- After a change, only what was changed is tested.
- After each join, a short way through the real window. The whole suites run on GitHub only, once each evening.
- What could lose work, give a wrong result or cross the human-solve boundary is read by somebody else before it is joined. The rest is read together once a day.

This replaces the one large pull request for the windows, the art round and the wiring windows.

## One release (flow-one-release)

The plan had offered a first version on 10 January with the rest in an update. The owner refused it: 1.0 is not split. It comes out once, with its full scope, and the order stays: the round, solver run 2, stage 3, stage 4. The integrator's estimate for that is 16 to 20 January 2027, so the 10th is not reached with it.

## What is left, as packages (flow-packages)

- Everything that is left of the windows, the art round, the wiring windows and run 2 is written down as task packages, so that nothing is forgotten: [the folder](../../progress/1.0/k2-round/README.md).
- What is left of run 2's driver is done after the round of windows, art and wiring.
- A check whose result is known is not run again.

## Astra (flow-astra)

Astra is used as little as possible from now on. Its work goes to Gemini Neon or to Claude. This replaces its share of the work and its part of run 2's budget in the earlier decisions.

## Fable and the API (flow-fable)

From the week of 4 January 2027 the work of Claude goes to Fable first, until its share of the week is used up. This lifts "Fable is no longer used" of 23 December 2026. The Claude API may be used when there is a fitting time; the ceilings and the split that the owner approved stay until they name another amount.
