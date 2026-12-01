# ADR-R01 revision R5: the Jumble renderer rows

Status: **Signed by the owner on 30 November 2026**, the day it was written. It revises
[ADR-R01](ADR-R01-renderer-selection.md) under PHS.52
([chapter 12](../language/architecture/12-phases-and-conformance.md)), which ADR-R01's Consequences and the
[freeze record](../../../wiki/decisions/renderer-freeze.md) ("Later changes") require for a renderer feature after the
conditional freeze. ADR-R01's decisions stand; its status block only links here. The name is the renderer step R5 of
the [re-plan of 22 October 2026](../../../progress/1.0/replan-2026-10-22.md), the render contract revision for the
freeze.

Owner sign-off: signed as drafted, 30 November 2026. In the integrator's question card, in Chinese, the owner chose
"sign as drafted (recommended)" (translated), which also settles the item at the end of section 5. Recorded by the
integrator.

**Result: no row is admitted.** R5 judges the five renderer rows that ADR-D02 waits for against the unchanged renderer
gate, on the numbers of ADR-D02's two gate sittings of 27 November 2026 (build steps B19 and B24), all measured with
the GPU overclock off. Where those numbers cover a row they meet the gate's bars, but none of them is a gate
measurement yet: the frame times do not come from PresentMon, each row ran once for 60 s, and the records are under
review. Section 3 gives each row's verdict and section 4 what every rerun needs.

## 1. What R5 judges

The rows, from [ADR-D02](../design/adr/ADR-D02-jumble-research.md) and the
[feature matrix](../language/renderer-feature-matrix.md):

| Row | ADR-D02 | Matrix | What waits for R5 |
|---|---|---|---|
| 1. Chart presets of Global: the ring sheet | ADR-D02.8 to ADR-D02.10 | J05 | Until R5 admits a chart, Global keeps 600-cell-Full's projection chain. The ring sheet is the default chart; under a preset Global draws no sweep. |
| 2. The slice and stereographic stages | ADR-D02.17, ADR-D02.18 | J04, J05, J09 | The cut slice in Local, and the raw view, a cap-centred stereographic mode of Local that sweeps every twist of the named cap. |
| 3. Hopf rings | ADR-D02.9 | J05 | The second chart preset: 20 circles of 30 cells, turning with the camera. |
| 4. Per-piece styles | ADR-D02.20, ADR-D02.21, ADR-D02.23, ADR-D02.24 | J07, J09 | One per-pose tint channel (contact class, height, off-lattice), with B14's view style. |
| 5. The exposed-face tint | ADR-D02.25 | J10 | The contact-class tint of the exposed faces. |

The owner gave each chart variant its own R5 admission and gate row
([A4 answer, 26 November 2026](../../../wiki/decisions/owner-decisions-2026-11-26-adr-d02-a4.md), item 1).

The gate is unchanged ([renderer-candidates](../../../wiki/decisions/renderer-candidates.md); RPI.60 and RPI.79 in
[chapter 10](../language/architecture/10-renderer-platform.md)):
- the workload: all 259,800 sticker slots at full detail, the most complex turn animation, continuous operations and
  camera rotation;
- frame times recorded with PresentMon, the time between the core chain's presents
  ([LP3 exit, 20 November 2026](../../../wiki/decisions/owner-decisions-2026-11-20-lp3-exit.md), item 9);
- an average of at least 30 fps and a 99th-percentile frame time of at most 33.3 ms, each scene running for several
  minutes and repeated three times;
- native resolution and no frame generation, on the owner's RTX 4070 Laptop GPU (8 GB), peak VRAM at most about 7 GB;
- recorded with every run: power, the discrete GPU, the driver, the resolution, the refresh rate and vertical sync.

RPI.79 adds that an advertised combination of views passes the gate together in one run. The owner's reading of 27
November 2026 (33.3 ms is 1/30 s, so a p99 of two 60 Hz refreshes passes; section 6) changes no verdict here.

A row is admitted only when measured numbers cover it, under the gate's workload, and meet the gate as written. Every
other row is not admitted, and this revision says what it still needs.

## 2. The numbers of 27 November 2026

- **Sitting.** One owner sitting ran B19's rows (G1, G9, G2, G3) and B24's rows (G4, G5, G6, G7, G10, G11, G8) back to
  back, 19:48 to 21:50 UTC, on build `c9-product-1a6a967326354a35` (`claude/adr-d02-build` at `8b0b746d`). Every row
  exited with code 0 and is recorded as valid. The system log showed no GPU driver event during the sitting.
- **Evidence kind.** Actual Windows/Direct3D 12 measurement of the product shell on the owner's RTX 4070 Laptop GPU.
  No headless or synthetic result supports any number in this file.
- **Overclock: off for every number in this file.** The owner turned the GPU overclock off at about 19:47 UTC, before
  the first row ([owner decisions of 28 November 2026](../../../wiki/decisions/owner-decisions-2026-11-28.md), section
  4). The sitting's clock log confirms it: 1,446 samples, about one every 5 s, from 19:48:28 to 21:50:01 UTC. The
  maximum memory clock reads 8001 MHz, the stock value, in every sample; no memory clock reading is above 8001 MHz; and
  all 250 samples at full power (P0) read 8001 MHz. The log has no core-clock offset column, so the core clock's state
  rests on the owner's statement. Measurements of 25 and 26 November 2026 ran with the overclock on; R5 cites none.
- **Method.** One run per row: a 10 s warm-up, then a 60 s window. Frame times are the intervals between the core's
  confirmed presentations (its `presented` records, display times from the swap chain's frame statistics), not
  PresentMon's. The peak VRAM is the shell process's dedicated GPU memory, sampled every 0.25 s, in GiB (2^30 bytes).
  Every view draws full detail, 18,288,000 vertex evaluations per frame (RPI.31). The window had the display's native
  size, 2560 x 1600 (the shell's layout reports a 2560 x 1570 client area), held the foreground and was never topmost.
  Presentation was paced at 60 Hz, so the numbers show no headroom above 60 fps.
- **Not in the gate records.** The power source and mode, the discrete-GPU confirmation, the driver version, the
  refresh rate, the vertical-sync setting and the frame-generation state.
- **Review.** The results page has been under review since 27 November 2026, 22:13 UTC, and its result is recorded but
  not final until the checkers are fixed and the affected rows are rescored or rerun. The Astra round 1 findings that
  touch these rows:
  - D02-14: a stall across the window's start can drop out of the score;
  - D02-15: a row can pass without a VRAM reading;
  - D02-16: G3 counts certificate points without drawing their glyphs;
  - D02-17: G8's command leaves the core's simulation matrix off;
  - D02-18: the contact-class tint is lost on adoption, confirmed in the window;
  - D02-23: the gate record omits the build identity.

| Gate row | State and views | Twists in the window | Average fps | p99 (ms) | Longest interval (ms) | Peak VRAM (GiB) | Overclock |
|---|---|---|---|---|---|---|---|
| G1 | `deep-2`: Global alone, contact-class tint | 57 | 59.65 | 16.6687 | 33.34 | 0.27 | off |
| G9 | `deep-2`: G1 with Local shown, two views | 57 | 59.68 | 16.6682 | 33.34 | 0.29 | off |
| G8 | `deep-2`: G9 with the simulation matrix held | 57 | 59.67 | 16.6701 | 33.33 | 0.31 | off |
| G4 | `deep-2`: Global chain, Local cut slice | 57 | 59.67 | 16.6696 | 33.34 | 0.29 | off |
| G10 | `deep-2`: Global chain, Local slice with the split held, three views | none | 60.00 | 16.6675 | 16.68 | 0.29 | off |
| G5 | `deep-2`: Global chain, Local raw view | none | 60.00 | 16.6675 | 16.68 | 0.29 | off |
| G6 | `deep-2`: Global ring sheet, Local chain carrying the sweeps | 57 | 59.62 | 16.6688 | 33.33 | 0.29 | off |
| G11 | `deep-2`: Global ring sheet, Local raw view with the antipode, three views | none | 60.00 | 16.6675 | 16.67 | 0.29 | off |
| G7 | `deep-2`: Global Hopf rings, Local chain, no camera turn | none | 60.00 | 16.6677 | 16.68 | 0.29 | off |
| G2 | `wj-ia-end`: two views, all line layers (an overlay, not an R5 row) | none | 60.00 | 16.6675 | 16.69 | 0.29 | off |
| G3 | `wj-ia-300`: two views, 462 certificate points (an overlay, not an R5 row) | none | 60.00 | 16.6675 | 16.68 | 0.29 | off |

The whole-run VRAM peak, the reopen included, is at most 0.32 GiB in every row (overclock off).

A headless re-read of the saved presentation records for this draft, not the fixed scorer, finds: the interval across
each window's start is one refresh (16.667 ms) in every row, so D02-14 changes none of these numbers; the rows with
twists have 19 to 23 intervals of two refreshes (under 0.7 % of their frames) and the still rows none; every window
holds VRAM samples (D02-15); and each run folder's launch record carries the build identity (D02-23). This is a check
on the records, not a performance claim, and the fix round's rescoring replaces it.

## 3. Verdicts

| Row | Gate rows | Average fps | p99 (ms) | Peak VRAM (GiB) | Overclock | Verdict |
|---|---|---|---|---|---|---|
| 1. Ring sheet | G6 (twists), G11 (still, three views) | 59.62, 60.00 | 16.67, 16.67 | 0.29, 0.29 | off | **Not admitted**: bars met, not yet a gate measurement |
| 2. Slice | G4 (twists), G10 (still, three views) | 59.67, 60.00 | 16.67, 16.67 | 0.29, 0.29 | off | **Not admitted**: bars met, not yet a gate measurement |
| 2. Stereographic (raw view) | G5 (still), G11 (still, three views) | 60.00, 60.00 | 16.67, 16.67 | 0.29, 0.29 | off | **Not admitted**: no twist swept in the raw view |
| 3. Hopf rings | G7 (still, no camera turn) | 60.00 | 16.67 | 0.29 | off | **Not admitted**: the workload is not covered |
| 4. Per-piece styles | G1, G9, G8 (twists) | 59.65, 59.68, 59.67 | 16.67, 16.67, 16.67 | 0.27, 0.29, 0.31 | off | **Not admitted**: not covered, the tint is lost on adoption |
| 5. Exposed-face tint | none | none | none | none | no number | **Not admitted**: no geometry and no gate row |

- **Row 1, the ring sheet.** G6 draws the ring sheet in Global through 57 committed twists, and G11 draws it in the
  three-view case; both meet the bars with room. It is not admitted because the frame times are not PresentMon's, each
  row ran once for 60 s, the run conditions are not all recorded and the records are under review. It needs G6 and G11
  rerun under section 4.
- **Row 2, the slice and stereographic stages.** G4 sweeps 57 twists of the named cap through the slice; G10 holds the
  split in three views but commits no twist. G5 and G11 draw the raw view, and G11 its antipode, without a twist, while
  ADR-D02.18 has Local sweep every twist of the named cap. Both stages are not admitted for row 1's reasons, and the
  raw view also because its sweep is unmeasured. They need G4, G10, G5 and G11 rerun under section 4, with the split
  held and the raw view each under twists of the named cap.
- **Row 3, Hopf rings.** G7 committed no twist and did not turn the camera, and the Hopf rings turn with the camera
  (ADR-D02.9), so the gate's turn animation and camera rotation are both uncovered. Row 1's reasons also apply. It
  needs G7 rerun under section 4, with twists committed and the camera turning.
- **Row 4, per-piece styles.** G1, G9 and G8 meet the bars but do not cover the styles: the contact-class tint is lost
  on adoption (D02-18), so after the first twist these rows drew pieces without it, and G8 ran with the simulation
  matrix off (D02-17). Row 1's reasons also apply. It needs the fixes of D02-17 and D02-18, then G1, G9 and G8 rerun
  under section 4, with a check that the style is drawn after every adoption.
- **Row 5, the exposed-face tint.** No gate row and no number exist: the exposed-face geometry does not exist yet (J10:
  geometry production, size measurement and backend evidence absent), and ADR-D02.25 draws nothing in the hole until
  it does. It needs the geometry from the engineering line, its size measurement, then a gate row with the tint on,
  under section 4.

## 4. What every rerun needs

1. Frame times from PresentMon, the time between the core chain's presents. The core's confirmed presentations may be
   kept beside them as a cross-check.
2. The gate's length and repeats: several minutes per run and three cold runs per row. The C9 batch's gate scenes use
   three cold runs with a 192 s trace each (`tools/perf/c9/runbook.py`).
3. The gate's conditions recorded with each run: power source and mode, the discrete GPU, the driver version, the
   resolution, the refresh rate, vertical sync, frame generation off, and the overclock state with a clock log.
4. A build and checkers that carry the fixes for Astra round 1's findings (D02-12 to D02-18, D02-23, D02-24), with
   the build identity in every gate record.
5. The gate's workload in the row: full detail in every view, twists committed and swept in the window, the camera
   turning where the view turns with it, and the advertised combination of views measured together in one run (RPI.79).

The PresentMon route works on the same machine with the overclock off: on 28 November 2026 the frozen baseline's W-J
S4, I_a, I_b and W3 scenes met the gate, three runs each, 60.0 fps pooled, p99 16.92 to 16.94 ms and VRAM 209 to
216 MB, overclock off ([results](../../../wiki/evidence/owner-sitting-2026-11-28-results.md), U4). They are not
ADR-D02 rows and admit nothing here.

## 5. What R5 does not decide

- ADR-D02.9's other ship conditions: Look Lab's L1, and the occlusion of both presets at the default camera (the
  sitting's occlusion run is not a gate bar), with M-RING and M-FOLD.
- The chart admission clauses RPI.28 to RPI.41 and RPI.68 to RPI.80 (matrix J05), including RPI.36's open precision
  rule, which the raw view's clip needs.
- The exposed-face geometry (J10) and the raw view's holes.
- The overlays of G2 and G3, and ADR-D02's owed gate row for certificate-point glyphs (at least 1,654 points).
- The frozen wording of chapter 10 and of the matrix rows J04, J05, J07, J09 and J10, which follows an admission by a
  versioned change (PHS.52); the data contract `magic600-jumbling-render/1` keeps its format.
- Any stage or view ceiling (RPI.79). R5 moves no bar, no frame-time source and no run length.

Admission of reruns (settled with the signature, 30 November 2026): a row whose reruns meet the unchanged gate under
section 4 is admitted by the integrator's record in this file under this signature, as the freeze record's option A did
for the W-J runs. A failing rerun returns to the owner.

## 6. Evidence

The four `docs/` files and the scorer come from the ADR-D02 line (branch `claude/adr-d02-build`) and are not on main
when this draft is written; the digests fix their content. The `work/gate-d02/` files are the sitting's run output,
ignored by Git and kept by the ADR-D02 line.

| Item | Path | SHA-256 |
|---|---|---|
| Gate results page | `docs/progress/1.0/adr-d02-gate-results.md` | `c1d5c92b130e1475a0152a98b568cf88f03a59883ebec63025e0a22fb0ddbf2a` |
| Astra review round 1 | `docs/progress/1.0/adr-d02-astra-round-1.md` | `928c073b5d1cc97c1df9272b69e475c561471b91b20e0a11ed65cb99749cfe7e` |
| Build framework (features to gate rows) | `docs/progress/1.0/adr-d02-build-framework.md` | `4f5aa30e099d0f6b86eced0ecc8a76ae09451eb86a3b02c641ee913b79ac499d` |
| The owner's gate reading, 27 November 2026 | `docs/wiki/decisions/owner-decisions-2026-11-27-gate-reading.md` | `c68e06f490569af095955894f93ecf5bf7ba774d7f12e9dd5e6fab01f0c116b3` |
| Gate row scorer | `tools/perf/d02/gate_row.py` | `ab076142bf5f7f94d84015339efea19e2d843d0d9003b4ebaee369c96e224579` |
| Sitting output | `work/gate-d02/sitting-20261127.txt` | `736e7ccf674ea8ba437c914cc01e03114d858932c459bd732408b2c4eddcec45` |
| Sitting clock log | `work/gate-d02/sitting-20261127-clocks.csv` | `f2afad119d88ccc1c88473fadd86f4ad004b078b7d58b30fefdea9be1fb29f89` |
| G1 | `work/gate-d02/g1-20261127T194828/gate.json` | `9fb0654b93acd31dcbc57b3dc8f690bc9a48faeeb6e14649034c6c8e4d022194` |
| G9 | `work/gate-d02/g9-20261127T195955/gate.json` | `700e24e2cb84dfd363f4db5ea2561ba86dd88a47de037b9fc0a2fe0e4f73ad15` |
| G2 | `work/gate-d02/g2-20261127T201114/gate.json` | `f143f4a0ce5010152036730a52497931f5af84002254e74a61aa5652694636f2` |
| G3 | `work/gate-d02/g3-20261127T201350/gate.json` | `310f63d5359eb28da1175880fb609a68bc85dc83da528869d9e1d524da89a179` |
| G4 | `work/gate-d02/g4-20261127T201528/gate.json` | `36c9d0b098e961a8d37e6f9bca123d82db3f2a0869cbbfff9aaccc706ff80839` |
| G5 | `work/gate-d02/g5-20261127T202651/gate.json` | `d48c6da8938d3a55d65d608c0bdbef5bac2189085cb0598b5e998cd0e851853f` |
| G6 | `work/gate-d02/g6-20261127T203756/gate.json` | `593a2dec9a7b86fd744ce274570ca6b5c54e0d36b6400ccd449fab5c739b1931` |
| G7 | `work/gate-d02/g7-20261127T204910/gate.json` | `7f07509e95f4bf6b182e0a4628acc1603e8ba1e513c32902cbb3257eca1ccbb5` |
| G10 | `work/gate-d02/g10-20261127T210014/gate.json` | `5041ec12cca3be5bc2b42396550afc685ef24341ae7116276aac3a491686a25d` |
| G11 | `work/gate-d02/g11-20261127T211117/gate.json` | `a18eda923f39793c3a30ecfbb09fa2950009c75cbfe38eb302a29403b7bf268e` |
| G8 | `work/gate-d02/g8-20261127T212222/gate.json` | `7e2ce04802e51fbaf422d41e42fd31cbeff609655e2a2190414bac24bfcff0d2` |
