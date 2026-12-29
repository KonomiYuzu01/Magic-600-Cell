---
id: core-interface-12-gate-2026-12-28
type: evidence
status: verified
visibility: public
summary: The full frame-rate gate of the render core with interface 12 (an earlier state of a solve in a pane) and the focus layer's three ways of drawing what is left out. All twelve runs of the four gate scenes met the bars on an NVIDIA GeForce RTX 4080 SUPER, at native resolution, without frame generation or upscaling.
related: [renderer-freeze, owner-decisions-2026-12-09-k2-render-core]
supersedes: []
claims:
  - {id: i12-gate-w3, evidence_kind: performance, path: work/experiments/core-interface-12-gate-20261228/results/w3-summary.json, sha256: a1a665fb530a3461299d2af0f3b24f6e30673ee8b6304e50a245bd8ef3fb76ec, checked_at: 2026-12-28}
  - {id: i12-gate-s4, evidence_kind: performance, path: work/experiments/core-interface-12-gate-20261228/results/S4-summary.json, sha256: bf3c1bda2ea472228217c18675b84bda704c3a959df520428353b6afeedb8941, checked_at: 2026-12-28}
  - {id: i12-gate-i-a, evidence_kind: performance, path: work/experiments/core-interface-12-gate-20261228/results/I_a-summary.json, sha256: 5639d185e49ef9708e85486ca1c0045b7269ec4bfa1d39c3fa4186d904cd1bf5, checked_at: 2026-12-28}
  - {id: i12-gate-i-b, evidence_kind: performance, path: work/experiments/core-interface-12-gate-20261228/results/I_b-summary.json, sha256: adc6155fb1fb25ff850db3001ed602f36a28ca1b7a373699fd297c39e1617490, checked_at: 2026-12-28}
  - {id: i12-gate-reference-panes, evidence_kind: performance, path: work/experiments/core-interface-12-gate-20261228/results/reference-panes.json, sha256: e71f3d94b743f1057e1590b68b4a20424eb6588f0557bf7e68eefb0a026ff13c, checked_at: 2026-12-28}
---

# The frame-rate gate of the core with interface 12, 28 December 2026

The render core changed in wiring round 1: a pane may show an earlier state of the solve (interface 12), and the pieces outside the
focus layer are shown, faded or hidden. Each change of the core is measured by the full gate (`docs/wiki/decisions/renderer-freeze.md`).

**Result: met.** Each scene ran three times from a cold start, 180 seconds measured after 10 seconds of warm-up, by PresentMon.
The bars are an average of at least 30 frames a second and a 99th percentile of at most 33.3 ms, in every run and pooled.

| Scene | Frames a second, three runs | 99th percentile in ms, three runs | Highest video memory |
| --- | --- | --- | --- |
| `w3`, the whole puzzle in motion | 279.9 / 279.7 / 279.6 | 3.67 / 3.67 / 3.69 | 202 MB |
| `wj` with fixture `wj-s4`, Jumble | 279.9 / 279.8 / 279.9 | 3.69 / 3.69 / 3.69 | 210 MB |
| `wj` with fixture `wj-i-a`, Jumble | 279.9 / 279.8 / 279.8 | 3.69 / 3.69 / 3.69 | 209 MB |
| `wj` with fixture `wj-i-b`, Jumble | 279.7 / 279.9 / 279.9 | 3.69 / 3.69 / 3.69 | 209 MB |

The longest single frame of all twelve runs took 28.1 ms.

Panes with an earlier state beside the live one, `w3`, one run each (not part of the gate):

| Panes with an earlier state | Frames a second | 99th percentile in ms | Highest video memory | From the choice to the display |
| --- | --- | --- | --- | --- |
| 1 | 279.9 | 3.65 | 263 MB | 10.0 ms |
| 2 | 279.9 | 3.65 | 255 MB | 10.1 ms |
| 3 | 279.9 | 3.69 | 253 MB | 13.6 ms |

- **One run more was refused.** In a third run of `wj-i-a` PresentMon lost about 18 ms of events, some five presents of each swap chain,
  while the program's own trace and its list of presented frames have no gap there. The acceptance script refused the run, it counts for
  nothing, and the scene was run again.
- **Unattended:** nobody watched the runs; the script samples every 100 ms whether the window is visible.
- **Graphics card:** NVIDIA GeForce RTX 4080 SUPER, which counts for this gate (owner, 23 December 2026). The RTX 4070 Laptop GPU was not
  measured with this core.
- **Display:** 2560 by 1440 at 280 Hz with vsync on, so the numbers stand at the display's limit and say nothing of the reserve.
- **What it does not show:** the product's window with its panels, long sessions, and light effects that are not built yet.
- **Build:** one build in all runs, identity `5be0b9618ff4e570`.
