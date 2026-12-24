# K2's planning round: scope of A1 to A4

Set on 24 December 2026. The owner decided that K2 plans in this round before it wires
([decision](../../wiki/decisions/owner-decisions-2026-12-24-k2-planning-first.md)), let the wiring that no pick affects start beside it
later the same day ([decision](../../wiki/decisions/owner-decisions-2026-12-24-k2-wiring-now.md)), and wants the round to hold two to three times
the content of ADR-D01's, the largest so far. This page fixes the size, the topics and the rules. The questions themselves are
written after A1's inventories are in.

## Size

| | ADR-D01 | This round, at least |
|---|---|---|
| Precedents studied in A2 | 48 tools | 120 records |
| Topics in A3 | 14 | 57 |
| Questions for the owner | 42 | 120 |
| Options | 49, one set per topic | 400, three to five per question |
| Drawings | one figure folder per topic | one moving drawing per option |

ADR-D01's numbers are counted from its A2 and A3 records. A question is dropped, not padded, when A1 shows that a frozen clause
already answers it; the table is then corrected here.

## Topics

| Line | Topics |
|---|---|
| F. The whole window (5) | F1 the shape of the window; F2 ready-made layouts and moving between them; F3 the working areas; F4 the two theme families as wholes; F5 the three scenes |
| I. Icons (8) | I1 command icon style; I2 grid, stroke and corners; I3 on, off, hover and disabled forms; I4 glyphs for cell, grip, axis and piece kind; I5 glyphs for macro, preview, protection and proof; I6 state marks; I7 Jumble and research glyphs; I8 pointers, the application icon and file icons |
| M. Motion (6) | M1 the twist; M2 preview in and out; M3 commit, undo and jumps in history; M4 glyphs and marks that change state; M5 docks, tabs and cards; M6 camera and linked views |
| W. Words (7) | W1 icon, label or both; W2 buttons and menus; W3 status and progress; W4 empty and not-built states; W5 refusals and errors; W6 tooltips, help cards and key hints; W7 numbers, units and names |
| C. Colour and material (7) | C1 the Graphite looks; C2 the Paper looks; C3 sticker material; C4 edges and gaps; C5 selected, related and inactive stickers; C6 panel surfaces and depth; C7 text, code and chart colours |
| L. Light, fog and shaders (8) | L1 light model and direction; L2 fog by distance; L3 fog by 4D depth; L4 rim and glow; L5 bloom and emissive edges; L6 shadow and ambient occlusion; L7 backgrounds, gradients and light traces; L8 finish effects: gloss, grain, depth of field, thin-film colour |
| S. Sound, figures and rewards (4) | S1 sound cues, with audio to play; S2 the figure plates; S3 content rewards; S4 the whole puzzle solved |
| E. Learning as levels (4) | E1 what a level is, and the map of levels; E2 how a level teaches, helps and ends; E3 what a level gives, and coming back; E4 the concrete content of the levels |
| G. Around the solve (5) | G1 the first start; G2 settings; G3 replay and pictures to keep; G4 the Jumble twist menu; G5 the project's GitHub page |
| B. Behaviour (3) | B1 the open questions of K2's opening card; B2 the Hyperspeedcube candidates that need a choice; B3 the customisation layer: what a solver sees, safe mode, undoing a change |

That is 57 topics. The list of questions now has 208 entries; the option round may drop some.

## Steps

1. **A1, inventories.** What exists, what is a placeholder, and which rule binds it: icons and motion, words on screen, materials and
   shaders. Private working files; the counts come here.
2. **A2, precedents.** Each record names its source, what the thing does, why it works or fails, and what it would cost here. A record
   that could not be read says so. Ideas only: no code, icon, shader or text is copied.
3. **A3, options.** Claude, Codex Astra and Gemini write options on their own first and then check each other's. The mathematician
   checks every glyph and encoding, and the engineer advisor every effect. A disagreement is settled by evidence or an experiment.
4. **A4, the owner's page.** Private, in Chinese, in sections that can be finished in any order. Every question has its recommended
   option first, a moving drawing for each option, room for a note, and picks that are saved as they are made. The wiring that
   depends on the picks starts when the owner says that they are done.

## Rules for the options

- Large changes to the ADRs are wanted (owner, 24 December 2026): every topic offers at least one option that changes a frozen clause of
  ADR-D01, ADR-D02 or ADR-D03, names the clause and says what replaces it. It may be the recommended one. A clause changes only when the
  owner picks such an option; the change is then recorded and the ADR revised before the wiring uses it.
- The overall layout, both theme families and their three scenes are open to large changes as well (owner, the same day). Their options are
  shown as whole windows, and they are written only after enough reference material is in.
- Rewards and learning are worked out in concrete form: what each level asks, checks and gives, and what happens when the whole puzzle is
  solved. A window of congratulation, as earlier puzzle programs had, is one of the options; it would change ADR-D01.55 and the reward
  rule of 2 October 2026.
- FL Studio's icons and interface, which the owner likes as "complex and contained" and good to look at, are one reference among others.
  Nothing is copied from it.
- These rules hold in every option: the full profile and the model's identity, the human-solve boundary, saving and recovery, and the
  frame-rate gate; committed state is always visible, state marks never rely on colour alone, protection conflicts show through
  every effect, stickers stay distinguishable under the colour-vision checks, and command icons stay monochrome unless the owner picks otherwise.
- Each light or shader option names its route in the render core (inside the sticker shader or a new pass), its interface change and
  its risk to colours and marks. No effect has a measured cost yet, so none is called cheap.
- The page's 3D drawings run in the browser and show character, not final strength: the product draws 259,800 small stickers, lights
  in another colour space and has no antialiasing today. Each such drawing says so.
- An option that the frame-rate gate later refuses falls back to the option that the owner marks as second choice.
- No rating, count or image from the Taste Lab reaches a subagent, an outside model or a public page.

## Preparation beside the round

Agreed with the owner on 24 December 2026. None of it is wiring, and it enters main only after the picks, except
the benchmark, its scripts and the packet, which the owner let go ahead later the same day:

- the GPU time of light, fog and material effects, measured in an experiment branch on the owner's machine, so that the page can show
  what a look costs;
- the fixed benchmark and its reference scripts, drafted by Claude and Astra independently;
- the hand-over packet and the spending plan for the solver agent, with nothing spent;
- two leads about the render data: a possible small jump of stickers when a twist ends, and triangles without area.

## Collected art material

The owner allowed on 24 December 2026 that art material is collected from the web at any time and in quantity, without asking again.

- Each item keeps its source page, creator, licence and the topic it was collected for, in a private working folder outside Git.
- Images come first from the sources approved in the
  [image-library decision](../../wiki/decisions/owner-decisions-2026-10-03-image-library.md), whose items prove an open licence.
  Other sites are used when they state an open licence and need no account.
- Collected items are references. One enters the product, the page or the film only when its licence allows that, and then with its
  credit. Icons and figures are drawn from the project's own geometry.
- The collection stays apart from the Taste Lab: it reads and writes no rating, and no Taste Lab image joins it.
- Requests carry plain search words and no project or personal data.

## Not verified

Nothing here is built or measured. The time the owner needs for about 208 questions is not known; the page shows progress per section.
