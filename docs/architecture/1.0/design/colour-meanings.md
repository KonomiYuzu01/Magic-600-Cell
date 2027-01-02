# What every colour means

Made by `python tools/design/colour_meanings.py --write` from [colour-meanings.json](colour-meanings.json); change the table, not this page.

K2 colours nothing before this table holds ([the picks](../../../progress/1.0/k2-picks.md), section 4). A pick page number names the option page of 25 December 2026; that page is private, and its values stand here.

Three words tell how sure a colour is. **Picked**: the option states it. **Open, from the option's drawing**: the option only draws it. **Open, proposed**: no pick gives it, or the picked one clashes. The owner decides on every open one.

## The bars

- **Apart.** Two meanings in one place differ by at least 0.09 in OKLab in normal sight and by at least 0.045 under each simulated colour blindness. These are the sticker palette's own bars in the product. Rows whose shape, sign, place or word differs are excused; two rows of one family never are.
- **Colour blindness.** Protanopia, deuteranopia and tritanopia after Machado, Oliveira and Fernandes (2009), severity 1, on linear RGB, as the product simulates them.
- **Contrast.** WCAG 2: 4.5:1 for text and 3:1 for marks, and 7:1 for the main text where the design system asks it (`system.json`). A mark on stickers needs 3:1 against all eight colours or an edge in the ground's colour.
- **Shade.** A sticker colour in full light and any other one in the deepest shade stay apart: Graphite keeps 96%, Paper keeps 82%.

The numbers come from colour values alone. They are no evidence about a screen, an eye or the renderer, and they hold for the shipped knobs, not for a user's own settings.

## Eight hues

Most coloured marks take one of these eight. `hue:` in the table names them, so a hue is changed in one line. All eight are open proposals. The occupant of the Target, what is left of an orbit, a goal that is not met and a search at its budget keep today's orange tones.

| Hue | Graphite | Paper | It says |
| --- | --- | --- | --- |
| blue | `#59a0f5` | `#006dc0` | The Target, a position; A notice; The check is Strict; Commands for history and undo; Colour 4 of 4 for a macro's tile; A thing on the puzzle: a cell, a piece, an orbit, a macro |
| teal | `#00bcc1` | `#0f656f` | Buffer A, a position; Buffer B, a position; Something is on or held down; The check is Net; A residual that is permitted at the last buffer; Commands for looking and finding; Colour 2 of 4 for a macro's tile; A type: a kind of thing |
| amber | `#c8942d` | `#8f4000` | A preview: not committed yet, and what it would change; A practice copy; Commands for previews and the commit; Colour 3 of 4 for a macro's tile; A word that prepares a turn or a preview; After: how it would be |
| green | `#5aaf71` | `#007a52` | Protected: an orbit, a position, a piece or a block; Done: checked without a problem, solved, or the goal is met; Commands for protection; A written value: a number or a string |
| magenta | `#e78dc0` | `#983e78` | The Wanted piece, wherever it is; Commands for the library and macros; Colour 1 of 4 for a macro's tile |
| violet | `#b188dc` | `#714ca4` | A job runs, or a preview waits in another view; The route is Draft: twists go to the active phase; A key that turns a cap; The jumbled puzzle; A script drew this area; Commands for scripts; A word of the language: how the script is built |
| red | `#ec8073` | `#b04347` | Impossible or refused, and the place of a conflict; An error |
| yellow | `#ecd065` | `#7d6600` | Out of date: computed before the present state; A warning, and a lamp that asks for a look; Colour 3 of 4 for a macro's tile |

## Places

Two meanings are compared where they can stand in one place.

| Place | What it is | Its ground |
| --- | --- | --- |
| view | The puzzle in Global and Local, with the marks on its stickers | ground.puzzle |
| jumble.classes | The puzzle while its contact classes are shown | ground.puzzle |
| jumble.heights | The puzzle while its heights are shown | ground.puzzle |
| jumble.lattice | The puzzle while its off-lattice pieces are shown | ground.puzzle |
| border | The border of a view | ground.body |
| bar | The top bar, the rails of tools and the tabs | ground.body |
| button | A button with words | ground.control |
| icon | Inside a command icon of 20 pixels or more | ground.icon |
| popup | A menu or a tooltip | ground.raised |
| field | A field that is typed in | ground.field |
| selection | Selected text | accent.fill |
| strip | The relationship strip | ground.read |
| rail | The orbit rail | ground.read |
| steps | The steps, the preview line and the commit | ground.read |
| script | The script editor | ground.read |
| chart | A chart in a notebook | ground.read |
| library | The library | ground.read |
| history | The time line of the history | ground.read |
| slots | The slots of the research tools | ground.read |
| capmap | The cap map and the slice | ground.read |
| keymap | The key map | ground.body |

## The table

### Grounds

| Meaning | Where | Graphite today | Graphite next | Paper today | Paper next | Beside colour | Source |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **ground.puzzle** The ground behind the puzzle while solving. | - | `#04060a` | `#060709` open, from the option's drawing | `#ebe7e0` | `#dfe7ee` open, from the option's drawing | place: behind the puzzle | ADR-D01.49; pick page F4.1; pick page C2.1 |
| **ground.puzzle.looking** The ground behind the puzzle in the scene for looking. | - | `#14161a` | as today | `#d3d1cd` | `#cad2d8` open, proposed | place: behind the puzzle | ADR-D01.49; pick page F5.1 |
| **ground.puzzle.display** The ground behind the puzzle in the scene for display. | - | `#030008` | as today | `#ffeada` | as today | place: behind the puzzle | ADR-D01.49; pick page F5.1 |
| **ground.body** The body of the window: what is pressed lies on it. | - | `#05080c` | `#46484b` open, from the option's drawing | `#faf6ef` | `#f9f7f1` open, from the option's drawing | place: around the wells | pick page F4.1; pick page F4.2 |
| **ground.read** A well or a panel: what is read lies in it. | - | `#0b0f14` | `#060709` open, from the option's drawing | `#f1eee7` | as today | place: the well | pick page F4.1; pick page C2.1 |
| **ground.field** A field that is typed in, or a pressed control. | - | `#05080c` | `#060709` open, from the option's drawing | `#faf6ef` | as today | place: the field | pick page F4.1; pick page C2.1 |
| **ground.control** A control at rest. | - | `#12161b` | `#54575a` open, from the option's drawing | `#e9e6df` | `#cfe7e5` open, from the option's drawing | place: the control | pick page F4.1; pick page F4.2 |
| **ground.raised** A control under the pointer, a menu or a tooltip. | - | `#1a1e24` | `#34363a` open, proposed | `#dfdcd5` | as today | place: the menu | ADR-D01.5 |
| **ground.icon** The ground inside a command icon of 20 pixels or more. *An icon on a button keeps this ground: bare on the button of Graphite, four of the six kinds stay under 3:1.* | - | none | `#2f3339` open, from the option's drawing | none | `#d4d1ca` open, proposed (the drawing has `#c4c0ba`) | place: inside the icon | pick page I1.1 |
| **ground.exposed** An exposed face of the jumbled puzzle. | - | `#24282e` | as today | `#d4d1ca` | as today | shape: matte, with no pattern | ADR-D02.25 |
| **ground.exposed_tinted** An exposed face that is tinted with its contact class. | - | `#2f3339` | as today | `#c4c0ba` | as today | word: the number of the class on inspection | ADR-D02.25 |
| **ground.cap_blocked** A cap in the cap map that is blocked. | - | `#1a1e24` | as today | `#dfdcd5` | as today | sign: a bar | ADR-D02.27 |
| **ground.cap_closed** A cap in the cap map that is closed. | - | `#2f3339` | as today | `#c4c0ba` | as today | shape: a plain cell | ADR-D02.27 |

### Lines

| Meaning | Where | Graphite today | Graphite next | Paper today | Paper next | Beside colour | Source |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **line.region** The line between two regions. | bar | `#24282e` | as today | `#d4d1ca` | as today | place: between regions | ADR-D01.5 |
| **line.strong** The line around a well or a menu, and the grabber of a scrollbar. | bar | `#41454c` | `#727578` open, from the option's drawing | `#aeaaa4` | `#556465` open, from the option's drawing | place: around a well | pick page F4.1; pick page F4.2 |
| **line.grid** Grid and guide lines. | chart | `#33363b` | as today | `#ccc9c2` | as today | place: behind the drawing | ADR-D01.50 |

### Text and plain signs

| Meaning | Where | Graphite today | Graphite next | Paper today | Paper next | Beside colour | Source |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **ink.primary** Text that is read, and a tool slot with a complete result. | bar, button, popup, field, strip, rail, steps, script, chart, library, history, slots, capmap, keymap | `#e9eff7` | `#f3f5f8` open, from the option's drawing | `#14110d` | `#121b1f` open, from the option's drawing | word: the text itself | ADR-D01.5; pick page F4.1; pick page F4.2 |
| **ink.secondary** Supporting text. | bar, button, popup, field, strip, rail, steps, script, chart, library, history, slots, capmap, keymap | `#acb2b9` | `#ccd1d9` open, proposed | `#504d47` | as today | word: the supporting text itself | ADR-D01.5 |
| **ink.sign** A sign in plain ink. Its colour says nothing; its drawing says which sign it is. | bar, border, strip, rail, steps, library, slots, keymap, history | `#acb2b9` | `#ccd1d9` open, proposed | `#504d47` | as today | shape: one drawing for each sign | ADR-D01.4; ADR-D01.77; ADR-D02.25; pick page I4 |
| **ink.off** Nothing is here, or the control cannot be used now. | bar, button, slots, rail | `#5f646a` | `#9399a0` open, proposed | `#8c8982` | as today | sign: a dash, or the reason in words | ADR-D01.5; ADR-D01.61 |

### The accent

| Meaning | Where | Graphite today | Graphite next | Paper today | Paper next | Beside colour | Source |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **accent.line** The place where the window is at work: the focus, the open tab, the working orbit, the link from the strip. It takes the colour of the Target, the Wanted piece or the buffer in hand, and this grey without one. *Around a button it lies outside, on the body: on the button itself the blue of the Target has only 2.7:1 in Graphite.* | bar, popup, field, strip, rail, border | `#00caca` | `#acb2b9` open, from the option's drawing | `#004f8a` | `#504d47` open, from the option's drawing | shape: a line under or around the thing | pick page C1.2 |
| **accent.fill** The filled part of a slider, and selected text. It takes the same colour as the accent line. | bar | `#00aeae` | `#acb2b9` open, from the option's drawing | `#0465af` | `#504d47` open, from the option's drawing | shape: a filled bar | pick page C1.2 |
| **accent.text** Text on the filled accent. | selection | `#05080c` | as today | `#faf6ef` | as today | word: the text itself | ADR-D01.5 |

### Marks on the puzzle

| Meaning | Where | Graphite today | Graphite next | Paper today | Paper next | Beside colour | Source |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **mark.selected** The piece that is selected. *The shell draws it in a fixed gold, #ffd926, today and does not read the token.* | view | `#00caca` | `#f3f5f8` open, from the option's drawing | `#005e28` | `#121b1f` open, from the option's drawing | shape: raised, with a double edge and a soft glow | ADR-D01.4; pick page C5.1 |
| **mark.hovered** The piece under the pointer. *The shell draws a fixed white at 55% today, which hardly shows in Paper.* | view | none | `#f3f5f8` open, proposed | none | `#121b1f` open, proposed | shape: one thin line at rest | ADR-D01.41 |
| **mark.target** The Target, a position. | view, strip | `#549de5` | `#59a0f5` open, proposed | `#0465af` | `#006dc0` open, proposed | shape: an empty frame | ADR-D01.4; pick page C5.2 |
| **mark.wanted** The Wanted piece, wherever it is. | view, strip | `#d075ab` | `#e78dc0` open, proposed | `#983c75` | `#983e78` open, proposed | shape: a filled dot | ADR-D01.4; pick page C5.2 |
| **mark.buffer_a** Buffer A, a position. | view, strip | `#00aeae` | `#00bcc1` open, proposed | `#007272` | `#0f656f` open, proposed | sign: one bracket and the letter A | ADR-D01.4; pick page C5.2 |
| **mark.buffer_b** Buffer B, a position. | view, strip | `#00caca` | `#00bcc1` open, proposed | `#005959` | `#0f656f` open, proposed | sign: two brackets and the letter B | ADR-D01.4; pick page C5.2 |
| **mark.occupant** The piece that stands on the Target now. | strip | `#dca744` | as today | `#664700` | as today | shape: a filled cell | ADR-D01.4 |
| **mark.protected** Protected: an orbit, a position, a piece or a block. | view, rail, library | `#56ae6c` `#dca744` | `#5aaf71` open, proposed | `#007835` `#664700` | `#007a52` open, proposed | shape: a second line inside the edge, and a lock | ADR-D01.4; pick page C5.4; pick page I6.4 |
| **mark.filtered_out** What a filter leaves out. It keeps its sticker colour. *The shell darkens it to a quarter today.* | view | none | no colour of its own | none | no colour of its own | shape: 80% of the size, without decoration | pick page C5.3 |

### States

| Meaning | Where | Graphite today | Graphite next | Paper today | Paper next | Beside colour | Source |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **state.committed** Committed and in force: the state, the Direct route, a key that works here. | border, steps, keymap | `#ccd1d9` | as today | `#35332d` | as today | shape: a whole outline | ADR-D01.4 |
| **state.preview** A preview: not committed yet, and what it would change. | view, border, steps | `#c28e24` | `#c8942d` open, proposed | `#9c4700` `#825b00` | `#8f4000` open, proposed | shape: a broken outline and the word Preview | ADR-D01.4; ADR-D02.17; pick page M2 |
| **state.pending** A job runs, or a preview waits in another view. | border, slots | `#be9df7` | `#b188dc` open, proposed | `#5a358c` | `#714ca4` open, proposed | shape: a ring or an hourglass | ADR-D01.4; ADR-D01.61 |
| **state.stale** Out of date: computed before the present state. | view, border, steps, slots | `#c28e24` | `#ecd065` open, proposed | `#825b00` | `#7d6600` open, proposed | shape: stripes and the word Stale | ADR-D01.4; ADR-D01.61 |
| **state.invalid** Impossible or refused, and the place of a conflict. | view, border, steps, slots | `#dd766f` | `#ec8073` open, proposed | `#a43b38` | `#b04347` open, proposed | shape: crossed lines, and the reason in words | ADR-D01.4; ADR-D01.61; pick page C5.4 |
| **severity.error** An error. | view, script, steps, border, slots | `#dd766f` `#f98f87` | `#ec8073` open, proposed | `#a43b38` `#892122` | `#b04347` open, proposed | shape: an octagon with a cross | ADR-D01.25; pick page I6.1 |
| **severity.warning** A warning, and a lamp that asks for a look. | script, steps, border | `#c28e24` `#dca744` | `#ecd065` open, proposed | `#825b00` `#664700` | `#7d6600` open, proposed | shape: a triangle with an exclamation mark | pick page I6.1 |
| **severity.info** A notice. | script, steps, border | `#549de5` | `#59a0f5` open, proposed | `#0465af` | `#006dc0` open, proposed | shape: a circle with an i | pick page I6.1 |
| **severity.ok** Done: checked without a problem, solved, or the goal is met. | script, steps, rail | `#6fc884` | `#5aaf71` open, proposed | `#005e28` | `#007a52` open, proposed | shape: a check mark | ADR-D01.4 |
| **state.lamp** Something is on or held down. On a command icon the lamp takes the colour of the kind. | bar, steps, keymap | `#00caca` | `#00bcc1` open, proposed | `#005959` | `#0f656f` open, proposed | shape: a filled lamp or a filled key | pick page I3.1 |
| **state.goal_unmet** The goal is not met. It never stops a commit. | steps | `#dca744` | as today | `#664700` | as today | word: the word unmet and an empty mark | ADR-D01.4 |
| **state.budget** A search stopped at its budget; it says nothing about the rest. | slots | `#d77e49` | as today | `#9c4700` | as today | word: a stop bar and the words "within budget" | ADR-D01.61 |
| **state.route_draft** The route is Draft: twists go to the active phase. | border, steps | `#be9df7` | `#b188dc` open, proposed | `#5a358c` | `#714ca4` open, proposed | shape: an outline with gaps and the word Draft | ADR-D01.4 |
| **state.check_net** The check is Net. | steps | `#00caca` | `#00bcc1` open, proposed | `#005959` | `#0f656f` open, proposed | word: the word Net | ADR-D01.4 |
| **state.check_strict** The check is Strict. | steps | `#549de5` | `#59a0f5` open, proposed | `#0465af` | `#006dc0` open, proposed | word: the word Strict | ADR-D01.4 |
| **state.key_twist** A key that turns a cap. | keymap | `#be9df7` | `#b188dc` open, proposed | `#5a358c` | `#714ca4` open, proposed | shape: a double outline | ADR-D01.4 |
| **state.practice** A practice copy. | border | `#c28e24` | `#c8942d` open, proposed | `#825b00` | `#8f4000` open, proposed | shape: a tab on the corner and the word Practice | ADR-D01.4 |
| **state.jumble** The jumbled puzzle. | border | `#a584dc` | `#b188dc` open, proposed | `#714ca6` | `#714ca4` open, proposed | shape: a notched corner and the word Jumble | ADR-D02.6 |
| **state.script_frame** A script drew this area. | border, chart | `#a584dc` | `#b188dc` open, proposed | `#714ca6` | `#714ca4` open, proposed | shape: a frame around the whole area | ADR-D01.4 |

### Orbits and caps

| Meaning | Where | Graphite today | Graphite next | Paper today | Paper next | Beside colour | Source |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **orbit.residual** What is still left of an orbit. | strip, rail | `#d77e49` | as today | `#9c4700` | as today | shape: a bar as long as the quantity | ADR-D01.4 |
| **orbit.permitted** A residual that is permitted at the last buffer. | rail | `#00aeae` | `#00bcc1` open, proposed | `#007272` | `#0f656f` open, proposed | shape: a short bar with a tick | ADR-D01.4 |
| **orbit.cap_at_floor** A cap at its floor in the cap map. | capmap | `#9399a0` | as today | `#66635d` | as today | sign: a corner bracket | ADR-D02.27 |
| **orbit.cap_above_floor** A cap above its floor in the cap map. | capmap | `#ccd1d9` | as today | `#35332d` | as today | word: the numeral N_c | ADR-D02.27 |
| **orbit.cut_inside** In the slice: inside the cap only. | capmap | `#9399a0` | as today | `#66635d` | as today | sign: a hatch that rises | ADR-D02.27 |
| **orbit.cut_outside** In the slice: outside the cap only. | capmap | `#9399a0` | as today | `#66635d` | as today | sign: a hatch that falls | ADR-D02.27 |

### Stickers

| Meaning | Where | Graphite today | Graphite next | Paper today | Paper next | Beside colour | Source |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **sticker.1** Sticker colour 1 of 8. | view, jumble.classes | `#efa464` | `#d18885` picked | `#e99e5e` | `#77001a` picked | shape: a whole filled sticker | ADR-D01.52; pick page C3.3 |
| **sticker.2** Sticker colour 2 of 8. | view, jumble.classes | `#797200` | `#e0b364` picked | `#5b5500` | `#904701` picked | shape: a whole filled sticker | ADR-D01.52; pick page C3.3 |
| **sticker.3** Sticker colour 3 of 8. | view, jumble.classes | `#7ccd8e` | `#fcf0b2` picked | `#76c788` | `#798940` picked | shape: a whole filled sticker | ADR-D01.52; pick page C3.3 |
| **sticker.4** Sticker colour 4 of 8. | view, jumble.classes | `#007f7f` | `#8a974e` picked | `#005f5f` | `#016757` picked | shape: a whole filled sticker | ADR-D01.52; pick page C3.3 |
| **sticker.5** Sticker colour 5 of 8. | view, jumble.classes | `#69c1fc` | `#7ecaa9` picked | `#62bbf5` | `#00345d` picked | shape: a whole filled sticker | ADR-D01.52; pick page C3.3 |
| **sticker.6** Sticker colour 6 of 8. | view, jumble.classes | `#6863b1` | `#5996c1` picked | `#4d4691` | `#527dd3` picked | shape: a whole filled sticker | ADR-D01.52; pick page C3.3 |
| **sticker.7** Sticker colour 7 of 8. | view, jumble.classes | `#e39bdc` | `#b4a5eb` picked | `#dc95d5` | `#663d91` picked | shape: a whole filled sticker | ADR-D01.52; pick page C3.3 |
| **sticker.8** Sticker colour 8 of 8. | view, jumble.classes | `#a94e58` | `#ffb9d9` picked | `#88303d` | `#b8638c` picked | shape: a whole filled sticker | ADR-D01.52; pick page C3.3 |
| **sticker.edge** The dark edge of a sticker, in its own colour. | view | none | no colour of its own | none | no colour of its own | place: the rim of the sticker | pick page C3; pick page C4.2 |

### The jumbled puzzle

| Meaning | Where | Graphite today | Graphite next | Paper today | Paper next | Beside colour | Source |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **class.1** Contact class 1 of an alignment domain. | jumble.classes | `#1666aa` | as today | `#3c8dda` | `#3284d0` open, proposed | shape: an outline around the piece | ADR-D02.21 |
| **class.2** Contact class 2 of an alignment domain. | jumble.classes | `#00caca` | as today | `#005959` | as today | shape: an outline around the piece | ADR-D02.21 |
| **class.3** Contact class 3 of an alignment domain. | jumble.classes | `#56ae6c` | as today | `#007835` | as today | shape: an outline around the piece | ADR-D02.21 |
| **class.4** Contact class 4 of an alignment domain. | jumble.classes | `#dca744` | as today | `#664700` | as today | shape: an outline around the piece | ADR-D02.21 |
| **class.5** Contact class 5 of an alignment domain. | jumble.classes | `#d075ab` | as today | `#983c75` | as today | shape: an outline around the piece | ADR-D02.21 |
| **class.6** Contact class 6 of an alignment domain. | jumble.classes | `#be9df7` | as today | `#5a358c` | as today | shape: an outline around the piece | ADR-D02.21 |
| **class.overflow** A domain beyond the six classes. | jumble.classes | `#e9eff7` | as today | `#14110d` | as today | shape: a double outline and the count | ADR-D02.21 |
| **height.2** A piece of height 2. | jumble.heights | `#41454c` | as today | `#aeaaa4` | as today | shape: a whole filled piece | ADR-D02.23 |
| **height.4** A piece of height 4. | jumble.heights | `#9399a0` | as today | `#66635d` | as today | shape: a whole filled piece | ADR-D02.23 |
| **height.6** A piece of height 6. | jumble.heights | `#ccd1d9` | as today | `#35332d` | as today | shape: a whole filled piece | ADR-D02.23 |
| **height.above** A piece of height more than 6. | jumble.heights | `#e9eff7` | as today | `#14110d` | as today | shape: a whole filled piece | ADR-D02.23 |
| **jumble.trace** The trace of the cut or of the moving set over the puzzle. *It borrows the colour of the preview today; its own token line.jumble.overlay is asked for.* | view, jumble.classes, jumble.heights, jumble.lattice | none | `#f3f5f8` open, proposed | none | `#121b1f` open, proposed | shape: a thin whole line | ADR-D02.17 |
| **jumble.off_lattice** A piece that is off the lattice. *It takes the darker one of the window and the main text today, which is 1.01:1 on the ground of Graphite.* | jumble.lattice | none | `#9399a0` open, proposed | none | `#121b1f` open, proposed | shape: an outline around the piece | ADR-D02.24 |

### Commands by kind

| Meaning | Where | Graphite today | Graphite next | Paper today | Paper next | Beside colour | Source |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **kind.history** Commands for history and undo. | icon, bar | none | `#59a0f5` open, proposed (the drawing has `#549de5`) | none | `#006dc0` open, proposed (the drawing has `#0465af`) | shape: the drawing of the icon | pick page I1.1; pick page I3.1 |
| **kind.library** Commands for the library and macros. | icon, bar | none | `#e78dc0` open, proposed (the drawing has `#d075ab`) | none | `#983e78` open, proposed (the drawing has `#983c75`) | shape: the drawing of the icon | pick page I1.1; pick page I3.1 |
| **kind.script** Commands for scripts. | icon, bar | none | `#b188dc` open, proposed (the drawing has `#a584dc`) | none | `#714ca4` open, proposed (the drawing has `#714ca6`) | shape: the drawing of the icon | pick page I1.1; pick page I3.1 |
| **kind.look** Commands for looking and finding. | icon, bar | none | `#00bcc1` open, proposed (the drawing has `#00aeae`) | none | `#0f656f` open, proposed (the drawing has `#007272`) | shape: the drawing of the icon | pick page I1.1; pick page I3.1 |
| **kind.preview** Commands for previews and the commit. | icon, bar | none | `#c8942d` open, proposed (the drawing has `#c28e24`) | none | `#8f4000` open, proposed (the drawing has `#9c4700`) | shape: the drawing of the icon | pick page I1.1; pick page I3.1 |
| **kind.protect** Commands for protection. | icon, bar | none | `#5aaf71` open, proposed (the drawing has `#56ae6c`) | none | `#007a52` open, proposed (the drawing has `#007835`) | shape: the drawing of the icon | pick page I1.1; pick page I3.1 |

### Macros' tiles

| Meaning | Where | Graphite today | Graphite next | Paper today | Paper next | Beside colour | Source |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **tile.1** Colour 1 of 4 for a macro's tile. The solver chooses it, and it says nothing else. | library, steps, history | `#eb8ec4` | `#e78dc0` open, proposed (the drawing has `#d075ab`) | `#7e235e` | `#983e78` open, proposed (the drawing has `#983c75`) | shape: the pattern of the tile and the name of the macro | pick page I5.1 |
| **tile.2** Colour 2 of 4 for a macro's tile. The solver chooses it, and it says nothing else. | library, steps, history | `#4aebeb` | `#00bcc1` open, proposed (the drawing has `#00aeae`) | `#003b3b` | `#0f656f` open, proposed (the drawing has `#007272`) | shape: the pattern of the tile and the name of the macro | pick page I5.1 |
| **tile.3** Colour 3 of 4 for a macro's tile. The solver chooses it, and it says nothing else. | library, steps, history | `#fec766` | `#c8942d` open, proposed (the drawing has `#c28e24`) | `#442e00` | `#7d6600` open, proposed (the drawing has `#825b00`) | shape: the pattern of the tile and the name of the macro | pick page I5.1 |
| **tile.4** Colour 4 of 4 for a macro's tile. The solver chooses it, and it says nothing else. | library, steps, history | `#6eb6ff` | `#59a0f5` open, proposed (the drawing has `#549de5`) | `#004f8a` | `#006dc0` open, proposed (the drawing has `#0465af`) | shape: the pattern of the tile and the name of the macro | pick page I5.1 |

### Words in scripts

| Meaning | Where | Graphite today | Graphite next | Paper today | Paper next | Beside colour | Source |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **word.keyword** A word of the language: how the script is built. | script | `#be9df7` | `#b188dc` open, proposed | `#5a358c` | `#714ca4` open, proposed | word: the word itself | ADR-D01.49; pick page C7.2 |
| **word.object** A thing on the puzzle: a cell, a piece, an orbit, a macro. | script | `#6eb6ff` | `#59a0f5` open, proposed | `#004f8a` | `#006dc0` open, proposed | sign: a short line under the word | ADR-D01.49; pick page C7.2 |
| **word.action** A word that prepares a turn or a preview. It has no token yet. | script | none | `#c8942d` open, proposed | none | `#8f4000` open, proposed | sign: a short bar before the word | pick page C7.2 |
| **word.type** A type: a kind of thing. | script | `#00caca` | `#00bcc1` open, proposed | `#005959` | `#0f656f` open, proposed | word: the word itself | ADR-D01.49; pick page C7.2 |
| **word.value** A written value: a number or a string. | script | `#f39762` `#6fc884` | `#5aaf71` open, proposed | `#7b3600` `#005e28` | `#007a52` open, proposed | sign: digits or quotation marks | ADR-D01.49; pick page C7.2 |
| **word.name** A name that the solver gave. | script | `#e9eff7` | `#f3f5f8` open, proposed | `#14110d` | `#121b1f` open, proposed | word: the word itself | ADR-D01.49 |
| **word.operator** An operator or a mathematical symbol. | script | `#ccd1d9` | as today | `#35332d` | as today | sign: the symbol itself | ADR-D01.49 |
| **word.comment** A comment. | script | `#9399a0` | as today | `#66635d` | `#504d47` open, proposed | sign: the sign # before it | ADR-D01.49; pick page C7.2 |

### Charts

| Meaning | Where | Graphite today | Graphite next | Paper today | Paper next | Beside colour | Source |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **chart.1** Line 1 of 6 in a chart. It says nothing about the puzzle. | chart | none | `#d48c4a` open, from the option's drawing | none | `#571f00` open, from the option's drawing | shape: a circle and the name at the end of the line | pick page C7.3 |
| **chart.2** Line 2 of 6 in a chart. It says nothing about the puzzle. | chart | none | `#ffdd96` open, from the option's drawing | none | `#6e650e` open, from the option's drawing | shape: a square and the name at the end of the line | pick page C7.3 |
| **chart.3** Line 3 of 6 in a chart. It says nothing about the puzzle. | chart | none | `#4ab094` open, from the option's drawing | none | `#004f3e` open, from the option's drawing | shape: a triangle and the name at the end of the line | pick page C7.3 |
| **chart.4** Line 4 of 6 in a chart. It says nothing about the puzzle. | chart | none | `#74fefd` open, from the option's drawing | none | `#006b99` open, from the option's drawing | shape: a diamond and the name at the end of the line | pick page C7.3 |
| **chart.5** Line 5 of 6 in a chart. It says nothing about the puzzle. | chart | none | `#908fda` open, from the option's drawing | none | `#28266e` open, from the option's drawing | shape: a plus and the name at the end of the line | pick page C7.3 |
| **chart.6** Line 6 of 6 in a chart. It says nothing about the puzzle. | chart | none | `#fca4d5` open, from the option's drawing | none | `#843268` open, from the option's drawing | shape: a cross and the name at the end of the line | pick page C7.3 |

### Early and late, before and after

| Meaning | Where | Graphite today | Graphite next | Paper today | Paper next | Beside colour | Source |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **time.early** Early: the first of a row of turns. | view, history | none | `#5e7791` open, proposed | none | `#647d97` open, proposed | place: the start of the line | pick page F5.2; pick page F5.3; pick page L7.2 |
| **time.late** Late: the last of a row of turns. | view, history | none | `#d1e7ff` open, proposed | none | `#142a41` open, proposed | place: the end of the line | pick page F5.2; pick page F5.3; pick page L7.2 |
| **compare.before** Before: how it was. | steps, history | none | `#9399a0` open, proposed | none | `#66635d` open, proposed | shape: an empty shape at the left | pick page M2 |
| **compare.after** After: how it would be. | steps, history | none | `#c8942d` open, proposed | none | `#8f4000` open, proposed | shape: a filled shape at the right | pick page M2 |

## Which tokens a row holds

| Row | Tokens of the theme files |
| --- | --- |
| ground.puzzle | `scene.solving` |
| ground.puzzle.looking | `scene.inspecting` |
| ground.puzzle.display | `scene.celebrating` |
| ground.body | `surface.window` |
| ground.read | `surface.panel`, `strip.ground`, `rail.ground` |
| ground.field | `surface.sunken` |
| ground.control | `surface.control` |
| ground.raised | `surface.raised` |
| ground.exposed | `material.exposed_face` |
| ground.exposed_tinted | `material.exposed_face.tinted` |
| ground.cap_blocked | `pattern.cap.blocked` |
| ground.cap_closed | `pattern.cap.closed` |
| line.region | `border.subtle` |
| line.strong | `border.strong` |
| line.grid | `grid.line` |
| ink.primary | `text.primary`, `slot.tool.ready`, `step.kept`, `macro.socket.value`, `stencil.held_role` |
| ink.secondary | `text.secondary`, `step.bracket.there`, `step.bracket.act`, `step.bracket.back` |
| ink.sign | `strip.cell.target_frame`, `strip.next`, `anchor.next`, `goal.segment`, `branch.line`, `stretch.handle`, `rail.cell.id`, `rail.cell.group`, `rail.cell.next`, `rail.status.unknown_frame`, `draft.phase.prepare`, `draft.phase.core`, `draft.phase.cleanup`, `commit.goal.unset`, `commit.goal.unknown`, `commit.bar.whole_only`, `lamp.idle`, `keymap.key.unbound`, `keymap.key.out_of_context`, `numeral.undefined`, `state.exposed_face.unavailable`, `arrow.state`, `arrow.operation`, `orientation.glyph.trivial`, `orientation.glyph.c2`, `orientation.glyph.c5`, `orientation.glyph.d5`, `orientation.glyph.a5`, `set.kind.query`, `set.kind.piece`, `set.kind.position`, `block.mark.attained`, `block.mark.protected`, `block.mark.selected`, `block.outline.home`, `block.outline.referenced`, `corner.pair`, `macro.socket.target_frame` |
| ink.off | `text.disabled`, `slot.tool.empty`, `rail.lock.none`, `lock.layer.open` |
| accent.line | `accent.strong`, `focus.ring`, `strip.link`, `rail.cell.working`, `stencil.lies` |
| accent.fill | `accent.base` |
| accent.text | `accent.text` |
| mark.selected | `state.selected` |
| mark.target | `strip.cell.target`, `anchor.target`, `macro.socket.target` |
| mark.wanted | `strip.cell.wanted`, `anchor.wanted` |
| mark.buffer_a | `strip.cell.buffer_a`, `anchor.buffer_a`, `macro.socket.buffer_a` |
| mark.buffer_b | `strip.cell.buffer_b`, `anchor.buffer_b`, `macro.socket.buffer_b` |
| mark.occupant | `strip.cell.occupant` |
| mark.protected | `state.protected`, `rail.cell.lock`, `rail.lock.partial`, `rail.lock.whole`, `lock.layer.closed` |
| state.committed | `state.committed`, `mark.route.direct`, `keymap.key.bound` |
| state.preview | `state.preview`, `pattern.preview`, `commit.status.settling`, `mark.preview` |
| state.pending | `state.pending`, `slot.tool.pending`, `step.loose` |
| state.stale | `state.stale`, `slot.tool.stale` |
| state.invalid | `state.invalid`, `slot.tool.refused`, `lock.layer.touched` |
| severity.error | `severity.error`, `slot.tool.error` |
| severity.warning | `severity.warning`, `lamp.attention` |
| severity.info | `severity.info` |
| severity.ok | `severity.ok`, `rail.cell.solved`, `rail.status.solved`, `rail.moment.complete`, `commit.goal.met` |
| state.lamp | `lamp.active`, `keymap.key.held` |
| state.goal_unmet | `commit.goal.unmet` |
| state.budget | `slot.tool.budget_stopped` |
| state.route_draft | `mark.route.draft` |
| state.check_net | `chip.check_mode.net` |
| state.check_strict | `chip.check_mode.strict` |
| state.key_twist | `keymap.key.twist` |
| state.practice | `mark.practice` |
| state.jumble | `mark.jumble` |
| state.script_frame | `script.frame` |
| orbit.residual | `strip.cell.residual`, `rail.cell.residual_level`, `rail.status.open` |
| orbit.permitted | `rail.status.permitted_residual` |
| orbit.cap_at_floor | `pattern.cap.at_floor` |
| orbit.cap_above_floor | `pattern.cap.above_floor` |
| orbit.cut_inside | `pattern.cut.inside_only` |
| orbit.cut_outside | `pattern.cut.outside_only` |
| sticker.1 | `*/1` |
| sticker.2 | `*/2` |
| sticker.3 | `*/3` |
| sticker.4 | `*/4` |
| sticker.5 | `*/5` |
| sticker.6 | `*/6` |
| sticker.7 | `*/7` |
| sticker.8 | `*/8` |
| class.1 | `tint.jumble.contact_class.1` |
| class.2 | `tint.jumble.contact_class.2` |
| class.3 | `tint.jumble.contact_class.3` |
| class.4 | `tint.jumble.contact_class.4` |
| class.5 | `tint.jumble.contact_class.5` |
| class.6 | `tint.jumble.contact_class.6` |
| class.overflow | `tint.jumble.contact_class.overflow` |
| height.2 | `tint.jumble.height.2` |
| height.4 | `tint.jumble.height.4` |
| height.6 | `tint.jumble.height.6` |
| height.above | `tint.jumble.height.above` |
| tile.1 | `tile.1` |
| tile.2 | `tile.2` |
| tile.3 | `tile.3` |
| tile.4 | `tile.4` |
| word.keyword | `syntax.keyword` |
| word.object | `syntax.reference` |
| word.type | `syntax.type` |
| word.value | `syntax.number`, `syntax.string` |
| word.name | `syntax.identifier` |
| word.operator | `syntax.operator` |
| word.comment | `syntax.comment` |

## Proposals

Each is open: the owner decides on looks.

| Row | Theme | Why |
| --- | --- | --- |
| ground.puzzle.looking | Paper | The picked blue-grey of the solving scene, at the lightness that this scene has today. |
| ground.raised | Graphite | Menus and tooltips are read, so their ground goes towards the well. A ground lighter than the picked control would not leave the main text its 7:1. |
| ground.icon | Paper | One step lighter, so that all six colours reach 3:1 on it. |
| ink.secondary | Graphite | On the picked grey body today's grey reaches 4.3:1 of 4.5:1; one step lighter reads. |
| ink.sign | Graphite | The supporting ink, which these signs use today too. |
| ink.off | Graphite | On the picked grey body today's grey nearly vanishes (1.5:1); this one stays visible and weaker than the other inks. |
| mark.hovered | both | The main ink: seen on every ground, and no hue is spent on it. |
| mark.target | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| mark.wanted | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| mark.buffer_a | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| mark.buffer_b | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| mark.protected | both | One colour for one meaning: today the pattern is green and the lock is amber. One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| state.preview | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| state.pending | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| state.stale | both | Graphite gives it the colour of the preview today, and Paper nearly so. It is a warning, so it takes the colour of warnings. |
| state.invalid | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| severity.error | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| severity.warning | both | Graphite gives it the colour of the preview today. Yellow is free, and no other mark is as light. |
| severity.info | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| severity.ok | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| state.lamp | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| state.route_draft | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| state.check_net | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| state.check_strict | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| state.key_twist | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| state.practice | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| state.jumble | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| state.script_frame | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| orbit.permitted | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| class.1 | Paper | A little darker, so that it reaches 3:1 on the picked ground of the puzzle. |
| jumble.trace | both | The main ink: it has to stand apart from the ghost of the preview. |
| jumble.off_lattice | Graphite | The dark outline of the clause cannot be seen on the black well; a middle grey can. |
| jumble.off_lattice | Paper | The main ink, as dark as the clause asks. |
| kind.history | both | The six colours of the drawing fall together in pairs for the colour-blind. One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| kind.library | both | The six colours of the drawing fall together in pairs for the colour-blind. One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| kind.script | both | The six colours of the drawing fall together in pairs for the colour-blind. One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| kind.look | both | The six colours of the drawing fall together in pairs for the colour-blind. One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| kind.preview | both | The six colours of the drawing fall together in pairs for the colour-blind. One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| kind.protect | both | The six colours of the drawing fall together in pairs for the colour-blind. One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| tile.1 | both | The four colours of the drawing fall together in pairs for the colour-blind. One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| tile.2 | both | The four colours of the drawing fall together in pairs for the colour-blind. One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| tile.3 | Graphite | The four colours of the drawing fall together in pairs for the colour-blind. One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| tile.3 | Paper | The four colours of the drawing fall together in pairs for the colour-blind. One colour for each hue, moved just far enough that all eight stay apart in every sight. Paper draws a mustard here, so it takes the nearer hue, yellow. |
| tile.4 | both | The four colours of the drawing fall together in pairs for the colour-blind. One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| word.keyword | both | Violet stays the colour of scripts. One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| word.object | both | Coloured by what the word means on the puzzle. Blue stays; today it is the same as the keywords for the colour-blind. |
| word.action | both | Coloured by what the word means on the puzzle. It takes the colour of the preview, which it prepares. |
| word.type | both | One colour for each hue, moved just far enough that all eight stay apart in every sight. |
| word.value | both | Numbers are orange today, which now means a turn or a preview. With strings they make one class, so there are still eight. |
| word.name | both | The main text of the picked window. |
| word.comment | Paper | The supporting ink, as the option draws it. |
| time.early | both | Time runs from weak to strong, so its order survives without hue. |
| time.late | both | Time runs from weak to strong, so its order survives without hue. |
| compare.before | both | Plain ink: what was there needs no colour. |
| compare.after | both | It is what the preview shows, so it has the colour of the preview. |

An edge in the ground's colour is proposed for these marks, because no single colour stands out from all eight sticker colours: mark.hovered, mark.target, mark.buffer_a, mark.buffer_b, mark.protected, state.preview, state.stale, state.invalid, severity.error, class.1, class.2, class.3, class.4, class.5, class.6, class.overflow, jumble.trace, jumble.off_lattice, time.early, time.late.

## One meaning with several colours today

| Row | Theme | Colours |
| --- | --- | --- |
| mark.protected | Graphite | `#56ae6c` `#dca744` |
| mark.protected | Paper | `#007835` `#664700` |
| state.preview | Paper | `#9c4700` `#825b00` |
| severity.error | Graphite | `#dd766f` `#f98f87` |
| severity.error | Paper | `#a43b38` `#892122` |
| severity.warning | Graphite | `#c28e24` `#dca744` |
| severity.warning | Paper | `#825b00` `#664700` |
| word.value | Graphite | `#f39762` `#6fc884` |
| word.value | Paper | `#7b3600` `#005e28` |

## Clashes today

12 findings. The proposals above remove them.

- graphite: word.keyword #be9df7 and word.object #6eb6ff are too close in script (protan 0.039, deutan 0.018)
- graphite: word.object #6eb6ff and word.type #00caca are too close in script (tritan 0.033)
- graphite: word.type #00caca and word.value #6fc884 are too close in script (tritan 0.043)
- graphite: marks without an edge fall under 3:1 on some sticker in view: mark.selected #00caca 1.01:1, mark.target #549de5 1.36:1, mark.wanted #d075ab 1.47:1, mark.buffer_a #00aeae 1.30:1, mark.buffer_b #00caca 1.01:1, mark.protected #56ae6c 1.30:1, mark.protected #dca744 1.03:1, state.preview #c28e24 1.39:1, state.stale #c28e24 1.39:1, state.invalid #dd766f 1.45:1, severity.error #dd766f 1.45:1, severity.error #f98f87 1.07:1
- graphite: marks without an edge fall under 3:1 on some sticker in jumble.classes: class.1 #1666aa 1.11:1, class.2 #00caca 1.01:1, class.3 #56ae6c 1.30:1, class.4 #dca744 1.03:1, class.5 #d075ab 1.47:1, class.6 #be9df7 1.07:1, class.overflow #e9eff7 1.65:1
- paper: word.keyword #5a358c and word.object #004f8a are too close in script (deutan 0.002)
- paper: word.object #004f8a and word.type #005959 are too close in script (tritan 0.021)
- paper: word.object #004f8a and word.value #005e28 are too close in script (tritan 0.033)
- paper: word.type #005959 and word.value #005e28 are too close in script (normal 0.082, tritan 0.012)
- paper: class.1 #3c8dda on ground.puzzle #ebe7e0 has 2.83:1 of 3:1 (jumble.classes)
- paper: marks without an edge fall under 3:1 on some sticker in view: mark.selected #005e28 1.01:1, mark.target #0465af 1.24:1, mark.wanted #983c75 1.16:1, mark.buffer_a #007272 1.30:1, mark.buffer_b #005959 1.01:1, mark.protected #007835 1.33:1, mark.protected #664700 1.03:1, state.preview #9c4700 1.18:1, state.preview #825b00 1.23:1, state.stale #825b00 1.23:1, state.invalid #a43b38 1.16:1, severity.error #a43b38 1.16:1, severity.error #892122 1.10:1
- paper: marks without an edge fall under 3:1 on some sticker in jumble.classes: class.1 #3c8dda 1.55:1, class.2 #005959 1.01:1, class.3 #007835 1.33:1, class.4 #664700 1.03:1, class.5 #983c75 1.16:1, class.6 #5a358c 1.09:1, class.overflow #14110d 2.27:1

## Clashes of the picked colours

35 findings. The proposals above remove them.

- graphite: kind.history #549de5 and kind.script #a584dc are too close in icon (protan 0.041, deutan 0.019)
- graphite: kind.history #549de5 and kind.look #00aeae are too close in icon (tritan 0.026)
- graphite: kind.history #549de5 and kind.protect #56ae6c are too close in icon (tritan 0.039)
- graphite: kind.library #d075ab and kind.look #00aeae are too close in icon (deutan 0.015)
- graphite: kind.library #d075ab and kind.preview #c28e24 are too close in icon (tritan 0.039)
- graphite: kind.look #00aeae and kind.protect #56ae6c are too close in icon (tritan 0.031)
- graphite: tile.1 #d075ab and tile.2 #00aeae are too close in library (deutan 0.015)
- graphite: tile.1 #d075ab and tile.3 #c28e24 are too close in library (tritan 0.039)
- graphite: tile.2 #00aeae and tile.4 #549de5 are too close in library (tritan 0.026)
- graphite: word.keyword #be9df7 and word.object #6eb6ff are too close in script (protan 0.039, deutan 0.018)
- graphite: word.object #6eb6ff and word.type #00caca are too close in script (tritan 0.033)
- graphite: word.type #00caca and word.value #6fc884 are too close in script (tritan 0.043)
- graphite: ink.secondary #acb2b9 on ground.body #46484b has 4.29:1 of 4.5:1 (bar)
- graphite: ink.secondary #acb2b9 on ground.control #54575a has 3.40:1 of 4.5:1 (button)
- graphite: ink.secondary #acb2b9 on ground.body #46484b has 4.29:1 of 4.5:1 (keymap)
- graphite: accent.line #d075ab on ground.body #46484b has 2.98:1 of 3:1 (bar)
- graphite: accent.line #d075ab on ground.body #46484b has 2.98:1 of 3:1 (border)
- graphite: kind.library #d075ab on ground.body #46484b has 2.98:1 of 3:1 (bar)
- graphite: marks without an edge fall under 3:1 on some sticker in view: mark.target #549de5 1.03:1, mark.buffer_a #00aeae 1.01:1, mark.buffer_b #00caca 1.05:1, mark.protected #56ae6c 1.01:1, mark.protected #dca744 1.01:1, state.preview #c28e24 1.05:1, state.stale #c28e24 1.05:1, state.invalid #dd766f 1.04:1, severity.error #dd766f 1.04:1, severity.error #f98f87 1.02:1
- graphite: marks without an edge fall under 3:1 on some sticker in jumble.classes: class.1 #1666aa 1.87:1, class.2 #00caca 1.05:1, class.3 #56ae6c 1.01:1, class.4 #dca744 1.01:1, class.5 #d075ab 1.03:1, class.6 #be9df7 1.02:1, class.overflow #e9eff7 1.01:1
- paper: kind.history #0465af and kind.script #714ca6 are too close in icon (protan 0.042, deutan 0.024)
- paper: kind.history #0465af and kind.look #007272 are too close in icon (tritan 0.025)
- paper: kind.history #0465af and kind.protect #007835 are too close in icon (tritan 0.039)
- paper: kind.library #983c75 and kind.look #007272 are too close in icon (deutan 0.008)
- paper: kind.library #983c75 and kind.preview #9c4700 are too close in icon (tritan 0.036)
- paper: kind.look #007272 and kind.protect #007835 are too close in icon (tritan 0.014)
- paper: tile.1 #983c75 and tile.2 #007272 are too close in library (deutan 0.008)
- paper: tile.2 #007272 and tile.4 #0465af are too close in library (tritan 0.025)
- paper: word.keyword #5a358c and word.object #004f8a are too close in script (deutan 0.002)
- paper: word.object #004f8a and word.type #005959 are too close in script (tritan 0.021)
- paper: word.object #004f8a and word.value #005e28 are too close in script (tritan 0.033)
- paper: word.type #005959 and word.value #005e28 are too close in script (normal 0.082, tritan 0.012)
- paper: class.1 #3c8dda on ground.puzzle #dfe7ee has 2.79:1 of 3:1 (jumble.classes)
- paper: marks without an edge fall under 3:1 on some sticker in view: mark.target #0465af 1.13:1, mark.buffer_a #007272 1.18:1, mark.buffer_b #005959 1.03:1, mark.protected #007835 1.21:1, mark.protected #664700 1.07:1, state.preview #9c4700 1.07:1, state.preview #825b00 1.12:1, state.stale #825b00 1.12:1, state.invalid #a43b38 1.06:1, severity.error #a43b38 1.06:1, severity.error #892122 1.15:1
- paper: marks without an edge fall under 3:1 on some sticker in jumble.classes: class.1 #3c8dda 1.10:1, class.2 #005959 1.03:1, class.3 #007835 1.21:1, class.4 #664700 1.07:1, class.5 #983c75 1.05:1, class.6 #5a358c 1.14:1, class.overflow #14110d 1.48:1

## Close colours that something else tells apart

After the proposals. Both rows name another carrier, so none of these is refused; the shapes have to do the work here.

**Graphite**

- ink.primary: chart.4, time.late
- ink.secondary: state.committed, orbit.cap_above_floor, word.operator, chart.6, time.late
- ink.sign: state.committed, time.late
- ink.off: accent.line
- accent.line: mark.wanted, mark.buffer_a, mark.buffer_b, state.lamp, orbit.permitted, kind.library, kind.look
- mark.selected: mark.hovered, sticker.3, jumble.trace, time.late
- mark.hovered: sticker.3, jumble.trace, time.late
- mark.target: sticker.6
- mark.wanted: mark.occupant, sticker.6
- mark.buffer_a: mark.buffer_b
- mark.protected: severity.ok, sticker.1, sticker.4
- state.preview: state.goal_unmet, state.practice, sticker.1, sticker.4, tile.3
- state.pending: state.route_draft, state.jumble, state.script_frame
- state.stale: severity.warning, sticker.2, sticker.8
- state.invalid: severity.error, state.budget, sticker.1
- severity.error: state.budget, sticker.1
- severity.info: state.check_strict, tile.4, word.object
- severity.ok: word.value
- state.lamp: state.check_net, kind.look, tile.2
- state.goal_unmet: tile.1, tile.3, compare.after
- state.route_draft: state.jumble, state.script_frame
- state.check_net: tile.2
- state.check_strict: tile.4
- state.jumble: state.script_frame
- state.script_frame: chart.5
- orbit.cap_at_floor: orbit.cut_inside, orbit.cut_outside
- orbit.cut_inside: orbit.cut_outside
- sticker.1: class.3, class.5
- sticker.2: class.4
- sticker.3: class.overflow, jumble.trace
- sticker.4: class.3
- sticker.5: class.2
- sticker.6: class.3, class.5
- sticker.7: class.6
- sticker.8: class.2
- class.overflow: jumble.trace
- height.above: jumble.trace
- jumble.trace: time.late
- tile.3: compare.after

**Paper**

- ink.primary: time.late
- ink.secondary: accent.line, mark.occupant, state.goal_unmet, orbit.cap_at_floor, orbit.cut_inside, orbit.cut_outside, word.comment, chart.3, compare.before
- ink.sign: accent.line, mark.occupant, state.goal_unmet, compare.before
- accent.line: mark.occupant
- mark.selected: mark.hovered, jumble.trace, time.late
- mark.hovered: jumble.trace, time.late
- mark.target: sticker.6
- mark.wanted: orbit.residual, sticker.2
- mark.buffer_a: mark.buffer_b, sticker.4
- mark.buffer_b: sticker.4
- mark.occupant: orbit.residual
- mark.protected: severity.ok, sticker.4
- state.preview: state.goal_unmet, state.practice, sticker.2
- state.pending: state.route_draft, state.jumble, state.script_frame
- state.stale: severity.warning, state.budget, sticker.2, tile.3
- state.invalid: severity.error, state.budget, sticker.4, compare.before
- severity.error: state.budget, sticker.4, compare.before
- severity.warning: tile.3
- severity.info: state.check_strict, tile.4, word.object
- severity.ok: word.value, compare.before
- state.lamp: state.check_net, kind.look, tile.2, compare.before
- state.goal_unmet: compare.after
- state.route_draft: state.jumble, state.script_frame, compare.before
- state.check_net: tile.2, compare.before
- state.check_strict: tile.4
- state.jumble: state.script_frame
- state.script_frame: chart.4
- orbit.cap_at_floor: orbit.cut_inside, orbit.cut_outside
- orbit.cut_inside: orbit.cut_outside
- sticker.2: class.3, class.4, class.5
- sticker.4: class.2, class.3
- sticker.5: time.late
- sticker.6: class.1
- sticker.7: class.6
- sticker.8: time.early
- class.overflow: jumble.trace
- height.above: jumble.trace
- jumble.trace: jumble.off_lattice, time.late
- tile.1: compare.before
- tile.2: compare.before
