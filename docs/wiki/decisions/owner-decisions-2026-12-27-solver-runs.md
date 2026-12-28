---
id: owner-decisions-2026-12-27-solver-runs
type: decision
status: verified
visibility: public
summary: Owner decisions of 27 December 2026 on the two formal solver-agent runs - the budget and its split, the scale of each run, who plays and who reads, hands-on scripts for Astra and Gemini, what a solver's own script may read of a jumbled solve, and engine work of wiring round 2 beside the art round.
related: [owner-decisions-2026-12-24-solver-run-expert, owner-decisions-2026-12-26-expert-automation, owner-decisions-2026-12-26-wiring-priority, owner-decisions-2026-12-06-solving-aid-boundary, owner-decisions-2026-12-23-final-sprint]
supersedes: []
claims:
  - {id: run-budget, evidence_kind: decision, checked_at: 2026-12-27}
  - {id: gemini-share, evidence_kind: decision, checked_at: 2026-12-27}
  - {id: run-1-scale, evidence_kind: decision, checked_at: 2026-12-27}
  - {id: run-2-pass, evidence_kind: decision, checked_at: 2026-12-27}
  - {id: who-plays, evidence_kind: decision, checked_at: 2026-12-27}
  - {id: hands-on-scripts, evidence_kind: decision, checked_at: 2026-12-27}
  - {id: jumble-readings, evidence_kind: decision, checked_at: 2026-12-27}
  - {id: engine-beside-art, evidence_kind: decision, checked_at: 2026-12-27}
---

# Owner decisions: the two formal solver-agent runs (27 December 2026)

The owner set the budget and took the recommended answer on six questions, with one addition: Astra and Gemini get a short hands-on too.

## The budget of both runs together (run-budget)

These are ceilings, split 1:4 between the first and the second run.

| Source | Both runs | Run 1 | Run 2 |
| --- | --- | --- | --- |
| Claude Platform, Opus 5.6 | USD 100 | USD 20 | USD 80 |
| Gemini API, Gemini Neon | USD 50 | USD 10 | USD 40 |
| ChatGPT, Astra 6.3 | 7,000 Credits | 1,400 Credits | 5,600 Credits |

The two dollar amounts are stopped by code. The records of a Codex call hold no Credits, so there the number of calls is capped and the owner looks at the
balance before and after a run. The one cost estimate before run 1 stays.

## Where Gemini's share comes from (gemini-share)

Its USD 50, about GBP 37.8, are part of the existing GBP 71. No new money is added.

## The scale of run 1 (run-1-scale)

All short tasks. The standard expert unit plays three orbits, a small, a middle and a large one. The Jumbling expert unit plays height 4 only, but through to
a conclusion.

## What run 2 must reach (run-2-pass)

Each of the 22 short units and both whole expert units passes by itself. Nothing is averaged.

## Who plays and who reads (who-plays)

Only Opus 5.6 operates the program and is scored. Astra and Gemini each read every unit on their own: why something failed, how the first minutes feel, and what
they suggest.

## A short hands-on for Astra and Gemini (hands-on-scripts)

Each of them also tries the program briefly, by a complete script that is written beforehand: each press, each text and what must be seen. It is not scored and
is paid from their own share.

## What a solver's own script may read of a jumbled solve (jumble-readings)

It may read heights, counts, covers and the like of the open jumbled solve, to observe and to draw. A run that reads them prepares no preview and is given no repair
suggestions. This is a new version of the policy table, and it is built before run 1.

## Engine work beside the art round (engine-beside-art)

The engine halves of wiring round 2 may be built while the art round runs.
