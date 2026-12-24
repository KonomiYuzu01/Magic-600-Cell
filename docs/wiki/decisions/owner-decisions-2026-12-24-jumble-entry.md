---
id: owner-decisions-2026-12-24-jumble-entry
type: decision
status: verified
visibility: public
summary: Owner decision of 24 December 2026 - a new session lets the solver choose the standard or the jumbling puzzle, on top of the existing switch; the interface separates solving Jumble from research data clearly; look and wording wait for the owner's picks; the Lean export is marked experimental in 1.0, and the Lean theory is built completely at least once before the release.
related: [owner-decisions-2026-10-09-jumbling, owner-decisions-2026-12-24-k2-wiring-now]
supersedes: []
claims:
  - {id: jumble-entry-choice, evidence_kind: decision, checked_at: 2026-12-24}
  - {id: jumble-research-names, evidence_kind: decision, checked_at: 2026-12-24}
  - {id: lean-export-experimental, evidence_kind: decision, checked_at: 2026-12-24}
  - {id: lean-build-before-release, evidence_kind: decision, checked_at: 2026-12-24}
---

# Owner decision: the Jumble entry, two clear names and Lean (24 December 2026)

The words are the owner's, translated: "I approve these two, the entry and the names."

- **Entry (jumble-entry-choice).** A new session lets the solver choose the standard puzzle or the jumbling one. Until now only the launch
  argument `--puzzle jumble-on` chose it. Underneath, the session still commits `jumble.on` at its start, so decision 7 of
  [9 October](owner-decisions-2026-10-09-jumbling.md) stands: Jumble is a state of a session, not a separate kind of session.
- **Names (jumble-research-names).** The interface separates solving Jumble from research data clearly.

How the entry looks is one question on the owner's pick page, and the wording of the names is settled with the other picks
([decision](owner-decisions-2026-12-24-k2-wiring-now.md)). The [wiring plan](../../progress/1.0/k2-wiring-1-plan.md) says which package
does which part.

Shortly after, the owner approved two points on Lean: "I approve these two as well, the Lean export and the Lean build."

- **Export (lean-export-experimental).** `research.obligation.export` is marked experimental in 1.0. Its extension comes later, and the
  one-way export of LB5.18 and RTE.28 does not change. The word on the screen comes with the picks.
- **Build (lean-build-before-release).** `research/lean/full600-theory` is built completely at least once before the release. This is the
  owner's yes that LB5.18 asks for before a project check runs Lean. Where Lean is installed was not discussed. It is not on the allowlist,
  so the owner is asked before any installation. The last recorded build is that of 6 December 2026
  ([record](../../../research/lean/full600-theory/LP6/README.md)).