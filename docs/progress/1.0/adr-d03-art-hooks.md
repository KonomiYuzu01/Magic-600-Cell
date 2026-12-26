# ADR-D03 art hooks for K2's art line

What ADR-D03's canvas and UI/UX shell leave for the art line, read on main at `243ab760` (7 December 2026), after
part 1 of the build framework (`docs/progress/1.0/adr-d03-build-framework.md`); section 11 adds what part 2 will
leave, from the A4 picks. K2's art script reads this list
together with ADR-D02's (`docs/progress/1.0/adr-d02-art-hooks.md`). It holds no owner rating data and cites no Taste
Lab candidate.

Evidence kind: source reading only, in a Linux cloud session. No product window ran. "No reader" below means a text
search of the code found none; such claims are marked as inferred.

Path prefixes, as in the A1 gap list: `Chrome/` = `tools/looklab/app/Chrome/`; `design/` = `tools/looklab/data/design/`;
`shell/` = `renderer/shell/project/`. "Gap list" is `docs/progress/1.0/adr-d03-a1-gap-list.md`, "framework" the build
framework above, "probe" `docs/progress/1.0/art-capacity-probe.md`, "sequence"
`docs/progress/1.0/level-game-learning-sequence.md`, and D01
`docs/architecture/1.0/design/adr/ADR-D01-design-system.md`.

Not art hooks: panes that read "not in this build yet" outside sample mode wait for K2's wiring, not for the art line
(`shell/ShellChrome.cs:42,153`).

## 1. Instruments (ADR-D01.77)

ADR-D01.77 fixes each instrument's meaning and number of values; its drawing is the art line's
(`docs/architecture/1.0/design/adr/ADR-D01-rev4-solving-surface.md:29`).

### 1.1 Placeholder instruments, still not placed

ADR-D02's list says "ADR-D03's canvas places them" (`adr-d02-art-hooks.md:10`). Part 1 of D03 places none.

| Group | Values | Placeholder now | Where D03 is to place it (gap list :139) |
|---|---|---|---|
| `arrow.*` | `state`, `operation` | A 1 px line, a square with S or O at its head (`Chrome/Ui/InstrumentGlyphs.cs:16-21`) | Cycles and the preview; LV7's figure draws state arrows (sequence :193-194) |
| `orientation.glyph.*` | `trivial`, `c2`, `c5`, `d5`, `a5` | A square with T, C2, C5, D5 or A5 and one to five ticks (`InstrumentGlyphs.cs:12-13,31-44`) | Rail cells, in place of the rail's own group glyph (`Chrome/Ui/OrbitRail.cs:178,197-209`); Local (LV13, sequence :263) |
| `set.kind.*` | `query`, `piece`, `position` | A square with Q, P or O | Library rows, which use the tier-1 icons `library.set.*` today (`Chrome/Model/Library.cs:79-83`); the focus layer editor, whose kind buttons show words (`Chrome/Ui/PieceFilterUi.cs:72-86`) |
| `block.mark.*` | `attained`, `protected`, `selected` | A square with A, P or S | Views and Library, once D03-C-14 builds the blocks (gap list :138) |
| `block.outline.*` | `home`, `referenced` | A 1 px rectangle, a square with H or R at its top-left corner (`InstrumentGlyphs.cs:24-29`) | As `block.mark.*` |

- Nothing outside the tests calls them. `InstrumentPlaceholders` is read only by
  `tools/looklab/tests/D02InstrumentPlaceholderTests.cs`; `InstrumentGlyphs` is called by nothing.
- Each value is `neutral.9` in both families (`design/themes/graphite.json:217-231`,
  `design/themes/paper.json:217-231`). Each role's cue reads "placeholder until the art line draws it" (`design/system.json:809-883`).
- The squares take their size from the Grip frame marks and draw with Godot's fallback font, not a type role
  (`InstrumentGlyphs.cs:33,35`).
- The contract the art keeps is ADR-D02's: revision 4's values, one drawing per value, no two alike, neutral colours
  (`adr-d02-art-hooks.md:24-28`).
- Status: D03-C-15 goes to A3 topic 2 (gap list :139). Part 1 leaves it out (framework :754, :780); part 2 takes the
  rows that A3 and A4 settle (framework :822).
- Gate: the art-capacity probe runs again on D03's canvas once the groups are placed (D03-T-09, gap list :236; probe
  :246-248).

### 1.2 Instruments the build draws in code

Each draws now, with a meaning that holds. The art line may redraw it and keep the meaning.

| Instrument | Slots | Drawn now | Note |
|---|---|---|---|
| Grip frame marks | none: the instrument has no roles (`design/system.json:1406-1409`) | A circle or a box in `window.background`, the label in `text.primary`, fallback font (`Chrome/Ui/GripMarks.cs:17-28`) | LV2 names `grip.frame_mark.n` (sequence :129), which the design data lacks |
| Rail cells | `rail.cell.*`, `rail.status.*` | Id, group glyph, residual track, solved, lock and Next marks (`Chrome/Ui/OrbitRail.cs:166-195`) | The residual level draws in `rail.status.open` or `rail.status.permitted_residual` (`:181`), not in `rail.cell.residual_level` |
| Locks | `rail.lock.*` | A closed padlock for whole, an open one with kind marks for partial (`OrbitRail.cs:211-228`) | |
| Strip cells, anchors, Next | `strip.*`, `anchor.*`, `strip.next` | `StripGlyphs.Draw` (`Chrome/Ui/SolvingSurface.cs:15-19`) | LV5 (sequence :166) |
| Status patterns and protection marks | `design/status-patterns.json:3-16` | Shape, colour role, spacing, width and angle per pattern; the core draws them from channel 3 (`renderer/core/include/sa2_interop.h:1428-1446`) | Inferred: a new shape needs a core change, since the shapes are fixed codes. LV4 names `pattern.*` and `protection.kind.*` (sequence :153-154); the data keys them as status patterns and marks, coloured by `state.*` and `text.primary` |
| View instruments of D02 | `state.preview` and others | One colour role each (probe :199-205) | Probe: they need a width, a dash or hatch pitch, an opacity and a rule below a few pixels; each is a new token or slot request (probe :231-234) |
| Lamps and the commit status | `lamp.*`, `commit.status.settling` | A filled or empty dot (`Chrome/Ui/SessionCells.cs:8-14`); the settling lamp (`Chrome/Ui/SessionPanels.cs:50-57`) | |
| Chips, draft phases, Goal slot | `chip.check_mode.*`, `draft.phase.*`, `commit.goal.*` | Coloured text (`Chrome/Ui/DraftLine.cs:58-72`) | LV6 (sequence :180) |
| Draft/Direct mark | `mark.route.*` | `RouteMark.Draw` (`DraftLine.cs:81-83`); also on out-of-context key caps (`Chrome/Ui/KeyMapPanel.cs:229`) | |
| Numerals | `numeral.*` | `numeral.undefined` by name (`Chrome/Model/ToolSlots.cs:236`) | |
| Tool slot states | `slot.tool.*` | Named by state (`ToolSlots.cs:168`) | LV8 (sequence :207) |
| Effect signature | none | `SignatureMarks` (`Chrome/Ui/LibraryPanel.cs:112`) | See section 2.2 |
| Progress ring on the originating panel (ADR-D01.26, D01:220) | none | Not drawn (gap list :86) | Its drawing is open in A3 topic 4 (framework :721) |

## 2. Slots

### 2.1 Slots that exist and wait for their drawing

- **`rail.moment.complete`**, the completion moment (`design/system.json:512-516`). It is a surface with a role and no
  style (`design/system.json:1331-1336`). No reader in the code (inferred). History's completion row draws its moment
  as the tier-1 icon `task.ok` in `rail.cell.solved`, only while rewards are on (`Chrome/Ui/SessionPanels.cs:682-696`);
  the rail's solved mark draws in `rail.cell.solved` (`OrbitRail.cs:186`). Part 1 leaves its drawing out (D03-S-06,
  framework :749; conflict 9, gap list :311). The art line supplies its drawing and its style. Reward occasion 3, LV14
  (sequence :273, :374).
- **`mark.practice`**: cue "a tab on the view border's corner" (`design/system.json:659-663`). It draws as a chip in
  the view's mark row (`Chrome/Ui/ChromeFrame.cs:133-137`, through `shell/D02/ShellSession.cs:131`). Its glyph id
  `mark.practice` was not in `design/icons.json`, so the chip showed the id as text (seen in the product's window on
  26 December 2026); since then it has the glyph `flask-conical`, which the art line may replace. D03's C4 repeats it on every free pane head
  (`ChromeFrame.cs:848-850`).
- **`mark.jumble`**: cue "a notched corner on the view border" (`design/system.json:664-668`). Its colour slot is not
  read: the mark and the top bar's mode cell take `accent.strong` (`Chrome/Ui/JumbleHost.cs:772`,
  `ChromeFrame.cs:637-638`), as the probe found (probe :206-208). Its glyph is the Lucide placeholder
  `square-dashed-bottom` (`design/icons.json:167`).

### 2.2 Slot names in the code only

Each is a `slot` name the dumps read. None is a role in `design/system.json`, so a value set by these names draws
nothing (inferred).

| Name | Draws now with | Where |
|---|---|---|
| `mark.explore` | the icon `follow.pause` in `severity.warning` | `Chrome/Model/Explore.cs:9,31-33` |
| `mark.colours` | the icon `panel.appearance` in `severity.warning` | `Chrome/Model/ColourMark.cs:12,21` |
| `history.entry.completion` | a plain row | `Chrome/Ui/SessionPanels.cs:672`; named by LV14 (sequence :273) |
| `signature.slot` | the Library rows' marks | `SessionPanels.cs:66`; named by LV7 (sequence :193) |

### 2.3 Proposed slots (sequence section 6)

No frozen list names them. Each needs the owner's acceptance at K2's card, as D02's two new slots do (sequence
:377-378).

| Proposed slot | Placeholder now | Where |
|---|---|---|
| `keymap.key.disclosed` | PV-3: the key draws as bound (`keymap.key.bound`) with the word "new" before its label | `Chrome/Ui/KeyMapPanel.cs:221-223,231,249-250`; `Chrome/Model/KeyMap.cs:383-388`; framework :158, :179 |
| `learn.level.{open, passed, transferred}` | The words in two fixed places on each node of the ladder's diagram: "open" or "passed", then "transferred" or "not measured". The node is a plain box and an arrow a plain line (part 2, step E7) | `Chrome/Ui/LearnPane.cs` (`LearnNode…`, `LearnMarks…`, `LearnDiagramLayout`); `Chrome/Model/Learn.cs` (`FixedMarks`, `LearnDiagram`); `tools/looklab/data/learn/levels.json` (`marks`, `after`) |
| `reward.unlock.{first_insertion, first_block}` | The words "Reward:" and what the reward is, on the open card; a container with no drawing, its meta `slot` naming the slot (part 2, step E8) | `Chrome/Ui/LearnPane.cs` (`LearnReward`); `Chrome/Model/Learn.cs` (`LearnReward`, `RewardLine`); `tools/looklab/data/learn/levels.json` (`reward`) |
| `moment.whole_puzzle` | The same surface on LV15's card | as above |

The motion row `reward.mark` exists (`design/motion.json:77-84`) and has no product surface (section 6).

### 2.4 Encoding slots with no reader

Besides `rail.moment.complete` (section 2.1), no code under `tools/`, `renderer/` or `rust/` outside the tests reads
these slots by name (inferred from a text search). An art value set on them does not draw today. The probe asks for a
check that every slot has a reader (probe :235-237).

| Slot | Line in `design/system.json` | Note |
|---|---|---|
| `rail.cell.residual_level` | 452 | The track draws in `rail.status.*` (section 1.2) |
| `rail.cell.lock` | 462 | The locks draw in `rail.lock.whole` and `rail.lock.partial` |
| `rail.lock.none` | 477 | Cue "no mark" |
| `commit.bar.whole_only` | 654 | The bar shows words (`Chrome/Ui/SessionPanels.cs:204`); the cue also asks for a bracket |
| `pattern.cut.inside_only` | 724 | ADR-D02.27 |
| `pattern.cut.outside_only` | 729 | ADR-D02.27 |
| `material.exposed_face` | 794 | ADR-D02.25 |
| `material.exposed_face.tinted` | 799 | |

## 3. Surfaces and materials

ADR-D01.77's surfaces are for the art line to paint. Each has a style of its own (`Chrome/Ui/ChromeTheme.cs:82`;
`design/system.json:1238-1337`). Today each style is flat, from one role, or empty.

| Surface | Style | Now | Placed at |
|---|---|---|---|
| The shell | `FrameGround` | `window.background` (`ChromeTheme.cs:71`) | `ChromeFrame.cs:552` |
| The strip's ground | `StripGround` | `strip.ground`, `panel.border` (`ChromeTheme.cs:73`) | `Chrome/Ui/SolvingSurface.cs:154` |
| The rail's ground | `RailGround` | `rail.ground`, `panel.border` (`ChromeTheme.cs:74`) | `OrbitRail.cs:25` |
| The top bar | `BarTop` | `control.background` or `panel.background` (`ChromeTheme.cs:66-70`) | |
| The docks | `DockLeft`, `DockRight`, `DockBottom` | `panel.background`, one edge (`ChromeTheme.cs:66-70`) | |
| The view border | `ViewFrame`, `ViewFrameFocus`, `ViewFrameOpen`, `ViewFrameOpenFocus` | `window.background`, a border (`ChromeTheme.cs:72,76-81`) | `ChromeFrame.cs:71,178` |
| The key map's body | `KeyMapBody` | a popup box (`ChromeTheme.cs:84`) | `KeyMapPanel.cs:127` |
| Help figure plates | `HelpPlate` | empty (`ChromeTheme.cs:85`); the figure on `field.background` in `text.dim` and `accent.strong` (`Chrome/Ui/HelpCard.cs:126-127`) | `HelpCard.cs:86` |
| The Learn layout | `LearnGround` | empty (`ChromeTheme.cs:85`) | `Chrome/Ui/LearnPane.cs:40` |
| Empty states | `EmptyState` | empty (`ChromeTheme.cs:85`); a dimmed 48 px glyph and at most six words (`ChromeFrame.cs:24-35`, `ChromeIcons.cs:14`) | `Chrome/Ui/PanelStateBox.cs:18` |
| The completion moment | none | section 2.1 | |

- Recolouring a surface leaves the views unmarked; recolouring an instrument marks them (`Chrome/Model/Tokens.cs:419`;
  `renderer/shell/d02_scripts/frame-layers.json:5`).
- The probe's surface paint (`surfaceArt`: gradient, grain, edge) is on an unmerged branch; the owner kept the report
  and left the code for K2 (probe :250-265).
- Measured by the probe, for the art round: no per-frame look cost the runs can resolve (chrome draw medians 1.67 to
  1.80 ms); a family switch costs about 30 ms once, for the bake on the main thread (probe :134-141, :214-216).
- To settle (probe :209-213, :238-241): painted surfaces lose Paper's corner radius; the view border and the shell's
  ground need paint with an empty centre (Route B); a richer bake should leave the main thread or be cached.
- **Scene materials.** Each family carries three scene looks with fog, glow, edge brightness and edge weight
  (`design/themes/graphite.json:233-260`). The core draws only the background
  (`renderer/core/include/sa2_interop.h:1399-1400`). Either the core draws the four, a renderer change with its own
  frame-time row, or the theme format drops them (probe :228-230).

## 4. Figure plates

- The product draws three figure kinds, polytope, cell and grip (`Chrome/Model/Help.cs:11`), as orthographic line
  drawings of the exact vertices (`Help.cs:316`). Four glossary terms map to them
  (`design/help-figures.json:5-10`). The Learn pane shows the selected term's figure, or the polytope
  (`Help.cs:142`; `LearnPane.cs:137-138`).
- The ladder's card (PV-2) holds the level's skill line and keys, not a plate of its own (`LearnPane.cs:100-104`;
  framework :178, "the art line for plates").
- The plate list for the art script is the sequence's figure lines (sequence :387-388). None of the thirteen is among
  the three kinds the product draws.

| Level | Figure | Sequence |
|---|---|---|
| LV1 | One piece outlined in both views at once | :118 |
| LV2 | A keycap and its frame mark side by side | :129-130 |
| LV3 | One rail cell expanded | :142 |
| LV4 | The same word passing Net and failing Strict | :154 |
| LV5 | The strip with its six items linked to their anchors | :166 |
| LV6 | Three segments of one draft | :180-181 |
| LV7 | A three-cycle drawn with state arrows | :194 |
| LV8 | Prepare, Core and Cleanup around one piece | :207-208 |
| LV9 | One Template bound to two strips | :220 |
| LV10 | A Home block and a referenced block | :230 |
| LV11 | A piece set following its pieces | :241 |
| LV13 | One glyph per group type | :263 |
| LV14 | The residual level reaching the solved mark | :273-274 |

LV0 adds the first-launch empty state and the plates themselves as surfaces (sequence :106-107).

## 5. Glyphs, icons and type

- **Tier-1 icons.** `design/icons.json` holds 136 ids, each a Lucide glyph with a text fallback
  (`design/icons.json:4-5`); the shell loads them at `shell/ShellChrome.cs:116-117`. Lucide is the placeholder; the
  final set is drawn by the design and art session from the project's geometry (ADR-D01.53, D01:351-353).
- **Tier-2 glyphs.** The Gallery counts the 18 ids under `glyph.`, `layer.` and `mark.` as tier 2
  (`Chrome/Ui/Gallery.cs:464`); all 18 are Lucide placeholders too. Tier 2 follows a 16 px legibility test; until it
  passes, rows use tier-1 icons with labels (ADR-D01.54, D01:354-356). These files record no result of the test.
- **Gesture icons** in the views' status lines: not built. Their ids and content are A3 topic 1's first (framework
  :579; gap list :101). The status line composes text only (`Chrome/Model/Frame.cs:289-303`).
- **Type.** The roles ui, content and code use IBM Plex Sans, IBM Plex Serif and Lilex (`design/system.json:130-200`);
  the ramps are round 3's (gap list :215). The Grip frame marks and the placeholder squares use Godot's fallback font
  instead (`GripMarks.cs:21`; `InstrumentGlyphs.cs:35`).
- **Notation check.** A font acceptance for the art line (framework :610, :763; ADR-D01.48, D01:328-330). The Gallery's
  type page lists, for each role, the notation glyphs its face chain lacks (`Chrome/Ui/Gallery.cs:256,451-456`). The
  check itself has not run (gap list :176).

## 6. Motion

- The motion table has 24 rows (`design/motion.json`, version 2). Durations and curves are tokens
  (`design/system.json:203-243`); the curves are tuned in G5 (ADR-D01.55, D01:357-362). The art line supplies the
  curves and durations.
- The shell's own uses are listed in `Chrome/Model/MotionUses.cs:16-47`. Only `jumble.sweep`, `twist.queued`,
  `jumble.half_turn`, `view.transition`, `dock.open` and `strip.change` animate; the rest are static or held. The
  sweep and the half-turn read their seconds and curves from the table (`shell/ShellChrome.cs:127-128`).
- Rows with no use outside the Gallery's player (inferred from a text search): `twist.committed`, `span.flash` and
  `task.done` (`design/motion.json:5-12,37-44,53-60`). The gap list records no completion flash in the bottom panel
  (gap list :87).
- **Rewards.** `reward.mark` is held and `orbit.complete` static (`MotionUses.cs:39-41`). The Gallery's "Milestone
  marks" switch turns them off (`Gallery.cs:494`); the appearance stores `rewards=off` (`Chrome/Model/Appearance.cs:87`).
  Both read on by default in the code (`Appearance.cs:19`; `SessionPanels.cs:448`); the gap list records the default
  as the owner's (conflict 9, gap list :311). The motion of the reward surfaces in section 2.3 waits for those slots.
- LV2 names the twist motion rows (sequence :129).

## 7. Sound

- Fourteen cue ids sit on motion rows (`design/motion.json`). A cue is a slot only, with no audio
  (`Chrome/Model/Gallery.cs:10-13`). Revision 6 freezes six events and their ids as table version 1
  (`docs/architecture/1.0/design/adr/ADR-D01-rev6-a6-fixes.md:74-83`).
- Sound waits for one G5 comparison, then the full table in round 3; every cue has a visual equivalent and mute, and no
  cue tells a good result from a bad one (ADR-D01.56, D01:363-366). The table parser refuses such words
  (`Chrome/Model/Gallery.cs:44`).
- Mute exists only as the Gallery's switch, muted by default (`Chrome/Ui/Gallery.cs:493`;
  `Chrome/Model/Gallery.cs:70`). The command table has no mute row (gap list :221).
- History's completion moment carries `cue.orbit` as data (`SessionPanels.cs:694`). No code plays a sound.

## 8. Values

- **Theme tokens.** Two families, Graphite and Paper, each with OkLCH ramps, knobs, roles and scene looks
  (`design/themes/graphite.json:22-260`, `design/themes/paper.json:22-260`). Values are round 3's (gap list :216).
- **Sticker palette.** Eight candidates, four per family (`design/palettes.json`). The owner picks among those that
  pass G4 and the colour-vision checks in round 3 (ADR-D01.52, D01:346-347; gap list :217); the product refuses one
  that fails (`Chrome/Model/SceneLook.cs:38`).
- **Status patterns** keep one meaning in every theme (gap list :61); their values are in
  `design/status-patterns.json:3-16`.
- **Density and grid.** Compact grid, borders before shadows, no nested cards (gap list :113); the density table is in
  `design/system.json`, from line 4.
- **Measured collisions.** In the shipped families 8 of 13 of the probe flow's slots (Graphite) and 10 of 13 (Paper)
  are not distinct; the overlay equals the ghost in Graphite (probe :217-219). The bars are 0.09 OKLab normally and
  0.045 under each simulation (probe :172-173). The art round sets these values in Graphite and Paper themselves, not
  only in copies (probe :242-245).

## 9. What D03 placed of ADR-D02's hooks

The gap list reads D02's and D03's canvas work together: D02 carried the base, D03 finishes it (conflict 2, gap list
:288-292). On main, part 1 of D03 placed none of D02's art hooks.

| ADR-D02 hook | State on main | Evidence |
|---|---|---|
| Section 1: the five placeholder groups | Not placed; D03-C-15 waits for A3 topic 2 | Section 1.1 above |
| Section 1: the `set.kind` glyph in place of the word (proposal) | Not built; the kind buttons show words | `Chrome/Ui/PieceFilterUi.cs:72-86` |
| Section 2: `tint.jumble.off_lattice` | Not in the design data; the darker of `surface.window` and `text.primary` | `Chrome/Model/JumbleTint.cs:72,86` |
| Section 2: `line.jumble.overlay` | Not in the design data; the overlay takes `state.preview` | `Chrome/Model/JumbleOverlay.cs:22-24` |
| Section 2: acceptance of both slots | The owner's, at the freeze card | gap list :243 (D03-G-02) |
| Section 3: certificate-point glyphs | Count only: "glyphs wait for their gate row" | `JumbleOverlay.cs:9,102-103` |
| Section 3: their gate row | At least 1,654 points for one blocked grip, both views, in the art round's full frame-rate gate | `adr-d02-art-hooks.md:47-48` |
| Section 4: taste findings R-2 and R-8 | No D03 row names them (inferred from a search of the gap list and the framework) | – |

Also from D02 and still open: `mark.jumble` is not read (section 2.1), and the probe's two slots read by name live only
on its unmerged branch (probe :250-262).

## 10. How K2 uses this list

- K2's A1 to A4 writes the art script from this list and ADR-D02's, with the owner's reduced Taste Lab picks.
- The slot and token requests (sections 2.3 and 2.4, and the instrument tokens of section 1.2) are requests under
  ADR-D01's frozen list; the owner accepts each at K2's card.
- Each art candidate carries its measured look cost.
- The art lands in the one art and refinement round, before one full frame-rate gate. D03's gate row for the shell
  is at least 30 fps on average and a 99th-percentile frame time of at most 33.3 ms (framework :653).

## 11. Part 2: what the A4 picks leave for the art line

Added on 7 December 2026 with part 2 of the framework (its section 12). Part 2 builds each art-heavy pick as
structure on sample data: plain boxes, plain lines, words and the design data's existing tokens. The drawing is listed
here. "Step" is the framework's step; "ADR-D03" is the item of the draft record,
`docs/architecture/1.0/design/adr/ADR-D03-canvas-ui-ux.md`. Nothing below exists on main yet: each row names what the
step will leave, and its file and line are filled in when the step lands.

### 11.1 Proposed slots

ADR-D03's section 7 proposes these. As in section 2.3, each needs the owner's acceptance at K2's card; until then the
build draws the placeholder.

| Proposed slot | Placeholder the step draws | Step | ADR-D03 |
|---|---|---|---|
| `mark.overlap.{unsigned, toward, away}` | A ring at the Target's anchor; a dot inside it for "toward", a cross for "away" | C10 | .25 |
| `mark.outside.{directed, undirected}` | A short bar on the pane's edge; with a chevron when the direction is known | C10 | .25 |
| `layout.change` | The one-time edge `state.preview` gives, on each changed layout cell | C21 | .8 |
| `strip.change` | A static edge on each changed strip cell, until the next command | B8 | .29 |
| `pick.layer` | The pick-layer cell's border, and the layer's name in the status line | C12 | .19 |
| `panel.plate.{empty, loading, error}` | A text plate with one line of words | C17 | .10 |
| `panel.stale` | Diagonal stripes over the content, drawn in code | C17 | .10 |
| `panel.ring.{busy, armed}` | A ring on the tab, drawn in code; the armed ring is thicker | C17, A11 | .10, .53 |
| `keymap.key.armed` | The Esc keycap with the bound look and the word "armed" | A11 | .53 |
| `outline.history.moved` | The cue D02 uses for a moved set | C14 | .16 |
| `block.anchor` | A small square at the block's projected place, with the block's name | C8 | .21 |

`keymap.key.disclosed`, `learn.level.*`, `reward.unlock.*` and `moment.whole_puzzle` stay as section 2.3 lists them;
A12 keeps the word "new" and E7 the three words.

### 11.2 Instruments

| Instrument | What part 2 does | What the art line draws | Step |
|---|---|---|---|
| `arrow.state` | Placed in each main view, between the two anchors, as a plain line with a head | The arrow, and how it reads over both theme families and every scene look; its minimum length is a value (11.5) | C10 |
| The overlap and outside marks | Placed as plain glyphs | Their drawing, as one family with the arrow | C10 |
| `orientation.glyph.*` | Placed on the rail's cells in place of the rail's own glyph | The glyphs, at the rail's cell size | D15 |
| `set.kind.*` | Placed on Library rows and in the focus-layer editor | The glyphs | D15 |
| Operation arrows in Cycles | Chrome lines over the schematic's fixed positions, in the middle pane only | The arrows and the schematic's nodes; scene arrows wait for K2 | B13 |

### 11.3 Figures and surfaces

| Surface | Structure part 2 builds | What the art line draws | Step |
|---|---|---|---|
| The ladder's sequence diagram | Nodes in columns by the `after` arrows; plain boxes and lines; card, Try and marks on each node | The nodes, the arrows, the route's look as a whole, and the thirteen figure plates of section 4 inside the cards | E7 |
| The unlock surfaces | What a reward unlocks, as a line of words on the LV8 and LV10 cards | The two unlock drawings and the whole-puzzle moment | E8 |
| The reward mark on a History entry | A text mark in the entry's row, withdrawn on undo | The mark and its motion (`reward.mark`, section 6) | B9 |
| The layout preview's schematic | Named boxes in the layout's proportions; the panes it would close are marked by a word | The schematic's look and the mark for a pane that closes | C20 |
| The radial drag editor | The radial drawn open with text sectors; drag targets as plain outlines | The open radial, the drag's hint and the drop's hint | A18 |
| The twist radial and the Grip frame radial | Text sectors; the Grip frame radial shows each path's two keys | Sector glyphs for the eight third-turns, the three half-turns and the twelve frames | A15, A16 |
| The pane drag's drop zones | Plain rectangles; the refused zone shows the invalid hint and its reason | The zones and the refused hint | C18 |
| The import's confirm bar and the commit bar | One line of words and buttons, in the form of the branch switch's gate | The bars' surface, shared with section 3's styled surfaces | B12, D10 |
| The compare result | Words: "Equal" or "differ", each orbit's differing slots, the last shared entry | A mark for a differing slot | D12 |
| The block map | Outlines with the views' existing cue; anchors as squares | The outline's look per block and the anchor glyph | C8 |

### 11.4 Motion

| Motion | Now | Step |
|---|---|---|
| The state arrow's change of case | A cut, by ADR-D03.25; no motion row | C10 |
| The held flip of Compare | A cut between the two states while the key is held | C15 |
| The one-time marks (`layout.change`, `pick.layer`) | Appear and clear with no curve | C12, C21 |

A curve for any of these is a request under the frozen motion table, as section 6 says.

### 11.5 Values

| Value | Now | Who settles it |
|---|---|---|
| The arrow's minimum length L_min and the 1.25 band | Tuned values in the design data | The art round, with the arrow's drawing |
| The depth margin that signs the overlap mark | A tuned value | The art round; a numeric rate is K2's (ADR-D03, section 10) |
| The class-opacity amounts that ship as presets | The control runs from 0 to 1; no amount ships | A G4 check per shipped amount (ADR-D03.20) |
| The pinned cards' cap | 4, set from 1 to 8 | Settled (ADR-D03.34) |

## Counts

| Group | Hooks |
|---|---|
| 1. Instruments | 18 (5 placeholder groups, 13 drawn in code) |
| 2. Slots | 19 (3 existing, 4 in code only, 4 proposed, 8 with no reader) |
| 3. Surfaces and materials | 11 (10 styled surfaces, the scene materials) |
| 4. Figure plates | 13 |
| 5. Glyphs, icons and type | 5 |
| 6. Motion | 3 (curves and durations, unused rows, rewards) |
| 7. Sound | 2 (the cues, the mute surface) |
| 8. Values | 5 |
| 11. Part 2 (not built yet) | 33 (11 proposed slots, 5 instruments, 10 figures and surfaces, 3 motions, 4 values) |

Not placed to a line, because no code exists for them: `reward.unlock.*`, `moment.whole_puzzle`, the thirteen figure
plates, the progress ring, gesture icons, any sound player, and D02's R-8 (its record keeps only the ID).
