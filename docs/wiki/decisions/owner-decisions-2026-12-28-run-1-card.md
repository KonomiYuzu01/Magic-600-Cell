---
id: owner-decisions-2026-12-28-run-1-card
type: decision
status: verified
visibility: public
summary: Owner decision of 28 December 2026 on the question card before the first solver-agent run - limits and orbits of the long units, the scaled pass list, how work, inputs and sight are counted, one paid task, the ceilings, a start at any hour, and a person's time only before the second run.
related: [owner-decisions-2026-12-28-run-1-order, owner-decisions-2026-12-27-solver-runs, owner-decisions-2026-12-26-expert-automation, owner-decisions-2026-12-24-solver-run-expert]
supersedes: []
claims:
  - {id: long-unit-limits, evidence_kind: decision, checked_at: 2026-12-28}
  - {id: scaled-list, evidence_kind: decision, checked_at: 2026-12-28}
  - {id: time-before-run-2, evidence_kind: decision, checked_at: 2026-12-28}
  - {id: counting, evidence_kind: decision, checked_at: 2026-12-28}
  - {id: every-result-seen, evidence_kind: decision, checked_at: 2026-12-28}
  - {id: one-paid-task, evidence_kind: decision, checked_at: 2026-12-28}
  - {id: open-keeps-theme, evidence_kind: decision, checked_at: 2026-12-28}
  - {id: any-hour, evidence_kind: decision, checked_at: 2026-12-28}
  - {id: trial-before-run-2, evidence_kind: decision, checked_at: 2026-12-28}
---

# Owner decisions: the card before the first solver-agent run (28 December 2026)

The owner took every recommended answer of the card, with two changes: the units start directly and do not wait for the night, and a person's
thinking time is left to the second run. How the counts are carried out in detail is in [k2-expert-units.md](../../progress/1.0/k2-expert-units.md).

## Limits and orbits of the long units in run 1 (long-unit-limits)

| Unit | Decisions | Actions | Time | Plays |
| --- | --- | --- | --- | --- |
| Standard puzzle | 1,000 | 6,000 | 25 h | the orbits O06 (720 pieces), O22 (3,600) and O21 (7,200), in this order |
| Jumbling puzzle | 600 | 3,600 | 15 h | height 4 |

## What three orbits have to reach (scaled-list)

At least 95% of the factors are prepared by the solver's own scripts, as for the whole solve, and there are at most 60 commits. The 100 hours are a
forecast. The thresholds of the whole solve do not change.

## A person's time comes before run 2 (time-before-run-2)

The rates of a person's thinking, and the 30 minutes that the owner plays for them, come before the second run. So the first run gives no verdict on
time. Its record keeps every input, commit, script start, wait and preview, and the forecast is reckoned from it once the rates stand.

## How work, inputs, sight and a result are counted (counting)

- A saved macro of the solver's own that is applied by hand counts by its factors, the pieces that it brings home, and not by its turns.
- One key press, chord, click, drag or wheel turn is one input. A text typed into one field and confirmed is one.
- Whether a target was in sight is judged by a second model that sees the picture only.
- A result about jumbling has to hold on at least three states that the solver never saw. Three hidden states of height 4 exist. If one of them does
  not meet the conditions of the result, the result is "not covered", and more hidden states are made before the verdict.

## Every result was seen (every-result-seen)

The result of every commit must have stood on the screen, also between two quick turns.

## One paid task, and the ceilings (one-paid-task)

M3 alone is paid, at most USD 8 a play. M6 is played on the subscription with its whole entry, as are the other short tasks and both long units. The
effort is `medium` in both channels. With the estimate the owner approved run 1's ceilings: USD 20 of the Claude Platform, USD 10 of the Gemini API and
1,400 ChatGPT Credits.

## Opening a solve keeps the theme and the text size (open-keeps-theme)

Opening a solve brings back the arrangement and the density of its panels. The theme and the text size stay as they are at that moment. This is a small
amendment to ADR-D01.14, which counts theme and type among the steps of a solve's layout history. The first run does not depend on it.

## The units start at any hour (any-hour)

A unit of the first run starts as soon as it is ready. Nobody uses the machine while a unit plays.

## A partial trial before run 2 (trial-before-run-2)

Both long units are tried once in part before the second run, unscored and on the subscription.
