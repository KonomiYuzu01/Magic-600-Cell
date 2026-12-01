# One-flow art-capacity probe

Before UI/UX freeze round 3, K2's art line asked whether ADR-D01.77's two-layer canvas holds real art: surfaces the art
line paints, under the frame's instruments. This probe builds one flow of the product with authored art values, not the
defaults, and measures it in the product. It was held until ADR-D02's freeze (owner, 23 and 27 November 2026), and run on
1 December 2026 on D02's head `6663b695` (PR 446).

It holds no owner rating data: no Taste Lab export, rating, pick or prior score was read, and no Taste Lab candidate is
cited. No API was used. The probe's code stays on its own branch and merges only if the owner wants it (section 7).

## 1. The flow

The Jumble repair flow at the sample state `wj-ia-300` (its session fixture), the flow D02's `repair` script plays:

1. name cap 150 (`jumble.cap.name 150`): the cut-trace overlay on the cap's straddlers;
2. the Off-lattice tint (`jumble.tint.mode off-lattice`): the off-lattice outline;
3. open Local's Repair list, move to row 2 and step it (`Repair 2 of 3`): the moving set's outline;
4. stage row 2 (the digit 2): the staged word, the preview's ghost and the Preview status;
5. Commit (`jumble.word.commit`, D02-01): the word commits in one transaction.

It touches the flow's slots of D02's art-hook list (`docs/progress/1.0/adr-d02-art-hooks.md`): the two requested slots
`line.jumble.overlay` and `tint.jumble.off_lattice` (section 2 there), and the flow's instruments: the preview's ghost
(`pattern.preview`), a blocked cap (`pattern.cap.blocked`), the selection, an unavailable face, and the frame's status
colours Preview, Pending, Stale, Committed, Invalid, the Jumble mark and the focus ring.

The five placeholder instrument groups of the art-hook list (`arrow.*`, `orientation.glyph.*`, `set.kind.*`,
`block.mark.*`, `block.outline.*`) have no place in this flow: D02 places none of them, and ADR-D03's canvas will. The
probe did not draw them (section 5, item 7).

## 2. The values

Two authored families, `graphite-art` and `paper-art` (`tools/looklab/data/design/themes/graphite_art.json` and
`paper_art.json`), copy D02's Graphite and Paper and change only what the flow shows. Two presets of the same names
(`tuning-presets.json`) apply them in the product, so one build and one state carry both the defaults and the art.

The two requested slots now exist as roles (`system.json`, both marked as ADR-D02's request), and D02's Graphite and
Paper assign them exactly their D02 fallbacks, so the defaults draw as D02 drew. Colours are ramp steps (`<ramp>.<step>`,
OKLCH ramps with twelve lightness steps; step 11 is the lightest in Graphite and the darkest in Paper).

| Slot | Graphite | `graphite-art` | Paper | `paper-art` | Why the art value |
|---|---|---|---|---|---|
| `line.jumble.overlay` | `amber.8` (fallback) | `ice.11` | `orange.8` (fallback) | `ink.11` | the cut trace must not read as the preview's ghost |
| `tint.jumble.off_lattice` | `neutral.0` (fallback) | `magenta.6` | `neutral.11` (fallback) | `magenta.8` | Graphite's fallback is the scene's own black |
| `mark.jumble` | `violet.8` | `magenta.8` | `violet.8` | `magenta.9` | one Jumble hue (magenta), apart from Pending's violet |
| `state.preview` | `amber.8` | `amber.10` | `orange.8` | `amber.8` | apart from Stale and Invalid |
| `pattern.preview` | `amber.8` | `amber.8` | `amber.8` | `amber.6` | Paper: apart from the selection |
| `state.stale` | `amber.8` | `neutral.7` | `amber.8` | `neutral.7` | stale is faded, and no longer Preview's colour |
| `state.pending` | `violet.9` | `violet.9` | `violet.9` | `violet.8` | Paper: apart from the focus ring |
| `state.invalid` | `red.8` | `red.9` | `red.8` | `red.10` | apart from the Jumble mark |
| `focus.ring` | `accent.9` | `accent.9` | `accent.9` | `accent.11` | Paper: apart from Pending |
| `state.exposed_face.unavailable` | `neutral.9` | `neutral.7` | `neutral.9` | `neutral.7` | apart from the selection |

Two ramps are new in the art families: `ice` (hue 230, chroma 0.05) in `graphite-art` and `ink` (hue 265, chroma 0.09) in
`paper-art`. Every other role keeps D02's value.

Surfaces (`surfaceArt`, a new optional block of a theme file, section 3): the top and bottom bars, the three docks, the
strip's and the rail's grounds and the key map's body get a gradient between two surface roles, a fine grain (0.01 to
0.025 in sRGB) and, in Graphite (a family that draws lines), a hairline edge on the open side. Paper (a family that draws
with tone) gets no edge lines.

| Surface | `graphite-art` | `paper-art` |
|---|---|---|
| `BarTop` | `surface.raised` to `surface.panel`, grain 0.02, edge `border.subtle` | `surface.window` to `surface.control`, grain 0.015 |
| `BarBottom` | `surface.panel` to `surface.control`, grain 0.02, edge | `surface.control` to `surface.window`, grain 0.015 |
| `DockLeft`, `DockRight`, `DockBottom` | `surface.control` to `surface.window`, grain 0.025, edge | `surface.panel` to `surface.raised`, grain 0.02 |
| `StripGround`, `RailGround` | `surface.raised` to `surface.panel`, grain 0.015, edge | `surface.window` to `surface.panel`, grain 0.01 |
| `KeyMapBody` | `surface.raised` to `surface.control`, grain 0.015, edge `border.strong` | `surface.window` to `surface.panel`, grain 0.01 |

The scene look `solving` (the flow's look) of each art family also carries material values: Graphite art background
lightness 0.15 at hue 262 and tint 0.022, fog 0.25, glow 0.3, edge brightness 0.45, edge weight 0.3; Paper art background
0.95 at hue 75 and tint 0.018, fog 0.12, glow 0.1, edge brightness 0.3, edge weight 0.25 (D02: glow 0, edge weight 0).

## 3. How the art reaches the canvas

Before the probe, the canvas took art only as flat colours: each ADR-D01.77 surface has a chrome style of its own
(`ChromeTheme.Build`), but every style is a `StyleBoxFlat` filled with one role. There was no way to put a material on a
surface, and the two requested slots were not read by name (the overlay took `state.preview`, the off-lattice outline
the darker of `surface.window` and `text.primary`). The probe adds the least that lets the flow carry art, all in the
one shared UI library:

- **Surface paint.** A theme file may carry an optional `surfaceArt` block (`ThemeFamily.Paint`, `SurfacePaint` in
  `tools/looklab/app/Chrome/Model/Tokens.cs`): for each of eight surface styles, a gradient from one role to another, a
  grain amount, and an optional edge role. `ChromeTheme.Painted` bakes it into a 64 x 512 texture, tiled across and
  stretched along, and replaces that surface's flat style. A family without the block draws flat, as before; high
  contrast always draws flat. Only surfaces take paint: the parser refuses any other style name, so an instrument
  cannot be painted this way.
- **The two requested slots by name.** `JumbleOverlay.Slot` is now `line.jumble.overlay` and `JumbleTint.OffLatticeColour`
  reads `tint.jumble.off_lattice`. The product's style path (`ShellTint`, `ShellStyle`) already read the overlay through
  `JumbleOverlay.Slot`, so no product file changed.
- **The measurement.** `tools/perf/d02/art_probe.py`: `colours` (files only) and `run` (one product run through D02's own
  launcher and player, `d02_run.py`, with `gate_row.measure` for the frame pacing; section 4).

No file under `rust/` or `renderer/` changed. ADR-D01's frozen text and its revisions are unchanged; the two slots are
D02's request, and the probe adds no slot of its own.

## 4. Measurements

**Evidence class.** Actual Windows and Direct3D 12 on the owner's laptop (RTX 4070 Laptop GPU, 60 Hz panel, the
display at 2560 x 1600 and the shell's client area at 2560 x 1570), with a background window: never topmost (no
topmost sample in any run), no PresentMon. The probe never activates the window; in one timed run (`b4`) the
foreground changed during the first five seconds and the shell's window held it for five steps, which the run record
does not explain, so that run is left out. The memory clock never passed
the card's stock 8,001 MHz. These runs compare families on one build and one state; they are not gate evidence. The
build is `c9-product-42f5430f7e14139b` (D02's head `6663b695` with the probe's library changes, its own host DLL),
the state is `wj-ia-300` from its session fixture, and each run is a fresh product process through D02's launcher and
player (`d02_run.py`), started only when no other Godot process ran. The Windows System log had no nvlddmkm 14 or 153,
Display 4101 or LiveKernelEvent after any run.

Commands, per run (the folders and logs are under the git-ignored `work/art-probe/`; the main checkout keeps this probe's copy in
`work/d02-followups/art-probe/`):

```
python tools/perf/d02/art_probe.py colours --out work/art-probe/colours.json
python tools/perf/d02/art_probe.py run --family <family> --out work/art-probe/runs/<run> --build <c9 build> --shots
python tools/perf/d02/art_probe.py run --family <family> --out work/art-probe/runs/<run> --build <c9 build> --commit --shots
```

### The look cost

A timed run plays the flow to the staged preview, then drags Global slowly for a 10 s warm-up and a 30 s window. Frame
pacing is D02's `gate_row.measure` over the window; the finer costs come from the shell's event log: the core's frame
call (a frame row's `returned_qpc - qpc`) and the chrome's own draw (a `ui_frame` row's `drawn_qpc - qpc`).

Two timed runs per family, in two passes of opposite order (`a`: Graphite, `graphite-art`, Paper, `paper-art`; `b`:
the reverse, with `b5` replacing `b4`):

| Family | Runs | Frames per second | p99 interval (ms) | VRAM (GB) | Core call, median (ms) | Chrome draw, median / p95 / p99 (ms) |
|---|---|---|---|---|---|---|
| Graphite | a1, b5 | 58.80, 58.17 | 33.33, 33.34 | 0.295, 0.295 | 13.78, 13.62 | 1.65 / 2.75 / 3.00, 1.91 / 3.72 / 4.68 |
| `graphite-art` | a2, b3 | 58.20, 57.57 | 33.33, 33.33 | 0.295, 0.295 | 14.02, 13.38 | 1.62 / 2.39 / 2.70, 1.98 / 2.86 / 3.13 |
| Paper | a3, b2 | 57.03, 59.10 | 33.33, 33.33 | 0.295, 0.293 | 13.68, 14.16 | 1.79 / 2.84 / 3.16, 1.56 / 1.96 / 2.37 |
| `paper-art` | a4, b1 | 57.43, 57.83 | 33.34, 33.34 | 0.293, 0.293 | 13.50, 13.93 | 1.87 / 3.10 / 3.48, 1.68 / 2.42 / 2.77 |

- **No look cost the runs can resolve.** The chrome's median draw is 1.78 ms in Graphite against 1.80 ms in
  `graphite-art`, and 1.67 ms in Paper against 1.78 ms in `paper-art` (means of two runs), while two runs of one family
  differ by up to 0.36 ms. The frame pacing is the same in every family: every run's p99 interval is two refreshes of
  the 60 Hz panel (D02's own pacing at this state), and the frame rates overlap (57.0 to 59.1). The core's frame call
  does not change (13.4 to 14.2 ms medians), and neither does VRAM (the eight painted textures are 1 MiB together).
- **A switch costs about 30 ms once.** Applying an art family leaves the chrome without a frame for a median of 154 ms
  (144 to 244 ms, six runs) against 123 ms (102 to 134 ms, seven runs) for D02's families: the bake of the eight
  textures on the main thread.
- `a2` may have overlapped the one window of the J0 reach driver at about 01:09 UTC (that session reported it
  afterwards); its numbers agree with `b3` and change nothing above.
- In every run with captures, the capture 1.5 s after row 2 is stepped shows all three views empty in every family,
  while the frame rows report the core drawing throughout. In `a1` it falls in a 263 ms step and a 283 ms present gap,
  when the views' totals grow by one line and their surface resizes. This is D02's relayout, not the art, and the probe cannot
  tell whether a person would see a flash there.

### Legibility at the native size

Each run with `--shots` captured the shell's client area at its native 2,560 x 1,570 pixels (`PrintWindow` with full
content, which includes the core's composition layer, so the window is never raised): after the cap is named and the
tint chosen, after row 2 is stepped, after it is staged, and after Commit. Default and art captures of the same step
were compared crop by crop at 1:1 and at 3:1.

- **Text.** Every text role the flow shows passes ADR-D01's contrast rules over both ends of every painted gradient (24
  of 24 pairs per art family; `text.primary` at least 13.7:1, `text.secondary` at least 6.18:1). In the captures the
  bars, the Repair list, the totals, the cap map's numbers, the Preview pane and History read the same in default and
  art. The grain (0.01 to 0.025) shows as a fine texture under text at 1:1 and does not break a glyph.
- **The view.** In the art families the cut-trace overlay (near-white `ice.11` in Graphite, deep `ink.11` in Paper)
  separates from the amber ghost hatch at 3:1 and at 1:1 where the pieces are large; where they are a few pixels across,
  both are one-pixel lines and read as noise (section 5, item 2). The off-lattice outline is visible in both art
  families, against Graphite's fallback that is the scene's black.
- **Not the art.** The same in every family, so D02's layout rather than the canvas: the views' status lines truncate
  ("nothing h..."), the Preview pending chip's text touches its top edge, and the History row of the commit truncates
  "Repair" to "Repai" in the right dock.

### Distinct in both families

`art_probe.py colours` resolves each family's tokens (D02's OKLCH ramps, chroma reduced to the sRGB gamut) and measures
the OKLab distance from each slot of the flow to its nearest neighbour in its group (the view's instruments; the
frame's status colours), normally and under protanopia, deuteranopia and tritanopia (the Machado matrices). The bars are
the sticker palette's own: 0.09 normally, 0.045 under each simulation.

| Family | Slots not distinct (of 13) | Overlay to ghost | Off-lattice outline to the scene's ground | Text pairs |
|---|---|---|---|---|
| Graphite (D02) | 8 | 0.000 | 1.01:1 | 8 of 8 |
| `graphite-art` | 0 | 0.312 | 1.91:1 | 24 of 24 |
| Paper (D02) | 10 | 0.067 | 15.3:1 | 8 of 8 |
| `paper-art` | 0 | 0.605 | 5.6:1 | 24 of 24 |

In D02's Graphite the overlay is the ghost's colour and Preview is Stale's; in D02's Paper the overlay and the ghost are
0.005 apart under deuteranopia and Pending and the focus ring 0.002. The art values remove every collision of the flow
in both families. The captures show the overlay, the outline, the ghost and the Preview status apart in both art
families; Stale, Invalid and Pending do not occur in this flow, so for them the result rests on the computed values.
`mark.jumble` is distinct as a value but is not drawn (section 5, item 3).

After Commit (`Ctrl+Enter` on the staged preview, so the whole word goes through `jumble.word.commit`, D02-01), every
family drew the same committed state: the head advanced by one revision, the preview closed, and History showed one
entry under the committed-state line.

## 5. Where the canvas does not hold the art

1. **The scene's materials draw nothing.** The art families' scene looks carry fog, glow, edge brightness and edge
   weight, but the core draws only the background of a scene look (`renderer/core/include/sa2_interop.h`, the comment
   on `sa2_scene_look`: the other four are carried, drawn by no pass yet). In the captures only the scene's ground
   changed (Graphite `#04060a` to `#060b14`, Paper `#ebe7e0` to `#f6ede2`). The art line can author these values today
   and nobody sees them.
2. **The view's instruments are one colour each.** The cut-trace overlay, the off-lattice outline, the preview's ghost
   hatch, the selection and the unavailable face each take one colour role and nothing else: no width, dash or hatch
   pitch, opacity or size rule. At `wj-ia-300` the Off-lattice tint outlines 120,343 pieces, most of them a few pixels
   across at the native size, so the outline fills them and its hue becomes the view's main colour (Graphite's
   fallback, the scene's own black, hides it; Paper's near-black and the art families' magenta dominate). Colour alone
   cannot make an instrument recede or come forward. In the art families the overlay now separates from the ghost by
   hue, but in dense regions both read as one-pixel noise.
3. **A frozen slot is not read.** `mark.jumble` exists as a slot, but the product colours the Jumble mark on the view
   border and in the bar's mode cell with `accent.strong` (`tools/looklab/app/Chrome/Ui/JumbleHost.cs:770`,
   `ChromeFrame.cs:575-576`). The art value (magenta) never draws; the mark keeps the family's accent.
4. **Paint has no corner, shadow or frame.** The probe's surface paint is a Godot `StyleBoxTexture`, which has no corner
   radius: in Paper (a family that rounds its panels with `radius.panel`) the painted docks, strip, rail and key map
   draw square. The view frame and the frame ground (`ViewFrame`, `FrameGround`) were not painted: under Route B the
   core draws beneath the window, so these styles must keep an empty centre, and the probe did not build a texture
   style with an undrawn centre.
5. **Painting costs a switch, not a frame.** Baking the eight surface textures on the main thread adds about 30 ms to
   the chrome's stall when an art family is applied (section 4); the frames after it cost what Graphite's and Paper's
   cost. A richer material (more surfaces, larger textures, a shader) would need its own row.
6. **The defaults collide.** In D02's own families, 8 of 13 slots of the flow (Graphite) and 10 of 13 (Paper) are not
   distinct from their nearest neighbour; the overlay equals the ghost in Graphite (OKLab distance 0.000, Paper 0.067), and
   Preview equals Stale in Graphite (0.000, Paper 0.067). The art values fix this for the flow; the defaults stay as D02 shipped them.
7. **What the flow does not reach.** The five placeholder instrument groups (`arrow.*`, `orientation.glyph.*`,
   `set.kind.*`, `block.mark.*`, `block.outline.*`) have no place in D02 and were not drawn. The certificate-point
   glyphs of ADR-D02.26 are count-only in D02 (art-hook list, section 3), so the probe could not test them either.

## 6. What K2's art round must change

In the order the art round meets them:

1. **Decide the scene's materials.** Either the core draws fog, glow, edge brightness and edge weight (a renderer
   change on a critical path, with its own frame-time row), or the theme format stops carrying them, so the art line
   never authors values that draw nothing. Until one of the two lands, only the scene's background is art.
2. **Give instruments more than a colour.** The flow's view instruments need a width at the native size, a dash or
   hatch pitch, an opacity and a rule for pieces below a few pixels (fill, outline or nothing), per family. Each is a
   new token or slot, so each is a request under ADR-D01's frozen list, not an art value. Without them the Off-lattice
   tint at a deep state is a colour field, whatever colour the art line picks.
3. **Read every slot by name.** `mark.jumble` must colour the Jumble mark, as the two requested slots now do. A check
   that every slot in `system.json` has a reader in the product would find the rest; the probe checked only the
   flow's slots.
4. **Settle the surface paint.** Keep or replace the probe's `surfaceArt` (gradient, grain, edge): a painted surface
   needs the family's corner radius (Paper), the view frame and frame ground need paint with an empty centre (Route
   B), and a richer bake should leave the main thread or be cached per family. The per-frame cost of the probe's paint
   is within the noise of two runs, and its bake adds about 30 ms once (section 4).
5. **Set values for the shipped families.** The art round sets the flow's colours in Graphite and Paper themselves, not
   only in copies: the defaults' collisions (section 5, item 6) are in the families a user sees first. The art copies'
   values are one solution that passes the distinctness bars, the colour-vision checks and the text contrast; they are
   not taste picks.
6. **Probe again where the flow could not reach.** The five placeholder instrument groups and the certificate-point
   glyphs need ADR-D03's canvas; the same probe (`art_probe.py`, one flow, default against art, both families) can
   run there.

## 7. Status of the probe's code

The probe's code is on the branch `claude/art-capacity-probe-b0cef1` and is not merged. The owner decides whether it
merges; on 1 December 2026 the owner said the D02 follow-up sessions open no pull request of their own, so the
integrator takes what the owner wants into D02's follow-up. Merging it would bring:

- the `surfaceArt` block and its painter (no change for a family without the block);
- the two requested slots as roles, read by name, with D02's fallbacks in Graphite and Paper (no visible change);
- two more families and presets, `graphite-art` and `paper-art`, which the product's preset list would show to users
  (an owner decision: they are probe values, not picks);
- `tools/perf/d02/art_probe.py`.

This report stands without the code: its measurements name the build, the state and the commands that made them.

The owner's decision (1 December 2026): "只给报告，代码以后K2要用" - only this report goes in, and K2 uses the code
later. The branch stays on origin until then.

## 8. Found on the way (D02, not changed here)

- `renderer/shell/gate_d02.py:211`: `gated_launcher`'s inner `gated(args, cwd, env_in, **options)` takes the
  environment as a positional argument, but `launch.py:500` passes `cwd=` and `env=` as keywords, so every gate row
  through it raises a `TypeError` before the shell starts (since `92513a03`, still so on main `5263798a`). The probe
  uses a launcher of its own with the same environment.
- `jumble.word.commit` is the command layer's call, not a row of the shell's palette: a script step
  `command jumble.word.commit` does nothing and says nothing. A script commits a staged repair with `Ctrl+Enter`, as
  D02's `preview` script does; the probe's first four commit runs used the command and were replaced.
- The blank capture after row 2 is stepped (section 4).
- Look Lab's headless Godot lane (`python tools/looklab/check.py --godot`) fails one check, `a5-live: the Tune panel
  is not in the right dock`, on D02's head `6663b695` without the probe's changes as with them. The lane stops there,
  so A5's sweep and injected faults did not run; the lanes before it (stage 0, the smoke run, LL3 to LL8) and all 402
  offline checks pass.
