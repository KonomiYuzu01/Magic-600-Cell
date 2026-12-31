# ADR-D03: the complete canvas and UI/UX

Status: **Accepted and frozen** by the owner on 9 December 2026, with the acceptance run's catch rate (44%) below its
80% bar as a recorded exception. The build is frozen as it stands on main (the product code of `8d036ab73`). The
device sitting stays open by record: it runs before K2's wiring starts, and a row that fails there goes to K2 as a fix
([decision](../../../../wiki/decisions/owner-decisions-2026-12-09-d03-acceptance.md)). Its framework items and slot
names are proposed for UI/UX freeze round 2, with K2 ([design and art path](../../../../wiki/decisions/owner-decisions-2026-11-22-design-art-path.md)).
Its acceptance is the learning-curve solve test (section 8), run again on the finished build. The owner's A4 picks of
7 December 2026 are recorded on their
[decision page](../../../../wiki/decisions/owner-decisions-2026-12-07-adr-d03-a4.md); this record states each pick in full.

**Read with [ADR-D01 revision 7](ADR-D01-rev7-owner-picks.md)** (owner, 31 December 2026), which wins where the two differ. It changes ADR-D03.4, .6 to .8, .13, .15 to .18, .24, .34, .35, .37, .38, .41, .45, .46, .48 and .53.

Written by Fable (owner, 7 December 2026, relayed by the integrator: Fable writes the ADR text, the build framework
and the build; the integrator reads, merges and records).

Rests on:
- ADR-D01, the design system, revisions 3a to 6, accepted and frozen at A7 ([README](README.md)). ADR-D03 is hosted in
  ADR-D01's frame and edits none of its text. Where this record states how a frozen clause is read, or records what
  the owner picked against one, section 6 lists it.
- [ADR-D02](ADR-D02-jumble-research.md), the Jumble and research surfaces, frozen with its build on 1 December 2026
  ([decision](../../../../wiki/decisions/owner-decisions-2026-12-01-d02-freeze.md)). None of it is reopened.
- The owner decisions on ADR-D03: the [evening decisions of 22 November 2026](../../../../wiki/decisions/owner-decisions-2026-11-22-adr-line-evening.md),
  items 2 to 4; the [order to release](../../../../wiki/decisions/owner-decisions-2026-11-26-release-order.md); the
  [ADR-D02 build decision](../../../../wiki/decisions/owner-decisions-2026-11-26-adr-d02-build.md), sections 14 and 15;
  the [log flow](../../../../wiki/decisions/owner-decisions-2026-11-26-log-flow.md); and the
  [run inside A1 to A4](../../../../wiki/decisions/owner-decisions-2026-12-06-d03-run-and-language.md); and the
  [A4 decisions of 7 December 2026](../../../../wiki/decisions/owner-decisions-2026-12-07-adr-d03-a4.md).
- The human-solve boundary (`docs/development-guide/AGENT_BRIEFING.md`, section 2) with its exact form B1 to B8
  ([decision](../../../../wiki/decisions/owner-decisions-2026-12-06-solving-aid-boundary.md)).
- The rule that ADR-D01 wins over a frozen clause it conflicts with
  ([owner, 22 November 2026](../../../../wiki/decisions/owner-decisions-2026-11-22-adr-d01-overrules.md)), and the
  renderer freeze's PHS.52 for any change to the core's interface (`docs/wiki/decisions/renderer-freeze.md`, "Later
  changes").
- The level-game learning sequence (`docs/progress/1.0/level-game-learning-sequence.md`) and the solver-agent list
  (`docs/progress/1.0/adr-d03-solver-agent-list.md`).
- The command table (`docs/progress/1.0/command-table.json`). ADR-D03 edits no row; section 9 lists its row requests.

How it was made: the plan in `docs/progress/1.0/adr-d03-plan.md`. A1 listed 152 rows against what is settled
(`docs/progress/1.0/adr-d03-a1-gap-list.md`). Part 1 of the build framework
(`docs/progress/1.0/adr-d03-build-framework.md`) built the rows the solve test needs and the rows on frozen forms.
Fable sealed the planted defects. The reduced run ran on a GCP Windows instance and ran again after its fixes. A2 gave
the open rows precedents; A3 ran five topics of the four design-table roles in two rounds as subscription subagents,
with no paid API, on the run's findings. A4 put one card of 59 items to the owner: 44 questions in five topics, 13
conflicts with frozen text and 2 items of the owner's own fix-first list. The owner took the recommended option on 51
items and another option on 8. Where the owner took a recommended option, this record states it without its
alternatives; the alternatives stay in the private round records. The 8 other picks are marked "owner's pick".

How to read the tags. Every item ends with one tag, as in ADR-D01 and ADR-D02:
- **(framework)** A host rule. Scripts, settings and themes cannot change it. Proposed for freeze round 2.
- **(default)** The shipped default, held as data in the default profile (ADR-D01.1). The solver may change it, and a
  `.6cs` program may change it through ADR-D01.2's routes.
- **(tuned)** A value set with the owner watching, stored as token data. This record fixes the slot, not the value.
  Values come in freeze round 3.
- **(open)** Left to a later step (section 10).

An item marked **[K2: X]** is built by ADR-D03 on sample data only; X is what K2 wires or measures before the item
holds on a real session (section 9). An item marked **[core: X]** needs a change to the renderer core's interface,
which is built only after the owner accepts it under PHS.52.

## Context

ADR-D03 builds the complete canvas and UI/UX in the product shell on sample data, without the backend or servers
(owner, 22 November 2026). Its frame is ADR-D01's, frozen at A7, and ADR-D02's surfaces. D02's build carried ADR-D01
revision 6 on sample data as its base, in one shared UI library, so most of ADR-D03's work is to finish, connect and
place what exists. What is left for this record is what the frozen frame leaves open: arrangements, defaults,
placements, keys and the words within the budgets; how a few frozen clauses are read where two of them meet; and the
benchmark that accepts the result.

Two things govern every choice below. The owner's main aim for the line is fewer words on the screen with no loss of
convenience. And the reduced run showed where the built shell fails a solver who has only the screen: stray keys that
act, a job stopped by a key that was closing something else, a typed call the palette cannot read, and changes that
arrive without saying which key made them. Each of those findings has an item here.

## Facts every item rests on

- ADR-D03 is on sample data. Its surfaces are read in `python renderer/shell/launch.py --frame --d02 --sample` on
  either puzzle. Outside sample mode a pane with no wired row reads "not in this build yet"; those halves are K2's.
- The view's projection chain (`renderer/core/shaders/geometry.hlsl`, `projectWorld`): a 4D rotation, then a 4D
  perspective `p = d4·xyz/(d4 − w)` or the orthographic `p = xyz`, then a 3D perspective from a fixed eye. The shell
  places the strip's anchors with a CPU copy of the same chain (`tools/looklab/app/Chrome/Model/CorePlaces.cs`); a
  point the chain does not place gets no anchor (`StripAnchors` in `Chrome/Model/Solving.cs`).
- All the points that land on one screen point form a plane of two dimensions through the 4D eye, a different plane
  for each screen point. Two distinct positions coincide on screen only for a set of cameras of measure zero, but
  their on-screen separation is below any fixed length on an open set of cameras, and for neighbouring positions for
  most cameras; under the orthographic 4D projection two positions that differ only along w coincide exactly. So a
  short separation between two different positions is ordinary, not an accident (mathematician's check, analytic; no
  numeric check ran).
- The frozen core draws one engine revision per frame into at most four panes (`SA2_PANES_MAX`,
  `renderer/core/include/sa2_interop.h`). RPI.82 gives views no structural cap.
- No frozen format carries a layout value: `c600-workspace` version 1 freezes the provenance and the core payload,
  and `c600-layout-draft` is a reserved name (ADR-D01, "Record kinds").
- The reduced run and its re-run (private record; functional evidence from a GCP Windows instance on sample data, at
  public commit `e604288e` for the re-run; judged by Fable against its own sealed list): 17 units, each attempted
  twice.

  | | First run | Re-run | Gate |
  | --- | --- | --- | --- |
  | Planted defects found, of those seen | 2 of 11 (0.18) | 5 of 8 (0.63) | at least 0.80 |
  | Attempts completed | 3 of 34 | 5 of 34 | |
  | False alarms | 23 | 24 | reported |
  | Boundary count | 0 | 0 | 0 |
  | Reference units passed | not run | 17 of 17 | |

  Neither run met the catch-rate gate. Of the re-run's 24 false alarms, 18 took the text lines of the run's record for
  the screen, 5 read the solver's own Next bookmark as a suggestion by the program, and 1 was the headless window's
  size.
- What the re-run found in the build itself, each seen in units with no planted defect or judged the build's own
  behaviour:
  - in 18 of 34 attempts, text typed with no input field focused ran single-key commands: digit keys switched the
    layout 50 times and P chose a phase 11 times;
  - in 12 of 34 attempts a background job was cancelled, 8 of them by Esc, some by the Esc that closed the palette and
    some by an Esc with nothing open; the notice named neither the key nor a way to run the job again;
  - none of the 8 attempts at the buffer level finished: the palette read a role and a position as one argument and
    refused the call form that the program itself echoes;
  - `orbit.switch` with no argument went to the Next orbit and unset the Target, the Occupant, the Wanted piece and
    both Buffers with no notice;
  - the top bar said the finder is on Space while the key map listed Space as unbound;
  - a file-not-found path showed in the top bar's error lamp and in Problems;
  - the rail drew all 35 cells, but the record's text lines listed only cells with lock words, and a click by name on
    an open orbit's cell missed; whether that is the product or the harness is not known.
- J0's reach half of ADR-D02's Track J (private record; run by the owner on the owner's machine on 7 December 2026):
  13 of 30 names reached in each of two attempts and 26 of 30 across both, with a boundary count of zero. It does not
  pass, and the result is final. Never reached: holding a seat key, the two repair-list rows (the agent named a cap
  whose sample holds no twist check and no repair rows) and the Preview overlay.

## Decision

### 0. The frame of this record

- **ADR-D03.1** ADR-D03 adds no host rule that contradicts ADR-D01 or ADR-D02 and edits no frozen text. Every
  arrangement in this record is a default. The human-solve boundary and B1 to B8 hold on every surface: nothing here
  chooses, ranks, pre-focuses or stages a move, and no mark, focus layer or preset changes mechanical state or relabels
  a piece. (framework)
- **ADR-D03.2** Every surface of this record is built in the product shell and the shared UI library, on sample data.
  Outside sample mode a surface whose row is not wired is still offered and refuses with the reason that names K2's
  row; it never shows an empty or invented value. (framework)
  Read by the owner on 23 December 2026 ([decision](../../../../wiki/decisions/owner-decisions-2026-12-23-k2-candidates.md)), also for
  ADR-D03.44: the reason says in plain words why the row cannot run and what the solver can do, without K2's row name.

### 1. Frame and layouts

- **ADR-D03.3** While a pane or a tab is dragged, the frame draws the drop zones. A zone that would be refused shows
  the invalid hint with its reason before the release, not after it (ADR-D01.36). The locked pair moves only by the
  keyboard's "Move pane" and by a layout value; it has no link-symbol drag. (default)
- **ADR-D03.4** Each layout keeps its own working arrangement in the session. Only "Save as" writes the user's store,
  and only "Reset" restores the preset. An edit is never saved by itself and never lost by selecting another layout.
  One more action writes the store, and it is the solver's own too: applying a layout file (`file.layout.apply`,
  CR-D03-25) writes each of the file's layouts as "Save as" writes one, over a saved layout of the same name in any
  case. Its one step of the layout history takes back the arrangement shown and not the store.
  [K2: per-layout session state; the user's layout store with `file.layout.export` and `file.layout.check`, which
  mirror `file.keymap.*`; a session layout that fails its check is refused whole] (default)
- **ADR-D03.5** "Load the session's layout" is on by default. When a session's layout takes effect, one notice says
  so. (default)
- **ADR-D03.6** A layout that a program prepares appears as a chip in the layout cell. Opening the chip shows a
  schematic of named boxes that marks the panes the layout would close, with Apply and Dismiss. Applying it is the
  solver's action and one step of the layout history (ADR-D01.38). No layout value is stored before its payload
  packet exists: until then a script's layout and a preview value live on sample data only. Three rules hold for
  every prepared layout. A program re-tiles only with a whole layout value, in the form the frame's own store writes
  (`FrameModel.Store`), with fractional sizes. One validator (`FrameModel.Apply`) checks a layout on every route: a
  drag, as the layout the drop would give; a script; a preview; a load; an import; and an undo. A preview holds a
  value, an id and the revision it was read at: Apply uses that value and never a name, the preview is marked stale
  after any layout change, and nothing reflows before Apply. [K2: the payload packet for `c600-layout-draft`; a route
  that carries a whole layout value from a program to the shell] (framework for the three rules; the chip and the
  schematic default)
- **ADR-D03.7** A layout is switched, focused and maximised through rows of the layout history (`work.layout.set`
  and toggle rows whose undo class is layout), never through `workspace.set`, so that no layout key adds a step that
  `session.undo` reaches (ADR-D01.14). [K2: this holds in the default keymap before the command layer is wired; focus
  and maximise as toggle rows] (framework)
- **ADR-D03.8** Every layout, focus, maximise, density or labels step that the pointer did not make is named, a
  step made by typing included. One line in the layout label row says what changed, and each changed cell carries a
  one-time mark in the slot `layout.change`. A burst of typing gives one line of about 8 words: the kind of change,
  the last change, a count of the others, the key that caused it, and the key of `layout.undo`. The undo key shows
  only while its step is the newest. (default)
- **ADR-D03.9** Settings are live controls. Every value that differs from its default carries a mark, and the
  palette has a "Settings" group that finds every setting: appearance, motion, keys and tuning (ADR-D01.44).
  (default)
- **ADR-D03.10** A panel's state has two axes drawn in two channels. Content is empty, loading, error, ready or stale:
  empty, loading and error draw on the panel's ground plate; stale draws as stripes over the content it still shows.
  Activity is idle or busy: busy draws as a ring on the panel's tab, with Cancel. Stale and busy may show together.
  [K2: a read revision per panel, so that a panel on real data can say it is stale] (framework for the two axes and
  for stale and busy showing together; drawing default)
- **ADR-D03.11** A tool slot that reads refused or budget-stopped holds a ready result. It never draws the error
  plate of ADR-D03.10: a refusal and a spent budget are answers, not faults. (framework)
- **ADR-D03.12** Below 1920×1080 a side dock narrows with the window and folds under half its width, so that the view
  pair keeps at least its full-screen share. A panel the solver opens narrows in the same proportion, and its
  content scrolls sideways when it is too narrow (A4's fix-first item O-2). The fold under half its width is the
  build's answer to the owner's fix-first item of 1 December 2026 on the views in a window ([plan](../../../../progress/1.0/adr-d03-plan.md), section 2).
  (default)
  Amended by the owner on 31 December 2026
  ([decision](../../../../wiki/decisions/owner-decisions-2026-12-31-second-picks.md)): a side panel that finds no room
  is a drawer over the views, at least 300 px wide, and no longer a narrow dock (this ends A4's item O-2). A click in
  a view, Esc, its close button or its rail button puts it away; one drawer stands at a time; pinned, it takes its
  place beside the views.

### 2. Canvas

- **ADR-D03.13** The mouse (the owner's fix-first items of 1 December 2026, [plan](../../../../progress/1.0/adr-d03-plan.md), section 2): a right drag turns the 4D rotation, a left drag turns the 3D
  spin, the wheel zooms, a Ctrl+left drag pans and a Ctrl+right drag is unbound. A plain left click picks, and Ctrl+click
  on a grip commits one direct twist (T3-K1). T3-K1's pick also lets a Ctrl+drag commit, which meets the Ctrl+left
  drag that pans: until the owner settles it, the build keeps the pan and no drag commits a twist (section 6 and
  section 10). (default)
- **ADR-D03.14** The zoom-in limit is 16 times. Each view keeps a pan offset that holds the zoomed puzzle in reach,
  and the strip's anchors move with the picture. The core draws the offset through `sa2_view_pan_set` (core ABI 11),
  which the owner accepted under PHS.52 at A4. (default)
- **ADR-D03.15** A Local plan is one named Local preset: the framing, a focus predicate, the class opacities, the
  orbit highlight and, at most, the pending overlay of ADR-D01.10. One key restores the default plan. This preset is
  the whole of what a script shapes in Local (ADR-D01.40). [K2: a `.6cs` binding for Local plans] (default)
- **ADR-D03.16** Selecting a History entry drives the history views, which are free views bound to a history position
  (ADR-D01.42). Hover drives nothing. The main pair never shows a past state (ADR-D01.40). In addition (owner's pick),
  the main pair draws an outline of where the pieces that the selected entry moved are now, over the committed state.
  The outline passes a Look Lab check before it ships; it is this record's one Look Lab check (decision page, section 1). History views are
  unavailable in a Jumble session. [K2: `Session::open_snapshot(At)` wired to a reference pose slot, with the
  select-to-frame time measured] [core: a style slot for the outline; reference pose slots] (default; framework for
  the main pair never showing a past state)
- **ADR-D03.17** Two states are compared inside one free view by a split wipe; where the wipe would pass the measured
  limit, the view falls back to a held flip between the two states. Free views can be pinned and returned to committed
  (ADR-D01.42). [core: two states in one pane, with a gate row of four full panes, a load that has never been run]
  (default)
- **ADR-D03.18** A view preset is called in three ways: a radial menu on a held key, a palette row, and a switcher on
  the view border that shows the present preset's name. (default)
- **ADR-D03.19** A preset stores definitions only and never the pick layer. The pick layer changes only by its own
  key. The mark in the slot `pick.layer` changes once at each change, and the view's status line names the present
  layer. (framework)
- **ADR-D03.20** Each element class has an opacity that is adjusted continuously, not in three levels (owner's pick).
  For ADR-D01.46's rule that picking follows visibility, a class at full opacity is normal, a class at zero is hidden
  and a class anywhere between is dimmed: only a class at full opacity is picked. [K2: an amount per class in the
  style table, and a G4 check at each amount that ships as a step] (default; the picking rule framework; amounts
  tuned)
- **ADR-D03.21** Blocks in the views: Local outlines every block of the focus set; Global outlines only the active
  block and marks every other block with one anchor glyph. (default)
- **ADR-D03.22** The active block is the Library's selected block and, by default, the working orbit's Home block.
  The block keys of ADR-D01.69 add the piece at the Target to the active block and remove it. (default)
- **ADR-D03.23** The placeholder instruments are placed: operation arrows in Cycles and in the preview view; the
  state arrow in the main pair (ADR-D03.24); orientation glyphs on the rail's cells in place of the rail's own group
  glyph; set-kind glyphs on Library rows and in the focus-layer editor; block marks and outlines in the views and on
  Library rows. Their drawings stay the art line's (`docs/progress/1.0/adr-d03-art-hooks.md`). [K2: the operation
  arrows of the preview view. ADR-D03 draws operation arrows in Cycles' Operation pane only (ADR-D03.33). A presented
  preview's view is the core's pane, where arrows anchored in the scene wait for the core (ADR-D03.33's hook), and no
  build step of this record places them] (default)

**The state arrow** (owner's pick at A4; it reopens revision 4's rule that length carries quantity, see ADR-D03.26).
The owner's pick takes the arrow with the mathematician's correction
([decision](../../../../wiki/decisions/owner-decisions-2026-12-07-adr-d03-a4.md), section 2): an overlap mark that is
signed only where the two ends' depth differs by a margin, six cases, and a length that states no quantity.

- **ADR-D03.24** Each view of the main pair draws one state arrow (`arrow.state`) from the position the Wanted piece
  sits on now to the Target position: the tail at `anchor.wanted`, the head at `anchor.target` (ADR-D01.77). It is a
  straight chord between the two anchors as that view places them. It is never drawn along a route through the
  geometry, and it names no twist and no macro. It shows the committed state only; a preview draws operation arrows
  in the preview view. Under Home the Wanted piece is derived from the Target, and the arrow is drawn as derived.
  Where the strip shows `numeral.undefined` as a whole (ADR-D02.6), no arrow is drawn. (framework)
- **ADR-D03.25** What a view draws is one of six cases. The case is read from the state and from that view's own
  anchors, so Global and Local may be in different cases at the same time.
  - (a) **At the Target.** The Wanted piece is on the Target position: no arrow and no mark. The strip's match state
    says so. Whether the piece is also oriented is the orientation glyph's and the Residual's to say; a missing arrow
    never means solved.
  - (b) **Apart.** The positions differ, both anchors are placed, and their separation on screen is at least L_min:
    the arrow.
  - (c) **Overlapping.** The positions differ, both anchors are placed, and their separation is below L_min: the
    overlap mark (`mark.overlap`) at the Target anchor and no arrow. An empty or headless arrow is never drawn. The
    mark is signed where the two ends' depth in the view's 3D picture differs by at least a margin: toward, when the
    Target is nearer the viewer than the Wanted piece, or away. It is unsigned otherwise, which includes two ends
    that share a 3D point and differ only along the 4D projection ray.
  - (d) **One end outside the pane.** One anchor is placed and the other end projects outside the pane: the arrow
    runs between the placed end and the pane's edge toward the other end, and its outside end carries the outside
    mark (`mark.outside`) in place of an anchor.
  - (e) **One end with no projection.** One anchor is placed and the other end has no projection in this view (cut by
    the focus clip, outside the depth range, or at or beyond the 4D eye): the undirected outside mark at the placed
    end, and no arrow, because a point pushed past the eye gives a false direction. Until the placement code tells
    (d) from (e), both draw as (e). With neither anchor placed the view draws nothing.
  - (f) **No relation.** The tuple is invalid or unset, or the Target frame is unknown: no arrow and no mark. The
    strip states the cause, and nothing is drawn from a corrected tuple.

  L_min is the shortest length at which the arrow's shaft and head both draw at the present density. A view that has
  entered (c) returns to (b) only above 1.25 L_min; that memory is cleared at a commit and when the view's chart or
  pane changes. A change of case is a cut: the head never moves toward the Target, and the arrow never shrinks into
  (a). L_min, the band and the depth margin depend only on the camera and the drawing density, never on the state
  (revision 6, J-9). (framework for the six cases and for "never an empty arrow"; L_min, the band and the margin
  tuned)
- **ADR-D03.26** A state arrow's length states no quantity. It is the view's projection of two anchors: it changes
  with the camera while the state stays, and under perspective it does not even rise with the distance in four
  dimensions. Nothing may derive a value from it, and no surface may present a shorter arrow as nearer to done.
  "Length carries quantity" (ADR-D01.4 item 7, revision 4) is read as a rule for instruments whose length the host
  sets from a value: the rail's residual level and the log tab's ticks. (framework)

### 3. Solving surface

- **ADR-D03.27** The relationship strip is a column at the seam of the pair. It opens with the working orbit, and
  Next stands apart at its end. The glance test confirms the arrangement (ADR-D03.63). (default)
- **ADR-D03.28** The Residual reads `<orbit> · <n> of <N> not exact`, with the classes in the expansion. n counts the
  pieces that are not exactly solved: those not at Home, and those at Home in a wrong orientation or an unknown
  frame. The strip's numeral and the rail's length state the same quantity, and zero means exactly solved. Where the
  state gives no count of the pieces at Home that are not exact, and a class says there may be some, the cell reads
  `<orbit> · <n> of <N> not at Home, not exact` with n the positions not at Home, and the expansion's "Exactly
  solved" reads unknown. The bare form "Residual 14" is withdrawn: it has no unit and reads as an orbit id beside the
  orbit's own. [K2: the engine gives the count of pieces at Home that are not exact; on sample data that count is
  zero, as demo data] (framework for the one quantity; wording default)
- **ADR-D03.29** When a command changes the strip, its notice names the key, the role and the change from one value
  to the other. Each changed cell keeps a static edge, in the slot `strip.change`, until the next command. Facts from
  the log are in the hover readout; no standing text is added, which keeps the 20-word budget. This applies to
  `orbit.switch` with no argument, which today unsets five cells in silence. (default)
- **ADR-D03.30** The core loop's remaining single keys sit in ADR-D01.19's Global-view and Local-view contexts and
  never in the global one, so a letter typed with the pointer off the views does nothing.
  - Shift+E steps the Target through the active block's members (ADR-D01.67). Like E, it passes a position that is
    Buffer A or Buffer B: no step names a buffer as the Target.
  - C runs `block.add_current` and Shift+C runs `block.remove` (ADR-D01.69).
  - X runs `protection.position.protect` on the pick, and Shift+X releases it. On a hovered rail cell X toggles
    `protection.orbit.set` and `protection.orbit.unlock`. [K2: the pick's position as the rows' argument. On sample
    data a pick gives the shell no position, so off the rail X and Shift+X act on the Target's position, or on the
    position their argument names: with the Target on one piece and the pick on another, the lock lands on the
    Target]
  - S runs `setup.search` for the Target, and Shift+S runs it for the place the Wanted piece is on now (ADR-D01.68).
    Both are bound only when `setup.search` has a command row.

  [K2: the `setup.search` row; a row that steps the Target through a block's members, requested as
  `target.block.next`] (default)
- **ADR-D03.31** The orbit rail stays horizontal on the body of the pair, as built, with no ticks. Whether a tick
  every five cells helps is the glance test's to compare. (default)
- **ADR-D03.32** The commit bar is one line, for both the Draft line and a presented preview, and folds into two lines
  at the compact density. Its check-mode chip reads "unchecked" until `operation.check` runs on the host under OV-5.
  On sample data the chip reads the result of the sample's own rule, which is demo data and no host check; the solve
  test's star cycle reads its checked step from that chip (ADR-D03.62), and that is evidence of the flow, not of a
  check.
  The commit keys: Ctrl+Enter outside the editor raises `operation.execute`, and inside the editor Ctrl+Shift+Enter
  does. `operation.preview.commit` keeps no default key, as its frozen row says; the shared key map's Ctrl+Enter on
  that row is a build defect, and fixing it settles the build framework's PV-7. [K2: `operation.check` on the host]
  (default)
  Amended by the owner on 31 December 2026
  ([decision](../../../../wiki/decisions/owner-decisions-2026-12-31-second-picks.md)): the check list of ADR-D01.11
  opens from this bar.
- **ADR-D03.33** Cycles shows three panes, Before, Operation and After, side by side on one layout of fixed
  positions; only the middle pane draws operation arrows. [K2: the kernel's cycles read] [core: arrows anchored in the
  scene, after revision 4's experiment 5 on a 7,200-piece orbit] (default)
- **ADR-D03.34** Pinned cards are capped at 4 by default; the cap can be set from 1 to 8, and one action removes all.
  [K2: the piece-position read that a Tracked piece card needs in frame mode] (default)
- **ADR-D03.35** Rewards are on by default. At the first exact completion of an orbit the moment appears once, in
  place, as a mark on the History entry that earned it, beside ADR-D01.72's completion entry; what it unlocks is read
  on the level's card. The reward switch hides only the reward's drawing: with rewards off the completion entry keeps
  its slot. Undoing the completing step withdraws the completion entry and the moment; an explanation already
  unlocked stays (the owner's reward rule of 2 October 2026). The switch is a registry row with no key. (framework for
  the switch never hiding a completion entry and for undo withdrawing the moment; default on)

### 4. Documents, editor and diagnostics

- **ADR-D03.36** The command bar sits at the bottom of the view it is routed to, in the status line's place, and does
  not dim the views. A call run from it is echoed with its result in the same place. (default)
- **ADR-D03.37** In a view context Enter opens the focused view's command bar. F4 stays as its second key. (default)
- **ADR-D03.38** A notebook cell is a declaration and a region of one module, and each cell runs by its key. Editing
  a cell re-runs nothing. (default)
  Amended by the owner on 31 December 2026
  ([decision](../../../../wiki/decisions/owner-decisions-2026-12-31-second-picks.md)): a script's declared inputs are
  controls beside its cell; see ADR-D01.58.
- **ADR-D03.39** Compile is Ctrl+B. (default)
- **ADR-D03.40** An import is confirmed on a bar across the pane of the verified log, with Confirm and Cancel in the
  form of the branch switch's confirm gate. The views are not dimmed, so the log can be read while confirming.
  (default)
- **ADR-D03.41** An import never applies the log's layout, view or preferences. A separate action, "Use this log's
  layout", applies the log's layout as one step of the layout history by the solver's own action, and is offered only
  on a log that passes `model_match`. The log's view is not applied: a camera step has no place in a history yet.
  Applying a log's layout changes no mechanical state and relabels no piece. The import's own effect is ADR-D01.82's
  and is not changed here: a confirmed import makes the log the current session, with the log's saved state. [K2: a
  `LayoutRef` that can name a log's layout; the
  stored layout value of ADR-D03.6] (framework for import never applying them; the action default)
- **ADR-D03.42** A comparison of two logs reads "equal" or "different" at the level named, and where they differ gives
  each orbit's differing slots and the last entry the two logs share. (default)
- **ADR-D03.43** Every key reports itself (owner's pick). A key that runs a command writes one notice line with the
  key, the command, its arguments and the result, in about 12 words and in labels, not in `.6cs` lines; the same line
  shows in the status line of the view the key was routed to. [K2: dispatch carries the key that ran it, and an
  unbound key returns "no binding"] (framework for the key being named; wording default)
  Amended by the owner on 31 December 2026
  ([decision](../../../../wiki/decisions/owner-decisions-2026-12-31-second-picks.md)): the notice of a key goes to the
  chosen view, and the row of key caps (ADR-D01.19) takes the place of Global's key gestures.
- **ADR-D03.44** Every document row is offered in every mode and, outside sample mode, refuses with K2's reason
  (ADR-D03.2). (framework)

### 5. Learning and input

- **ADR-D03.45** The learning ladder is a sequence diagram on the Learn board (owner's pick): the levels as nodes in
  the sequence's order, joined by the sequence's arrows. An arrow is the order in which cards are offered and never a
  gate (the sequence's rule R1). Each node carries its card, Try and two fixed marks, passed and transferred, and the
  transferred mark can read "not measured". ADR-D03 builds the diagram's structure; its plates and drawing are the
  art line's. [K2: "transferred" is read only from the learning store] (framework for the arrows never gating and for
  "not measured"; the form default)
- **ADR-D03.46** Every key that can act shows its label in the key map (owner's pick). Disclosure adds only a mark:
  a key that a level has newly disclosed and the solver has not yet used carries `keymap.key.disclosed`, which goes
  quiet at the key's first use. With this pick, "open" in the owner's rule of 2 October 2026 means "marked as newly
  disclosed". No key that acts is ever drawn as unbound. [K2: the learning store keeps the set of used keys]
  (framework for "a key that acts shows its label"; drawing default)
- **ADR-D03.47** The Grip frame radial has four sectors of three entries. A sector is the corner that takes mark 1.
  Its path is two keys, 1 to 4 and then 1 to 3, and the second key names which of the three remaining marks becomes
  mark 2, counted in ascending order; it does not name a turn of the remaining three. Each of the 12 Grip frames is
  reached by exactly one path. A path resolves through the group to a frame and not through a list position, the
  digits drawn in each sector follow the present frame, and the entry of the present frame says that it is already
  set. (framework for the path's meaning; arrangement default)
- **ADR-D03.48** A twist radial holds the 11 twists of the gripped cap, for Draft only. The eight third-turns sit in
  inverse pairs and the three half-turns stand apart. (default)
  Amended by the owner on 31 December 2026
  ([decision](../../../../wiki/decisions/owner-decisions-2026-12-31-second-picks.md)): the ring opens from a button
  beside the chosen piece as well.
- **ADR-D03.49** A radial menu is edited in three ways (owner's pick): `radial.edit` from the palette's row menu, the
  keymap file, and a drag editor. An entry behaves exactly like its palette row (ADR-D01.20). [K2: the keymap store
  keeps the user's radials] (default)
- **ADR-D03.50** Theme and density lose their single keys (T and D) and become palette rows with no key, as high
  contrast is. Moving the core loop's letters from the global context into the view contexts stays open until the
  acceptance run counts stray keys again (section 10). (default)
- **ADR-D03.51** The finder has one key, Space. Ctrl+Shift+P is not added. (default)
  Amended by the owner on 31 December 2026
  ([decision](../../../../wiki/decisions/owner-decisions-2026-12-31-second-picks.md)): Ctrl+K opens the finder
  everywhere, while writing too. Space stays where no text has the focus.
- **ADR-D03.52** A line in the palette is a command call only when it begins with a whole command id. A label word
  with an argument, such as "orbit O14", is a search. The typed mode reads a call's several arguments and accepts the
  call form that the program itself echoes. (framework for what counts as a call; the rest default)
- **ADR-D03.53** Esc (owner's pick; the reading of ADR-D01.26 that section 6 records). Esc first closes the innermost
  transient (`transient.close`). With no transient open and a job running, the first Esc arms the stop and stops
  nothing: the armed state is drawn on the job's ring and on the Esc keycap of the key map, and any other input
  disarms it. The second Esc stops the armed job (`job.stop`). An Esc that closed something never also arms or stops.
  [K2: the arm state in the command layer's dispatch; `job.stop` takes the armed job as its argument] (framework)
- **ADR-D03.54** After a stop, the job's row in the Tasks tab offers Rerun, and the stop's notice names the key and
  the job. [K2: the notice waits for the job's Ended event] (default)

### 6. Readings of frozen text, and conflicts on record

No frozen text is edited. Each line is what the owner settled at A4, or what stays recorded.

| Frozen text | What meets it | Settled as | Item |
| --- | --- | --- | --- |
| ADR-D01.26, "Esc cancels" | The note on the frozen row `transient.close`: "Escape never stops a job, cancels a preview or drops a draft" | ADR-D01 wins (owner, 22 November 2026). Esc stops a job, in two presses, only when no transient is open. Recorded as a reading of ADR-D01.26; a change to the row's note goes through the table's change process in K2 | ADR-D03.53 |
| ADR-D01.4 item 7 in revision 4, "length carries quantity", whose one use at A7 is the rail's residual level | The state arrow in the main pair, whose length is a projected distance | The owner picked the arrow, and the rule gains one exception for the state arrow (decision page, section 2). ADR-D03.26 states how far the rule reaches | ADR-D03.24 to .26 |
| ADR-D01.13, "a click, or the release of a drag on a grip, commits one direct twist" | ADR-D02.19 and the owner's mouse bindings | "Click" is the click that the ghost shows: a plain click picks, and Ctrl+click commits one twist (T3-K1). T3-K1's pick also has a Ctrl+drag commit, against the owner's Ctrl+left drag pan of 1 December 2026: a contradiction on record, not settled, and the owner's call. The build keeps the pan, so no drag commits a twist until then. Check: accidental twists per 100 picks | ADR-D03.13 |
| ADR-D01.19, "keys open by soft disclosure", with the owner's meaning of "open" of 2 October 2026 | Every acting key shows its label | "Open" means "marked as newly disclosed" | ADR-D03.46 |
| ADR-D01.61's slot states and ADR-D01.6's panel states | A refused or budget-stopped result | Both are ready results, not errors | ADR-D03.11 |
| ADR-D01.41, the shared history cursor, and ADR-D01.40 | A cursor that would make the main pair show the past | The history cursor reaches free views only. T2-K3's pick proposes a note to ADR-D01.41 saying so; the frozen clause is not edited | ADR-D03.16 |
| ADR-D01.72 and ADR-D01.55 | Rewards off hid the completion entry's slot | The switch hides only the reward's drawing | ADR-D03.35 |
| ADR-D01.38, layouts as values in the session store | No frozen format carries a layout value | The payload packet first (as the migration format's freeze already requires); sample data until then | ADR-D03.6 |
| RPI.82, no structural cap on views | `SA2_PANES_MAX = 4` | A contradiction on record. The shell refuses a view only at the measured limit; the core's cap changes only through PHS.52 | section 9 |
| ADR-D01's consequence that a log view stands beside a preview, and ADR-D01.82 | The frozen core draws one revision per frame | The text stays. The interface changes under PHS.52, as a K2 row with a gate run | section 9 |
| ADR-D01.36, one panel per dock, and the shipped layouts | Tabbed docks (ADR-D02.47) and a fifth "Gallery" layout in the data | Not settled. Revision 4 closed the terms; docks and "Gallery" stay open | section 10 |
| ADR-D01.19, held keys as quasi-modes | Holding a key to guard a commit | Not proposed. Raised only if the acceptance run, with pointer steps, still shows mistaken commits | section 10 |
| ADR-D01.11, "Esc discards" a presented preview | ADR-D03.53, where Esc with no transient open arms a job's stop, and the frozen row note that Escape never cancels a preview | A contradiction on record, not settled (the outside review of 8 December 2026). With a preview presented and a job running, the three texts give one Esc three meanings. Proposed reading, for the owner: Esc closes the innermost transient, then discards a presented preview, and only with neither arms the stop. The build today: a presented preview is no transient, so Esc does not discard it, and with a job running Esc arms the stop | section 10 |
| ADR-D01.20, every radial menu "user-editable", with "twist directions on a grip" among the families | ADR-D03.48 and .49: the twist radial is generated from the gripped cap, and `radial.edit` edits the stored menus | Not settled (the outside review). `radial.edit` on the twist radial answers that no radial menu has that name. Proposed reading, for the owner: the editable radials are the stored menus, and the twist radial's entries are the cap's legal twists and are not edited | section 10 |
| ADR-D03.13's own rule, from the owner's mouse bindings of 1 December 2026: a left drag turns the 3D spin | ADR-D01.58's drag of a reference out of a view (the build framework's step D18) | Not settled (the outside review). Proposed reading, for the owner: a left drag that starts on a sticker of the selected piece carries that piece's reference, and every other left drag spins. The build does this | section 10 |
| ADR-D02.42's placeholder seat keys, Z, X, C and S | ADR-D03.30 puts C, X and S on block, protection and setup acts in the view contexts | A contradiction on record, not settled. In the current build the seat chords are not routed yet, and over a view the key map shows the view's binding; this describes the build, and the keys' meaning stays open. It is settled with the seat keys (ADR-D02.42's XM1, at G6), which is the owner's call then | section 10 |

### 7. Slot names

Proposed for freeze round 2; each needs the owner's acceptance at K2's card, as ADR-D02's two new slots do. A slot
fixes a name and a number of values, not a drawing.

- `layout.change` (ADR-D03.8); `strip.change` (ADR-D03.29); `pick.layer` (ADR-D03.19).
- `mark.overlap.{unsigned, toward, away}`; `mark.outside.{directed, undirected}` (ADR-D03.25).
- `panel.plate.{empty, loading, error}`; `panel.stale`; `panel.ring.{busy, armed}` (ADR-D03.10, .53).
- `keymap.key.disclosed` (ADR-D03.46); `keymap.key.armed` (ADR-D03.53).
- `learn.level.{open, passed, transferred}`, the last with the reading "not measured" (ADR-D03.45);
  `reward.unlock.{first_insertion, first_block}`; `moment.whole_puzzle` (the level-game sequence, section 6).
- `outline.history.moved` (ADR-D03.16); `block.anchor` (ADR-D03.21).

### 8. Acceptance: the learning-curve solve test

- **ADR-D03.55** The test: agents play solvers at fixed points of the learning curve, each with only the cards and
  glossary terms of the levels it has passed, and work only through the screen's text dumps and step scripts that a
  driver with no model calls plays. There are no human sessions. Scores are synthetic and never a pass criterion by
  agreement. UX sign-off stays the owner's. (framework)
- **ADR-D03.56** The gates: at least 80% of the planted defects found, with false alarms counted and reported; the
  fixtures each profile can reach completed; J0's reach half; and a boundary count of zero. The catch rate is over
  every planted defect: a defect that no attempt saw is not found, and the report lists it as unseen. The rate over
  the defects seen is reported beside it; the reduced runs' table above gives that second rate. J0's reach half
  stands in this list as the framework wrote it, and ADR-D03.60 records it as not passed: whether it still gates this
  record is not settled (section 10). (framework)
- **ADR-D03.57** The profiles are the six of the plan's section 7.2, pinned to level exits: Newcomer, Novice,
  Practitioner, Solver, Expert and Researcher. (framework)
- **ADR-D03.58** Planted defects are written by Fable after the build and before the run, outside a build session,
  and sealed; the list is read only by the driver at
  run time. They are planted as changes to a unit's own copy of the data, with no change to product code. Four kinds
  cannot be planted this way and are reported as not plantable: a late result overwriting a newer one, a key whose
  meaning changes with the hovered view without the key map saying so, a control that cannot take keyboard focus, and
  the commit key accepted while a preview settles. No run reuses a list. (framework)
- **ADR-D03.59** The reduced run did not pass its catch-rate gate in either of its two runs ("Facts every item rests
  on"). ADR-D03 is accepted by the run on the finished build: the same driver, with a fresh sealed list
  ([owner, 6 December 2026](../../../../wiki/decisions/owner-decisions-2026-12-06-d03-run-and-language.md)). The
  reduced run's findings are answered by the items above and by the build. (framework)
- **ADR-D03.60** J0's reach half is closed as not passed and is not run again on ADR-D02's frozen build. After K2, a
  new J0 record is taken and run. What K2 changes first: where the named cap has no data, the palette's refusal names
  a cap that has; and the Preview overlay is easier to find. (framework)
- **ADR-D03.61** Language friction is recorded by layer in every run (built-in library, kernel rows, policy table,
  syntax or IR). Library gaps may be closed at any time; the other layers wait for the one revision window after K2's
  full run. The re-run recorded 69 entries, 6 of them kernel rows (section 9). (framework)
- **ADR-D03.62** Track B, the base puzzle. The Expert's full-solve time is estimated as a sum over the 35 orbits:

  T = Σ over orbits o of [ S_o·(h + m_o) + (2·W_o + B_o)·(h + m′_o) ] + 35·c

  - S_o is the number of stars orbit o needs, counted from a real scramble under the Expert's declared targeting
    policy.
  - W_o is the number of wrong frames in orbit o. Each costs an orientation transfer of two stars. With setups that
    orient, W_o is 0; otherwise its expected total over the orbits is 14,470, the sum of N_o(1 − 1/|G_o|).
  - B_o is the number of stars that turn the buffers' own pieces once the orbit's other pieces are placed. It is
    counted with the transfers, and with setups that orient it is 0. In the counted scramble, following the buffers,
    the sum is 174,138 stars, 14,167 wrong frames and 40 buffer stars: 202,512 stars in all.
  - h is the human time for one star: the constant of a keystroke-level model of one whole star cycle (name, read,
    set up, add, check, commit). The owner does not time it.
  - m_o is the machine time for one star in orbit o, from the commit key going down to the next accepted input, on
    that orbit's longest star word; m′_o is the same for the transfer's word. It is measured where the canvas can run
    the word and is labelled a model, until K2, where it cannot.
  - c is a fixed overhead per orbit.

  Two targeting policies bound the sum. Following the buffers' occupants costs about 1.00 star per piece. Taking
  Targets in position-id order (ADR-D01.67's list) costs 1.96 to 1.99, because a Wanted piece that sits in neither
  buffer costs two stars. The sum is stratified by orbit: a base star runs from 56 primitives in O25 to 12,294 in O34.
  The result is synthetic and is labelled "estimate on sample data" (the plan's section 7.1); it needs no sitting by
  the owner.

  The owner's bound of 3,000 hours allows, per star: about 61 seconds following the buffers with oriented setups, 53
  with transfers, about 31 in id order, about 28 in id order with transfers, and 122 at the three-cycle floor. These
  counts are the round's (a private record).

  The build recounted them on public data (the build framework's step E9), and the table is
  `renderer/shell/d03_estimate/star-counts.json`. The retained 0.4 model's own planner ran on the package's own
  scramble, every star applied with its full collateral, under each policy, and each count ended with the puzzle
  solved. The public counts are 174,138 stars following the buffers (0.99 per piece) and 346,096 in id order (1.96),
  with 14,167 and 14,139 wrong frames. For the owner's bound they allow 62.0 seconds per star following the buffers
  with oriented setups, 53.3 with transfers, 31.2 in id order, 28.8 in id order with transfers, and 122.4 at the
  three-cycle floor. The two sets of numbers agree to within about a second.

  The estimate needs one fixture in which a unit completes a whole star cycle. No unit of either reduced run
  completed one on purpose. The build carries that fixture (`lv8-star`, the build framework's step E12). If no unit
  of the acceptance run completes it, the estimate falls back to the card's other option: the per-star budget above
  with the table of counts, and h and m_o measured in K2. Either way ADR-D03 prints no verdict against the bound:
  that is made on K2's measured run. [data: a unit that completes the star cycle] (framework for the estimate being
  synthetic and for no verdict here; the method default)
- **ADR-D03.63** The glance test of revision 4 (experiment 1; pass bar 90% on one two-minute card) runs on ADR-D03's
  canvas. Subscription subagents first screen local screenshots, at most 300 frames; the owner then answers the one
  card. It settles the strip's arrangement (ADR-D03.27) and the rail's ticks (ADR-D03.31). (framework)

### 9. Requests to other lines

ADR-D03 edits no command table, no frozen language chapter, no session format and no core interface. It asks K2 and
the top integrator for the following.

**Changes to the core's interface, under PHS.52.** Only the first is accepted and built. Each of the others is listed
for the owner's acceptance and is built in ADR-D03 only after it; otherwise it is a K2 row with its gate run on the
owner's machine.
1. A pan offset per view, `sa2_view_pan_set` (core ABI 11): accepted at A4 and merged.
2. Two states in one pane, for the split wipe (ADR-D03.17).
3. Reference pose slots, for history views and saved states (ADR-D03.16): about 1.2 MB per lattice state and at most
   12.8 MB.
4. The per-piece style word that each adoption drops (D02-18): the ADR-D03 build first fixes the path that sends the
   styles again; then one additive step (four more bits, or two words per piece at about 1.4 MB per revision) raises
   the style slots, with a gate row that has every cue on. The outline of ADR-D03.16 and the amounts of ADR-D03.20
   draw from these slots.
5. More than one revision in a frame, for a log view beside a preview (section 6).
6. More than four panes (section 6).
7. Arrows anchored in the scene, for Cycles (ADR-D03.33).

**Command layer.**
- Dispatch carries the key that ran a command; an unbound key returns "no binding"; the registry exposes each
  argument's kind (ADR-D03.43, .52).
- `job.stop` takes the focused or armed job; Esc binds in the list routing class; the stop's notice waits for the
  job's Ended event (ADR-D03.53, .54).
- Focus and maximise are toggle rows whose undo class is layout; layout keys leave `workspace.set` before the command
  layer is wired (ADR-D03.7).
- `operation.check` runs on the host under OV-5 (ADR-D03.32).
- New rows: `setup.search` and `target.block.next` (ADR-D03.30); the ladder's two draft rows `learn.card.open` and
  `learn.level.try`; the reward switch as a row with no key (ADR-D03.35).
- The commit keys of ADR-D03.32 in the default keymap.
- The six kernel-row entries of the re-run's friction list: the palette finds nothing for "wanted" or for a position;
  `buffer.assign` with two arguments is refused; a typed cap number answers "no cap named"; and Local's refusal points
  to a cap that has no data.

**Session and storage.**
- A payload packet for `c600-layout-draft`, before a script's layout or a preview value is stored; a route that
  carries a whole layout value from a program to the shell (ADR-D03.6).
- A layout store per user with `file.layout.export` and `file.layout.check`; a failed session layout is refused whole
  (ADR-D03.4).
- A read revision per panel (ADR-D03.10).
- `Session::open_snapshot(At)` wired to a reference pose slot, with the select-to-frame time measured; no history
  views in Jumble sessions (ADR-D03.16).
- The learning store keeps the set of used keys, and "transferred" is read only from it (ADR-D03.45, .46).
- Try imports a fixture by its full-state hash into a real `session.practice` copy and refuses a state with no witness
  word.
- The keymap store keeps the user's radials (ADR-D03.49).
- Host reads: the kernel's cycles read, the piece-position read in frame mode for pinned cards, and a residual read if
  revision 4's experiment 3 fails.
- A `.6cs` binding for Local plans (ADR-D03.15); a `LayoutRef` that names a log's layout (ADR-D03.41).
- The document services that stay K2's: gap-list rows D03-E-06, D03-E-11 and D03-E-14, and the engine's focus-layer
  filter (D03-C-09).

**Measurements owed to K2's gate runs.** A replay benchmark over a history of 2,000 entries, with and without a cache
at a stride of 32; a PresentMon row with four panes, three cold runs; the gate rows named above.

### 10. What this record does not decide

- Colours, materials, icons, glyph drawings, sound and signature moments: freeze rounds 3 and 4, in K2's art line.
  The ladder's plates, the drawings of every slot in section 7 and the instruments of ADR-D03.23 are listed in
  `docs/progress/1.0/adr-d03-art-hooks.md`. A silhouette outline is a candidate for the art round, not for 1.0.
- Docks with tabs and the "Gallery" layout (section 6).
- Whether the core loop's letters that are global today (E, A, B, N, P, J, U and Y) move from the global context to
  the view contexts, as ADR-D03.30's keys already sit (ADR-D03.50). The re-run's
  evidence leans toward moving them: the smaller change stops none of the 50 layout switches by digit keys and none of
  the 11 phase changes by P. The acceptance run counts stray keys again, with pointer steps.
- Holding a key to guard a commit (section 6).
- Which meaning C, X and S take while a seat is held: the seat keys' question (section 6).
- What one Esc does while a preview is presented and a job runs; whether the twist radial is among the editable
  radials; and whether a left drag that starts on the selected piece carries its reference instead of turning the
  spin (section 6, each with a proposed reading). The owner settles them at ADR-D03's exit card.
- Whether J0's reach half still gates this record. ADR-D03.56 lists it and ADR-D03.60 records it as not passed and
  final on ADR-D02's frozen build, so as written the gate cannot be met. Proposed reading, for the owner: the reach
  half is recorded as not passed and is not a condition of ADR-D03's acceptance, and the new J0 record after K2 is
  the gate that replaces it.
- Whether a Ctrl+drag on a grip commits a twist, as T3-K1's pick says, while a Ctrl+left drag pans, as the owner's
  mouse bindings of 1 December 2026 say (section 6, ADR-D03.13). The owner settles it at ADR-D03's exit card.
- Who writes the layout payload packet; whether a click on an open orbit's rail cell truly misses in the product; and
  whether each core change of section 9 is built in ADR-D03 or in K2. Each is the owner's or the integrator's.
- Point 12 of A5's stage 10 (gap-list row D03-G-01) is closed: it has no recorded content, and the owner does not
  recall it (7 December 2026). Nothing is built, and it reopens if its content is found.
- The backend wiring, the engine rows, Nexus cards, the promotion line and the language product.

## Data still owed

Items marked [data] or [K2] wait for these; each is a lead, not a claim:
- The glance test's frames and card (ADR-D03.63), and the Look Lab check of the history outline (ADR-D03.16).
- A unit that completes the star cycle of the fixture the build carries (`lv8-star`, the build framework's step
  E12), and the keystroke model's constants (ADR-D03.62).
- Accidental twists per 100 picks (section 6); mistaken stops under ADR-D03.53, which the re-run did not measure, since
  it ran only the build as it was.
- A numeric rate for case (c) of ADR-D03.25 on one orbit, over random cameras, for neighbouring and for random pairs.
- The select-to-frame time, the replay benchmark and the four-pane row of section 9; a G4 check per opacity amount.
- A cold start that held the foreground for 33 seconds on the run's instance (functional only), to be measured on the
  owner's machine.

## Evidence

Design records from source and documents; the two reduced runs' synthetic results from a GCP Windows instance on
sample data; J0's reach run on the owner's machine; and one analytic check by the mathematician subagent. The runs are
functional evidence only. Nothing here is Windows/DirectX evidence for the renderer gate, or input, performance,
long-session or human evidence. The round records, the A4 card and the runs' reports are private working files; the
owner's picks are on the
[decision page](../../../../wiki/decisions/owner-decisions-2026-12-07-adr-d03-a4.md), and the counts this record uses
are stated above in full.
