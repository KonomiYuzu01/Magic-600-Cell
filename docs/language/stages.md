# User shader stages

A **stage** is a pure, display-only 600 Cell Script (`.6cs`) module that defines a 4D-to-3D projection or an opaque
colour for a view ([chapter 10](../architecture/1.0/language/architecture/10-renderer-platform.md), RPI.68 to RPI.80).
The host checks a stage and translates its checked definition into portable HLSL (`m600-stage-hlsl/1`), and the CPU
reference evaluates the same definition in IEEE binary32 (RPI.68, RPI.69, RPI.74, RPI.78). A stage can be written in GLSL
(below); its text is read by the program itself and never handed to a compiler. Stages are checked and evaluated headless, and the window can draw one map and one colour in a view of your own
(below). No control opens that view yet.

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
`max_overdraw` 108, `max_loop_count` 8 and `max_loop_depth` 2. Your own view has the same bounds and also opens tiers 2
and 3, whose functions weigh 4 each ([its limits](../../renderer/bridge/host/src/own_stage_limits.json)). Exceeding a checker bound refuses the stage; exceeding a
host plan ceiling gives `EV3:resource_limit.display_plan_ceiling` (RPI.71).

Static counts cannot bound fragment invocations when triangles overlap. Before any fragment runs, a frame with a user
stage computes RPI.72's raster bound `U` over clipped 2x2-widened triangle boxes (near-plane crossings count the whole
surface). If `U` exceeds surface pixels times `overdraw`, no user-stage rasterization or fragment work runs: the view
falls back to the built-in chain with `EV3:resource_limit.stage_work_exceeded` and quarantines the chain's digests for
the session (`EV3:input.stage_quarantined`), as a device fault also does (RPI.72, RPI.77). Host compile failures give
`EV3:input.stage_compile_failed` (RPI.78). Production ceilings wait for an unrelaxed gate run (RPI.79). The compiler for
the graphics card ships with the program (owner, 18 November 2026).

## Writing a stage in GLSL

End the header with `glsl;` and write the rest of the file in GLSL:

```glsl
stage vertex my_map ops 20 overdraw 108 glsl;

const float SIZE = 2.0;

vec3 main(vec4 p, float t) {
    exclude(1.5 - p.w, 0.001);
    return SIZE * p.xyz / (1.5 - p.w);
}
```

- **A map** is `vec3 main(vec4 p)`, with `p` the 4D point after the view's rotation. **A colour** is
  `vec3 main(vec3 p, float class, float shade)`, with `p` the place in the view. Both may take `float t`, the time in
  seconds; name only what you use.
- **You can use** `float`, `int`, `bool`, `vec2` to `vec4` and `mat2` to `mat4`; the operators, parts such as `p.zyx`,
  constants and functions of your own; `if`, `? :`, an early `return`, and `for (int i = 0; i < 6; i++)` with a fixed
  number of rounds, at most 8 and two loops deep.
- **The functions** are `abs`, `acos`, `asin`, `atan`, `ceil`, `clamp`, `cos`, `cross`, `degrees`, `distance`, `dot`,
  `exp`, `exp2`, `floor`, `fract`, `inversesqrt`, `length`, `log`, `log2`, `max`, `min`, `mix`, `mod`, `normalize`,
  `pow`, `radians`, `reflect`, `sign`, `sin`, `smoothstep`, `sqrt`, `step`, `tan`, `transpose`, and `exclude(value,
  radius)` in a map.
- **There is no** picture to read, array, `uniform`, `in`, `out`, `discard`, `while`, `#define` or function that calls
  itself. An `int` counts and picks parts, and keeps the value it starts with.
- A division by zero, or the root of a number below 0, takes the point out of the picture, also when a later line replaces
  the value. Test first: `? :`, `if`, `&&` and `||` compute only the side that is needed, as in
  `p.x != 0.0 && 1.0 / p.x > 0.4`.
- `==` and `!=` compare two values of one type, or two numbers. A number ends in one `f` or in none: `1.0f`, not `1.0lf`.
- `floor`, `ceil`, `fract` and `mod` are exact for numbers below 4,194,304.
- The program counts the work and says so when `ops` is too small. Mistakes are shown at their place in the text.

Two examples belong together: the map [angle ball](../../renderer/bridge/editor/src/examples/glsl/01_angle_ball.6cs) and the
colour [angle rings](../../renderer/bridge/editor/src/examples/glsl/02_angle_rings.6cs), a ruler of 36-degree steps from the pole.

## Your own view

A stage is drawn in **My view** and nowhere else: Global, Local, a preview and a past state keep the built-in picture. The
view shows the live state with Global's shape, camera and marks, and dragging in it turns both.

The editor marks the mistakes in a stage as in every script. **Check** makes no candidate of it: a stage is no program, and
nothing activates it. Windows line ends in the file make no difference.

The text is checked first, then compiled away from the frames, so the window keeps moving. A line under the picture says
which stages draw, what is being compiled, or what went wrong and where in the text. Until a new stage is ready, the old
picture stays. A map and a colour are asked for one after the other, and a new one replaces the one of its kind.

If the stages draw too much for the view, or the graphics card fails while they draw, both are stopped until the program
is started again, and the built-in picture comes back. Change the text to try again. Safe mode draws no stage.

## What is refused and why

The checker refuses rule violations with `LG2:type.stage_rule_violation` (and base-type mismatches with
`LG2:type.mismatch`) before anything reaches a device (RPI.69, RPI.70):

- **Purity and isolation:** capabilities, effects, engine reads, files, randomness, budgets, receipts and `read_clock`.
- **Bounded binary32 execution:** recursion, loops without a literal count, `if` or `match` (use lazy `display_if`),
  closures or function values, collections, sum types, big integers, non-`P24` precision, decimals that are not exact
  finite binary32 values, non-literal or out-of-range `index(array, i)`, `exclude` outside vertex stages or without a
  positive exact literal radius, and entry parameters outside the stage kind's host binding.
- **Tiers:** tier 2 (`approx_sqrt`) and tier 3 (`approx_sin`, `approx_cos`, `approx_exp2`, `approx_log2`) are open in your
  own view, with the error rules of RPI.70, and closed under the renderer gate's limits; tier 1 (`approx_add`, `approx_sub`, `approx_mul`, `approx_div`, `approx_neg`, `approx_abs`,
  `approx_less`, `approx_and`, `approx_not`, `display_if`, `index`, `exclude`) is open today.

## Beginning from an example

Choose a map and a colour stage together. Change the named values at the top of `main`, update `ops` if you add
or remove steps, and translate headless with `c600-stage-hlsl`. The pictures use sticker shrink 0.82 and cell shrink
0.76, except for the two views of the ball, which use cell shrink 0.46875.

| Map | Colour | View and what to look for |
| --- | --- | --- |
| [01 Hopf rings](../../renderer/bridge/editor/src/examples/stages/01_hopf_rings.6cs) | Built-in | In the reference view, count ten centre stickers around a loop. Follow the gaps to find the next loop in its row. |
| [02 Cap shells](../../renderer/bridge/editor/src/examples/stages/02_cap_shells.6cs) | Built-in | In the reference view the two hemispheres meet at a narrow waist. |
| [03 Movable pole](../../renderer/bridge/editor/src/examples/stages/03_movable_pole.6cs) | Built-in | Start in the fivefold view below. Change `pole_turn` and watch which caps open out towards the rim. |
| 02 Cap shells | [04 Fourth contours](../../renderer/bridge/editor/src/examples/stages/04_fourth_contours.6cs) | Keep the reference view and match `lobe_span` in both files. The gold waist marks zero in the fourth coordinate. |
| Built-in | [05 Cap shell colours](../../renderer/bridge/editor/src/examples/stages/05_cap_shell_colours.6cs) | Turn cap 0 towards the front of the ball. Gold follows its home class while the shells stay centred on the chosen point in 3D. |
| 03 Movable pole | [06 Fibre colours](../../renderer/bridge/editor/src/examples/stages/06_fibre_colours.6cs) | Keep the fivefold view and match `ball_radius` in both files. Look between the five outer caps for coloured bands winding around the central star. |

### Counting fibres in 01

01 is a diagram of the 600 cell centres. After a turn in the `y,z` plane by `atan(1/φ)`, write a unit centre as
`(a,b) = (x+iy,z+iw)`. Turning both complex numbers through the same angle traces a closed Hopf fibre.
The ten centres on each fibre share the same base point `(2a conjugate(b), |a|² − |b|²)`. Its last coordinate
selects a torus. The seven rows contain 5, 10, 10, 10, 10, 10 and 5 fibres from the inside out.

The map spreads the rows apart in a plane. Only the centre sticker of each cell has area in this view.
The other stickers project to the origin. Turning the view moves the centres out of alignment with this choice of fibres.

### Following fibres through the ball in 03 and 06

To reproduce the fivefold view, start in the reference frame. Turn the `y,z` plane by `atan(1/φ)` so that
`(0,1,φ,0)` points along +z, then turn +w to the pole of 03 in the `x,w` plane. Here φ is the golden ratio.
For the default `pole_turn` of 0.75 the pole is `(0.96,0,0,0.28)`. Compare the same caps with and without 06.

03 fits stereographic radius `r` into a ball of radius `R = 3.125` by sending it to `R r / (1 + r)`.
06 reverses the map at each visible point `p = (x,y,z)`. Write `q = |p|` and `g = R − q`.
The unit point in the pole frame is `(a,b,c,d) = (2g p, q² − g²) / (q² + g²)`. This also works at the centre
and the rim. The Hopf base point is `(2(ac+bd), 2(bc−ad), a²+b²−c²−d²)`. It stays fixed as `a+ib` and
`c+id` turn together, so each fibre keeps one colour before facet lighting.

The outside of the ball covers much of the middle. To give the visible fibres more of the palette, `spread`
magnifies the region near the south pole of the base sphere. The three dark lines mark heights −0.5, 0 and 0.5
on that rescaled sphere. Each height picks out a torus. Set `ink` to zero to take the lines away, or `twist`
to zero to stop the palette turning with height. The gaps reveal parts of the linked circles. A single view
cannot show their full paths through the opaque pieces.
