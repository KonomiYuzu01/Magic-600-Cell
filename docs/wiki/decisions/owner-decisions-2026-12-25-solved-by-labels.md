---
id: owner-decisions-2026-12-25-solved-by-labels
type: decision
status: verified
visibility: public
summary: Owner decision of 25 December 2026 - a solve is complete when every labelled sticker is in its home slot; a puzzle whose colours alone are restored gets a smaller congratulation, and the pieces that are left are marked.
related: [owner-decisions-2026-12-25-k2-picks, owner-decisions-2026-12-24-solver-run-expert, owner-decisions-2026-12-06-solving-aid-boundary]
supersedes: []
claims:
  - {id: complete-by-labels, evidence_kind: decision, checked_at: 2026-12-25}
  - {id: colour-milestone, evidence_kind: decision, checked_at: 2026-12-25}
---

# Owner decision: what counts as a finished solve (25 December 2026)

## Complete means every label is home (complete-by-labels)

A solve is complete when each of the 259,800 labelled stickers is in its home slot. Only this gives the full congratulation.

## Colours restored first is a smaller milestone (colour-milestone)

Pieces that look alike can still be exchanged when every cell already shows one colour. A solve that gets there first:

- gets a smaller congratulation, which says that the colours are restored and how many pieces of the same colours are not in their own places;
- may stop there or go on, as the solver likes;
- has the pieces that are left marked.

The standard [expert unit](owner-decisions-2026-12-24-solver-run-expert.md) is still judged by labels. The time and the twists at the moment when the colours were restored are written down beside its result.

## How it is read

- The marks say which pieces are left and where each belongs. They choose no piece to begin with, no order and no move: the
  [solving-aid boundary](owner-decisions-2026-12-06-solving-aid-boundary.md) is unchanged.
- The integrator's reading, for the build: the colours are restored when every sticker lies in its home cell, as the kernel already counts for each orbit (`ProgressRow.color_solved`). The smaller moment follows the rules of the full one: it comes
  from a turn that the solver committed, never from a new solve, a reset, an import or a practice copy, and not a second time for the same occurrence. A commit that restores colours and labels at once gives only the full congratulation.

Its place in the work is the small part before run 1, with the window after a whole solve ([k2-wiring-1-plan.md](../../progress/1.0/k2-wiring-1-plan.md)).
