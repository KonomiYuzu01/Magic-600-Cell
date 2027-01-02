# The style file, and how the window asks for its look

Status: proposal of 31 December 2026 for K2's art round. Its data is [k2-style-parts.json](k2-style-parts.json) (the *parts file*); `python tools/design/check_style_parts.py` checks it.
Six styles are built into the window (owner, [29 December](../../wiki/decisions/owner-decisions-2026-12-29-film-and-styles.md) and [31 December](../../wiki/decisions/owner-decisions-2026-12-31-styles.md)). The seventh, `plain`, is today's look and the fallback for everything.
Sizes and times here are worked out from the drawings and today's tokens. Nothing has been measured in the window. Clause numbers follow ADR-D01 with its revision 7, which is still being written.

| Style | Drawing | In hand | Materials (large pictures at 1920x1080) | Drawn while it moves |
| --- | --- | --- | --- | --- |
| `graphite` | g1 | the colour of the thing in hand | 8 (9 MB) | light from open holes |
| `graphite-expanded` | gz1 | vermilion | 8 (12 MB) | specks on the ways, marks in the tube |
| `graphite-bold` | gz3 | amber | 8 (67 MB) | the warm light of the step, the dial |
| `paper` | p1 | the colour of the thing in hand | 6 (12 MB) | the wash, when its value changes |
| `paper-expanded` | pz1 | vermilion | 9 (9 MB) | the tape, the knurled rim |
| `paper-bold` | pz2 | orange | 9 (15 MB) | water, falls, spray |

Each style is drawn in full: Solve at 1920x1080 and at 960x600, Solve with Jumble, Write, Research, Review and a sheet of the controls in their states. **The owner has not passed these stills yet**, and moving versions are being drawn; what follows is a plan, and no code is written from it before the owner's word.
The parts file has 137 entries: 34 parts of K0 and 103 details, controls, signs, scenes and layers. `graphite-bold` has a line for each, 46 of them by its rules and in no picture (`by_rule`). In the other five, 48 to 54 entries have a line, 23 to 33 say `drawn: <sheet>`, which means that a still shows them and nobody has put them into words,
and 55 to 64 say "to be designed"; `kin` then names the drawn part whose form they follow. 49 entries are in no still of these five, among them help, settings, the key map, the second window, the first page and all reward scenes but that of a finished orbit.

## 1. What a style file holds

One folder for each style, `tools/looklab/data/design/styles/<id>/`: `style.json`, `plans.json`, `icons.json` and `scenes/`. The build already copies the whole design folder.
Materials are shared text files in `styles/materials/*.gdshader`, loaded as text, as `U/TuningPanel.cs:439` does today, so Look Lab and the window read the same ones.

```json
{ "format": "magic600-style", "version": 1, "id": "paper-bold", "family": "paper", "scheme": "light",
  "inks":      { "ink.primary": "neutral.11", "accent.fill": {"L": 0.72, "C": 0.17, "h": 52} },
  "type":      { "title": {"face": "ui", "weight": 600}, "number": {"face": "ui", "weight": 400, "size": 1.6} },
  "metrics":   { "radius.control": 0.5, "radius.panel": 2, "edge": 3, "inset": 2 },
  "materials": { "slab": {"thickness": 11, "tone": "ground.body", "seed": 4} },
  "forms":     { "el.mount": {"kind": "vector", "make": "disc-mount", "material": "slab"}, "el.button": {"kind": "nine", "material": "slab"} },
  "moves":     { "mount.open": {"calm": 140, "full": 420, "ease": "enter"} },
  "plays":     { "Committed": "scenes/commit.json" },
  "layers":    { "below": ["backdrop", "tray"], "above": ["falls"] },
  "sounds":    "glass", "swaps": { "timeline": ["paper"] },
  "puzzle":    { "palette": "paper-bold", "left_out": { "thin": {"strength": 0.3, "width": 0.5, "grey": 0.8} }, "grow": 2.6 } }
```

- **Further names.** `fallback` names another style (default `plain`); `high` gives inks for high contrast; `corner` is cut, round or square; `lines` is true or false; `about` is free text. A style for both themes lists two families and schemes and may write a value as `{"dark": …, "light": …}`.
  `metrics` are in units of 4 px, one number or three (compact, default, comfortable). A form has `kind`, `make`, `material`, `states`, `with`. `tokens`, `steps` and `parts` stand in `plain` only.
- **Colours by meaning.** The names are the rows of the [colour table](../../architecture/1.0/design/colour-meanings.md) (`ground.read`, `ink.primary`, `mark.target`, `state.preview` and so on), not places. A value is a step of a ramp or an OkLCH
  colour. A style may move a hue within the table's distances; it never gives one meaning the colour of another.
  Where a preview, a lock, a refusal or error and the selection, or two classes of pieces, come closer than the table allows and closer than in `plain`, the style is told so and both take `plain`'s colour. Colours of the puzzle are not in a style.
- **Type.** Eight text roles: title, heading, label, value, number, hint, body, code. A style may choose face, weight (400 or 600, the two that have font files), spacing and, for title and number only, `size`, a factor. Label, value, hint, body and code keep today's sizes and line heights.
- **Spacing, corners, edges.** Density stays the user's (compact, default, comfortable). A style gives the inset, the width of the edge and the corner: cut, round or square.
- **Materials.** The parts file has a table for each style, 51 rows in all: what a material is, what lies on it, its inputs, whether it is baked (40) or live (11), the size it is baked at, the moves that touch it, its simple form, and its cost, which is "not measured" in every row.
  Every material takes the one light of its style. Three are shared: soft shadow, lit edge, grain. `python tools/design/check_style_parts.py --materials` prints the tables.
- **Forms.** Three kinds: a **nine-slice** picture baked for a size (lists, forms, fields, menus, sheets, most buttons); a **vector** outline worked out for a size (mounts, dial, steps, time line, tiles, rail); **code**, where the part draws marks itself with the style's inks
  (charts, key map, cap map). A form has states, named points and, where it is worth it, size steps (`rail`: line, block, ring, leaf).
- **Arrangement.** `plans.json`, section 3. **Motion, plays, scenes:** section 4.
- **Particles** are materials with a data texture: `flow.specks` (the ways are baked, one texel for each way and step), `hit`, `fall`. A style caps their number and gives the share that a slower machine keeps.
- **Icons.** One geometry for each command in each family, in two steps: the full form from 20 px, the simple one below. Six kinds of command have six colours. The shape alone must say it. Signs of mathematics (`icon.glyph`) keep one geometry in all styles.
- **Sounds.** The events of `sound-events.json` stay; a style names its instrument, a folder of sounds under the same cue names (`cue.twist`, `cue.lock`, `cue.orbit` and so on). A missing cue is silent.

## 2. How a part asks for its look

A part asks one interface and writes no colour, margin, corner, face or time of its own. This is K0's interface in short; on K0's branch it stands in `M/PartStyle.cs`, `U/PartControl.cs` (forms that draw) and `U/StyleLayers.cs`.

```csharp
interface IPartStyle {
  string Name { get; }
  IPartForm Form(string part);                // "steps", or a detail or control by its dotted id: "steps.setup", "el.button.main"
  Metrics Of(string part);                    // least and wanted size (first values: the parts file), inset, type for each text role
  Rgb Ink(string part, string role);          // role: a row of the colour table
  Move Move(string name);                     // ms, ease, form without motion; already chosen for solving or showing
  Play Play(in SolveEvent of);
}
interface IPartForm { PartOutline Outline(PartSize size); IReadOnlyList<PaneRect> Room(PartSize size); PartPoint Point(string name, PartSize size); }
interface IDrawnForm : IPartForm { void Draw(CanvasItem on, in PartLook look); }   // look: size, states, values from 0 to 1, time since the last change
```

- **States** are rest, hover, pressed, chosen, focus, disabled, waiting, wrong, locked, busy; several hold at once. The part says which hold, the form says how they look. A state never shows by colour alone.
- **The part owns its hit areas and its words.** A form may sink, tilt or light up inside its place. The area that takes the press never moves under the pointer.
- **What falls back to what:** the user's own tuning, then a swapped part's style, then the style, then `plain` in the colours of the same family. This holds for each single value. A detail without a form takes its `kin`'s, then `plain`'s.
  A missing value is reported once and never stops the window. Safe mode shows `plain`.
- **The user's tuning lies over the style as a difference file**, one for each style: the five knobs, own colours with the contrast check on saving, density and text size as today; new are motion (quiet, full, none), strength of grain, shadow and glow (0 to 1), and swaps.
  A swap takes one part's form from another style; only the few that a style lists under `swaps` are offered, since their points must fit. A reset of one value goes back to the style.
- **The second window** (ADR-D01.86) shows its one part in the same style, with a ground and a mount of its own, no upper layer and no play.
- **Changing the style** keeps the solve, the focus, the text in every field and the open tabs. It takes effect at the next frame; what is baked arrives in the frames after it, with `plain` in between.

## 3. The arrangement

A floor plan is a tree of K0's seats for a style, a room and Jumble on or off. A leaf has a seat, its size step and its parts (tabs, when there are several). A box is a row or a column with shares of 100.
The parts file has 30 plans, five for each style, all read from the stills. Beside each tree stand the places that the still shows, in pixels (`drawn`); the check refuses a plan whose seat lies more than 2.5% of the width or 3% of the height away from them.

| Style | Solve | With Jumble | Write and Research | Review |
| --- | --- | --- | --- | --- |
| `graphite` | orbits left; views over the macros; steps over the dial; tools right; time line | Global left, the plate of 60 places round Local, repairs right | pair and lists left, page, console or examples right | the end left, a ring of finished orbits round the pair, files right |
| `graphite-expanded` | views over the time line left; macros, ring of orbits with the dial in it, steps right; tools in the bar | as above, gauges over the wheel | the pair over the console, page, files right | as above |
| `graphite-bold` | the pit of orbits round Global; Local and the third view over the macros; steps over the dial | gauges as a line; Global over the map of caps, dial, repairs | lists left, page, the pair over the console | the pair, the whole history as stairs, the end below |
| `paper` | orbits over macros; views over script and console; steps over the dial; side tabs | Global over the map of caps, dial, repairs | pair over lists, page, console | history on top, then as `graphite` |
| `paper-expanded` | as `paper`, with a row of plates below the script; the tape is the time line and runs round the dial | macro over the map of caps; Global, dial, repairs | lists, page, the pair over the console | files, the pair over the orbits, the end |
| `paper-bold` | the leaf of orbits, views over macros, one disc: history in its rim, steps, dial in the middle | gauges, Global over the heights, wheel, repairs | lists, page, the pair in the disc over the console | files, the leaf over the end, the pair in the disc |

**How a plan gives way.** Each plan has an ordered list `gives`. The words that go first (labels, numbers of the orbits, the filter's sentence) are size steps inside a form and not in the list. Then the script goes into a drawer, the tools into a menu (never in `paper-bold`), the macros into a drawer.
The two views, the band and the key row never give way, nor do the steps with Commit. When the list is used up, a small plan takes over. In Solve each style has its own (`<style>.solve`), read from its still at 960x600; `jumble` and `page` are shared, and no still shows them.
The window takes the first arrangement that fits, and changes it only when a drag of the edge has ended. 40% of the width and height stay with the main seat. Worked out from the least sizes in `shapes`,
at 1920x1080 and 1280x720 every plan stands whole. At 960x600 Solve takes the style's own small plan, the other rooms stand whole, and with Jumble `graphite` and `paper-bold` take `jumble` while `paper-expanded` closes macros, tools and map. With text 1.5 at 1280x720 Solve and Jumble take their small plans and Review closes a side seat;
`graphite-expanded` and `graphite-bold` take `page` in the other rooms, `paper-bold` in Review. With text 1.5 at 960x600 the orbits, the macros and the side seats close where they must.
`--table` prints every case. No view in Solve is narrower than 210 or lower than 249 pixels in these windows; with Jumble the limits are 200 and 183. The check also lays every plan out by K0's rules of today, with and without a third view: no two views overlap, nothing covers one, and without a third view no seat is under its least size.
**Focus** keeps only the pair (ADR-D01.36), so the views take every seat. `graphite-bold` has a small plan `graphite-bold.focus`, because its Global stands in the ring of orbits; no still shows it.

## 4. Motion, plays and scenes

- **Moves** have names; no part has a time of its own. The parts file lists 48: the 28 of today's table and 20 new ones: `control.hover`, `.press`, `.refuse`; `tab.change`, `mount.open`, `room.change`, `part.grow`, `light.pass`, `stop.turn`; `shadow.show`, `.keep`, `.drop`;
  `goal.name`; `branch.open`, `.take`, `.drop`; `layer.touch`, `stencil.stop`, `timeline.scroll`, `play.run`. Each has a time for solving (*calm*), one for showing (*full*), an ease and a form without motion.
- **Limits.** A key answers within 60 ms. A panel takes 140 ms by hand and nothing by keyboard. No ease goes beyond its end. Views and their openings do not change size during a move: they jump, and the ground closes over the change.
- **Calm and full.** While solving, a commit plays its shortest form: the key, the new mark on the time line, the orbit's level. The full form runs in the showing scene and, if the user wants, for finished orbits. A new sticker material appears only in the showing scene.
- **A play listens to the one stream of events** (`M/SolveEvents.cs`): Committed starts it; PiecePlaced, BlockJoined, OrbitFinished, ColoursRestored and Solved join it; Redone, TurnedBack and Jumped have a play of their own; Refused has its own. K0's new kinds
  (ShadowShown, ShadowKept, GoalNamed, BranchOpened, BranchTaken, BranchDropped, LayerTouched) start moves only. The press itself moves the key and nothing else, because the engine commits before anything is played.
- **A play is data:** a list of cues, each with a time after Committed, a part, a named point, a move and a length. Particles end by 0.9 s and all is at rest by 1.4 s. The next Committed cuts a play to its end, so quick commits never queue. Words and numbers are right from the first frame, and only the picture of a counter turns.
- **Reward scenes:** first piece, first block, orbit, colours home, whole solve: five for each style, each a scene of its own that knows only the places and points it is given. It lies in the layers, takes no press, and the next act ends it.
- **Reduced motion** shows the end of each move at once and marks the changed place for one second. A play then has no particles and no wave.

**Named points.** K0's: `dial` cap, place.0 to 59, grip; `timeline` now, step, goal, fork, handle; `steps` step.0 to 6 and out, `steps.bracket` start, end, loose; `commit` in, out; `shelf.tile` body, turn, socket. Added: `stops` hub, grip, stop, out; `rail` cell.0 to 34; `global` and `local` centre, edge, piece;
`tools` tool.0 to 11; `source` line.live; `console` line.last; `el.mount` in, out, title. A layer finds everything by such points: it knows no place in the window.

### The file of a play

One file for each scene, `styles/<id>/scenes/<name>.json`, in every style the same eight: `commit`, `back`, `refused`, `reward-piece`, `reward-block`, `reward-orbit`, `reward-solve` and `stage`.
`M/Style/PlayFile.cs` reads it and `tools/design/check_plays.py` checks it without a build; both take it whole or refuse it whole. A play that is refused is said once, and the play of the style that is fallen back to runs in its place, at last that of `plain`.

```json
{ "format": "magic600-style-play", "version": 1,
  "calm": [ {"at": 0, "part": "commit", "point": "in", "move": "control.press", "ms": 60, "for": []} ],
  "full": [ {"at": 300, "part": "rail", "point": "cell.n", "move": "reward.mark", "ms": 860, "for": ["PiecePlaced", "BlockJoined"], "spread": {"step": 160, "order": "order", "cap": 5}} ] }
```

| Field of a cue | Meaning |
| --- | --- |
| `at`, `ms` | when it begins after the event, and how long it lasts, in milliseconds by the clock. With reduced motion the calm cues stand at their end at once, without particles |
| `part`, `point` | the place, by its name. `cell.n` is the cell that the event is about. No part that is a word or a number, and not `el.mount` title; the counter of `steps.facts` alone may turn, below |
| `move` | one of the 48 moves: its ease and its form without motion. A swing or a bounce belongs to the form, since no ease goes beyond its end |
| `for` | only with one of these events; empty: always |
| `to` | part and point where it goes, for what travels |
| `spread` | several things begin one after the other: `step` ms apart, in the `order` left, right, in, out, stalk-to-tip or order (as they came); from the `cap`-th on together. All end within `ms` |
| `repeat` | the move runs `count` times, `step` ms apart (without it evenly), within `ms`. A cue has a spread or a repeat, not both |
| `burst` | particles and spray. A light that passes (`light.pass`) is none |
| `step` | 1 or 2, in `reward-solve` alone: the second step begins when the first has ended, and `at` counts from there |

`after`, beside `calm` and `full`, names a move whose time passes first: `solve.still` before the end of a solve.

- **Limits.** At most 40 cues. A play ends by 1,400, its particles by 900. A reward ends by 2,400, each step of `reward-solve` has its own 2,400, and `reward-orbit` in full ends by 5,000. The puzzle's own growing and going back (`part.grow` at `piece` of Global or Local) runs in the core and has up to 5,000.
  `stage`, the change into the showing scene, is a change of room and no play: only `room.change`, up to 1,900, and no event starts it.
- **A counter** turns its picture from the old number to the new one: a cue on `steps.facts` with `strip.change`, in `commit` alone, for at most 300. Its value is the new one from the first frame, for the walk and for every reader; no number in between is ever shown;
  another act while it turns, or waits to, sets the newest number at once; with reduced motion it does not turn. `TurningCount` in `Player.cs` keeps this for the part. Every other word and number stands still.
- **What an event starts** stands in `plays` of `style.json`: `"Committed": "scenes/commit.json"`, or one move alone: `"LockSet": {"part": "locks", "point": "layer.0", "move": "lock.set"}`. The three events of a preview start one move and never a play, and only what was earned starts a reward.
  A style without a `style.json` keeps its `moves.json` and `plays.json` beside its scenes until that file takes them in and they go.
- **The player** (`U/Style/Plays/Player.cs`). Committed, Redone, TurnedBack, Jumped and Refused end what runs and start their play. PiecePlaced and BlockJoined of the same revision bring their cues into it. A reward begins when that play has ended, and an action has one reward: the greatest that it earned.
  Every other event starts its one move beside what runs. A new preview, another room, style or solve, and a press on a part that plays put everything at its end in the same frame. Nothing queues.
- **A part that plays** is `IPlayed`: it is told its cues when they begin, when to draw again and when it is at rest, and it reads the share of each cue while it draws. Who has no cue is told nothing, and while nothing plays no frame is asked for.
- **The counter** (`U/Style/Plays/PlayTimes.cs`) notes for each picture of a play when it was handed to the screen, with the play, its event, the time since that event and where the play stood. The program counts when it is started with `launch.py … --play-times`, the bench on its page `plays=1`, and `tools/looklab/play_times.py` reads both files and sets them beside a page's.
  It writes only when nothing has played for half a second. Its time is the machine's counter (`shown_qpc`), by which PresentMon's list can be joined; when the screen itself showed the picture is only in that list.
- **The window's own moves** (`U/FrameMoves.cs`, `U/Style/Plays/PlayerMoves.cs`) go by the same player and clock, with the times in `moves`: `panel.open`, `panel.close`, `dock.open` for a drawer and for what opens over the window, `tab.change`, `room.change`. What opens is open, and takes presses, before its move begins; the ground over it goes away. Over a view it lies only where a drawer itself stands. The time begins once the picture of the layout has been shown, so a long layout takes nothing of the move.
  A press turns a move round from where it is; a press elsewhere ends it in the next picture; by keyboard a panel, a drawer and a tab stand at once. A time of 0 is no move. A style that draws such a move itself asks `Plays.Glide`.
- **How much moves** is the setting `Movements`: `While solving: quiet` (the calm forms, and the full ones in the showing scene), `Full` (the full ones everywhere), `None` (reduced motion, the same setting as its switch). With `None` each play stands at its last picture at once, and an edge marks each place that it names for one second.
- **When a reward plays**: the switch of its occasion is on, and of the pieces and the blocks it is the first of the solve (`Firsts`). Where the host has not said what was earned before, nothing plays.
- **`cell.n` and `cell.7`** are places that the part itself knows (`IPointed`): the rail gives the cell of the orbit in work, and that of orbit 7. Where it has none the cue has no place.

## 5. Wanted changes of K0

K0 has taken the eight changes K0-a to K0-h that this section asked for. The plans keep to its rules as they stand, so nothing below holds it up; `open` in the parts file has each point with the styles that it concerns, and each plan names under `beside` what its still has elsewhere.

| Point | What the stills show and K0 cannot say | Smallest change |
| --- | --- | --- |
| `third` | the third view has a place of its own (all six); K0 gives it half of the pair or page, so a narrow page falls under its least size, and a pair standing in a page is covered | the plan's key `third`: seat, side, share. Until then no pair stands in a page |
| `band` | the band has a line of its own (all six); K0 lays it over the views, and with Jumble over the gauges beside them | shape `row` takes room, `line` lies over the views; needs a word in ADR-D01.85 |
| `together` | parts of one seat stand at once: script beside console, repairs over slider and Commit | taken: `together` in a leaf names the parts that share the front |
| `seat.two` | with Jumble the rail is a quiet card while the gauges stand elsewhere (all but `graphite-bold`) | taken: two leaves for `over`, as `views` has |
| `around` | the gauges stand round a dial that holds Local (`graphite`, `paper-bold`) | the fault "covers" asks only whether the form leaves the opening free |
| `functions` | a list of functions in Write (all six) | taken: the part `functions`, with the console or with the files as each still has it |
| `focus` | the ring of `graphite-bold` stays round Global | look for the small plan `<style>.focus` |
| `pair` | Global or Local is missing in Review (all six) and Research (`paper-expanded`, `paper-bold`) | none: the plans place both; where is the owner's word |
| `curve`, `key` | panes fit along a circle; the last key of a page stands outside it (`paper-bold`) | none: the wheel is as wide as its column, the key stands in the page |

Its test `K2SkeletonTests` expects 25 plans, skips `graphite-bold`, and wants a third view in every window but the smallest. There are 30 now, and `graphite-bold` drops the third view first, below 1280x720 (`third.from`).
One fact limits all six: the core's picture lies in a layer of its own **beneath** the transparent window. No shader of a style can read it, so glass, water and tape over a view can blend over the puzzle but not bend, blur or light it.

## 6. Present code that must change

Read at `claude/k2-b` `e68c01f1c`; `U/` is `tools/looklab/app/Chrome/Ui`, `M/` its `Model`, `S/` `renderer/shell/project`.

| Code | Change |
| --- | --- |
| `M/Tokens.cs:256` ThemeFamily, `:360` TokenSet | stay as the source of `plain`; a style is read beside them and answers in front of them |
| `U/ChromeTheme.cs:56` Build | takes its boxes from the style's nine-slices; flat boxes remain for `plain` |
| `U/ChromeFrame.cs:1193` Build, `:1835` GroundMask | K0-e, K0-g, K0-h; K0 closes this file, so only the integrator edits it |
| `M/Gallery.cs:16` MotionTable, `U/ChromeFrame.cs:382` PanelMotion | calm and full times; the table takes a style's differences |
| `M/Appearance.cs:43` | holds the style's id, swaps, motion and the three strengths; own colours are kept for each style |
| `U/ChromeIcons.cs:11`, `S/SoundEvents.cs:20` | geometry in place of a font's glyph; the instrument of the style |
| 47 files with 230 theme overrides, 32 files that draw themselves (`U/`, `S/`) | ask the interface; they are converted with their packages (wave 3) |

**Order of steps.** The window works after each one, and until the first style is chosen it looks as it does today: K0; the reader with `plain` (S1); the theme's boxes through the resolver, with a picture of each control before and after (S4); layers, moves and plays, empty in `plain` (S7, S8);
the old parts ask for form, ink and size as their packages merge; one style after another, `graphite` and `paper` first, each offered once it passes section 7; the chooser and tuning; last a check that refuses a colour, margin, corner or time written in a panel.

## 7. Budget and tests

- **Budget of a style**, over `plain`, at 1920x1080 at rest on the RTX 4070 laptop: at most 1.0 ms of GPU time and 0.5 ms of CPU time a frame. Nothing is redrawn at rest that does not move.
  A split to start from, not measured: ground 0.2 ms, parts 0.4 ms, live layers 0.4 ms. A play may use 2.0 ms for its 1.4 s. Baked pictures at most 96 MB for each style at that size; a full-window picture takes 8 MB. By its picture sizes `graphite-bold` needs 67 MB there and 118 MB at 2560x1440, so its light baker (GB1) is tried first of all.
- The window draws every frame, so rest must be cheap in itself: full-window materials are baked once and shown as pictures; a live layer covers only what moves; a form is drawn again only when its state, value or size changes.
- **How a change is tested:**
  1. *Data*: the style reads; every meaning has a colour that keeps the colour table's contrast and distances; every move, part and point exists; the plans fit. No window.
  2. *Bench*: a page in Look Lab shows every part in all its states, at three sizes, text 1 and 1.5, in one style, beside its drawing. Its pictures are compared with the last accepted ones.
  3. *Window*: hit areas are the same in all styles; two seconds at rest redraw nothing but the live layers; a style is changed during a solve without losing focus or text; reduced motion; safe mode; keyboard only.
  4. *Cost*: PresentMon and Godot's own GPU time of the viewport, style against `plain`, at rest and during a play, on the owner's machine. No other run counts as this evidence.

## 8. What the builders make first

One row is one builder and one read. `U/`, `M/` and `D/` (`tools/looklab/data/design`) as above; `F/` is `U/Style/Forms/`, `G/` is `D/styles/materials/`. Each row brings its test `tools/looklab/tests/K2Style<id>Tests.cs`, and what can be seen gets a page on the bench. A row changes no file of another row;
the integrator joins them where K0 has closed a file. S1, S2, S6 and GE1 can start side by side; S5, S7 and S8 need K0 merged, S3 and S4 need S1 and S2. Everything waits for the owner's word on the stills.

| Shared by all six | Files | Done when |
| --- | --- | --- |
| **S1** reader of styles, resolver with its fallback, `plain` as data | `M/Style/StyleFile.cs`, `StyleResolver.cs`; `D/styles/plain/style.json` | every ink, size and move of today comes out of it unchanged; a broken file leaves `plain` |
| **S2** baker: a shader becomes a picture for a size and state; counts its pictures and MB | `U/Style/Materials/Baker.cs`; `G/common.gdshaderinc`, `shade.gdshader`, `edge.gdshader` | nothing is baked twice; another size frees the old picture |
| **S3** bench: every part in ten states, three sizes, text 1 and 1.5, beside its drawing; frame times | `U/Style/Bench/` | it shows `plain` and writes the first measured cost of S2 |
| **S4** controls by nine-slices: `el.*`, fields, rows, menus, tips, sheets | `F/Controls.cs`; `U/ChromeTheme.cs` (through the integrator) | `plain` looks as before, picture by picture |
| **S5** plans as files: written from the parts file, never by hand | `tools/design/style_plans.py`; `D/styles/<id>/plans.json` | K0's reader takes all six; the check compares both |
| **S6** signs: one geometry for each command in each family, full and simple; `icon.glyph` | `U/Style/Icons/`; `D/styles/<id>/icons.json` | each is told apart in one ink at 16 px |
| **S7** player of plays: cues by time, cut by the next act; calm, full, reduced | `M/Style/PlayFile.cs`, `U/Style/Plays/Player.cs` | a play of `plain` data ends at 1.4 s and never queues |
| **S8** base of the layers: baked ground, live rectangles, openings left free | `U/Style/Layers/LayerBase.cs` | at rest an empty layer draws nothing |
| **S9** many small marks in one draw: pins, specks, cells, hits | `U/Style/Materials/Marks.cs`, `G/marks.gdshader` | 3,000 marks in one draw, measured on the bench |

| Then each style | Files | Needs |
| --- | --- | --- |
| **G1** `graphite`: inks and type; block, wells, keys, mounts | `D/styles/graphite/style.json`, `G/graphite.gdshader`, `F/graphite/Mounts.cs` | S1 to S4 |
| **G2** holes and pins: rail, time line, lamps | `G/graphite.pin.gdshader`, `F/graphite/PinBoard.cs` | G1, S9 |
| **G3** turned plate and dish: dial, 60 places, ring of Review | `G/graphite.turned.gdshader`, `F/graphite/Plate.cs` | G1 |
| **G4** steps, Commit, light from open holes, play | `G/graphite.light.gdshader`, `F/graphite/Steps.cs`, `D/styles/graphite/scenes/` | G2, S7 |
| **GE1** `graphite-expanded`: the ways of the 35 currents, a model without a window | `M/Style/Flow.cs` | nothing |
| **GE2** inks and type; mounts, stones of the macros, controls | `D/styles/graphite-expanded/style.json`, `G/mount.gdshader`, `F/graphite-expanded/Mounts.cs`, `Stones.cs` | S1 to S4 |
| **GE3** exposure: ring and towers, dial, time line, charts | `G/exposure.gdshader`, `F/graphite-expanded/Ring.cs`, `Charts.cs` | GE2, S9 |
| **GE4** bed and specks between the parts | `G/flow.gdshader`, `U/Style/Layers/Flow.cs` | GE1, S8, S9 |
| **GE5** steps, tube, gate, play | `G/way.gdshader`, `F/graphite-expanded/Steps.cs`, `D/styles/graphite-expanded/scenes/` | GE2, GE4, S7 |
| **GB1** `graphite-bold`: light baker for bodies with depth | `U/Style/Materials/LightBaker.cs`, `G/bodies.gdshader` | S2 |
| **GB2** bodies: pit with the ring of orbits, frames, panels | `M/Style/Bodies.cs`, `F/graphite-bold/Pit.cs`, `Frames.cs` | GB1 |
| **GB3** inks and type; layers and ceramic of the controls, tracks of the macros | `D/styles/graphite-bold/style.json`, `F/graphite-bold/Controls.cs`, `Tracks.cs` | S1 to S4 |
| **GB4** dial with its vernier | `G/dial.gdshader`, `F/graphite-bold/Dial.cs` | GB1 |
| **GB5** steps, terraces of the time line, the light that goes down, play | `F/graphite-bold/Steps.cs`, `Terraces.cs`, `D/styles/graphite-bold/scenes/` | GB2, S7 |
| **PA1** `paper`: inks and type; sheet, folds, openings, tabs, cards | `D/styles/paper/style.json`, `G/paper.gdshader`, `F/paper/Sheets.cs` | S1 to S4 |
| **PA2** wash: rail, progress, Commit | `G/paper.wash.gdshader`, `F/paper/Wash.cs` | PA1 |
| **PA3** folded strips: steps and time line, play | `F/paper/Strip.cs`, `D/styles/paper/scenes/` | PA2, S7 |
| **PA4** volvelle: dial, 60 tongues | `F/paper/Volvelle.cs` | PA2 |
| **PE1** `paper-expanded`: inks and type; deck, windows, print, titles | `D/styles/paper-expanded/style.json`, `G/metal.gdshader`, `F/paper-expanded/Windows.cs` | S1 to S4 |
| **PE2** keys, counters, plates, Commit | `G/plastic.gdshader`, `F/paper-expanded/Keys.cs` | PE1 |
| **PE3** wheels: dial, rollers of the third view | `G/metal.turned.gdshader`, `F/paper-expanded/Wheels.cs` | PE1 |
| **PE4** tape: time line, round the dial, in the air, play | `G/tape.gdshader`, `U/Style/Layers/Tape.cs`, `F/paper-expanded/TimeLine.cs`, `D/styles/paper-expanded/scenes/` | PE3, S7, S8 |
| **PE5** reels and meters: macros, orbits, gauges | `G/tape.pack.gdshader`, `F/paper-expanded/Reels.cs`, `Meters.cs` | PE1 |
| **PB1** `paper-bold`: inks and type; land, slabs, slanted opening, controls | `D/styles/paper-bold/style.json`, `G/glass.gdshader`, `F/paper-bold/Slabs.cs` | S1 to S4, S8 |
| **PB2** disc: history in its rim, steps as links | `G/satin.gdshader`, `F/paper-bold/Disc.cs` | PB1 |
| **PB3** leaf of orbits | `G/leaf.gdshader`, `F/paper-bold/Leaf.cs` | PB1 |
| **PB4** water, falls, drops | `G/water.gdshader`, `U/Style/Layers/Water.cs` | S2, S8 |
| **PB5** hub of the dial, tubes of the macros | `G/rod.gdshader`, `F/paper-bold/Hub.cs`, `Tubes.cs` | PB2, PB4 |
| **PB6** gate, spray, light line, play | `G/spray.gdshader`, `F/paper-bold/Gate.cs`, `U/Style/Layers/Spray.cs`, `D/styles/paper-bold/scenes/` | PB2, PB4, S7 |

- **Order.** S1, S2 and S3 first, since they give the first measured numbers; with them GB1, GE1 and PB4 as trials, since their cost can change the drawing. Then S4 to S9, then `graphite` and `paper`, then the four others side by side.
- **What the look needs from the rebuild of the window:** part ids and seats; the events of a play; the sticker states shadow, touched layer and just moved; a macro's turns as data. Old parts are converted once their package has merged; `lane` in the parts file groups them:
  L1 controls, sheets, bar, band, key row; L2 steps, preview, Commit; L3 rail, map, time line, tools; L4 views, rings, Jumble; L5 piece, locks, shelf; L6 notebook, claim, help, settings, end.
- Sounds, the reward scenes and the 49 entries without a still are not in the list: they wait for drawings.

## 9. Proposed amendments

Revision 7 of ADR-D01 has taken the clauses that stood here (.10, .44, .47, .49, .50, .53, .55, .56, .77, .85). The stills ask for one more, after the owner's word:

- **D01.85**, on the band: "A style may give the band a line of its own above the pair; the line is there also when it is empty, so the views never move." Today's text lays it over the upper edge of the pair.

## 10. The signs: `D/styles/<id>/icons.json`

A sign is strokes on a square grid: no font, no picture and no colour of its own. The reader is `M/Style/SignFile.cs`, `SignPress.cs` turns strokes into cover, and `U/Style/Icons/Signs.cs` draws them. `D/icons.json` holds the label of every meaning (at most 12 characters).

| Field | Value | Meaning |
| --- | --- | --- |
| `format`, `version`, `id` | `magic600-style-icons`, 1, the name of the folder | needed in every file |
| `grid`, `simpleGrid` | 24 and 16 in the three families | the square of `full` and that of `simple` |
| `pen`, `simplePen` | 1.5 and 1.25 in `plain` | the width of a stroke, in units of its own grid |
| `ends` | `butt`, `square`, `round` | how an open stroke ends |
| `corner` | `miter`, `bevel`, `round` | how two strokes meet |
| `signs` | meaning to sign | each with `kind`, `full`, `simple` and, where it has a partner, `mirror` |

- **`full` and `simple`.** From 20 pixels on a sign is drawn in full, below that the simple drawing. Coordinates of `full` are halves, those of `simple` whole units, and nothing painted leaves the grid, half the pen included.
- **`kind`**: `history` (round), `library` (box), `script` (sheet), `look` (field of an eye), `preview` (frame of corners), `protect` (shield), `sign` (error, warning, notice, done), `glyph` (mathematics), or null. The shape of the ground tells the kind, and its colour only repeats it. The five `layer.*` signs are of the kind `look` and stand on a line in place of the field. `history.undo`, `history.redo` and `history.roll` are of the kind `history` and stand on a short line in place of the round, which at 18 pixels was stronger than their arrow.
- **Inks**: `ink`, `second`, `part`, `ground`. The program gives each its colour from the theme and the kind.
- **Strokes**, one after the other; y points down, and angles are degrees clockwise from the right:

| `op` | Fields | What it does |
| --- | --- | --- |
| `move` | `x`, `y`, `ink`, `pen`? | ends the open way and begins one |
| `line` | `x`, `y`, `ink` | goes on in a straight line |
| `arc` | `cx`, `cy`, `r`, `a0`, `a1`, `ink`, `pen`? | goes on where the way ends at its beginning, otherwise begins a new way; at most 360 degrees |
| `close` | `ink` | closes the way and strokes it |
| `fill` | `ink` | closes the way and fills it, without a stroke |
| `dot` | `x`, `y`, `r`, `ink` | a filled round |

- **What a style leaves out.** Only `plain` says everything. Any other file may hold only the signs or the numbers that differ; the rest comes from the style that it falls back to (`fallback` in `style.json`), and at last from `plain`. `pen`, `ends` and `corner` come from the first style that says them, so a style can change the pen of all signs in one line.
- **Faults.** A file is at most 1 MB and is taken whole or refused whole. A refused file leaves its family's signs, and the log names the file and the fault once. A meaning that nobody has drawn shows its label, never an empty square, and the log names it once.
- **States** are not in the file: the ground comes forward under the pointer, a press moves the sign down by 1 pixel, a disabled sign keeps its outline alone, and a busy one has a lamp that moves. The lamp is full, open, half or crossed, for on, off, waits and failed.
- **Mathematics** (`glyph`) has the same strokes in every style.
- **Size in a key.** A sign that stands alone among the tools grows with its key in any style but `plain` (`SignBook.InKey`): 16 on a key of 24, 18 on 28, 22 on 38. The key does not grow with it.
- **Making and checking.** The three families are made by `tools/design/signs/build_signs.py` from the strokes beside it: change a stroke there, run it with `--write`, then run `tools/design/check_signs.py`. It looks for missing meanings, strokes outside the grid, two signs of a style that differ in less than 12 % of their points in one ink at 12 or 16 pixels, broken mirrors, and a file that is not what the scripts make. `tools/looklab/lane_k2_signs.py` takes pictures of all signs on the program's buttons.
