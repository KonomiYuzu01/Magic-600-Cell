# JOINT-LOOK. The one look at all six styles in the real program

The person chooses a style and tunes it; the puzzle itself gets its picked light; the ladder of the lessons gets its form in each style; then all six are laid beside the pages that the owner passed, measured, and the owner picks the small matters once.

Needs: for JL1 and JL2 nothing but S5; for JL3 and JL4 the first of GRAPHITE and PAPER; for JL5 each style as it is joined and W9; for JL6 and JL7 everything of the round | Before: REHEARSAL, DRIVER | Size: L | Pieces: 13

`M/`, `U/` are `tools/looklab/app/Chrome/Model` and `Ui`, `S/` is `renderer/shell/project`, `D/` is `tools/looklab/data/design`, `C/` is `renderer/core`.

## Stands already

- The style resolver, `plain`, the materials of light and grain (S1 to S3), GB1. The value for the scene: `solving`, `inspecting`, `celebrating` in `M/Tokens.cs:260`, set by `S/D02/ShellScene.cs` and carried to the core by `sa2_scene_look_set`.
- The core carries `fog`, `glow`, `edge_brightness`, `edge_weight` and draws none of them; a sticker has one shade by its flat face (`C/shaders/product.hlsl`, `.5 + .5 |n.l|`). The states of a sticker (selected, target, wanted, protected, left out, just moved, in the way) reach it as states.
- No other package of the round owns the picked light of the puzzle [L1 to L8, C3, C4, L6.1, F5, L7.2, L7.3, L8.4, L8.5]: it is here.
- private: `look-cost.md` holds the measured cost of each effect (RTX 4080 SUPER, offscreen), private: `palette_light.md` the darkest shade that each palette bears.

## To build

### The puzzle's light

- **JOINT-LOOK.1** The core first saves what the light costs: (a) a second variant of the styled shader without the write of the status capture, used in each frame that captures nothing; (b) triangles whose area is zero under the core's own strict limit (about 44 % of a cell's) are left out of the drawn buffers and of the ID pass alike. At most 4 pixels of a 1920x1080 picture may differ; picks answer the same piece.
- **JOINT-LOOK.2** Light, in linear colour: a main light from the upper left front and a fill light from the lower right; no face falls below the `darkest` of the style's palette (.77 to .86; S5.15). In Global each cell has one shade, from the cell's own direction; in Local each sticker has the shade of its face [L1, L4].
- **JOINT-LOOK.3** Near, where a sticker is wider than 14 px: one shallow dome on each sticker by bent normals, one dark edge 1 px wide inside it, and one soft highlight for each cell, not for each sticker. Between 14 and 9 px these fade out. No outline [C3, C4, L6.1, light-and-colours].
- **JOINT-LOOK.4** A thin line around each cell (3,600 lines), only near, in the gaps, never pickable, never across a mark; during a turn the cells that are cut show none.
- **JOINT-LOOK.5** A thin fog by the distance in the fourth dimension from the chosen cell outward: nothing at the cell, 3 % at the far end, toward `#242f3d` in the dark styles and `#cee2ec` in the light ones. The sticker's centre is taken from the calculation that the vertex stage makes anyway.
- **JOINT-LOOK.6** Four samples a pixel with a resolve, for the picture; the ID pass stays at one. A solver's own stage counts one sample and is drawn as today.
- **JOINT-LOOK.7** Marks lie over the light: selected: raised, double edge, soft glow; target a frame, wanted a dot; protected a second line inside the edge, where stickers are small a thin companion line outside it; each with a thin edge in the ground's colour. After a pass that would change them (glow, crystal) they are drawn again. What the filter leaves out is faded and thin and cannot be picked [C5, I6.4, filter-rest].
- **JOINT-LOOK.8** The three scenes [F5]: `solving` as above; `inspecting` while the key for looking is held (and as long as the person locks it): marks stay, panels step back by the style's strength, Local near gets the crystal; `celebrating` for the display: no marks but the chosen piece, glow on, crystal in both views, the style's `stage`. A change takes 300 ms, by keyboard too, and the press that commits works in each.
- **JOINT-LOOK.9** Glow: only in `celebrating`, half size and below, strength .25 at most, marks drawn again behind it.
- **JOINT-LOOK.10** Crystal, in real time: hard reflections by facets (two lights and one drawn surrounding, no ray is traced), a colour split of at most 1.5 px at the edges, thin parts clear and thick parts deep by the distance to the edge, warm light at the centre and cool outside. No sticker is seen through another. In `solving` the glaze stays in every view [crystal-imitation]. If it misses the bars of .29, both scenes keep the glaze.
- **JOINT-LOOK.11** The tracked piece leaves its last 20 turns in `inspecting`: arcs through the places of its centre in Local, fading from the newest to the oldest, and marks of its places in Global; both from the history, never stored [F5, L7.2].
- **JOINT-LOOK.12** A whole solve is drawn as light: after `solve.still` a wave goes from the last piece outward through all 600 cells in 1.4 s (calm .9), each cell brightens once by 20 % and comes back; a solve by colours alone gets half of it and its marks stay [L7.3, L8.4]. It is the puzzle's part of `reward.solve` in each style.
- **JOINT-LOOK.13** On a slow machine the effects go in one fixed order, each only when the 99th percentile of 120 frames stays over 30 ms, and the settings say which are off: crystal, glow, four samples to two, the highlight and dome, the lines of the cells, the fog. Light, edge and marks never go [L8.5]. They come back only at a start or by the person's press, so nothing flickers.

### Choosing and tuning a style

- **JOINT-LOOK.14** In the settings (P11's page, area `Style`) a row of seven pictures, 168x105 each: the six styles and `Plain`, each picture drawn once from its own plan and materials. A press puts the whole style on [Q15.3]; "Hold to see the old look" works on it (P11.3). Finder rows: `style.set` with the seven names, `style.next`.
- **JOINT-LOOK.15** At the first start the reserved style of the system's scheme stands: `graphite` for dark, `paper` for light [Q15.6]. `System` follows a change of the scheme only between the two reserved styles; who chose another style keeps it.
- **JOINT-LOOK.16** `M/Appearance.cs:43` keeps the style's id, the swaps, the motion (S7.7), three strengths (grain, shadow, glow, 0 to 150 %, S8.7), the five knobs of today (tone, contrast, black level, hue of the accent, grid), own colours and the sticker palette; each for its style, as a difference from it. An old file without these is read as the reserved style of its family.
- **JOINT-LOOK.17** Swaps: only where a style's file offers them, among at most three: `icons` (own or plain), `sounds` (SOUND.16), `plans` (own or plain), `letter` (see the last section). No free mixing of parts.
- **JOINT-LOOK.18** A style is changed in the middle of a solve: preview, open texts, caret, focus, scroll, the turned angle of the views and a running job stay; the window is never empty; at most 400 ms from the press to the finished picture, during which the old one stands.

### One interface for all parts

- **JOINT-LOOK.19** What is left of the theme overrides (276 calls in 61 files of `app/Chrome` and `S/` outside `Ui/Style` on 1 January) and of the files that draw themselves (37) asks `StyledPart` for material, ink, margin, corner and time. Order: `ChromeFrame`, `SessionPanels`, `JumbleLists`, `Gallery`, `SolvingSurface`, `InspectorPanels`, then by count. A file that one of P2 to P13 rewrites is converted there.
- **JOINT-LOOK.20** `tools/looklab/check.py` refuses, outside `Ui/Style` and the files of the styles: a colour literal, a margin, a corner, a letter size or a time in ms written in a panel. A list of exceptions with one reason each, at most ten.
- **JOINT-LOOK.21** Dial, gauges, rings and the third view's pane get their moves and layers from the style and none of their own [D01.55, D01.77]. Charts have six colours of their own, the same meanings in all styles [C7.3]; the accent takes the colour of the thing in hand and is grey without one [C1.2].

### The ladder of the lessons

- **JOINT-LOOK.22** Common to all six: sixteen levels in four parts (0 to 4, 5 to 8, 9 to 12, 13 to 15); the branch Jumble (6) leaves at LV6, Scripts (7) at LV7. The page that looks back comes after LV4, LV8, LV12 and LV15. Two marks from W9's store, told apart by form: practised (W9.3; LV0 has none), and used in a real solve (W9.14); not tried is an open form and never a fault; no score. Nothing is locked; the foot of a sheet says what comes before it. The table shows two drawings side by side: a new level pushes the last one to the other half, so that both can be compared. Each drawing shows real parts of the program in the style's own material, never a sign for them. Below stand two rows: the 35 orbits of this solve and the sixteen levels with their marks. In a window too low for all, the rows come closer and the parts fold. Words, keys, order and checks are W9's.
- **JOINT-LOOK.23** `graphite`: the ladder is a board: practised a pin, open a hole, on the table the lit hole. One branch is open at a time. A part or branch unfolds in .85 s, a drawing comes in while the other goes aside in 1.05 s, its words stand in five bars that follow each other by .09 s. Practice 960x600: each panel has its place from the start and is, before its level, a cut frame with four holes and the level's number; it unfolds in .90. Look-back: a page in .90 with five pins .26 apart, each with a glint of .60; it folds in .75. Light blue as in Solve.
- **JOINT-LOOK.24** `paper`: one folded strip of sixteen fields 62 high; a part folds up by the sine of its angle with the pleats drawn over it (.7 s), at most two stand open; branches are flags at LV6 (upward) and LV7 (downward), .9 s. Practised is a pencil circle, used a punched hole, neither dotted. The table is two pages of 680x768 with a crease: the right page is lifted and goes over the crease in 1.15 s, and its back is the page that arrives at the left. Practice 1060x676, opens in .75, folds in .7; an empty panel is a dotted frame with its level, a panel unfolds in .65. Look-back: a page with the solve's own numbers, folded out of the edge.
- **JOINT-LOOK.25** `graphite-expanded`: the ladder is 330 wide at the left; a filled dot is practised, two short bars are used, an open ring the rest; a folded part keeps its dots. Currents bend down between ladder and table and end in the 35 columns below; a line runs from the chosen level to its sheet in .55 s, the old sheet is pushed aside in .95 and uncovers the new one. Practice 1075x710: the pressed button itself travels and grows into the window; panels not learnt are four corners and a level's name; "Open everything" fills all frames in .7. Look-back: five results on one thread (.76 s), uncovered from .56 to 1.81.
- **JOINT-LOOK.26** `graphite-bold`: one steel line with sixteen nodes, filled is practised; the branches run down the right side to rows of stations of their own, scribed rings until they are opened (.9 s, even speed). A drawing is a ceramic plate with a window in which the real thing stands; a new one comes in 1.05 s and pushes the last one to the seat beside it in .95. Practice 1170x744, up in .75 and away in .65; what is not learnt is a dashed frame with its level. Look-back: a page out of the window's right edge with five results, no light.
- **JOINT-LOOK.27** `paper-expanded`: the ladder is one tape, 446 wide: brown is practised, white open, a vermilion arrow marks the table; in the row below a dot is practised and a triangle used, hollow while open. The four parts are reels: a part folds up as its reel winds the tape (.85 s, a branch 1.10; calm .3); two thin tapes leave at LV6 and LV7. The table is a film of sixteen drawings 720x640 at a pitch of 724 with two gates: it runs until the chosen one lies in the right gate (.42 s a level, .9 to 3.0 s; calm .34). Pictures of the puzzle in it are printed once, when the program is idle. Practice 1120x664: a bay with a dashed edge names its level, and the panel folds down there in three leaves. Look-back: a blind with the results on a film; it folds up.
- **JOINT-LOOK.28** `paper-bold`: a climbing plant with four parts that fold: a leaf is practised, a drop used in a real solve, an outline open; a branch grows out of LV6 or LV7 in 1.0 s; the disc has sixteen stops, and its seven basins fill with what a level has opened. The drawing of the last level shrinks to the left half in 1.07 s while the new one is drawn beside it. Practice 926x722 rises in .6; what is not learnt is a dashed frame with its level and unfolds in .75 from its own frame, never from outside. Look-back: a page that rises with the results and folds.

### The look, the measure, the picks

- **JOINT-LOOK.29** Measure, for each style, by `--play-times` (S7.12), PresentMon and the GPU's own time, on the RTX 4070 laptop at 1920x1080 and at the panel's own size, 259,800 stickers, both views: window at rest at most 2 ms of GPU and 1 ms of the window's thread over the puzzle alone; puzzle and window together at least 30 pictures a second, 99th percentile at most 33.3 ms in the two-minute look with all light on, the third view and Jumble. The same table for the RTX 4080 SUPER, named as such.
- **JOINT-LOOK.30** As smooth as the page: the passed page and the program play the same five moves (a preview, `play.commit`, `room.change`, the dial from one stop to another, `reward.orbit`) at the same size on the same machine; longest frame and 99th percentile of both stand side by side. The program is never worse than the page by more than 2 ms, and no frame of it is longer than 33.3 ms. A move that fails is repaired in its style, by baking or a smaller layer, never by a shorter time. For GRAPHITE it is measured first and alone, before the other five are built.
- **JOINT-LOOK.31** Beside the page: for each style five states (at rest, preview at step 3, after a commit, Jumble in repair, one page of Write, Research or Review) in 1920x1080 and 1280x720, page left and program right. What differs is listed part by part and repaired in the style's package; a difference that stays gets a reason.
- **JOINT-LOOK.32** The walk of the round, once in `graphite` whole and then in each other style at double pace: every room, seat and part; the small start of a new solve and its growth; "Show all"; every row of the finder acts or says why; solves of run 1 opened, back and on; kill during a branch change, a goal, a layer, a notebook edit and a hand-over, in a test copy; the day page over two days; logs out and in; a damaged overlay; safe mode.
- **JOINT-LOOK.33** By keyboard alone in each style: a whole orbit, a repair, a claim, a notebook with a run, the stencil; Esc from the inside out; no key makes a turn by repeating; the focus is seen in each place. The rows R1 to R10 of `k2-r1-r10-matrix.md` once, among them: a change of tab names that tab in the console; the Gallery says "(rearranged)" only after a change.
- **JOINT-LOOK.34** Sizes and eyes: 960x600, 1366x768, 1920x1080, text 1.5, both densities, high contrast, reduced motion, a system scale of 150 %; the corner view is drawn and can be pressed; every sign told apart in grey and under the three simulated kinds of colour blindness; the mark on both borders (P2.23) and the macro tiles (P6.3) in each style.
- **JOINT-LOOK.35** The boundary, looked at once more in each style: the repair list's order is the engine's; nothing is made larger, brighter or nearer because it would solve better; no light or sound tells a good try from a bad one before the check.
- **JOINT-LOOK.36** D03's 21 scripts (`renderer/shell/d03_reference/scripts/`) run again in sample mode; those whose keys or places changed are recorded anew, and nothing else in them.
- **JOINT-LOOK.37** One sheet for the owner, made by `tools/looklab/check.py --sheet`: the small matters below in the running program, each with its two or three choices under one key, in the chosen style. Every answer becomes a value of a file, no code.

## Must never happen

- A light, glow or crystal changes which piece a press takes, hides a mark, or lets two palette colours fall under .06 (.03 under a simulated blindness) in any scene.
- A change of style loses a text, a preview or the focus, or writes anything into a solve.
- A broken own setting of looks keeps the program from starting: safe mode starts in `plain`.
- A number of this page is called measured on a machine on which it was not.
- A style is loosened after the look to reach a number: fewer parts, a shorter move, a lower size of the picture.

## Meets others

- `C/`: only JL1 and JL2 write there in this round; the interface stays at version 12 but for the additions of the last section. S5.15 gives palettes and grounds; S8 the layers of the window.
- P11 (settings page), W9 (`U/LearnPane.cs`, texts and checks), S7 (`--play-times`), SOUND.16: joined before the piece that uses them. REHEARSAL takes its places from the finished look: after JL7 no place moves.

## Done when

1. Tests: `C/` self-test with each effect on and off against the CPU reference for picks; `tests/K2LookTests.cs` (file of looks, old files, swaps, first start, change in the middle of work); the check of JOINT-LOOK.20 is red on a planted colour.
2. JOINT-LOOK.29 to .36 each leave a table or sheets as a test result; the numbers stand in one evidence page of the wiki with machine, driver and build; pictures stay private.
3. The owner has gone through .37 once, and the answers are in the files.

## Cut into pieces

- JL1a, room, light and fog in the core: JOINT-LOOK.1, JOINT-LOOK.2, JOINT-LOOK.5
- JL1b, what is seen near, and the marks: JOINT-LOOK.3, JOINT-LOOK.4, JOINT-LOOK.7
- JL1c, four samples, glow, the slow machine's order: JOINT-LOOK.6, JOINT-LOOK.9, JOINT-LOOK.13
- JL2a, the three scenes: JOINT-LOOK.8
- JL2b, crystal: JOINT-LOOK.10
- JL2c, the last turns and the whole solve as light: JOINT-LOOK.11, JOINT-LOOK.12
- JL3, chooser and file of looks: JOINT-LOOK.14, JOINT-LOOK.15, JOINT-LOOK.16, JOINT-LOOK.17, JOINT-LOOK.18
- JL4, conversion and its check: JOINT-LOOK.19, JOINT-LOOK.20, JOINT-LOOK.21
- JL5a, ladder in the two reserved styles: JOINT-LOOK.22, JOINT-LOOK.23, JOINT-LOOK.24
- JL5b, ladder in the two expanded styles: JOINT-LOOK.25, JOINT-LOOK.27
- JL5c, ladder in the two bold styles: JOINT-LOOK.26, JOINT-LOOK.28
- JL6, measure and beside the page: JOINT-LOOK.29, JOINT-LOOK.30, JOINT-LOOK.31, JOINT-LOOK.36
- JL7, walk, eyes, boundary, the owner's sheet: JOINT-LOOK.32, JOINT-LOOK.33, JOINT-LOOK.34, JOINT-LOOK.35, JOINT-LOOK.37

JL1 and JL2 need no style and can start on the first day.

## Not here

- The forms of the parts: the six style packages. The stills that are ray traced, README's picture and the film: stage 4 and after. The long frame-rate runs: dropped by the owner on 31 December.
- The pages have practice windows of six sizes: each style keeps its own, never larger than the screen less 80.
- Contradictions: W9.3 and `lessons.json` have six parts on the main line; the six passed pages and the card of 1 January have four: four count, and W9's data takes the four groups of .22. The plan of the light speaks of bloom "only for display" and the crystal of the looking scene too: glow stays in the display, crystal in both. The cost study's fog was the dearest effect since it worked the centre out twice: .5 asks for the shared one. The order of .13 is set here by cost and meaning, since the public record says only "one fixed order". The format page counts 47 files with 230 overrides, today there are 61 with 276.

## For the owner

Asked once, in front of the running program (JOINT-LOOK.37); until then the first choice stands.

1. Changes of the core that need the owner's word under PHS.52. Recommended: yes to all four, measured in .29; JL1 and JL2 start with what needs no new number and add these after the word.
   - The picked light itself (.2 to .7, .9): picked in December and measured offscreen; no record that was read for this package names it under PHS.52. The crystal has its word since 29 December.
   - `sa2_scene_look` grows by two numbers: the floor of the light and the strength of the crystal. Without them the floor is .8 in all styles.
   - One size for each piece, so that what the filter keeps grows while its words are in hand, as on all six pages. Without it the kept pieces only stay bright.
   - The trail of .11.
2. Crystal in looking and display: taken as built, weaker, or the glaze in both. Recommended: as built, if it meets the bars.
3. Two of `paper-expanded`'s sticker colours, orange `#efa869` and ochre `#cdb04a`, lie near each other (.071, under colour blindness .031). Recommended: ochre becomes `#bca43b` (.098 and .047), nothing else changes.
4. Colours of the macro tiles and of the targets; the history list; widths of the docks in a small window; whether the filter hides fully by default; the names of the four parts of Learn. Recommended: as built.
5. Letters: the narrow engineering letter of the two dark further styles is a letter of Windows and may not be shipped. Recommended: take it from the system where it is there, else IBM Plex Sans; for `paper-bold` Plex Sans. A weight of 300 for the large figures in `graphite` and `paper`: recommended yes, the file is in the package that is pinned already.
6. Finished orbits while solving: the style's quiet or its full play. Recommended: quiet, and the full one from the map at any time.
