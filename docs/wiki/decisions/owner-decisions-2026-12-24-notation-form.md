---
id: owner-decisions-2026-12-24-notation-form
type: decision
status: verified
visibility: public
summary: Owner decision of 24 December 2026 - the written form of names and turns (corner letters with the plain id or the number of moves beside them), three heads for the repair list, no names in the 6cs language, and a palette that finds names but runs no typed turn.
related: [owner-decisions-2026-12-24-notation-conflicts, owner-decisions-2026-12-24-k2-wiring-now]
supersedes: []
claims:
  - {id: notation-written-form, evidence_kind: decision, checked_at: 2026-12-24}
  - {id: notation-last-three, evidence_kind: decision, checked_at: 2026-12-24}
---

# Owner decision: how names and turns are written (24 December 2026)

Four points of the new notation were still open after [the nine of the same day](owner-decisions-2026-12-24-notation-conflicts.md). The
owner answered, translated: "all four as recommended".

## What is settled

| Point | Decision |
|---|---|
| The written form (notation-written-form) | Corner letters, with the plain id or the number of moves beside them: `O30.C3.bad · piece 1000`, `C3(acb) · 4 moves` |
| Conflict 2, the heads of the repair list (notation-last-three) | Three columns, "first turn", "neighbour's turn" and "last turn"; ADR-D02.32 is amended. The record and the order of the rows stay |
| Conflict 9, names in 6cs programs (notation-last-three) | The frozen language stays; the editor shows a name as a remark beside the id |
| Conflict 12, a typed turn in the palette (notation-last-three) | ADR-D03.52 stays: 1.0 finds names there and runs no typed turn |

The notation in full is [notation.md](../../progress/1.0/notation.md) and [notation-names.md](../../progress/1.0/notation-names.md). Model
identity, canonical ids and stored data do not change.

## What follows

- Package N1 of the [wiring plan](../../progress/1.0/k2-wiring-1-plan.md) can start: calculation, copy and reading back. Where and how a
  name appears waits for the owner's picks.
- ADR-D01.47, ADR-D02.12, .22 and .32 carry their amendments now. The program still shows the old words until N1 and the wording that the
  picks settle.
- Not checked: whether people read the names quickly at small sizes. Every name was read back to its one place on all 177,120 positions.
