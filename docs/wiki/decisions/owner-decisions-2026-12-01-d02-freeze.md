---
id: owner-decisions-2026-12-01-d02-freeze
type: decision
status: verified
visibility: public
summary: Owner decisions of 1 December 2026 at ADR-D02's freeze - D02 freezes as it stands, without reruns; the Astra freeze review's open findings are answered after the merge (D02-CU-04 goes to K2 like D02-CU-07 and D02-CU-08, D02-05 becomes a record correction, the other ten are fixed in a follow-up pull request); the J0 reach-half driver goes into ADR-D03's solver-agent list and runs without model calls; the art-capacity probe and the level-game learning sequence continue without pull requests of their own.
related: [owner-decisions-2026-11-30-sprint, owner-decisions-2026-11-26-release-order]
supersedes: []
claims:
  - {id: d02-frozen, evidence_kind: decision, checked_at: 2026-12-01}
  - {id: freeze-review-dispositions, evidence_kind: decision, checked_at: 2026-12-01}
  - {id: d02-cu-04-to-k2, evidence_kind: decision, checked_at: 2026-12-01}
  - {id: d02-follow-ups, evidence_kind: decision, checked_at: 2026-12-01}
---

# Owner decisions, 1 December 2026: ADR-D02 freezes

**How the decisions came about.** The ADR-D02 fix round (30 November to 1 December) answered Astra's round-1
findings. On 1 December the owner decided, in Chinese (translated here):
1. "No reruns; once the problems are about fixed I freeze D02 at once."
2. On D02's freeze card: "Yes, freeze it like this. Write the program for the coverage part and put it in D03's Lean
   solver-agent list, with no quota spent when it runs; keep writing the remaining two evaluations (the art canvas and
   the level-based learning)." Then: "None of these three sessions needs a pull request."
3. After the integrator and the D02 session listed the twelve findings that the freeze review left open: "Carry it to
   K2, freeze D02 directly, and the three sessions opened earlier deliver results as soon as possible."

## Decisions

- **D02 is frozen** (d02-frozen): pull request 446 merged on 1 December 2026 at 01:10 UTC as `5263798a`, with the build
  as it stands. The PresentMon rerun sitting stays open (no Jumble row is admitted yet, under
  [ADR-R01 revision R5](../../architecture/1.0/renderer/ADR-R01-R5-jumble-rows.md)), and J0's reach half stays open by
  record. D02's art-hook list for K2's A1 to A4 is `docs/progress/1.0/adr-d02-art-hooks.md`.
- **The freeze review** (freeze-review-dispositions): one Codex round on GPT-6.2 Astra (call `20261201T003857Z-cb79e95b`,
  head `8ad261f6`), static only. Of round 1's 29 blockers and majors, 21 were fixed, 3 were deferred by the owner and 5
  were not fixed (D02-05, D02-08, D02-12, D02-18, D02-CU-04); the fix round added 7 majors (D02-NEW-01 to D02-NEW-07)
  and 2 minors. The review found no change to the full-profile mechanics, piece labels, model identity, the OV-5 policy
  or the human-solve boundary. Every finding is adopted:
  - D02-CU-04 goes to K2 (below);
  - D02-05 becomes a record correction: J0's find half rests on an audit of the researcher's actual reads, not on an
    enforced filesystem restriction, and later J0 runs get the restriction;
  - the other ten are fixed in a follow-up pull request, each with a test that reproduces its counterexample. Under the
    sprint rules there is no second Codex round; the follow-up gets the one critical-path read.
- **D02-CU-04 goes to K2** (d02-cu-04-to-k2): the product sample holds moving sets for the first nine repair rows only.
  K2's greybox computes each focused step's moving set live, as it does for D02-CU-07 and D02-CU-08.
- **Follow-ups** (d02-follow-ups): the J0 reach-half driver (no model calls when it runs, the frozen product build
  unchanged) goes into ADR-D03's solver-agent list; the one-flow art-capacity probe and the level-game learning sequence
  on paper continue. None of the three opens a pull request of its own; the integrator brings their commits to main.
