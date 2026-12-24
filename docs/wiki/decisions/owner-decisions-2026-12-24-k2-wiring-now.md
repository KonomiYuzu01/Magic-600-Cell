---
id: owner-decisions-2026-12-24-k2-wiring-now
type: decision
status: verified
visibility: public
summary: Owner decision of 24 December 2026, later the same day - the part of K2's wiring that the owner's picks do not affect starts at once, beside the picking; P0 and P1 come first, then P2, P3, P8 and C1 side by side; icons, layout, look and wording wait for the picks; the benchmark tasks, the reference scripts and the hand-over packet are made at the same time.
related: [owner-decisions-2026-12-24-k2-planning-first, owner-decisions-2026-12-24-k2-start, owner-decisions-2026-12-11-customisation-overlay, owner-decisions-2026-12-09-d03-acceptance]
supersedes: []
claims:
  - {id: k2-wiring-now, evidence_kind: decision, checked_at: 2026-12-24}
  - {id: k2-wiring-now-order, evidence_kind: decision, checked_at: 2026-12-24}
  - {id: k2-picks-hold-the-look, evidence_kind: decision, checked_at: 2026-12-24}
  - {id: k2-benchmark-now, evidence_kind: decision, checked_at: 2026-12-24}
---

# Owner decision: the wiring that no pick affects starts now (24 December 2026)

Earlier the same day the owner had decided that K2's wiring starts only after the picks
([decision](owner-decisions-2026-12-24-k2-planning-first.md)). In the afternoon the owner changed that point. The words are the owner's,
translated: "I change my decision of 24 December: the wiring that the picks do not affect starts now, and I pick on the page at the same
time."

## What starts, and in which order (k2-wiring-now, k2-wiring-now-order)

The packages are those of the [wiring plan](../../progress/1.0/k2-wiring-1-plan.md).

1. P0 and P1 first.
2. Then P2, P3, P8 and C1 side by side.

P4 and everything after it is not named, so it still waits for the picks.

## What waits for the picks (k2-picks-hold-the-look)

Icons, layout, look, wording "and so on" are touched only after the owner has finished picking. The packages above therefore add no new
icon, style, layout or screen text of their own beyond what a defect's fix needs: a sentence that is false or that gives a task's answer
away is corrected in the plainest form, and the picks decide its final wording.

## What is made at the same time (k2-benchmark-now)

The benchmark tasks, the reference scripts and the hand-over packet for the solver agent. Nothing is spent on a solver run by this; the one
reported estimate and the owner's yes still come first.

## The integrator's reading, which the owner may correct

ADR-D03's acceptance ruled that wiring starts after the device sitting has passed
([decision](owner-decisions-2026-12-09-d03-acceptance.md)). The owner's new word starts these packages now, so they start before the
sitting. The sitting itself stays open, and nothing here counts as its evidence.

## What stays as it was

One writer for each set of files, the checks of each changed area, and one read by a model that did not write the change. The rest of the
[earlier decision](owner-decisions-2026-12-24-k2-planning-first.md) stands.
