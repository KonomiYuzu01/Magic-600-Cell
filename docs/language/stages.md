# User shader stages

A **stage** is a pure, display-only 600 Cell Script (`.6cs`) module that defines a 4D-to-3D projection or an opaque
colour for a view ([chapter 10](../architecture/1.0/language/architecture/10-renderer-platform.md), RPI.68 to RPI.80).
The host checks a stage and translates its checked definition into portable HLSL (`m600-stage-hlsl/1`), and the CPU
reference evaluates the same definition in IEEE binary32 (RPI.68, RPI.69, RPI.74, RPI.78). Raw shader text has no upload
path. The window has no entry for stages yet; stages are checked and evaluated headless.

## The two stage kinds

- A **vertex** stage (`stage vertex <name> ops <N> overdraw <M> [inputs [...]];`) exports `main` returning
  `record { x: Approx<P24>, y: Approx<P24>, z: Approx<P24> }`. Its scalar inputs may name `x`, `y`, `z`, `w` (the 4D
  point after the view rotation) and `t` (frame time in seconds). Where a chart is undefined, `exclude(value, radius)`
  marks a singular neighbourhood and non-finite arithmetic marks `nonfinite`; undefined vertices enter neither drawing
  nor picking (RPI.37, RPI.69, RPI.75).
- A **fragment** stage (`stage fragment <name> ops <N> overdraw <M> [inputs [...]];`) exports `main` returning opaque
  RGB `record { r: Approx<P24>, g: Approx<P24>, b: Approx<P24> }`, from any of `class` (home cap `0..599`), `shade`
  (built-in facet light `0.5..1.0`), `x`, `y`, `z` (projected 3D position) and `t`. It has no alpha, discard, depth,
  stencil or coverage output (RPI.75).

No stage result returns to a program, picking still resolves by canonical instance ID, host statuses composite after
user stages, and a preview drawn through a user stage carries no presented-preview commit identity (RPI.73, RPI.75,
RPI.76).

## How costs are counted and bounded

Every stage declares `ops` (`stage_ops` or `fragment_ops`) and `overdraw` (RPI.71). The checker inlines helper calls
and sums operation weights along the expanded chain: `repeat(count, init, fn ...)` charges `count` times its body, and
`display_if(cond, then, else)` charges its condition, its own weight and the dearer branch. Under the renderer gate's
[`limits.json`](../../renderer/acceptance/stages/limits.json), tier 1 weighs 1 per operation with `max_ops` 256,
`max_overdraw` 108, `max_loop_count` 8 and `max_loop_depth` 2. Exceeding a checker bound refuses the stage; exceeding a
host plan ceiling gives `EV3:resource_limit.display_plan_ceiling` (RPI.71).

Static counts cannot bound fragment invocations when triangles overlap. Before any fragment runs, a frame with a user
stage computes RPI.72's raster bound `U` over clipped 2x2-widened triangle boxes (near-plane crossings count the whole
surface). If `U` exceeds surface pixels times `overdraw`, no user-stage rasterization or fragment work runs: the view
falls back to the built-in chain with `EV3:resource_limit.stage_work_exceeded` and quarantines the chain's digests for
the session (`EV3:input.stage_quarantined`), as a device fault also does (RPI.72, RPI.77). Host compile failures give
`EV3:input.stage_compile_failed` (RPI.78). Production ceilings wait for an unrelaxed gate run, and shipping a run-time
compiler remains an owner decision (RPI.79, RPI.80).

## What is refused and why

The checker refuses rule violations with `LG2:type.stage_rule_violation` (and base-type mismatches with
`LG2:type.mismatch`) before anything reaches a device (RPI.69, RPI.70):

- **Purity and isolation:** capabilities, effects, engine reads, files, randomness, budgets, receipts and `read_clock`.
- **Bounded binary32 execution:** recursion, loops without a literal count, `if` or `match` (use lazy `display_if`),
  closures or function values, collections, sum types, big integers, non-`P24` precision, decimals that are not exact
  finite binary32 values, non-literal or out-of-range `index(array, i)`, `exclude` outside vertex stages or without a
  positive exact literal radius, and entry parameters outside the stage kind's host binding.
- **Unenabled tiers:** tier 2 (`approx_sqrt`) and tier 3 (`approx_sin`, `approx_cos`, `approx_exp2`, `approx_log2`) wait
  for RPI.36's error rules; tier 1 (`approx_add`, `approx_sub`, `approx_mul`, `approx_div`, `approx_neg`, `approx_abs`,
  `approx_less`, `approx_and`, `approx_not`, `display_if`, `index`, `exclude`) is open today.

## Beginning from an example

Choose a map and a colour stage together. Change the named values at the top of `main`, update `ops` if you add
or remove steps, and translate headless with `c600-stage-hlsl`.

| Map | Colour | What to look for |
| --- | --- | --- |
| [01 Hopf rings](../../renderer/bridge/editor/src/examples/stages/01_hopf_rings.6cs) | [06 Soft depth light](../../renderer/bridge/editor/src/examples/stages/06_soft_depth_light.6cs) | Start in the reference view. Count ten centre stickers around a small loop, then follow its row around the centre of the picture. |
| [02 Cap shells](../../renderer/bridge/editor/src/examples/stages/02_cap_shells.6cs) | [04 Fourth contours](../../renderer/bridge/editor/src/examples/stages/04_fourth_contours.6cs) | To read the fourth coordinate, 04 needs 02 with the same `lobe_span`. The gold waist marks zero. |
| 02 Cap shells | 06 Soft depth light | Set cell shrink to 0.5625 to open gaps between the caps. Follow either globe from its bright front to the cool rim. Set `tint` to zero to remove the change of hue with direction. |
| [03 Movable pole](../../renderer/bridge/editor/src/examples/stages/03_movable_pole.6cs) | Built-in | Move the pole with `pole_turn` and watch which cap expands towards the edge. |
| Built-in | [05 Cap shell colours](../../renderer/bridge/editor/src/examples/stages/05_cap_shell_colours.6cs) | The gold cap follows its home class. The shells stay centred on the chosen point in 3D. |

01 is a diagram of the 600 cell centres. After a turn in the `y,z` plane by `atan(1/φ)`, write a unit centre as
`(a,b) = (x+iy,z+iw)`. Turning both complex numbers through the same angle traces a closed Hopf fibre.
The ten centres on each fibre share the same base point `(2a conjugate(b), |a|² − |b|²)`. Its last coordinate
selects a torus. The seven rows contain 5, 10, 10, 10, 10, 10 and 5 fibres from the inside out.

The map spreads the rows apart and uses depth to alternate their brightness. With cell shrink 0.76 and sticker
shrink 0.82, only the centre sticker of each cell has area in this view. The other stickers project onto the axis.
Turning the view moves the centres out of alignment with this choice of fibres.
