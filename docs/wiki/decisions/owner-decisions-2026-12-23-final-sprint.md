---
id: owner-decisions-2026-12-23-final-sprint
type: decision
status: verified
visibility: public
summary: Owner decision of 23 December 2026 - the final sprint's models and division of work, the RTX 4080 Super as the machine for the frame-rate gate and both formal solver-agent runs, the USD 100 cap on Claude Platform, and a Hyperspeedcube 2.0 study before K2.
related: [owner-decisions-2026-11-30-sprint, owner-decisions-2026-12-07-k2-plan, owner-decisions-2026-12-09-k2-waits-for-taste-lab, owner-decisions-2026-12-11-release-target]
supersedes: []
claims:
  - {id: final-sprint-division, evidence_kind: decision, checked_at: 2026-12-23}
  - {id: final-sprint-gate-machine, evidence_kind: decision, checked_at: 2026-12-23}
  - {id: final-sprint-hsc-study, evidence_kind: decision, checked_at: 2026-12-23}
---

# Owner decision: the final sprint's division of work (23 December 2026)

On 23 December 2026 the owner set how the work is divided until 1.0 is released before 3 January 2027. Where it differs
from an older rule, it wins. The integrator recorded it as owner-dictated rule text (`AGENTS.md`, "Rule text").

## Models and division (final-sprint-division)

- **Claude Opus 5.6** is always the integrator. Only it edits main and merges.
- **Codex Astra 6.3** (`gpt-6.3-astra`, effort `xhigh`) takes a large part of the remaining work, technical and design
  decisions included. Codex credits may be used by default, and the limit of one round per item is lifted. It runs only
  on the ChatGPT sign-in, never on the paid OpenAI API.
- **Gemini** takes a small part, by default on `gemini-4-neon` at High thinking.
- **Simple work** goes to Gemini 4 Helium at High thinking or to `gpt-6.2-sol` at `xhigh`. The owner wrote
  `gemini-4-helium`; Google's documentation gives the id `gemini-helium`, which the tools use.
- **The Antigravity app** is used too. It gets clean task folders outside every checkout and never opens the repository.
- **Fable** is no longer used; Astra takes its planned work.
- **GCP** starts only for long or high-specification tasks, on Spot instances with a maximum run time.
- **Claude Platform** has USD 100, only for part of the solver agent, with a hard cap of USD 100 in code and one
  estimate reported before a run.
- Claude, Astra and Gemini work in parallel where they can. Each concludes on its own first, then they exchange and
  check each other. Evidence or an experiment settles a disagreement, never a vote.

## The machine for the gate and the formal runs (final-sprint-gate-machine)

- A pass of the frame-rate gate on an RTX 4080 Super counts. The thresholds do not change, the evidence names the GPU,
  and an acceptance script that takes `-Adapter` gets the adapter's full name.
- Both formal solver-agent runs run on the same machine.

## Before K2 (final-sprint-hsc-study)

- The owner finishes the reduced Taste Lab round.
- Claude, Astra and Gemini study Hyperspeedcube 2.0: its public development record, its design notes and its running
  interface, against ADR-D03. Ideas may be borrowed; code, icons and text are not copied. ADR-D03 stays frozen, and the
  proposals are candidates for K2 within the human-solve boundary.
- K2 does not start until the owner has read the study and said how to go on.

## What stays

The frozen invariants, "Ask the owner" and the privacy rules in `AGENTS.md`. Nothing under `work/loop-memory/`, no
personal database, private Taste Lab image or key goes to an external model or app.
