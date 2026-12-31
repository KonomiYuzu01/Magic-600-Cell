---
id: owner-decisions-2026-12-31-scripts-glsl-frame-rate
type: decision
status: verified
visibility: public
summary: Owner decisions of 31 December 2026 - an own script may ask for a filter preset, load a saved filter and bind either to a key; GLSL is written directly in a 600 Cell Script stage and is built together with the faults that the first trial of own stages on the real graphics card found; and the long frame-rate runs are dropped, so only the quick look of about two minutes stays.
related: [owner-decisions-2026-12-30-dark-styles-again, owner-decisions-2026-12-29-core-changes, owner-decisions-2026-12-27-solver-runs]
supersedes: []
claims:
  - {id: scripts-and-filters, evidence_kind: decision, checked_at: 2026-12-31}
  - {id: glsl-in-6cs, evidence_kind: decision, checked_at: 2026-12-31}
  - {id: no-long-frame-rate-runs, evidence_kind: decision, checked_at: 2026-12-31}
---

# Owner decisions: scripts and filters, GLSL, shorter frame-rate tests (31 December 2026)

## A script may set a filter (scripts-and-filters)

Three things that a script could not do become possible: switch to a filter preset, load a saved filter, and bind either of them to a key of one's own. The question goes on no page; it is built at once.

## GLSL in 600 Cell Script (glsl-in-6cs)

A GLSL shader is connected directly to `.6cs`. It is built together with the repair of what the trial on the real graphics card found.

## No long frame-rate runs (no-long-frame-rate-runs)

The long frame-rate tests that were still ahead are dropped.

## How the integrator carries it out

This part is the integrator's and not the owner's words.

- **Filters.** The script asks and the solver applies: a run ends in the same draft, with the same count, as a press on the preset's button, and Apply stays the solver's own press.
- **GLSL.** A stage may have a body of GLSL. The program parses it and turns it into the same checked definition as a stage in `.6cs`, so the ceilings on operations, loops and overdraw, the CPU reference and the picking stay as they are. GLSL reaches no compiler of the graphics card as raw text. The functions that ordinary GLSL needs (`sqrt`, `sin`, `cos`, `exp2`, `log2` and what is built from them) are opened with it, each with its stated error rule. This changes RPI.68 ("no path for raw shader code") and RPI.70 (only the first tier is open) in the [renderer contract](../../architecture/1.0/language/architecture/10-renderer-platform.md), which are amended when it is built. Textures, transparency, full-screen effects and compute stages stay out.
- **Frame rate.** Dropped are the full gate after the art round, the full gate at the entry of run 2, both about three and a half hours, and stage 3's long-session run. What stays is the quick look at the heaviest row, about two minutes, against the same bars: at least 30 fps on average and a 99th-percentile frame time of at most 33.3 ms. Nothing is claimed about the frame rate in long sessions.
