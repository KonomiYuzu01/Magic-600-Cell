# ADR-R01 revision: route B, the core's own presentation

Status: **Final** under the owner's decision of 18 November 2026 on
[route B for the confirmed present](../../../wiki/decisions/owner-decisions-2026-11-18-route-b.md). It revises
ADR-R01.2 of [ADR-R01](ADR-R01-renderer-selection.md) under PHS.52
([chapter 12](../language/architecture/12-phases-and-conformance.md)), as that decision directs and as ADR-R01's
Consequences require for every later change to the frozen renderer. ADR-R01's other decisions stand, and its status
block only links here.

Owner acceptance: given in that decision, for now and on the condition of three checks on the owner's machine. If all
three passed, the integrator was to write this revision, and route B would be final without a new question. They
passed at LP3's C9 sitting on 21 and 22 November 2026 (see "The three checks"): the first by its verdict, the second
as a measurement that sets no bar, the third with three probe runs that each exited 0. So no new question was needed.

Review: one read of this text against its sources by a fresh Claude subagent on 9 December 2026, under the sprint
rules in `AGENTS.md`. It found no blocker and no major; its four minor points are taken.

## ADR-R01.2, revised

- **ADR-R01.2 Core and host.** The core draws the gated workload, all 259,800 sticker slots, with S-B's method and its
  portable HLSL. It stays a native library behind its C interface. The core presents the gated workload in its own
  composition swap chain, on its own Direct3D 12 device, in a DirectComposition layer beneath Godot's window. It reads
  its swap chain's frame statistics, so it can confirm per frame what was presented (RM.26, ONE.41), and a loss of its
  own device stays inside the core. Godot hosts the shell (window, UI and input) in a per-pixel transparent window
  over that layer. Godot's own renderer draws no part of the gated workload. The Look Lab grows into the product
  shell ([protocol](../../../progress/1.0/stage-2-experiment-protocol.md), section 4.2), and its 3D view moves to the
  core.

Only how the 3D view reaches the screen changes: the old clause had Godot show the core's texture. Route B is the
confirmed-present route (RM.26) that ADR-R01's Consequences list among the work the choice adds.

## The three checks

They ran at LP3's C9 sitting on the frozen candidate `013900ff`, on the owner's RTX 4070 Laptop GPU
([C9 sitting results](../../../wiki/evidence/c9-sitting-results.md)). The results hold only for those builds on that
machine under the recorded conditions.

1. **Input through Godot's transparent window over the core's layer** (check B1, step A2): **pass**, on the logs and
   the owner's report. Exit 0 after 61.7 s, 79 key presses and 30 clicks in `input.jsonl`, and the shell in the
   foreground throughout. Actual Windows/DirectX evidence.
2. **The skew between the UI frame and the 3D frame** (check B2, step U3): measured, as the check asks; it sets no
   bar. 32,177 of 32,254 UI frames formed matched pairs, and 77 had no confirmed 3D frame. The absolute skew was p50
   0.017 ms, p95 0.049 ms, p99 0.284 ms and max 0.82 ms, all within one refresh. Performance evidence.
3. **Three runs of the probe** (check B3, step U2; the decision asks for three cold runs, and the C9 page records
   three present-probe runs without saying whether they were cold): exit 0 each time. In all six probe
   runs (three control, three Godot-hosted), every steady frame was confirmed. Core removal left the host unaffected,
   and the recovered frames were confirmed. In the steady phase the median from present to display was about 33 ms in
   the control runs and about 50 ms in the Godot-hosted runs, two and three refreshes at 60 Hz. The second control run
   has one contradiction, in the loss phase. Actual Windows/DirectX evidence, but probe evidence for a PHS.52 design
   proposal, not product or gate evidence.

The shell's first launch at the same sitting (step A1) also passed, on the logs and the owner's report: exit 0 after
38.5 s, and 1,961 of its 2,071 frames had a core-confirmed present (the rest unconfirmed), with one device epoch and
one surface.

The selection evidence of build `06d14019…` was presented through Godot's texture path, so it is not reused for
route B. ADR-R01.3's W-J and W3 runs and RPI.79's gate run on the product build cover route B, with unchanged bars.
Since 20 November 2026 their display evidence comes from the core's own frame statistics, cross-checked against
PresentMon, because PresentMon reports every present of the core's composition chain as dropped
([LP3 exit](../../../wiki/decisions/owner-decisions-2026-11-20-lp3-exit.md), item 9).

## Costs accepted

- The 3D frame and the UI frame are no longer one atomic frame. The token binds the core's confirmed 3D frame, not the
  UI around it.
- Godot's per-pixel transparency is on the product path.
- Under load, presentation takes about one refresh longer. The gate's frame-time bars are unaffected, but the
  key-to-frame time (charter E2) includes it.
- Not every frame gets its own confirmation. A frame without one is treated as not confirmed, which is the safe side.
- There is a second Direct3D 12 device, with its memory. A real driver reset (TDR) still resets every device, and
  Godot's own recovery stays absent.

## What this revision does not change

It keeps the drawing core, its shaders and method, all 259,800 sticker slots, the pose path, Godot as host, the C# UI
and every gate bar. No Godot source build is made and no dependency is added: DirectComposition and DXGI are Windows
components behind the platform layer (RPI.52).

## Implementing files

- `renderer/core/include/sa2_interop.h`: the core's C interface. Since ABI 5 it carries route B (the header now
  defines ABI 11): the core's own device and the surface calls; the presented-frame and recovery calls are supported
  only there.
- `renderer/core/src/interop.cpp`: the DirectComposition device, target and visual, and the composition swap chain.
- `renderer/core/src/product.h` and `product.cpp`: the ledger that confirms frames from the frame statistics.
- `renderer/shell/project/CoreSurface.cs`, `CoreLibrary.cs`, `Shell.cs` and `project.godot`: the shell creates the
  core's context, attaches its surface beneath the shell's window, and makes that window transparent.
- `renderer/bridge/host/src/lib.rs` and `renderer/bridge/src/lib.rs`: the shell's native host library and the bridge,
  which receive the core's function table and context; frames go to the core's surface.

## What stays open

- A rule that needs the UI and the 3D view on one frame needs its own design (the first cost above).
- Samples without a confirmed frame are counted apart, as the confirmation gap, a known limit under the
  [owner's decisions of 22 November 2026](../../../wiki/decisions/owner-decisions-2026-11-22-lx-bars-freeze.md). At
  C9 the gap held 48 of 1,062 echo samples in LX-2's fault windows and 16 LX-4 samples. LX-2 and LX-4 were met at
  their 100 ms bars on the samples with a confirmed frame.
