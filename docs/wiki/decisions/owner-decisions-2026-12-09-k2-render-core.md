---
id: owner-decisions-2026-12-09-k2-render-core
type: decision
status: verified
visibility: public
summary: Owner decisions of 9 December 2026 - the six render-core interface changes that ADR-D03 section 9 listed for the owner's acceptance (two states in one pane, reference pose slots, the per-piece style slots, more than one revision in a frame, more than four panes, arrows anchored in the scene) are accepted under PHS.52 and built in K2, each measured by the full frame-rate gate on the owner's machine; and a record of an owner decision goes onto main without a pull request.
related: [renderer-freeze, owner-decisions-2026-12-07-adr-d03-a4, owner-decisions-2026-12-09-d03-acceptance, owner-decisions-2026-11-30-sprint]
supersedes: []
claims:
  - {id: k2-core-changes-accepted, evidence_kind: decision, checked_at: 2026-12-09}
  - {id: decision-records-without-pull-request, evidence_kind: decision, checked_at: 2026-12-09}
---

# Owner decisions on K2's render-core changes and decision records (9 December 2026)

## 1. The render-core changes of ADR-D03 section 9 are accepted for K2

ADR-D03 section 9 ([ADR-D03](../../architecture/1.0/design/adr/ADR-D03-canvas-ui-ux.md)) lists changes to the
frozen render core's interface. A later change to the core's interface or features needs the owner's acceptance under
PHS.52 ([renderer freeze](renderer-freeze.md), "Later changes"). The first change, a pan offset per view, was accepted
at A4 and merged ([decision](owner-decisions-2026-12-07-adr-d03-a4.md)). Each of the others was listed for the owner's
acceptance; without it, it stayed a K2 row with its gate run on the owner's machine. The D03 product overview put
them to the owner in that form.

On 9 December 2026 the owner accepted them for K2, as the overview described them:

1. Two states in one pane, for the split wipe (ADR-D03.17).
2. Reference pose slots, for history views and saved states (ADR-D03.16): about 1.2 MB per lattice state and at most
   12.8 MB in all.
3. The per-piece style slots (D02-18). The path that sends the styles again is fixed first. Then one additive step
   raises the slots (four more bits, or two words per piece at about 1.4 MB per revision), with a gate row that has
   every cue on.
4. More than one revision in a frame, for a log view beside a preview.
5. More than four panes.
6. Arrows anchored in the scene, for Cycles (ADR-D03.33).

What holds with them:

- They are built in K2. ADR-D03 is frozen and does not take them.
- Each is measured on the owner's machine by the full frame-rate gate: PresentMon on the RTX 4070 Laptop GPU, an
  average of at least 30 fps and a 99th percentile of at most 33.3 ms. The K2 plan runs that gate at the end of step 5
  and in run 2's entry gate ([K2 plan](../../progress/1.0/k2-plan.md)). A cloud GPU never stands in for it.
- This is PHS.52's owner acceptance for these six changes only. Any other change to the frozen core's interface or
  features still needs its own.

## 2. A record of an owner decision goes onto main without a pull request

The owner ruled that documentation-type decisions need no pull request, under the sprint's reduced process
([sprint rules](owner-decisions-2026-11-30-sprint.md)). The integrator applies it narrowly:

- It covers the record of an owner decision: its page here, the wiki index and log, and the lines of a plan that point
  to it.
- Such a record goes straight onto main once `python tools/wiki/lint.py` and `python tests/test_wiki_lint.py` pass.
- Code, hooks, the review wrapper, the installer, lockfiles, schemas and rule text (`AGENTS.md`, `CLAUDE.md`, the
  briefing and the guides) keep their pull requests and checks.
- This page records the ruling and changes no rule text: rule text that widens an agent's own authority is written by
  the owner (`AGENTS.md`, "Rule text").

This page is the first record that went onto main this way.
