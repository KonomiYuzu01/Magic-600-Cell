# K2 entry: the backend inventory

Status: source reading of 24 December 2026 on main at `28f273e1`, for step 0 of the [K2 plan](k2-plan.md). Nothing was built or
run for it, and **no cost was measured yet**, which step 0 also asks for. Rows marked (checked) were read a second time by the
integrator; the others are one reader's findings.

Short names: CMD is `rust/c600-command/src`, HOST is `renderer/bridge/host/src`, SH is `renderer/shell/project`, LL is
`tools/looklab/app`.

## Main finding

Most engines exist. The product host installs almost none of the services that the interface needs, so many rows answer
`row_not_built` although the code behind them is there. Wiring round 1 is mostly host work: installing services, returning their
data and refreshing the picture.

## The parts

| Part | Backend | Shell today | What connects them |
|---|---|---|---|
| State, twists, undo, sessions | Built (CMD/layer.rs, `rust/c600-session`). Not built: `session.new`, `resume`, `reset`, `practice` | Real twists, undo and redo. The History dock keeps its own list (SH/ShellChrome.cs:1177-1196) | Resume; the journal's pages for History |
| Logs and documents | Built, except logs with Jumble on | Sample data (SH/D02/ShellDocuments.cs) | The host never calls `set_documents` (CMD/layer/documents.rs:62) |
| Macros and protection | Partly: preview, execute, orbit protection, policy and `macro.save`. Recording needs a recorder. `macro.filter`, `compose` and `file.macro.*` have no code | Library, rail and draft are sample data; sessions start unprotected (HOST/turns.rs:440) | A recorder, a provenance reader, protection controls |
| Filters and queries | Partly: preview, apply, `set.save`, `structure.compare`, `structure.layer`. `filter.edit`, `save`, `load` and `structure.find` have no code | Counts come from sample poses (LL/Chrome/Model/PieceFilter.cs). Styling each piece reaches the core | The host does not link `c600-repr` |
| Camera, layouts, keymaps | Partly: `workspace.set` and layout undo. No handler found for `file.keymap.*` | The camera is real; layouts live in memory (LL/Chrome/Model/LayoutKeeps.cs) | A provenance reader, stored layouts, a load at start |
| `.6cs` | Built: check, run, completion, diagnostics | The real editor is a separate panel behind a switch (SH/Shell.cs:466); the frame's editor, console and command bar are sample data | The real library behind the frame's editor |
| Jumble | Engine built; on, off, twist, word commit and repair list are rows. `jumble.survey`, `observe`, `covers` and `nu` have no code | Real twists, previews and word commit; readouts and repair lists are recorded samples (SH/D02/ShellJumble.cs) | Live queries and their data |
| Research | Eleven rows built; imports and runs stay in memory | Sample or empty (SH/D02/ShellResearch.cs) | The host does not link `c600-research`, which refuses a solving session |
| Drawing and picking | Built for both puzzles | Real | Little |
| Import from 0.4 | Built as the command-line tool `c600-import` | None; the product build does not ship it | An entry point, and opening the result, which needs resume |

## The six flows

Defined in the decisions of [22 November](../../wiki/decisions/owner-decisions-2026-11-22-design-art-path.md) (1 to 5) and
[26 November](../../wiki/decisions/owner-decisions-2026-11-26-log-flow.md) (6).

| Flow | Today |
|---|---|
| 1. One cap twist with preview and commit | Partly real |
| 2. One block, orbit first, under protection | Sample data |
| 3. Write and run a `.6cs` macro | Partly real |
| 4. Jumble repair | Partly real |
| 5. The research output panel | Sample data |
| 6. Logs and documents: create, save, compile, open, import | Sample data |

## Risks, largest first

1. **A solver cannot continue a session.** No row resumes one, the launcher refuses an existing folder
   (`renderer/shell/launch.py`, `check_out`), and the token secret is a fixed draft value (HOST/turns.rs:87). (checked)
2. **The picture can go stale after a commit.** `m6h_invoke` hands the new revision to the picture only for the two Jumble rows
   (HOST/lib.rs, `moves`), so any other committing row that goes that way would need the same step. (checked in the source, not
   reproduced)
3. **Missing services.** With no document, recorder, provenance or view service in the host, those rows refuse, and no export
   returns journal pages, records, filter previews or repair lists.
4. **Jumble panels work only on recorded states**, which they recognise by digest.
5. **Research and the solving session exclude each other.** Flow 5 needs a design decision first.

Two smaller defects were read, not reproduced: History would show a commit from the console as a redo (SH/ShellChrome.cs:1186-1195),
and the correctness check at closing fails after any undo (HOST/turns.rs:1080).

## Preconditions outside the wiring

- **ADR-D03's device sitting is open.** The owner ruled that wiring starts after it passes
  ([decision](../../wiki/decisions/owner-decisions-2026-12-09-d03-acceptance.md)).
- **The gate tools were written for the RTX 4070 Laptop GPU's machine.** The memory-clock check has a stock value for each GPU now, with a
  test, and the run's finalizer expects the RTX 4080 SUPER unless another card is named. The capture scripts also insist on an administrator shell; whether a member of Performance Log Users can capture is not
  tested yet.
- **Two works need their own acceptance as render-core interface changes**, beyond the six accepted on 9 December: the certificate
  glyphs (D02-16) and the scene materials.
- **Filters are more than wiring** (H8): the stored filter knows only `structure.layer`, and LP6's exit packet marks the filter rows
  for redesign.
