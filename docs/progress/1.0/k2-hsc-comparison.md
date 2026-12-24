# Hyperspeedcube 2.0 and D03: what K2 can learn

Status: a study for the owner, 23 December 2026. The owner took all ten candidates into the K2 plan the same day and settled
the questions of section 9 ([decision](../../wiki/decisions/owner-decisions-2026-12-23-k2-candidates.md)). ADR-D03 stays frozen. Only ideas are borrowed: no code, icon or text of
Hyperspeedcube (HSC, MIT or Apache-2.0) is used.

## 1. How it was done

- **Records.** Release notes, change log, design notes, documentation and community pages (Claude); all 2,457 commit messages
  with 50 selected diffs (Codex Astra); all 258 issues and pull requests (Gemini).
- **Program.** HSC v2.0.0-zeta.12 on Windows, two sessions, 40 local pictures (S00 to S39). Then every panel of HSC's main
  branch of 22 December 2026 (commit 5ce3f255), drawn by HSC's own screenshot test (M00 to M22), because zeta.12 is from
  March. The pictures are private and not in the repository. "HSC" means zeta.12 unless main is named.
- **D03.** Its source, and the running shell on the RTX 4080 SUPER, driven by D03's own script player, which writes the text of
  the screen after each step (section 7). "Read" marks what comes from source only.
- **Judgement.** The three models first judged the same 24 pictures without seeing each other's answers. Then each judged 16
  new pictures and checked a merged draft of 15 rows against the cited records. Astra also checked this document; its
  corrections are in it. Gemini judged the final rows.
- **Second opinion.** The Antigravity app judged HSC alone, from the 40 pictures, our picture notes and HSC's public pages. It was
  told nothing about D03. Where it repeats our picture notes it is not independent evidence.

## 2. Candidates, most valuable first

Cost is an estimate for one agent with tests and has not been measured. "Agreed" means that all three kept the row after the
cross-check, some with a narrower wording, which is the one below.

| Id | Candidate for K2 | Decision | Cost | K2 step | The three |
| --- | --- | --- | --- | --- | --- |
| H1 | Every visible row works or refuses with a reason the solver can act on, and no row supplies a target or a move | adapt | a day beyond R3, R6, R8 and R9 | wiring round 1; swept again at run 2's entry gate | agreed |
| H2 | Close the program, start it again and continue the same solve: wire `session.resume`, let the launcher reopen a run folder, and prove it with one end-to-end check | adapt | a day or two for the check, several days with the wiring | wiring round 1 | agreed; found after the cross-check and judged on this document |
| H3 | What a frozen rule says must survive closing or importing does survive; anything else about to be lost or overwritten is announced first | adapt | a day | wiring round 1 | agreed after rewording |
| H4 | A refused or ineffective turn leaves both histories and redo as they were; in Jumble the refusal leads to the pieces in the way | adapt | hours to a day | wiring round 1 | agreed |
| H5 | One keyboard check: held keys at focus loss, stray typing, and a named message at the end of a history | adapt | a day | wiring round 1 | agreed |
| H6 | A reference script mixes twists, camera, layout edits and past states, and checks that each history changes only its own domain | adopt | a day | step 2, before the benchmark is fixed | agreed |
| H7 | Visibility, outlines and picking are tested together with all 259,800 stickers, at fit zoom too | adopt | a day or two | art and refinement | agreed |
| H8 | The filter's preview, count and stale refusal stay correct on real data, and a saved filter still loads after a twist | adapt | hours, with D03-C-09 | wiring round 1 | agreed as a regression check |
| H9 | A busy operation is visible wherever the solver is, and a cancelled or failed one leaves the earlier result in place, except the steps a multi-step rollback has already done | adapt | hours to a day | wiring round 1 | agreed, in ADR-D03.10's terms |
| H10 | A narrow dock at a large display scale, in both themes, is a fixed test picture with a keyboard check | adopt | hours | art and refinement | agreed |

Most rows add checks to work that the K2 plan already holds. Only the second half of H4 is new: no frozen rule asks that a refused
Jumble turn lead to the pieces in the way. The order is Astra's. Gemini's differs only in placing H8 before H7; Claude had put H5
ahead of H3 and H4 and changed it after the running program showed that the focus does return.

## 3. The findings behind them

### H1. Rows that work or say why

- **HSC.** Six panels are listed in the menus and hold only a "not yet implemented" label, in main too (M03, M11, M13, M16 to
  M18). The keybinds panel shows placeholder rows (S13, M10).
- **D03 now.** Seen running: the palette answers "Undo: not in this build yet" while Ctrl+Z works, and gives the same words for
  New solve, Resume and Reset view. Read: they also cover eight panels and four or five panes without sample data. On sample data
  Set Target without a position named p0669 and, pressed again, p0853: the program chose both (R3). The live route for a
  picked piece refuses when nothing is selected (read). R6 (the palette hint's example is a task's answer) also touches
  the human-solve boundary.
- **Why.** Runs 1 and 2 measure what the solver can do. A vague refusal costs a run the same time as a defect.
- **Conflict for the owner.** ADR-D03.2 and ADR-D03.44 (framework) say that the reason names K2's row. The build leaves
  that name out on purpose, and after K2 it means nothing to a solver. Section 9 asks.

### H2. Continue a solve

- **HSC.** Saving an unfinished solve by itself has been an open request since 2022
  ([issue 23](https://github.com/HactarCE/Hyperspeedcube/issues/23)), and restoring the program's state at start since January 2025
  ([issue 80](https://github.com/HactarCE/Hyperspeedcube/issues/80)).
- **D03 now.** Each committed move is written to a journal (seen in the run folder). ADR-D01.14 (framework) asks that both
  histories survive a restart, the gap list gives that to K2 (D03-P-26), and the command table names `session.resume`. The running
  shell answers "Resume: not in this build yet", and the launcher refuses a run folder that exists, so today no earlier
  session can be continued. A journal alone is not yet a way back.
- **Proposal.** Wire `session.resume` in the solve flow, and add one check: close, start again, resume the solver's own session, and
  compare the state hash, both histories and the protection set.
- **Why.** The solve is planned over many sittings, so this is the first thing a real solver needs on the second day.

### H3. Unsaved work

- **HSC.** Discard warnings failed in several situations and were repaired one route at a time: the F5 key, for example, had
  no check until November 2026 ([0464a23a](https://github.com/HactarCE/Hyperspeedcube/commit/0464a23a)). A converted filter
  lost its change flag and was not saved ([2fe59f39](https://github.com/HactarCE/Hyperspeedcube/commit/2fe59f39)). By default
  the question comes only for a scrambled puzzle: three turns on an unscrambled one were replaced without a question.
- **D03 now (read).** Closing the program asks nothing. Layouts, saved filters, key bindings and appearance live in memory.
  A changed document refuses to close without an explicit discard, on sample data only.
- **Must survive, by frozen rules.** Both histories (ADR-D01.14), the live session and the open documents with their changes
  (D03-E-11, D03-E-13), and the solver's preferences across a log import. A warning is not enough for these.
- **Not proposed.** Saving every change by itself. ADR-D03.4 lets only two acts of the solver write the layout store: "Save as" and
  applying a layout file. The second overwrites saved layouts of the same name, and undo restores the view, not the store, so
  the check covers it too.

### H4. Refused turns

- **HSC.** Twists with impossible layers, or without any effect, were once recorded and made valid replays fail
  ([zeta.6](https://github.com/HactarCE/Hyperspeedcube/releases/tag/v2.0.0-zeta.6),
  [zeta.12](https://github.com/HactarCE/Hyperspeedcube/releases/tag/v2.0.0-zeta.12)). One revision cleared redo before it knew
  whether a twist was blocked. A blocked turn outlines the pieces in the way
  ([cbaef160](https://github.com/HactarCE/Hyperspeedcube/commit/cbaef160)).
- **D03 now (read).** A refused press adds no entry. Its message gives no cause: "the session refused this twist". In Jumble the
  straddling pieces are outlined when the solver names or hovers a blocked cap, but not by the refused press.
- **Scope.** On 600-cell-Full every generator is legal, so the second half concerns Jumble only.

### H5. Keyboard

- **HSC.** Releases fixed the same faults again and again: a held key repeating a twist, keys staying down after the window
  lost focus, undo dead while the puzzle had the focus ([0.5.0](https://github.com/HactarCE/Hyperspeedcube/releases/tag/v0.5.0),
  [1.0.2](https://github.com/HactarCE/Hyperspeedcube/releases/tag/v1.0.2),
  [zeta.5](https://github.com/HactarCE/Hyperspeedcube/releases/tag/v2.0.0-zeta.5)). Without keyboard focus Ctrl+Z, Ctrl+Y and F5 are
  ignored without a sign, and so is an undo with nothing left; main's source still does both. How often people meet it is unknown.
- **D03 now.** Seen running: after the palette closed, the next twist key worked at once. Undo and redo at the end of the move
  history say nothing, while the layout history says "No layout change to undo". Read: the radials (V, W, Shift+V), the O jump and
  the held key map have no handler for focus loss, while the grip, the cut slice and the K flip have one.
- **Check.** Hold V, switch windows, release, return: nothing runs and nothing stays held. Type with no field focused: nothing
  unintended runs (R4). A refused call never reads as run (R5). F1 does what its label says (R7). Undo at the start of the move
  history says so by name.

### H6. One script for all histories

- **HSC.** Undo keeps the turned view, so before and after can be compared (S16 to S18).
- **D03 now.** Seen running: twists and layout changes were undone by their own keys and did not mix. The camera is unsettled:
  ADR-D01.14 (framework) puts camera and view filter in the layout history, CM.20 keeps both outside both histories, and
  ADR-D03.41 says that a camera step has no place in a history yet. A script cannot settle that; section 9 asks.
- **When.** The rehearsal runs run 2's exact inputs, so the script is written in step 2.

### H7. Many stickers

- **HSC.** On the FT 120-Cell black outlines swallow the small faces, cells at the rim sink into the dark background, and the
  hover mark whitens the cell being inspected (S38, S39). HSC later scaled outlines separately from the camera
  ([9ceabf31](https://github.com/HactarCE/Hyperspeedcube/commit/9ceabf31)). A very large puzzle first crashed on a limit of
  the graphics card, and after the fix could be drawn incompletely with only a log line
  ([c3d7aa0a](https://github.com/HactarCE/Hyperspeedcube/commit/c3d7aa0a)).
- **D03 now (read).** The linked Local and Global views answer the main problem by design. Dimmed and hidden pieces are not
  picked, decided in the core. The core draws three levels of opacity where ADR-D03.20 asks for continuous ones (K2).
- **Check.** At full density: outline width at fit zoom and at native size, picks at each visibility, an empty view, conflicts
  still showing, every sticker drawn, and an unchanged state hash.

### H8. Filters

- **HSC.** Its best surface. One click gives 343 of 1,776 pieces, the drawing, the count and the expression change together
  (S20 to S22), and the rest stays faint as context. In main one rule holds both the text and the boxes, says in pieces or
  stickers what it matches, and shows how many matches an earlier rule already took (M15).
- **D03 now (read).** The preview already shows the expression, "N of M pieces", the way of combining and the revision, and refuses
  an old count. It works on sample data for a bound Jumble state only; D03-C-09 wires the engine. Load refuses a filter whose
  saved state digest differs from the present one, so a saved filter may fail after the next twist.

### H9. Long operations

- **HSC.** Loading a puzzle from the catalog leaves the catalog in front; only the title of another tab changes (S34). With the
  puzzle in front the old picture dims under a label (S37). Neither shows progress or a way to cancel. Main names the task.
- **D03 now (read).** On sample data a ring with Cancel sits on the panel's tab and late results are discarded. No busy sign was
  found for real twists.
- **Limits.** A rollback of several steps commits each step (CM.20), so an interrupted one rightly keeps the steps already done.
  D03's ring stays: dimming the main pair would read as "filtered out".

### H10. Narrow and large

- **HSC.** The preset editor is cut off at its default width on a 2560 x 1440 screen (S04), and main's About panel is cut off
  sideways (M04). Releases zeta.6 to zeta.12 repaired panes without scroll bars, sidebars that grew by themselves and icons that
  vanished in the light theme.
- **D03 now.** Seen running: at 1280 x 720 and normal scale the Appearance panel is already too narrow for its own slider, and
  the top bar's right end is cut off (section 7). Read: the display scale changes only when a mouse drag of that slider ends, so
  the keyboard cannot apply it, although ADR-D01 asks for a keyboard path to every command.

## 4. Deferred: decide with evidence

| Idea | HSC | Why not now | What decides |
| --- | --- | --- | --- |
| The solver orders their own saved filters and steps through them by key | Next and Previous commands since [1.0.2](https://github.com/HactarCE/Hyperspeedcube/releases/tag/v1.0.2); sequences in 2.0 (S03 shows only an empty list) | D03's filters live in memory, work only with Jumble and may not load after a twist. In the first round Claude and Gemini would have built it and Astra would not; after the cross-check all three defer it | Run 1's logs: build it if three or more saved filters are applied again in the same order at least three times in one task |
| Any, must and must-not switches that write the typed expression | Three-state boxes and text with the same meaning (S20 to S22, M15) | A second click turns "must" into "must not" without a word. Until December 2026 the conversion could erase colour constraints ([81ba11a1](https://github.com/HactarCE/Hyperspeedcube/commit/81ba11a1)) | A short test: can a newcomer type three simple filters with the F1 card in five minutes? |
| A reset for each changed setting | An arrow beside most values (S08 to S10) | D03 marks changed settings already. The Appearance panel, the tuning knobs and the key bindings lack single resets | Room in art and refinement |
| One line at the first start that points to Learn and the key map | A long warning dialog (S00) | D03 has 22 levels, but six fixtures are blocked, so the line could lead to a level that does not work | Level 1's Try works on the real backend |

**Antigravity's answer.** It agrees on silent keys, tabs that cover the puzzle, hover cards that take clicks, thick outlines at
high density and unsaved work. It differs on four points:

- **Filter sequences** are its second most valuable idea, at about a day. It could not know the limits of D03's saved filters. Its
  own warning, that a solver may not see why a piece is hidden, supports waiting for run 1.
- **A twist queue that speeds up** is its fourth. D03 has it already (ADR-D01.55, with credit to HSC; read in the shell's motion queue).
- **Turning the view back when a twist key is pressed** is its sixth. Not adopted: it moves the solver's view without being asked,
  and its answer names that risk. D03's own answer, Reset view on the R key, is not wired yet and belongs to wiring round 1.
- **A lower rendering resolution during fast motion** is its eighth. Not adopted: a result at reduced resolution cannot pass
  the frame-rate gate, and thin outlines are expected to suffer first. No picture compares the two.

## 5. Leave alone

These are D03's rules. Where the build still breaks one, the rule is protected, not the present build.

1. **The linked Local and Global pair stays in view while a tool is open.** HSC's tools can cover the puzzle when they open in its
   tab group (S13, S14, S28); its sidebar does not.
2. **Each key reports its command, argument and result.** HSC's status bar shows a move count.
3. **Separate move and layout histories, with past states in free views only.** HSC's timeline is not built.
4. **Only members at full opacity in the active pick layer can be picked.**
5. **The Learn ladder and the F1 card never suggest a move.**
   HSC has no written guide to keybinds or filters; it points to videos made for 1.0.
6. **Named key sets chosen by the solver,** with the change announced. Only HSC1's hidden and surviving sets are a warning.
7. **Jumbling.** No puzzle that ships with zeta.12 has a jumbling twist. Main's puzzle files define some, with scrambling disabled for
   now; we have not operated them. D03's cap map, border marks and whole previews have no counterpart in either.

## 6. HSC's detours, and what not to copy

- **Two rebuilds at once.** The first public 2.0 build came without keybinds and recentering, which 1.0 had. In main the
  keyboard still cannot twist (read in its source); moves can be typed as notation (M14).
- **Keybind sets.** The author now calls them complex and unintuitive
  ([project page](https://ajfarkas.dev/projects/hyperspeedcube/)). A set whose name began with a special character was hidden, and
  the last set stayed active across resets. The planned replacement is one list in folders with visible named modes.
- **Layout.** Rebuilt four times: docked settings, floating windows, a tabbed workspace, then a sidebar with presets.
- **Status bar.** It once revealed the solved state in blindfolded mode
  ([1.0.10](https://github.com/HactarCE/Hyperspeedcube/releases/tag/v1.0.10)) and once vibrated so that the puzzle could not be
  used ([zeta.12](https://github.com/HactarCE/Hyperspeedcube/releases/tag/v2.0.0-zeta.12)).
- **Idle load.** Removing a busy loop in November 2026 cut processor use about tenfold
  ([1.0.12](https://github.com/HactarCE/Hyperspeedcube/releases/tag/v1.0.12)). Measuring idle load is a cheap release check.

Not adopted: a flat list of moves (S14 shows one long column; we have 1,200); a stack of filter rules with user-edited styles;
help that exists only while the pointer rests on it (S05); an information card that covers the rows below (S26, it took one of
our clicks); internal data as the puzzle's information page (S32); a style named "Hidden" that stays visible (S07).

## 7. D03 in the running program

The accepted D03 build (commit 2e6dba8c) ran on Windows with Direct3D 12 on the RTX 4080 SUPER, on 23 December 2026: once as a
normal start and three times on sample data, each for 10 to 27 seconds. A script pressed keys and ran commands, and the shell wrote the
text of its screen after each step. The interface was also seen in three pictures, which do not contain the 3D views.

| Question | What the program did |
| --- | --- |
| Undo with nothing left | No message, twice; redo the same. The layout history names itself: "No layout change to undo" |
| Undo from the palette | "Undo: not in this build yet", while Ctrl+Z undid the twist |
| Resume, New solve, Reset view | "not in this build yet" for each |
| A twist key right after the palette closes | Works at once |
| Set Target without a position, sample data | The program chose p0669, then p0853 |
| First screen of a normal start | Two views and side rails of single letters; the mouse help under each view is the nearest guidance. Nothing points to Learn |
| Side panel at 1280 x 720, normal scale, sample data | The Appearance panel opens 140 pixels wide. The middle of its display scale slider lies outside the panel, so a click there opened another panel. The right end of the top bar runs off the screen without a scroll bar |
| Changing the working orbit, sample data | Says "3 roles unset, not undoable": a good example of announcing a loss |

Not tried: losing the window focus while a key is held, a refused Jumble twist, closing with unsaved work, the filter on real data, a
display scale above 1, and the 3D views themselves. The statements marked "read" in section 3 rest on source.

## 8. What was not read or not verified

- `https://dev.hypercubing.xyz/hsc/` does not exist; the documentation site's other pages were read. Three videos, the linked
  screenshots on an image host, one chat thread and one administration page (in part) were not read. Six theory pages were read
  by their headings, and of 463 filter presets only the first 70 names and a few masks.
- In HSC: scrambling, saving, replays, the linter and the layout button were not operated. Main was seen in still pictures and read in
  its source, not operated.
- Commit findings partly rest on messages. HSC's own reasons come mostly from its author and a few expert solvers.
- Nothing here is performance evidence, and no learning outcome was measured.

## 9. The questions, and the owner's answers

The owner took the recommended option of each on 23 December 2026.

1. Do H1 to H10 become candidates of the K2 plan at the steps named in section 2? Recommended: yes.
2. What does a row that is still unbuilt say to a solver? Recommended: a plain reason without K2's row name, which needs a
   reading of ADR-D03.2 and ADR-D03.44.
3. Do camera and view-filter steps enter the layout history (ADR-D01.14) or stay outside it (CM.20)? Recommended: outside for
   1.0, with Reset view wired; that amends ADR-D01.14.
