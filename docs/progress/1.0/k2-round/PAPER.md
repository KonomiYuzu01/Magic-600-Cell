# PAPER: the style `paper`, reserved (pieces PA1 to PA4)

One sheet of paper with two sides: what belongs together is joined by a fold, what can be pressed is cut and shows the cool back, a sequence is a strip folded once for each step, the puzzle lies below and is seen through a cut opening, and colour is only ever a wash that measures something. It is one of the two styles of a first start [Q15.6].

Needs: S5 S6 S7 S9, and S4 joined | Before: JOINT-LOOK | Size: L | Pieces: 10

## 1. Stands already

- The reader, the resolver, `styles/plain/style.json`, the baker, `common.gdshaderinc`, `edge.gdshader`, `shade.gdshader` and the bench (see `tests/K2StyleS1Tests.cs`, `S2`, `S3`); S4's nine-slice recipes for `el.*`; S5's plans with `paper.solve`; S6, S7, S9.
- Nothing of this style is in the code. Private: `p1.html` is the page that the owner passed, `p1-hand-over.md` holds its scene tables and the numbers that must be true.

## 2. The style in numbers

Pixels at 1920x1080, text size 1. `d` is the signed distance to an outline, negative inside; `L` = the light, one, from the upper left, direction (-.5145, -.8575).

- **Sheet:** tone `#f9f7f1`; slips and what is written on `#fffdf8`; what is read `#f3f0e8`; the back of the sheet `#d3e8e5`; a tab at rest `#ebe6db`; the board below `#dfe7ee`. Tone times 1 plus the tooth: `.018` of two noises (cells 1.2 and 2.4 px), `.013` of cloud (cell 48 px), `.012` and `.008` of fibres stretched 20 to 1 along 15 and 60 degrees; the board has .35 of that. Cut edge over 1.4 px inside: lit +.05, shaded -.17. Cut lines are solid: `#556465` 1 px at .7 to .8 (Commit, dial: ink, 1.3 px).
- **Fold:** the line dashed 7/4, 1 px, `#556465` at .62. Its two sides: k (.055 to .075) times the cosine between the side and L, falling by `.45 exp(-s/2.6) + .55 exp(-s/reach)` with reach 24 to 90 px; a valley has a dark line of .55 px in it. Ridge and valley follow each other.
- **Shade** of what stands up by h: offset (.5, .85) h, softness .7 + 1.25 h, colour (.16, .15, .13) at .30 to .42, and a contact line of .3 of that within 1.9 px. Where a tongue hangs on a fold the height grows from 0 at the fold to h at its free edge. Heights: key 3, hover 5.5, slip 1.6, cap 1.5, band 3.2, steps and sheet 5, disc 5.5, menu 10, question 12, Commit 8.
- **Opening:** cut at 45 degrees: bevel 5 px in white core (1, .992, .972), its far side -.19, then the shade of the sheet on what lies below, 7 px deep, .30.
- **Wash:** colour laid into the paper: the paper thinned toward the ink by `min(D,1)` with .36 of true multiplying, so madder stays rose. D varies by .75 (cloud 71 px) and .35 (20 px); the dry edge +.80 within 1 px of the rim and +.30 falling over 5.5 px; grains .28 in the tooth; a pale bloom with a dark line where water ran back (strength .7, off in small ones). Edge wavers by 2.4 px on large, .5 on small ones. Strengths: value .46 to .74, Commit .98, chosen row .17, hint .13.
- **Inks.** ink `#121b1f`, dim `#504d47`, rule `#556465`, hair `#a9aca7`, faint `#cfd0c9`; hand madder `#77001a`; tone of what is not in hand `#2b4d6b`; home `#007a52`, preview `#8f4000`, error `#b04347`, warning `#7d6600`, history `#006dc0`, library `#983e78`, script `#714ca4`, look `#0f656f`. The colour of the thing in hand [C1.2] is madder on paper; in a kind's own part (a script, a filter) its wash is the kind's; without a thing it is the tone. Code: kw violet 600, type teal, num and str green, ref umber, comment dim. Ruled lines `#b9cbd6`, the double margin `#c98189`.
- **Type.** Sans for the program, serif for names, numbers that are read and what a person wrote; code face for code. Sizes 12, 13, 14.5, 18, 24, 40, and 66 for the figure of the dial; `title.size` and `number.size` reach 24 and 40. Large figures are 300 on the page and 400 here (only 400 and 600 have files).
- **Corners** are cut, not round: 5 px at the two free corners of a key, 9 at Commit, 3 at a cap, 0 at a sheet.
- **Curves.** `soft` = `x^3 (x (6x - 15) + 10)`; `fall` = `x^2`. No bounce, no fade: paper folds (width or height = cos of its angle, with the shade of the crease), slides, or is laid down; a wash runs in from the left.

## 3. To build

### PA1: sheet, fold, opening, and what is cut from them

- **PAPER.1** `styles/paper/style.json`: family `paper`, scheme `light`, `fallback` `plain`, inks, type, metrics, curves of section 2, `corner` cut, `lines` true. High contrast: sheet white, ink black, all cut lines 1.5 px ink, washes at least .6, tooth off. Colour distances as in `colour-meanings.md` (.09 and .045), words 4.5:1, marks 3:1, measured on the washed ground too.
- **PAPER.2** `styles/materials/paper.gdshader` with a `kind`: sheet, fold, shade, opening, each by section 2; the materials of the style file:
  - materials `paper.sheet`, `paper.fold`, `paper.shade`, `paper.opening`: the large sheet with its folds and openings is one picture for the window; slips, keys, menus are nine-slices for each height; the strip of the steps (354x385) and the time line (1788x150) have pictures of their own. Simple forms: one tone with a solid line; a dashed line; one dark line; a frame of two lines.
- **PAPER.3** `Ui/Style/Forms/paper/Sheets.cs`: what parts sit in.
  - `window`: the board, and on it one sheet from x 12 to 1852, y 44 to 1044, height 5, with folds where two parts meet (x 410 and 1453, y 366, 676, 892) and a punched hole r 5 where two folds cross. The parts are areas of this one sheet.
  - `window.over`: empty at rest; leaves that are folded over or carried across lie in it.
  - `el.mount`: an area between folds; its name in the serif 18, no box. Opening [`mount.open`]: the area unfolds along its fold, width = cos of the angle from 90 to 0 degrees, with the shade of the crease .30 to 0.
  - `el.line`: solid where it is cut, dashed where it is folded. `window.seam`: a fold; hover: the dashes are ink; dragged: both sides stand up by .02 more light and the line is solid.
  - `window.drawer`: a tab 28 wide stands out of the sheet with the part's sign and turned name; open, the leaf folds out along the edge [k2-picks, section 1: Paper folds along the edge]. `window.layout`: the landing place is drawn in pencil (`#5c6b78`, 1.2 px, dashes 2/3) with four corner crosses; what moved keeps the crosses 1 s.
- **PAPER.4** Controls in `style.json` under `forms` and the two rows of keys.
  - `el.button`: a tongue cut on three sides and folded at the top, back of the sheet, 28 high, height 3; hover 5.5; pressed 0 with a wash of tone at .12; words 13/500. Focus: a second outline 2 px ink, 3.5 px outside. Chosen: a line of wash 2.6 px under the word. Disabled: printed and not yet cut: dots 1.5/3, words `#6b6862`. Waiting: hourglass sign. Wrong: a red wash line and the octagon. Locked: the lock sign. Busy: the wash line runs along the foot, 900 ms a round.
  - `el.button.main`: the same with a wash of the hand under the whole tongue at .98 and words `#fffaf3`. `el.button.sign`: 24 square, sign 16. `el.chip`: a slip whose two ends go through slits (ink 1.1 px, a white line 1.2 px beside it), 26 high, an angle for a menu. `el.switch`: a slit 34 long with a round tab r 8 that slides; on: a wash behind it. `el.choice`: slips side by side in one pair of slits, the chosen one washed at .16 and 600.
  - `el.slider`: a printed scale with a slip 12x20 that slides over it, wash from the start to it. `el.scroll`: a slit 1 px with a tongue 6 wide. `el.progress`: a wash between two hair lines, 6 high, that runs from the left; unknown length: pencil strokes are laid one after the other, 120 ms each.
  - `el.field`, `bar.finder`, `el.number`, `el.text`: white paper with hair lines at three sides and a line to write on at the foot, 1.3 px rule; caret 1.2 px ink; focus: the foot line 2 px ink; wrong: red and octagon. `el.number`: two small tongues at its right. `el.empty`: a dotted outline, one sentence in the serif, one key.
  - `keys.key`: card 20 high, least 20 wide, height 1.5, two corners cut by 3. `tools`, `tools.key`: twelve tabs of the board's card at the right edge, 46x46, pitch 56, pushed under the sheet; on: 10 px further out, white, a wash 2.8 px at its outer edge in the colour of its kind, a dab of the same under its sign. Small window: one tab.
- **PAPER.5** The lines of the window.
  - `bar`: printed on the board. `bar.rooms`: trapezoid tabs that stand out of the sheet by 32, 9 px apart; the room in front is part of the sheet and has a wash line 3 px; changing: it goes down 36 px behind the edge and the next comes up. `bar.solve`: name 19 serif with an angle, a green dab and `saved`. `bar.clock`: 19 serif, `bar.changes`: figure and sign.
  - `keys`: caps and words 12.5 dim under the sheet. `band`: the sheet's upper edge folded down, back side out, 28 high, its ends slanted by 14; the state's word in a washed dashed box, the sentence, the ways out at the right. `timeline.past`: the same band in blue.
  - `el.notice`: a slanted slip (7 px) with sign, what, and why below. `el.tip`: a slip of height 7 with a line of 1.1 px to its thing. `window.mark`: a small tag glued over the mat's upper left corner, 20 high, slanted 7: preview umber dashed, practice copy teal with two lines, record red with a full dot, Jumble violet with a tongue.
- **PAPER.6** Lists and tables: on the sheet, rows 27 (compact 24), a faint line `#cfd0c9` between groups; hover: the row is a tongue, back side, height 2.5; chosen: wash at .17 with its outline in the hand, 1.3 px, words 600; focus: the 2 px outline.
  - `el.list`, `el.row`, `el.table`, `el.form`: as above, heads 12.5 dim over a rule, numbers right and tabular; a form is a printed form: label, then the line to write on.
  - `locks`: rows with the lock sign; partly = half the lock washed. `box`: a box of files: each kind a divider with its tab, an open file with a wash line, an unsaved one with a pencil dot. `console.line`, `finish.log`: a folded row with a sign at its right.
  - `shelf.files`, `settings`, `help`, `keymap`: a contents list at the left of a fold and its page at the right; `keymap`: the keyboard in caps, taken = back side and standing up, free = printed outline, in hand = washed.
- **PAPER.7** Leaves above (height 10 to 12, outline rule 1 px).
  - `el.sheet`: title 24 serif, a fold, content, tongues at the lower left, safe one first. `el.question`: a leaf with a tongue that points to its thing (14 wide, 24 long), question 20 serif, one sentence, two tongues, `Esc` at the right. `el.menu`: head 40 high, rows 30, a thread of ink on white to its thing, chosen = tick, off = the reason in dim words.
  - `el.finder`: a field and rows; found letters 600 with a wash below. `el.shortcuts`, `handover`, `day`, `settings.own`, `map.page`: leaves with lists and figures of 40 in the serif; `day` and `handover` are pages torn from a pad: a perforated upper edge (holes r 1.5 every 8 px).
  - `el.start`: a title page: name 40 serif, three strips to pull.
- **PAPER.8** What is read or written.
  - `source`: ruled paper, line 22, code 12.5; live line: a wash at .13 and a small triangle. `source.margin`: the double red line 32 px in; the number before it; run = tick in pencil, wrong = octagon.
  - `notebook`: a page of a printed book, title 24 serif, text 14.5 serif, cells on ruled paper; `notebook.result`, `notebook.canvas`: a picture with the mark of its plate (the paper pressed down by 1 px, 9 px round it); `notebook.tabs`: small trapezoids; `notebook.lookup`: a menu at the caret; `notebook.find`: a slip at the upper edge.
  - `console`: a strip folded row by row (rows 26, edges in and out by 3 px, folds .035), the newest lowest. `piece`: an index card: a hole at its top, name 24, its facts as rows; `piece.role`: a slip with the role's sign (target: blue square 1.6 px; buffer: teal bracket with its letter; wanted: full magenta dot).
- **PAPER.9** `styles/paper/icons.json` for S6: the notation of folding plans: solid = cut, dashed = folded, line 1.4 (1.35 under 20 px, dashes left out there), ink.
  - `icon.command`: 24 px with one dab of wash r .40 of the size in the colour of its kind, off centre by .04; 16 px without dab. `icon.sign`: octagon with cross, triangle, tick 1.9 px, ring with i, hourglass (waits), open ring (not checked), lock. `icon.lamp`: a dab r 4. `icon.glyph`: S6's geometry in ink.

### PA2: washes, orbits, views

- **PAPER.10** `styles/materials/paper.wash.gdshader`, `Ui/Style/Forms/paper/Wash.cs`:
  - materials `paper.wash`: drawn into a picture of its own when its amount changes, then kept; while it runs it is the one live thing. It is laid over the paper's own picture (the shader takes the paper's tone as an input), since the window's picture has no multiply over the core. Amount = where the dry edge stands. Simple form: a flat tint with a dark end line.
- **PAPER.11** The orbits: a painter's card.
  - `rail`: five in a row, gap 9, field 17 high, row 36; the wash runs from the left as far as the orbit is home; name below left 12/500, what is left at the right. In hand: madder at .74, outline ink 1.6 px. Shape `line`: 35 fields side by side, every fifth named; `block` 7x5.
  - `rail.cell`: whole: green at .46, a second line 3.5 px inside, `home`; locked: the lock sign on it. `rail.nu`: pencil ticks under the field. `map`: the card at full size, its fields 60 high with the wash of each piece class, `map.page` beside it.
- **PAPER.12** The views.
  - `global`, `local`, `further`, `view.corner`: an opening in the sheet with a printed border round it 14 px wide (third view: none, bevel 4): two lines, 36 fields of 10 degrees on each side, every sixth filled with tone, four corner squares. Nothing lies over the opening.
  - `window.ring`, `view.rings`: the border; `view.grips`: a diamond of 16 on each side stands at the angle of the plane that the side turns, with its name and degrees outside (12 dim); dragging along the side turns the view [Q12.2, H3.2]; at rest it stands in the middle without a number. `view.reset`: the sign `back` in the head; stored views are pencil ticks on the border with a letter.
  - `view.head`: name 18 serif, what it shows 12.5 dim, two signs at the right. `view.foot`, `view.legend`: signs with words 12.5, 20 apart. `view.marks`: the way is a dashed thread 1.7 px madder on 4 px of white, the piece a white dot r 4 with a madder ring, its goal a ring r 13.
  - `view.filter`: a sentence 16 serif whose words are slips; the count at the right. `view.depth`: eight slips like a stack of cards, shown = white, hidden = back side. `window.second`: a sheet of its own with one opening.

### PA3: strips

- **PAPER.13** `Ui/Style/Forms/paper/Strip.cs`: two forms that the rest uses. A *folded strip*: n leaves, edges in and out by 3 to 4 px, folds as ridge and valley in turn, shade 3 to 5. A *word strip*: a strip folded once for each turn of a macro: a third goes on at 120 degrees, a half at 90, to the side the turn goes; the piece before a fold is 1.35 + .55 x the cap's number long; with each fold the other side comes up (back washed in the ink, .62).
- **PAPER.14** The steps.
  - `steps`, `steps.target`, `steps.buffer`, `steps.setup`, `steps.preview`, `steps.check`: a folded strip of seven leaves, 40 high, 354 wide: sign, name 13.5 dim, value 20 serif at x + 124, note at the right. Setup and preview: the wash runs in the leaf; preview has a dashed umber box. Check: two pencil strokes make the tick.
  - `steps.bracket`: the mathematician's brace, 1.5 px ink, 14 px left of setup, macro, way back. `steps.facts`: words at the right under the views, 600, the orbit in madder. `steps.compare`: the strip cut lengthwise: two values in one leaf with a slit between.
  - `commit`: the strip's last leaf, 58 high, height 8, hinged at its fold; a madder wash runs in to the stop (3 of 5 = .6 of its width), words 21/600 white on the wash and ink beside it, its gain 13 and the cap `Enter` at the right. Cannot act: the leaf is printed only, no wash.
- **PAPER.15** The time line: a strip folded at every goal, 1,788x56, edges up and down by 6, the goal in work lies open over its right 44%.
  - `timeline`, `timeline.step`: a stroke for each step, height `28 sqrt(turns/56)`, old ones tone at .62 in columns of 2.2 px, the goal in work in ink; the next step stands as a dashed umber box. Now: a flag with the number. An undone step is a dotted stroke. `timeline.goal`: name over its leaf with a tick; the wash at its foot says how far it is home. `timeline.fork`: a strip glued behind, 15 px below, its end cut in a notch. `timeline.stretch`, `dial.stretch`: a leaf folded shut: its two folds lie 6 px apart; open they move apart.
- **PAPER.16** Macros.
  - `shelf`: rows by orbit, 27 high, the word strip 19x17 before its name. `shelf.tile`: the word strip; in hand: madder and a washed row. Large form 138x84. `shelf.sockets`: slips between slits. `shelf.cycles`: closed strips, one for each cycle, rolled to rings; length = its number of pieces.
  - `stencil`: the word strip cut out of tracing paper (white at .55) lies over Local; where it can lie it is laid down (height 0) and its folds are ink, else height 6 and dashed. `examples`: plates with a caption; `examples.chart`: washed columns with a dry edge; `examples.slot`: a dotted outline with four corner slits.
- **PAPER.17** Finished things.
  - `claim`: one ring of thirty caps as a folded strip among nineteen engraved rings (a cap's two free sides are its leaves), and the same strip cut open: sixty triangles, folds dashed, cut solid. `finish`: a plate R 372: each of the 600 caps one thin wash where it falls in the plane of the thirty-fold order, its colour by its distance from the middle; an opening r 142 with the view; the files as rows with a square whose corner is folded over when taken.

### PA4: the volvelle, Jumble, plays

- **PAPER.18** `Ui/Style/Forms/paper/Volvelle.cs`.
  - materials `volvelle`: the printed scale is baked, the disc is a second picture that turns. Simple form: a flat disc with a pointer.
  - `stops`: scale r 124 to 147 over 250 degrees, a stroke for each of the 62 turns (length 3 + 2.1 x its cap, in or out by its way), stops 1.4 px with figures 14 outside; the wash runs from the start to the tongue. Disc r 116, height 5.5, with the 600-cell's 120 corners and 720 edges engraved at .29, a tongue of 31 px with a madder line, two windows: the stop's figure 66 serif, and `39 of 62`; an eyelet r 8.5. Shape `slider`: the scale unrolled on the sheet with a runner that has the same windows.
  - `el.radial`: a small volvelle r 90: up to eight words round it, the tongue points to the one under the pointer.
- **PAPER.19** Jumble.
  - `dial`: an opening r 206 with Local in it and a round mat; round it sixty tongues in five seats; the chosen one is folded out (height 5, 14 px further). `dial.place`: a tongue with the small cut form of its kind (half: two-sided, third: triangle, fifth: pentagon, two fifths: star); would close = washed edge; closed = back side.
  - `gauges`: three printed scales; the wash is the value, a broken umber line the preview's place; neither end is called better. `gauges.heights`: a washed mountain line over the steps. `repairs`: rows 28 in the menu's order; `repairs.stage`: a strip of three leaves with Commit as its last. `capmap`: 600 small triangles in twenty rows, the named one madder, its 80 meeting caps washed at .3. `capmap.prompt`: a line to write on with `C` printed before it.
- **PAPER.20** Moves in `style.json`. Calm while solving, full in the showing scene or by the person's choice [Q15.4]; the press never waits; by keyboard a panel is there at once. Without a number here: `plain`'s time with `soft`.
  - moves `mount.open`, `part.grow`, `panel.open`, `panel.close`, `dock.open`, `tab.change`: folding, full 550 for a leaf, calm 140. `room.change`: the new leaves open under the closing ones, calm 180, full 1,300.
  - moves `control.hover`, `control.press`, `control.refuse`, `stencil.stop`, `timeline.scroll`, `marker.pending`, `slot.fill`, `solve.still`: the tongue rises or lies down; refused: half down, back, the octagon stamped. Pending: the dashed box walks 1 dash in 240 ms.
  - moves `twist.committed`, `twist.queued`, `twist.preview`, `view.transition`, `span.flash`, `slice.turn`, `jumble.sweep`, `jumble.half_turn`, `cursor.rollback`, `stop.turn`: `plain`'s times; the disc to a stop full 750 for the page's far turns, 220 for one stop; let go between two stops it falls into the nearer in 360, `fall`.
  - moves `shadow.show`, `shadow.keep`, `shadow.drop`, `layer.touch`, `cap.name`, `repair.step`, `goal.name`, `branch.open`, `branch.take`, `branch.drop`, `strip.change`, `next.activate`: washes run in from the left 300, pencil lines are drawn, a branch slides out from behind its strip, a goal folds its leaf.
  - moves `lock.set`, `lock.release`, `task.done`, `reward.mark`, `orbit.complete`, `light.pass`, `play.run`, `solve.light`, `jumble.enter`, `jumble.leave`: a lock is a second line drawn inside the edge in 320; `orbit.complete`: madder dries to green; with Jumble the sixty tongues are folded out from the sheet, 9 ms apart.
- **PAPER.21** `scenes/commit.json`, `back.json`, `refused.json`, ms after the event, full and in brackets calm.
  - `play.commit`; events `Committed`, `PiecePlaced`, `BlockJoined`: 0 `commit.in` the leaf lies down, 90 (60); 60 its wash runs to the end, 260 (120); 200 (80) at `timeline.now` the dashed box fills and becomes a stroke, 220 (140); 320 (120) at `rail.cell.n` the dry edge moves on by the pieces placed, 360 (160); 420 the figures turn over, 300 (160); 700 the leaf stands up again, blank, 200 (at 260). End 900 (420).
  - `play.back`; events `TurnedBack`, `Jumped`, `Redone`: the flag slides, 140; the stroke becomes dotted; the wash runs back 300; a jump of more than one step folds the strip at the cursor and opens it at the new place, 480.
  - `play.refused`; events `Refused`: the leaf half down and up, 160; the slip with octagon, what and why slides out from under the steps, 160. No red beyond the slip.
  - events `LockSet`, `LockReleased`, `StripChanged`, `NextActivated`, `RouteSwitched`, `PreviewShown`, `PreviewDropped`, `PreviewStale`, `JobDone`, `ShadowShown`, `ShadowKept`, `GoalNamed`, `BranchOpened`, `BranchTaken`, `BranchDropped`, `LayerTouched`, `press`, `rest`: the move of their name; `PreviewShown` runs the wash to its stop in 300; `PreviewDropped` runs it back; `PreviewStale` puts the hourglass on the leaf; `JobDone` ticks its row in two strokes.
- **PAPER.22** Rewards and the stage.
  - `reward.piece`: the first piece ever: a pencil ring is drawn round its place in the card and dries to green, 900. `reward.block`: the pieces of the layer grow out once in 150 and go back in 2,500 (the core's own growth, asked as data); a punched hole stays at that step of the strip; calm: the hole alone.
  - `reward.orbit`; events `OrbitFinished`: 3.4 s: red dries to green in the field (900), its leaf folds shut at the strip (550), the six colours of the puzzle run over the disc of the dial as washes, 120 apart; calm: the field alone, 320.
  - `reward.solve`; events `ColoursRestored`, `Solved`: after `solve.still` the sheet folds up along its folds from the right, 1,300, and the plate of `finish` lies there; its 600 washes dry from the middle outward in 2,400.
  - `stage`: the pair on a clean sheet without folds, the strip alone at its foot, everything else pushed under the edge.
- **PAPER.23** Other sizes and places.
  - small `paper.solve`: at 960x600 what gives way is folded away along its dashed line: script and console, the tools into one tab, the card into one line, the macros into the row of the orbit in hand, the sentence into its count, the dial into its rule. Text 1.5: notes at the right go first, strips grow in height, nothing is cut.
  - `practice`: a window of 1060x676 that unfolds over the resting solve (750, back 700), a teal tag on its edge; a panel that is not opened yet is a dotted frame with its level's number.

### The puzzle in this style

- **PAPER.24** The eight sticker colours `#9a2531 #a45513 #7d8d40 #1a7a68 #215380 #5381dc #7a4ea9 #be648f` on `#dfe7ee`, the darkest face keeps .86 of the light one, no sticker darker than lightness 38 (of 100). Left out by the filter: the white of the paper, in shade a blue-grey; outlined: a pencil line `#5c6b78`; or gone. They stand as a palette of this style's name in `data/design/palettes.json`; `style.json` holds only that name and how the filter leaves out (S5.15, since a style holds no colour of the puzzle [D01.49]); a palette that the person chose wins; nothing else of the style touches the puzzle's picture.
  - The core draws the light by JOINT-LOOK.1 to .13; this style gives it only its numbers. The changes of 25 December hold [light-and-colours]: dome, dark edge and the line round a cell only near; protection as a thicker edge, with a thin companion line where stickers are small; marks with a thin edge in the colour of the ground; early to late in blue-greys; rim light and fog as they were picked [L1 to L8].

## 4. Must never happen

- A wash that measures nothing, or a colour that says something its form does not say too (home = second line, in hand = thick outline, wrong = octagon).
- A solid line where nothing can be pressed or cut, a dashed one where nothing folds or waits.
- Paper over an opening of the core, or a wash that would have to multiply over the puzzle: the window can only blend there.
- A word, key, order of focus or press area that differs from `plain`; an area that moves with its tongue.
- A picture baked or a layout made while a move runs; a wash that is drawn anew when nothing changed.
- A play that holds back the next commit or still runs at 1.4 s (rewards apart).

## 5. Meets others

- Writes only `styles/paper/`, `styles/materials/paper*.gdshader`, `Ui/Style/Forms/paper/`, `tests/K2StylePA1Tests.cs` to `PA4Tests.cs`, its bench pages, and one line in the maker table of `StyleResolver.cs`. PAPER-EXPANDED and PAPER-BOLD share the family's inks and no file.
- S5 plans, S6 glyphs, S7 player, S9 marks (`capmap`, `timeline`), SOUND sounds. `reward.block` asks the core for its growth by the row that the showing scene has; without it, the hole alone.

## 6. Done when

1. Bench: every form in every state beside its simple form; `python tools/looklab/check.py` green; each test of section 4 seen red once.
2. Real window, switched to `paper` while a preview waits: the walk of GRAPHITE's section 6 point 2, and a filter changed by its sentence, a goal finished, a branch opened and taken.
3. Beside `p1.html` at 1920x1080: same part, same place, same state; tooth, folds and washes seen at 200%.
4. Cost over `plain` at rest at most 1.0 ms GPU and .5 ms CPU; the window at most 2 ms on the RTX 4070 laptop; a play at most 2.0 ms for 1.4 s; baked pictures at most 96 MB.
5. Smooth as the page: `play.commit`, `room.change`, the disc to the third stop, `reward.orbit`: longest and 99th-percentile frame time no worse than the page's, no frame over 33.3 ms.

## 7. Cut into pieces

- PA1a, file, shader, sheets: PAPER.1, PAPER.2, PAPER.3, PAPER.24
- PA1b, controls and lines: PAPER.4, PAPER.5
- PA1c, lists, leaves, pages, signs: PAPER.6, PAPER.7, PAPER.8, PAPER.9
- PA2a, washes and orbits: PAPER.10, PAPER.11
- PA2b, views: PAPER.12
- PA3a, strips, steps: PAPER.13, PAPER.14
- PA3b, time line, macros, plates: PAPER.15, PAPER.16, PAPER.17
- PA4a, volvelle: PAPER.18
- PA4b, Jumble: PAPER.19
- PA4c, moves, plays, rewards, sizes: PAPER.20, PAPER.21, PAPER.22, PAPER.23

PA1a first, then PA1b, PA1c, PA2a; PA3 and PA4a need PA2a; PA4c last.

## 8. Not here

- Plans, glyphs, player, marks: S5, S6, S7, S9. Sounds: SOUND. Words: P2 to P13. Stickers and puzzle themes: the core's tables.
- Contradictions: pictures and parts marked as open in the parts file: passed, and given a form here. Page times against the table of moves: full takes the page, calm the table [Q15.4]. The sound recipes of `p1-hand-over.md` are replaced by SOUND. The page's practice window is 1060x676, Graphite's 960x600: each style keeps its own, the panels have the same places in parts of a thousand.
