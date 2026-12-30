# K2: what the owner picked

Status: the owner's picks of 25 December 2026 ([decision](../../wiki/decisions/owner-decisions-2026-12-25-k2-picks.md)), in short sentences. A pick's number is that of the private pick page. A note of the owner wins over the option's letter, and
the four rulings of section 1 win over both. Where a pick differs from a frozen clause of ADR-D01, ADR-D02 or ADR-D03, the pick wins; the clauses are changed together with the part that builds them. **The look goes in after run 1, in the art
round; the behaviour in section 2 goes into the wiring now.**

## 1. Four rulings, and what the notes change

1. **Places in the window.** Left: looking things up. Right: the steps of solving from top to bottom, then one cell for an instrument. Bottom edge: the history as a time line. The preview stands beside the steps. Two views side by side, half each.
2. **Panels move.** They slide into the gap (Graphite) or fold along the edge (Paper), 120 to 180 ms, without a bounce. By keyboard they are in place at once.
3. **Graphite's colours stay, and light is added.** The mineral colours may lose only 4% of their brightness, so form comes from highlights that brighten and not from shade.
4. **Gaps follow the distance.** Far away narrow, near wide. The clickable outline does not move under the pointer.

The notes:

- Nothing that is not done is shown. Everything that is there now gets its backend.
- In the default Global view cells and stickers are far smaller than on the pick page. So every effect on small stickers (rim light, cell lines, dark edges, glow, protection ring, gaps) is shown to the owner once more in pictures of the real
  renderer at the default view before it is built.
- Practice opens in a small window of its own, and that window unfolds level by level. The levels are an offer at the first entry.
- Presets are the main way to filter; pushing condition tiles together is an extra.
- Turning the view: rings around it by default; the small plate and the other form can be added through the customisation layer. Helper views and the whole layout can be changed there too. The owner calls that layer 6cs-2.
- Panels have colours and styles of their own, which change with the theme. The art on the screen should have more variety: a small title on each tool panel, and different grounds.
- The program's icon is drawn anew: paper-like ground, one corner of the puzzle, a mathematical number, a code terminal for the script editor, big pixels, in balance.
- The icon, final and signed off by the owner after seeing it in the program (26 December): a folded pentagon of four panes in ink and paper, in the colours of the watercolour option with a dry edge, slightly balanced (the eight cell colours keep their hue; the darkest are lighter, orange is calmer). Top left a corner of the real puzzle, top right a commit drawn as a circuit of its steps, bottom left the terminal with `.6cs`, bottom right a real Jumbling case taken apart. The program carries it as `renderer/shell/project/icon/magic600.ico` (nine sizes, 16 to 256, each drawn for its size). Six small icons in the same manner (script, solve, macro, backup, Jumbling, custom view) wait for the art round.
- While solving, side light and similar parts of the other light options may be mixed in.
- Words in scripts keep eight classes, coloured by what they mean on the puzzle. The key map can be moved and zoomed.
- The sentence after a whole solve: "A true milestone in human capabilities, congratulations". Whole means that every labelled sticker is home; when only the colours are restored, a smaller congratulation says how many pieces are left, and they are
  marked ([decision](../../wiki/decisions/owner-decisions-2026-12-25-solved-by-labels.md)).
- There is no website; the project page is the GitHub README.

## 2. Behaviour, for the wiring

| Part | What it does |
| --- | --- |
| Commit (H1.4, W2.1, M3.1) | The step where the preview is stopped is the step to which it commits. The program checks that shorter word again by itself, then the button says "Commit 5/12". |
| Turning a cap (H2.1) | Seven grips; the arc shows only stops that exist; letting go on a stop leaves a preview, elsewhere nothing. Open at any time, not only in a draft. |
| Dragging (B1.5, B1.6, H2.4) | From the selected piece the left button drags out a reference; elsewhere it turns the view. Ctrl and drag pans. A lock asks first, a macro on a cell becomes a preview. |
| Esc (B1.3) | From the inside out: the pop-up, then the preview, then the first press readies the stop of a job and the second stops it. |
| Keys (B1.7) | Single keys go to the chosen view, not to the one under the pointer. Clicking a panel, typing, a dialog or leaving the window ends the choice. |
| Closing (B2.1) | Names only what would be lost, each by name, with "save as" where it can be saved. |
| A blocked piece (B2.2, W5.1, W5.2, G4.3) | Outlined where it is; the view moves only on request. What, why, and "look" stand where the hand was. |
| One's own changes (B3.1 to B3.5) | A number in the top bar lists what differs. A change by hand is tried first and written on "keep"; a script's change shows its picture first. Dragging a panel gives a line of script. Shift held at the start leaves all changes out. |
| Second window (F2.4) | Editor, analysis, history or textbook may be edited there. Views, checking and commit stay in the main window. When it goes away, its unsaved texts come back. |
| History (F3.3, H3.3, M3.2, M3.3) | Dragging selects a stretch, which can be named and put into the library. One step back turns back, a half turn too; a jump jumps and says how far. |
| Turns (M1.1, M1.2, M1.4) | 200 ms, half turns 250 ms and drawn; the next commit takes over the picture at once. |
| Preview (M2.1 to M2.3) | First the outline, then the result; it turns only with the hand; dropped, out of date and committed look different. |
| Selecting (M6.1 to M6.3, H2.2, H2.3, H1.1) | The view under the hand stands still, the other follows. Four small buttons beside the piece. A number shows the pieces that it counts. |
| Fourth direction (L3.1, L3.2) | A viewing picture of its own pushes near cells aside, with their count. Conflicts and what just moved stay visible. |
| Macros (H1.5, I5.1) | A copy of a macro can be edited block by block: take out, mute, move; each change is analysed again. Each macro has a tile of its own, stored with it. |
| Jumble (H4.1, G4.1, G4.2, G4.4, B1.4) | Two bodies to nudge when a session is made. The 59 turns grouped by kind; half turns around the cap; names by cap and axis. The ring menu stays fixed. |
| 0.4 (G1.2, G1.3) | Import stands in the session menu only. The two key sets are compared only for those who bring a puzzle. |
| Sessions, record (S4.1 to S4.4, S3.4, G3.1 to G3.4) | After a whole solve: the sentence, the light, a window with picture, facts and the solver's own words; record, one-minute replay and picture stay. A map grows with each orbit. A stretch goes out as three pictures, a silent film later. |
| Settings (G2.1 to G2.4) | A column at the right, one long list; hold to see the old look; a mark on each control leads back to its old value. |
| Layouts (F2.1, F2.2, B1.8) | Five, the fifth for finishing; chosen from small pictures; tabs in a dock are allowed. |
| Sound (S1.1 to S1.4) | On for turns, jobs and finished things, off for the rest; each can be heard and switched. The more turns in a row, the softer. |

## 3. The look, for the art round

- **Styles** (owner, 29 December 2026: [decision](../../wiki/decisions/owner-decisions-2026-12-29-film-and-styles.md)). What this section describes is the conservative style of each family; an expanded and a bold one join it, in directions that the owner still picks.
- **Themes.** Graphite: a grey body, what is read lies in black wells, what is pressed on the grey. Paper: cut and folded lines, in the colours of the watercolour option, warm panels and a blue-grey ground for the puzzle. Type, corners, icon strokes,
  opening and sound change with the theme (C1, C2, F4, C6, C7).
- **Accent.** It takes the colour of the thing in hand; without one it is grey (C1.2). **Charts** have six colours of their own (C7.3).
- **Stickers.** Bright glaze, one shallow dome each, mineral colours on black and strong ink on white, no outlines, one dark edge (C3, C4, L6.1). The looking scene (Local near) and the display scene add a crystal look, and stills are ray traced ([K2 plan](k2-plan.md), step 5; owner, 27 December 2026).
- **Marks.** Selected: raised, double edge, a soft glow. Targets are frames, wanted pieces dots. Protected: a second line inside the edge. What a filter leaves out is faded and thin and cannot be picked ([decision](../../wiki/decisions/owner-decisions-2026-12-25-wiring-card.md), in place of the 80% of L4.2) (C5, I6.4).
- **Light.** A main light with a fill light, one shade per cell in Global, four samples a pixel, a thin fog from the chosen cell outwards, one soft highlight per cell in Local, a thin line around each cell, bloom only for display (L1 to L8). On slow
  machines effects go in one fixed order (L8.5).
- **Three scenes.** Solving, looking (hold), display. The tracked piece leaves its last 20 turns as arcs or watermarks (F5, L7.2). A whole solve is drawn as light (L7.3, L8.4).
- **Icons.** Small objects with a ground and one of six colours by kind of command; the simple form below 20 pixels; a small lamp for "on"; an outer corner slightly rounded; octagon, triangle, circle for error, warning, notice (I1 to I8).
- **Words.** The panel under the hand names itself; Alt shows all names; one switch with three steps (Quiet, Named, Full). Commands in the menu carry a small sign for their place. Names of mathematics come first and numbers behind (W1 to W9).
- **Learning.** Sixteen levels on a main line with two branches, one large drawing table, a prepared practice copy, a review page after each part, a small remaining puzzle at the end (E1 to E4, S2).
- **README.** The download first, one picture of the whole puzzle for dark and for light, details that open in place, a small table of measured results (G5).

**After the pictures at real size** the owner took the recommended small changes of light and colours, and kept the rim light and the fog as picked: [decision](../../wiki/decisions/owner-decisions-2026-12-25-wiring-card.md).

## 4. Work and tests

- The two missed cases of ADR-D03's run count as defects of the program. Wiring round 1 repairs them, each with a test; the test for finding functions is designed anew after K2 (B1.1).
- What is left of the Jumble research runs beside the wiring: three computations after round 1, the reading of the mathematics after round 2, the five-day trial in stage 3 (B1.2). Names and draft commands are settled at the second interface freeze, after
  a list of who uses each (B1.9).
- One complete sitting at the machine: capture, the 57 parts judged by hand, the whole frame-rate run and what ADR-D02 left (B1.10). Later changes test only what they touch.
- One table holds every meaning that a colour has (commands, macros, words, charts, stickers, states, early and late) and is checked for doubles and for colour blindness before anything is coloured.
- All light effects together pass the frame-rate gate, not only each alone.
