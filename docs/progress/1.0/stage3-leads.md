# Stage 3: the outside model's leads, checked in the code

Gemini Neon answered the 26 open questions of the scenario rules and named nine suspected faults on the way. All of it was a lead.

## Nine suspected faults

Each part was looked up in the code of `claude/k2-b` (state of 31 December 2026, `2bf18de7`); where the catalogue player has pressed the row, its line is named too ([stage3-player.md](stage3-player.md)). Nothing was repaired, and no window was run: what a solver sees is read from the code.

**None of them loses saved work, crashes or crosses the human-solve boundary.** One gives a wrong result, in the solve's time (5). Five need a decision or a repair, in this order: 9, 5, 2, 4a, 8c.

| Lead | True? | Decided at | What a solver sees | Weight |
| --- | --- | --- | --- | --- |
| **9** A switch of the solve drops an open preview and running jobs without the warning of a close | **True** for the preview and the jobs. Not for typed words and documents, about which it asks. | A close names them in `renderer/shell/project/ShellAdapters.Services.cs:627`; a switch asks only about `Typed` (`:94`, set in `ShellAdapters.Lifecycle.cs:204`). The preview goes in `Shell.Results.cs:321`, the jobs in `renderer/bridge/host/src/turns.rs:533`. Player: `preview_open/session.new`, `program_running/session.new`. | "Resume" asks nothing. "New solve" asks, but says "The open solve stays as it is" and names neither. | Loses an uncommitted preview and a job's work; both can be made again. |
| **5** `app.exit` goes out before the close dialog | **True.** The exit that is written keeps the unsaved documents and does no harm. The stopped clock does. | `SessionServices.cs:587` sends it, `ShellAdapters.Services.cs:327` asks after it, `rust/c600-command/src/layer/documents.rs:536` stops the clock. | After "Stay" the clock on the screen runs on for a while, then stands paused. It starts again only at the next act, so the time between is not counted. | **Wrong result**, in the solve's time only. To be seen in the window once: close with a preview open, stay, wait, compare. **Repaired in the engine** (`695a0844` on `claude/k2-player-repairs`): only the close itself stops the clock, so the order of the window's calls can stay. |
| **2** With Jumble on, the window refuses the lock, the unlock and the policy | **True** for all three. | Window: `ShellAdapters.Rail.cs:242`, `tools/looklab/app/Chrome/Model/SolveRail.cs:319`, `SolveDraft.cs:453`. Layer: open (`layer.rs:3264`, `layer/roles.rs:269`: "opens with Jumble on too"). Player: `jumble_on/protection.orbit.set`, `.unlock` and `.policy.set` complete. | Locks go on blocking turns, and the solver cannot lift one before they leave Jumble. | A function is shut. The two sides contradict each other on purpose: the rail's tip says "they open here once Jumble is off". Needs a word on which is meant. |
| **4a** `job.stop` is refused in read-only recovery | **True.** | `CommandLayer::mutates`, `rust/c600-command/src/layer.rs:3304`: every row that is no query and no view. Player: `read_only/job.stop`. | A running job cannot be stopped until the solve is opened again. | A function is shut; no document asks for it. **Repaired** (`97ceed60` on `claude/k2-player-repairs`), but for a playback and the job it waits for: their stop writes where the playback stands into the journal, so it stays refused there with its reason. |
| **4b** `object.copy` is refused there | **True** in the layer. | As 4a. Player: `read_only/object.copy`. | Nothing: the window does not offer the row (`Instead.cs`). | None now. |
| **4c** `app.exit` is refused there | **True, and meant:** an exit writes the session (`layer.rs:3301`). | As 4a. | They can leave: the host closes without the record (`renderer/bridge/host/src/lifecycle.rs:1787`). | None. |
| **4d** `file.solve.record.export` says one thing in the palette and another when pressed | **True.** | `layer/documents.rs:474` asks the lifecycle's gate, the press (`:508`) does not. Player: `read_only/file.solve.record.export` completes. | Nothing: the row leads to the record's window. | Inconsistent answer. |
| **8a** `job.stop` is offered with nothing to stop, and refused with the wrong code | **True** in the layer, not in the window, which says "no job is running". | `layer.rs:3271`, `layer/playback.rs:851` and `:855`: `KN5:input.row_not_built` for a job that has ended. Player: `standard/job.stop`. | A stop that comes a moment late can read "not in this build". | Misleading reason. No clause names the right code. **Repaired** (`97ceed60` on `claude/k2-player-repairs`) with the draft code `KN5:stale.job_not_live`. |
| **8b** The host sends codes that are not registered | **True.** 16 codes that begin with `m6h:`, and two drafts of the layer. | Register: `docs/architecture/1.0/language/architecture/13-errors.md`. The scan in `tests/test_language_scans.py` reads `rust/` and not the host. | Nothing: the window shows the words and not the code. | Contract only. List below. |
| **8c** Rows are offered with no solve open, and then fail | **True for six**, not eight: `setup.search`, `buffer.assign`, `target.current.set`, `orbit.switch`, `protection.orbit.set`, `protection.orbit.unlock`. | `ShellAdapters.Strip.cs:191`, `ShellAdapters.Rail.cs:242`: the models exist from the start of the window. | A row that looks usable, then "no session is open". | Annoying. The palette on the start page, printed once, settles the count. |
| **7a** The window never sends `explore.set` | **True.** | `D02/ShellExplore.cs:37`; the window holds back the commits itself (`ShellChrome.cs:392`, `Shell.cs:628`). | Commits pause as promised. | None found. A run with explore on that presses every commit button would settle it. |
| **7b** `file.keymap.apply` runs without `file_check` and `confirm` | **True in form.** No file is read: it picks a set of keys that was loaded at the start. | `D03/RowsA.cs:134`, `:166`. | The keys change, the status line names them, and one undo of the layout takes it back. | None. The table's two gates do not fit what the row does. |
| **7c** History views open with Jumble on, against ADR-D03.16 | **Partly.** The record and the orbit map open. A past state made with Jumble on is refused (`layer/earlier.rs:87`). | `renderer/bridge/host/src/further_views.rs:118` looks at no mode. ADR-D03.16: "History views are unavailable in a Jumble session." | The views open and show. | None. The owner allowed the replay (`docs/wiki/decisions/owner-decisions-2026-12-25-wiring-card.md:34`); the orbit map is not named there. |
| **1a** The settings are written in safe mode | **Partly.** They are written, not overwritten: only the changed places (`OwnSettings.cs:281`). | Meant: `ShellChrome.cs:509`, `tools/looklab/tests/K2SettingsTests.cs:120`. | A look that they choose in safe mode is kept. | None. |
| **1b** A damaged `settings.json` is renamed in safe mode | **True.** | `OwnSettings.cs:50`. | A line says so and names the copy. | None. No text speaks of safe mode here. |
| **1c** Changes of the layout enter the solve's history in safe mode | **True, and meant** (`OverlaySession.cs:554`, `LayoutSessionTests.cs:157`). | `OverlaySession.Layout.cs:129`. | The layout's undo works as always. | None. |
| **3** A torn last record is cut silently, and the solve opens writable | **Not silently.** A copy of the journal is kept before the cut, and the solver is told, at the next opening too if the program ended first. Writable is meant. | `lifecycle.rs:551`, `:644`, `:1531`; `SessionLifecycle.cs:819`; `docs/progress/1.0/language-lp2-plan.md:242`. | "An unfinished step was dropped", with the folder of the copy. | None: the step was never whole. |
| **6** `session.undo` right after a new Jumble solve turns Jumble off | **Not a fault.** The undo goes back over both steps of the start, to the solve before, or to the start with Jumble off where there was none. | `lifecycle.rs:141`, `:1451`; `renderer/bridge/host/tests/lifecycle.rs:1875`. Player: `session.new#undo-new-session`. | They are back where they were. | None. |

Files without a folder stand in `renderer/shell/project/`; `layer.rs` and `layer/` in `rust/c600-command/src/`; `lifecycle.rs` in `renderer/bridge/host/src/`.

The 16 codes of 8b: `cancelled.budget`, `cancelled.session_closed`, `cancelled.superseded`, `job.not_live`, `job.publishing`, `job.too_late`, `job.uncertain`, `jumble.cap_not_misaligned`, `kernel.changed`, `overlay.refused`, `package.not_installed`, `research.open_failed`, `research.open_uncertain`, `research.worker_stopped`, `session.random`, `view.refused`. The two drafts: `KN5:capability.commits_paused`, `KN5:busy.preview_settling`.

## The 26 answers

The 26 questions became 14 that ask for less. Each says what bears on it, and 13 carry a proposal that nobody has decided. They stand in [stage3-scenarios.md](stage3-scenarios.md); the rules with their sources are in `tools/stage3/scenario_rules.json`. 331 command scenarios wait instead of 742, 129 of them only for the code that says that no solve is open.

| Settled by code or document | Still open |
| --- | --- |
| Safe mode answers as the standard context, the solver's own code included. | `safe-mode-own-settings`: does a change made there last? |
| Read-only recovery refuses every workspace edit, the exit and the backup; views, documents, exports and `session.resume` go on. | `read-only-window-rows`, `read-only-other-rows` |
| With no solve open: a new solve, opening one, the exit, the research and the window's own settings and views complete; everything of a solve is refused. | `no-solve-code`, `no-solve-design`, `no-solve-window-rows`, `no-solve-model-queries` |
| With Jumble on: the retained turns and nine retained tools are refused, three rows of locks stay open. | `retained-tools-with-jumble-on`, `history-views-with-jumble-on` |
| With Jumble off: `jumble.off`, `jumble.repair.list` and `jumble.scramble` are refused; so is `jumble.on` while it is on. | `jumble-rows-with-jumble-off` |
| Cancelling without a preview is refused with `KN5:stale.no_fresh_preview`. | `no-preview-code`, `no-job-code` |
| A switch of the solve drops the preview and cancels the job; at the exit the window asks. | none |
| Undo goes back over a new solve, and is refused in a new practice copy. | none |
| A file that was not checked, or that changed since, is refused with its two codes. | `key-set-check`, `explore-code` |

## Rules to read again after the ADR round

ADR-D01 revision 7 was accepted on 31 December 2026, and nothing of it is in this build. The rules still state what the table and the code have. When the round is built, these change:

| Rule | Entries | What revision 7 says |
| --- | ---: | --- |
| `undo-layout`, and the rows `layout.undo`, `layout.redo` | 22 | The layout has no history (ADR-D01.14). |
| `undo-workspace` | 55 | Workspace changes leave Ctrl+Z for a history of their own, `desk.undo` and `desk.redo` (ADR-D01.14, overlay OV-8), and locks stand in neither. |
| `operation.phase.*` and `operation.cleanup.from_prepare` | 52 | One row of steps in the place of Prepare, Core and Cleanup (ADR-D01.66). |
| The question `history-views-with-jumble-on` | 3 | History views become the third pane (ADR-D03.16). |
