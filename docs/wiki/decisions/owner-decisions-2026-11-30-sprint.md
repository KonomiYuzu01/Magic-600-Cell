---
id: owner-decisions-2026-11-30-sprint
type: decision
status: verified
visibility: public
summary: Owner decisions of 30 November 2026 for the release sprint - 1.0 is released before 20 December 2026; the Codex minimum is lifted and Codex reviews only large content, at most one round per item; Claude implements; Gemini assists within three budget pools; GCP runs heavy jobs on Spot instances; K2's two solver runs are packeted by Fable, run by Opus and assisted by Gemini; process chores are cut; the AGENTS.md and briefing pins are refreshed under FP.1. Later that evening the owner signed R5 as drafted, carried D02-CU-07 and D02-CU-08 to K2, and chose Gemini 4 Neon and Gemini 4 Carbon, both at thinking level High, with routine code reads on Neon.
related: [owner-decisions-2026-11-26-release-order, owner-decisions-2026-11-26-context-and-test-tiers, owner-decisions-2026-11-14]
supersedes: []
claims:
  - {id: sprint-target, evidence_kind: decision, checked_at: 2026-11-30}
  - {id: codex-large-content-only, evidence_kind: decision, checked_at: 2026-11-30}
  - {id: gemini-pools, evidence_kind: decision, checked_at: 2026-11-30}
  - {id: gcp-heavy-runs, evidence_kind: decision, checked_at: 2026-11-30}
  - {id: k2-solver-runs, evidence_kind: decision, checked_at: 2026-11-30}
  - {id: fewer-process-chores, evidence_kind: decision, checked_at: 2026-11-30}
  - {id: r5-signed, evidence_kind: decision, checked_at: 2026-11-30}
  - {id: d02-cu-07-08-to-k2, evidence_kind: decision, checked_at: 2026-11-30}
  - {id: gemini-models, evidence_kind: decision, checked_at: 2026-11-30}
---

# Owner decisions, 30 November 2026: the release sprint

**How the decisions came about.** On the evening of 30 November 2026 the owner sent the integrator a sprint directive
(in Chinese) and then corrected part of it in a second message. In short, translated:
1. The directive: release 1.0 before 20 December 2026 along the remaining line (ADR-D02 and ADR-D03, the IR line and
   LP6, K2, stage 3 acceptance and fixes, stage 4 promotion, packaging and release); cut routine ceremony (no seven-part
   packet for routine tasks, no multi-round text exchanges, no small process documents, the wiki only at milestone exits
   and frozen-contract changes); keep the bottom lines; use the official Gemini API in three budget pools and the GCP
   credit for heavy runs within hard boundaries; let gate rulings run on GPT-6.2 Astra; and schedule the findings of an
   external review.
2. The correction: "K2's two solver-agent runs still use a detailed hand-over packet written by Fable and are
   implemented by Opus, but Gemini should assist; GCP can be used as well; the Codex usage limit is lifted, but it only
   reviews large content, at most one round until I say otherwise, and not too much; the restrictions on documents and
   rules can be reduced a lot."

## Decisions

- **Target** (sprint-target): 1.0 is released before 20 December 2026. Moved on 11 December 2026 to before 3 January
  2027 ([decision](owner-decisions-2026-12-11-release-target.md)). The bottom lines stay: one integrator edits main
  and merges; the frozen invariants hold; headless results never stand in for Windows/DirectX evidence; nothing
  private, no DirectX DLLs and no keys leave the machine; the changed area's automated checks pass before merge.
- **Codex** (codex-large-content-only): the minimum of 14 November 2026 is lifted. Codex reviews only large content on
  GPT-6.2 Astra, at most one round per item until the owner says otherwise, and implements only when the owner asks.
  Gate rulings may run on either Astra (`tools/agents/codex_review.py`, commit cc03cda1).
- **Gemini** (gemini-pools): official API only, with the key read only from the environment. About GBP 71 in three
  pools: GBP 25 for reviews, debugging and multimodal UI checks, GBP 35 for solver-agent and stage 3 runs, and GBP 11 for
  stage 4 and reserve. Single calls need no ask; a long loop run gets its estimate reported once and a hard cap in code.
- **GCP** (gcp-heavy-runs): local work first. The credit pays for the stage 4 render, Linux CUDA work that cannot run
  locally, the clean-Windows package check and overnight heavy headless suites, on Spot instances with a maximum run
  duration, and never for Gemini. No private data or keys are uploaded, the public repository gets no self-hosted
  runner, and a cloud GPU never replaces the local D3D12 and PresentMon gate.
- **K2's solver runs** (k2-solver-runs): Fable writes the detailed hand-over packet, Claude Opus implements and runs
  them, and Gemini assists. The order of 27 November is otherwise unchanged.
- **Fewer process chores** (fewer-process-chores): routine hand-offs use a short brief; the wiki changes only at
  milestone exits and frozen-contract changes; the process budget is suspended; owner-stated rule changes are recorded
  in the wiki at the next milestone exit.

The rule text is `AGENTS.md` "Sprint rules", with matching lines in `CLAUDE.md`, the briefing and the guides (commit
c397b964). The same commit makes every hook and the status line run under `python -I` and adds the 1.0 code trees,
`rust/` and `renderer/`, to the critical paths (external review item P0-3).

## Later the same evening

Two answers in one question card from the integrator, in Chinese, each the recommended option (translated):
- **R5 signed** (r5-signed): the owner chose "sign as drafted (recommended)" for
  [ADR-R01 revision R5](../../architecture/1.0/renderer/ADR-R01-R5-jumble-rows.md). No Jumble renderer row is admitted
  on the numbers of the 27 November sittings. A row whose PresentMon reruns meet the unchanged gate is admitted on the
  integrator's record in R5.
- **D02-CU-07 and D02-CU-08 go to K2** (d02-cu-07-08-to-k2): the owner chose "carry to K2 (recommended)". Opening a
  research run's derived state in a free view and stepping the checker trace from Research
  are refused in ADR-D02 with the CR-17 refusal, and K2's greybox builds them on the real backend.

In a side session the same evening the owner chose the Gemini models (translated): "The ones to call: Neon and Carbon,
both at High; tell the main conversation and arrange each one's tasks properly."
- **Gemini models** (gemini-models): `tools/agents/gemini_call.py` and `tools/agents/gemini_models.json` send
  debugging, solver assistance and reads of large content to Gemini 4 Carbon, and routine code reads, UI checks, text
  checks, stage 3 batches and stage 4 copy to Gemini 4 Neon, every request at thinking level High. The key is read only
  from the environment, every call is checked against its pool before it is sent, and the spend ledger sits in the main
  checkout's ignored `work/loop-memory/`, so the pools hold across worktrees and sessions.

Later that night the first Carbon reads showed that thinking made about 70% of a read's cost, and Carbon's price
doubles on 1 December. Asked which model the routine critical-path reads should use, the owner answered "Neon at
High". Routine code reads (`code-read`) therefore run on Neon, and Carbon keeps large content (`deep-read`). The
wrapper follows a long answer across requests with the API's continuation token, bills the input each later request
resends at the cached-input price, and counts that resent output in the worst case it checks before a call.

## The rule-file pins

`AGENTS.md` and the briefing are inputs of the format packet, so their pins are refreshed under FP.1:
- `AGENTS.md`, SHA-256 `25032ece2fb4839bfaa40fc3f9a92c17a08ccc8a2141948d79552ad8267cd1cd` to
  `af4ac9c84e45365feda6fb0d5c98b7b5b7568ab19281ceb164a813ca0494e1f6`;
- `docs/development-guide/AGENT_BRIEFING.md`, SHA-256
  `e14175bb6123b01fba81fa53b5419fac3ad9da491d98499c80aa075f82cff262` to
  `ef9d43307025d410b59ca636870b0e75a27fcbcc729f14acb8099ebb4d213c48`;
- `input_commit`, `6a36a9356fa69c0351d331344e49c29269385ba1` to `c397b964365221b1c7c17f19b8ff69036f861b6a`, the last
  commit that edits them.

The packet cites none of the edited lines. The candidate files, `candidate_sha256` and every other pin are unchanged.
