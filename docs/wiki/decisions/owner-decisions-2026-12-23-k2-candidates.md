---
id: owner-decisions-2026-12-23-k2-candidates
type: decision
status: verified
visibility: public
summary: Owner decision of 23 December 2026 on the Hyperspeedcube study - its ten candidates H1 to H10 enter the K2 plan, an unbuilt row refuses with a plain reason instead of K2's row name, camera and view-filter steps stay outside both histories in 1.0, and PresentMon is installed on the borrowed machine.
related: [owner-decisions-2026-12-23-final-sprint, owner-decisions-2026-12-09-d03-acceptance, owner-decisions-2026-12-09-k2-waits-for-taste-lab, owner-decisions-2026-12-07-k2-plan]
supersedes: []
claims:
  - {id: k2-candidates-listed, evidence_kind: decision, checked_at: 2026-12-23}
  - {id: k2-candidates-unbuilt-rows, evidence_kind: decision, checked_at: 2026-12-23}
  - {id: k2-candidates-camera, evidence_kind: decision, checked_at: 2026-12-23}
  - {id: k2-candidates-tools, evidence_kind: decision, checked_at: 2026-12-23}
---

# Owner decision: what K2 takes from the Hyperspeedcube study (23 December 2026)

The [study](../../progress/1.0/k2-hsc-comparison.md) compared Hyperspeedcube 2.0 with ADR-D03 and put four questions to the
owner. After reading the ten candidates one by one, the owner took the recommended option of each. This starts no K2 work:
K2 still waits for the reduced Taste Lab selection and the owner's word
([decision](owner-decisions-2026-12-09-k2-waits-for-taste-lab.md)).

## All ten candidates enter the K2 plan (k2-candidates-listed)

H1 to H10 go into the [K2 plan](../../progress/1.0/k2-plan.md) at the steps the study names: H6 in step 2; H1 to H5, H8 and H9
in wiring round 1; H7 and H10 in art and refinement; H1 again at run 2's entry gate. The study's text defines each. Its costs
are estimates.

## An unbuilt row refuses in plain words (k2-candidates-unbuilt-rows)

ADR-D03.2 and ADR-D03.44 are read as follows. The row stays offered, and its reason says in plain words why it cannot run and
what the solver can do instead. It does not name K2's row, which means nothing to a solver.

## Camera and view filter stay outside both histories in 1.0 (k2-candidates-camera)

This amends ADR-D01.14, which put them in the layout history, and settles its conflict with the command table's CM.20 and with
ADR-D03.41. K2 wires Reset view (`view.reset`, the R key) as the way back from an unwanted camera turn.

## Tools (k2-candidates-tools)

PresentMon 2.6.0.0 is installed for the frame-rate gate. It needs administrator rights, so the owner confirms the installer on
the machine. The Antigravity command line is not installed; the desktop app stays in use.
