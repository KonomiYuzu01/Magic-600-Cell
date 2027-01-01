# GRAPHITE: the style `graphite`, reserved (pieces G1 to G4)

One block of graphite: what is open is a hole, what is done is a pin set flush, and light comes only out of what is open, in the colour of the thing in hand. It is one of the two styles of a first start [Q15.6].

Needs: S5 S6 S7 S9, and S4 joined | Before: JOINT-LOOK | Size: L | Pieces: 10

## 1. Stands already

- The format and its reader (`Model/Style/StyleFile.cs`, `StyleResolver.cs`), `styles/plain/style.json` with every name a style may set, the baker (`Model/Style/BakeBook.cs`, `Ui/Style/Materials/Baker.cs`, `BakedOn.cs`), the shared shader text `styles/materials/common.gdshaderinc` (`bake_at`, `px`, `state()`, `to_light`, `to_ink`, `noise_*`, `outline_box`, `lit`, `shade_shift`, `soft_box`), `edge.gdshader`, `shade.gdshader`, the bench (`Ui/Style/Bench/`). Tests K2StyleS1Tests, K2StyleS2Tests, K2StyleS3Tests.
- S4 gives every `el.*` control as a nine-slice recipe in `style.json` (`room`, `shade`, `tone`, `words`, `mark`, `wide`, `high`, `fill`, `grip`, states); S5 gives the five plans and the small plan `graphite.solve`; S6 the signs; S7 the player of plays; S9 many marks in one draw.
- Nothing of this style is in the code. Private: `g1.html` is the page that the owner passed, `g1-hand-over.md` holds its scene tables. All that a builder needs is below; the page is for the look side by side at the end.

## 2. The style in numbers

Pixels at 1920x1080, text size 1, density default. `p` is a position in the window `W x H`; `d` a signed distance to an outline, negative inside; `mix`, `exp`, `smoothstep` as in a shader.

- **Light.** One, from the upper left, direction (-.571, -.821). Every thing is one distance function drawn in order; nothing throws light on something else, except the light out of a hole.
- **Block** (the ground): `#53565a` to `#3a3c3f` by `smoothstep(-.12, 1.4, .55 p.x/W + .9 p.y/H)`, grain +-.010 for each pixel and +-.005 of soft noise (cell 1.8 px). Simple form: flat `#46484b`.
- **Well** (what is read): ground `#060709`; corner 8 (views 10, small 9, fields 5); depth 7 (fields and clock 4, tabs 3, console 8, third view 9, page 11, views 12). Rim 1.25 px: lit side toward (.70, .71, .73) by .92, shaded side toward .05. Outside it 2.5 px of falling light, .07 on the lit and .20 on the dark side. Inside the far wall +.11, falling by `exp(2.4 d / depth)`. The well of tabs has the ground `#2c2e31`.
- **Key** (what is pressed): corner 5, height 2.4; face `#54575a`, pressed or chosen `#404347`, main key `#c6cace` with words `#101215`, tool on `#5c5f63`, tool off `#484b4f`. Shadow offset (.6, .85) x height, soft from -.6 to 2 heights, strength .55. Slot round it: 1.4 px dark (.045, .048, .052), then a light rim 2.4 px at .45. Face falls by .030 from top to bottom. Edge 1.15 px: lit .72 toward (.90, .91, .93), shaded .65 toward .09; pressed .10 and .20. Hover +.05. Pressed: face -.05, and -.10 at the lit edge over 3 px; the words sink .9 px.
- **Hole** (open): (.030, .032, .036), +.17 on the far wall, lip 1 px at .55. Lit: the ink, toward white by `.72 exp(-2.4 (q/R)^2)`, with a halo of radius 4.6 R, strength .34, `(1-q)^2.4`. **Pin** (done): metal `#b4b8bd`, face radius `R - max(.55, .14 R)`, broken edge from .66 to .80 R, tilt .07; a sunk pin is darker by .62; while it is being set it throws a shadow of height .6.
- **Light out of a gap:** `exp(-d/5)` at .95 in the hand's colour round Commit, `exp(-d/4)` at .85 round a main key that can act.
- **Turned plate:** height 7 to 9, slot 1.5, rim 2.6. Two fans of light that stand still while the plate turns: `.62 |l|^7 + .38 |l|^34` with l = cos of the angle to the light, and `.26 |c|^12` with c = cos of the angle to its normal; face = ink x (.78 + 1.05 f1 + f2), ring noise .034. Knurled rim .09 R wide, one tooth every 3.1 px, which turns with the plate; edges 2.2 px. **Dish** for the finger: `#55585c` x (.74 + .80 v s^2.5).
- **Sheet** (menus, questions, tips): `#34363a`, corner 6, edge 1.1 px, shadow offset (6, 9), soft 22, .62. A thread 1.3 px on 4 px of dark leads to the thing that it belongs to.
- **Engraved** letters on the block: a dark copy .9 px above, .55. **Cut line:** `#17181a` at .62 and white at .13 one pixel below.
- **Inks.** `ink.primary` `#f3f5f8`, `ink.secondary` `#ccd1d9`, soft `#a9afb7`, off `#c0c5cb`, `line.strong` `#727578`, grid `#2a2d31`, ground of a sign `#2b2e33`, steel `#b4b8bd`, bright `#c6cace`, dark `#101215`. Hues: blue `#59a0f5`, teal `#00bcc1`, amber `#c8942d`, green `#5aaf71`, magenta `#e78dc0`, violet `#b188dc`, red `#ec8073`, yellow `#ecd065`, budget `#d77e49`. The accent is the colour of the thing in hand [C1.2]: blue in Solve, Write and Learn, violet with Jumble, `#e6eaef` in Research and Review and with nothing in hand; words in the hand's colour are `#a6cbfb` and `#d9c4f0`. Code: kw violet, type teal, num and str green, ref `#8fbdf6`, prepares `#dcaa4a`, comment soft.
- **Type.** IBM Plex Sans; IBM Plex Serif for what a person wrote (names, notes); Lilex for code. Sizes of the page 12, 13, 14.5, 15.5, 20, 25, 32, 52, 84. `title.size` and `number.size` are factors that reach 25 and 52; spacing -.02 em from 32 up. The page sets large figures in weight 300; the program has font files for 400 and 600 only, so they stand in 400.
- **Curves.** `mass`: for x < .42 `2.636 x^2`, else `1 - .535 ((1-x)/.58)^2.4` (plates, caps, dial, panels). `soft`: `x^2 (3 - 2x)` (words that turn, small keys). `fall`: `x^2` (a pin that drops). `lin` (a check that runs, a line that is drawn). No bounce, no pulse, no fade in place of a movement: a word changes by a quarter turn about its middle line (.24 to .30 s, soft), a plate slides out from under its neighbour.

## 3. To build

### G1: block, wells, keys, sheets

- **GRAPHITE.1** `styles/graphite/style.json`: family `graphite`, scheme `dark`, `fallback` `plain`, the inks, type, metrics, curves and corners of section 2, `corner` round, `lines` true. Under high contrast: wells pure black, lines `#c0c5cb`, pins white, no halo. Each ink keeps the distances of `docs/architecture/1.0/design/colour-meanings.md` (.09, and .045 under each simulated blindness) and 4.5:1 for words, 3:1 for marks; where it does not, the value is moved in lightness and the move is noted in the file's `about`.
- **GRAPHITE.2** `styles/materials/graphite.gdshader` (one file, a `kind` number): block, well, key, sheet, seam, engraved line, each by the formulas of section 2, baked by S2's book; and the materials of the style file:
  - materials `block`, `well`, `key`: block baked for the window; wells of the plan baked into its picture, small ones as nine-slices; keys one nine-slice for each height and state. Simple forms: one flat tone; flat black with a dark upper and a light lower edge; a flat tone with one light and one dark edge that change places when pressed.
- **GRAPHITE.3** `Ui/Style/Forms/graphite/Mounts.cs`: what parts sit in.
  - `window`: the block in one piece under all parts; the parts are wells and keys in it, so there are no plates with gaps. Nothing of it moves at rest.
  - `window.over`: empty at rest; it carries threads, the plate that lies over all in a reward, and the falling pins of a play.
  - `el.mount`: a name engraved on the block (14.5/600, 21 px above the well), then the well. Opening [move `mount.open`]: the rim is drawn from the upper left corner both ways in the move's time, mass. A part that waits, is wrong or busy says it in its rim, as S4's states do.
  - `el.line`: the cut line. `window.seam`: the cut line with three pins r 1.5, 6 px apart, in its middle; hover: the pins stand up (bright); dragged: both edges lit, 1.2 px, in the hand's colour.
  - `window.drawer`: closed, 28 px of a key with the part's sign and its name turned by 90 degrees; open, the plate slides out from under its neighbour with a shadow of height 6 [k2-picks, section 1: panels slide into the gap].
  - `window.layout`: the landing place is an outline of pins r 1.5 every 12 px in the hand's colour; what moved keeps four corner pins for 1 s.
- **GRAPHITE.4** Controls in `style.json` under `forms` (S4's recipes) and the two rows of keys.
  - `el.button`: key 28 high (small 24), least 44x22, words 13. Focus ring 2 px, 4 px outside, hand's colour. Waiting: dashes 6/4, 1.6 px, 3 px outside, amber. Busy: three lamps r 2.2, 8 px apart, strengths 1, .45, .12. Disabled: no body, only the cut outline, words soft. Locked: the lock sign left of the words. Wrong: red line 2 px under the key and the octagon.
  - `el.button.main`: face `#c6cace`, dark words, light out of its gap while it can act. `el.button.sign`, `tools.key`: 24 and 38 square with a sign of 16 and 22; on: down, with a lamp r 2 at the upper right. `el.chip`: a key with an open angle at its right (34 px more).
  - `el.switch`: a well 34x18, corner 9, with a pin r 6.5 that travels 16 px (mass); on: the well's floor is lit. `el.choice`: one well, the chosen field is a key that stands out with a lamp r 2.6 at x + 12.
  - `el.slider`: a groove 3 px deep, 4 px wide, lit from its start to a pin r 6; stops are holes r 2. `el.scroll`: a groove 2 px `#1e2125` with a pin 4 px wide `#7b8087`, hover 6 px.
  - `el.field`, `bar.finder`, `el.number`, `el.text`: a well of depth 4, corner 5, caret 1.5 px in the hand's colour, hint soft; wrong: red line 2 px at its foot and the octagon; `el.number` has two keys 18 wide at its right. `bar.finder` ends with the caps `Ctrl` `K`.
  - `el.progress`: a groove of holes r 1.6, pitch 6, filled with pins from the left; unknown length: three lamps walk, 480 ms a round. `el.empty`: an empty frame of holes at the four corners, one line of words, one key.
  - `keys.key`: cap 18 high, height 1.3, face `#5c5f63`, least 20 wide, words 12. `tools`: a column of 38x38, pitch 41, at the right edge; a row of them in the small window lies in a menu.
- **GRAPHITE.5** The lines of the window.
  - `bar`: 44 high, engraved on the block. `bar.solve`: the name 15.5/600 in the serif, a green lamp and `Saved`. `bar.rooms`: a tab well, the room in front a key that stands out with its lamp. `bar.clock`: a well 88 wide, figures 15.5 tabular. `bar.changes`: a key 58 wide with the number.
  - `keys`: on the block under a cut line, caps then words 12 soft, drawers at its right end. `band`: a well 30 high, depth 4, with a pin of its state at the left (amber dashes while it waits), the sentence 13.5, the ways out as caps at its right; it opens from its upper edge (mass).
  - `el.notice`: a sheet 1 row high with the sign of its kind and one line; `el.tip`: a sheet with a thread to its thing, name 13/600 and one line 12. `timeline.past`: the band with the dashed sign `history` and a stretch of holes.
  - `window.mark`: on the rim of the view, upper left, a small key 20 high with word and sign: preview amber dashes, practice copy teal and two rings, record a red pin, Jumble violet and the sign of the 60 places.
- **GRAPHITE.6** Lists and tables: a well, rows 28 high (compact 24), hover `#17191d`, chosen `#1d2024` with a lamp r 2.6 at the left, focus a line of 1.8 px inside the row, a cut line of `#2a2d31` between groups. On a sheet hover is `#474a4f`, chosen `#4d5055`.
  - `el.list`, `el.row`, `el.table`, `el.form`: as above; table heads 12 soft on a cut line, numbers right and tabular; a form has its labels engraved in one column and its fields in the next, 12 px between.
  - `locks`: a list whose lamp is the lock sign, whole or half. `box`: groups by kind, each with its sign; an open file has a pin, an unsaved one an open hole. `console.line`, `finish.log`: a sign for each kind (asked: angle; answered: none; preview: dashed ring; done: tick; wrong: octagon), code face for what was typed.
  - `shelf.files`, `keymap`, `settings`, `help`: the same list beside a page well; `keymap` draws the keyboard from `keys.key` caps, a taken key is down with its lamp, a free one stands.
- **GRAPHITE.7** Sheets (layer above, shadow of height 6, they come down from 12 px above in the move `dock.open`, mass; by keyboard at once).
  - `el.sheet`: title 20 engraved, a cut line, content, keys at the lower right, the main key last. `el.question`: one sheet with the question 20 in the serif, one line, two keys; the safe one has the focus. `el.menu`: rows 28, sign, words, cap at the right, a thread to its thing.
  - `el.finder`: a field of depth 4 on top, rows below, the found letters in the hand's tint. `el.shortcuts`, `handover`, `day`, `settings.own`, `map.page`: sheets with lists of GRAPHITE.6 and figures of 25.
  - `el.start`: the sheet over an empty block: three main ways as keys 342x78, height 4.
- **GRAPHITE.8** What is read or written: wells with depth 8 to 11.
  - `source`: lines 21.5 high, code 12.5; the live row has a tint of the hand at .12 and a bar 2 px. `source.margin`: one hole r 2.4 for each line: run = pin, wrong = open and red octagon, live = lit. `el.text` takes the same well.
  - `notebook`: page well 1102x966, corner 10, depth 11, titles 25 in the serif; cells stand between cut lines, each with its key in the margin. `notebook.result`, `notebook.canvas`: a well in the well, depth 4. `notebook.tabs`: tabs as in `bar.rooms`, 22 high. `notebook.lookup`: a menu at the caret. `notebook.find`: a field with two keys and the count.
  - `console`: well 342 wide, depth 8, newest line lowest. `piece`: a page with name 25, its facts as `steps.facts`, its layers as rows; `piece.role`: a field whose sign is the role (target: blue frame 1.8 px; buffer: teal bracket with its letter; wanted: magenta dot).
- **GRAPHITE.9** `styles/graphite/icons.json` for S6: grid 24, line 1.5, round joins, one part of each sign in the colour of its kind (history blue, library magenta, script violet, filter, orbits and look teal, turn amber, lock green, Jumble violet; sound, layout, book, search, changes, night and day, full, close and plus without colour).
  - `icon.command`: 22 px on a ground `#2b2e33`, corner 5; 16 px without ground. `icon.sign`: octagon with cross red, triangle yellow, tick green, ring with i blue, broken square amber (waits), empty ring (not checked), bar (budget), lock green. `icon.lamp`: a hole r 2.6, lit or not. `icon.glyph`: geometry of S6, ink steel, turns in the hand's colour.

### G2: pins

- **GRAPHITE.10** `styles/materials/graphite.pin.gdshader` and `Ui/Style/Forms/graphite/PinBoard.cs`: a board is a list of marks (place, radius, state 0 open, 1 lit, 2 pin, height) drawn in one call with S9; changing one mark writes one instance.
  - materials `hole`, `pin`: one small picture for each radius, baked once. Simple forms: a dark dot `#0b0c0e`, a light dot `#b4b8bd`.
- **GRAPHITE.11** The orbits.
  - `rail`: five in a row, step 70.25x113.5 at 342 wide; over each its name 12/500 and what is left 12 (the hand's tint for the orbit in hand); below 6 holes wide, r 2.85, pitch 9.5, one hole for 120 pieces, at least one; filled from the lower left with pins. 1,471 holes in all. Shapes: `line` 35 single holes r 4; `block` 7x5 holes r 6; `grid` the full form.
  - `rail.cell`: whole = the lock sign beside the name when locked, all pins bright; in hand = open holes lit; hover = a cut outline; focus = the ring. `rail.nu`: a row of 8 holes r 1.8 under the name, as many pins as levels. `map`: the same boards at pitch 12 with the names of the pieces as rows, and `map.page`'s facts at its right.
- **GRAPHITE.12** The time line, 1,600 wide: one pin for each step in columns of 20, pitch 6, radius `6 (.17 + .29 sqrt(turns/56))`; the last 35 steps large at the right, 9x4, pitch 28.
  - `timeline`, `timeline.step`: a pin; now = a lit hole r 5 with its number in a small key; an undone step is an open hole. `timeline.goal`: the steps of a goal stand in a well of depth 3 (`#26282b`, the last `#1b1d20`), gap 10, name 12 over it. `timeline.fork`: a try is a row of open holes that leaves below its step by a cut line. `timeline.stretch`, `dial.stretch`: a stretch taken together is one slot as long as its holes with two pins at its ends; open, its holes stand.
- **GRAPHITE.13** Macros and what shows them.
  - `shelf`: nine rows by orbit, on a well, plates 24 high with the name 13. `shelf.tile`: a small plate with four lanes; pitch 4.4; forward = pin, back = hole, half turn = large (r 1.6 against 1.1); in hand = the plate stands out at height 3.5, face `#505357`, its holes lit, lane pitch 20 in the large form. `shelf.sockets`: wells 28x24 with the role's sign that fill with a pin when named. `shelf.cycles`: rings of holes, one for each cycle, radius by its length, three to a row.
  - `stencil`: the plate lies over Local as an outline of holes 1.4 px apart from the pieces, where it can lie they are lit, where not they are open and the octagon stands at the grip; r of a hole 3. `examples`: tiles 342x242, each a well with its chart; `examples.chart`: columns of holes r 1.6; `examples.slot`: a cut outline with four corner holes, and the key that fills it.
- **GRAPHITE.14** The boards of the finished things.
  - `claim`: page well; its medal is 20 rings of 30 pins r 2.9 round a middle of 84, the ring in hand lit r 3. `finish`: a turned plate R 372 with 12 rings of 1,471 pins from r 240 outward, one for 120 pieces, in the order in which they came home; an opening of 218, depth 14, with the view in it.

### G3: turned plates and the views

- **GRAPHITE.15** `styles/materials/graphite.turned.gdshader` and `Ui/Style/Forms/graphite/Plate.cs`: the face (with the fans) is baked once and never turns; the knurl, the marks and the dish are a second picture that turns. So a turn costs one transform.
  - materials `turned`, `dish`: baked at the plate's place (290, 732 with Jumble, 744 in Review). Simple forms: a flat disc with two edges; a ring.
- **GRAPHITE.16** What is turned by hand.
  - `stops`: plate R 123 over 250 degrees with 62 holes r 3 at R + 15 (a stop that the macro names x 1.45), numbers 18 px further out; holes up to the stop lit; dish r .15 R at .66 R; hub well .36 R, depth 9, the figure 52, `of 5` and `n of 62 turns` below. Shape `slider`: one groove with its holes and a dish r 9.
  - `dial`: plate R 366, height 9, opening r 214 with Local in it, in a well of 11 more, depth 14; 60 holes at r 247, names at r 264, 5.5 degrees a place and 6 degrees between the five groups of twelve; the chosen place turns to the front. `dial.place`: half turn 2 holes, third 3, fifth 5, two fifths 5 round a pin; would close = lit, closed = pin; hover = ring.
  - `el.radial`: a plate of r 90 on the sheet with up to eight key sectors, 3 px of slot between them, the word in the middle.
- **GRAPHITE.17** The views and what stands round them.
  - `global`, `local`, `further`, `view.corner`: round pictures 452 in a well of depth 12 (third view 9, corner 7); the picture is the core's and nothing lies over it. `window.ring`, `view.rings`: 72 points r 1.05 `#737981`, every sixth 1.7 `#b4bac2`, at r 233 (small 125). `view.grips`: steel pins r 6.5 at 0, 60, 180, 240 (Global) and 0, 120, 180, 300 degrees (Local) [Q12.2, H3.2]: hover height 2, held lit, the ring turns with them. `view.reset`: a small key at the ring's foot with the sign `back`; stored views are holes beside it, a kept one a pin.
  - `view.head`: name 15.5/600 engraved left, `C22 / 600` right 13. `view.foot`: one line 12 soft, centred. `view.legend`: small signs of GRAPHITE.9 with a word, 20 apart. `view.marks`: the target a frame 1.8 px, the way a thread 1.3 px in the hand's colour on 4 px of dark, its end a ring r 11.
  - `view.filter`: a sentence on the block whose words are keys with an angle; the count right. `view.depth`: eight holes r 5 in a groove, one for each layer, shown = lit, held = pin. `window.second`: one well with a name on a block of its own, no layer above.
- **GRAPHITE.18** Jumble.
  - `gauges`: three in the corners of the plate: name 14.5, figure 40 in weight 400, 24 holes in a row; the preview's place a lit hole. `gauges.heights`: a column for each step, a hole for 160 seams, pitch 6.3x5.06.
  - `repairs`: tabs 1, 2, 3 and a list with a cut line between pairs in the menu's order, no mark of better or worse. `repairs.stage`: three keys in one slot, done = down with its lamp, in hand = lit gap, next = flat. `capmap`: 600 holes in 20 columns of 30, r 2.6; named = lit, its 80 meeting caps pins. `capmap.prompt`: a field with the cap `C` before it.

### G4: light, steps, plays

- **GRAPHITE.19** `styles/materials/graphite.light.gdshader`:
  - materials `light.open`: one quad for each lit thing, by the falls of section 2, drawn only where something is in hand or waits, with a number `strength` that a move drives. Simple form: a line of 2 px in the same colour. It is the one live material of the style: at most 90 lit things, less than .2 ms.
- **GRAPHITE.20** `Ui/Style/Forms/graphite/Steps.cs`: seven rows of 56 at 342 wide.
  - `steps`, `steps.target`, `steps.buffer`, `steps.setup`, `steps.preview`, `steps.check`: name engraved 108 wide, value 25 in one well for all rows; at its left a pin r 4.2 when it is settled, a lit hole r 4.6 while it waits, an open one before. `steps.setup` and `steps.preview` have one hole for each turn or stop under the value. The check runs as a lamp along its row in the time it needs, then tick or octagon.
  - `steps.bracket`: a line 1.5 px round setup, macro and way back, drawn from the upper end (lin). `steps.facts`: figures 32 centred under the views, words 12 below. `steps.compare`: two rows of holes, one over the other, what differs lit.
  - `commit`: a key 342x78, corner 7, height 4, face `#c6cace`; 62 holes r up to 4, pitch up to 17, along its foot, those up to the stop lit; light out of its gap while Enter would commit; cannot act = flat, no light, the reason in the words that P2 gives. `repairs.stage`'s last key is the same form.
- **GRAPHITE.21** Moves in `style.json`: calm is used while solving, full in the showing scene and where the person chose it [Q15.4]. Times are those of `plain` where nothing stands here; the press never waits for one, and another press or key ends it.
  - moves `mount.open`, `part.grow`, `panel.open`, `panel.close`, `dock.open`, `room.change`: mass; room: the plates of the old room draw back under the block's edge, calm 180, full 950 (the page's time), the views jump and the ground closes over the change.
  - moves `tab.change`, `control.hover`, `control.press`, `control.refuse`, `stencil.stop`, `timeline.scroll`, `marker.pending`, `slot.fill`, `solve.still`: soft; a refused key goes down half, rests 60 ms on the octagon and comes up. Pending: the dashes stand still, their strength goes .6 to 1 in 240 ms each way.
  - moves `twist.committed`, `twist.queued`, `twist.preview`, `view.transition`, `span.flash`, `slice.turn`, `jumble.sweep`, `jumble.half_turn`, `cursor.rollback`, `stop.turn`: mass, `plain`'s times (half turns 250 by pick M1.1); the dial of `stop.turn` full 320 (the page's 1.60 s is five stops).
  - moves `shadow.show`, `shadow.keep`, `shadow.drop`, `layer.touch`, `cap.name`, `repair.step`, `goal.name`, `branch.open`, `branch.take`, `branch.drop`, `strip.change`, `next.activate`: marks light up (lin) or a pin falls (fall, 220 full); a branch is drawn hole by hole from its fork.
  - moves `lock.set`, `lock.release`: the lock sign turns a quarter, the orbit's pins go down .6 px together, 220 fall. `task.done`, `reward.mark`, `orbit.complete`, `light.pass`, `play.run`, `solve.light`, `jumble.enter`, `jumble.leave`: see GRAPHITE.22 and .23; with Jumble the plate rises out of the well in 180 calm, 1,100 full.
- **GRAPHITE.22** `styles/graphite/scenes/commit.json`, `back.json`, `refused.json` for S7. Times in ms after the event; full, and in brackets calm.
  - `play.commit`; events `Committed`, `PiecePlaced`, `BlockJoined`: 0 `commit.in` the key goes down 3.2 px, 90 (60); 0 its lit holes close from the left, 5 apart, done at 300 (60: at once); 120 a hole opens at `timeline.now`, 150; 200 (60) its pin falls, 220 (160); 300 (120) at `rail.cell.n` one pin for each piece placed, 160 apart, at most five, the rest together; 520 the counts turn a quarter, 260 (160); 700 the key comes up, empty, 200 (at 240). Light of the gap goes out with the press. End 900 (400).
  - `play.back`; events `TurnedBack`, `Jumped`, `Redone`: the pin at `timeline.now` rises and lies as an open hole, 220 (140); the cursor key slides, 140; the orbit's pins rise in the same order; a redo is the commit's middle part alone; a jump moves the cursor key along the cut line in 320 and changes all boards at its end at once.
  - `play.refused`; events `Refused`: 0 `control.refuse` on the key pressed, 120 the octagon in its row, 160; no light, no shake; end 300.
  - events `LockSet`, `LockReleased`, `StripChanged`, `NextActivated`, `RouteSwitched`, `PreviewShown`, `PreviewDropped`, `PreviewStale`, `JobDone`, `ShadowShown`, `ShadowKept`, `GoalNamed`, `BranchOpened`, `BranchTaken`, `BranchDropped`, `LayerTouched`, `press`, `rest`: the move of the same name and nothing else; `PreviewShown` lights Commit's holes from the left, 5 apart; `PreviewDropped` closes them from the right in 300; `PreviewStale` sets the amber dashes; `JobDone` drops one pin in the job's row.
- **GRAPHITE.23** The five rewards and the stage, each a file under `scenes/` that knows only the points it is given; the next act ends it, it takes no press.
  - `reward.piece`; event `OrbitFinished` is not it: first piece ever: its pin stands up 2 px, one glint runs over it, 680 lin, and it falls, 220.
  - `reward.block`: a small turned disc (r 46) rises beside the facts in 520 mass, three pins (one for each of the last pieces) fall 160 apart, one glint 680 lin, it sinks in 450. Length 2.2 s full, 320 calm.
  - `reward.orbit`; events `OrbitFinished`: the board of the orbit lifts out of the rail (height 9), travels to the middle of the ground in 1,150, turns a quarter in 900, a light runs over all its pins in 1,100, back in 1,150 and is locked by its sign; calm: a light over its pins in the rail, 320. Whether calm or full plays is the person's setting, full by default.
  - `reward.solve`; events `ColoursRestored`, `Solved`: all stands still for `solve.still`; then the plate of `finish` comes in from the right, 1,100; its pins lie in their rings; light from the middle outward 1,000; the figures of the record are engraved one after the other, 90 apart. The record opens after it.
  - `stage`: the showing scene: the block darker by .06, bars and lists drawn back under the edge, one well with the pair, the plate of what is shown, full times.
- **GRAPHITE.24** Other sizes and places.
  - small `graphite.solve`: at 960x600 the views well 536x268, rings r 125, grips 5, one hole for each orbit in keys of 28x24, history 34 pins a column; macros, script and third view in drawers. Text 1.5: names before numbers, no number of an orbit, rows 36 high, nothing cut.
  - `practice`: a window of 960x600 with `window.mark` in teal on its rim and a block darker by .04; a panel that its level has not opened yet is a cut frame with four corner holes and the number of the level. The second window and focus mode take the same forms with no layer above.

### The puzzle in this style

- **GRAPHITE.25** The eight sticker colours `#ffaf6a #979027 #84db98 #2d9e9e #70ceff #8480d6 #f3a5eb #ce6973` on `#050607`, the darkest face keeps .78 of the light one, edge in the colour's own darker tone. Left out by the filter: thin and faded, or outlined at .56, or gone; kept pieces stand enlarged while the words of the filter are in hand. They stand as a palette of this style's name in `data/design/palettes.json`; `style.json` holds only that name and how the filter leaves out (S5.15, since a style holds no colour of the puzzle [D01.49]); a palette that the person chose wins; nothing else of the style touches the puzzle's picture.
  - The core draws the light by JOINT-LOOK.1 to .13; this style gives it only its numbers. The changes of 25 December hold [light-and-colours]: dome, dark edge and the line round a cell only near; protection as a thicker edge, with a thin companion line where stickers are small; marks with a thin edge in the colour of the ground; early to late in blue-greys from weak to strong; second ink and menu ground as in section 2; rim light and fog as they were picked [L1 to L8].

## 4. Must never happen

- A lit thing that is neither in hand nor waiting; a pin for something that is not done; a difference that only colour tells (hole against pin is form).
- Anything of the style over an opening of the core, or a light that seems to bend or colour the puzzle: the window is transparent over the core's picture and can only blend.
- A word, a number, a key, an order of focus or a hit area that differs from `plain`; a pressed key whose press area moves.
- A picture baked, a file read or a layout made while a move runs; a move that follows the count of frames in place of the clock.
- A play that delays the next commit, or is still running at 1.4 s (rewards apart); a reward that hides a question or a refusal.
- A mark that is pulsing at rest: with nothing waiting the window draws no frame.

## 5. Meets others

- Writes only `styles/graphite/`, `styles/materials/graphite*.gdshader`, `Ui/Style/Forms/graphite/`, `tests/K2StyleG1Tests.cs` to `G4Tests.cs`, one bench page each, and one line in the maker table of `StyleResolver.cs` (every style piece adds one: join one after the other).
- S5 owns `plans.json`, S6 the geometry of the glyphs, S7 the player, SOUND which sound a cue sends. GRAPHITE-EXPANDED and GRAPHITE-BOLD share the family's inks but no file.
- Parts that other packages still build (P2 to P13) come with `plain`'s form; the form here is found by the part's id as soon as it exists.

## 6. Done when

1. Bench: every form in every state beside its simple form; `python tools/looklab/check.py` green; each test of section 4 seen red once.
2. Real window, style switched to `graphite` while a preview waits: target, buffer, setup, macro, dial to stop 3, Enter, one step back, a refused turn, a lock, Jumble on, one repair, all four rooms, 960x600, text 1.5, high contrast, reduced motion. Nothing of the solve, the focus or a field's text changes.
3. Beside the page `g1.html` at 1920x1080: the same part, same place, same state: no edge, light or size that differs at first sight; differences that stay are written down with the reason.
4. Cost over `plain` at 1920x1080 at rest: at most 1.0 ms GPU and .5 ms CPU; window round the puzzle at most 2 ms on the RTX 4070 laptop; a play at most 2.0 ms for 1.4 s; baked pictures at most 96 MB.
5. Smooth as the page: `play.commit`, `room.change`, the dial over five stops, `reward.orbit` recorded in both: longest and 99th-percentile frame time of the build no worse than the page's, and no frame over 33.3 ms.

## 7. Cut into pieces

- G1a, file and shader: GRAPHITE.1, GRAPHITE.2, GRAPHITE.3, GRAPHITE.25
- G1b, controls and lines: GRAPHITE.4, GRAPHITE.5
- G1c, lists, sheets, pages, signs: GRAPHITE.6, GRAPHITE.7, GRAPHITE.8, GRAPHITE.9
- G2a, pins, orbits, time line: GRAPHITE.10, GRAPHITE.11, GRAPHITE.12
- G2b, macros and boards: GRAPHITE.13, GRAPHITE.14
- G3a, plates and dials: GRAPHITE.15, GRAPHITE.16
- G3b, views: GRAPHITE.17
- G3c, Jumble: GRAPHITE.18
- G4a, light, steps, moves: GRAPHITE.19, GRAPHITE.20, GRAPHITE.21
- G4b, plays, rewards, sizes: GRAPHITE.22, GRAPHITE.23, GRAPHITE.24

G1a first; then G1b, G1c, G2a, G3a in parallel; G4 last.

## 8. Not here

- Plans, signs' geometry, the player, the marks: S5, S6, S7, S9. Sounds: SOUND. Words: the packages P2 to P13. The stickers' material and the themes of the puzzle: the core's tables, as they stand.
- Contradictions: the parts file calls the pictures not yet passed and counts 62 parts as open; the owner passed all six on 31 December 2026 and 1 January 2027, and every part has its form here. The page's scene times are longer than the table of moves: [Q15.4] makes solving quieter, so calm keeps the table and full takes the page. Sound recipes in `g1-hand-over.md` are replaced by the files of SOUND.
