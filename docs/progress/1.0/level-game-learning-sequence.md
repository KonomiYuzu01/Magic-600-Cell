# The level-game learning sequence

Status: paper design, draft (1 December 2026). It proposes; it changes no frozen text. Where it conflicts with
ADR-D01 (revision 6 wins), ADR-D02 or a frozen language chapter, those win. New slot names in section 6 take effect
only when the owner accepts them, as ADR-D02's two new slots did.

Readers: K2's art line (where art lands, section 6) and ADR-D03's learning-curve solve test (learner profiles,
section 8).

## 1. What this is

The owner's product note asks that a solver learn a complex, keyboard-first expert way of working by using it, the
way a level-based game teaches its mechanic. The charter says the same: the skill is learned level by level, the steps
of the solving workflow are the levels, and the screen never looks like a game (charter section 5, "Learning and
reward", anti-goal 7, D7, A6).

This document is the skeleton of that path, from first launch to expert research on the jumbled puzzle. It has three
tracks:

- **Solving levels LV0 to LV15** follow the solver's loop and the orbit-first method
  ([solving-workflow](solving-workflow.md) sections 2 to 4). Their terms follow the glossary's learning levels L1 to
  L6 ([glossary](glossary/glossary.md)).
- **Language steps S1 to S7** are the language learning path that already exists
  ([learning-path.json](glossary/learning-path.json), LP4-11, reviewed by the mathematician on 24 November 2026).
  This document only places them beside the solving levels; it does not restate or change them.
- **Jumble levels LJ1 to LJ6** teach the frozen Jumble and research surfaces (ADR-D02) on the jumbled puzzle.

```mermaid
flowchart LR
  LV0 --> LV1 --> LV2 --> LV3 --> LV4 --> LV5 --> LV6 --> LV7 --> LV8 --> LV9 --> LV10 --> LV11 --> LV12
  LV12 --> LV13 --> LV14 --> LV15
  LV7 --> S1
  S1 --> S2
  S1 --> S4
  LV12 --> S3
  S4 --> S5
  S2 --> S6
  S3 --> S6
  S5 --> S6 --> S7
  LV6 --> LJ1 --> LJ2 --> LJ3 --> LJ4 --> LJ5 --> LJ6
  S1 --> LJ6
```

The arrows are the order in which cards and checks are offered. They are never gates (rule R1).

## 2. Rules every level keeps

- **R1. To unlock means to disclose, never to grant.** A level opens keys by soft disclosure (ADR-D01.19,
  `keyboard.disclosure.set`): the key map shows the level's keys as newly disclosed and the Learn layout offers the
  level's card. The palette always offers every command. No level enables a command, a panel, a layout or a commit,
  because a layout never changes the command vocabulary or capabilities (ADR-D01.39). A solver can open any card or
  any check at any time, in any order, and can turn disclosure off to see every key at once.
- **R2. A check is in place, never modal.** A level's check is a competence check (glossary: an isolated task that
  records correctness, mistakes, help and transfer). It has two halves:
  - a **fixture task** in the practice copy (`session.practice`: an explicit action, never at startup; every view
    border carries `mark.practice`, ADR-D01.71). The fixture is a recorded state at a recorded digest; its answer is a
    value the learner reads or a state predicate a read-side check evaluates, as LP4-11's fixtures do;
  - **transfer**, a local in-situ metric read from the solver's own later sessions (charter section 5).

  A result appears on the level's row in the Learn layout and, for keys, in the key map. It takes no focus, opens no
  dialog, blocks no input, stops no timer and never gates a commit, like the Goal slot (ADR-D01.66: permission is not
  progress). Metrics and level records stay local.
- **R3. The structure is the reward.** Most levels reward only through the structure itself: a lock closing on the
  rail, a block outline attained, a residual level shortening. Real content unlocks at exactly the charter's three
  occasions plus one quiet whole-puzzle moment (LV8, LV10, LV14, LV15), always small, in place, never modal, and can
  be switched off (ADR-D01.55). Undo withdraws a current achievement but keeps unlocked explanations and saved
  macros. A passed check is a learning record, not an achievement, and undo does not withdraw it. Rewards quieten
  after LV14 (charter A6).
- **R4. Words.** Free sentences per whole screen stay within about 20 words while solving, 50 in an opened inspection
  (an F1 card, ADR-D01.73) and 80 in an opened Learn panel (charter section 5). For K2's fewer-words item each level
  card is proposed as one real geometry figure plus at most 40 words, half the Learn budget, and each level below
  names the figure that carries what text would say. A card uses only terms of its glossary level or earlier, the
  rule LP4-11 already keeps (EV5.8: a concept is taught before its keys open).
- **R5. The human-solve boundary holds at every level** (charter section 5; solving-workflow section 7). No card,
  fixture, check or metric chooses, ranks or outputs a solving macro, names the next target or the next orbit, or
  makes a move. Fixture targets exist only in the practice copy. A level's check reads what the learner did; it never
  shows what to do next. Section 7 lists the places where a level comes near the boundary.
- **R6. One entry.** First launch and every return go to the Solve layout. Returning users resume directly
  (`session.resume`); coaching is task-led and optional (charter section 5, "One entry").

## 3. The surfaces the levels use

- **The Learn layout** (one of the four shipped layouts: Solve, Script, Analyse, Learn; ADR-D01 revision 4, section
  2) holds the level ladder: one row per level with its card, its "Try" action (opens the fixture in the practice
  copy) and its two marks, passed and transferred. The figure plates of the Learn layout are an art surface
  (ADR-D01.77).
- **The Solve layout** has no standing help panel (ADR-D01.73). There a level shows only through the key map (held
  overlay, ADR-D01.74), F1 cards at the cursor, and the structure's own changes.
- **The key map** shows each key's state. Revision 4 names `keymap.key.{bound, unbound, held, out_of_context,
  twist}`; soft disclosure needs one more state (section 6).

## 4. Solving levels

Each level gives: the skill; what it discloses (layout, panels, keys); the check (fixture, then transfer); what it
reuses from the shipped tools and command rows; and, where they apply, art and boundary notes. Built-in tools are
those of ADR-D01.76: Residuals, Protection check, Setup search, Macro facts, Compare macros, Cycles, Structure.

### LV0. Arrive (first launch)

- **Skill:** find any command and any explanation without knowing a key.
- **Discloses:** the Solve layout with the locked pair (ADR-D01.36), the top bar's Timer and Session cells
  (ADR-D01.71), the palette key (`command.find`), F1 (`help.open`), the key-map hold key, and the Learn layout.
- **Check:** none is required. Transfer: the solver opens the palette and an F1 card once each in a real session.
- **Reuses:** `command.find`, `help.open`, `keyboard.disclosure.set`, `session.new`, `session.resume`,
  `session.practice`.
- **Words:** the empty state is at most 20 words. **Art:** the first-launch empty state and the Learn layout's figure
  plates (ADR-D01.77 surfaces).

### LV1. Look: two linked views (glossary L1)

- **Skill:** turn Global in 4D and Local in 3D, zoom and pan, and read Global as "how do these two places relate" and
  Local as "does this piece match its target here" (solving-workflow section 6). Hover only inspects.
- **Discloses:** the camera bindings of ADR-D03's canvas, `object.inspect`, `object.locate`, `view.local`,
  `view.global`, `camera.center`.
- **Check:** fixture: locate a named piece in both views and select it. Transfer: time from pick to locate in the
  solver's own sessions.
- **Reuses:** linked hover and selection (ADR-D01.41), ADR-D03's shell.
- **Figure:** one piece outlined in both views at once.

### LV2. Grip and twist (glossary L1)

- **Skill:** select a grip, read its Grip frame marks, twist with the keys, invert, undo and redo; Direct only.
- **Discloses:** `grip.select`, `twist.apply`, `twist.inverse.toggle`, `session.undo`, `session.redo`; the key map's
  twist keys, whose keycaps share the Grip frame's ordered marks (ADR-D01.74, ADR-D01.75).
- **Check:** fixture: twist a named cap in a named direction, then return to the start state once by undo and once
  by the inverse twist; the check compares state hashes. Transfer: the share of twists undone within two seconds
  falls.
- **Reuses:** the key map, Grip frame marks, History.
- **Art:** `grip.frame_mark.n`, `keymap.key.*`, the twist motion rows (H-03). **Figure:** a keycap and its frame mark
  side by side.
- **Boundary:** the drill names a twist, never a solving word; it runs only in the practice copy.

### LV3. Read the rail: orbits and residuals (glossary L2)

- **Skill:** know the 35 orbits, select the working orbit, read a residual level and expand a rail cell into its exact
  classes.
- **Discloses:** the orbit rail (ADR-D01.64), the held orbit key plus two digits, `orbit.switch`, `view.residuals`.
- **Check:** fixture: on a recorded state, name the solved orbits and the exact count of positions not at Home in one
  named orbit. Transfer: orbit changes made from the keyboard.
- **Reuses:** the rail, the Residuals tool.
- **Art:** `rail.cell.*`, `rail.status.*`, the residual level, `orientation.glyph.*` (a placeholder, D02 art hooks
  section 1). **Figure:** one rail cell expanded.
- **Boundary:** the rail's order never depends on the state, and no cell is emphasised as "next" (ADR-D01.64).

### LV4. Protect what is done (glossary L2)

- **Skill:** lock an orbit or a position, read the five status patterns, and read Net and Strict apart.
- **Discloses:** `protection.orbit.set`, `protection.orbit.unlock`, `protection.position.protect`,
  `protection.position.release`, `protection.policy.set`; the check-mode chip.
- **Check:** fixture: protect a solved orbit, then try a twist that disturbs it; read why it is refused and which
  pattern shows. Transfer: share of commits made with a solved orbit locked.
- **Reuses:** the Protection check tool, status patterns, rail locks (ADR-D01.65).
- **Art:** `pattern.{protected, conflict, unchecked, preview, stale}`, `rail.lock.*`, `chip.check_mode.*`,
  `protection.kind.*`. **Figure:** the same word passing Net and failing Strict.

### LV5. Name a target: the relationship strip (glossary L3)

- **Skill:** name a Target, see the Wanted piece and where it is, assign Buffers A and B, set the Target frame, and set
  Next.
- **Discloses:** the relationship strip (ADR-D01.62), anchors in Local and markers in Global, `target.current.set`,
  stepping through unfinished positions in position-id order (ADR-D01.67), `buffer.assign`, `target.frame.set`,
  `target.next.set`, `target.next.activate`, `target.next.clear`.
- **Check:** fixture: name a given position as Target and read from the strip where Wanted is. Transfer: share of
  Targets named from the keyboard.
- **Reuses:** the strip and the list of unfinished positions.
- **Art:** `strip.*`, `anchor.*`, `strip.next`. **Figure:** the strip with its six items linked to their anchors.
- **Boundary:** the strip states facts and never names the macro that follows (ADR-D01.62); the list carries no
  ranking. The fixture names a Target only in the practice copy.

### LV6. Draft, check, commit (glossary L3)

- **Skill:** switch Draft and Direct, fill Prepare and Cleanup, make Cleanup the inverse of Prepare, check the complete
  operation, scrub the preview, commit and undo.
- **Discloses:** the commit bar as draft line (ADR-D01.66), `operation.phase.select`, `operation.phase.append_twist`,
  `operation.cleanup.from_prepare`, `operation.check`, `operation.preview`, `view.preview.scrub`,
  `operation.execute`, the Draft/Direct key.
- **Check:** fixture: draft a two-twist Prepare and its inverse as Cleanup with an empty Core; preview; commit; the
  check confirms the state is unchanged. Transfer: share of commits previewed first.
- **Reuses:** the commit bar, the Goal slot (unset, met, unmet, unknown), the preview view.
- **Art:** `draft.phase.*`, `mark.route.*`, `commit.status.*`, `commit.goal.*`, the settling lamp. **Figure:** three
  segments of one draft.

### LV7. Your first macro (glossary L3)

- **Skill:** record or type a macro, save it to the Library, and read its effect: its signature, its cycles and
  whether it is a three-cycle on the Target and the buffers.
- **Discloses:** `recording.start`, `recording.stop`, `recording.convert`, `macro.save`, the Library dock
  (ADR-D01.69), the Macro facts and Cycles tools.
- **Check:** fixture: the learner saves a macro of their own and answers which orbits it moves and whether it is a
  three-cycle at the named places; the check compares the answers with the complete effect. Transfer: a macro of their
  own saved in a real session.
- **Reuses:** the effect signature (ADR-D01.70), Cycles (Before, Operation, After), Macro facts.
- **Art:** `signature.slot`, `library.row.*`, `arrow.{state, operation}` (a placeholder, D02 art hooks section 1).
  **Figure:** a three-cycle drawn with state arrows.
- **Boundary:** flag B-1 (section 7). The check never supplies the macro.

### LV8. First placement (glossary L4; reward occasion 1)

- **Skill:** the whole loop for one piece: Target, piece and buffers, the solver's macro in Core, a setup from setup
  search in Prepare and Cleanup, the complete check, preview and commit.
- **Discloses:** the setup slot under the Target cell (ADR-D01.68) and the Setup search tool; Enter adds the selected
  Library macro to the active phase, Shift+Enter previews it alone.
- **Check:** transfer only: the first checked insertion with the solver's own macro in a real session. A fixture
  version is offered for practice.
- **Reward:** occasion 1, a small content unlock in place (a diagram or a theory note).
- **Reuses:** Setup search with its BoundaryClass and PrincipleRecord, Protection check, the strip.
- **Art:** `slot.tool.*` states; a new content-unlock slot (section 6). **Figure:** Prepare, Core and Cleanup around
  one piece.
- **Boundary:** flag B-3 (section 7).

### LV9. Templates and reuse (glossary L4)

- **Skill:** turn a macro into a Template whose role parameters bind to the strip, save and load work sheets, and
  reuse one with a new Target, reading its fresh analysis.
- **Discloses:** `macro.variant.create`, `macro.compose`, `worksheet.save`, `worksheet.load`, `worksheet.compare`,
  `operation.reuse`, the Library filter box.
- **Check:** fixture: reuse a saved work sheet on a second Target whose fresh analysis shows a protection conflict;
  the learner changes the preparation until the check passes. Transfer: reuses re-checked before commit.
- **Reuses:** Templates, work sheets, Compare macros. A reuse never reuses a review (ADR-D01.69).
- **Figure:** one Template bound to two strips.

### LV10. Blocks and frames (glossary L4; reward occasion 2)

- **Skill:** declare an achievement block, Home or referenced, extend it, protect it, and work under a Captured
  Target frame.
- **Discloses:** `block.add_current`, `block.add_home`, `block.reference.set`, `block.remove`, `reference.set`.
- **Check:** transfer only: the first completed block in a real session; a fixture version is offered for practice.
- **Reward:** occasion 2, a small content unlock in place.
- **Art:** `block.outline.{home, referenced}` and `block.mark.{attained, protected, selected}` (placeholders, D02 art
  hooks section 1); the content-unlock slot. **Figure:** a Home block and a referenced block.

### LV11. Sets and filters (glossary L4)

- **Skill:** keep the three scopes apart (full analysis, work filter, reference display), and save a query set, a
  piece set or a position set.
- **Discloses:** `filter.open`, `filter.apply`, `filter.edit`, `filter.save`, `filter.load`, `set.save`.
- **Check:** fixture: save one piece set and one position set over the same pieces, twist once, and say which set's
  members changed. Transfer: filters used while a conflict stays visible.
- **Reuses:** the focus layers and sets of ADR-D01; ADR-D02's focus layer editor.
- **Art:** `set.kind.{query, piece, position}` (placeholders); D02 art hooks section 1 proposes the glyph in place of
  the kind's word, which serves fewer words. **Figure:** a piece set following its pieces.
- **Boundary:** a filter never hides a conflict (solving-workflow section 6).

### LV12. Your own keyboard (glossary L4; with S3)

- **Skill:** edit keys, build radial menus, keep key sets per orbit as keymap presets, pin and alias palette rows, and
  export the keymap.
- **Discloses:** `keymap.edit`, `keymap.save`, `keymap.name`, `radial.edit`, `palette.pin`, `palette.alias`,
  `file.keymap.export`, `file.keymap.check`, `file.keymap.apply`.
- **Check:** S3's fixture (learning-path.json). Transfer: share of commands reached by key rather than by palette or
  mouse, the measure of the office-application goal (charter, product thesis).
- **Reuses:** the key map, radial menus (ADR-D01.20), layout history.
- **Boundary:** a key never changes meaning silently (ADR-D01.74).

### LV13. Orientation (glossary L5)

- **Skill:** read orientation errors by group (trivial, C2, C5, D5, A5) and give the solver's own orientation values to
  a tool that evaluates them.
- **Discloses:** orientation glyphs on the rail and in Local; the orientation parameters of the solver's Templates.
- **Check:** fixture: name each marked piece's orientation class, then fix one with a macro of their own and check it.
  Transfer: orientation errors left at an orbit's endgame.
- **Reuses:** Macro facts and Cycles. A tool evaluates the solver's values and never solves for them (ADR-D01.76).
- **Art:** `orientation.glyph.*` (placeholder). **Figure:** one glyph per group type.

### LV14. The endgame and an exact orbit (glossary L5; reward occasion 3)

- **Skill:** open the endgame, read the last buffer as identity, permitted or impossible, and reach an orbit's exact
  completion.
- **Discloses:** `endgame.configure`, `endgame.choices`, `endgame.check`; the completion entry in History.
- **Check:** transfer only: the first exactly completed orbit in a real session, stated only after the exact check of
  every label (ADR-D01.72).
- **Reward:** occasion 3, the first-completed-orbit moment in its History slot; `rail.moment.complete`.
- **Art:** `history.entry.completion`, `rail.moment.complete`. **Figure:** the residual level reaching the solved
  mark.
- **Boundary:** `endgame.choices` shows the parameters of a family the solver chose; it never picks one.

### LV15. The whole solve (glossary L6, the solving half)

- **Skill:** work across orbits in an admissible stage order, keep per-orbit context with Next, recover from
  interruptions, and move from raw seeds towards pure controllers (solving-workflow section 2).
- **Discloses:** the rail's order setting, `session.timer.start`, `session.timer.stop`, `session.checkpoint.save`,
  `session.checkpoint.restore`, `session.report`.
- **Check:** none can stand in for a full solve. Transfer is the in-situ record of solving-workflow section 5:
  preparation-cycle time, mistakes, context switches and recovery after interruption.
- **Reward:** the one quiet whole-puzzle moment, which has no slot yet (section 6).
- **Boundary:** with an orbit finished and no Next, the program suggests no orbit (solving-workflow section 4.2).

## 5. Jumble levels

The jumbled puzzle has its own model identity (owner, 9 October 2026). Its levels open after LV6 and use the sample
state `wj-I_a` that ADR-D02.36's test names. Research is open: ADR-D02.1 gives the module no fixed path, so LJ6 has
no check that passes it.

### LJ1. Enter Jumble and name a cap

- **Skill:** switch Jumble on and off, name a cap, and read N_c and the floor.
- **Discloses:** `jumble.on`, `jumble.off`, the entry slot `view.preset.jumble_entry` (ADR-D02.11), the cap map in
  Solve's bottom dock (ADR-D02.13), naming a cap by its cell or its number, the Jumble top-bar cell and border mark
  (ADR-D02.6).
- **Check:** fixture: on `wj-I_a`, name a given cap and read its N_c and floor from the cap map. Transfer: caps named by
  number.
- **Reuses:** ADR-D02's shell, the Local empty state "Name a cap: click its cell, or type its number."
- **Art:** the Jumble mark (its shape differs from `mark.practice`), the cap map's class patterns (ADR-D02.14).

### LJ2. Read a deep state

- **Skill:** switch tint modes (contact class, height, off-lattice), read the cut slice and the raw view, read
  straddlers and cap covers, and switch chart presets.
- **Discloses:** the tint channel (ADR-D02.20), `view.mode.raw`, `jumble.straddlers`, `jumble.covers`,
  `view.preset.global.ring_sheet`, `view.preset.global.hopf_rings`.
- **Check:** fixture: for a named blocked cap, list its straddlers and read three of its cover answers, one of them
  undefined (absence never reads "no", ADR-D02.38).
- **Art:** `tint.jumble.off_lattice` and `line.jumble.overlay` (new slots, D02 art hooks section 2), the Hopf rings'
  look (taste finding R-2), the certificate-point glyphs moved to K2's art round (D02 art hooks section 3).
- **Boundary:** the straddler highlight is a focus layer the solver turns on, never a default (ADR-D02.30).

### LJ3. Seats, twist checks and words

- **Skill:** hold a seat key, twist with its 12 keys, read the kept twist checks and a folded "not checked" row, and
  read a word's length, spans and playback.
- **Discloses:** the four held seat keys (ADR-D02.42), `jumble.twist.append`, `jumble.release.check`, the word flow
  on the commit bar (ADR-D02.31).
- **Check:** fixture: release a seat's twists faster than their checks complete, then say which rows are folded and
  why they show no ΔN (the test of ADR-D02.36). Transfer: words checked before commit.
- **Art:** the seat glyphs; `jumble.sweep` and `jumble.half_turn` motion (ADR-D02.37).

### LJ4. The repair list

- **Skill:** at a cap the solver names, open the repair list, focus rows, step a row's moving sets, copy one row as a
  sealed span and commit it whole.
- **Discloses:** `jumble.repair.list`, the repair slot, digits 1 to 9 in its context, the preview step key.
- **Check:** fixture: on `wj-I_a`, the learner picks any row, steps its "Repair k of m" sets, commits it whole and reads
  the new N. A second fixture reads an empty list's coverage line (ADR-D02.32).
- **Reuses:** `jumble.repair.stage` (CR-15), the preview view.
- **Boundary:** flag B-4 (section 7).

### LJ5. Reaching the lattice

- **Skill:** read the totals and the ν band at N = 0, build a set of ν-corrections with signed multiplicities and
  check it, see a word cross to 600-cell-Full, and switch Jumble off.
- **Discloses:** `jumble.nu`, Library › Built-in › ν-corrections (ADR-D02.39), `jumble.corrections.check`,
  `jumble.checkpoint.check`.
- **Check:** fixture: from a recorded N = 0 state, the learner marks a set of their choosing and reads "ν after this
  set". Transfer: Jumble off reached in a real session.
- **Reward:** the round-4 moment on record, the last domain's outline fading at N = 0 (ADR-D02.48).
- **Art:** the ν band (ADR-D02.28), the fade moment.
- **Boundary:** flag B-5 (section 7).

### LJ6. Open research (with S1, then S5 to S7)

- **Skill:** declare a budget and run research, read verdict words with their scope, keep one's own named records,
  reproduce a run, and script module rows in any order.
- **Discloses:** `pane.research` in the Analyse layout (ADR-D02.44), `panel.tuning` (ADR-D02.47), `research.runs`,
  `research.claims`, `research.run.reproduce`, `research.bundle.export`.
- **Check:** none passes research. The Learn ladder marks LJ6 reached when the learner's first run record reproduces
  under its declared budget (`research.run.reproduce`).
- **Boundary:** flag B-6 (section 7).

## 6. Where art lands (for K2's art line)

Slots that already exist and that the levels lean on, to be drawn by the art line:

| Level | Slots | Note |
|---|---|---|
| LV0 | empty states, Learn layout figure plates | ADR-D01.77 surfaces |
| LV2 | `grip.frame_mark.n`, `keymap.key.*`, twist motion rows | |
| LV3, LV13 | `rail.*`, `orientation.glyph.*` | glyphs are placeholders (D02 art hooks section 1) |
| LV4 | `pattern.*`, `rail.lock.*`, `chip.check_mode.*`, `protection.kind.*` | |
| LV5 | `strip.*`, `anchor.*`, `strip.next` | |
| LV6 | `draft.phase.*`, `mark.route.*`, `commit.status.*`, `commit.goal.*` | |
| LV7 | `signature.slot`, `library.row.*`, `arrow.*` | arrows are placeholders |
| LV10 | `block.outline.*`, `block.mark.*` | placeholders |
| LV11 | `set.kind.*` | placeholders; glyph for word (fewer words) |
| LV14 | `history.entry.completion`, `rail.moment.complete` | reward occasion 3 |
| LJ1 to LJ5 | Jumble mark, cap map patterns, `tint.jumble.off_lattice`, `line.jumble.overlay`, certificate-point glyphs, ν band, the N = 0 fade | D02 art hooks sections 2 and 3 |

Design slots the levels need and that no frozen list names yet (proposed; each needs the owner's acceptance at K2's
card, as D02's two new slots do):

| Proposed slot | What it draws | Level |
|---|---|---|
| `keymap.key.disclosed` | A key newly opened by soft disclosure; quietens after first use | LV0 onwards |
| `learn.level.{open, passed, transferred}` | The marks on a Learn ladder row | all |
| `reward.unlock.{first_insertion, first_block}` | The in-place surface of content unlocks 1 and 2 (occasion 3 has its History slot) | LV8, LV10 |
| `moment.whole_puzzle` | The one quiet whole-puzzle moment | LV15 |

Each level's figure line names the real geometry figure its card needs; together they are the Learn layout's plate
list for the art script.

## 7. Boundary flags

The program never chooses or outputs a solving macro and never solves. These are the places where a level comes near
that line; none is decided here.

- **B-1, the first macro (LV7, LV8).** A novice has no macro yet. The shipped seeds are a static table whose standing
  for a tool is an open edge (07-boundary BND.66 [O]), and the language path's S4 fixture reads a seed's formula.
  The owner's reading for this sequence (1 December 2026, "Yes, it counts"): the seed table stays reference the
  learner opens, like the technical report; no card, fixture or check places a seed into a draft or the Library; a
  seed the learner types or records themselves counts as their own macro for LV7's check and reward occasion 1.
  BND.66 itself stays open for the joint setting; this reading covers only the learning sequence.
- **B-2, recommendations.** The command table keeps a `view.recommendations` row ("ranking only"). No level uses it,
  and no card names the next Target, the next orbit or a macro: ADR-D01.78 cut candidate lists with reasons and
  likely-use scoring, and ADR-D01.67 keeps the list of unfinished positions neutral.
- **B-3, setup search (LV8).** The allowed exception: the solver names the Target and picks a row; rows are in a
  neutral order; a row fills Prepare and Cleanup around the solver's own macro and never a whole placement
  (ADR-D01.68). The card teaches how to call it, never which row to take.
- **B-4, the repair list (LJ4).** The 17 October exception with DT-J1's ΔN column (ADR-D02.32, ADR-D02.33). The card
  states what a row is and never advises a rule for choosing one; the fixture's pass accepts any row.
- **B-5, ν-corrections (LJ5).** A static catalogue in id order; no view lights, filters or reorders it by ν
  (BND.66). The learner chooses the set; the check only reports.
- **B-6, research output (LJ6).** In a solving session research output never becomes a preview (ADR-D02.5, revision 6
  J-8): "Refused at preview: uses a research run's output."
- **B-7, fixtures and metrics.** Fixture answers are values or state predicates, never a word. In-situ metrics read
  what the solver did and feed no hint that names a move.

## 8. Use by ADR-D03's learning-curve solve test

ADR-D03 is accepted by agents that play solvers at different points of the learning curve, really solve and score
convenience and experience, with planted UX defects (owner, 22 November 2026). Proposed learner profiles, pinned to
level exits so that each agent's brief holds only the cards and glossary terms of the levels it has passed:

| Profile | Has passed | Can be asked to |
|---|---|---|
| Newcomer | nothing | LV0 to LV2 from the cards alone |
| Novice | LV0 to LV4 | name targets and run its first drafts |
| Practitioner | LV0 to LV9 | place pieces with its own macros |
| Solver | LV0 to LV14 | finish orbits exactly |
| Expert | all solving levels, LV12's own keymap, S1 to S4 | the whole solve; its estimated full solve time is the key number |
| Researcher | LJ1 to LJ6, S5 to S7 | open research on the jumbled puzzle |

Each level's fixture is a small, cheap, separately re-runnable unit, and each level's disclosed surface is a place to
plant a UX defect. ADR-D03's A1 decides the profiles; this table is a proposal.

## 9. Data owed

- One fixture per level (recorded state, digest, task, answer predicate), authored offline from solved states by
  recorded scrambles; for LJ levels, from `wj-I_a` and a recorded N = 0 state.
- The local in-situ metric definitions (inputs from the command log, the local store, what is never uploaded).
- The Learn ladder's rows as command rows (opening a card, trying a fixture), checked by the command-table tests.
- The figure for each card (the art script's plate list).

## 10. What this record does not decide

- BND.66 for a solver's own tool (the joint setting). B-1's reading for the learning sequence is the owner's
  (section 7).
- The new slot names of section 6 (owner, at K2's card).
- The profiles of section 8 (ADR-D03's A1).
- The keys themselves: the default keymap is drafted from Hyperspeedcube's notes (ADR-D01.21); this document names
  command rows only.
