# K2 wiring round 1: the design and its packages

Status: plan of 24 December 2026 for step 3 of the [K2 plan](k2-plan.md). Codex Astra and Claude each wrote a
design from the [inventory](k2-backend-inventory.md) before reading the other's; this page is the result. Sizes are Astra's estimates.
The customisation layer is built with it ([decision](../../wiki/decisions/owner-decisions-2026-12-24-k2-planning-first.md)). P0 and P1,
then P2, P3, P8 and C1 start before the owner's picks are done; the other packages, and every icon, layout, look and wording, wait for
them ([decision](../../wiki/decisions/owner-decisions-2026-12-24-k2-wiring-now.md)). The picks came on 25 December 2026; what they add is in
"What the picks add" below.

## What both designs found

- The engine's services exist as production code: `DocumentStore` and `JournalRecorder` (`rust/c600-session`), `ModelViews`, the
  provenance `Reader` and `ActiveVersions` (`rust/c600-tools`). The host links both crates and never installs them.
- Reopening a journal works already (`Turns::reopen_with` in `renderer/bridge/host/src/turns.rs`), but only for a build fixture.
- The shell has the seams for real data: `IDocumentStore`, `IDocumentCompiler`, `IJumbleSource`, `ICardReader`, `IResearchSource`.

## Decisions

1. **One place refreshes the picture.** After every invocation, posted key, finished job, playback and recovery, the host compares the
   session, epoch, mode and state digest with those before. Only a changed mechanical state goes to the adoption worker; protection,
   workspace, histories and previews refresh on their own. A list of row names is not extended. A durable commit whose picture fails
   stays committed and visibly awaits recovery; the command is never sent again. History in the shell follows the returned result, not
   the pressed keys.
2. **One function installs all services**, on creating and on reopening a session. The editor uses the same document contents. Work that
   takes long leaves the frame thread; changes to the state stay in one order.
3. **A session has its own lasting folder**, apart from the diagnostics of a run. Resume locks and replays the journal, checks identity,
   profile, menu and head, and starts the picture from that head. New and reset need a confirmation and a recovery point; practice is a
   separate full-model session. Every switch retires old jobs, tokens and previews. The token secret is fresh for each launch and comes
   from the operating system. The press-by-press closing check stays for measured runs only; a solver's session compares its head with
   the reopened journal.
4. **Jumble panels read the live state.** Totals and cap facts come from an immutable snapshot of the current head, menu and protection.
   The solver names the cap before a repair list runs, and the list keeps the kernel's neutral order. Nothing is picked for the solver.
5. **Research gets a separate session** with the research profile in the same process. The profile check is not relaxed, and grants,
   tokens, words, previews and answers never cross into the solving session.
6. **A `.6cs` result keeps its origin.** The editor's run goes through the child process with the real bridge, and the proposal reaches
   the preview with its source. Today it runs without a host and passes bare letters
   (`renderer/bridge/editor/src/lib.rs`, `execute`), which the policy overlay OV-5 cannot attribute.

## Where the designs differed

| Point | Claude | Astra | Taken, and why |
|---|---|---|---|
| What triggers a new picture | A changed revision or digest | A changed mechanical state only | Astra's: a protection edit changes the revision and would redraw for nothing |
| Order | By service | First one complete solve flow, then the rest | Astra's: it measures the pace on a real flow early |
| `.6cs` origin | Not seen | A blocker for flow 3 | Astra's: confirmed in the source |
| Checkpoint names | Not seen | Any read error counts as a free name | Astra's: confirmed (`rust/c600-session/src/documents.rs`, `checkpoint`); a file that cannot be read could be overwritten |
| Filters | A package of their own, largest risk | Inside the block flow | Astra's place; the stored filter's redesign is decided at that package's start |

## Packages

| Package | Content | After | Lines |
|---|---|---|---|
| P0 | R1 to R7: no answer in a hint, no picked target, no stray typing, confirmed orbit switch | - | 350 to 650 |
| P1 | Decision 1, and one route for availability and results | P0 | 800 to 1,300 |
| P2 | Decision 3; checkpoint names (H2, part of H3) | P1 | 950 to 1,600 |
| P3 | Decision 2 | P1 | 650 to 1,050 |
| P4 | Flow 1 end to end: preview, commit, undo, Reset view, History buttons (H1, H4, H5) | P2, P3 | 900 to 1,500 |
| P5 | Flow 2: one block, orbit first, under protection; macros, recording, filters (R8 to R10, H8) | P4 | 1,100 to 1,900 |
| P6 | Flow 3: decision 6 | P1, joined after P4 | 1,100 to 1,900 |
| P7 | Flow 4: decision 4 | P4 | 1,000 to 1,700 |
| P8 | Flow 5: decision 5 | P1, joined after P2 | 650 to 1,100 |
| P9 | Flow 6: documents, logs and import | P2, P3 | 850 to 1,450 |
| P10 | Acceptance: the flows and the reference scripts without sample data, the 26 look-only parts, deferred minors | all | 600 to 1,100 |
| N1 | Mathematical names: calculation, copy and reading back (below) | P1; its display after the picks | not estimated by Astra; 600 to 1,000 by Claude |

- P1 owns the shared bridge declarations and the central C# dispatch, so that later packages do not meet in the same files. After it, P2,
  P3 and P8 run side by side; after P4, P5, P7 and P9 do.
- P4 is the first milestone. Its measured size and time re-estimate the rest, and the owner sees the result.
- A builder works in its own worktree. A model that did not write the change reads it before it merges.

## The Jumble entry and two names, added on 24 December 2026

The owner [approved](../../wiki/decisions/owner-decisions-2026-12-24-jumble-entry.md) both. They are parts of existing packages:

- **P2** creates a new session with the puzzle that the solver chose, standard or jumbling, through `jumble.on` at its start; reopening a
  session keeps it. The choice has a command row and no surface of its own yet.
- **P4** or the first package after the picks draws the choice as picked.
- **P7** and **P8** keep solving Jumble and research data apart in their rows and panels; the words come with the picks.

## Mathematical names (N1), added on 24 December 2026

0.4 names a cell by its pole in golden-ratio coordinates, an orbit by its incidence structure, and a slot, position or piece by a versioned
address that can be copied and read back (`work/experiments/magic600-04/mathematical_names.py`, `incidence-address-v1`). 1.0 kept the feature
on paper only: rows U2-038 to U2-044 of the [dispositions](dispositions/dispositions.md) and the rows `view.names` and `object.copy`, which no
code serves.

- **Not touched by the picks:** the calculation in the engine's layers, checked over every position and slot of the model, `object.copy` in
  both forms, and reading an address back. The written form is [notation.md](notation.md) and [notation-names.md](notation-names.md), decided
  by the owner on 24 December ([decision](../../wiki/decisions/owner-decisions-2026-12-24-notation-form.md)); 0.4's is input only. A stale, partial
  or ambiguous address is refused, never guessed. A position's address says nothing about its occupant, and a region word is not a setup.
- **Waits for the picks:** where and how a name appears (`view.names`, inspector, lists).
- Canonical ids, labels and the model identity do not change. Colour names a class, never one cell or piece
  ([2 October](../../wiki/decisions/owner-decisions-2026-10-02-design.md)).

## The customisation layer, in the same round

Scope and sizes are those of the [decision of 11 December](../../wiki/decisions/owner-decisions-2026-12-11-customisation-overlay.md),
about 10,000 lines with tests. Each part starts as soon as the wiring it stands on has merged.

| Package | Content | After | Lines |
|---|---|---|---|
| C1 | The overlay file, its damage handling, safe mode (Shift held at the start), and the kernel's digest check at startup | P1 | about 4,000 |
| C2 | The library's layout, density, keymap and theme functions on command rows | P1 | about 1,500 |
| C3 | Forking and reverting a built-in `.6cs` module | P6 | about 1,000 |
| C4 | The solver's own view in a panel slot, with the second batch of script customisation | P6 | about 1,000 |
| C5 | ADR-D01.4 held against overlays, the overlay's digest in run records, the tests and one product-window script | C1 to C4 | about 2,500 |

C1 and C2 touch the layout and keymap code that P4 and P5 use, so P1 also fixes who writes those files. No part
moves behind 1.0 to meet a date ([24 December](../../wiki/decisions/owner-decisions-2026-12-24-no-deadline.md)), so C3 and C4 stay in this round.

## What the picks add, 25 December 2026

The behaviour is in section 2 of [k2-picks.md](k2-picks.md); this is who builds it. A builder reads both. The look waits for the art round:
until then the parts below use the present look.

| Package | What it takes from the picks |
|---|---|
| P2, window, in a pull request of its own after the window half | The order of Esc. Single keys go to the chosen view. Dragging from the selected piece gives a reference. A drag on a cap leaves a preview |
| P3, window | Closing names each thing that would be lost. Texts belong to a document and not to a window, so that a second window can edit them later |
| P4 | Commit up to the step shown, checked again as a word of its own. The next commit takes over the picture. Undo turns back, half turns too; a jump jumps. First the outline, then the result. Refusals stand where the hand was. The view under the hand stands still. Each history entry keeps its time and its origin |
| P5 | A number shows the pieces that it counts. A group of orbits, apart from the working orbit. Conditions "orbit" and "near a cell" and both together. The four buttons at a piece. The tile of a macro, stored, exported and imported with it |
| P7 | The 59 turns by kind, around the cap, named by cap and axis. The reason stands over the whole group |
| P9 | Import from 0.4 in the session menu only |
| C2, window | The number of own changes with a list and a way back. By hand: tried first, written on "keep", and undone together with what was written. A script line after dragging a panel. Shift held at the start |
| C3 | A copy of a built-in tool replaces it only after its differences were shown |
| P10 | A check that fails when a control can be seen and its command has no backend |

**Order since 28 December 2026** ([decision](../../wiki/decisions/owner-decisions-2026-12-28-run-1-order.md)): the program's parts before run 1 come first, and packages are cut by
task: one package owns a short task from the engine to the window and its record, and it is done when a script plays that task from start to end in the real window. The
remaining judges may follow run 1.

**What comes first now** (owner, 26 December 2026: [decision](../../wiki/decisions/owner-decisions-2026-12-26-wiring-priority.md)). What a pick alone asks for waits
until run 1 is done; what is built already stays. Before run 1 come:

1. What the solver agent uses when it runs: the program's signals to the driver (ready, previews, a window of one size, a quiet end), its private record of
   previews, commits, refusals and frames, the judges of the tasks, `view.open` with the core's picture of an earlier state (M2, M11), the time of a solve,
   macros in a file, the Jumble scramble, scripts on a live state, the drawn views for the Jumbling expert unit, a script's marks on the puzzle itself with
   a click as its input ([the orbit tool](k2-expert-units.md)), and the list of open points.
2. The hooks below, as far as they are missing: an icon and a short name for each command row, one value for solving, looking and display, the events
   that have no source yet, and the states of a sticker in the core.

After run 1, with the art round: the timeline along the bottom, the surfaces of the second window, the replay with its bar, the picture of a solve as a file, the
fourth direction, and the composition of macros. Where the paragraph below says otherwise, this one wins.

**The small part after the packages** (before run 1): the choice of the puzzle on a new session; the fifth layout and the history along the
bottom, in the present look; the second window; the viewing picture for the fourth direction; the record of a solve with its window, replay and
picture, and the map of finished orbits; the start-up of sound, with every event in place and the sounds themselves from the art round.
The window comes in two sizes ([decision](../../wiki/decisions/owner-decisions-2026-12-25-solved-by-labels.md)): the full one when every label is home, and a smaller one when
only the colours are restored, with the number of pieces that are left and marks on them.

**Hooks for the large changes after run 1.** Each package leaves these behind in the parts that it touches, so that the art round and the
findings of run 1 change values and not code paths:

1. *Places.* A panel, a strip or a view gets its place from the layout and never computes its own; its content survives a move.
2. *Values.* Colours, corners, strokes, type sizes, times and sounds come from the theme's tokens. A wired part holds no literal of these.
3. *Motion.* One function gives the time and the curve of a movement; it knows the speed switch and that the keyboard goes at once.
4. *Events.* One stream says what happened, with its revision: committed, turned back, jumped, preview shown, dropped or out of date, refused, job
   done, piece placed, block joined, orbit finished, colours restored, solved. Light, marks, motion and sound listen to it and to nothing else.
5. *States of a sticker.* Selected, target, wanted, protected, filtered out, just moved and in the way reach the renderer as states, not as colours.
6. *Words and icons.* A control takes its name, its short form and its icon from its command row, so that three steps of naming need no change in a
   panel.
7. *Scenes.* Solving, looking and display are one value that the shell sets and the renderer reads.
8. *Records from now on.* Date and time, the macro used, and the solver's own words are stored with an entry when it is made; what is not stored
   now can never be shown later.

**Wiring round 2** takes what the pick page had put behind 1.0 for want of time, since no date decides scope now: naming a stretch of the
history, editing a copy of a macro block by block, a macro dropped on a cell, and the comparison of the two key sets. The silent film comes after
the three pictures, as picked. Each gets its size before that round.

## The parts that no package owned, 25 December 2026

The packages above were cut by back-end part, and each was counted done when its part was built. Walking one whole solve of the formal tasks
through the window, row by row, found parts that nobody had. They are cut into small packages here and belong to this round.

**First milestone: a person plays a whole orbit on the live solve, under protection, with macros of their own.** Two facts set its order. Each of
the 1,200 turns moves stickers of every orbit, so after the first lock no live turn can be committed: the draft's keys and typed words belong to
the milestone. And an orbit of up to 7,200 positions cannot be finished in practice without the setup search, which exists as a library that the
host does not load.

| n | Package | What it gives |
|---|---|---|
| 1 | hooks | The shared places, so that the others never write one file together; the rows `setup.search` and `setup.row.use` in the command table |
| 2 | roles | The solve remembers the working orbit and two buffers; undo brings them back |
| 3 | setup | For the place that the solver names, the ways there in a neutral order; the solver takes one. Ships only with its PrincipleRecord (ADR-D01.68) |
| 4 | keys | The turning keys can build the draft and leave the puzzle alone |
| 5 | rail | The orbits over the views: how far, which one is worked on, which are locked |
| 6 | orbit | One orbit opened: what is unfinished, and its facts |
| 7 | draft | Prepare, Core and Cleanup, each with a field to type into |
| 8 | strip | Target, wanted piece and buffers with what stands there, and the list of ways |
| 9 | mixed | A new solve asks: solved or mixed |

**After it, in this order:** the script editor and its problems panel in the solver's start; finding a piece by its name; practice from the
present state; the research window's live half; a checked log brought in; the list of solves and the last one at the start; locking one position;
blocks; the check of a draft on its own; checkpoints, files of macros, the kept time of a solve; the rest of the macros and of the Jumble
observations.

**Decided by the integrator.** The two draft rows enter the command table because the accepted ADR-D01.68 asks for them; no other draft row does.
`protection.pick.set` only draws a mark, so the window calls it "marked" and keeps "locked" for what refuses a commit. A Target that was named
before the last commit says so and is never renewed by itself.

## Left out of this round

`macro.compose`, real branches, notebook cells, `structure.find`, logs with
Jumble on, new lessons and any new draft
command but the two above. A control that is not built is not shown (owner, 25 December 2026:
[k2-picks.md](k2-picks.md)); one that is built and cannot act now says why.

## Not verified

Nothing was built, run or measured for this plan. The predicted defects are read from the source and get a failing test first. Astra's
design is call `20261224T095134Z-c4108c0e` (private record).
