# GRAPHITE-EXPANDED: the style `graphite-expanded`, the star ring (pieces GE1 to GE5)

A measuring hall at night: 35 currents, one for each orbit, run round every part into one ring, where the turn is taken like a collision; a thing at rest is a word, and the line under it says what goes on, in the same marks as the currents. The picture that the owner called "already perfect" [Q16.1].

Needs: S5 S6 S7 S8 S9, and S4 joined | Before: JOINT-LOOK | Size: L | Pieces: 10

## 1. Stands already

- The reader, the resolver, `styles/plain/style.json`, the baker, `common.gdshaderinc`, the bench (`tests/K2StyleS1Tests.cs`, `S2`, `S3`); the seat and place of every part (`Model/FloorPlan.cs`, `Places`); the two layers of a style (`Ui/StyleLayers.cs`); S4's recipes; S5's plans with `graphite-expanded.solve`.
- Counts of pieces per orbit, home and loose, and the places of the 120 corners: the window's model has them for the rail and the charts; no new engine call is needed.
- Nothing of this style is in the code. Private: `gz1.html` is the page that the owner passed, `gz1-hand-over.md` holds its acts and the numbers that must be true.

## 2. The style in numbers

Pixels at 1920x1080, text size 1.

- **Ground** `#0a1114`, flat. Raised `#0e191d`, lip `#04080a`, band `#142026`, lines `#1c2b31`, `#3b545c`, `#2b3d44` (edge), `#647c80` (over), view `#0f1112`. Words `#eef1e4`, second words `#93a8ab`, third `#7f9598`. Red `#ff5630` only for the thing in hand, on it `#1c0600`. Code: kw and type `#a9c7c4`, num `#f3f1c2`, str `#a9b9b4`, comment `#7f9598`.
- **Exposure.** Marks are laid on a plate and add up; the plate is developed once. Tone = mean value v of the marks on a place: below .5 `#1d5560` to `#79a992`, above it `#79a992` to `#f3f1c2`; light = `1 - exp(-gain x density)` with gain 1.4 for marks at home, 1.8 for light in hand. So brightness is always how many, and tone is always how near home. Light never comes from a mark alone.
- **Mount.** No plate and no shadow: a lip 6 px `#04080a` at .85, on it an edge 1.2 px `#2b3d44`, corner 6. What lies above for a while: lip 14 px at .96, edge 1.3 px `#647c80`, ground `#0e191d`, and a stem 1.2 px on 6 of dark with a ring r 3.5 at the place that it speaks of.
- **The line under a thing** (the whole family of controls), `x` to `e` at the foot, in ten forms: rest none (fields and choices: 1 px `#3b545c`); hover round dots 2.2 px every 5; pressed dots 3 px every 3.1, the drawing sinks 1.5 px; chosen full, 1.8 px; focus the same as rest and a dashed frame 3/3, 1.3 px, 3 px outside; disabled two open rings r 2.2 at its ends, the word at .72; waiting dashes 7/5 that run 24 px in 1.5 s into an open ring r 3; busy a tube 7 px with marks 4/8 that run; wrong a full line that breaks up into three ways (16 px wide, 5 px apart); locked full with a post at each end and a square of 6 in its middle.
- **Type.** The page uses a narrow DIN face that Windows brings along. It may not be shipped: `style.json` names the role's face `system: Bahnschrift` with IBM Plex Sans behind it (`ChromeFonts.Face` takes system faces already as fallbacks; here they stand first, for this style's `ui` role only). Code: Lilex. Sizes 12, 13, 14.5, 16, 19, 28; figures 20, 56 and 108 in the dial. Large figures are 300 on the page, 400 here.
- **Curves.** `rest to rest` = `3e^2 - 2e^3`; `out` = `1 - (1-e)^3`; `in` = `e^3`; `turn` = Bezier (.35, 0, .65, 1); `held stop` = `x - .11 sin(2 pi x)`, x in thirds of a turn. No bounce, no spring. Nothing fades in place of a movement: words and lines are cut by an edge that moves, a seam 2 px wide.

## 3. To build

### GE1: where the currents run

- **GRAPHITE-EXPANDED.1** `Model/Style/Flow.cs`, without Godot: from the places of a laid-out plan to a table of ways.
  - materials `flow.table`: solves the stream function f (Laplace, f = 0 on the upper shore, 1 on the lower) on a grid of 4 px round all mounts (each mount is land and takes the value of the shore it belongs to; the views' discs +9 px), red-black with over-relaxation 1.94, 340 rounds at most or a change under 1e-4; then follows 35 x 4 lanes from the left edge, each at its own value of f (share of the width by the orbit's loose pieces, not under .6%), in steps of 2 px with a pull back to its value; resamples to 384 places of equal length, smooths over 8 (ends 3); each texel holds x, y, distance to land, length of the way. Near the ring the lanes close to .3 of their width over half of RIN. Runs on a worker thread, at most 250 ms; the old table stands until the new one is there. Simple form: the ground stays still.

### GE2: mounts, controls, stones

- **GRAPHITE-EXPANDED.2** `styles/graphite-expanded/style.json`: family `graphite`, scheme `dark`, `fallback` `graphite` then `plain`, the inks, type, metrics, curves and corner (round, 6) of section 2, `lines` true. High contrast: ground black, all lines `#93a8ab`, currents at .4. Distances of `colour-meanings.md`, words 4.5:1 (`#7f9598` only at 12 px and up, on the ground), marks 3:1.
- **GRAPHITE-EXPANDED.3** `styles/materials/mount.gdshader`, `Ui/Style/Forms/graphite-expanded/Mounts.cs`.
  - materials `mount.edge`: a path with `from` and `to` (0 to 1), width and two colours; baked at rest, live only while it opens. Simple form: one line of 1 px.
  - `window`: the ground, and on it only GRAPHITE-EXPANDED.11's layer. `window.over`: a thin line from the piece in Local to its hit in the ring (1 px red on 5 px of ground), the beam and wave of a commit, stems.
  - `el.mount`: lip, quiet edge; opening: a bright edge `#f3f1c2` 1.4 px is drawn along from both ends of the longer way first, 420 full, 140 calm, `rest to rest`, and dies into the quiet one. Title: a word 14/600 in its first line, no bar.
  - `el.line`: none, space divides (16 px); in lists a line `#1c2b31`. `window.seam`: nothing at rest; hover: dots every 5 px along the gap; dragged: a full line in `#eef1e4`. `window.ring`: the thing with the focus has the dashed frame.
  - `window.drawer`: closed, a word with an angle in an edge open at the window's side, 28 high; open, the mount grows out of it, edge first. `window.layout`: the landing place is a dashed edge 7/5 that runs; what moved has a full bright edge for 1 s. `window.second`: one mount on the ground, no currents.
- **GRAPHITE-EXPANDED.4** Controls in `style.json` under `forms`: kind `vector`, drawn as line and word by one helper `Forms/graphite-expanded/Lines.cs` that takes the ten states of section 2.
  - `el.button`: a word in a quiet edge, corner 5, 30 high, its line 5 px above the foot, 8 px in. `el.button.main`: edge `#eef1e4` 1.4 px and a full point r 3.6 before the word, 600. `el.button.sign`, `tools.key`: a sign of 20 in 30 square, its point hollow at rest, full when on, with the line under it. `el.chip`: a word between two posts 1 px, 28 high. `el.choice`: a word on a quiet line with a fork.
  - `el.switch`: a line 22 long with a bead r 5: open end = off, closed end = on and full. `el.slider`: a line 1.4 px, 2.4 px `#f3f1c2` up to a grip 11x16 with two scores. `el.scroll`: a line 1 px, the part in sight 3 px with round ends (pressed 5). `el.progress`: a tube 8.4 px with marks 4/4 that run to where it stands; unknown end: marks along the whole tube; stopped: an open cascade at the place.
  - `el.field`, `bar.finder`, `el.number`, `el.text`: a line with an open end, caret 1.4 px, hint in second words, the key's name at the right; `el.number` has five ticks on its line and its unit. `el.empty`: dashes into an open ring r 4, one sentence, one key.
  - `keys.key`: letters 12/600 over a short line with two upturned ends of 3 px, as on a scale. `tools`: in the bar, 34 apart; small window: one word `Tools`.
- **GRAPHITE-EXPANDED.5** The lines of the window.
  - `bar`: one long mount 38 high, 8 px from the edges. `bar.solve`: name 17, a full lamp r 3.6, `Saved` 12. `bar.rooms`: words 14, 26 apart. `bar.clock`: 18. `bar.changes`: figure and sign.
  - `band`: on the ground under the bar: the waiting line 34 long, the word 600, the sentence in second words, caps at the right. `keys`: caps and words 12. `timeline.past`: the same line in `#79a992` and a full square at its end.
  - `el.notice`: a small mount under the gate with one of the three signs, what 600, why 12. `el.tip`: a mount above with a stem. `window.mark`: a word 12/600 in the gap at the foot of the view's ring beside the name, with its line: preview waiting, practice copy two lines, record a full ring, Jumble the two half discs.
- **GRAPHITE-EXPANDED.6** Lists: rows 28 (small 24), no ground; the line under the row is its state.
  - `el.list`, `el.row`, `el.table`, `el.form`: words 13, numbers 12 right; chosen 600; heads 12 in second words over a line; forms: label left, field right.
  - `locks`: rows with post-and-square lines; `box`: kinds as headings with a hollow point, open files full. `console.line`, `finish.log`: a quiet line; a wrong one ends in an open cascade, a right one in two closed towers, a preview in the waiting line. `shelf.files`, `settings`, `help`, `keymap`: a list in one mount, its page in the next, joined by a stem; `keymap`: caps, taken = line closed, free = open ends, in hand = red.
- **GRAPHITE-EXPANDED.7** What lies above: a mount above grows out of the sign or word that called it: .46 of its way as the word, then the edge opens; 400 full.
  - `el.sheet`: title 22, a line 2 px with two posts, content, keys at the lower right. `el.question`: the question 19, keys `Stay here` first. `el.menu`: rows, the key's name right. `el.finder`: a field and rows; with each letter it is cut shorter; a thread runs to the place of the chosen thing.
  - `el.radial`: eight words on a ring r 90 with a grip that points at one. `el.shortcuts`, `handover`, `day`, `settings.own`, `map.page`: sheets with a thread down their left side on which each part hangs by a full dot. `el.start`: three words 28 on the bare currents.
- **GRAPHITE-EXPANDED.8** What is read or written: a mount with plain ground [Q18: only the margin takes the style's form].
  - `source`: lines 21.5, code 13; from words that stand for a value a track of 1 px runs to the console's line. `source.margin`: numbers in third words; live: a red hit r 3; run: a full dot; wrong: open cascade. `el.text` the same without tracks.
  - `notebook`, `notebook.result`, `notebook.canvas`: cells divided by space, a thread at the left joins a cell to its result; `notebook.tabs` as tabs; `notebook.lookup` a menu above; `notebook.find` a field with the count. `console`: lines on the ground.
  - `piece`: name 22, its facts as rows with a stem to its hit in the ring; `piece.role`: a word between posts with the role's sign (target open square, buffer posts with its letter, wanted full red hit).
- **GRAPHITE-EXPANDED.9** `icons.json` for S6: fine lines 1.25 (on 1.5) and one point, all in one ink; the point is the piece. `icon.command` 20 in 30 and 17 small; `icon.sign`: open cascade wrong, two closed towers right, ring to do, a point with four short rays to know, posts and square locked; `icon.lamp` a point r 3.6, hollow or full; `icon.glyph` S6's geometry.
  - `icon.command`, `icon.sign`, `icon.lamp`, `icon.glyph`: as above.
- **GRAPHITE-EXPANDED.10** `Forms/graphite-expanded/Stones.cs`: a macro is a cut stone.
  - materials `stone`: the closed way of its word: each of its four caps has a direction (0, 90, 45, 135 degrees), a turn forward goes that way, a turn back comes back by .6, a half turn goes farther; filled even-odd `#12333a` (in hand `#4a1d13`), edge `#79a992` 1.2 px (red 2.2), and in it one hair .7 px at .55 for each piece it moves, from its place above to its place below. Simple form: the closed way as one line.
  - `shelf`: one mount; at the left the one in hand 138x88 with name 22 and two sockets; at the right nine rows by orbit, size 13 + 1.5 sqrt(turns). `shelf.tile`: stone and word with the line under it. `shelf.sockets`: words between posts, open rings until named. `shelf.cycles`: for each cycle a closed polygon with as many corners as pieces, hairs to its middle.
  - `stencil`: the stone's outline in Local's own places over the view, edge dashed where it cannot lie, full red where it can; its hairs end at the pieces. `view.depth`: eight rings one in another r 6 to 26, shown full, hidden dashed.

### GE3: marks that add up

- **GRAPHITE-EXPANDED.11** `styles/materials/exposure.gdshader`, `Forms/graphite-expanded/Charts.cs`:
  - materials `exposure`: a list of marks (place a, place b, width, value, weight) drawn adding into a float picture of the part's place, then developed by section 2's scale; baked once for a size, again when its numbers change; up to 176,520 marks for the ring, drawn in parts of 20,000 a frame so that no frame takes over 2 ms. Simple form: flat bars and lines of one width.
- **GRAPHITE-EXPANDED.12** `Forms/graphite-expanded/Ring.cs`: the orbits. Middle (1364, 680), hub r 76, disc r 201, dial 208 to 236, foot of the towers 245, currents run straight from r 346; 35 places of 290 degrees from 24 degrees on.
  - `rail`: the disc shows every piece at home as a hit where it lies in the plane of the thirty-fold order; outside stands a tower for each orbit, 54 high for 3,600 pieces; then its name 13 and what is left 12; then its current begins. In hand: red, 17/700. Shapes: `ring` all of it; `ring.quiet` r 120 with every fifth name; `line`, `block`: the towers laid side by side.
  - `rail.cell`: one tower, one current: under the hand both light up alone; whole: its current runs into one still line; locked: posts and square at its foot. `rail.nu`: marks up the tower's side, one for each level. `map`, `map.page`: one orbit alone laid flat, home full hits .8, loose open ones 1.1, its eight layers as rings with two numbers.
- **GRAPHITE-EXPANDED.13** Time and charts.
  - `timeline`: a mount 972x180; 4,972 finished steps lie close together as strokes, the last 28 stand open 11 px apart. `timeline.step`: a plume: up to 17 hairs .7 px, one for each turn, height 7 + 54 sqrt(turns/56), that open upward by 5.6; its foot a hit r 1.4; the next one an open red ring r 3.6. `timeline.goal`: a closed line over its steps with name; the one in work ends in an open ring. `timeline.fork`: an open ring on the line, its plumes hang below at .6. `timeline.stretch`, `dial.stretch`: a tube from its first to its last step with the count.
  - `gauges.heights`, `examples.chart`: hits that add up to a mountain line, the last value a full dot with its figure. `steps.compare`: two towers of hits on one line, what differs in red. `claim`: the twenty rings of thirty caps as one exposure, the ring in hand full, its thirty caps named outside. `examples`: one mount for each; `examples.slot`: four corners and the word of what goes there. `finish`: the whole ring at M0 (1010, 492), r 232, every piece home, towers full, the record at its right as rows on one thread.

### GE4: the currents

- **GRAPHITE-EXPANDED.14** `styles/materials/flow.gdshader`, `Ui/Style/Layers/Flow.cs` (S8):
  - materials `flow.bed`, `flow.specks`: bed: one line for each orbit .5 px at .3 (home and locked .8 px at .6, still); specks: every loose piece of the orbit in hand and one in seven of the others, at most 14,000 quads in one draw, place along the way = how near home it is (rank by its angle from home), tail 2.2 to 5.4 px longer the farther away, width 1.05 to 1.7 (in hand 2), light fades in and out over .2 of its life; speed one round in 9 s while solving, 3 rounds in 7 s in the showing scene. Under a turned dial the lanes near the ring bend by up to .115 RIN along its circle. Simple forms: 35 thin lines; the same specks standing still. At rest in the calm setting the specks stand still after 20 s without a press, and the layer draws nothing then.

### GE5: steps, gate, plays

- **GRAPHITE-EXPANDED.15** `styles/materials/way.gdshader`, `Forms/graphite-expanded/Steps.cs`.
  - materials `way`, `gate`: a tube 8.4 px (`#3b545c`, heart `#0d171b`) with marks 1.15 px that fall through it, up to where the steps have come; two leaves of light. Simple forms: a broken line that stands still; a flat field.
  - `steps`, `steps.target`, `steps.buffer`, `steps.setup`, `steps.preview`, `steps.check`: seven levels 40 high in a mount of 252; the tube runs along each level and turns down at its end, right and left in turn, r 5, and ends in the gate's mouth; name 13 second words, value 19, note 12 right. A level fills with marks when it is settled. The check: marks pass seven small gates, .9 s.
  - `steps.bracket`: 1.4 px from setup to way back with an open ring at both ends. `steps.facts`: 20/600 under the views, the orbit in red, second row 13. `commit`: 252x52, corner 6, red with words `#1c0600` when Enter would commit; in its upper edge a mouth 24 wide with two leaves 9.4 px: hover they open by 22%, pressed fully (78 degrees); rest: dashed edge 2/4; done: bright edge, leaves open; locked or wrong: a bar over the mouth. `repairs.stage`: three such gates in a row, one tube through them.
- **GRAPHITE-EXPANDED.16** The dial.
  - `stops`: a band 208 to 236 round the disc over 240 degrees, 51 ticks, stop figures 17/600, a bright arc 3.4 px up to the grip; the grip is a slab 21 degrees wide, `#eef1e4`, with five scores, dashed halo 3/3 under the hand; the figure 108 in the hub. In the disc the ways of the three pieces of the word in hand: red, dashed 7/4.6 on clear dark, 5.2 px apart, through their true places, round at each turn, and out to the tower; they stop at three open rings.
  - `dial`: the same ring round Local with 60 places as hits of five groups, r 2 to 4 by the kind of turn; `dial.place`: half one post, third three, fifth five hits in a ring, two fifths five with a middle; would close = two towers; the grip stands at the chosen place. Shape `slider`: the band unrolled, 62 ticks.
- **GRAPHITE-EXPANDED.17** The views.
  - `global`, `local`, `further`, `view.corner`: round openings r 200 (third 120) with a ring of 1.4 px round them, open at the foot for the name. `view.head` is that name, 13. `view.rings`: the ring; `view.grips`: a slab 10x22 on it with three scores, one for each plane, turned to its angle [Q12.2, H3.2]; held: the ring is bright from rest to grip. `view.reset`: the open ring at the ring's top; stored views are ticks outside it with a letter.
  - `view.foot`, `view.legend`: words 12 with their sign, 20 apart. `view.marks`: a white ring 1.3 px round the piece, its way one red thread 1.2 px on 5 px of ground, its goal an open square. `view.filter`: a sentence 17, what can be changed between posts, below it the count.
- **GRAPHITE-EXPANDED.18** Jumble and practice.
  - `gauges`: three lines over the wheel, each a row of 24 hits, the value full, the preview's an open red ring, figure 28. `repairs`: rows in the menu's order with a thread through them, no sign of better or worse. `capmap`: 600 hits where the caps lie in the plane; named = red ring, its 80 = full. `capmap.prompt`: a field with `C` before it. `practice`: the small window in a mount whose edge is double; a panel not opened yet is four corners and its level's name.
- **GRAPHITE-EXPANDED.19** Moves. Calm while solving, full in the showing scene or by choice [Q15.4]; another press ends a move; by keyboard panels are there at once.
  - moves `mount.open`, `part.grow`, `panel.open`, `panel.close`, `dock.open`, `tab.change`, `room.change`: the edge runs, content changes behind the seam; room calm 180, full 1,800: edges .1 to .82, seam .16 to .84, the currents swing over from their source on.
  - moves `control.hover`, `control.press`, `control.refuse`, `stencil.stop`, `timeline.scroll`, `marker.pending`, `slot.fill`, `solve.still`: the line changes its form at once; refused: the leaves give by .078 of their way and are back in 300; pending: dashes run 24 px in 1.5 s, full only, calm stands still.
  - moves `twist.committed`, `twist.queued`, `twist.preview`, `view.transition`, `span.flash`, `slice.turn`, `jumble.sweep`, `jumble.half_turn`, `cursor.rollback`, `stop.turn`: `plain`'s times with `turn`; the grip 340 a stop, let go 380 to the nearer one with `held stop`.
  - moves `shadow.show`, `shadow.keep`, `shadow.drop`, `layer.touch`, `cap.name`, `repair.step`, `goal.name`, `branch.open`, `branch.take`, `branch.drop`, `strip.change`, `next.activate`: threads are drawn along (`out`), an open ring fills, a plume grows or goes back into its line.
  - moves `lock.set`, `lock.release`, `task.done`, `reward.mark`, `orbit.complete`, `light.pass`, `play.run`, `solve.light`, `jumble.enter`, `jumble.leave`: a bolt: the square falls between its posts in 110 (`in`), out in 200; `orbit.complete`: the current's specks run together into one line; `light.pass`: one wave through all lines, 46 px of lift, width 90.
- **GRAPHITE-EXPANDED.20** `scenes/commit.json`, `back.json`, `refused.json`, ms after the event; full, in brackets calm.
  - `play.commit`; events `Committed`, `PiecePlaced`, `BlockJoined`: 0 both leaves open, 70; 0 a beam 3 px `#f3f1c2` runs from `commit.out` into the ring's middle, 70; 70 to 800 a burst: 900 marks leave the middle in curves of their turn's sense, radius r 76 to 245, each .2 s long, density falls by `exp(-t/260)`, over at 800; 60 to 1,000 one wave over 1,370 px lifts every line by up to 46 px (calm: none); 340, 500, 660 the pieces land, one at a time, each a hit that grows from ring to dot, 120 (calm: 120 all); 420 the tower rises, 200; 300 (80) the plume grows out of `timeline.now`, 300 (160); leaves shut at 900 (300). At rest at 1,400 (400). `uMark` and the burst are .72 strong while solving.
  - `play.back`; events `TurnedBack`, `Jumped`, `Redone`: the plume goes back into the line, 220; the hits lift to open rings and run back along the thread to their current, 300; a jump moves the open red ring along the line in 480.
  - `play.refused`; events `Refused`: the leaves give a little and stay shut, 300; the bar lies over the mouth 600; the notice opens.
  - events `LockSet`, `LockReleased`, `StripChanged`, `NextActivated`, `RouteSwitched`, `PreviewShown`, `PreviewDropped`, `PreviewStale`, `JobDone`, `ShadowShown`, `ShadowKept`, `GoalNamed`, `BranchOpened`, `BranchTaken`, `BranchDropped`, `LayerTouched`, `press`, `rest`: the move of their name; `PreviewShown` draws the three ways in 1,600 full, 200 calm, dashed; `PreviewDropped` takes them back from their end in 300; `PreviewStale` empties the tube.
- **GRAPHITE-EXPANDED.21** Rewards and stage.
  - `reward.piece`: its hit in the disc opens as three rings, r to 40, 900. `reward.block`: the six edges of the finished cell are drawn in Local, .121 s each, forty marks run together at its middle in 1,000, a sentence of one line stands at the foot for 2 s. Calm: its hits full at once.
  - `reward.orbit`; events `OrbitFinished`: its current runs into one still line from the source on, 1,400, its tower closes at the top, one wave. Calm: 320.
  - `reward.solve`; events `ColoursRestored`, `Solved`: after `solve.still` all 35 currents run into the ring and become still, 2,400, a burst of full force, then the ring uncoils to 35 columns, 1,600, and the record hangs on its thread.
  - `stage`: the ring alone with the pair, currents at three rounds in 7 s, force 1; bars and lists drawn back into their edges.
- **GRAPHITE-EXPANDED.22** Sizes. small `graphite-expanded.solve`: 960x600 with the ring at hub 36, disc 95, dial 99 to 116, towers 27 high, figure 54, two names in five; macros, script and hand in drawers. At text 1.5 the numbers at the currents go first, then every second name; rows 36. The flow is solved again after each change of size, once the edge is let go.

### The puzzle in this style

- **GRAPHITE-EXPANDED.23** The eight sticker colours `#ffb671 #aaa33e #8be29e #45b1b1 #77d5ff #9693ea #faabf2 #e37c85` on the ground of section 2, the darkest face keeps .77 of the light one, edge .6 px in its own colour at .8. Left out by the filter: grey with a little sepia, brightness .76, thin. They stand as a palette of this style's name in `data/design/palettes.json`; `style.json` holds only that name and how the filter leaves out (S5.15, since a style holds no colour of the puzzle [D01.49]); a palette that the person chose wins; nothing else of the style touches the puzzle's picture.

## 4. Must never happen

- A light or a mark that is not counted from the state; a tower or a number that disagrees with the rail's own figure.
- A current over an opening of the core, over words, or a layer that takes a press. The specks covering more than 2 ms GPU together with the rest of the window on the RTX 4070 laptop: over that, their share falls in steps of .7, and never the puzzle's frames.
- Red for anything but the thing in hand; a state that only red or only brightness tells.
- The stream solved on the window's thread, or a frame in which the layer shows a table that is half written.
- A word, key, order of focus or press area that differs from `plain`; a play that holds back the next commit or is not at rest at 1.4 s (rewards apart).
- A flash: no place of more than 2% of the window changes its light by more than .1 and back more than three times in a second.

## 5. Meets others

- Writes only `styles/graphite-expanded/`, its materials (`mount`, `exposure`, `flow`, `way`), `Model/Style/Flow.cs`, `Ui/Style/Layers/Flow.cs`, `Forms/graphite-expanded/`, `tests/K2StyleGE1Tests.cs` to `GE5Tests.cs`, bench pages, one line in the maker table of `StyleResolver.cs`, and the face order in `ChromeFonts.Face` for a style's `system:` name (shared with the styles that name a system face: GE2 writes it, the others use it).
- `exposure.gdshader` stands on S9's marks; S8 gives the layer's life; S7 the player.

## 6. Done when

1. `Flow` tests without a window: no way crosses land, all 140 reach the ring, same table for the same places, 250 ms at 1920x1080. Bench and `python tools/looklab/check.py` green; section 4's tests seen red once.
2. Real window with the walk of GRAPHITE's section 6 point 2, a dock dragged wider (currents find their new way), 60 commits in 30 s (no play queues).
3. Beside `gz1.html`: ring, currents, gate, stones, plumes at the same state; numbers O33 1,597 of 2,400, after a commit 1,600, agree in rail, ring and count.
4. Cost over `plain` at rest at most 1.0 ms GPU (specks included), .5 ms CPU; a play at most 2.0 ms for 1.4 s; pictures at most 96 MB.
5. Smooth as the page: `play.commit`, `room.change`, a grip drawn over five stops, `reward.orbit`: longest and 99th-percentile frame time no worse than the page's, none over 33.3 ms.

## 7. Cut into pieces

- GE1, the stream: GRAPHITE-EXPANDED.1
- GE2a, file, mounts, controls: GRAPHITE-EXPANDED.2, GRAPHITE-EXPANDED.3, GRAPHITE-EXPANDED.4, GRAPHITE-EXPANDED.23
- GE2b, lines, lists, sheets: GRAPHITE-EXPANDED.5, GRAPHITE-EXPANDED.6, GRAPHITE-EXPANDED.7
- GE2c, pages, signs, stones: GRAPHITE-EXPANDED.8, GRAPHITE-EXPANDED.9, GRAPHITE-EXPANDED.10
- GE3a, exposure and ring: GRAPHITE-EXPANDED.11, GRAPHITE-EXPANDED.12
- GE3b, time and charts: GRAPHITE-EXPANDED.13
- GE4, the currents: GRAPHITE-EXPANDED.14
- GE5a, steps, gate, dial: GRAPHITE-EXPANDED.15, GRAPHITE-EXPANDED.16
- GE5b, views, Jumble, practice: GRAPHITE-EXPANDED.17, GRAPHITE-EXPANDED.18
- GE5c, moves, plays, rewards, sizes: GRAPHITE-EXPANDED.19, GRAPHITE-EXPANDED.20, GRAPHITE-EXPANDED.21, GRAPHITE-EXPANDED.22

## 8. Not here

- Plans, signs, player, layer base, marks: S5 to S9. Sounds: SOUND. Words: P2 to P13. What the macro does to pieces is the engine's answer that the shelf already has; no style works it out.
- Contradictions: the macro figures of the first options page were called untidy and those of the cut star rings good: the stones here are the latter. The page draws all movement while solving at .72; [Q15.4] asks for quieter: calm leaves out the wave and the burst keeps 200 marks. The parts file puts the tools' signs and the rail on the side; the picture that passed has the tools in the bar, and `plans.json` follows it.
