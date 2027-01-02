# GRAPHITE-BOLD: the style `graphite-bold`, "The opening" (pieces GB2 to GB5; GB1 is joined)

A craft as complex as the making of a chip: graphite, polished steel and white ceramic lie layer on layer, 35 rings go down a pit to the opening of Global, what is done is etched and then polished, and one warm light goes down the layers at each commit. No machine is drawn [Q16.2 and the word on it].

Needs: GB1, S5 S6 S7 S9, and S4 joined | Before: JOINT-LOOK | Size: L | Pieces: 10

## 1. Stands already

- GB1, the light baker: `Model/Style/LightSet.cs` (`LitSet`, `LitPlate`, `LitOutline` with `Cut` and `Oct`, `LitPart`, `LitWay`, `LitLamps`, `LitStuff.Bold` with its 24 stuffs), `Ui/Style/Materials/LightBaker.cs` (`LitView.Show`, `State`, `Send`, `Pane`, `Open`, `Came`), `LightRoom.cs`, `styles/materials/bodies.gdshader` with `.inc` and `.set`, `tests/K2StyleGB1Tests.cs`, `app/Live/K2LightUi.cs`. It lights a set in 96 looks with soft shadows, spread over frames, in two layers of at most 40 parts.
- The reader, the baker of S2, `styles/plain`, S4's recipes, S5's plans with `graphite-bold.solve` and `graphite-bold.focus`.
- `k2-style-parts.json` has a full line for each of the 136 parts of this style; the numbers, states and motions that it leaves out stand below. Private: `gz3.html` is the page that the owner passed, `gz3-hand-over.md` its acts and true numbers.

## 2. The style in numbers

Pixels at 1920x1080, text size 1. z is depth in pixels, 0 the plate, above it toward the eye.

- **Light:** the one large lamp upper left and the sky as GB1 has them; of this window: pool (430, 205, 620, 400), lamp of the ruled lines (330, 40) above and (830, 620) below y 545; three thin lamps: along y 875 (.75), x 918 from 90 to 860 (.30), x 1542 from 500 to 860 (.22); guides at the steps' right ends (1480 to 1906, 122 to 505; 1900 to 2400) and at Local (1100, 470; 1300).
- **Stuffs** by the names of `LitStuff.Bold`: floor below all, `deck` plates, `dark`, `hollow` beds, `leaf` and `lift` lists and keys, `hov` lit, `row` chosen, `mid`, `graphite`, `steel`, `satin`, `ceramic` white, `stone` and `tile` frame, `tread` terraces, `blank` ring not worked, `fins` worked, `hot` in hand, `strata` and `tabA`, `tabB` layers, `red` refused, `page` under text.
- **A control is a small layer with cut corners** (45 degrees). It lies in a bed 2 px wider, 1 px deep. Heights over its ground: key 5, hover 5 and stuff `hov`, pressed 1, main key 9 and pressed 3, chip 2.6, row chosen 3, menu 24, sheet 26. Bevel 1.3 (ceramic 2.2, soft). Words sink with .12 of the height.
- **States, the same everywhere.** Hover: a cold line 2 px at the foot. Pressed: the line 4 px white. Chosen: ceramic with black words (a key) or one level higher with a ceramic slug 3.4 px at its left (a row). Focus: four angle marks 9 px long, 2 px white on 4 of black, 4 px outside. Disabled: never laid, outline 1 px `#4a5057`. Waiting: amber strokes at the foot, 3 px, one for 26 px. Wrong: a red strip 3 px at the left, words `#ff9a86`, crossed pad. Locked: a ceramic strap 4.5 px over the right end. Busy: a cold line 3 px that grows along the foot.
- **Pad:** a ring r 4.6 in a bed: open = off, ceramic = done, amber = waits (with a dark heart), red and crossed = wrong, steel with a strap = locked.
- **Inks.** words `#eef1f4`, second `#b9c0c7`, third `#969da5`, on ceramic `#101214`, white `#ffffff`; amber `#ffbb42` only for what is in hand or waits; cold `#e6ebff` for light; red `#ff9a86`, on ceramic `#8f1c0b`. Code: kw and num white 700, type and str `#c9d2dc`, comment second.
- **Type.** A narrow engineering letter, as GRAPHITE-EXPANDED: `system: Bahnschrift` before IBM Plex Sans; code Lilex. Sizes 12, 12.5, 13, 13.5, 14, 15, 17, 22, 33, 42, 56, 78, 104. Weight 400 and 600.
- **Curves.** `inOut` = `e < .5 ? 4e^3 : 1 - 4(1-e)^3`; `out` = `1 - (1-e)^3`; `lin` for a line of light and for shutters. Everything moves straight or at 45 degrees; no bounce.

## 3. To build

### GB2: what GB1's read found, then bodies, pit and frames

- **GRAPHITE-BOLD.1** First repair in `LightBaker.cs` and `Baker.cs`, each with a test that is red before: (a) a build that ends after a fault must end its job: after the count of waiting builds falls, if the room is gone, lay and tell, then return; today it wakes every frame for ever (LightBaker.cs:97 to 108); (b) after a fault the extra panes draw with freed pictures: redraw them before the return (:332); (c) a throw in the corner upload on its thread blocks all later light: catch it, stop through the late queue, and count the upload as waiting (:243); (d) closing waits for build and upload tasks that may still touch the device (:204); (e) the light's pictures get a cap of their own inside the style's 96 MB, and over it the oldest unseen one goes (:120); (f) `hold.Late` is told once for a box that comes late (Baker.cs:297).
- **GRAPHITE-BOLD.2** `Model/Style/Bodies.cs`, without Godot: from the laid-out plan to a set: which plates, rings, tabs, tracks and letters' plates lie where, with the numbers of this section; one function for each room; deterministic, so that the same places need no new light.
  - materials `set.still`, `set.moving`, `exposure.light`, `grating`: still: pit, frames, panels, time line; moving: at most four groups (corners of the view, steps, newest layer, menus); the warm light is one number for a picture that is lit already; ruled lines show colour only where eye, lamp and line agree, strength at most .35. Simple forms: the same outlines in the plain colour of their stuff, lowest first; amber in the outline; a lighter grey.
- **GRAPHITE-BOLD.3** `Ui/Style/Forms/graphite-bold/Frames.cs`.
  - `window`: floor at z -190, four large plates at -10 round the pit. `window.over`: menus, tips, sheets, all with a hard shadow. `el.mount`: `deck`, corner 9, bevel 1.8, z 5; the list in a `page` field let in by 1 px with a light lower edge .16; title 14/600 on the plate. Opening: the plate slides out from under its neighbour along 45 degrees.
  - `window.seam`: a groove 4 px; hover: its floor is a cold line; dragged: both edges too. `window.drawer`: 28 px stay with name and pad. `window.layout`: the landing place scribed, four angle marks; what moved keeps the marks 1 s. `window.ring`: four angle marks. `el.line`: space first; else 1 px white at .16.
  - `window.mark`: a word 13/600 inlaid in the frame's upper left tile; three amber strokes before it while a preview waits; practice: steel in place of ceramic and the word `Practice`; record: a closed octagon; Jumble: the five groups' sign. `window.second`: floor, bar plate, one part, its key line; no pit. `practice`: as its line in the parts file, panels not opened yet are scribed frames with their level.
- **GRAPHITE-BOLD.4** `Forms/graphite-bold/Pit.cs`: the orbits. Middle (462, 475), outer r 325, view r 168, seven terraces of 18 down, edges 3, the ring in hand 16 wide, the others share what is left; frame [12, 84, 912, 866] of `stone`, lip 7.
  - `rail`: 35 octagonal rings, O00 outermost; one cell for 10 pieces: done = `fins` 2.4 high with a gap of at most .8, not done = `blank`, whole = one polished ceramic ring; the ring in hand has every piece as its own cell, six in a column, done ones `hot`. From each ring a track goes up over the rim in a slot 104 wide and round the frame to its number, clockwise from the lower left, 28 px a row: name 13.5/600 and what is left in black on ceramic, in hand amber and white in a bed. Shapes `ring.quiet`: rings and every fifth number; `line`: 35 pads; `block` 7x5 pads with strips.
  - `rail.cell`: hover: the whole ring and its track as a cold line 1.8 px and a tip; chosen: amber; locked: the lock sign for its number. `rail.nu`: a second row .3 as wide inside the ring. `map`, `map.page`: a `page` field, each orbit's ring straightened to a strip of cells 12 high.
- **GRAPHITE-BOLD.5** The views.
  - `global`: the octagonal opening at the pit's floor; `local`: an octagon r 150 with a steel edge through seven layers; `further`: r 101 in a frame of its own (16 and 9 px), its step as its name 14/600; `view.corner`: two octagons in one ceramic frame with the stop between them. `view.head`: name and cell on the plate beside it. `view.foot`: a line on the frame, black on ceramic. `view.legend`: pads with words.
  - `view.rings`: the inner edge of the frame; under the hand a cold line with ticks every 10 degrees. `view.grips`: steel pads 22 px on the faces of the frame [Q12.2, H3.2]: hover cold edge, held ceramic, strap when the cap is locked. `view.reset`: a key with the sign `reset` on the frame; stored views are pads beside it. `view.marks`: an octagon with four short marks, white 2 px; the way bends at 45 degrees, 1.8 px; the goal a square.
  - `view.filter`: a line 32 high let in by 1 px, `dark`, with chips 24 high for what can be changed, count 13.5/600 at the end. `view.depth`: a slider of eight notches. The four corner tiles of the pit's frame say cell 42/600, orbit and place 13.5, caps, and what is home 78.

### GB3: the calm family

- **GRAPHITE-BOLD.6** `styles/graphite-bold/style.json`: family `graphite`, scheme `dark`, `fallback` `graphite` then `plain`, section 2; `corner` cut (keys 5, chips 4, panels 9, caps 3); high contrast: plates black, all outlines `#b9c0c7`, no grating. Words on ceramic at least 7:1. Amber keeps its distance from the colours of the eight classes in the charts (.09); where it does not, the chart's yellow goes to `#ecd065` and amber stays.
- **GRAPHITE-BOLD.7** `Forms/graphite-bold/Controls.cs` and S4's recipes: nine-slices of stuff `lift`, `hov`, `leaf`, `ceramic`, lit by GB1's lamp once for each height.
  - materials `layer`, `ceramic`: simple forms: a flat tone with cut corners; a flat white with one dark edge.
  - `el.button`: 28 high (small 24), words 13/600. `el.button.main`: ceramic, z 9; one in a part and never beside Commit. `el.button.sign`, `tools.key`: 28 square, sign 16, on = ceramic with a dark sign. `el.chip`: 24 high, z 2.6. `el.switch`: groove 38x18, slug 16x14: steel left = off, ceramic right with a bar 11x2 = on. `el.choice`: a key with value and angle.
  - `el.slider`: groove 8 high, ticks of ten, slug 10x20 ceramic, the way to it a cold line 2 px. `el.scroll`: groove 8, slug 5, hover 8. `el.progress`: the foot line; stopped: red and broken. `el.field`, `el.number`, `el.text`, `bar.finder`: `hollow` field, light lower edge .22, caret 1.5 px white, wrong = red strip and crossed ring; no grain under letters.
  - `el.empty`: scribed outline of what will stand there, one sentence, one key. `keys.key`: cap 18 high, least 20 wide, z 2.4. `el.radial`: twelve steel fins r 30 to 90 round the pointer, the one under the hand ceramic, its word in the middle.
- **GRAPHITE-BOLD.8** Lines and lists.
  - `bar`: one `deck` plate 44 high. `bar.solve`: name 17/600 and angle, amber strokes while it saves. `bar.rooms`: words 15, 26 apart, cold line 2 px under the chosen. `bar.clock` 17/600. `bar.changes`: sign and count. `tools`: twelve keys in three groups 20 px apart, in the bar.
  - `band`: a line 27 high let in under the bar: three amber squares 5.5 px, word 14/600 amber, sentence 14, caps and words at its right. `keys`: a line 28 high at the foot, the part's name first. `timeline.past`: the same with an open ring.
  - `el.list`, `el.row`, `el.table`, `el.form`: rows 28 (24), on a `page` field; heads 12.5 second over one line. `locks`: rows with a strap over the pad. `box`: a caption for each kind, the open file one level higher. `console`, `console.line`, `finish.log`: 13 px code, angle, tick or crossed ring at the left.
  - `el.notice`: `lift` at z 26 with a red or amber strip 4 px, reason 14/600, why 13, one or two ways out as words with a cold line. `el.tip`: the same without strip, 50 high.
- **GRAPHITE-BOLD.9** Sheets and pages.
  - `el.sheet`, `el.question`, `el.menu`, `el.finder`, `el.shortcuts`, `el.start`, `handover`, `day`, `settings`, `settings.own`, `help`, `keymap`, `shelf.files`: `lift` at z 24 to 26, corner 8, edge cold at .42, title white 17/600, at most one ceramic key, focus on the safe one; each filled as its line in the parts file says; figures 42 or 56 where a page has one; `el.start` is the pit alone with the ring of each stored solve.
  - `source`, `source.margin`: code 14 on `page`, the line at work lit over its full width, a track 1.6 px carries a value to the next cell, amber bar at the live line, red strip at a wrong one [Q18: only the margin has the style's form].
  - `notebook`, `notebook.result`, `notebook.canvas`, `notebook.tabs`, `notebook.lookup`, `notebook.find`: title 60 high, cells as plates z 3 on the page, results on the page itself; the chosen tab is the page.
  - `piece`, `piece.role`: the seven layers with place, home, turn and the steps that moved it, newest on top; the role's field with four words (target white square, buffer steel bracket with its letter, wanted amber pad).
- **GRAPHITE-BOLD.10** `icons.json` for S6: grid 16, one width 1.5, straight or at 45 degrees, square ends, one open end for the direction.
  - `icon.command`, `icon.sign`, `icon.lamp`, `icon.glyph`: on ceramic 1.7 in black; wrong = octagon with a cross, wait = three strokes, done = tick, tell = ring with a point; the lamp is the pad; glyphs of S6 with octagons for the kinds of piece.
- **GRAPHITE-BOLD.11** `Forms/graphite-bold/Tracks.cs`.
  - materials `track`: four sides of an octagon are the word's four caps (top, right, bottom, left); each turn lands on the side of its cap, forward on a bright pad, back in a dark one; legs bend at 45 degrees, 2.5 px wide at r 17.4, a half turn 4.2; a later leg lies .5 px higher. Simple form: the track as one line.
  - `shelf`: a `leaf` plate; the macros of the orbit in hand as chips r 21, 92 apart, with names 13; below on a field all others as words in rows of 27. `shelf.tile`: the octagonal chip: chosen = z 9, wires amber. `shelf.sockets`: open rings at its edge, filled when named. `shelf.cycles`: three chips, before, turn, after. `stencil`: the wires over Local 1.8 px with pads on the caps, amber while held, scribed where it cannot lie.

### GB4: the dial and Jumble

- **GRAPHITE-BOLD.12** `styles/materials/dial.gdshader`, `Forms/graphite-bold/Dial.cs`. r 104 at (1728, 672), f = r/68.
  - materials `dial.disc`: two ruled rings, 96 lines that stand and 90 that turn: six bright fields run round fifteen times as fast as the hand and stand still at each stop; vernier of ten on nine; grip of ceramic with one line, 2.2 px higher in the hand; drawn only while it turns. Simple form: a flat disc with a pointer.
  - `stops`: a well 30 f deep, scale of 51 strokes from 150 degrees over 240, numbers 14 f, the stop in amber, figure 56 f in the middle, four keys below (first, back, next, last). Shape `slider`: groove with 62 ticks. `steps.compare`: two sunk fields with a groove between.
  - `dial`, `dial.place`, `dial.stretch`: the floor of a pit round Local: 60 keys in five groups of twelve, behind each its fins as long as the turn is wide; the twelve that keep the lattice are ceramic, in hand amber and 4 px higher, blocked an outline; a stretch lies between two ceramic handles.
- **GRAPHITE-BOLD.13** Jumble's rest.
  - `gauges`, `gauges.heights`: three sunk lines: name, figure 25, ruled scale, ceramic needle, dashed amber one for the preview; treads for the heights over four written levels. `repairs`, `repairs.stage`: rows in the menu's order, none marked as better; three chips on one plate, taken only whole. `capmap`, `capmap.prompt`: 600 octagons on 16 rings by distance from the named cap: can turn = ceramic, blocked = dark and low, named = amber.

### GB5: steps, terraces, plays

- **GRAPHITE-BOLD.14** `Forms/graphite-bold/Steps.cs`.
  - `steps`, `steps.target`, `steps.buffer`, `steps.setup`, `steps.preview`, `steps.check`: seven tabs of Local's layers, 41 apart, 38.5 high, each 4 px lower, `tabA` and `tabB` in turn: name 14/600, value 22/600, note 13.5 right, pad at the end. `steps.bracket`: a ceramic clamp 3.4 px over three layers with the sum in a dark label 40x22. `steps.facts`: three lines on the ceramic.
  - `commit`: 338x66, ceramic, corner 13, z 32, bevel 6 soft, in a bed 5 px wider; words 33/600 black; four angle marks 38 px long, 8 px off while open. Cannot act: z 10, words second, marks scribed.
- **GRAPHITE-BOLD.15** `Forms/graphite-bold/Terraces.cs`.
  - `timeline`, `timeline.step`, `timeline.goal`, `timeline.fork`, `timeline.stretch`: each goal is a layer that begins at its first step and is as thick as it has steps, `fins` and `strata` in turn, the one in work `hot`; the last 35 steps as posts as high as their turns (macro steel, single narrow, setup white, waiting an amber outline); a goal's pin with name; a try is a short pile beside its post that never joins; a stretch has two ceramic handles.
  - `claim`, `examples`, `examples.chart`, `examples.slot`, `finish`: claim 52 px high and its check as a pile; posts on a sunk field with a cold line that can be dragged; the whole solve as 35 layers over the full width, one word 104 high.
- **GRAPHITE-BOLD.16** Moves. Calm while solving, full in the showing scene or by choice [Q15.4]; another press ends one; by keyboard panels are there at once.
  - moves `mount.open`, `part.grow`, `panel.open`, `panel.close`, `dock.open`, `tab.change`, `room.change`: along 45 degrees, `inOut`; room calm 180, full 1,050: a line of light crosses, shutters of the openings close and open on tracks.
  - moves `control.hover`, `control.press`, `control.refuse`, `stencil.stop`, `timeline.scroll`, `marker.pending`, `slot.fill`, `solve.still`: levels change; refused: 2 px down, back in 250; pending: the strokes stand still.
  - moves `twist.committed`, `twist.queued`, `twist.preview`, `view.transition`, `span.flash`, `slice.turn`, `jumble.sweep`, `jumble.half_turn`, `cursor.rollback`, `stop.turn`: `plain`'s times; a stop of the dial full 500, calm 110.
  - moves `shadow.show`, `shadow.keep`, `shadow.drop`, `layer.touch`, `cap.name`, `repair.step`, `goal.name`, `branch.open`, `branch.take`, `branch.drop`, `strip.change`, `next.activate`: a track lights from pad to pad, a layer is laid down from the left.
  - moves `lock.set`, `lock.release`, `task.done`, `reward.mark`, `orbit.complete`, `light.pass`, `play.run`, `solve.light`, `jumble.enter`, `jumble.leave`: the strap falls in 180; `orbit.complete`: a ring is ground from cells to one face.
- **GRAPHITE-BOLD.17** `scenes/commit.json`, `back.json`, `refused.json`; ms after the event, in brackets calm.
  - `play.commit`; events `Committed`, `PiecePlaced`, `BlockJoined`: 0 key down 5 px, 50; 0 marks close by 6.5 px, 60; 50 to 250 the warm light goes from the rim down to the ring in hand, lin (calm: none); 250, 310, 370 a cell is etched, each from white to amber in 50 (calm: 120 together); 300 words of the key change, the dashed post goes; 300 to 540 the new layer is laid down from the left (calm 140 to 260); 540 the key comes up to 1.6 px lower than before, 100; by 660 (300) every light is out.
  - `play.back`; events `TurnedBack`, `Jumped`, `Redone`: the same backward in 400 (200): the layer lifts off, its cells go dark; a jump moves the ring over the step, 320. `play.refused`; events `Refused`: key down 2 px and up, 250; marks stay open; the notice at the thing that stops it.
  - events `LockSet`, `LockReleased`, `StripChanged`, `NextActivated`, `RouteSwitched`, `PreviewShown`, `PreviewDropped`, `PreviewStale`, `JobDone`, `ShadowShown`, `ShadowKept`, `GoalNamed`, `BranchOpened`, `BranchTaken`, `BranchDropped`, `LayerTouched`, `press`, `rest`: the move of their name; `PreviewShown` stands the dashed post and moves the slug; `PreviewStale` lays the strokes at the steps' foot.
- **GRAPHITE-BOLD.18** Rewards, stage, sizes.
  - `reward.piece`: its cell etched in 500, its track lit once out to its number, 600. `reward.block`: its cells become one bright bar, 540, a light goes along it, 220 down; calm 200. `reward.orbit`; events `OrbitFinished`: the ring ground to one face from both ends, 1,200, its pad closes, its layer gets its colours; the large form with the view in the middle 4,000 when the person asked for full.
  - `reward.solve`; events `ColoursRestored`, `Solved`: after `solve.still` all rings are polished from the outside in, 60 apart, 2,400, the light comes to rest on the puzzle; then the page `finish`. `stage`: the pit alone, frame wider than the window, words inlaid at the edge.
  - small `graphite-bold.solve`, `graphite-bold.focus`: 960x600: the pit with every fifth number, the dial r 48 at (780, 427), two keys for rooms and tools in the bar; focus: pit and Local alone. Text 1.5: numbers round the frame for every second orbit, the names stay.

### The puzzle in this style

- **GRAPHITE-BOLD.19** The eight sticker colours `#ffaf6a #979027 #84db98 #2d9e9e #70ceff #8480d6 #f3a5eb #ce6973` on `#050607`; what is left out pale grey; edge of a chosen piece `#f4f6ff`, of a locked piece that would move `#ff9a86`, of what is in hand amber `#ffbb42`. They stand as a palette of this style's name in `data/design/palettes.json`; `style.json` holds only that name and how the filter leaves out (S5.15, since a style holds no colour of the puzzle [D01.49]); a palette that the person chose wins; nothing else of the style touches the puzzle's picture.

## 4. Must never happen

- A body lit from another side than its neighbour, or a shadow over an opening of the core. The light waited for: plain outlines stand first, then the quick light, then the full one.
- A frame longer than 2 ms because of the baker; a picture freed while a pane shows it; a faulted room that wakes frames.
- Amber on a thing that neither waits nor is in hand; a state that only a colour tells.
- A set lit again when nothing of it changed; a set lit while a move runs (moving groups are lit before).
- A word, key, order of focus or press area that differs from `plain`; a play that holds the next commit or still runs at 700 (rewards apart).

## 5. Meets others

- Writes `LightBaker.cs` and `Baker.cs` only in GRAPHITE-BOLD.1 (nobody else writes them in the round), then only its own files, `tests/K2StyleGB2Tests.cs` to `GB5Tests.cs`, bench pages and one line in the maker table. Uses GRAPHITE-EXPANDED's reading of `system:` faces; the one that is joined first writes it.

## 6. Done when

1. GRAPHITE-BOLD.1's tests red before and green after; `K2StyleGB1Tests`, `python tools/looklab/check.py` and the lane of `K2LightUi.cs` green.
2. Real window: the walk of GRAPHITE's section 6 point 2; a dock dragged, a room changed twice within a second, style switched away while light is baking, window closed while it is baking.
3. Beside `gz3.html`: pit, steps, dial, Commit, terraces at the same state at 1920x1080 and 960x600.
4. Cost over `plain` at rest at most 1.0 ms GPU and .5 ms CPU, a play at most 2.0 ms; all pictures of a room at most 96 MB; the full light of a room is there within 1.5 s and no frame of it is over 2 ms on the RTX 4070 laptop (the dearest single steps are measured there; splitting them further is stage 3's).
5. Smooth as the page: `play.commit`, `room.change`, the dial over five stops, `reward.orbit`: longest and 99th-percentile frame time no worse than the page's, none over 33.3 ms.

## 7. Cut into pieces

- GB2a, repairs of the light baker: GRAPHITE-BOLD.1
- GB2b, bodies and frames: GRAPHITE-BOLD.2, GRAPHITE-BOLD.3
- GB2c, the pit: GRAPHITE-BOLD.4
- GB2d, the views: GRAPHITE-BOLD.5
- GB3a, file and controls: GRAPHITE-BOLD.6, GRAPHITE-BOLD.7, GRAPHITE-BOLD.19
- GB3b, lines, lists, sheets: GRAPHITE-BOLD.8, GRAPHITE-BOLD.9
- GB3c, signs and tracks: GRAPHITE-BOLD.10, GRAPHITE-BOLD.11
- GB4, dial and Jumble: GRAPHITE-BOLD.12, GRAPHITE-BOLD.13
- GB5a, steps and terraces: GRAPHITE-BOLD.14, GRAPHITE-BOLD.15
- GB5b, moves, plays, rewards, sizes: GRAPHITE-BOLD.16, GRAPHITE-BOLD.17, GRAPHITE-BOLD.18

## 8. Not here

- Plans, signs, player, marks: S5, S6, S7, S9. Sounds: SOUND. Splitting the dearest steps of the light and the laptop's measure of them: stage 3.
- Contradictions: the first drawing was a machine in a hall; the owner kept its material and light and asked for it without the machine. The parts file calls the tools eleven; the bar that passed has twelve with Jumble. Its line for the sheets says hard shadow, and GB1's lamp is soft: sheets throw GB1's shadow at z 26, which is hard at that height.
