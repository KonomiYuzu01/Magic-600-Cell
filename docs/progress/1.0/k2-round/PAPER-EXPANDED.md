# PAPER-EXPANDED: the style `paper-expanded`, "One tape" (pieces PE1 to PE5)

A tape machine and the windows of a 256-colour desktop in one deck of brushed aluminium: one tape runs from the reel past every part and home along the bottom, and it is the time line; what is kept is brown, what is open is white, what is in hand is vermilion [Q17.1].

Needs: S1 to S9 | Before: JOINT-LOOK | Size: L | Pieces: 11

## 1. Stands already

- The reader, the baker (`Ui/Style/Materials/`: Look, Forms, Recipe, Baker, BakedBox, Pictures, Bill), the four shared materials, `styles/plain`, S4's controls, S5's plans with `paper-expanded.solve`, S6's signs, S7's player, S8's layers, S9's marks.
- `k2-style-parts.json` gives one line for each part. Where it has none yet, this file gives the form. Private: `pz1.html` is the page that the owner passed, `pz1-hand-over.md` its motions, colours and true numbers.

## 2. The style in numbers

Pixels at 1920x1080, text size 1.

- **Light:** one point (240, -380), 1,000 over the window; everything rises or sinks toward it: light edge above and left, dark edge below and right, shadow to the lower right. Edges of the old windows are four lines: two of light, two of shade.
- **Colours.** metal `#cbc8c0`, panel `#d6d3cb`, turned `#d2cfc7`, low metal `#a9a599`, edge `#8f8b80`; paper `#fbfaf5`, leader `#fdfcf8`, rule `#dcd8cd`; words `#1b1a18`, second `#403c36`, third `#5f5b52`, off `#6b675d`, on black `#ffffff` and `#d6d3ca`; black `#1b1a18` and `#2b2926`; vermilion `#d8390f` in hand, deep `#b52f0b`; tape `#4b2c1e` (in the window `#56331f`), its edge `#2a170f`. Ground of the views `#e7e4db`.
- **Colour means** four things: vermilion = in hand, not kept; brown = kept; black = what the machine says (chosen, refused, wrong); all else metal and paper.
- **Type.** What is cut into metal is engraved: single strokes with round ends, capitals 8.6 to 15 high (19 and 52 for a name and a number), cutter 1.2 to 1.5, a light lower lip. What changes or is read as a sentence is printed: IBM Plex Sans 12, 13, 14, heads 600; titles and prose of a page IBM Plex Serif 27 and 15; code Lilex 13.
- **Control states:** rest stands 3 high; hover 5 high, 1 px up, with a black edge 1 px; pressed and chosen sunk in a black bed 1 px wider, word 1 px down and right, chosen with a bar 2.5 under its word; focus a dotted frame 1.5 (1.5 on, 2 off) 3 px inside; disabled level with the metal, edge `#a19d91`, word cut only; waiting a striped leader end 7 px wide at the left; wrong a square with a cross and a torn line under the word; locked two jaws at the ends; busy blocks 6x3 that fill.
- **Tape** 36 wide (22 at 960x600), ticks every 16; a cut is at 45 degrees.
- **One curve:** `haul(p)`: constant pull over the share p at the start, even speed, the same as brake; no overshoot, no fade. As a Curve: (0,0), (p, p/(2(1-p))), (1-p, 1-p/(2(1-p))), (1,1), parabola at both ends. p .3, for heavy things .35 to .45.
- **Limits.** Baked pictures of a room at most 96 MB; at rest 1.0 ms GPU and .5 ms CPU over `plain`; a band of tape at most 500 points, rebuilt only while it moves.

## 3. To build

### PE1: deck and windows

- **PAPER-EXPANDED.1** `styles/paper-expanded/style.json`: family `paper`, scheme `light`, `fallback` `paper` then `plain`, section 2; corner 2.5 (windows 1.5); `engraved` is a role with letters as strokes (26 capitals, 26 small, ten numbers, signs), drawn once per word. High contrast: no grain, edges black 1 px, paper white. Vermilion keeps .09 from the chart's red `#b04347`; the chart's red is used in charts only.
- **PAPER-EXPANDED.2** `styles/materials/metal.gdshader` and materials `metal.deck`, `plastic`, `paper.print`, `glass.meter`, `dither`.
  - materials `metal.deck`: streaks along the long side from three noises (.014 by 1.9, .035 by .6, .08 by 3.6 a px), light strongest across them; lines finer than a pixel fade. `plastic`: a rounded box with a bevel, the bright window of a room in its upper left bevel, a slight orange peel .05. `paper.print`: fibres and tooth .3, darker by 1.3 px at its sunk edge. `glass.meter`: two slanted lights and a bright rim, laid over the print. `dither`: two tones through an ordered 8x8 pattern of dots of 2 px. Simple forms: one flat tone with a light and a dark edge; for glass none.
- **PAPER-EXPANDED.3** `Forms/paper-expanded/Windows.cs`.
  - `window`: three plates of metal with seams 4 px at x 448 and 1,440, a low plate from y 936 (time line) and one from 1,053 (keys), a black bridge (0, 0, 404, 284) joined to the bar; screws r 7 at the corners. `el.line`: two lines of light, two of shade. `window.second`: one plate, the black bar, one part, no tape.
  - `el.mount`: panel, title strip 25 high: the one in hand black between two dithered ends (at most 130 long), name engraved white in its middle; all others with the name cut into the metal at the left and a second fact 12 after it; two sign keys 24x18 at the right; its floor is paper sunk 1 px, 5 px margin. Opening: a strip comes out of the seam, then three leaves turn down about their upper edges.
  - `window.ring`: a dotted line 2 px that runs once round the window in hand, then stands. `window.mark`: engraved word in the black bar; a striped leader piece 26 px while a preview waits; practice: a dashed edge and the word `Practice`. `window.seam`: groove 4 px with three ridges; hover: a black line. `window.drawer`: a strip 28 wide with its name engraved upward. `window.layout`: the landing place as a dashed frame with a striped left end; what moved keeps a black edge 1 s.
  - `window.over`, `el.tip`, `el.menu`, `el.sheet`, `el.question`, `el.finder`: a paper card with a metal edge 1.6, black line 1 px round it, shadow 9 (tip 6) and a beak 12x7 at what it is about. Rows of a menu 28, under the hand black with white words; why it cannot be at the right, 12. The question has the black strip, since it is in hand; focus on the safe key.
- **PAPER-EXPANDED.4** The views: windows 488x476 at (452, 112) and (948, 112).
  - `global`, `local`: as `el.mount`; the picture's edge 1 px `#6f6b60`. `further`: the scope 282x246: the core's third view (wire of the 600-cell when nothing else is chosen) and six knurled wheels 48x16 named XY, YZ, ZX, XW, YW, ZW with degrees. `view.corner`: a window 300x372 with both, 196 and 150 high.
  - `view.head`: the strip itself. `view.foot`: two faders: groove 4, scale of ten, thumb 12x16 with a line, value 12 at its right. `view.rings`: the wheels at the scope and, under the hand, ticks on the window's inner edge every 10 degrees. `view.grips`: small metal tabs 18x10 with a knurl outside the picture's edge [Q12.2, H3.2]; held: black; cap locked: jaws. `view.reset`: a sign key at the strip's end; stored views are leader chips under the foot. `view.legend`: paper strip 24 high with one printed block for each sign.
  - `view.marks`: a ring 2.8 in vermilion on 5.5 of white, r 21 in Global, 25 in Local; the way 3 on 6.5 of white; target a black square ring, buffers their letter on leader.
  - `view.filter`: a sentence: `Show pieces of`, then leader chips 24 high with an angle, a key for one more, the count 13/600 at the right. `view.depth`: a fader with eight places.

### PE2: keys

- **PAPER-EXPANDED.5** `styles/materials/plastic.gdshader`, `Forms/paper-expanded/Keys.cs`, in S4's recipes; nine-slices for white, black, metal and red in the five heights.
  - `el.button`: white key 28 high, words 13. `el.button.main`: black with white words, one in a part, never beside Commit. `el.button.sign`: 24x18 to 28x28, sign 16. `el.chip`: a piece of leader 24 high with ends at 45 degrees. `el.switch`: slot 36x18, black when on with a line; lever 16x14; off a ring. `el.choice`: key 26 high, value and angle.
  - `el.slider`: fader. `el.scroll`: groove 12, metal thumb with three lines. `el.progress`: blocks 6x3 that fill one after another; stopped: the last one torn. `el.field`, `el.number`, `el.text`: sunk paper, hover white with a black edge, in hand a black frame 2 px and a caret 1.5 in vermilion, a number at the right end.
  - `el.empty`: an empty core with the word of what belongs there, and one key. `el.radial`: eight white keys round an open hub r 26, the one under the hand down. `keys.key`: a thin frame 17 high, least 18 wide, words 12.
  - `tools`, `tools.key`: twelve plates 88x31 in two inks (white, black and metal by group), sign at the left on one grid, word beside it; open = down; hover stands out.
- **PAPER-EXPANDED.6** The bar and its lines.
  - `bar`: black enamel 44 high (the bridge below it at the left). `bar.solve`: name engraved white, angle; while it saves one vermilion block. `bar.rooms`: engraved words 18 wider than their letters, the chosen one a white key that is down. `bar.finder`: cream well 320 wide. `bar.clock`: six counter wheels 16x25, ten numbers on a cylinder, the last one rolls. `bar.changes`: sign and number.
  - `band`: a piece of leader 22 high in the groove of the tape at y 45: its head says the state in white on deep vermilion, 45-degree ends, striped; then one sentence 13 and the keys with their words.
  - `keys`: line y 1,053 to 1,080: frames and words 12, the part's name at the right. `timeline.past`: the band with a black head and the word of the past step; the tape right of the head is pale until the person comes back.
- **PAPER-EXPANDED.7** Lists, sheets and pages, all print on paper.
  - `el.list`, `el.row`, `el.table`, `el.form`: rows 28 (22 in logs) with a rule `#dcd8cd`; hover white with a black frame; chosen a black slab with white words; pressed a dark edge above and left. Heads 12, second ink. `locks`: rows with jaws at both ends. `box`: kinds as heads engraved on metal strips, files with a small cassette or sheet sign, the open one black. `finish.log`, `console.line`: number, words, turns in three columns of code 13.
  - `el.notice`: a black slab with its sign, 13/600 and 13 white; the only black card, so it needs no colour; for a reward a white one whose frame runs round first. `el.shortcuts`: a card over the window, three columns of frames and words. `keymap`, `help`, `settings`, `settings.own`, `shelf.files`, `handover`, `day`: a page window with the black strip and paper floor; groups under an engraved head with a double line; each setting a row with its control at the right; one's own ones with a leader piece at their left; `day`, `handover`: one counter of large wheels (cap 34), then the lines. `el.start`: the same with a reel for each stored solve, its brown as thick as its steps.
  - `practice`: a window 1,120x664 at (400, 170); bays with a dashed edge name the level that fills them; help has three steps on one key.
- **PAPER-EXPANDED.8** `icons.json` for S6: a field of 24 with an edge of 2, solid forms with one pen of 1.9, two printing inks at most beside black (`#56331f`, `#d8390f`), as toolbars of the time had them but on the exact grid.
  - `icon.command`, `icon.sign`, `icon.lamp`, `icon.glyph`: wrong = square with cross, warn = triangle, done = tick, wait = striped end, locked = jaws; a lamp is a key that is down or a filled block 8x8; S6's glyphs with blocks for turns.

### PE3: wheels

- **PAPER-EXPANDED.9** `styles/materials/metal.turned.gdshader`, `Forms/paper-expanded/Wheels.cs`.
  - materials `metal.turned`, `metal.knurl`: turned: two fans of light that follow the arc, grooves 2.1, .7 and 5.3 a px; knurl: 150 teeth on the rim, drawn only while it turns; a wheel seen from its edge crowds its grooves toward both ends. Simple forms: a flat disc with two edges; short even lines.
  - `stops`: wheel r 190 at the lower right, black disc inside (.545 r), scale over 240 degrees, engraved numbers 12, an arc in vermilion to the stop, figure 74 in the middle, a finger dish with a black point; the tape runs round it (r + 18). Keys turn it by 54 degrees a stop, half steps allowed while it is held, let go it runs to the nearer one. `steps.compare`: the small wheel r 95 with two figures and both words below it.
- **PAPER-EXPANDED.10** Jumble on the wheel.
  - `dial`, `dial.place`, `dial.stretch`: ring r 238 to 300 round Local (view r 228) in a black rim; 60 keys cut from the ring in five groups of twelve, 5.6 degrees each, groups 5 degrees apart with their number on the black; the first twelve (which keep the lattice) metal, the rest white; on each its kind as a mark with as many corners as it takes turns to come back, and its name along the radius; in hand vermilion and raised, chosen for compare a vermilion outer edge 5 px; blocked level with the black. The tape runs round the ring as round a drum; a stretch is the tape between two clips.
  - `capmap`, `capmap.prompt`: 20 rings of 30 triangular cells that touch by their faces: can turn white with N, blocked metal, named vermilion, under the hand a black frame; the prompt is the band's sentence with one frame for the key.

### PE4: tape, time line, steps

- **PAPER-EXPANDED.11** `styles/materials/tape.gdshader`, `Ui/Style/Layers/Tape.cs` (S8, below and above): one way: up from the reel, over a roller (r 22 at y 128), along the groove y 88, in the air through both views, back into the groove, down x 1,886 past the steps and the head, round the wheel, home along y 1,000.
  - materials `tape`: dull, slit marks along it, 16 % darker at the edges, soft shadow; face white, back vermilion `#d8431b` in the air. The band is a mesh of at most 500 points with a turn and a nearness at each; in the air it follows the way of the piece in both views and never covers the ringed piece (clear r 24 and 28) or 170 px round the middle of a view. Simple form: a flat band of two colours.
  - `stencil`: when a macro is held over Local, a loose piece of tape 88 long with its word lies over the cap, its ends black where it may be cut in, striped where not.
- **PAPER-EXPANDED.12** `Forms/paper-expanded/TimeLine.cs`, time line y 936 to 1,052, the head a vermilion line 3 px with a wedge.
  - `timeline`, `timeline.step`, `timeline.goal`: left, the whole solve: each finished goal a piece of leader 46 wide with its name, the brown between as long as the root of its steps, step number below at 12; a cut at 45 degrees; right, each step a block as high as its turns, 12 px a step, a small cut for each commit.
  - `timeline.fork`: a narrow tape (20) that leaves the solve below its edge in a curve r 14, with name and steps, and ends in a 45-degree cut. `timeline.stretch`: two clips 6 px wide with handles; what lies between is lifted 3 px.
- **PAPER-EXPANDED.13** The steps and Commit at x 1,476, 376 wide.
  - `steps`, `steps.target`, `steps.buffer`, `steps.setup`, `steps.preview`, `steps.check`: seven white keys 34 high, 40 apart, in one black bed, their right ends as fingers on the tape: name engraved, value 13/600, note 12; done = stays down, in work = window in vermilion, filled block by block. Three engraved tabs over them (Steps, Piece, Locks with number). `steps.facts`: three lines engraved between the views.
  - `steps.bracket`: a black bracket 3 px with an arrow at its left over setup, macro and way back, the sum turned upward beside it. `commit`: vermilion 376x46, 6 px over its dark bed, white words 600, beside a tape head 54x50; cannot act: `#a8472d` and level.
  - `piece`, `piece.role`: a label printed for the cassette: name, place, home, turn, sticker blocks in their colours, the steps that moved it; roles with their sign (target ring, buffer letter, wanted wedge).

### PE5: reels, meters, rooms

- **PAPER-EXPANDED.14** `styles/materials/tape.pack.gdshader`, `Forms/paper-expanded/Reels.cs`.
  - materials `tape.pack`: true concentric turns, each a little prouder or lower, light in two fans. Simple form: rings in one tone.
  - `shelf`, `shelf.tile`: the macro in hand as a reel (flange r 102, three windows at 120 degrees with fillets 4, pack brown outside and white inside, label with the word as a ring on four tracks); beside it name 19 and four facts; below on paper all others by orbit in rows of 28: small reel r 5.4 + .48 root(turns), name 13. From 44 px a reel shows its word. `shelf.sockets`: open cores on a strip. `shelf.cycles`: three labels in a row, before, turn, after.
- **PAPER-EXPANDED.15** `Forms/paper-expanded/Meters.cs`.
  - `rail`, `rail.cell`, `rail.nu`: on the black bridge: orbit in hand engraved 52 high, a needle meter 124x76, counter `pieces left`; below 35 cells 39x33, tens as rows, units as columns: number 12/600, fill from below as far as home, locked with jaws and the word `home`, in hand deep vermilion with a white frame; nu a white line across the cell. Shapes: `line` one row of 35 columns; `ring.quiet` the same cells round the views' windows.
  - `gauges`, `gauges.heights`: three needle meters 106x68 with the ends of the scale written, a second dashed needle for the preview, figure 13.5 engraved; the heights as a pen line on a paper strip above the tape over all turns. `repairs`, `repairs.stage`: rows in the menu's order, none marked as better, the reel of three pieces to be taken whole.
- **PAPER-EXPANDED.16** Write, Research, Review.
  - `source`, `source.margin`: listing paper: a feed hole for each line, a filled one is a stop, a black one is where it runs; words by weight and tone with brown and one vermilion. `notebook`, `notebook.result`, `notebook.canvas`, `notebook.tabs`, `notebook.lookup`, `notebook.find`: one sheet of paper with the tape down its left edge: what has run brown, prose white, what changed since vermilion, what cannot run torn; code in a field with a bar 4 px; tabs as engraved keys; the find line at the top, hits with a brown underline.
  - `console`: a window `solve.log` with its three keys (back, again, mix). `claim`, `examples`, `examples.chart`, `examples.slot`: one sheet per claim: sentence 27, verdict as a black, brown or open stamp 120x34 turned by 0 degrees, charts with brown for what counts under one bracket; an empty place has a dashed edge and the key that fills it.
  - `map`, `map.page`, `finish`: orbits as 35 strips of film with cells; finish: a film of the 35 cells at 139 wide, the long tape below, one large counter, the whole reel brown.

### Moves, plays, sizes

- **PAPER-EXPANDED.17** Moves on `haul`. Calm while solving, full in the showing scene or by choice [Q15.4]; a new press ends one; by keyboard panels are there at once.
  - moves `mount.open`, `part.grow`, `panel.open`, `panel.close`, `dock.open`, `tab.change`, `room.change`: calm the table of `plain`; full: leaves 900, room 1,900 (left column 0 to .72 of it, middle .12 to .88, right .2 to 1, the two views travel .1 to .86).
  - moves `control.hover`, `control.press`, `control.refuse`, `stop.turn`, `stencil.stop`, `timeline.scroll`, `marker.pending`, `slot.fill`, `solve.still`: key down 80, up 120; a stop of the wheel 460 full, 110 calm; refused: the key stays level and the torn line comes, 120; pending: stripes stand still.
  - moves `twist.committed`, `twist.queued`, `twist.preview`, `view.transition`, `span.flash`, `slice.turn`, `jumble.sweep`, `jumble.half_turn`, `cursor.rollback`: `plain`'s times; the tape runs 12 px a step in the same time.
  - moves `shadow.show`, `shadow.keep`, `shadow.drop`, `layer.touch`, `cap.name`, `repair.step`, `goal.name`, `branch.open`, `branch.take`, `branch.drop`, `strip.change`, `next.activate`: preview: the white tape lifts out of its groove and lies along the way (full 1,700, away 1,000; calm 140 and 80); a branch is cut, peels off and ends (full 1,100).
  - moves `lock.set`, `lock.release`, `task.done`, `reward.mark`, `orbit.complete`, `light.pass`, `play.run`, `solve.light`, `jumble.enter`, `jumble.leave`: jaws close from 34 to 15 px in 180, open in 300; `light.pass`: a lamp runs from the upper left to the lower right over every edge, 900, once.
- **PAPER-EXPANDED.18** `scenes/commit.json`, `back.json`, `refused.json`; ms after the event, in brackets calm.
  - `play.commit`; events `Committed`, `PiecePlaced`, `BlockJoined`: 0 key and head down 6 px, 80; 80 the tape between head and wheel turns from white to brown along its way and runs on by one step for each turn kept, 480 (160); 400 (120) the counter of pieces left rolls, the cell of the orbit rises; 400 a leader piece with the macro's name is cut in, 180; 500 to 1,400 `light.pass` (calm: none); 560 key and head up, 120. Ends by 1,400 (300).
  - `play.back`; events `TurnedBack`, `Jumped`, `Redone`: the tape is pulled back by the steps, brown turns white past the head, 380 (160), with a catch of 2 px at the end; a jump runs 500 whatever its length. `play.refused`; events `Refused`: key does not go down, black slab at its thing in 120, in practice the ring gives 13 degrees in 370 and two black plates meet.
  - events `LockSet`, `LockReleased`, `StripChanged`, `NextActivated`, `RouteSwitched`, `PreviewShown`, `PreviewDropped`, `PreviewStale`, `JobDone`, `ShadowShown`, `ShadowKept`, `GoalNamed`, `BranchOpened`, `BranchTaken`, `BranchDropped`, `LayerTouched`, `press`, `rest`: the move of their name; `NextActivated` swaps the reel; `PreviewStale` stripes the tape in the air; `LockSet` also shuts two black plates over Commit when nothing may move.
- **PAPER-EXPANDED.19** Rewards.
  - `reward.piece`: its blocks on the label fill, one frame runs round the notice, 600. `reward.block`: a brown ring is drawn round both views (600), the kept pieces grow to 2.6 and back (600), a white flag is stuck on the tape, ring back (500); calm: the flag alone, 200. `reward.orbit`; events `OrbitFinished`: the tape makes a loop round each view with `O33 is home` on it, 1,300, its jaws close, a leader piece with the name lies in the tape.
  - `reward.solve`; events `ColoursRestored`, `Solved`: after `solve.still` the last white turns brown and the whole tape runs onto one full reel, 2,400, counters come to rest, then `finish`. `stage`: deck and bar away, the tape alone runs round the picture, commands as four engraved words below.
- **PAPER-EXPANDED.20** Sizes: small `paper-expanded.solve`: 960x600: script, tools and macros go to drawers, views 312x322 at (36, 140) and (352, 140), steps 218 wide, dial as a wheel seen from its edge with `3 / 5`, tape 22 wide round the same way, band and key line stay. Text 1.5: engraved capitals grow by 1.25, prints by 1.5, a tool plate loses its word before its sign.

### The puzzle in this style

- **PAPER-EXPANDED.21** The eight sticker colours `#efa869 #cdb04a #95cf92 #58a9a0 #7cc3e8 #938fd6 #e2a4d2 #d97a74` on `#e7e4db`, the darkest face keeps .8 of the light one, edge the sticker's own colour darkened, .6 px at .8. Left out by the filter: .94 to grey and .45 to the ground with wider gaps; or the cells alone as lines `#a5a195` .9 px, near ones `#6f6b60` 1.1, the cell in hand `#1b1a18` 1.9; or gone; kept pieces stand 3.3 times as large while the filter's words are in hand. They stand as a palette of this style's name in `data/design/palettes.json`; `style.json` holds only that name and how the filter leaves out (S5.15, since a style holds no colour of the puzzle [D01.49]); a palette that the person chose wins; nothing else of the style touches the puzzle's picture.

## 4. Must never happen

- The tape over a control, over the ringed piece or over what the hand points at in a view; the band rebuilt at rest.
- A window in hand that only its dither tells: its strip is black, all others are metal.
- Vermilion on something kept; brown on something open; two windows with the black strip.
- Letters on a grain that lowers them below 4.5 to 1; dots of the dither behind words.
- A number on a counter that stands between two figures at rest; a play that the next press has to wait for.

## 5. Meets others

- Own files as named, `tests/K2StylePE1Tests.cs` to `PE5Tests.cs`, bench pages, one line in the maker table. `metal.gdshader`, `plastic.gdshader` belong to this style; PAPER-BOLD does not use them. The `engraved` role goes through `ChromeFonts.Face` as a drawer of strokes; other styles get no change.

## 6. Done when

1. Tests: each part has a form, every control its ten states with five told apart in grey, the tape's way meets no control's place in all plans and five cases, `haul` at ten points, the last frame of each play equals the picture of rest.
2. Real window: the walk of GRAPHITE's section 6 point 2; two macros changed on the reel; a try opened and dropped; 62 turns played.
3. Beside `pz1.html`: deck and windows, reel, tape in the air, steps and Commit, wheel, time line at 1920x1080 and 960x600.
4. Cost over `plain` at rest at most 1.0 ms GPU and .5 ms CPU, a play at most 2.0 ms, pictures of a room at most 96 MB.
5. Smooth as the page: `play.commit`, `room.change`, wheel over five stops, preview opening, `reward.orbit`: longest and 99th-percentile frame time no worse than the page's, none over 33.3 ms.

## 7. Cut into pieces

- PE1a, file and metal: PAPER-EXPANDED.1, PAPER-EXPANDED.2
- PE1b, windows: PAPER-EXPANDED.3
- PE1c, views: PAPER-EXPANDED.4, PAPER-EXPANDED.21
- PE2a, keys and signs: PAPER-EXPANDED.5, PAPER-EXPANDED.8
- PE2b, bar, lists, pages: PAPER-EXPANDED.6, PAPER-EXPANDED.7
- PE3, wheels: PAPER-EXPANDED.9, PAPER-EXPANDED.10
- PE4a, the tape: PAPER-EXPANDED.11
- PE4b, time line and steps: PAPER-EXPANDED.12, PAPER-EXPANDED.13
- PE5a, reels and meters: PAPER-EXPANDED.14, PAPER-EXPANDED.15
- PE5b, rooms: PAPER-EXPANDED.16
- PE5c, moves, plays, rewards, sizes: PAPER-EXPANDED.17, PAPER-EXPANDED.18, PAPER-EXPANDED.19, PAPER-EXPANDED.20

## 8. Not here

- The ladder of the lessons: JOINT-LOOK. What the lessons say and check: W9. Here only the practice window gets its look.
- Plans, signs, player, layers, marks: S5 to S9. Sounds: SOUND.
- Contradictions: the parts file calls the tools eleven, the program has twelve with Jumble: twelve plates. Its orbits are columns, the passed page has cells in four rows; the page is newer. The page's hand-over counts seven steps, the parts file five: setup, macro and way back share the third.
