---
id: owner-decisions-2026-12-31-adr-round
type: decision
status: verified
visibility: public
summary: Owner decisions of 31 December 2026 for the round that carries out the ADR changes - one round with one check, and five points that the picks left open (a row of steps without a Draft or Direct switch, where a macro laid by hand stops, that the second window and the picture of the fourth direction belong to 1.0, which turns count after a dropped branch, when a reading cell runs again)
related: [owner-decisions-2026-12-31-second-picks, owner-decisions-2026-12-31-72-hours, owner-decisions-2026-12-06-solving-aid-boundary]
supersedes: []
claims:
  - {id: adr-round-one-round, evidence_kind: decision, checked_at: 2026-12-31}
  - {id: adr-round-five-points, evidence_kind: decision, checked_at: 2026-12-31}
---

# Owner decisions: the round of the ADR changes (31 December 2026)

## One round (adr-round-one-round)

The owner proposed that the ADR changes are made as one large task that is built and checked in a single round, so that nothing is changed back and forth. All clause texts are settled and read together first; then one skeleton of the window; then packages side by side, each read once by somebody who did not write it; then one joint check and one pull request.

## Five points (adr-round-five-points)

The [second picks](owner-decisions-2026-12-31-second-picks.md) left five points open. The owner took the recommendation for four of them and decided the third one otherwise. Work starts as soon as the clauses stand.

| Point | Decision |
| --- | --- |
| Several steps without a Draft or Direct switch (Q1.3 with Q5.4) | a turn shows its shadow first. The same key makes it when it stands alone; `+` keeps the step and starts a row; Enter makes the whole row |
| A macro laid on the puzzle by hand (Q7.4) | it stops at every place where it can lie and says which roles it holds there. It never stops only where it would solve: that would be a search by a built-in tool, which the [boundary of 6 December](owner-decisions-2026-12-06-solving-aid-boundary.md) excludes |
| The second window and the picture of the fourth direction | both are built for 1.0. The recommendation was to leave them for later; the owner did not take it: "1.0 does not cut its scope" |
| Turns of a dropped branch | the line that stands counts, and the record says beside it how many turns were tried elsewhere |
| A reading cell that runs again by itself (Q9.2) | only after the solver's own edit, and only a cell that the solver has run in this sitting; never after a turn, a commit or a reopening, and never a cell that prepares anything |

The last point reads the boundary of 6 December ("runs only when the solver starts it") for cells that only read; for everything else that sentence stands as it is.
