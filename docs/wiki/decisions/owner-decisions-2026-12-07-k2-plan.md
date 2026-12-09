---
id: owner-decisions-2026-12-07-k2-plan
type: decision
status: verified
visibility: public
summary: Owner decisions on K2 - the order of 27 November 2026 (Taste Lab picks, A1 to A4, the complete greybox wiring after LP6, solver-agent run 1, the art with the refinement in one round, solver-agent run 2 at full volume, the promotion scripts, then the freezes) with the builder's four additions, and the additions of 7 December 2026 (run 2 must pass the first time, a rehearsal before it, both formal runs on the owner's machine, a second wiring round after the art, the art and refinement round as K2's largest step); together they replace the K2 part of the release order of 26 November 2026.
related: [owner-decisions-2026-11-26-release-order, owner-decisions-2026-11-28, owner-decisions-2026-12-01-nexus-cards, owner-decisions-2026-12-09-k2-render-core, owner-decisions-2026-12-09-k2-waits-for-taste-lab]
supersedes: []
claims:
  - {id: k2-order-2026-11-27, evidence_kind: decision, path: docs/progress/1.0/adr-d02-build-framework.md, checked_at: 2026-12-09}
  - {id: k2-additions-2026-12-07, evidence_kind: decision, path: docs/progress/1.0/k2-plan.md, checked_at: 2026-12-09}
---

# Owner decisions: K2's order (27 November 2026) and its additions (7 December 2026)

The K2 plan (`docs/progress/1.0/k2-plan.md`) said that the wiki would record both decisions at ADR-D03's exit. ADR-D03 was accepted and frozen on 9 December 2026 ([acceptance](owner-decisions-2026-12-09-d03-acceptance.md)), so they are recorded here. The plan holds the steps in full; the first decision's own text is in `docs/progress/1.0/adr-d02-build-framework.md`, "K2's order".

## 1. K2's order (27 November 2026, final)

- The reduced Taste Lab and the owner's picks come first.
- A1 to A4 writes the art work's script and the list of data still to wire, from the picks and the art hooks of ADR-D02 and ADR-D03.
- After LP6's release, the complete greybox wiring.
- Solver-agent run 1: smaller, but an acceptance of the complete program with its backend. It reports where the benchmark falls short and proposes refinements.
- The art in one round, with the refinement design and the new data wired in.
- Solver-agent run 2 at full volume, until the whole benchmark passes.
- The promotion scripts; then freeze 2.5 and stage 2's freeze.
- No solver run starts before ADR-D03 is complete.

The builder's four additions, which the owner took the same evening:

- The benchmark is fixed before run 1. After run 2, at most two fix-and-rerun loops follow; then the owner decides.
- Run 1 covers the six flows, Jumble on and off, research and the tool walk-through evaluation.
- In the art round, first the delta wiring and its six-flow checks, then the art and refinement landing, then one full frame-rate gate. Each art candidate carries its measured look cost.
- The API questions for the solver runs are asked once for both runs.

Added by the owner with them:

- Run 2's benchmark must pass, so the wiring and the refinement get the depth that needs.
- Only K2's two solver runs use the API, on Opus at effort max. Every other solver-agent run stays in the subscription.
- Fable writes the detailed hand-over packet that the API runs work from.
- The budget reservation is still the owner's to confirm before run 1 (`AGENTS.md`, API-team runs).

## 2. The additions of 7 December 2026

- Run 2, at full volume, must pass the first time. It confirms and does not discover: every task it measures has been shown to pass before it starts.
- A rehearsal runs before run 2.
- Both formal solver-agent runs, run 1 and run 2, run locally on the owner's machine.
- A second wiring round follows the art and refinement round.
- The art and refinement round is K2's largest step and gets the most depth.

## What it means

- K2's steps, in order: entry; the reduced Taste Lab (the owner); A1 to A4 for each K2 line, ending in K2's opening card; wiring round 1; solver-agent run 1; art and refinement; wiring round 2; an entry gate and a rehearsal; then run 2.
- Together the two decisions replace the K2 part (decision 5) of the [release order of 26 November 2026](owner-decisions-2026-11-26-release-order.md): the wiring comes before the art, and two solver-agent runs replace the one full run.
- Later decisions on K2: Nexus cards stay out of the program ([1 December 2026](owner-decisions-2026-12-01-nexus-cards.md)); the six render-core changes of ADR-D03 section 9 are accepted and built in K2 ([9 December 2026](owner-decisions-2026-12-09-k2-render-core.md)); no K2 work starts before the owner has finished the reduced Taste Lab selection, and the questions put to the owner that day go on K2's opening card ([9 December 2026](owner-decisions-2026-12-09-k2-waits-for-taste-lab.md)).
