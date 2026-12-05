# ADR-D02 art hooks for K2's art line

What ADR-D02's build leaves for the art line to draw, at D02's freeze (1 December 2026). K2's A1 to A4 reads this
list with the art script and the list of data still to wire (`docs/progress/1.0/adr-d02-build-framework.md`, K2's
order). It holds no owner rating data; Taste Lab candidates would be cited by ID only, and none is cited here.

## 1. Placeholder instruments (ADR-D01.77)

ADR-D01.77's instruments that had no roles are registered with revision 4's values and neutral placeholder drawings.
D02 places none of them; ADR-D03's canvas places them, and the art line draws them.

| Group | Values, in revision 4's order | Instrument | Source |
|---|---|---|---|
| `arrow.*` | `state`, `operation` | `arrows` | ADR-D01.77 |
| `orientation.glyph.*` | `trivial`, `c2`, `c5`, `d5`, `a5` | `orientation-glyphs` | ADR-D01.77 |
| `set.kind.*` | `query`, `piece`, `position` | `set-kind-glyphs` | ADR-D01.69 |
| `block.mark.*` | `attained`, `protected`, `selected` | `block-marks` | ADR-D01.69 |
| `block.outline.*` | `home`, `referenced` | `block-marks` | ADR-D01.69 |

- The roles and their meanings are in `tools/looklab/data/design/system.json`, with colours in both theme families
  (`themes/graphite.json`, `themes/paper.json`). Each role's cue reads "placeholder until the art line draws it".
- The placeholder drawings (`InstrumentPlaceholders`, `InstrumentGlyphs`) are a plain square with a letter and a
  count of ticks, or a plain rectangle for the outlines.
- `D02InstrumentPlaceholders` (`tools/looklab/tests/D02InstrumentPlaceholderTests.cs`) pins the contract the art must
  keep:
  - each group has exactly revision 4's values, and every value resolves to a drawing;
  - two values of one group never draw the same;
  - every value's colour is a neutral step in every theme.
- Proposal, not built: where D02 shows a set's kind in words (the Focus layer editor's kind buttons in
  `PieceFilterUi.cs` and the focus layer's rows), the `set.kind` glyph could replace or join the word. This serves
  K2's fewer-words item.

## 2. Two new design slots

Each adds a name to ADR-D01's frozen round-1 slot list. The owner accepts them with ADR-D02 at the freeze card; until
then the fallbacks below stay.

| Slot | What it colours | Fallback in D02 |
|---|---|---|
| `tint.jumble.off_lattice` | Pieces off the lattice in the tints | The darker of `surface.window` and `text.primary` |
| `line.jumble.overlay` | The cut-trace overlay of a named cap | `state.preview` |

## 3. Glyphs moved to K2's art round

- The certificate-point glyphs of ADR-D02.26 (owner, 30 November 2026, "G3字形测试按推荐来"):
  - the below and above glyph pairs, drawn in both views, as tier 2 content glyphs (owner, 25 November 2026);
  - their own gate row: at least 1,654 points for one blocked grip, in both views, measured in the art round's full
    frame-rate gate;
  - the owner's acceptance, with the PHS.52 look-cost revision.
- Until then the slice shows the points' count in their place, and D02's G3 row is count-only.

## 4. Taste findings

The refinement scan (Fable's views half and Sol's cross-check, 27 November 2026) marked each visual problem
`functional` or `taste`. The functional problems were fixed in D02's build round. Taste means colour values,
materials, motion and polish; those problems go to K2's art line (UI/UX freeze rounds 3 and 4) and were not fixed in
D02.

- **R-2, the Hopf rings' fit.** Its functional part, the fit zoom, was fixed with R-1 in build group C. The look of
  the fitted Hopf chart is the art line's.
- **R-8.** Marked taste and routed to K2's art line. The scan's working notes kept only its ID and route, so K2's
  A1 reads the views again for it.

## 5. How K2 uses this list

- K2's A1 to A4 writes the art script from sections 1 to 4, with the owner's reduced Taste Lab picks.
- Each art candidate carries its measured look cost.
- The art lands in the one art and refinement round, after the delta wiring and its six-flow checks, and before one
  full frame-rate gate.
