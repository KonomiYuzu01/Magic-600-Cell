---
id: owner-decisions-2026-12-29-core-changes
type: decision
status: verified
visibility: public
summary: Owner decision of 29 December 2026 - two more changes of the render core are accepted under PHS.52, user shader stages in the product's frames and the real-time imitation of crystal.
related: [owner-decisions-2026-12-29-after-run-1, owner-decisions-2026-12-09-k2-render-core]
supersedes: []
claims:
  - {id: user-stages-in-product-frames, evidence_kind: decision, checked_at: 2026-12-29}
  - {id: crystal-imitation, evidence_kind: decision, checked_at: 2026-12-29}
---

# Owner decision: two more changes of the render core (29 December 2026)

Both were waiting in step 5 of the [K2 plan](../../progress/1.0/k2-plan.md) for the owner's acceptance under PHS.52. Asked whether both may be made, the owner agreed.

## User stages run in the product's frames (user-stages-in-product-frames)

A solver's own shader stage may run in the core's product frames, for one view at a time. It stays inside the bounds of the plan: only in a solver's own views, never in
Global or Local, off by default, written in `.6cs`, and with the ceilings that the gate has measured.

## The real-time imitation of crystal (crystal-imitation)

The core may be changed for the imitation of crystal in Local's looking scene and in the display scene. The solving scene keeps the glaze.

## What decides

Each is measured in the one full frame-rate gate of step 5. If user stages fail there, they are not in 1.0; if the imitation fails there, both scenes keep the glaze.
