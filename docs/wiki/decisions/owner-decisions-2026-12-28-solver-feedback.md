---
id: owner-decisions-2026-12-28-solver-feedback
type: decision
status: verified
visibility: public
summary: Owner decision of 28 December 2026 on the solver agent's feedback - it mainly proposes changes to the ADRs, the UI and the UX, large ones included, and the mechanism changes only a little.
related: [owner-decisions-2026-12-25-solver-run-first-feel, owner-decisions-2026-12-28-run-1-order, owner-decisions-2026-12-27-solver-runs]
supersedes: []
claims:
  - {id: design-changes-first, evidence_kind: decision, checked_at: 2026-12-28}
  - {id: mechanism-stays, evidence_kind: decision, checked_at: 2026-12-28}
---

# Owner decision: what the solver agent's feedback is for (28 December 2026)

## It proposes changes to the design (design-changes-first)

The solver agent's feedback mainly proposes changes to the ADRs, the UI and the UX. Large changes are included, also those that would change an
accepted ADR. A proposal changes nothing by itself: the owner chooses among them in the art and refinement round after the first run.

## The mechanism changes only a little (mechanism-stays)

The [form of the report](../../progress/1.0/k2-first-feel.md) keeps its ten places, its moments and its second reader. As the integrator carries the decision out, the
ten places go to the design, things that are plainly broken get a list of their own and are closed before the second run, and each proposal names the ADR clause that it would change.
