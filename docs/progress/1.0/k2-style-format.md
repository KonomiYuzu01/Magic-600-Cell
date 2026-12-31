# The style file, and how the window asks for its look

Status: proposal of 31 December 2026 for K2's art round. Its data is [k2-style-parts.json](k2-style-parts.json) (the *parts file*); `python tools/design/check_style_parts.py` checks it.
Six styles are built into the window (owner, [29 December](../../wiki/decisions/owner-decisions-2026-12-29-film-and-styles.md) and [31 December](../../wiki/decisions/owner-decisions-2026-12-31-styles.md)). The seventh, `plain`, is today's look and the fallback for everything.
Sizes and times here are worked out from the drawings and today's tokens. Nothing has been measured in the window. Clause numbers follow ADR-D01 with its revision 7, which is still being written.

| Style | Drawing | Arrangement | In hand |
| --- | --- | --- | --- |
| `graphite` | graphite-1 | drawn | the colour of the thing in hand |
| `graphite-expanded` | gz1, final | drawn | vermilion |
| `graphite-bold` | gz3 | **waits for the drawing** | amber |
| `paper` | paper-1 | drawn | the colour of the thing in hand |
| `paper-expanded` | pz1 | drawn; geometry and materials become more exact in the same layout | vermilion |
| `paper-bold` | pz2 | drawn; geometry and materials become more exact in the same layout | orange |

The parts file has 136 entries: 27 parts of K0, 6 wanted ones and 103 details, controls, signs, scenes and layers. The five drawn styles show 48 to 54 entries each; 77 entries are in no drawing.
Such an entry says "to be designed", and `kin` names the drawn part whose form it follows. The drawings show the room Solve at one size only.

## 1. What a style file holds

One folder for each style, `tools/looklab/data/design/styles/<id>/`: `style.json`, `plans.json`, `icons.json` and `scenes/`. The build already copies the whole design folder.
Materials are shared text files in `styles/materials/*.gdshader`, loaded as text, as `U/TuningPanel.cs:439` does today, so Look Lab and the window read the same ones.

```json
{ "format": "magic600-style", "version": 1, "id": "paper-bold", "family": "paper", "scheme": "light",
  "inks":      { "ink.primary": "neutral.11", "accent.fill": {"L": 0.72, "C": 0.17, "h": 52} },
  "type":      { "title": {"face": "ui", "weight": 600}, "number": {"face": "ui", "weight": 300, "size": 1.6} },
  "metrics":   { "radius.control": 0.5, "radius.panel": 2, "edge": 3, "inset": 2 },
  "materials": { "slab": {"thickness": 11, "tone": "ground.body", "seed": 4} },
  "forms":     { "el.mount": {"kind": "vector", "make": "disc-mount", "material": "slab"}, "el.button": {"kind": "nine", "material": "slab"} },
  "moves":     { "mount.open": {"calm": 140, "full": 420, "ease": "enter"} },
  "plays":     { "Committed": "scenes/commit.json" },
  "layers":    { "below": ["backdrop", "tray"], "above": ["falls"] },
  "sounds":    "glass", "swaps": { "timeline": ["paper"] } }
```

- **Colours by meaning.** The names are the rows of the [colour table](../../architecture/1.0/design/colour-meanings.md) (`ground.read`, `ink.primary`, `mark.target`, `state.preview` and so on), not places. A value is a step of a ramp or an OkLCH
  colour. A style may move a hue within the table's distances; it never gives one meaning the colour of another. Colours of the puzzle are not in a style.
- **Type.** Eight text roles: title, heading, label, value, number, hint, body, code. A style may choose face, weight, spacing and a factor for title and number. Label, value, hint, body and code keep today's sizes and line heights.
- **Spacing, corners, edges.** Density stays the user's (compact, default, comfortable). A style gives the inset, the width of the edge and the corner: cut, round or square.
- **Materials.** 32 are listed in the parts file, each with function, inputs and when it is worked out: 22 are baked once or once for a size, 10 are live. Every material takes the one light of its style. Three are shared: soft shadow, lit edge, grain.
- **Forms.** Three kinds: a **nine-slice** picture baked for a size (lists, forms, fields, menus, sheets, most buttons); a **vector** outline worked out for a size (mounts, dial, steps, time line, tiles, rail); **code**, where the part draws marks itself with the style's inks
  (charts, key map, cap map). A form has states, named points and, where it is worth it, size steps (`rail`: line, block, ring, leaf).
- **Arrangement.** `plans.json`, section 3. **Motion, plays, scenes:** section 4.
- **Particles** are materials with a data texture: `flow.specks` (the ways are baked, one texel for each way and step), `hit`, `fall`. A style caps their number and gives the share that a slower machine keeps.
- **Icons.** One geometry for each command in each family, in two steps: the full form from 20 px, the simple one below. Six kinds of command have six colours. The shape alone must say it. Signs of mathematics (`icon.glyph`) keep one geometry in all styles.
- **Sounds.** The events of `sound-events.json` stay; a style names its instrument, a folder of sounds under the same cue names (`cue.twist`, `cue.lock`, `cue.orbit` and so on). A missing cue is silent.

## 2. How a part asks for its look

A part asks one interface and writes no colour, margin, corner, face or time of its own. K0 has the interface; the wanted changes of section 5 are marked K0-a to K0-h.

```csharp
interface IPartStyle {
  PartForm Form(string part);                 // "steps", or a detail or control by its dotted id: "steps.setup", "el.button.main"
  Metrics Of(string part);                    // least and wanted size (first values: the parts file), inset, type for each text role
  Color Ink(string part, string role);        // role: a row of the colour table
  Move Move(string name);                     // ms, ease, form without motion; already chosen for solving or showing
  Play Play(in SolveEvent of);                // K0-f
}
interface PartForm {                          // K0-b
  Shape Outline(Vector2 size); Rect2[] Room(Vector2 size); Vector2 Point(string name, Vector2 size);
  void Draw(CanvasItem on, in PartLook look); // look: size, states, values from 0 to 1, time since the last change of state
}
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
The parts file has 30 plans: 5 are drawn (Solve), 20 are **proposed** because no drawing shows them, and the 5 of `graphite-bold` wait for the drawing and fall back to `plain`.

| Style, room Solve | Left | Middle | Right | Along the edge |
| --- | --- | --- | --- | --- |
| `graphite`, `paper` | orbits as a block, macros below | views, script of the macro below | steps with Commit, dial below | tools at the right, time line at the foot |
| `graphite-expanded` | views, time line, script | | macros on top; the ring of orbits with the dial in it; steps | tools in the top bar |
| `paper-expanded` | orbits, macros | views, script, plates of the tools | steps with Commit on top, large dial | the tape at the foot is the time line |
| `paper-bold` | the leaf of orbits | views, macros, script | one disc: time line in its rim, steps, dial in the middle | tools along the foot |

**How a plan gives way.** Each plan has an ordered list `gives`: the script goes into a drawer first, then the tools into a menu, the ring or leaf into its narrow form, the macros into a drawer. The two views, the band and the key row never give way.
When that is not enough, a small plan shared by all styles takes over (`small`: solve, jumble, page): the rail as a line, the dial as a slider under the steps. The window takes the first arrangement that fits, and changes it only when a drag of the edge has ended.
The check works this out from the least sizes and keeps 40% of the width and height for the main seat. In all 25 plans with a tree:

| Window | What happens |
| --- | --- |
| 1920x1080, 1280x720 | every plan stands whole |
| 960x600 | whole, but `graphite-expanded` puts the script into a drawer |
| 1280x720, text 1.5 | whole in `graphite` and `paper`; elsewhere the ring and the leaf take their narrow forms, and side seats close |
| 960x600, text 1.5 | Solve takes the small plan in every style; most other rooms close their side seats |

`python tools/design/check_style_parts.py --table` prints every case. The third view opens inside the place of the pair, which then stands one over the other; the check covers it.
At 960x600 and text 1.5 each view keeps about 330 by 370 pixels. How the small plans look is still to be drawn.

## 4. Motion, plays and scenes

- **Moves** have names; no part has a time of its own. The parts file lists 48: the 28 of today's table and 20 new ones: `control.hover`, `.press`, `.refuse`; `tab.change`, `mount.open`, `room.change`, `part.grow`, `light.pass`, `stop.turn`; `shadow.show`, `.keep`, `.drop`;
  `goal.name`; `branch.open`, `.take`, `.drop`; `layer.touch`, `stencil.stop`, `timeline.scroll`, `play.run`. Each has a time for solving (*calm*), one for showing (*full*), an ease and a form without motion.
- **Limits.** A key answers within 60 ms. A panel takes 140 ms by hand and nothing by keyboard. No ease goes beyond its end. Views and their openings do not change size during a move: they jump, and the ground closes over the change.
- **Calm and full.** While solving, a commit plays its shortest form: the key, the new mark on the time line, the orbit's level. The full form runs in the showing scene and, if the user wants, for finished orbits. A new sticker material appears only in the showing scene.
- **A play listens to the one stream of events** (`M/SolveEvents.cs`): Committed starts it; PiecePlaced, BlockJoined, OrbitFinished, ColoursRestored and Solved join it; Redone, TurnedBack and Jumped have a play of their own; Refused has its own. K0's new kinds
  (ShadowShown, ShadowKept, GoalNamed, BranchOpened, BranchTaken, BranchDropped, LayerTouched) start moves only. The press itself moves the key and nothing else, because the engine commits before anything is played.
- **A play is data:** a list of cues, each with a time after Committed, a part, a named point, a move and a length. The burst ends by 0.9 s and all is at rest by 1.4 s. The next Committed cuts a play to its end, so quick commits never queue. Words and numbers are right from the first frame.
- **Reward scenes:** first piece, first block, orbit, colours home, whole solve: five for each style, each a scene of its own that knows only the places and points it is given. It lies in the layers, takes no press, and the next act ends it.
- **Reduced motion** shows the end of each move at once and marks the changed place for one second. A play then has no particles and no wave.

**Named points.** K0's: `dial` cap, place.0 to 59, grip; `timeline` now, step, goal, fork, handle; `steps` step.0 to 4 and out, `steps.bracket` start, end, loose (the steps of a longer row count on); `commit` in, out; `shelf.tile` body, turn, socket. Added: `stops` hub, grip, stop, out; `rail` cell.0 to 34; `global` and `local` centre, edge, piece;
`tools` tool.0 to 10; `source` line.live; `console` line.last; `el.mount` in, out, title. A layer finds everything by such points: it knows no place in the window.

## 5. Wanted changes of K0

K0's seats and part ids are used as they stand. The drawings need these eight changes, all before K0 begins:

| | Change | Why |
| --- | --- | --- |
| K0-a | Six part ids: `stops`, `source`, `bar`, `tools`, `band`, `keys`. Three seats: `hand` (the large dial), `bar`, `tools` | The large dial of the drawings is the slider of the preview from before to after (ADR-D01.10, "Commit 3 / 5"). K0's `dial` is Jumble's 60 twists. Both sit in `hand`, never at once. `source` is the `.6cs` below the chosen macro (ADR-D01.69). The other four are drawn in every style but have no id |
| K0-b | `PartForm` gives an outline, the free room inside it, and named points for a size, not only a style box | Discs, links, reels, stones and the leaf are not rectangles |
| K0-c | A tree node `{base, on: [{at, z, node}]}`: a seat stands at a named point of another seat. The two parts of `views` may stand in two leaves | Ring, disc and tape join parts. In Jumble the dial stands round Local. Two openings of the core never overlap, and no seat stands on a view |
| K0-d | An optional `mount` on every node of the tree | One disc carries steps, dial and time line; one flow runs round several parts |
| K0-e | One style layer below all parts and one above them, outside the frame's rebuilt tree. They get `Laid(places)` after each layout and `Happened(event, play)`, take no press, and are cut out over the openings; the upper one may cross an opening for a play | The ground, the currents, the water and the tape belong to no part |
| K0-f | `Play(in SolveEvent)` instead of `Play(SolveKind)` | A play needs the orbit, the pieces left, the turns and the order |
| K0-g | A rebuild of the frame keeps layers and baked pictures, and each part keeps its form until its size or style changes | `ChromeFrame.Build` frees the whole tree today; an opening that is drawn along would start again |
| K0-h | `IViewSeat` gets the outline of its opening besides the rectangle; the ground covers what lies outside it, and a press there is no press on the view | Two styles have round or slanted views, and the core draws rectangles |

One fact limits all six: the core's picture lies in a layer of its own **beneath** the transparent window. No shader of a style can read it, so glass, water and tape over a view can blend over the puzzle but not bend, blur or light it.
The script in Solve gives way first, since writing has its own room. A seat keeps its role in every style but not its side: revision 7 of ADR-D01 fixes both, so section 9 asks for one sentence there.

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

**Order of steps.** The window works after each one, and until step 7 it looks as it does today.
1. The reader of styles, `plain` made from today's tokens, and the resolver with its fallback. No part uses it yet.
2. K0 with K0-a to K0-h; every part stands in its seat and asks `plain`.
3. `ChromeTheme` builds its boxes through the resolver. A picture of each control before and after is the same.
4. The two layers and the outlines of the openings; empty in `plain`.
5. Moves and plays go through the resolver, with today's times.
6. After each package of the window's rebuild has merged: its files ask for form, ink and size.
7. One style after another, `graphite` and `paper` first. A style can be chosen once it passes section 7; what it lacks comes from `plain`.
8. The chooser, swaps and tuning; then a check that refuses a colour, margin, corner or time written in a panel.

## 7. Budget and tests

- **Budget of a style**, over `plain`, at 1920x1080 at rest on the RTX 4070 laptop: at most 1.0 ms of GPU time and 0.5 ms of CPU time a frame. Nothing is redrawn at rest that does not move.
- **A split to start from, not measured:** ground 0.2 ms, parts 0.4 ms, live layers 0.4 ms. A play may use 2.0 ms for its 1.4 s. Baked pictures at most 96 MB for each style at that size; a full-window picture takes 8 MB.
- The window draws every frame, so rest must be cheap in itself: full-window materials are baked once and shown as pictures; a live layer covers only what moves; a form is drawn again only when its state, value or size changes.
- **How a change is tested:**
  1. *Data*: the style reads; every meaning has a colour that keeps the colour table's contrast and distances; every move, part and point exists; the plans fit. No window.
  2. *Bench*: a page in Look Lab shows every part in all its states, at three sizes, text 1 and 1.5, in one style, beside its drawing. Its pictures are compared with the last accepted ones.
  3. *Window*: hit areas are the same in all styles; two seconds at rest redraw nothing but the live layers; a style is changed during a solve without losing focus or text; reduced motion; safe mode; keyboard only.
  4. *Cost*: PresentMon and Godot's own GPU time of the viewport, style against `plain`, at rest and during a play, on the owner's machine. No other run counts as this evidence.

## 8. Packages for six helpers

Each helper has one row and three waves. Wave 1 needs only this format. Wave 2 needs K0's interface and works on the bench with recorded places. Wave 3 follows the merges of the window's packages P1 to P13; `lane` in the parts file says who converts what.

| | Wave 1: start now | Wave 2: a style on the bench | Wave 3: old parts ask |
| --- | --- | --- | --- |
| **L1** | Style reader, resolver, `plain`, bench. Owns `M/Style/`, `U/Style/Bench/`, `styles/plain/` | `graphite` | controls, sheets, bar, band, key row, second window (P12; 43 entries), through the integrator where K0 has closed a file |
| **L2** | Materials and their baker. Owns `styles/materials/`, `U/Style/Materials/` | `paper` | steps, preview, Commit (P1, P2; 11) |
| **L3** | Icon geometry, signs, letters. Owns `styles/*/icons.json`, `U/Style/Icons/` | `paper-expanded`, once its geometry is exact | rail, map, time line, tools (P3, P4; 18) |
| **L4** | Moving layers: currents, tape, water, falls. Owns `U/Style/Layers/` | `graphite-expanded` | views, rings, Jumble, fourth direction (P8, P10, P13; 23) |
| **L5** | Player of plays, reward scenes as scenes of their own. Owns `styles/*/scenes/`, `U/Style/Plays/` | `paper-bold`, once its geometry is exact | piece, locks, shelf, sockets (P5, P6; 17) |
| **L6** | Six instruments and the cue files; drawings of small windows and of the other rooms for the owner. Owns `data/sounds/`, the plans | `graphite-bold`, **waits for the drawing** | notebook, claim, help, settings, end (P7, P9, P11; 24) |

- **In wave 2** a helper owns only the folder of the style, `styles/<id>/` and `U/Style/Forms/<id>/`. A change to a shared material goes to L2, a new point or move into the parts file through the integrator.
- **Can start before the window's rebuild has landed:** all of wave 1, and in wave 2 every form with a fixed size: mounts, buttons, tiles, dial, icons. **Must wait for it:** floor plans in the window, the time line, sockets, Jumble's dial, gauges, and all of wave 3.
- **What the look needs from the rebuild:** the style interface and part ids; the events of a play; the sticker states shadow, touched layer and just moved; a macro's turns as data.

## 9. Proposed amendments

Text to stand below the clauses of ADR-D01 as revision 7 has them, after the owner's word. The clauses themselves stay unchanged.

- **D01.36 and .38** need nothing more: revision 7 already gives each style a floor plan of its own.
- **D01.85.** "In the floor plan of a style a seat keeps its role and may stand on another side, or at a named point of another seat. The key row stays the last line, and no two views overlap. There are three more seats: `hand` for the large dial, `bar` and `tools`."
- **D01.44.** "'Compact and graphic' is the default of density and of `plain`. A style may give parts bodies, materials and shadows as long as its contrast, its hit areas and its frame cost hold."
- **D01.47.** "A style may have a face of its own for titles and large numbers, with a licence that allows it to be shipped. All other text keeps the three faces and the same metrics."
- **D01.49.** "A style is one folder of data: colours by meaning, type, metrics, materials, forms, moves, plays, layers, sounds and floor plans. What it lacks comes from `plain`, which is the theme file of its family."
- **D01.50.** "Tuning also covers motion, three strengths of the material, and swaps of single parts where the style offers them. It is kept for each style as a difference."
- **D01.53.** "Command icons are small objects with a ground and one of six colours for the kind of command; below 20 px they have a simple form in one ink. The shape alone tells them apart."
- **D01.10.** "A style may draw the slider as a dial. Its ends, its steps and its keys are the same."
- **D01.55.** "A commit has a play: short while solving, full in the showing scene. A play and a reward scene lie in the style's layers, take no press, hide no value and end with the next act. Motion at rest is allowed in the showing scene only, or while solving if the user turns it on."
- **D01.56.** "Every style plays the same cues on an instrument of its own."
- **D01.77.** "The two layers of a style are surfaces. A form may change an instrument's material and shape, never its meaning, its order or what a length in it stands for."
