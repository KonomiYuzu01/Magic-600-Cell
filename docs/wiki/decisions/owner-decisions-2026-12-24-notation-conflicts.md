---
id: owner-decisions-2026-12-24-notation-conflicts
type: decision
status: verified
visibility: public
summary: Owner decision of 24 December 2026 - nine conflicts between the proposed mathematical notation and frozen clauses are settled as recommended (cap numbers, "Both", N_c, orientation counts, the inverse sign, P M P′, the glossary's cell example, formulas in Plex Sans, "piece" protection); the written form of names and turns itself is not decided.
related: [owner-decisions-2026-10-02-design, owner-decisions-2026-12-24-k2-wiring-now]
supersedes: []
claims:
  - {id: notation-nine-settled, evidence_kind: decision, checked_at: 2026-12-24}
  - {id: notation-form-open, evidence_kind: decision, checked_at: 2026-12-24}
  - {id: notation-mathematician, evidence_kind: decision, checked_at: 2026-12-24}
---

# Owner decision: nine conflicts of the new notation (24 December 2026)

The owner asked that version 0.4's mathematical names come into 1.0, that many parts of the program be written in mathematical symbols,
and that the mathematician settle anew how each is written (notation-mathematician). The draft lists twelve conflicts with frozen clauses.
The owner decided nine of them, each as the draft recommends; the words are the owner's, translated: "settle these nine as recommended".

## What is settled (notation-nine-settled)

| Draft's number | Frozen text | Decision |
|---|---|---|
| 1 | D02.12, D02.32: caps count from 0 | A cap shows and accepts the number of its cell (`C151`); the kernel's index 150 stays in raw data |
| 3 | D02.22 and the glossary: the count A | The word "Both" on the screen, `A_c` in the theory |
| 4 | D02.14, D02.15, D02.22: `N_c` | Kept; `N(C92)` is added where a list names several caps |
| 5 | D01.77 and the glossary: groups C2, C5, D5, A5 | "2, 5, 10 or 60 orientations" on the screen; the group names stay in slot ids and theory |
| 6 | The glossary: `M⁻¹` | The inverse is `M′` everywhere |
| 7 | The glossary: a conjugate written with S | `P M P′`, with P for Prepare |
| 8 | The glossary's example of a cell, `C013` | `C14` |
| 10 | D01.47: notation in Lilex | Formulas are set in Plex Sans; no maths face is added |
| 11 | D01.65: "identity" as a kind of protection | The word "piece" on the screen |

These decisions win over the frozen text they name. Model identity, canonical ids and stored data do not change.

## What was not decided here (notation-form-open)

The owner decided these points later the same day ([decision](owner-decisions-2026-12-24-notation-form.md)).

- The written form of names and turns, such as `C3.bad`, `@C3.bad` and `C3(acb)`, is still a proposal.
- Conflicts 2 (heads of the repair columns), 9 (names in 6cs-1 programs) and 12 (a typed turn in the palette) wait for it.

## What follows

- The draft's independent read by Astra was still running when the owner decided. If it shows one of the nine to be wrong, that one goes
  back to the owner.
- The glossary and the clauses named above are corrected in one change after that read. Words on the screen change with the wording that
  the owner's picks settle ([decision](owner-decisions-2026-12-24-k2-wiring-now.md)).
- Package N1 of the [wiring plan](../../progress/1.0/k2-wiring-1-plan.md) starts when the written form is decided.
