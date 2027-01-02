# PAPER-BOLD: the style `paper-bold`, "Living water" (pieces PB1 to PB6)

Thick green glass stands on a tray of shallow water before a bright landscape out of focus: the steps are basins of one ring, water falls from one to the next, a commit lifts the last gate and throws drops along the rim, and one living leaf carries the 35 orbits [Q17.2].

Needs: S1 to S9 | Before: JOINT-LOOK | Size: L | Pieces: 11

## 1. Stands already

- The reader, the baker (`Ui/Style/Materials/`: Look, Forms, Recipe, Baker, BakedBox, Pictures, Bill), the four shared materials, `styles/plain`, S4's controls, S5's plans with `paper-bold.solve`, S6's signs, S7's player, S8's layers, S9's marks.
- `k2-style-parts.json` gives one line for each part. Where it has none yet, this file gives the form. Private: `pz2.html` is the page that the owner passed, `pz2-hand-over.md` its motions, colours and moments.

## 2. The style in numbers

Pixels at 1920x1080, text size 1. U = one module of the great disc = 15 px (7.8 at 960x600, 13.75 with Jumble).

- **Light:** one sun from the upper left behind the glass; a polished face sees blue above, a bright horizon, meadow below and one large white cloud at the upper left. Glass is dark at the side where light comes in and bright where it leaves; light gathered by it lies in its own shadow.
- **Inks.** words `#062a40`, second `#234860`, edge `#1d6a56`, hair line `#7fa898`, leaf `#1f470c` and `#2f7400`, lit `#8be000`, water `#0b5f97` and `#bfe7f7`, ground of the views `#e6ecee`, white. Orange only for what is in hand: `#ff8a1e`, line `#c25200`, words `#9a3d00`. Red `#a3152c` only for a refusal.
- **Mount** (the few great parts): a dark line 1.6, a white one, the green core of the glass 6 wide, a fine line; total about 11 px. **Plate** (all calm things): white, corner 7 to 12, a fine dark line `#5f8f80` 1 px, a white one 3.5 inside, its thickness as a green foot 2 to 3 px (`#3f7f3a`, `#cdeab6`), shadow by its height 0 to 3.
- **Control states:** rest dry, no frame round a word; hover an empty dish stands under it (a line 1.5 on three sides, 8 to 10 up); pressed water fills .62 of its height with a white line on it; chosen the water stays (`#e3f5fc` to `#bfe7f7`, edge `#4b93b3`) with a green line 2.4 at its foot; focus a dark ring 2 px on 4.5 of white, 2.5 outside; disabled a broken line 4 on 3 off; waiting a little water that stands behind a gate, its level dashed; wrong a red dish and the sign; locked a drop of dew r 5; busy water that rises.
- **Type.** A round humanist letter: the page uses a system face that may not be shipped; the program takes IBM Plex Sans, 400 and 600; sizes 12, 13, 14, 15, 17, 26, 28, 34, 158 for the number in the dial; code Lilex 13; words on glass always dark, never white except on the green lever.
- **Curves:** `inOut` for travel, linear for a water edge, a damped swing (3.2 Hz) for the lever alone. Nothing fades: what comes or goes is crossed by a water edge (wavy front with a white line 1.6).
- **Limits.** Baked pictures of a room at most 96 MB; at rest 1.0 ms GPU and .5 ms CPU over `plain`; water is drawn only in tray, hub and basins, in one pass.

## 3. To build

### PB1: glass, panes and the calm family

- **PAPER-BOLD.1** `styles/paper-bold/style.json`: family `paper`, scheme `light`, `fallback` `paper` then `plain`, section 2. High contrast: backdrop white, glass edges black 1.5, no water under words. Orange keeps .09 from the eight colours of the charts; the amber of a chart is taken from Paper's table.
- **PAPER-BOLD.2** `styles/materials/glass.gdshader`, `Forms/paper-bold/Slabs.cs`.
  - materials `backdrop`, `slab`: backdrop: sky, horizon, two low ridges of meadow, all out of focus, quieter by .3 behind a full room; baked once for a window. Slab: outline as a distance: round lip 6, sunk floor, lip shades the floor toward the sun and gathers light on the far side; core green `#9fd07a`. Simple forms: two tones with a soft border; white with a green and a dark line.
  - `window`: backdrop, disc at the right, pane, shelf, tray 41 x 1.7 high at the foot, slab with the keys below y 1,044. `window.over`: falling water, spray and one light over all frames. `el.mount`: the mount; opens by a line that runs round it both ways from its tab, then the water edge crosses its floor. `el.line`: the fine outer line.
  - `window.ring`: a dark ring 2 on white round the thing in focus. `window.mark`: a drop before the word in the pane's tab: clear while a preview waits, orange ring for practice, a still blue bar for the record. `window.seam`: a channel 4 px with water in it; hover: it fills; dragged: a white line. `window.drawer`: a narrow slab 28 with its sign and name. `window.layout`: the landing place is an empty dish; what moved keeps a wet edge 1 s. `window.second`: backdrop, one pane, its key slab; no disc, no tray.
- **PAPER-BOLD.3** `global`, `local`, `further`, `view.corner`: one pane (300, 50) to y 584 whose right side runs at 60 degrees and then along the circle of 34 U round the disc; its tab is the room's. Views inside: past or third 204x196, Global 404x422, Local 410x422 cut by the same circle.
  - `view.corner` (Write): the pair in one pane on the shore, 230 high each. `view.head`: name 15/600 and a fact 13 on the glass. `view.foot`: one line 12 under the picture with the value of eye or twist. `view.legend`: under the third view a list of four marks with words.
  - `view.marks`: the piece orange in a white ring r 14 and 18, line 2.8; its way an orange thread with a white edge; the goal a dashed ring; buffer a cup line in blue; held pieces a drop of dew.
  - `view.rings`: 72 lines r 197 to 201 round Local, each sixth longer, a white bead r 7.5 on it. `view.grips`: flat drops of glass 22 px on the rim of the picture [Q12.2, H3.2]; held: orange; cap locked: dew. `view.reset`: sign 14 in a 28 px place at the head; stored views are beads on the ring.
  - `view.filter`: a sentence at y 548: each word that can be changed lies in its own dish 28 high, 14/600; the count at the right; `Show these` waits with its water. `view.depth`: a clear tube with eight levels of water.
- **PAPER-BOLD.4** The calm controls in S4's recipes.
  - `el.button`: plate 28 high, words 13. `el.button.main`: green glass `#2f7400` with white words, one in a part, never beside Commit. `el.button.sign`, 28x28 without plate. `el.chip`: dish 24 high. `el.switch`: a tube 38x18 with a bead: left dry, right in water. `el.choice`: dish with an angle.
  - `el.slider`: a tube 8 high, water up to the bead r 8. `el.scroll`: line 5, thumb `#4f8f86` with a light heart. `el.progress`: water that rises in the thing itself; stopped: level stands dashed. `el.field`, `el.number`, `el.text`, `bar.finder`: a flat dish `#f0f7f8`, edge `#a9c4c9`, caret 1.5 orange.
  - `el.empty`: an empty dish with one sentence and one key. `el.radial`: eight drops round an open ring r 30 to 84, the one under the hand full. `keys.key`: a name cut into the glass: a frame 18 high. `el.list`, `el.row`, `el.table`, `el.form`: words on a flat dish, rows 26 to 28, no lines between; heads 12/600; a chosen row stands in water.
  - `el.tip`: plate with a line and a dot to its thing. `el.menu`: rows 26, hover a dish. `el.question`, `el.sheet`: plate lift 2.4, title 16/600, sign at its left, focus on the safe key. `el.finder`, `el.shortcuts`: under the field as one plate 560 wide; words in three columns. `el.notice`: a small dish with the word and a tick; a refusal: red edge, sign, one or two keys.

### PB2: the great disc

- **PAPER-BOLD.5** `styles/materials/satin.gdshader`, `Forms/paper-bold/Disc.cs`. Middle (1790, 612), rim to 32 U.
  - materials `satin`: fine-ground white glass with the cut sky in it, the bed of the steps from 15 to 24 U sunk, a green thread in its outer edge, single degrees outside 27.5 U, grain .03 dry and .006 wet, the rim's shadow and its gathered light. Simple form: one flat tone with its rings as lines.
  - `timeline`, `timeline.step`, `timeline.goal`, `timeline.fork`, `timeline.stretch`, `timeline.past`: the rim is the record. Step n stands at `now - all ln(1 + (N-n)/30) / ln(1 + N/30)`, now 338 degrees, start 233: each ten times further back takes the same length. Finished goals: one length of green glass each at 28.9 U with the name inside at 27 U; the goal in hand lies open: a cut for each commit, .5 to 1.65 U long by its turns, the newest orange; next place dashed. A try leaves inward at 26.75 U. A stretch: two glass clips with a light between. Past: the head is a clear bead at its place, all after it stands dry and pale.
- **PAPER-BOLD.6** `steps`, `steps.target`, `steps.buffer`, `steps.setup`, `steps.preview`, `steps.check`: seven links of one ring (16 to 23 U, 15.5 degrees each, 19 apart, from 331 degrees backward: Target, Buffer, Setup, Macro, Way back, Preview, Check): a slab with a slanted end, sign 24, name 15/600, value 13; a basin with its own level of water, lit as far as it is done; from each to the next a fall of water 5 px wide.
  - `steps.bracket`: a clear glass clip round Setup, Macro and Way back with the sum on it. `steps.facts`: cell 28/600, two lines 13, at the pane's right end. Tabs Steps, Piece and Locks grow out from behind the disc, 34 high, the chosen one glass.
  - `piece`, `piece.role`: in place of the steps: the piece as a lens with its stickers, place, home, turn, and the steps that moved it as cuts; roles by sign: target cross in a ring, buffer cup, wanted an orange ring. `locks`: the same room: rows with a drop of dew that hangs (open) or stands (locked).
- **PAPER-BOLD.7** Jumble's wheel: disc at (860, 592), U 13.75, in the middle of four panes that it cuts.
  - `dial`, `dial.place`, `dial.stretch`: 60 places from 19.95 to 26.62 U, 5.62 degrees each, five groups apart; the group that keeps the lattice green glass, the others blue; on each its number 12/600, its kind as a figure (two ends, triangle, pentagon, star) and its name along the radius; in hand orange edge and `#fff0dc`; hover white; blocked pale with dew. A stretch is water between two gates. Local looks through the ring at 19.3 U.
  - `gauges`, `gauges.heights`: three clear tubes along the rim at 31 U (-68 to -26, -21 to 21, 26 to 68 degrees), water up to the value, a dark needle, a dashed orange one for the preview, figures 34/600 at the wheel's shoulder; heights as a low shore line over all turns in the tray.
  - `repairs`, `repairs.stage`, `steps.compare`: a list in the menu's order, none marked better; three rows side by side as three dishes; the staged repair as three links that fill only together. `capmap`, `capmap.prompt`: 600 meshes of a leaf laid flat on 16 rings: can turn green, blocked pale with a broken line, named orange; the prompt one line in the band with its key.

### PB3: the leaf

- **PAPER-BOLD.8** `styles/materials/leaf.gdshader`, `Forms/paper-bold/Leaf.cs`. Take the leaf that was made anew (private: `L-pz2-leaf.js` holds it), not the older one.
  - materials `leaf`: a thick living blade with the sun behind it: light comes through by thickness (absorption in three colours), four orders of veins, each leaving the one before in equal steps and a third as wide, a net of meshes as the last; an orbit is the field between two side veins: thick and deep green as far as it is solved, thin and pale beyond, filled one mesh at a time from the midrib outward; teeth at the margin; wax light from the sky. Simple form: the outline with 35 flat fields.
  - `rail`, `rail.cell`: the blade 280x964 at the left edge, curved stalk into the tray, O34 to O00 from stalk to tip, left and right in turn; margin: a hair of glass to number and what is left, 12; orbit in hand orange outline 2.4 on white, name 26/600 beside it; locked: a drop of dew with the veins larger in it. Narrow shape (960x600): 82 wide, numbers inside the fields, no dew but a small drop. Shapes `line`: a garland of 35 leaves; `ring.quiet`: round the disc's edge.
  - `rail.nu`: a second, lighter border of each field. `map`, `map.page`, `finish`, `finish.log`: the leaf lies down about its stalk and becomes the map, fields 2.6 times as large with their numbers; finish: all fields full, the rim wholly green, one figure 78; the log as rows on glass.

### PB4: water

- **PAPER-BOLD.9** `styles/materials/water.gdshader`, `Ui/Style/Layers/Water.cs` (below): one draw for tray, hub and basins.
  - materials `water`, `fall`: water: height from two sines, the ground seen bent and tinted by depth, net of light on the ground, a light line where it climbs the glass and a dark one under it; at most two waves at once. Fall: a band along a line with threads that run, foam as a low mound at its foot. It stands still when nothing moves: the last picture is kept and no frame is drawn. Simple forms: a flat blue with one light line; a light band with two lines.
- **PAPER-BOLD.10** The tray and what stands in it.
  - `tools`, `tools.key`: twelve signs of white and green line, 25 px, 94 apart at y 1,003, words 12 below; on: a green glow 24 wide on the tray; pressed: a ring of water runs from it; hover: an empty dish. `keys`: on the slab at y 1,044 to 1,080: names cut into the glass, words 13 in `#123a14`.
  - `bar`, `bar.solve`, `bar.rooms`, `bar.clock`, `bar.changes`: letters on clear glass, no plate; the chosen room's word stands in the tab of the pane; clock 17; while it saves the drop beside the name fills. `band`: a channel in the pane's top, 26 high, with a little water standing in it: sign, 14/600, sentence 13, keys with words.

### PB5: rods, hub and rooms

- **PAPER-BOLD.11** `styles/materials/rod.gdshader`, `Forms/paper-bold/Hub.cs`, `Tubes.cs`.
  - materials `rod`: round glass: light gathered on the side away from the sun, edges dark. Simple form: a thick line with a light heart.
  - `stops`: in the disc's middle an opal ring at 11.5 U with sixty flutes and an orange bead r 14; in it a bowl of clear glass with water as high as the stop, numbers at 7.85 U over 160 degrees, figure 158.
  - `shelf`, `shelf.tile`, `shelf.sockets`, `shelf.cycles`, `shelf.files`: the macro in hand in a mount of its own 138x242 on `#fff4e4`: a tube 11 wide bent by its word (each turn bends it by 32 degrees a cap, a half turn is long), orange inside; its places as dishes A, B, C, empty ones dry; all others as an index by orbit in rows of 26: a line figure 24 and the name, two orbits on a line when they fit; cycles: three tubes, before, turn, after; files: a sheet with the same index.
  - `stencil`: the tube of the macro lies over the cap in Local 3 px wide, filled orange while held, dashed where it cannot lie.
- **PAPER-BOLD.12** Write, Research, Review.
  - `source`, `source.margin`, `console`, `console.line`, `box`: one sheet of clear glass with a glass tube as margin and an orange drop on the live line; the Console its right part without a line between; on the shore (the disc's rim bent to a radius of 1,400 px).
  - `notebook`, `notebook.result`, `notebook.canvas`, `notebook.tabs`, `notebook.lookup`, `notebook.find`: page 610 wide on white glass, prose 15, code in a flat dish; what has run has a wet left edge, what changed since an orange drop, wrong a red line under the word; tabs as the room's; hits under a light line of water.
  - `claim`, `examples`, `examples.chart`, `examples.slot`: claim 28 with a drop for its verdict (clear, full, red and broken); charts as tubes of water at 12 words; an empty place is an empty dish with the key that fills it.
  - `handover`, `day`, `help`, `keymap`, `settings`, `settings.own`, `el.start`: one plate with a flat dish for lists; groups under 15/600; day and handover: one figure 78 with its leaf field; start: for each stored solve its leaf 120 high; own settings with a drop at their left.
  - `practice`: a pane 926x722 over the solve; panels not open yet are dashed frames that say their level; each unfolds from its own frame.
- **PAPER-BOLD.13** `icons.json` for S6: one bent line of glass on a grid of 24, 1.8 wide, dark with a light heart, on: lit green.
  - `icon.command`, `icon.sign`, `icon.lamp`, `icon.glyph`: wrong = ring with a cross, warning = drop on its point, notice = ring with a dot, done = tick, wait = a dish with a level; lamp = the drop, full or empty; glyphs as bent lines.

### PB6: gate, spray, plays

- **PAPER-BOLD.14** `styles/materials/spray.gdshader`, `Forms/paper-bold/Gate.cs`, `Ui/Style/Layers/Spray.cs` (above, clipped to its openings).
  - materials `spray`, `drop`: 1,500 drops, glints, bubbles and pollen whose way is worked out in the vertex shader from their number; they leave the rim behind the bead and never cross a word, a view or a control (rooms are given); all down within 900. Drop: a lens, dark where light comes in. Simple forms: none; a ring with a light point.
  - `commit`: the lever of the last gate under the disc: a green pad between 7.5 and 11 U round its axle, `Commit` 26/600 white, `+3 pieces  Enter` 13; behind it the pool whose level is what waits; cannot act: glass grey, a prop under it, words dark.
- **PAPER-BOLD.15** Moves. Calm while solving, full in the showing scene or by choice [Q15.4]; a new press ends one; by keyboard panels are there at once.
  - moves `mount.open`, `part.grow`, `panel.open`, `panel.close`, `dock.open`, `tab.change`, `room.change`: calm the table of `plain` with a water edge; full: room 1,500: a ring of water runs from the tab (radius 1,420 z^1.25, 1,120), shelf sinks 500 and rises 600, disc turns half round 1,200, the two views travel 950.
  - moves `control.hover`, `control.press`, `control.refuse`, `stop.turn`, `stencil.stop`, `timeline.scroll`, `marker.pending`, `slot.fill`, `solve.still`: water in 90, out 120; a stop: bead 110 calm, 500 full, level follows; let go between stops: to the nearer one in 340; pending: the level stands dashed; `solve.still`: all water comes to rest.
  - moves `twist.committed`, `twist.queued`, `twist.preview`, `view.transition`, `span.flash`, `slice.turn`, `jumble.sweep`, `jumble.half_turn`, `cursor.rollback`: `plain`'s times; preview: water comes into the basins one after another, 140 calm, 600 full.
  - moves `shadow.show`, `shadow.keep`, `shadow.drop`, `layer.touch`, `cap.name`, `repair.step`, `goal.name`, `branch.open`, `branch.take`, `branch.drop`, `strip.change`, `next.activate`: a water edge from the thing touched, 110 to 320 as in the table.
  - moves `lock.set`, `lock.release`, `task.done`, `reward.mark`, `orbit.complete`, `light.pass`, `play.run`, `solve.light`, `jumble.enter`, `jumble.leave`: dew falls and stands in 180, runs off in 180; `light.pass`: one light over all frames in 900.
- **PAPER-BOLD.16** `scenes/commit.json`, `back.json`, `refused.json`; ms after the event, in brackets calm.
  - `play.commit`; events `Committed`, `PiecePlaced`, `BlockJoined`: 0 lever down 5.5 degrees, 90; 60 the gate lifts, the pool falls from full to empty, 500 (200); 60 to 460 a wave runs along the tray to the stalk; 0 to 400 the bead runs up the rim and cuts the new notch at its end (calm: notch in 160); 400 to 900 the spray, once, behind the bead [Q17.2] (calm: none); 460 the field of the orbit grows by its meshes, 300 (160); 500 to 1,400 `light.pass` (calm: none); lever back with a damped swing until 900. Ends by 1,400 (300).
  - `play.back`; events `TurnedBack`, `Jumped`, `Redone`: the pool fills from the tray, the notch runs dry from its end, the field goes back by its meshes, 380 (160); a jump moves the clear bead along the rim, 500. `play.refused`; events `Refused`: the lever shakes by 1.5 degrees twice, 240, the water stays, the notice at the thing that stops it.
  - events `LockSet`, `LockReleased`, `StripChanged`, `NextActivated`, `RouteSwitched`, `PreviewShown`, `PreviewDropped`, `PreviewStale`, `JobDone`, `ShadowShown`, `ShadowKept`, `GoalNamed`, `BranchOpened`, `BranchTaken`, `BranchDropped`, `LayerTouched`, `press`, `rest`: the move of their name; `PreviewShown` runs the falls; `PreviewDropped` empties the basins; `PreviewStale` dashes their levels; `rest` keeps the last picture of the water.
- **PAPER-BOLD.17** Rewards.
  - `reward.piece`: its mesh lights once and stays green, a drop rolls down the vein to it, 600. `reward.block`: its meshes join, one light along the vein, 450; calm 200. `reward.orbit`; events `OrbitFinished`: the field fills to its margin, the drop of dew falls on it and stands, water runs once along the whole rim, 2,500 full, 320 calm.
  - `reward.solve`; events `ColoursRestored`, `Solved`: after `solve.still` the leaf grows full field by field from stalk to tip, 2,400, the sun behind it comes up by .2, drops stand on all 35 fields, then `finish`. `stage`: backdrop, the picture, a low tray with four signs; disc and leaf away.
- **PAPER-BOLD.18** Sizes: small `paper-bold.solve`: 960x600: in this order fold: the record's words, two steps into one, the page into its drawer, third view, index of macros to the last used, the wide leaf to the narrow one, the filter to three words, names of the tools. Disc (888, 347), U 7.8, pair 252x252, band and Commit stay. Text 1.5: link names stay, values go under the pointer; the disc never covers a control.

### The puzzle in this style

- **PAPER-BOLD.19** The eight sticker colours `#f9a964 #8f8a3d #7ed591 #439595 #68c8ff #7f7acf #eb9fe4 #c7636e` on `#e6ecee`, the darkest face keeps .78 of the light one. Left out by the filter: pale, outlined, or glass clear, or gone; the change is crossed by a water edge of 600 (calm 160) at the view's frame; kept pieces stand 2.6 times as large while the filter's words are in hand. They stand as a palette of this style's name in `data/design/palettes.json`; `style.json` holds only that name and how the filter leaves out (S5.15, since a style holds no colour of the puzzle [D01.49]); a palette that the person chose wins; nothing else of the style touches the puzzle's picture.

## 4. Must never happen

- Water or spray over a word, a control or an opening of the core; a refraction of the core's picture (it lies below the window and cannot be read).
- Water that runs for ever: at rest no frame is drawn. A backdrop that is louder than .7 of its contrast behind a room in work.
- A field of the leaf full before its last piece is home; a level, a green or an orange that alone tells a state: dish, line, dew or dash tells it too.
- White words on clear glass; words over the edge of water.
- A play that blocks a press, goes on after the next commit, or spray twice for one commit.

## 5. Meets others

- Own files as named, `tests/K2StylePB1Tests.cs` to `PB6Tests.cs`, bench pages, one line in the maker table. The Water layer and the Spray layer are registered with S8's base; nobody else writes them. Jumble moves the disc into the middle: S5's plan `paper-bold` Solve+Jumble has that place.

## 6. Done when

1. Tests: each part has a form, all controls their ten states with five told apart in grey, the record's rule at ten steps, the leaf's 35 fields do not overlap and grow with their number, spray's ways miss all given rooms, last frame of each play = picture of rest, an idle second draws no water.
2. Real window: the walk of GRAPHITE's section 6 point 2; a preview dropped with Esc; the dial from 0 to 5; an orbit of the last piece finished in a test copy.
3. Beside `pz2.html`: pane, disc with steps and falls, dial, leaf near, Commit at 200 ms and 600 ms, 1920x1080 and 960x600.
4. Cost over `plain` at rest at most 1.0 ms GPU and .5 ms CPU, a play at most 2.0 ms, pictures of a room at most 96 MB.
5. Smooth as the page: `play.commit` with spray, `room.change`, dial over five stops, the leaf lying down, `reward.orbit`: longest and 99th-percentile frame time no worse than the page's, none over 33.3 ms.

## 7. Cut into pieces

- PB1a, file, glass and window: PAPER-BOLD.1, PAPER-BOLD.2
- PB1b, pane and views: PAPER-BOLD.3, PAPER-BOLD.19
- PB1c, calm family and signs: PAPER-BOLD.4, PAPER-BOLD.13
- PB2a, disc, record and steps: PAPER-BOLD.5, PAPER-BOLD.6
- PB2b, Jumble's wheel: PAPER-BOLD.7
- PB3, the leaf: PAPER-BOLD.8
- PB4, water and tray: PAPER-BOLD.9, PAPER-BOLD.10
- PB5a, rods, hub and macros: PAPER-BOLD.11
- PB5b, rooms: PAPER-BOLD.12
- PB6a, gate and spray: PAPER-BOLD.14
- PB6b, moves, plays, rewards, sizes: PAPER-BOLD.15, PAPER-BOLD.16, PAPER-BOLD.17, PAPER-BOLD.18

## 8. Not here

- Plans, signs, player, layers, marks: S5 to S9. Sounds: SOUND. The ladder of the lessons: JOINT-LOOK. What the lessons say and check: W9.
- Contradictions: the parts file shows five links and the older leaf; the passed page has seven links and the leaf made anew: these count. The parts file names eleven tools; the program has twelve. The page's letter is a system face that may not be shipped: Plex Sans stands in and the owner sees it in JOINT-LOOK.
