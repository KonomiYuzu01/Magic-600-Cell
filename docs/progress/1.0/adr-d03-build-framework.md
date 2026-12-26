# ADR-D03 shell: build-direction framework, parts 1 and 2

Status: revision 3 of 7 December 2026 adds part 2, the build after A4, as section 12: a row for each of the 59 picks,
the steps in order, the owner's sitting and the estimate. Sections 0 to 11 are part 1 as it was built, and section 12
says where it changes them. Part 1, the build rows on frozen forms. Revision 2 of 6 December 2026: the reduced run's
rows and the sealed defects come first (section 0). Written by Fable in a Linux cloud session for the integrator, on the
subscription with no API. Revision 1 is commit `18f4bc40`. It is a framework only: it
accepts nothing and freezes nothing, and it resolves no recorded conflict. Part 1 is built; nothing of part 2 has
started. The integrator's dispositions are in
section 11 (6 December 2026).

Owner decision behind the framework: [25 November 2026](../../wiki/decisions/owner-decisions-2026-11-25.md), item 5:
Fable frames, Opus builds one step per commit, and Fable reviews at checkpoints. For part 2 the owner changed who
builds (7 December 2026, section 12): Fable writes and builds, and the integrator reads, merges and records. The plan is
[adr-d03-plan.md](adr-d03-plan.md); its section 9 names the lever this part uses: start the rows marked `build` beside
A2 and A3. The rows are those of [A1, the gap list](adr-d03-a1-gap-list.md). The model for this page is
[ADR-D02's framework](adr-d02-build-framework.md), revision 2.

The frozen texts are cited and never edited: ADR-D01 (`docs/architecture/1.0/design/adr/ADR-D01-design-system.md` and
its revisions 4 to 6 in the same folder) and `docs/architecture/1.0/design/adr/ADR-D02-jumble-research.md`. Clauses are
cited by number (ADR-D01.36, R4 for revision 4, R5, R6), because several of A1's line numbers have drifted (finding
F12).

Evidence kind: source reading, plus the Python checks named in section 1 as run on Linux. Fable changed no file other
than this one and ran no build, no C# compiler and no product window. Every statement about the code below is a lead
until a test confirms it. Every relative path is from the repository root, except four short forms: `Chrome/` is
`tools/looklab/app/Chrome/`, `Model/` and `Ui/` are its two folders, and `Live/` is `tools/looklab/app/Live/`.

## 0. Revision 2: the run comes first

**The decision, as the integrator relayed it** (owner, 6 December 2026; it has no decision page in the repository yet,
so this page cites it on the integrator's word). The reduced solver-agent run belongs inside A1 to A4, not after the
build:
1. A1, done.
2. Build the rows the run needs (plan, section 7.6), each at the minimum the run needs.
3. Fable writes the planted UX defects in advance and seals them.
4. The reduced run runs on GCP with J0's reach half, while A2 runs.
5. A3's design table takes the run's findings as input.
6. A4's pick page carries the run's results.

**The integrator's answers to revision 1,** applied below:
- A0b is taken.
- F3: D03 builds in sample mode; the halves outside it are K2's.
- D03-P-28: a control acts on the history it shows, and sample mode never reaches the real session.
- C4's placement is accepted.
- D03-P-24: the frozen command table governs. The commit of a presented preview is `operation.execute`, and
  `operation.preview.commit` stays the keyless one-key commit of the solver's own macros.

### 0.1 The new order

| Phase | Steps | Tracks at once | Ends with |
|---|---|---|---|
| 1. Seams | A0, A0b | one session | C0 |
| 2. The run's rows | E1 to E5; A1, A3, A4, A8; C1; D1 | A, C, D and E | CS, the sealing checkpoint |
| 3. The run | E6 on GCP, with J0's reach half | the integrator | the run's report, to A3 |
| 3, beside the run | every other step of section 2: A2, A5 to A7, B1 to B6, C2 to C7, D2 to D5 | A, B, C, D | C1, C2, the gate sitting, C3 |

- Track B has no run row. It starts with phase 2 anyway, since it shares no file with it.
- Phase 2's steps keep the rules of section 1. Where a row needs a choice that belongs to A3 or A4, the step takes the
  most neutral option the frozen text allows, and the choice is provisional (section 0.4).
- The run reads phase 2's merged head. Phase 3's other steps merge after the run starts and never change the build
  under the run.

### 0.2 The run's rows

Plan section 7.6 names seven surfaces. Each maps to rows and steps:

| Surface the run needs | Rows | Step | Built to |
|---|---|---|---|
| The Learn ladder with Try and the practice copy | D03-L-03, D03-L-06 | E1, E2, E3 | Provisional (PV-1, PV-2, PV-4) |
| Keyboard reach for every command through the palette | D03-P-07, D03-L-08, D03-P-27, D03-P-29 | A1, A3, A4 | Frozen form, as revision 1 |
| The key map with disclosure | D03-L-04 | A8 | Provisional (PV-3) |
| Level fixtures loaded in the practice copy | D03-L-06 | E2, E3 | Provisional (PV-4) |
| Text dumps of every surface a profile reaches | D03-T-08 | D1 | Frozen form |
| The fault switch | D03-T-03 | E4 | Planted as data; no switch in the product (section 0.5) |
| A boundary ledger | D03-T-01 | E5 | The driver's own count |
| The base puzzle under the surfaces | D03-C-18, D03-C-02 | C1 | Frozen form; picks need the window lane |
| The driver, the units, the rubric and the report | D03-T-01, D03-T-02 | E5, E6 | Provisional (PV-5, PV-6) |
| The commit of a presented preview | D03-P-24 (part) | A1 | The table's row; the key stays for A3 (PV-7) |

### 0.3 Track E: learning and the run

Track E owns `tools/looklab/app/Chrome/Model/Help.cs` and a new `Model/Learn.cs`;
`tools/looklab/app/Chrome/Ui/LearnPane.cs`;
a new folder `tools/looklab/data/learn/`; a new `tools/looklab/app/Live/RunMode.cs`; `renderer/shell/solve_test.py` and
`renderer/shell/d03_e.py`; `renderer/shell/project/D03/RowsE.cs`; `tests/test_d03_e.py` and `tests/test_solve_test.py`;
`tools/looklab/tests/D03ETests.cs`. A0 creates track E's stubs with the other tracks', and its staging line for the
`learn` folder in `renderer/shell/build_shell.py`.

**E1. The ladder's data and model.** Rows D03-L-03 (part), D03-T-02.
- **Add:** three data files under `tools/looklab/data/learn/`:
  - `levels.json`, format `magic600-d03-levels/1`: `marks` (the words for open, passed and transferred) and `levels`,
    a list in the sequence's order, each with `id`, `name`, `card`, `discloses` (`layout`, `keys`) and `fixture` (an
    id or null);
  - `fixtures.json`, format `magic600-d03-fixtures/1`: `fixtures`, each with `id`, `level`, `state`, `digest`, `task`
    and `answer` (`kind` value or predicate, and its `value`);
  - `progress.json`: the sample store's start, `passed` and `transferred`, both empty.
- **Add:** `Model/Learn.cs`: the ladder's rows, the selected card, the two marks per level, and a read-side check that
  compares a reading with a fixture's answer. Console tests: the order is the file's; a mark changes only after a
  check; the check never names a move.
- **Source of the words:** the level's id, name and skill line from
  [the level-game learning sequence](level-game-learning-sequence.md), sections 4 and 5, word for word (PV-2).
- **Machine:** L for the data's shape (`tests/test_d03_e.py`), F for the model.

**E2. The ladder in the Learn pane, and Try.** Rows D03-L-03 (part), D03-L-06 (part).
- **Add:** the ladder as a third column of `LearnPane`, beside the glossary it has: one row per level with its card,
  a Try button and the two marks. Two draft rows with no key, `learn.card.open` and `learn.level.try` (PV-1). Try runs
  `session.practice`, an existing row, and then opens the level's fixture; every view border carries the practice mark
  the shell already draws.
- **Rule:** the palette always offers every command; a level enables nothing (the sequence's rule R1).
- **Machine:** L, F; the window lane shows the practice mark on the drawn views.

**E3. Fixtures.** Row D03-L-06 (part).
- **Add:** one fixture for each level whose disclosed surface exists in sample mode, authored from the sample states
  the solving surface already has and, for LJ levels, from D02's states. A level whose surface is not built gets a
  fixture with `state` null and the row that blocks it; the report counts it as not built, never as a failed unit.
- **Minimum:** three fixtures per profile of plan section 7.2 that the build can carry; the step reports the count per
  profile, and a profile with fewer is named in the run's report.
- **Rule:** an answer is a value the learner reads or a state predicate. It is never a word of twists, and a task
  never names a move (the sequence's B-7).
- **Machine:** L (shape, digests, the rule's scan), F.

**E4. Planting.** Row D03-T-03 (the build half).
- **Add:** in `renderer/shell/solve_test.py`, `plant(defect, folder)`: copy the data tree (`tools/looklab/data/design`,
  `samples` and `learn`) into the unit's own folder and apply the defect's changes there, with the operations of
  `plant_change` in `renderer/shell/track_j.py`, imported and not copied. The unit runs on that copy as its data root.
  A clean run's defect has no change.
- **Add:** the leak rules of D02's J0: the planted folder's name, the dump and the unit's record never contain the
  words `plant`, `defect`, `fable-` or `clean-`; a test proves it on a synthetic defect.
- **The build never sees the list.** `plant` is tested with a synthetic defect written in the test. The sealed list
  is loaded only by the driver at run time, from a path the integrator gives.
- **Machine:** L.

**E5. The driver.** Rows D03-T-01 (part), D03-T-08's reader.
- **Add:** `python renderer/shell/solve_test.py`, which calls no model:
  - `--unit <profile>/<fixture> --script <file> --out <new folder> [--defects <file> --seed <n>]` plays one unit: an
    agent's step script (the step kinds of `track_j.py`: chord, text, hold, release, wait) against one fixture, and
    writes the dumps and a record;
  - `--lane chrome` or `--lane window` (section 0.6); a unit names the lane it needs, and a unit the lane cannot
    carry is refused before it starts;
  - `--report <run folder>` writes the report: per profile, units completed, operations per task, recoveries, words
    on the screens read and keys used; the defects found against the sealed list, with false alarms; the boundary
    ledger; and the friction list (section 0.7);
  - caps per unit, refused in code: one script and one revision, 400 steps, 12 dumps.
- **The boundary ledger:** for every dump, the count of rows, labels and screen words that choose, rank or suggest a
  move, by D02's word rule in `track_j.py` and by a check that no row was focused or staged on open. The gate is zero.
- **Isolation:** a unit's folder holds only the brief (the cards and glossary terms of the levels the profile has
  passed), the script and that unit's dumps. The driver refuses a brief that names a file outside it.
- **Machine:** L for everything but the play; `tests/test_solve_test.py` runs the scoring on synthetic dumps.

**E6. The reduced run.** Row D03-T-01 (the run).
- The integrator runs it on GCP after CS: about 30 units over six profiles, clean and planted runs mixed by seed, then
  the report. Agents are subscription subagents. J0's reach half shares the machine (plan, section 7.5).
- The report goes to A3 as input and to A4's pick page. Scores are synthetic and never a pass criterion; the gates are
  the catch rate of at least 80%, completion of the fixtures each profile can reach, J0's reach half and a boundary
  count of zero.

**A8. Key-map disclosure** (track A, in phase 2). Row D03-L-04.
- **Add:** a sixth key state in `Model/KeyMap.cs`, disclosed: a key a level has opened and the solver has not yet
  used. `keyboard.disclosure.set`, an existing row, turns disclosure on and off; off shows every key at once. The
  state quietens at the key's first use. Console tests for the three rules.
- **Provisional (PV-3):** the state draws as the bound state with the word "new" until the owner accepts a slot.
- **Machine:** F.

**Changes to revision 1's steps.**
- A1 also moves the commit bar's commit from `operation.preview.commit` to `operation.execute` (D03-P-24, part), with a
  pin that the bar raises the table's row. No step edits `tools/looklab/data/design/keymap.json`.
- A2's direction is settled; its failing check still comes first.
- C1 must also settle what E does on the base puzzle. Under `--d02` the shell gives E to naming a Jumble cap, while
  the keymap gives E to `target.current.set`. On the base puzzle E follows the keymap. This is a lead to confirm
  first, since the Novice profile's units name targets.
- D1's dump lists, for each status pattern on screen, its role and its shape word.

### 0.4 Provisional choices

Each is the most neutral reading the frozen text allows, is marked provisional in its step's record, and is A3's to
revise with the run's findings.

| Id | Row | Choice | Why it is neutral | Revised by |
|---|---|---|---|---|
| PV-1 | D03-L-03 | The ladder is a list in the sequence's order; rows `learn.card.open` and `learn.level.try`, no keys | Order and content come from the sequence; no key is taken | A3 topic 5 |
| PV-2 | D03-L-03 | A card is the level's skill line and its disclosed keys, word for word from the sequence, within 50 words | No new words | A3 topic 5; the art line for plates |
| PV-3 | D03-L-04 | Disclosed draws as bound plus the word "new" | No new slot drawing; the slot stays the owner's | A3 topic 5; K2's card |
| PV-4 | D03-L-06 | Fixtures only where the surface exists in sample mode; blocked levels are recorded | No surface is invented for a fixture | A3 topic 5 |
| PV-5 | D03-T-02 | The six profiles of plan section 7.2 | The plan's recommendation | The owner at A4 |
| PV-6 | D03-T-01 | The rubric of plan section 7.4, fixed in the driver before the run | The plan's text | The owner at A4 |
| PV-7 | D03-P-24 | The bar commits through `operation.execute`; the keymap file is unchanged | The table governs; its only key for the row is a 0.4 record, not a default | A3 topic 3 |
| PV-8 | D03-T-03 | 24 defects, all planted as data, with no fault switch in the product | D02's J0 method; no product code changes for a defect | The owner at A4 |
| PV-9 | D03-P-07 | High contrast is a palette row with no key | No key is taken | A3 topic 5 |
| PV-10 | D03-L-03 | "Transferred" is read only from the progress store and never set by a check; part 1 derives none, so the ladder shows the sample store's value and the run's report says "not measured" | Part 1 has no later real session to derive it from (section 11, item 13) | K2, from the command log |

Rows of the run that stay out even now: D03-L-05 (rewards), and Track B's estimate method (D03-T-04), which the
mathematician checks in A3. The run records per-operation costs; it prints no solve-time estimate.

### 0.5 The sealed defects

- **How they are planted.** As D02's J0 did: each defect is a change to a data file in the unit's own copy of the
  data, with no change to product code. D03 can plant this way because its surfaces read their words, keys, layouts,
  patterns, cards and fixtures from data files.
- **What cannot be planted this way.** Four classes need code and are recorded as not plantable, with the reason the
  report gives: a late result overwriting a newer one; a key whose meaning changes with the hovered view without the
  key map saying so; a control that cannot take keyboard focus; and the commit key accepted while a preview settles.
  Planting them would need a fault switch in the product. Part 1 builds none; if A4 wants these classes, part 2 adds
  the switch in one file under `renderer/shell/project/D03/`.
- **The list.** 24 defects and four clean runs, written by Fable on 6 December 2026: five each on the Newcomer's,
  Novice's, Practitioner's and Solver's disclosed surfaces and two each on the Expert's and the Researcher's, over
  the eight kinds of plan section 7.3.
  - Twelve change files that exist today; each path's present value was checked on `dd89eba8`.
  - Twelve change the three files E1 creates. Fable binds this half at CS to the built files' indexes and words. A
    binding may reword a defect and may never weaken it.
- **Who reads it.** Fable only, until the run ends. The integrator writes the agents' briefs and drives the run, so
  the integrator does not read the list or its bound form (plan, section 7.3).
- **Where the text is.** Not in this repository, and never in a build session's or an agent's reach. Fable sends it
  compressed and encoded (`gzip -9n`, then base64, one line) with its file name and SHA-256. It is stored undecoded in
  the private repository under `adr-d03/sealed/`, and only the run's machine decodes it, at run time: the runner,
  `run.ps1`, decodes it into a temporary file of the run user's own that the driver reads (section 11, item 13).
- **The seal.** SHA-256 of a list as written, UTF-8 with Unix newlines and a final newline:
  - List 1, `8a638396e06fa10c88101819cd8d83cfffc6c640c477330327709d54f6d771af`: void, because it was exposed (below).
    No run uses it.
  - List 2, `b9ac30a25c0407a811329c42fd980129cbbd826f7ee1f3705c39011ce7787e39`: the reduced run's list. Same format,
    the same count per profile, the eight kinds and four clean runs. It repeats no defect of list 1: no same file and
    path, and no same mechanism moved elsewhere. Its first half was checked on main at `d51df483`.
  - After CS, Fable sends the bound list 2 the same way, and its SHA-256 is recorded beside these in section 11.
  - If the owner chooses an acceptance re-run after the build, a list 3 is written then, in the same way.
- **An exposure, recorded** (6 December 2026). Before the rule above reached Fable, Fable sent the list in plain text
  to the integrator's session, and a summary of it in revision 2's report (counts by profile and kind, no single
  defect). The integrator was told at once. The session that received them counts as having read list 1, so list 1 is void, and list 2
  replaces it. The integrator's session has seen nothing of list 2 but its hash.
- **Isolation.** The build sessions get this framework only. The agents get briefs and their own units' dumps. The
  driver reads the list at run time and writes defect ids only into the report, which the agents never see.

### 0.6 Headless and window

The run goes on a GCP Windows Spot VM. The driver has two lanes, and a unit names the one it needs.

- **The chrome lane, headless.** Godot with `--headless`: the frame, the sample mount, the palette, the key map, the
  Learn ladder, the docks, the documents and the editor, with no core, no host library, no GPU and no window. It plays
  the step script through the frame's own key entry and writes `ScreenText` dumps.
  - Lead from the integrator's read of `renderer/shell/project/Shell.cs`: under `--headless` Godot has no rendering
    device, and the shell catches that failure, closes the core and opens only the chrome. So a chrome-only mode may
    already exist. E5's first hour tests that before building anything.
  - If it does not hold, there are two ways to make one. The better is the product shell
    started without its core and host, so that the run reads the product's own `ShellChrome` wiring; `Shell.cs` is
    track C's, so C1 would carry that switch. The fallback is a LookLab mode in `Live/RunMode.cs` that mounts the frame
    and `SampleMount` as `Live/LiveSession.cs`'s checks mount the frame; it does not run `ShellChrome`'s handlers, and
    the report must say so.
  - Scoring, planting, the ledger, the report and every test of them are pure Python and need nothing.
- **The window lane.** The product window through `renderer/shell/d02_run.py`'s launcher. It needs Windows, a
  Direct3D 12 device and a desktop session.

| Needs the window lane | Why |
|---|---|
| Picks, hover and shared selection in Global and Local (D03-C-18, D03-C-02) | The pick is the core's ID pass |
| Naming a Target by pick; the context menu on a pick | They follow a pick. In the chrome lane a Target is named by stepping unfinished positions |
| Status patterns, anchors, marks and the practice mark as drawn on the views | They are drawn by the core; the chrome lane reads only their words |
| Twists on the shell's real session (the Solver profile's exact finishes) | The session is the host library's, opened with the core |
| J0's reach half | Its driver launches the product window for about 40 seconds |
| The gate sitting's rows | Section 2, GS |

- Whether a window-lane unit runs on the VM depends on what the integrator finds: a GPU on the Spot VM, or the
  software adapter. A unit the VM cannot run is listed in the report as not run, with its lane, and waits for the
  owner's machine. A cloud GPU never replaces the local gate; row 11 of the gate sitting stays on the owner's machine.
- Nothing that leaves the machine is private: the VM gets the build, the public data and the briefs. The sealed list
  goes only where the driver runs, and is deleted with the instance.

### 0.7 Language friction

The report records every place where an agent wanted to do something and could not.
- **From the agent:** each script may carry a `friction` list. An entry has the unit, the step, what the agent
  wanted in its own words, what it tried and the screen's answer word for word. Agents have no source, so they name no
  layer.
- **From the driver:** each entry gets a layer by rule, and the integrator may correct it in the report:

| The screen's answer | Layer |
|---|---|
| No built-in name does it; a Library or tool name is missing | Built-in library |
| A row exists and refuses, or no row exists for the action | Kernel rows |
| Refused by capability, by origin or by a preview or commit gate | Policy table |
| A .6cs diagnostic, or no way to write it | Syntax and IR |
| "Not in this build yet", or a sample that holds no answer | Not language: a build gap on sample data |

- Sample mode runs no language runtime, so an entry from it is marked sample. If the language product has a checker
  that runs on a file, the driver may pass an agent's .6cs text to it and record its diagnostics; the integrator names
  that command, and the driver adds no other.

### 0.8 Checkpoint CS, the sealing checkpoint

After phase 2's steps, before the run.
- Fable checks: the run's rows are built to section 0.2; every provisional choice is recorded as section 0.4 says; the
  ladder enables nothing; fixtures hold no word of twists; `plant` leaks nothing; the driver calls no model and
  refuses a third attempt; phase 2's head has a green full-tier run.
- Fable binds the second half of the list to E1's built files and sends the bound list as section 0.5 says. The
  integrator records its SHA-256 without reading it, and compiles the shell.
- Fable does not see the build sessions' transcripts, and the build sessions never see the list.

## 1. Overview

**Shape (34 steps in 5 tracks, 5 checkpoints, 1 run, 1 gate sitting).** Section 0 puts the run's rows first; the
list below is each track's content.
1. A0, the seams: one commit that gives every track its own files to add to, so that no later step edits a shared
   file. Checkpoint C0 follows it, and only then do the tracks start.
2. Track A, registry and reach: the History dock's and the commit bar's actions, the palette, keyboard reach.
3. Track B, the preview and session model: release numbers, the provenance chain, sample preview sources, the tuning
   switch, the truth and negative tests.
4. Track C, canvas and views: the base puzzle's picks, status patterns and anchors, marks on free panes, the status
   line, layout defects.
5. Track D, dumps, documents and editor inputs: the agents' text dumps, document restore and problems, caret state,
   backslash input, drag sources.
6. Track E, learning and the run (section 0.3).
7. GS, the one gate sitting on the owner's machine, after every track has merged.

**Scope.** A1 marks 82 rows as build work. Part 1 takes 53 of them: 21 whole, 23 in part and 9 as a verifying test
only. It leaves 29 out. Revision 2 adds six rows of the run that A1 does not mark as build work (section 0.2). Section
4 maps every one of the 82 and gives the reason for each row or part left out.

**Order inside the tracks.**
- First, the run's rows (section 0.2): track E's steps, A1, A3, A4 and A8, C1 and D1.
- Next, A1's defects to verify early. Each opens with a failing check: D03-P-28 (A2), the layout undo's message (A1),
  D03-P-16 (B2) and D03-P-18 (B1). D03-F-17 (B5) and the widget actions without rows (A1) open the same way.

**The mode part 1 builds in.** ADR-D03 is on sample data with no backend and no servers. Its surfaces are read in
`python renderer/shell/launch.py --frame --d02 --sample --puzzle jumble-off` (Track B's puzzle, 600-cell-Full) and the
same with `--puzzle jumble-on`. Part 1 adds no new launch switch (finding F4), so every run without `--d02` and
`--sample` is unchanged, and measured C9 runs are unchanged. A pane that has no sample content keeps its "not in this
build yet" state without `--sample`; those halves are K2's (the integrator's answer to finding F3).

**Where code goes.** Reuse first, one shared library (owner, 26 November 2026, ADR-D02 build decision, section 15).
- `tools/looklab/app/Chrome/Model/`: every rule. Pure C#, tested by console tests in `tools/looklab/tests/`.
- `tools/looklab/app/Chrome/Ui/` and `tools/looklab/app/Live/`: thin Godot controls and sample wiring. LookLab's
  project compiles both.
- `renderer/shell/project/`: wiring only, a few lines per step. New shell files go in a new folder
  `renderer/shell/project/D03/`. No CI job compiles this project (finding F1).
- `renderer/bridge/host` and `renderer/core`: no change in part 1. The pick calls already serve the base puzzle
  (finding F5). A step that finds it needs a host or core change stops and reports.

**What a step can check, and where.** Builds run in Linux cloud sessions with no .NET SDK, no Godot, no GPU and no
Windows.

| Mark | Check | Where it runs |
|---|---|---|
| L | `python tests/test_renderer_shell.py` (static pins on source; 129 tests, 1 error on Linux, see F2), the track's own `tests/test_d03_<track>.py`, `python tests/test_shared_chrome.py`, `python tests/test_d02_layout.py`, `python tests/test_d02_samples.py`, `python tests/test_d02_words.py`, the Python expectations of a script (section 6), `git diff --check` | The cloud session, every step |
| F | CI's full tier on the branch: the console tests (`python tools/looklab/check.py`) and LookLab's headless Godot lane (`python tools/looklab/check.py --godot`), which compile `Chrome/Model`, `Chrome/Ui` and `Live/` | GitHub's Windows runner, on request (`workflow_dispatch` with `tier: full`), at each checkpoint and before each merge |
| S | `python renderer/shell/build_shell.py`: the only compiler of the shell's own C#. Headless: no window | CI's full tier once step A0b lands; until then the owner's machine, by the integrator |
| W | A scripted product window: `python renderer/shell/d02_run.py --script <name>` | The gate sitting |
| G | A gate measurement | The gate sitting |

- A pull request's fast tier compiles no C# at all (finding F1). So a step's C# is unproven when it is committed. The
  rule that follows: a step writes its console test in the same commit, the track asks for one full-tier run at each
  checkpoint, and a track's pull request merges only on a green full-tier run of its final head.
- `python tools/looklab/check.py` cannot run in the cloud session: it starts with `dotnet restore`.
- The Python expectations of a scripted run are pure Python and run on Linux against synthetic dumps, as
  `tests/test_d02_layout.py` does. The dump itself needs the window.
- Headless results are never Windows/DirectX, input, long-session or performance evidence.

**Every step.**
- One step per commit. The commit message names the rows and the checks that ran, with their marks.
- Run the L checks. Add the step's static pins to the track's own `tests/test_d03_<track>.py`, never to
  `tests/test_renderer_shell.py` (a shared file; A0 owns its one D03 change).
- A defect step commits its failing check first, in its own commit, with the failure recorded in the message. If the
  check passes, the defect is not there: record that, keep the check, and skip the fix.
- New user-visible words and new default keys are not invented. A word comes from a frozen clause, from
  `tools/looklab/data/design/screen-words.json` or from a control that already shows it. A row that has no id in
  `docs/progress/1.0/command-table.json` is a draft row with no key (section 5).
- Round 3 values stay labelled placeholders; icons stay tier 1 glyphs.
- The product rules hold in every step: no path chooses, ranks, pre-focuses or stages a move; a filter, a focus layer
  or a mark never changes mechanical state; the 600-cell-Full profile and `assets/manifest.json` are untouched.
- Subagent rules of the sprint apply: a writing task in its own worktree, package-level quiet commands, the same
  error twice stops and escalates, `cargo clean` after any Rust build.

## 2. Tracks and steps

### File ownership

No two tracks edit the same file. Track E's files are in section 0.3. A0 lands first and is the only step that touches
the shared files in the third
column on behalf of the other tracks.

| Track | Owns | Shared files it owns after A0 |
|---|---|---|
| A, registry and reach | `renderer/shell/project/ShellChrome.cs`; `renderer/shell/project/D03/ShellRows.cs` and `RowsA.cs`; `tools/looklab/app/Chrome/Model/Commands.cs`, `KeyMap.cs`, `Appearance.cs`; `tools/looklab/app/Chrome/Ui/CommandPalette.cs`, `SessionPanels.cs`, `AppearancePanel.cs`, `KeyMapPanel.cs`; `tools/looklab/app/Live/SampleMount.cs`, `LabDemo.cs`; `renderer/shell/d03_a.py`; `tests/test_d03_a.py`; `tools/looklab/tests/D03ATests.cs` | `tools/looklab/tests/Program.cs`, `tools/looklab/app/Entry.cs`, `tools/looklab/lane_d03.py`, `tools/looklab/check.py`, `tools/looklab/data/design/command-rows-d03.json`, `renderer/shell/build_shell.py`, `tests/test_renderer_shell.py` |
| B, preview and session model | `tools/looklab/app/Chrome/Model/Session.cs`, `Boundary.cs`, `PreviewRequest.cs`, `ToolSlots.cs`, `SampleCheck.cs`, `Library.cs`, `SessionCells.cs`, `Research.cs`, `RepairList.cs`, `Tuning.cs`, `Solving.cs`; `tools/looklab/app/Chrome/Ui/TuningPanel.cs`; `renderer/shell/project/D02/ShellPreview.cs`, `ShellSession.cs`; `renderer/shell/project/D03/RowsB.cs`; `renderer/shell/d03_b.py`; `tests/test_d03_b.py`; `tools/looklab/tests/D03BTests.cs` | none |
| C, canvas and views | `renderer/shell/project/Shell.cs`; `renderer/shell/project/D02/ShellPick.cs`, `ShellStatus.cs`, `ShellStyle.cs`, `ShellLocal.cs`, `ShellExplore.cs`; `tools/looklab/app/Chrome/Model/CorePlaces.cs`, `StatusPatterns.cs`, `ViewLink.cs`, `Frame.cs`, `Explore.cs`, `ColourMark.cs`, `Gallery.cs`; `tools/looklab/app/Chrome/Ui/ChromeFrame.cs`, `BindingChip.cs`; `renderer/shell/project/D03/RowsC.cs`; `renderer/shell/d03_c.py`; `tests/test_d03_c.py`; `tools/looklab/tests/D03CTests.cs`, `A5GalleryTests.cs` | none |
| D, dumps, documents and editor inputs | `renderer/shell/project/D02/ShellJumble.cs`, `ShellDocuments.cs`; `tools/looklab/app/Chrome/Ui/ScreenText.cs`, `DocumentTabs.cs`, `ScriptPanels.cs`, `ScriptWidgets.cs`, `InspectorPanels.cs`, `OrbitRail.cs`, `LibraryPanel.cs`; `tools/looklab/app/Chrome/Model/Documents.cs`, `Editor.cs`, `Scripts.cs`, `Inspect.cs`; `tools/looklab/app/Live/LabScripts.cs`, `SampleInspect.cs`; `renderer/shell/project/D03/RowsD.cs`; `renderer/shell/d03_d.py`; `tests/test_d03_d.py`; `tools/looklab/tests/D03DTests.cs` | `renderer/shell/d02_run.py` |

- Scripts are new files in `renderer/shell/d02_scripts/`, named `d03-<track>-<name>.json`, owned by the track in the
  name.
- A file in none of the lists is not edited in part 1. A step that needs one stops and asks the integrator, who names
  its owner.
- Where a track needs a line in another track's file, the hook and the order are named in the step ("Hook").

### A0. The seams

- **Goal:** every track can add rows, handlers, tests, a headless UI check, a script expectation and a dump field in
  files of its own.
- **Rows:** none; it carries D03-P-29's seam.
- **Files:** the shared files of track A's third column; `renderer/shell/project/ShellChrome.cs`,
  `renderer/shell/project/D02/ShellJumble.cs` and `renderer/shell/d02_run.py`, once each; new stubs for all four
  tracks.
- **Add:**
  - `renderer/shell/project/D03/ShellRows.cs`: `interface IShellRows { bool Handles(string command, string? argument);
    string? Unavailable(string command, string? argument); void Execute(string command, string? argument, UserEvent?
    asked); void Dump(IDictionary<string, object?> line); }` and a static ordered list. `ShellChrome` consults the list
    once in `Unavailable`, before its `_ => NotHere` arm, and once in `ExecuteAt`, before the end of its switch;
    `ShellJumble`'s dump writer calls each `Dump` once per line under a `d03` key. Existing arms keep their order and
    win over the list. `RowsA.cs` to `RowsE.cs` are empty implementations, registered in track order.
  - `tools/looklab/data/design/command-rows-d03.json`: the draft rows of section 5 and of PV-1, staged by
    `build_shell.py`'s
    `stage()` and registered with `--d02`, with the "draft row" mark D02's rows carry.
  - Console tests: `D03ATests.cs` to `D03ETests.cs` in `tools/looklab/tests/`, each with one registration in
    `Program.cs`, as D02's test files are registered. One test now: `D03DraftRowsAbsentFromTable`.
  - A headless Godot mode `d03-ui` in `Entry.cs` that mounts the frame as `Live/LiveSession.cs`'s `LiveChecks` does and
    calls one static `Run` per track, printing `LOOKLAB_D03_UI_PASS`; `tools/looklab/lane_d03.py` in the pattern of
    `tools/looklab/lane_a5.py`, with one injected fault that must fail; one line in `check.py`'s lane list.
  - `renderer/shell/d02_run.py`: one call that loads the five sidecars `renderer/shell/d03_a.py` to
    `renderer/shell/d03_e.py`, each through a `register()` function, as `renderer/shell/d02_layout.py` registers itself.
  - `tests/test_d03_a.py` to `tests/test_d03_e.py`, each with one pin: its track's stubs exist and are registered.
    `tests/test_d03_a.py` also holds the focus allowlist of A3.
- **Check:** L: the five new test files, and `python tests/test_renderer_shell.py` unchanged in its count of passes.
  F: one full-tier run; `D03DraftRowsAbsentFromTable` and `LOOKLAB_D03_UI_PASS`. S: the integrator compiles the shell.
- **Machine:** L, F, S.
- **Checkpoint:** yes, C0.
- **Depends:** nothing.

### A0b. A compiler for the shell's C# in CI (taken by the integrator)

- **Goal:** the shell project compiles on every full-tier run, so mark S no longer needs the owner's machine.
- **Lead:** the LookLab job already downloads the pinned Godot with its packages; `renderer/shell/build_shell.py` runs
  `dotnet build` on a staged copy. Whether the build needs the native host library first is not checked.
- **Add:** a compile-only call of the staged shell project in the LookLab job of
  `.github/workflows/windows-headless.yml`.
- **If the build needs more than the job has:** the integrator runs `python renderer/shell/build_shell.py` on each
  track's head before its merge, and the
  shell files stay wiring only.
- **Machine:** F. A change under `.github/` runs the full tier by itself.
- **Depends:** A0.

### Track A: registry and reach

**A1. The History dock's and the commit bar's actions resolve through rows.** Rows D03-P-29, D03-P-27 (part),
D03-P-21 (part).
- **Failing check first** (`tests/test_d03_a.py`):
  - outside sample mode the History panel's `Command` event has exactly one subscriber path, and no branch answers
    every command but one with "not in this build yet";
  - every literal command id that `tools/looklab/app/Chrome/Ui/` raises is a row in the command table, in
    `command-rows-draft.json`, `command-rows-d02.json` or `command-rows-d03.json`, and is registered in the mode that
    shows its control.
- **Leads:** a layout undo through the dock runs and then also prints the message (`ShellChrome.cs`, near its lines
  470 and 495 to 505). In sample mode the real dock's buttons other than `session.completion` do nothing. The draft
  rows `history.show`, `history.entry.toggle` and `layout.roll` are registered only in sample mode, while the panel
  raises them in every mode. `macro.save` is in the table, and nothing carries it out.
- **Fix:** one subscriber; each button's row goes through `Execute`; a row with no handler on sample data reads
  unavailable with its reason, through `Unavailable`, and its control shows that state instead of a message after
  the press. Register the History draft rows wherever the panel shows.
- **Left out:** copy as .6cs, save as macro with its name, and replay of selected lines. No row fits them, and the
  selection gesture and words are not in the frozen text (A3 topic 3).
- **Machine:** L, F, S; GS row 1.

**A2. The sample History's undo.** Row D03-P-28.
- **Failing check first:** a console test on the sample session model and a pin on `Live/SampleMount.cs`: the undo and
  redo that the sample dock raises act on the history the dock shows.
- **Leads:** two readings of the source disagree. `SampleMount.Kept` keeps `session.undo` and `session.redo` out of
  sample mode's handlers "for the host's real session". One reading is that the dock's Undo then reaches the real
  session; the other is that it answers "not in this build yet" and that only Ctrl+Z reaches the real session. Both
  are wrong for a dock that lists sample moves. The check decides which holds.
- **Fix direction, settled by the integrator:** a control acts on the history it shows (ADR-D01.15, ADR-D01.17), and
  sample mode never reaches the real session.
- **Machine:** L, F.

**A3. Keyboard reach and high contrast.** Row D03-P-07 (part).
- **Add:**
  - a draft row for high contrast, with the label the Appearance panel's control already shows and no key;
  - a console test: every row that is not internal is listed by a palette query for its label, with its unavailable
    reason where it has one;
  - the focus allowlist in `tests/test_d03_a.py`: the sites in `Chrome/Ui/` that set a button's focus mode to none.
    The list may only shrink. Track A clears its own files here; C6 and D4 clear theirs.
- **Left out:** a default key for high contrast (A3 topic 5); the traversal audit with a real keyboard (GS row 2).
- **Machine:** L, F.

**A4. The palette keeps its own uses and pins.** Row D03-L-08 (part).
- **Add:** uses and pins held on the sample store for the session; own-use ranking reads them; a console test that
  ranking uses only the solver's own use counts and never puzzle state (ADR-D01.4, ADR-D01.18).
- **Left out:** the selection filter and its "show all" key (the key and the validity rule are not fixed; A3 topic 5).
- **Machine:** L, F.

**A5. The commit bar: check chip and inline parameters.** Rows D03-S-08, D03-P-21 (part).
- **Add:** the Net and Strict chip of R4's ADR-D01.65 on the commit bar, from the model the draft line already uses;
  it reads "unchecked" where sample data has no result. The bar's inline parameters show for a sample preview.
- **Machine:** L, F; GS row 1.

**A6. Long lists and backslash input in the palette.** Rows D03-P-41 (part), D03-E-04 (part).
- **Add:** the History list and the palette's list use the virtual list that `Chrome/Ui/Gallery.cs` already has; a
  console test on the row range.
- **Hook:** the palette's typed line calls D2's shared expansion function. A6 starts after D2 has merged.
- **Left out:** named UI scale steps (no names or values exist); per-monitor DPI (the owner's machine, K2).
- **Machine:** L, F.

**A7. Files, row requests and the shell-side checks.** Rows D03-P-02 (part), D03-P-20, D03-P-42.
- **Add:** `file.keymap.apply` carried out on a sample keymap file, as a layout-history step; section 5's row requests
  checked against the draft files; pins in `tests/test_d03_a.py` for ADR-D01's consequences on the shell side (settle,
  append-only undo, history separation, run and commit keys), each pointing at the console test that holds the rule.
- **Left out:** rows that load a theme or a layout file (new rows and words; with D03-F-11 in A3 topic 1).
- **Machine:** L, F.

### Track B: the preview and session model

**B1. Release numbers on previews.** Row D03-P-18.
- **Failing check first:** `D03PreviewLateResultDiscarded`: a result for an older release changes nothing. It fails
  to compile today, since the preview record has no release number.
- **Fix:** the preview takes its number from the one release sequence that checks and tool jobs use (R6 J-4, N-1).
- **Machine:** F. The cloud session cannot compile the test; the full-tier run before C1 shows the failure and the fix
  in two commits.

**B2. Research output refused anywhere in the chain.** Row D03-P-16.
- **Failing check first:** `D03ResearchRefusedThroughLibrary`: a word whose own origin is Library and whose source
  was research output is refused at a solving preview.
- **Lead:** the origin is one flat value; no record carries a parent.
- **Fix:** a provenance list on the preview request; admission refuses when any element is research (R6 J-8). The
  refusal sentence stays as it is.
- **Machine:** F.

**B3. Sample preview sources, the prefix commit and the provenance frame.** Rows D03-P-14, D03-P-19 (part),
D03-P-22, D03-P-06 (part).
- **Add:** `ShellPreview` takes a Library macro's and a program's sample preview as well as a repair, each with its
  origin chain and release number; committing up to the scrub point rechecks the prefix as its own preview; the
  preview overlay's frame follows the author class.
- **Left out:** the one key that opens the source (no key or row is fixed, and where it opens is conflict 8).
- **Machine:** L, F, S; GS row 3 for the drawn preview of a base-puzzle state.

**B4. Whole-only repairs, one signature, the state digest.** Rows D03-P-23, D03-S-13 (part), D03-S-15.
- **Add:** tests that a two-twist repair is whole-only, and that the Library, the preview and History draw one
  signature function; the Session cell shows the sample state's digest.
- **Left out:** Compare macros (D03-S-17).
- **Machine:** L, F.

**B5. The Advanced switch never hides an override.** Row D03-F-17.
- **Failing check first:** `D03TuningOverrideShownWhenAdvancedOff`, on a new model method that lists the visible
  roles.
- **Fix:** the list moves from `Ui/TuningPanel.cs` into `Model/Tuning.cs`; the panel draws what it returns
  (ADR-D01.44).
- **Machine:** F.

**B6. Truth round trip and the negative tests.** Rows D03-T-06 (part), D03-S-19, D03-P-36, D03-P-37.
- **Add:** a round trip on model text: the rail's and the strip's models are written to text and read back to the
  same state. A test that no row, label or screen word names one of the six cuts of R4's ADR-D01.78, with the word list
  taken from that clause. Tests that script tables and trees and the missing-program placeholder exist and behave.
- **Left out:** the pixel reading of the round trip, latency and anchored arrows (K2).
- **Machine:** L, F.

### Track C: canvas and views

**C1. The base puzzle: picks, hover and selection.** Rows D03-C-18 (part), D03-C-02.
- **Lead:** picks already resolve on the base puzzle; the gate in `Shell.cs` is D02's flag and an open session, not the
  puzzle (finding F5). `renderer/shell/d02_scripts/base-local.json` already drives the base puzzle.
- **Add:** a script `d03-c-base-pick` in sample mode on `--puzzle jumble-off`, with its expectation in
  `renderer/shell/d03_c.py` and a Linux test on synthetic dumps: a pick names its slot, hover and selection show in
  both views, and the strip's anchors are present.
- **Left out:** grip twists on the base puzzle (conflict 1).
- **Machine:** L; GS row 4.

**C2. Anchors in every Global mode.** Row D03-C-12.
- **Add:** a projector for the Hopf chart in `Model/CorePlaces.cs`, from the layout that
  `tools/looklab/fixtures/hopf-rings.json` holds; console tests against that file; `Shell.cs` stops returning no
  anchors under the Hopf chart.
- **Machine:** F, S; GS row 5 shows the anchors on the drawing.

**C3. Status patterns from the sample draft; visibility and breakthrough.** Rows D03-C-13, D03-C-11, D03-P-10 (part).
- **Add:** a sample map, as data, from the sample draft's prefix and staleness to named pieces of the bound sample
  state, labelled as sample; `StatusPatterns` feeds unchecked and stale from it. A pin that the core's pick ignores
  hidden and dimmed pieces, and a console test that conflicts stay outside every focus layer.
- **Left out:** complete-operation effects from a real operation (K2).
- **Machine:** L, F, S; GS row 6.

**C4. Marks on free panes.** Rows D03-F-13, D03-S-16, D03-F-20 (part).
- **Add:** the Explore, practice-copy and non-standard-colours marks on every free and preview pane, drawn by the same
  mark control with the same words, in the pane's head beside its binding chip.
- **Place:** the head is the only frame a free pane has, so the place follows from ADR-D01.39's "every view frame".
  The integrator accepted it.
- **Left out:** a token set carried by screenshots (no screenshot row exists; recordings are K2's).
- **Machine:** L, F; GS row 7.

**C5. The status line names what is hovered.** Row D03-F-02 (part).
- **Add:** the hovered element's name from the pick, composed by the status-line model, in both main views.
- **Left out:** gesture icons and set and effective values (ids and content are not fixed; A3 topic 1).
- **Machine:** L, F, S; GS row 4.

**C6. Layout defects, the token lint and focus.** Rows D03-G-03, D03-P-11.
- **Failing check first:** the fit expectation of `renderer/shell/d02_layout.py`, extended in `d03_c.py`, on the three
  recorded defects (status lines truncate, the Preview chip touches its top edge, History shows "Repai"). On Linux it
  runs on synthetic frames; the real frames are GS row 8.
- **Add:** the token lint's folder list gains the shell's C#; the two colour literals in `Shell.cs` become tokens;
  track C's entries leave A3's focus allowlist.
- **Machine:** L, F, S; GS row 8.

**C7. The camera link can be switched off.** Row D03-C-04 (part).
- **Add:** the draft row `camera.link` that the code already names, with no key, toggling the link the model has; the
  mark on both frames follows.
- **Left out:** a key, and a click on the mark (A3 topic 2).
- **Machine:** L, F, S.

### Track D: dumps, documents and editor inputs

**D1. Text dumps of every surface.** Row D03-T-08.
- **Lead:** `ScreenText` reads labels, buttons, line edits and rich text. It does not read item lists, the code editor
  or button tooltips. The player needs `--d02`.
- **Add:** those three kinds, grouped as today; a `d03` object in each dump line that the tracks' `Dump` fills; a
  schema note in `renderer/shell/README.md`'s dump section is the integrator's. `renderer/shell/d03_d.py` checks the
  shape on synthetic dumps.
- **Rule:** a dump holds only what is on screen. It never holds the samples behind a slot, a defect list or source.
- **Machine:** L, F, S; GS row 9.

**D2. Backslash input wherever text is typed.** Row D03-E-04 (part).
- **Add:** one expansion function in `Model/Editor.cs`, used by the editor, the command bar and the `=` fields; a
  console test.
- **Left out:** the notation check, which is a font acceptance for the art line.
- **Machine:** F.

**D3. Documents: restore, problems, the palette route, the ticks.** Rows D03-E-13 (part), D03-E-15, D03-E-20 (part),
D03-E-18, D03-E-03, D03-E-22 (part).
- **Add:** `ShellDocuments` calls the restore the model has, on the sample store; a restored tab whose file changed
  shows the mark; compile problems go to the shared Problems tab; the overflow list opens from the palette through
  `file.document.open` with an argument; tests that the 35 ticks follow R6 and that inline outputs collapse.
- **Left out:** the way to choose between the two versions; a new row for the overflow list.
- **Machine:** L, F, S; GS row 10.

**D4. The caret's state, the pick's line and the pick's facts.** Rows D03-E-01, D03-E-02 (part), D03-P-30 (part).
- **Add:** the preview follows the state after the caret's line, on one sample script with a sample state per line;
  a model map from a picked output to its line, revealed without moving focus; in sample mode a real pick fills the
  inspector's Selection facts, and a rail cell opens its orbit's catalogue entry; track D's entries leave A3's focus
  allowlist.
- **Hook:** the pick arrives through `IShellRows`; C1 must have merged.
- **Machine:** L, F; GS row 10.

**D5. Drag sources and the Problems list.** Rows D03-E-07 (part), D03-P-41 (part), D03-P-35, D03-L-01.
- **Add:** rail orbits and Library macros as sources of a typed reference; the Problems list on the virtual list;
  tests that the completion flash and the help card's word budget hold.
- **Left out:** dragging a sticker or a cell out of a view, where a drag already turns the camera (conflict 1 is
  next to it; A3 topic 2).
- **Machine:** L, F; GS row 10.

### GS. The gate sitting

One sitting on the owner's machine, after C2, on one product build of the merged head. Scripted rows inject their
keys inside the shell, so they prove nothing about Windows input; row 2 is the only one the owner types.

| Row | What runs | Rows it serves | Mark |
|---|---|---|---|
| 1 | `d03-a-history`: every History and commit-bar button, each with its state or reason | D03-P-27, D03-P-29, D03-P-21, D03-S-08 | W |
| 2 | The owner, keyboard only, five minutes: reach ten commands the integrator draws, and switch high contrast on | D03-P-07 | W, attended |
| 3 | `d03-b-preview`: a Library macro's preview of a base-puzzle state, scrub, prefix commit | D03-P-14, D03-P-19, D03-P-22 | W |
| 4 | `d03-c-base-pick` | D03-C-18, D03-C-02, D03-F-02 | W |
| 5 | `d03-c-hopf-anchors` | D03-C-12 | W |
| 6 | `d03-c-status`: the five status patterns, and a pick on a dimmed piece | D03-C-13, D03-C-11, D03-P-10 | W |
| 7 | `d03-c-marks`: the three marks on a preview pane and a document pane | D03-F-13, D03-S-16, D03-F-20 | W |
| 8 | `d03-c-fit`: the layout check at 1280 and 2000 wide | D03-G-03 | W |
| 9 | `d03-d-dump`: one dump of each layout in sample mode | D03-T-08 | W |
| 10 | `d03-d-documents`: restore, problems, caret state, a drag from the rail | D03-E-13, D03-E-15, D03-E-01, D03-E-02, D03-E-07, D03-P-30 | W |
| 11 | The renderer gate with the full chrome, two views and the preview view: at least 30 fps on average and a 99th-percentile frame time of at most 33.3 ms, by the method of `renderer/shell/gate_d02.py` and `tools/perf/d02/gate_row.py` | regression of the frozen gate | G |

- Rows 1 and 3 to 10 take about a minute each and need no quiet machine. Row 11 needs a quiet machine and the owner's
  start. A failing row is recorded and goes to the owner; it is never tuned away.
- D03-T-07, J0's reach half, is a run and not a build step. It runs against D02's frozen build and may share this
  sitting (plan, section 7.5).
- Part 2 adds its rows to this same sitting if it lands in time: the A/B wipe and the plan's other gate items.

## 3. Checkpoints

Each checkpoint is one read by Fable of the named diff range against the questions, about an hour. Only blockers and
majors stop the next block.

**CS, the sealing checkpoint,** is in section 0.8. It comes after phase 2 and before the run.

**C0, after A0.** The tracks start only after it.
- Fable checks: the seam changes no behaviour without a registered row; existing arms win over the list; nothing D03
  runs without `--d02`; the four tracks' stubs and files match section 2's table; the draft rows match section 5 and
  carry no key; a full-tier run is green.
- Tracks A to E may start.

**C1, after each track's defect steps** (A1 and A2, B1 and B2, C1 and C2, D1 and D2), on one full-tier run per
branch. For tracks A, C and D it may fall together with CS.
- Fable checks: each defect step shows its failing check before its fix, and the failure is the defect and not a
  compile error elsewhere; A2's fix direction is confirmed by the integrator; no step invented a word, a key or a
  row beyond section 5; no file outside the track's list is in its diff; the dump holds only what is on screen.
- The rest of each track may continue.

**C2, after every track's last step, before the merges.**
- Fable checks: every row of section 4 marked in is carried by a named test or a gate row; each "left out" part is
  still out; no path orders, weights, pre-focuses or stages a move; no filter changes state; the shell diffs are
  wiring only; the focus allowlist only shrank; each track's head has a green full-tier run.
- Merge order: phase 2's steps merge before the run in the order E, D, A, C. Phase 3's steps merge at C2 in the
  order B, then D, then A, then C. B is model only. D carries the function A6 calls. A and C carry the shell
  wiring, and C merges last because it edits `Shell.cs`. The integrator compiles the shell (mark S) after each merge
  and reads each critical-path diff with a fresh smaller subagent, as the sprint rules require.

**C3, after the gate sitting.**
- Fable checks: each gate row's line against its expectation; the findings of section 8 that the build confirmed or
  refuted; what part 2 inherits.

## 4. Item map

In: the whole row. Part: the named part. Test: a verifying test only. Out: not in part 1.

| Row | Part 1 | Step | Reason for what is left out |
|---|---|---|---|
| D03-P-02 | Part | A7 | Rows that load a theme or layout file are new rows and words (A3 topic 1) |
| D03-P-06 | Part | B3 | The open-source key has no key or row, and where it opens is conflict 8 |
| D03-P-07 | Part | A3, GS 2 | A default key for high contrast (A3 topic 5) |
| D03-P-10 | Part | C3 | Complete-operation effects need a real operation (K2); D03-S-07's half is out |
| D03-P-11 | In | C6 | |
| D03-P-13 | Out | | Which status line shows a shortened label's full text is not fixed (A3 topic 1) |
| D03-P-14 | In | B3 | |
| D03-P-15 | Out | | R4 fixes the transforms' meanings, not their .6cs names and signatures; a real transport needs the core (finding F9) |
| D03-P-16 | In | B2 | |
| D03-P-18 | In | B1 | |
| D03-P-19 | Part | B3, GS 3 | Nothing beyond the drawn view, which is the gate row |
| D03-P-20 | In | A7 | Default keys stay with the keymap's owner (section 5) |
| D03-P-21 | Part | A1, A5 | Promote's name field and where the saved macro shows (A3 topic 3) |
| D03-P-22 | In | B3 | |
| D03-P-23 | Test | B4 | |
| D03-P-24 | Part | A1 | The key: the table's only key for `operation.execute` is a 0.4 record, so the key question stays with A3 (PV-7) |
| D03-P-27 | Part | A1, GS 1 | Copy as .6cs, save as macro and replay of lines have no row, gesture or words (A3 topic 3) |
| D03-P-28 | In | A2 | |
| D03-P-29 | In | A0, A1 | |
| D03-P-30 | Part | D4, GS 10 | The inspector outside sample mode (finding F3) |
| D03-P-33 | Out | | Depends on the editor's place (conflict 8) |
| D03-P-34 | Out | | The health slot's words with no runtime and the panel ring's drawing are open (A3 topic 4) |
| D03-P-35 | Test | D5 | Console and Tasks outside sample mode (finding F3) |
| D03-P-36 | Test | B6 | |
| D03-P-37 | Test | B6 | |
| D03-P-38 | Out | | Instance ceilings, the graph layout and the canvas API are not fixed, and scene-anchored marks are core work (part 2) |
| D03-P-41 | Part | A6, D5 | Scale step names and values do not exist; per-monitor DPI needs the owner's machine |
| D03-P-42 | In | A7 | |
| D03-F-02 | Part | C5, GS 4 | Gesture icons and set and effective values (A3 topic 1) |
| D03-F-04 | Out | | Already real from code; reachable only when D03-F-03's pane drag lands (A3 topic 1) |
| D03-F-06 | Out | | The command bar's key and form, and a tabbed dock, are conflict 8 and D03-E-08 |
| D03-F-08 | Out | | Move or retire is the editor's place (conflict 8) |
| D03-F-09 | Out | | "workspace", "reference" and the fifth layout are conflict 8; the row ids are in the frozen table |
| D03-F-13 | In | C4 | |
| D03-F-17 | In | B5 | |
| D03-F-19 | Out | | Which family follows the system and whether it is a history step are open; live following needs Windows |
| D03-F-20 | Part | C4 | Screenshots carrying the token set: no screenshot row exists |
| D03-C-02 | Test | C1 | |
| D03-C-04 | Part | C7 | A key, and a click on the mark (A3 topic 2) |
| D03-C-05 | Out | | The row, its words and the script switch's name are new; "per view" is unclear with one plan (A3 topic 2) |
| D03-C-06 | Out | | Needs D03-E-16 and D03-F-03; "saved reference" is conflict 8 |
| D03-C-08 | Out | | Keys 6 to 0 and F10 are fixed nowhere, and 1 to 5 belong to the layouts (conflict 8) |
| D03-C-11 | Test | C3 | |
| D03-C-12 | In | C2 | |
| D03-C-13 | In | C3 | |
| D03-C-16 | Out | | No radial is named for the grip frame, and `grip.frame.next` is on none (A3 topic 5; conflict 1 is next to it) |
| D03-C-17 | Out | | Keys, keyboard zoom and what "locate" draws are open (A3 topics 2 and 5) |
| D03-C-18 | Part | C1, GS 4 | Grip twists on the base puzzle (conflict 1) |
| D03-S-02 | Out | | Only the setup slot exists until D03-S-17's tools; slot states against view states is conflict 8 |
| D03-S-06 | Out | | The completion moment's drawing, and conflict 9 |
| D03-S-07 | Out | | The gesture and key that set a lock, and how the scene's protection maps to the sample rail (A3 topic 3) |
| D03-S-08 | In | A5 | |
| D03-S-10 | Out | | Needs D03-C-14's blocks; E has two meanings today (A3 topic 3) |
| D03-S-11 | Out | | Only a default key is missing (A3 topic 3) |
| D03-S-12 | Out | | Placing `set.kind.*` is D03-C-15 (A3 topic 2) |
| D03-S-13 | Part | B4 | Compare macros is D03-S-17 |
| D03-S-14 | Out | | Only a key is missing, and "one key" needs a toggle row the table lacks (A3 topic 3) |
| D03-S-15 | In | B4 | |
| D03-S-16 | In | C4 | |
| D03-S-19 | In | B6 | |
| D03-E-01 | In | D4 | |
| D03-E-02 | Part | D4, GS 10 | Nothing beyond the window proof |
| D03-E-03 | Test | D3 | |
| D03-E-04 | Part | D2, A6 | The notation check is a font acceptance (art line) |
| D03-E-05 | Out | | The editor's place, with two editors in the tree (conflict 8) |
| D03-E-07 | Part | D5 | Dragging out of a view (A3 topic 2) |
| D03-E-10 | Out | | Which editor mounts in a script tab is conflict 8 |
| D03-E-13 | Part | D3 | The way to choose between the two versions |
| D03-E-15 | In | D3 | |
| D03-E-16 | Out | | Needs D03-C-06 and D03-F-03; what a saved sample state draws is open |
| D03-E-18 | Test | D3 | |
| D03-E-20 | Part | D3 | A row of its own for the overflow list |
| D03-E-22 | Part | D3 to D5 | The sum of its rows; the rest follows A4 |
| D03-L-01 | Test | D5 | |
| D03-L-07 | Out | | What remains is outside sample mode (finding F3) or K2's entries |
| D03-L-08 | Part | A4 | The selection filter and its key (A3 topic 5) |
| D03-L-09 | Out | | The orbit-jump key is fixed nowhere (A3 topic 5) |
| D03-T-06 | Part | B6 | Pixels, latency and arrows (K2) |
| D03-T-07 | Out | | A run on the owner's machine with private inputs; it may share the sitting |
| D03-T-08 | In | D1, GS 9 | |
| D03-T-09 | Out | | The probe's code is not on this branch, and it follows D03-C-15 |
| D03-G-03 | In | C6, GS 8 | |

Totals: 21 in, 23 in part, 9 test only, 29 out.

Rows that A1 does not mark as build work and that revision 2 brings in for the run, each provisional (section 0.4):
D03-L-03 (E1, E2), D03-L-06 (E2, E3), D03-L-04 (A8), D03-T-01 (E5, E6), D03-T-02 (E1) and D03-T-03 (E4, section 0.5).

## 5. Rows and data

**Draft rows** in `tools/looklab/data/design/command-rows-d03.json`, added once by A0. Each has no default key and is
deleted when `D03DraftRowsAbsentFromTable` fails because the table gained the id. Each is a row request to the
integrator.

| Request | Row | Label | Step | Note |
|---|---|---|---|---|
| CR-D03-1 | `appearance.high_contrast.set` | "High contrast", the Appearance panel's own word | A3 | The id is proposed |
| CR-D03-2 | `camera.link` | The link mark's own words in `Model/ViewLink.cs`, "rotation" and "rotation unlinked" | C7 | The id is the one the code already asks for |
| CR-D03-3 | `history.show`, `history.entry.toggle`, `layout.roll` | As in `command-rows-draft.json` | A1 | Existing draft rows; registered wherever the panel shows |
| CR-D03-4 | `preview.side.*`, `session.branch.replay` | As in `command-rows-draft.json` | A7 | R6 Q5 leaves their keys to the default keymap; part 1 sets none |

**Rows that exist and gain a handler on sample data:** `file.keymap.apply` (A7), `file.document.open` with an argument
(D3). `macro.save` stays unavailable with its reason (A1).

**Data files.** A step that changes a file under `tools/looklab/data/design/` runs `python tests/test_d02_words.py`
and `python tests/test_shared_chrome.py`. No step edits `docs/progress/1.0/command-table.json`,
`tools/looklab/data/design/keymap.json` or `tools/looklab/data/design/workspaces.json`.

## 6. Sample data and scripts

- **States.** Part 1 adds no state. The base puzzle uses the solved 600-cell-Full state the shell opens with
  `--puzzle jumble-off`; the Jumble surfaces keep D02's states (ADR-D02's framework, section 6).
- **The status map** (C3): one new data file beside the samples, labelled as sample, that names the pieces of the bound
  state standing for the sample draft's prefix and for a stale check. It is authored, not computed from a solve.
- **The caret script** (D4): one sample script with a sample state per line, beside the samples the editor reads.
- **Scripts.** Format `magic600-d02-script/1`, played by D02's player. Each new script has an `expect_<name>` in its
  track's sidecar (`renderer/shell/d03_a.py` to `renderer/shell/d03_d.py`) and a Linux test on synthetic dumps.
- **No private input.** No step reads `work/`, a Taste Lab export, a rating or a pick. A Taste Lab candidate is cited
  by its ID only.

## 7. Room for part 2

Part 2 is section 12. What follows is what part 1 left for it.

Part 2 follows A4 and takes the rows A3 and A4 settle. Part 1 leaves these places for it and builds none of them:
- **Rows and handlers:** part 2 adds `RowsF.cs` and later files to A0's list, and its draft rows to the same file.
- **The fault switch** (D03-T-03): revision 2 plants every defect as data (section 0.5). A switch for the four classes
  that need code would read one variable in one new file under `renderer/shell/project/D03/`. Part 1 adds no fault
  code, and D1's dumps carry no field that tells a clean run from a faulted one.
- **The Learn ladder, Try, fixtures and disclosure** (D03-L-03, D03-L-06, D03-L-04): built provisionally in phase 2
  (section 0.4); part 2 replaces each provisional choice with A4's.
- **Keys:** every row part 1 adds is reachable from the palette and has no key, so A4's keymap decisions land on a
  clean table.
- **The conflicts:** part 1 touches no surface that conflicts 1, 8 or 9 name. The grip's click, the editor's place,
  the layout words and the rewards default stay as they are.
- **Step numbers:** part 2 continues the tracks' letters (A9, B7, C8, D6, E7) or opens tracks F and later; the gate
  sitting's table takes its rows from 12.

## 8. Risks and findings

Every finding is from reading source, or from the Python checks run on Linux. The build confirms each before it relies
on it.

**Findings.**
- **F1 (major, process).** No pull request compiles C#. `tools/looklab/check.py` is recorded above the fast tier's
  budget in `tools/ci/run_headless.py`, so it waits for the full tier, and the LookLab job runs in the full tier only
  (`.github/workflows/windows-headless.yml`). No CI job compiles the shell's project at all:
  `tests/test_renderer_shell.py` is static. The console tests compile `Chrome/Model` only; `Chrome/Ui` and `Live/`
  compile in the headless Godot lane. Section 1's marks F and S, and step A0b, follow from this.
- **F2.** `tests/test_renderer_shell.py` has one error on Linux: its launch test reaches a Windows-only start-up call
  in `renderer/shell/launch.py`. Compare a step's result with this baseline, not with zero.
- **F3 (answered: the halves outside sample mode are K2's).** Many of A1's gaps read "only in sample mode". ADR-D03 is
  on sample data, and
  sample mode is the mode that stages it. Part 1 reads those halves as K2's unless the integrator rules that sample
  panes mount in every frame-mode run under a sample mark. Rows touched: D03-P-30, D03-P-35, D03-L-07, D03-L-08,
  D03-F-06, D03-C-08.
- **F4.** `ShellJumble.On` is the `--d02` flag, not the puzzle. The script player, the picks, the context menus and the
  cards all hang on it. Part 1 keeps the flag as the switch for the full chrome on either puzzle. Renaming it is the
  integrator's.
- **F5.** Picks already work on the base puzzle: the host's pick calls serve any puzzle and a host test covers the
  base case (`renderer/bridge/host/tests/turns.rs`), and the core's pick ignores hidden and dimmed pieces
  (`renderer/core/include/sa2_interop.h`). A1's rows D03-C-02, D03-C-11 and D03-C-18 overstate the gap.
- **F6 (contradiction, reported in section 9).** The commit bar commits through `operation.preview.commit`, bound to
  Ctrl+Enter in `tools/looklab/data/design/keymap.json`. The command table defines that row as the one-key
  preview-and-commit of the solver's own macros with no default key, and gives the commit of a presented preview to
  `operation.execute`. A1 reads D03-P-24 as built nowhere.
- **F7.** D03-P-28 is not as A1 states it, and two readings disagree (step A2).
- **F8.** The History panel raises draft rows that are registered only in sample mode (step A1).
- **F9.** D03-P-15 cannot be built from R4 alone: the names and signatures of the transforms belong to the language
  product. If an LP6 document fixes them, the row returns to part 1 as a model-only step in track D.
- **F10.** A1's evidence is stale for four rows: collapsible inline outputs exist (D03-E-03), script tables and trees
  exist (D03-P-36), a completion flash exists in sample mode (D03-P-35), and the help card's budget is tested
  (D03-L-01). Each becomes a verifying test.
- **F11.** The token lint already covers `Live/` as well as `Chrome/Ui`; its code is in `Model/Gallery.cs`, not where
  A1 cites it.
- **F12.** A1's ADR-D01 line numbers are off by two to eight lines after about line 300. Cite clauses by number.
- **F13.** `tests/test_shared_chrome.py` and the `tests/test_d02_*.py` files are in no CI check list; they run only
  where someone runs them. The integrator may add them and the `tests/test_d03_*.py` files to
  `tools/ci/run_headless.py` in one commit, which also triggers a full-tier run.

**Risks.**
- **R1.** C# written without a compiler. A full-tier run takes long, so errors arrive late. Small steps, model-first
  code and one run per checkpoint keep the loop short; a track that fails the same compile twice stops and escalates.
- **R2.** The shell's wiring is compiled only on the owner's machine unless A0b lands. Four tracks' wiring meets at
  the merges; C2's order and one compile per merge contain it.
- **R3.** Part 1 takes fewer rows than A1's 82. The 29 left out move to A3 or wait for a ruling, so A3's packets
  grow; section 4 gives each its topic.
- **R4.** A window proof arrives only at the sitting. A row that fails there returns to its track as a fix on the same
  branch, and its row runs again at a short second sitting.
- **R5.** New `Ui/` code must compile in LookLab's project and in the shell's. The headless lane covers the first and
  mark S the second.

## 9. What contradicts an owner decision or a frozen text

Reported, not resolved.
1. **The commit key and row** (F6; the integrator ruled that the table governs, and A1 now carries the correction):
   the frozen command table's `operation.preview.commit` and `operation.execute`
   against the keymap's Ctrl+Enter binding and the commit bar's use, with ADR-D01.11, ADR-D01.12 and ADR-D01.58.
2. **The brief's premise that CI compiles the C# on every pull request** does not hold (F1). The tiers are the
   owner's rule of 26 November 2026; this page changes none of them and asks for full-tier runs on request, which
   that rule allows.
3. **A1's count of build rows.** 29 of the 82 cannot be built without a key, a word, a row or a placement that the
   frozen text leaves open, or touch a recorded conflict. A1 marks them as having no design question.
4. **`ShellJumble.On`** (F4) makes "Jumble" in the code mean D02's switch. No text conflicts; the name misleads.

## 10. Estimate

| Step | Hours | Step | Hours | Step | Hours | Step | Hours |
|---|---|---|---|---|---|---|---|
| A0 | 6 | B1 | 5 | C1 | 7 | D1 | 7 |
| A0b | 3 | B2 | 3 | C2 | 4 | D2 | 3 |
| A1 | 6 | B3 | 8 | C3 | 6 | D3 | 6 |
| A2 | 2 | B4 | 4 | C4 | 4 | D4 | 7 |
| A3 | 5 | B5 | 2 | C5 | 4 | D5 | 5 |
| A4 | 4 | B6 | 5 | C6 | 4 | | |
| A5 | 3 | | | C7 | 2 | | |
| A6 | 4 | | | | | | |
| A7 | 5 | | | | | | |
| A8 | 4 | | | | | | |

| Step | Hours | Step | Hours | Step | Hours |
|---|---|---|---|---|---|
| E1 | 6 | E3 | 8 | E5 | 9 |
| E2 | 6 | E4 | 4 | E6 | the run |

- **Opus:** track A about 42 agent hours (of which the seams, A0 and A0b, are 9), track B about 27, track C about 31,
  track D about 28 and track E about 33: about 161 in all, over 33 commits plus the failing-check commits.
- **Phase 2, the run's rows:** E1 to E5 (33), A1, A3, A4 and A8 (19), C1 (7) and D1 (7): about 66 agent hours after
  the seams' 9. With four sessions, about one calendar day from C0 to CS at D02's measured pace.
- **The run:** as plan section 7.7: about 0.6 to 1.2 million subscription tokens and 4 to 6 hours of runner time,
  plus the VM's set-up, which the integrator measures.
- **Phase 3's other steps:** about 86 agent hours beside the run, about one and a half calendar days to C2.
- **Fable:** five checkpoints of about an hour, with the binding of the list's second half at CS; the sealed list
  is written.
- **The integrator:** the run on GCP, the merges, and the reads the sprint rules require.
- **The owner:** one gate sitting, about 30 minutes attended, of which row 2 is five minutes at the keyboard.

## 11. Integrator's check and dispositions

The integrator checked revision 2 at `d573a184` (sections 0 to 3, 9 and 10) against the owner's decisions of
6 December 2026 ([ADR-D03's run](../../wiki/decisions/owner-decisions-2026-12-06-d03-run-and-language.md) and
[the solving-aid boundary](../../wiki/decisions/owner-decisions-2026-12-06-solving-aid-boundary.md)) and against the
plan as corrected in pull request 476. Nothing blocks. The dispositions:

1. **The order and A0: go.** A0 starts now, in one builder session on its own branch from main. The integrator gives
   A0b to the same session as the next commit on the same branch, so C0's full-tier run already compiles the shell.
   Tracks A to E start after C0, with section 0.1's order.
2. **Mark S.** The integrator runs no build on the owner's machine. Mark S comes from CI once A0b lands. If A0b's job
   cannot compile the shell, the run's Windows instance, which builds the product anyway, compiles each track's head
   before its merge instead, and the shell files stay wiring only.
3. **The sealed defects (0.5).** List 1 stays void. List 2 is stored undecoded in the private repository as
   `adr-d03/sealed/defects-2.json.gz.b64`. The integrator checked it only with `base64 -d | gunzip | sha256sum`:
   4636 characters, and the SHA-256 matches. Fable binds its second half at CS, and the bound list's SHA-256 is
   recorded below. The owner chose an acceptance re-run on 6 December, so list 3 is written after the build, in the
   same way.
   - Bound list 2: recorded at CS.
4. **The agents.** As the owner decided: Claude Code subagents in the integrator's cloud session, on the subscription.
   Each writes the step scripts of its units. The instance's driver plays them and calls no model, so no Claude or API
   credential goes to GCP.
5. **PV-1 to PV-9: accepted as provisional.** Each is marked so in its step's record, and the column "Revised by"
   stands. PV-7 follows the integrator's earlier ruling that the table governs.
6. **Headless and window (0.6).**
   - The chrome-lane lead stays a lead until E5's first hour tests it.
   - The window lane follows the owner's GCP plan: a Windows Server 2025 Spot instance, `c2d-standard-16`, with the
     product window on WARP in an auto-logged-on console session. A probe of one to two hours comes first. If WARP
     fails, an NVIDIA T4 is used, under the same USD 40 cap. If neither works, window-lane units are listed as not run,
     as the section says.
   - J0's reach half runs against D02's frozen build. The owner uploads its inputs once.
   - A result from the instance is functional evidence only. Row 11 of the gate sitting stays on the owner's machine.
7. **Language friction (0.7).** The frozen language product has no command that checks a lone `.6cs` file: its front
   end is a library, and its binaries are LX-2's trials, LX-4's fixture writer and the runtime child. So the
   integrator names no checker for the reduced run. The driver passes an agent's `.6cs` text to nothing and records
   it word for word, marked sample. K2's full run names a checker when K2 wires the language. The layer table stands.
8. **The boundary.** The run works under B1 to B8. An agent's request that the program choose or output a solving
   move is recorded as a boundary finding, not as friction.
9. **Section 9.**
   - Item 1: the ruling stands (PV-7).
   - Item 2: A0b answers it. The tiers stay as the owner set them, and full-tier runs are requested at each
     checkpoint and before each merge.
   - Item 3: the 29 rows stay out of part 1, as section 4 maps them.
   - Item 4: `ShellJumble.On` keeps its name in part 1. Track D's step record notes what it means.
10. **Merges.** Each track's pull request merges only after a green full-tier run of its final head. One that touches
    `renderer/` also gets one read of its diff by a fresh smaller-model subagent, as the sprint rules require. The
    pull request body names the checks that ran.
11. **After A0** (merged as `cb0f9b34`, pull request 482). C0 passed on 6 December 2026 with no blocker
    and no major. The read of A0's diff found one major: a track's exception reaches ShellChrome and the dump writer,
    and nothing said why. The seam now says why, and `Dump` returns at once with D02 off.
    - **File ownership.** Section 2's table gains one file per track, each owned by its track: the five `d03-ui` checks
      `tools/looklab/app/Live/D03UiA.cs` to `D03UiE.cs`.
    - **The tracks' contract** (`IShellRows`, in `renderer/shell/project/D03/ShellRows.cs`):
      - Handles, Unavailable and Dump change no state.
      - Handles returns false, and never throws, for a row its track does not own.
      - A track's constructor does nothing. Its state is made when it first handles a row.
      - A throw from a track is a bug and is not caught.
    - **Sidecars.** A track's `renderer/shell/d03_<track>.py` adds entries to `EXPECT`, `ON_FIXTURE` and
      `IN_SAMPLE_MODE` and never rebinds those names.
    - **Pinned lane list.** The one-tuple pin of the headless lanes, in `tools/looklab/tests/harness_test.py` and in
      `ll6`, `ll7` and `ll8_harness_test.py`, is A0's.
    - **Draft rows.** Section 5's CR-D03-3 and CR-D03-4 rows already live in `command-rows-draft.json`, so
      `command-rows-d03.json` carries only the four new rows. Track A's A1 and A7 handle the older drafts'
      registration without `--sample`.
    - **Notes.** The palette's help text quotes a row's note. Before CS, track A cuts the notes of the D03 draft rows
      to what the row does and its argument, as D02's notes read. The build words ("PV-1", "CR-D03-1", "the id is
      proposed") leave the screen.
    - **Labels.** These labels are provisional, and the design table revises them:
      - "Open card" and "Try", on the PV-1 rows, under PV-1 (A3 topic 5). "Open" is a word that existing controls
        already show, and "card" and "Try" come from the learning sequence's section 3.
      - "Rotation linked", on `camera.link`, reads as a state rather than an action (A3 topic 2). It is the link
        mark's own words, as section 5 asked.
    - **Focus allowlist.** The allowlist in `tests/test_d03_a.py` counts every `FocusModeEnum.None` site per file,
      including two that are not buttons. Step A3 and tracks C and D remove button sites only. The test asserts at
      most the allowlist, so a track that removes sites in its own files does not edit track A's test. After the last
      of tracks A, C and D merges, the integrator lowers the allowlist to the counts at that point and makes the test
      assert equality, so that no count can creep back.
    - **What the checks show.**
      - Mark S: A0b compiles the staged shell on every full-tier run, with no native host library, so mark S comes
        from CI.
      - The `d03-ui` mode mounts LookLab's `LiveSession`, not the shell's `ShellChrome`. A green
        `LOOKLAB_D03_UI_PASS` therefore says nothing about the shell's wiring. Only mark S and the window cover that.
      - With `--d02`, the palette lists the four new rows, and every dump line gains a `d03` object. One D02 palette
        script runs at the first window, before the gate relies on D02's scripts.
    - **CI** (finding F13). `tests/test_shared_chrome.py`, the `tests/test_d02_*.py` files and the `tests/test_d03_*.py`
      files now run in the Windows headless checks on every pull request.
12. **Phase 2** (6 December 2026). Tracks E, D, A and C merged in that order through one integration branch, with a
    full-tier run on each track's final head and one on the combined head.
    - **Mark S.** Section 3 asks for mark S after each merge. Here it comes from the combined head's full-tier run,
      because the intermediate merge commits never reach main on their own, and each track's final head compiled
      green on its own run. The four merges had no conflicts.
    - **Reads.** Each track's diff had one read by a fresh Sonnet subagent.
      - C (`8e845d6b`): pass. Its five minors go to phase 3.
      - D (`e898a0dd`): pass. D1's screen text adds button tooltips, list rows and editor lines. A static audit of
        `d02_run.py` and `track_j.py` found no expectation that compares exact lines, counts them in a way the new
        lines break, or reads a position that they shift. The q3b cancel comparison depends on runtime, so the first
        window run checks it.
        In phase 3 track D found a D1 defect in that head: a closed popup is a Window, not a CanvasItem, so
        `ScreenText` still read its buttons, and the document row's overflow list stayed in every later dump. The
        failing check and the one-line fix went onto D's phase 2 branch before the merge (`ee9239e4`, `df3672ce`).
      - E (`ca0e0505`): one major. The Learn ladder showed with D02 off; it is fixed in `3e36c191`. A delta read then
        found that the runner never passed the driver's ledger, so the cap on attempts failed open on a fresh VM. That
        is fixed in `dafc62ac`.
      - A (`750377be`): one major. `RowsA.Dump` wrote the disclosure's opened and used sets and the palette's use
        counts, and no control draws them. It is fixed in `c3199e93`: track A writes no dump field.
    - **Track A's shared-test edit.** A1 changed one pin in `tests/test_renderer_shell.py` (D02Session). The History
      dock now has one subscriber, which runs every row it raises through `ExecuteAt` as the dock's press, so the pin
      names that subscriber instead of the old second one. The pass count is unchanged. The edit came before the note
      that leaves the file to the integrator, and it is accepted. The D02Host filter that all four tracks carry came
      from main (pull request 484).
    - **History rows outside sample mode** register only with `--d02`, so C0's rule that nothing of D03 runs without
      `--d02` holds. Without the flag the dock's tabs read unavailable.
    - **Dumps.** A track's `Dump` writes a field only if a control draws it when the dump is taken. D1's screen text
      already carries what is drawn.
    - **Attempts across runs (E5).** A fresh VM has no work tree, so the cap of two attempts holds across launches only
      through the driver's ledger (`--ledger`). The runner, `tools/cloud/windows/run.ps1`, was in no track's list; it
      was assigned to track E for this one change.
      - The ledger is every run's pushed results, `adr-d03/run/` in the private clone, not one run's folder: `run_id`
        changes on every launch, a relaunch after a Spot preemption included, so the cap fails closed across launches.
      - Only real attempts land there with a solve unit's key. A pipeline smoke batch before the run uses check units
        only, whose key never matches a solve unit's.
      - The acceptance re-run after the build (list 3) passes its own ledger root, or its units would be refused.
    - **The report (E5, E6).** It runs on the run's VM, where the driver decodes the sealed list (section 0.5).
      run.ps1 runs it itself, once, after the run's END and the last batch's push, and pushes it with the final
      results. No batch may request it. The decoded list's path and content reach no log, dump or brief, and the
      integrator reads the report only after the run ends. This is track E's second assigned change to
      `tools/cloud/windows/run.ps1`, in phase 3 on `claude/d03-e-p3`, which merges at C2 after track C.
    - **"Transferred" (E).** Track E derives it from the level sequence, which the framework does not define
      exactly. The derivation stays provisional, and Fable rules on it at CS.
    - **Data root (E).** The shell reads `design/` from `res://design`. It uses a planted unit's `design/` only when that
      folder holds both `system.json` and `command-table.json`, because `watch_d02.py`'s folder lacks the staged
      files. Only the first window, on GCP, checks that the planted copy reaches the screen.
    - **Wiki digests.** Wiki claims pin `Shell.cs`, `project.godot`, `Editor/EditorPanel.cs` and three files in
      `renderer/core/src` by digest. A track that changes one of these files refreshes only that claim's line, sha256
      and checked_at, in its own branch, after checking that the cited line still holds. This is the only wiki edit a
      track makes.
    - **Phase 3 branches.** Tracks A, C and D work their phase 3 steps on `claude/d03-<track>-p3`, from their phase 2
      heads. Track B's branch holds only phase 3 work. Track E's `claude/d03-e-p3` starts from main after phase 2's
      merge. They merge at C2 in the order B, D, A, C, E.
    - **B3** (track B's report). The host's `m6h_preview_build` (`renderer/bridge/host/src/preview.rs`) refuses
      everything except a two- or three-twist repair, and it needs Jumble on. Section 1 allows no host change in
      part 1.
      - GS row 3 (`d03-b-preview`) therefore shows the sample preview pane in sample mode: a Library macro's preview,
        staged through `PreviewModel.Show` with its origin chain and release number; the sample rule's effects; the
        scrub, with the prefix commit rechecked as its own preview; and the frame from the author class.
      - The drawn base-puzzle pose moves to K2 with the host change, and D03-P-19's part shrinks.
      - `ShellPreview` does not mount in sample mode.
    - **File ownership.** These files are added to section 2's table:
      - Track B: `tools/looklab/app/Live/LabSolve.cs`, for the chain hook (`PreviewModel.SourceOf`).
      - Track B: `tools/looklab/app/Chrome/Ui/JumbleHost.cs` and `tools/looklab/app/Chrome/Model/SetupSearch.cs`.
        Each gets one accessor for the existing `ReleaseRecord`, so previews, checks and tool jobs share one sequence
        (R6 N-1).
      - Track E, for one change: `tools/cloud/windows/run.ps1`.
    - **C1 for track B** (Fable). Pass. Major M1 was that the chain was checked but never supplied; B3 closes it, and
      every `Show` call is pinned with its chain's source (`EveryShowCall` in `tests/test_d03_b.py`). Minors 1 to 5
      are handled.
    - **C3's sample file** lives in `tools/looklab/data/samples/d03/`. `build_shell.py` stages it with the whole samples
      tree, and `test_d02_samples` pins only `samples/jumble/`.
    - **Focus allowlist.** At phase 2's merge, each file's count equals its allowance. C6 and D4 run in phase 3, so the
      test becomes equality after phase 3 merges at C2, not now.
      - `ChromeWidgets.Tool` (`ChromeFrame.cs`, track C) keeps `FocusModeEnum.None` in part 1. Focusable tool buttons
        would take keys from the repair list's key route (B32's key_focus checks), and its entry stays when the test
        becomes equality.
      - The keyboard reach of tool buttons against the key route is open for the design table.
    - **Fit defects.** C6's fit check found two defects in track A's `SessionPanels.cs`: the text of the "Preview
      pending" chip touches its top edge, and History shows "Repai". Track A fixes both in phase 3.
    - **A2** (track A, phase 3). In sample mode the dock's Undo and Redo act on the sample's own moves
      (`LabDemo.OwnRows`, the moves that `SampleMount` keeps), never on the host session. The keys and the palette's
      `session.undo` stay on the real session. The failing check is `f66af3e3` on `claude/d03-a-p3`. That the keys
      and the sample dock then act on different histories goes to the design table.
    - **D2 before A6.** D2 lands first, on `claude/d03-d-p3` (`12a0c0c7`). Track A merges that exact commit into
      `claude/d03-a-p3` once its full-tier run is green, and only then starts A6, which uses D2's `SymbolInput` and
      `SymbolKeys`.
    - **B's dump fields.** `RowsB.Dump` writes `sample_preview` and `sample_last_commit`. Track B names the control
      that draws each field, drops any field that no control draws, and pins the exact field list. At C2 the README's
      list of the `d03` object's fields gains B's fields.
    - **Probe fixes.** The GCP runner's first two probes stopped in setup:
      - The first failed to install the renderer-spike environment. Pull request 485 installs only CMake and Ninja,
        through `tools/cloud/requirements_subset.py`.
      - The second failed at step 17. `New-Item -Force` on a registry key that already exists deletes the key first.
        Pull request 486 creates a key only when it is missing.
      - Pull request 486 also fixes the display calls. PowerShell passes `$null` to a .NET string parameter as an
        empty string, which is not the null device name that `EnumDisplaySettings` needs, so a C# helper makes the call.
      - Pull request 486 also makes the watch report a restart during the run as 31, not as a lost process (35), and
        read an exit code only when the file is complete.
      - Before another paid run, `.github/workflows/cloud-rehearsal.yml` runs the VM's own scripts free on a
        GitHub-hosted `windows-2025` runner: setup as SYSTEM, the probe as the run user, and the watch.
      - The third probe (`20261206T072955Z-probe-8997a1cb`, on `c2d-standard-16`) ran end to end. Its window lane fails
        on WARP, as on the free runner, and the cloud display reaches only 1920x1200, below `desktop_min` (2000x1200).
        The T4 fallback's GRID driver is pinned in `5b17601a` (vGPU 20.2, Windows driver 596.86), and the T4 probe is
        its first test. Whether the cloud desktop may stay below `desktop_min` goes to Fable at CS.
13. **Checkpoint CS** (Fable, 6 December 2026, on `edf9caaf`, phase 2's merged head, with C1 for tracks A, C and D).
    Fable read `cb0f9b34..edf9caaf` with two fresh read-only reviewers, neither of whom saw a list. Its verdict: no
    blocker in the product code; the build goes on, and the run waits until M1 to M6 are closed. Each is closed before
    the run as a defect step, its failing check first, on a branch from `edf9caaf`.
    - **M1, profiles with no playable unit (track E).** Five fixtures are built: `lv3-residual`, `lv3-unknown`,
      `lv5-wanted`, `lv5-buffer` and `lj1-cap`. The other ten are blocked by rows that sample mode does not carry out. A
      profile's units now also take the built fixtures of the levels it has passed, as practice, as the profile table's
      comment says. Novice, practitioner, solver and expert get four units each, and the researcher gets `lj1-cap`.
      Newcomer has none, because LV0 to LV2's surfaces wait for K2; the report names it as a short profile. The failing
      check is `9381238b`, the fix `38c98d9d`.
    - **M2, disclosure never opened (track E).** No level called `KeyDisclosure.Open`, so the row "the key map with
      disclosure" had no source. Open card and Try now open the level's `discloses.keys`. A's model is unchanged: with
      disclosure on, the build shows each bound key whose row is not opened as unbound. That is track A's reading of A8,
      which says only that disclosure off shows every key at once. The failing checks are `3f6596e2`, the fix
      `d5344578`; the start rule below is `8690caef` (its failing checks), `e6c5c69f` and `d799ea74`.
    - **M3, an anchor's slot in the dump (track C).** `RowsC.Dump` wrote each anchor's `slot`, which nothing on screen
      draws in sample mode; the pick inspector strip is off there. The field is dropped. The failing check is
      `cbdc4728`, the fix `66ef7e86`: an anchor's dump fields are its name, its place and whether it sits on a piece,
      which is what the anchor layer draws, and `d03_c.py` refuses any other field. The model keeps the slot for the
      console test that ties it to the core's places.
    - **M4, a word in a planting failure (track E).** The record's problem when planting fails now passes the played
      path's leak check, in a wording that a clean unit can carry too. The failing check is `b4a0a81e`, the fix
      `fe3ee53c`.
    - **M5, planted files the shell never reads (track E).** Sample mode reads packages, key map presets and the sample
      scripts from the build's staged `res://sample-root`, not from the unit's data root. `plant` refuses a file there
      and stops that unit before play, with a neutral record. The failing check is `1db19b03`, the fix `65233d40`, and a
      test pins the refused set.
    - **M6, status patterns (track D).** D1's dump lists each status pattern on screen with its role and shape word, as
      section 0.3 says. The failing check is `96eb8111`, the fix `791b2d82`, with a read's minor in `8bed5e0c`. Each
      line's `d.status` lists `{role, shape, views}` for each pattern that the line's own `status_patterns` object
      reports sent and drawn on a piece in Global or Local, in the words of `status-patterns.json`. A pattern fed but
      not drawn is not listed.
    - **Closure (Fable, on `152a5906` with track E's delta).** M1, M3, M4, M5 and M6 are closed, and M2 is closed as a
      mechanism with one consequence, O1. With disclosure on, the keys of rows that no level's `discloses.keys` names
      read as unbound in every unit but a newcomer's: working keys that no card can open. At a unit's start, for every
      profile, `StartDisclosure` also opens those rows and marks them used (`42af2f24`, `0e1cf6ab`). Before the run,
      track E also closed these: a planting failure or a refused planted file reads like a clean unit whose data could
      not be copied (`failed`, exit 1; `d377cfb0`, `5f7d7b67`); a unit refused before the driver starts reads only
      "refused: the unit could not start", with its reason in the run's own log (`14759c0f`, `4d4fd519`); the seal's
      temporary file is deleted on every failure, and no message carries a digest (`8df6fd74`, `4f374270`); no message
      the driver prints holds a leak word (`4e7b5cac`, `140a22d8`); and a unit stopped by a crash or the kill sends back
      its record and not its raw files (`67384ba4`, `b9d5445b`). Whether disclosure should ever blank a bound key goes
      to A3 under PV-3: the briefing calls it soft disclosure, and ADR-D01.74 says the key map never changes silently.
      The binding holds through these changes.
    - **Run-side items (track E, before the run).**
      - A missing ledger folder fails closed. A crash or the 30-minute kill writes a record that counts as an attempt
        (`b9ccf785`, `3d3530c7`).
      - `learn` is written only while the Learn pane is shown (`30a56f3b`, `7e0802b8`).
      - "Transferred" is reported "not measured" (`8ced99d3`, `11331048`; PV-10). Fable's definition, for the record: a
        level is transferred when, in a session that is not a practice copy, the solver's own command log shows the act
        that the level's "Transfer" line in the learning sequence names. It is a local in-situ metric of later real
        sessions. Sample data has no later session, so part 1 never derives it, and K2 derives it from the command log.
      - The warm-up runs after every boot and is logged (`933f2611`, `d41e58fe`). It stops the batch when it fails for
        any reason other than the foreground rule. The report carries the cold-start hold in a machine-findings note,
        never as a planted defect, a false alarm or an agent's finding. It contradicts the owner's window rule of 26
        November 2026 on a cold start. It is Windows evidence from a cloud T4, not from the owner's machine.
      - The run's window units are `lj1-cap`'s units and J0's reach half; the four base-puzzle fixtures read the
        chrome's words and run headless.
      - The desktop: no unit of the run needs 2000x1200. The played resolution fits the VM's work area and is recorded
        in each unit's record, and the d03 suites' `desktop_min` follows it (`c66b3b59`, `841f3473`). Both dock
        breakpoints, 1600 and 1440, stay below it. The 2000-wide fit checks belong to the gate sitting on the owner's
        machine.
      - The runner package and the report merge before the run, not at C2. The launcher's default sealed list is the
        bound list (`5294e11e`).
    - **A test-isolation fix (integrator).** `e185c360` ends each preview test's folder name with a process-wide
      counter. The tests run on parallel threads and all open a `control` session in their folder, and two of them can
      read the same clock tick. One Windows shard failed that way: the second test found the folder in use.
    - **The report and the seal (0.5, item 12).** The runner, `run.ps1`, decodes the sealed list into a temporary file
      of the run user's own that the driver reads. Nothing prints it, and the file is deleted in a `finally`. The VM's
      report is the unjudged one. The catch rate needs a judged file that matches the agents' findings to the defects,
      and only someone who knows the list can write it. So Fable judges after END, and the report is re-run with the
      judged file. Fable accepts the report on the VM on three conditions: no agent has a revision pending when it is
      written, it is pushed once after the last batch, and the integrator does not read it before the run ends.
    - **The bound list.** List 2's first half still holds at `edf9caaf`: every recorded value is unchanged. Fable bound
      the second half to E1's built files at `edf9caaf`, then rebound it the same day for M1's practice units. The
      rebound list is stored undecoded in the private repository as `adr-d03/sealed/defects-2-bound-b.json.gz.b64`. The
      SHA-256 of the decoded file is `5244aac81afc7ff70fc6034ccf8bef5c1f62b4f9b6d03a48f03effd4a7c9b06f`. The integrator
      checked it only with `base64 -d | gunzip | sha256sum`. It is the list the run uses. Neither the unbound list 2 nor
      the first bound list (`ca813f91…`) is for the driver. Fable checked in code that every change in it lies under the
      unit's data root's `design` or `learn` tree and that none is in M5's refusal set. The driver writes a profile's
      passed levels into the unit's own `learn/progress.json` after it copies the data root and before any planted
      change, and track E changed only the `note` string of `levels.json`. Fable rechecked the binding with both facts:
      it holds. Fable rechecks again only if a later commit changes anything under `tools/looklab/data/design/` or
      `tools/looklab/data/learn/` other than a `note` string, or the ladder loader's rules in `Model/Learn.cs`.
    - **Disclosure at a unit's start (Fable).** A unit starts with the levels its profile has passed already opened and
      already used, so their keys read as quiet bound keys: a solver who has passed a level has used its keys, and a
      disclosed key quietens at first use. Only what the agent opens during the unit shows as new. The levels the
      profile has not passed start unopened.
    - **Dump rule.** A and B write no field. D's fields, its status list included, and C's outline hover and selection
      are on screen. C's revision is not; Fable accepted it because it is a sync counter with no puzzle content. C's
      anchor slot is dropped (M3). E's `learn` is written only while shown.
    - **Minors.**
      - `29e3097c` edited two lines of A1's failing check: it now allows `session.branch.replay`, and a pin was renamed.
        Fable confirmed that the check still fails on the defect.
      - `c3199e93` relaxed A3's own `assertEqual` to `assertLessEqual`. The focus allowlist stays `<=` until phase 3
        ends, and then becomes equality.
      - Track E edited `ShellChrome.cs`, track A's file, in three commits in phase 2, and adds one line before the run:
        the start of each unit's disclosure (`LearnLadder.StartDisclosure`, with D02 on only). Track C's merge refreshed
        the digest in `docs/wiki/evidence/owner-sitting-2026-11-25-results.md`. Both are recorded here as exceptions to
        section 11 item 12's file table.
      - PV-4's record: Try shows the task and switches the layout; it does not load a fixture's state. That is enough
        while every base fixture uses the one sample state.
      - Track E: `tests/test_gcp_run.py` says that its PowerShell skip is an environment skip. With minor 5, R1 gains a
        behavioural check (`73d58b27`). Minor 7: a raw run file that carries a leak word is withheld too (`a37a38ac`,
        `6780a4c9`).
      - Phase 3: `D03ELadderEnablesNothing` compares command ids, not each row's availability (E). Friction entries'
        fields are not checked and no .6cs checker is wired (E). `StartDisclosure` marks a key name used in every
        context, and a later key set keeps the old names (E). C1's check must fail when the strip only prints its
        refusal (C). `RowsA.Palette` is set and never read (A).

## 12. Part 2: the build after A4

Revision 3 of 7 December 2026, written by Fable after A4. It takes the room that section 7 left. Parts of sections 0
to 11 that it changes are named here; the rest stands.

**What changed.**
- A4 is done (owner, 7 December 2026: `docs/wiki/decisions/owner-decisions-2026-12-07-adr-d03-a4.md`). The record's draft text is
  `docs/architecture/1.0/design/adr/ADR-D03-canvas-ui-ux.md`; this part cites its items as ADR-D03.n.
- **Who builds** (owner, 7 December 2026, relayed by the integrator): Fable writes the ADR text, this framework and the
  build; the integrator reads each pull request once with a fresh smaller Claude subagent, merges and records. This
  replaces the split of 25 November (Fable frames, Opus builds, Fable reviews at checkpoints), so checkpoints C0 to C3
  give way to that one read per pull request.
- **Priority** (the same message): most of the build now. Measurement waits for next week: frame rate, PresentMon and
  the owner's sitting. For now it is enough that the product opens and works on a Windows machine.
- Another session builds the windowed side panels (A4 item O-2) and a Windows capture lane. Part 2 touches neither.
  O-2 merged on 7 December (pull request 500), so `Chrome/Ui/ChromeFrame.cs` is open to part 2's steps again.

Evidence kind: as part 1. Source reading in a Linux cloud session with no .NET SDK, no Godot and no Windows. Every
statement about the code is a lead until a test confirms it.

### 12.1 Rules of part 2

Section 1's rules hold, with these changes.
- **Tracks and files.** The tracks keep their letters and their files (section 2), and the steps continue the
  numbers: A9, B7, C8, D6, E7. Files that no list named are assigned here:
  - to A: `Chrome/Model/RadialHold.cs`, `GripFrame.cs`, `ContextMenus.cs`; `Chrome/Ui/ShortcutSheet.cs`,
    `ContextMenu.cs`; `tools/looklab/data/design/keymap.json`;
  - to B: `Chrome/Model/PinnedCards.cs`, `SetupSearch.cs`; `Chrome/Ui/SolvingSurface.cs`, `DraftLine.cs`,
    `SetupSlotView.cs`, `PinnedCardsPanel.cs`, `ToolSlotBox.cs`; `Live/LabSolve.cs`;
  - to C: `Chrome/Model/PanelStates.cs`, `LocalPlan.cs`, `ViewBinding.cs`, `ViewPanes.cs`, `PieceFilter.cs`,
    `LayoutTracker.cs`; `Chrome/Ui/PanelStateBox.cs`, `PreviewCompare.cs`, `PieceFilterUi.cs`, `InstrumentGlyphs.cs`;
    `tools/looklab/data/design/workspaces.json`;
  - to E: `Chrome/Ui/HelpCard.cs`.
  A new file belongs to the track of the step that adds it.
- **Another session's files.** `Chrome/Model/FrameFit.cs` and whatever else the integrator names for O-2 and the
  capture lane. A step that needs `Chrome/Ui/ChromeFrame.cs` (C17 to C21, and the status line of A10 and D6) comes
  after O-2 has merged, or stays in a region the integrator names as safe.
- **Keys and words.** Part 1 invented none. Part 2 adds exactly the keys and words that A4 settled, each named in its
  step with its ADR-D03 item; `keymap.json` and `workspaces.json` are edited only by those steps. Anything else stays
  a draft row with no key.
- **The command table** (`docs/progress/1.0/command-table.json`) is still not edited. New rows are draft rows in
  `tools/looklab/data/design/command-rows-d03.json` and row requests CR-D03-5 onward (section 12.5).
- **The core and the host.** No step changes `renderer/core` or `renderer/bridge`. A step that finds it needs either
  stops and reports. The interface changes that the picks need are listed in ADR-D03's section 9 for the owner's
  acceptance under PHS.52; until then their steps build the chrome half and the unavailable state of the scene half.
- **Checks.** L on every step. F and S (one `workflow_dispatch` of the Windows workflow with `tier: full`) at the end
  of each block, because nothing compiles C# on Linux; a block's pull request merges only on a green full-tier run of
  its head. W and G rows wait for the owner's sitting (section 12.6), and no step waits for them.
- **Pull requests.** One draft pull request per block of section 12.4, not one per commit. Each body names the owner's
  change of 7 December and the checks that ran.
- **Defect steps** still commit their failing check first.

### 12.2 The pick map

Every item of the A4 card, in the card's order. "Pick" is the option the owner took; a star marks the eight that are
not the recommended option. "D03" is the step that builds the item on sample data; "K2" is what is handed on, with the
reason. Art is listed in `adr-d03-art-hooks.md`, section 11.

| Item | Pick | ADR-D03 | Gap rows | D03 step | K2, with the reason |
|---|---|---|---|---|---|
| T1-Q1 | a | .3 | D03-F-03, F-04 | C18 | none |
| T1-Q2 | a | .4 | D03-F-11 | C19 | The session's per-layout state and the user's store are the session store's; `file.layout.export` and `file.layout.check` are new rows |
| T1-Q3 | a | .5 | D03-F-11 | C19 | A real session's layout needs a stored layout value |
| T1-Q4 | a | .6 | D03-F-12 | C20 | No frozen format carries a layout value: the payload packet and a route for a whole layout value come first |
| T1-Q5 | a | .9 | D03-F-16 | A19 | none |
| T1-Q6 | a | .10 | D03-P-12, P-34 | C17 | A read revision per panel, so that real data can say "Stale" |
| T1-Q7 | a | .8 | D03-F-11 | C21 | none |
| T2-Q1 | 1 | .15 | D03-C-01, C-05 | C11 | A `.6cs` binding for Local plans: the language product is frozen |
| T2-Q2 | 3 * | .16 | D03-C-03, C-06 | C14 | `Session::open_snapshot(At)` and a reference pose slot (core); select-to-frame time; a style slot for the outline (core) |
| T2-Q3 | 1 | .17 | D03-C-07 | C15: pin, return, held flip | The split wipe needs two states in one pane (core) and a gate row of four full panes |
| T2-Q4 | 1 | .18 | D03-C-10 | C12 | none |
| T2-Q5 | 1 | .21 | D03-C-14 | B10, C8 | The engine's block records; D03 draws sample blocks |
| T2-Q6 | 1 | .22 | D03-C-14 | B10, A14 | none |
| T2-Q7 | 3 * | .19, .20 | D03-C-08, C-10 | C12, C13 | An amount per class in the core's style table, and a G4 check per shipped amount |
| T3-Q1 | A | .27 | D03-S-03 | C8: the default only; both forms are built | The glance test confirms it (E10) |
| T3-Q2 | i | .28 | D03-S-03 | B7 | none |
| T3-Q3 | A | .29 | D03-S-03 | B8 | none |
| T3-Q4 | A | .30 | D03-S-01, S-07, S-10 | A14 | `setup.search` has no row, so S stays unbound |
| T3-Q5 | B | .31 | D03-S-05 | none: as built; D8 fixes the dump's rail lines | The glance test compares ticks; whether a click on an open cell misses in the product |
| T3-Q6 | A | .32 | D03-S-08, S-09 | B12 | `operation.check` on the host under OV-5; until then the chip reads "unchecked" |
| T3-Q7 | A | .33 | D03-S-17 | B13 | The kernel's cycles read; arrows anchored in the scene (core, after revision 4's experiment 5) |
| T3-Q8 | A | .34 | D03-P-32 | B11 | The piece-position read in frame mode |
| T3-Q9 | A | .35 | D03-S-18 | B9 | none |
| T3-Q10 | A | .62 | D03-T-04 | E12, E9 | The verdict against 3,000 hours, on K2's measured run |
| T3-Q11 | A | .63 | D03-T-05 | E10: the kit | The frames come from a Windows window; the owner answers the card |
| T4-Q1 | 1 | .36 | D03-E-08, F-06 | D6 | none |
| T4-Q2 | 1 | .38 | D03-E-08 | D13 | Running a cell is the language runtime's |
| T4-Q3 | 1 | .39 | D03-E-12 | D9 | The document services (LP4) behind the rows |
| T4-Q4 | 1 | .40 | D03-E-17 | D10 | The real import commit, its recovery checkpoint and undo journal |
| T4-Q5 | 1 | .42 | D03-E-21 | D12 | none |
| T4-Q6 | 2 * | .43 | none (run finding) | A10 | Dispatch carries the key that ran a command; an unbound key returns "no binding" |
| T4-Q7 | 1 | .37 | D03-E-08 | D6 | none |
| T4-Q8 | 1 | .41 | D03-E-17 | D11 | A `LayoutRef` that names a log's layout; a stored layout value |
| T5-Q1 | 2 * | .45 | D03-L-03 | E7: the diagram's structure | "Transferred" from the learning store; the plates and the drawing are the art line's |
| T5-Q2 | 2 * | .46 | D03-L-04 | A12 | The learning store keeps the used-key set |
| T5-Q3 | 1 | .35 | D03-L-05 | B9, E8 | none |
| T5-Q4 | 1 | .47 | D03-L-10, C-16 | A15 | none |
| T5-Q5 | 2 | .48 | D03-L-10 | A16 | none |
| T5-Q6 | 2 * | .49 | D03-L-10 | A17, A18 | The keymap store keeps the user's radials |
| T5-Q7 | 1 | .50 | none (run finding) | A13 | none; the wider move stays open until the acceptance run |
| T5-Q8 | 1 | .51 | none (run finding) | A13: a pin that the finder has one key | none |
| T5-Q9 | 1 | .52 | D03-L-08 | A9 | The registry exposes each argument's kind |
| T5-Q10 | 1 | .54 | D03-P-35 | D7 | The stop's notice waits for the job's Ended event |
| T5-Q11 | 2 * | .53 | D03-P-34 | A11 | The arm state in the command layer's dispatch; `job.stop` takes the armed job |
| T1-K1 | p | .53 | D03-P-34 | A11 | as T5-Q11 |
| T1-K2 | p | .11 | D03-S-02 | C17 | none |
| T1-K3 | p | section 6 | D03-F-09 | none: not settled | Docks with tabs and the "Gallery" layout stay open |
| T1-K4 | p | .6 | D03-F-11, F-12 | none: sample data only | The layout payload packet; who writes it is open |
| T2-K1 | p | section 6 | none | C15: a pin that the shell sets no cap of its own | More than four panes is a core change |
| T2-K2 | o * | .24 to .26 | D03-C-15 | C9, C10 | A numeric rate for the overlap case; the drawing is the art line's |
| T2-K3 | p | .16 | D03-C-03 | C14: a test that the main pair's binding is always committed | none |
| T3-K1 | p | .13 | D03-P-25, C-18 | C10: a test of the click rule on both puzzles | Accidental twists per 100 picks, counted in the acceptance run |
| T3-K2 | p | .35 | D03-S-18 | B9 | none |
| T4-K1 | p | section 9 | D03-E-16 | none | More than one revision per frame is a core change, as a K2 row with a gate run |
| T5-K1 | p | .46 | D03-L-04 | A12 | none |
| T5-K2 | p | .53 | D03-P-34 | A11 | as T5-Q11 |
| T5-K3 | p | section 10 | none | none: not proposed | Raised only if the acceptance run still shows mistaken commits |
| O-1 | 1 | .14 | fix-first item 2 | built: pull requests 498 and 499 | The frame-rate gate with the pan, at the owner's sitting |
| O-2 | 1 | .12 | fix-first item 3 | the other session | none |

Counts: 59 items. 47 have a step in part 2; 2 are built already or by the other session; 2 need no build beyond a pin
inside another step; 8 have no D03 build (T3-Q5, T1-K3, T1-K4, T4-K1, T5-K3 and the three that only repeat another
item: T1-K1, T5-K1, T5-K2). 34 items hand something to K2.

### 12.3 The run's findings

Each finding of the re-run that is the build's own behaviour (ADR-D03, "Facts every item rests on") has a step. They
come first, in block 1, because the acceptance run meets them first.

| Finding | Step |
|---|---|
| Typed text with no field focused runs single-key commands (digits switch the layout, P picks a phase) | A13 (T and D lose their keys; layout keys move to `work.layout.set`), A10 (the key names itself) |
| A job is stopped by an Esc that was closing something else, or with nothing open; no way to run it again | A11, D7 |
| The palette reads a role and a position as one argument, and refuses the echoed call form | A9 |
| `orbit.switch` with no argument unsets five cells in silence; E moves the Target without saying so | B8 |
| The top bar says Space while the key map says unbound | A12 |
| A file-not-found path in the error lamp and in Problems | D8 |
| The record's text lines list only rail cells with lock words; a click by name on an open cell misses | D8 |
| "Residual 14" reads as an orbit id | B7 |
| A command run in the command bar echoes nothing | D6 |
| Friction, 18 entries: a click "not found" on rail cells, on Jumble and on the named cap | D8 (the names the dump gives are the names a click takes) |
| Friction, 8 entries: `buffer.assign` refuses a role | A9 |
| Friction, 6 entries: "Active phase: Cleanup" | A10, A13 (a stray P; the notice names the key) |
| Friction, kernel rows: the palette finds nothing for "wanted" or a position; a typed cap number answers "no cap named"; Local's refusal points to a cap with no data | A9 for the palette's synonyms; the two cap entries are ADR-D02's surfaces and go to K2 (ADR-D03.60) |

### 12.4 Blocks and steps

Seven blocks, in this order. A block is one pull request. Hours are agent hours at part 1's scale.

**Block 1: the run's findings.**

**A9. The palette reads a call.** ADR-D03.52; T5-Q9; D03-L-08 (part).
- **Failing check first:** console tests that `>buffer.assign B p3599` and `buffer.assign("B", "p3599")` both resolve to
  the row with two arguments, and that "orbit O14" is a search and not a call.
- **Add:** in `Chrome/Model/Commands.cs`, one reader for a typed line: a line is a call only when it begins with a
  whole command id; arguments are split by the row's argument list, bare or quoted, and the form the program echoes
  reads back. Synonyms for the strip's roles ("wanted", "target", "buffer") find their rows.
- **Machine:** L, F. 5 hours.

**A10. A key reports itself.** ADR-D03.43; T4-Q6 (2).
- **Add:** `Chrome/Model/KeyNotice.cs`: the line "key · command label · arguments · result" in labels, with a console
  test of its word count (at most about 12) and that it never holds a `.6cs` line. `ShellChrome` writes it for every
  key that runs a row; the routed view's status line shows the same line.
- **As built:** a key with no binding writes no notice. The session's router takes the keys the chrome does not, so
  "no binding" is the command layer's to return, in K2, as ADR-D03.43 marks.
- **Hook:** the status line is C's (`Chrome/Ui/ChromeFrame.cs`); A10 calls the setter C5 added.
- **Machine:** L, F. 5 hours.

**A11. Esc arms, then stops.** ADR-D03.53; T5-Q11 (2), T1-K1, T5-K2; D03-P-34 (part).
- **Failing check first:** a console test of the rule on the sample job: an Esc that closes a transient neither arms
  nor stops; the first Esc with nothing open arms; any other input disarms; the second Esc stops.
- **Add:** `Chrome/Model/EscArm.cs`, the state; `ShellChrome` routes Escape through it before `transient.close`'s
  fall-through; the armed state shows on the job's ring (C17 draws the ring; until then on the Tasks row and the quiet
  status slot) and on the Esc keycap, as a seventh key state `armed` in `Chrome/Model/KeyMap.cs`.
- **As built, a known limit:** an Esc that closes a text field or an overlay while a job is armed leaves the arm
  standing, so the next Esc with nothing open stops the job. The closing Esc does not count as "any other input" yet.
- **Machine:** L, F. 7 hours.

**A12. Every acting key shows its label.** ADR-D03.46; T5-Q2 (2), T5-K1; D03-L-04.
- **Failing check first:** with disclosure on, no bound key reads as unbound.
- **Fix:** in `Chrome/Model/KeyMap.cs` disclosure only adds the disclosed mark to a key that a level has opened and
  the solver has not used; the set of used keys is kept on the sample store. `StartDisclosure`'s workaround in track
  E's `Learn.cs` goes (hook: E removes it in the same block).
- **Machine:** L, F. 3 hours.

**A13. Stray keys.** ADR-D03.7, .50, .51; T5-Q7 (1), T5-Q8 (1).
- **Edit `keymap.json`:** T and D lose their bindings (theme and density stay palette rows with no key, as high
  contrast is); the layout keys 1 to 5 run `work.layout.set`, and focus and maximise run toggle rows whose undo class
  is layout, instead of `workspace.set`. Pins in `tests/test_d03_a.py`: no binding names `workspace.set`; the finder
  has exactly one key.
- **As built:** the edits are a key overlay, `design/keymap-d03.json`, which the shell lays over the default keys
  with D02 on. `keymap.json` is unchanged, so Look Lab's frame and every test that parses it with the table's rows
  alone stand as they were; K2 folds the overlay into the default when the keymap freezes.
- **Lead:** `ShellChrome` handles `workspace.set` for the digits today; the handler moves with the binding, and a
  console test shows that a digit adds a layout-history step and no step that `session.undo` reaches.
- **Machine:** L, F. 4 hours.

**B7. The Residual's words.** ADR-D03.28; T3-Q2 (i).
- **Fix:** the strip's Residual cell reads `<orbit> · <n> of <N> not exact` (`Chrome/Model/Solving.cs`), from the same
  number that sets the rail's length; a console test ties the two and checks that zero reads as exactly solved.
- **As built:** zero reads as exactly solved only when the orbit is exactly solved. With every position at Home and
  another class not zero or not known, the cell reads `<orbit> · 0 of <N> not at Home, not exact`.
- **After the outside review (A-2):** n counts pieces that are not exact, and a piece at Home in a wrong orientation
  is one. The residual holds the count of pieces at Home that are not exact (`OrbitResidual.HomeNotExact`), which
  whoever gives the state gives. Without it, and with an orientation error or an unknown frame on record, the cell
  reads `<orbit> · <n> of <N> not at Home, not exact` and the expansion's "Exactly solved" reads unknown. The sample
  gives the count as zero (demo data), so its screens read as before; the engine's count is K2's.
- **Machine:** L, F. 2 hours.

**B8. A strip change says who made it.** ADR-D03.29; T3-Q3 (A).
- **Add:** in `Chrome/Model/Solving.cs`, each command that changes the strip returns the changed cells with their old
  and new values; the notice names the key, the role and the change; each changed cell keeps a static edge
  (`strip.change`) until the next command (`Chrome/Ui/SolvingSurface.cs`); the hover readout holds the log's facts.
  Console tests on `orbit.switch` with no argument and on E.
- **Machine:** L, F. 5 hours.

**D6. The command bar.** ADR-D03.36, .37; T4-Q1 (1), T4-Q7 (1); D03-E-08 (part), D03-F-06.
- **Add:** the bar opens at the bottom of the routed view, in the status line's place, without dimming
  (`Chrome/Ui/ScriptWidgets.cs`); a call echoes with its result there; Enter in a view context opens it and F4 stays
  (`keymap.json`, by A13's owner in the same block).
- **As built:** Enter is bound in A13's key overlay, and a key binds a row, so the bar has a draft row, `script.bar`
  (CR-D03-13). F4 stays a host key.
- **Machine:** L, F. 5 hours.

**D7. Rerun after a stop.** ADR-D03.54; T5-Q10 (1).
- **Add:** a stopped job's row in the Tasks tab offers Rerun (`Chrome/Model/Inspect.cs`,
  `Chrome/Ui/InspectorPanels.cs`); the stop's notice names the key and the job.
- **As built, known limits:** Rerun starts the stopped job's origin again without the original call's arguments. A
  row offers Rerun once and is marked as asked before the host runs it, so a rerun that fails to start cannot be
  tried again from that row.
- **Machine:** L, F. 3 hours.

**D8. What the dump and the lamp say.** Run findings.
- **Failing check first:** the rail's dump lines list all 35 cells by the name a click takes; a missing sample file
  writes no raw path to the error lamp or to Problems.
- **Fix:** `Chrome/Ui/ScreenText.cs` and `Chrome/Ui/OrbitRail.cs`; the lamp's words in `Chrome/Model/Inspect.cs`.
  Whether a real click on an open cell misses is a window question for the sitting (section 12.6).
- **Machine:** L, F. 3 hours.

Block 1: 42 hours, 10 steps and 5 check commits.

**Block 2: the solving surface.**

**B9. Rewards.** ADR-D03.35; T3-Q9 (A), T3-K2, T5-Q3 (1); D03-S-18, conflict 9.
- **Failing check first:** with rewards off the completion entry still shows its slot; undoing the completing step
  withdraws the entry and the moment.
- **Fix and add:** the default is on (`Chrome/Model/SessionCells.cs`); the switch hides only the reward's drawing; the
  mark sits on the History entry that earned it (`Chrome/Ui/SessionPanels.cs`, A's file, by hook); the switch is a
  draft row with no key (CR-D03-7).
- **As built:** rewards were already on by default. Undoing the step that earned a completion withdraws its entry,
  the count in the session cell and the moment's mark, and applying that step again returns them.
- **As built, earned again** (after the read of block 2): an orbit whose entry does not stand is earned again when
  another step solves it, with the moment if no standing entry holds it; applying the old step again returns the old
  entry, and one orbit never has two standing entries. A completion is earned by the last entry that is applied in
  full, the rule History uses.
  - After the re-read: the log no longer reads the revision to tell completions apart, because sample data keeps its
    state and its revision when a step is undone. A step that does not stand never blocks a step made after it, so
    another step earns the orbit again at the same revision. A step made before the earning one never earns the
    orbit afterwards, so an undo still withdraws the completion on sample data.
  - With no entry applied nothing is earned. The one exception is the opening, before any History entry exists:
    what is solved then is recorded with no earning step and always stands (the D02 gate script reads those 11
    opening completions).
  - After the read of 1bc08305 (in block 3): the shell made its check only when the sample state changed, and a
    step, an undo and a redo change the History alone, so the next step after an undo earned nothing until the
    state changed. The check is now the model's `CompletionWatch`, which the shell keeps; it looks at the opening
    and whenever the sample state or the History changes. The console test drives that same watch through its
    events. No shell scene checks it: the shell's History steps are the core session's answers (a twist, an undo,
    a redo), so the scene needs the core open, and it is row 36 of the sitting.
- **Machine:** L, F. 5 hours.

**B10. Blocks.** ADR-D03.21, .22; T2-Q5 (1), T2-Q6 (1); D03-C-14 (model half).
- **Add:** `Chrome/Model/Blocks.cs`: the sample blocks as Library records, the active block (the Library's selected
  block, else the working orbit's Home block), adding and removing the piece at the Target, and for each view the
  set it outlines: Local, every block of the focus set; Global, the active block only, with one anchor per other
  block. Console tests: no block changes state; the active block is never chosen from the residual.
- **As built:** the model only. C8 draws it and A14's keys change it.
- **Machine:** L, F. 7 hours.

**B11. Pinned cards.** ADR-D03.34; T3-Q8 (A); D03-P-32 (part).
- **Add:** the cap defaults to 4 and is set from 1 to 8, with "Remove all" (`Chrome/Model/PinnedCards.cs`,
  `Chrome/Ui/PinnedCardsPanel.cs`); cards also show with Jumble off.
- **As built:** the cap and "Remove all" are controls in the panel's head, with no new row. The shell already makes
  its cards in every run with D02 on, so "with Jumble off" needed no change.
- **Machine:** L, F. 3 hours.

**B12. One commit bar.** ADR-D03.32; T3-Q6 (A); D03-S-09, D03-S-08.
- **Add:** frame mode and sample mode share one bar: the Draft line and a presented preview on one line, folding to
  two at the compact density (`Chrome/Ui/DraftLine.cs`; `Chrome/Ui/SessionPanels.cs` by hook); the chip reads
  "unchecked" where no check ran.
- **As built:** sample mode's bar is one line and folds to two at the compact density. Frame mode without sample
  data has no Draft line: the draft model is sample evaluation, and K2 supplies the draft service. A5 of part 1
  already built the "unchecked" chip.
- **Machine:** L, F. 5 hours.

**A14. The core loop's keys.** ADR-D03.30; T3-Q4 (A); D03-S-01, S-07 (part), S-10.
- **Add to `keymap.json`, in the view contexts:** Shift+E steps the Target through the active block's members; C and
  Shift+C add the piece at the Target to the active block and remove it; X and Shift+X set and release protection. S
  stays unbound. Handlers on sample data in `Live/SampleMount.cs`. The exact rows are confirmed with the integrator
  before this step (the card names the keys, not the rows).
- **As built:** the keys are in the key overlay (A13), in the two view contexts. C and Shift+C run the command
  table's `block.add_current` and `block.remove`, and X and Shift+X its `protection.position.protect` and
  `protection.position.release` (the integrator's ruling of 7 December 2026; the step was first built on three draft
  rows). The table has no row that steps the Target through a block, so Shift+E runs the draft row
  `target.block.next` (CR-D03-10). It passes a member that sits on Buffer A or Buffer B, and when every member sits on
  a buffer it refuses and says so. E passes Buffer A and Buffer B as well (T3-M2-2; the integrator's ruling of
  7 December 2026, built in block 3): with every unfinished position a buffer it refuses and says so. A position the
  solver names outright is taken as named, so an ill-formed tuple is still shown, through that act or a fixture state
  and never through a step.
- **As built, the sample's reading of the table's rows:** a block's member stands for one requirement. C adds the
  piece at the Target, and Shift+C removes that piece's requirement. The rows' arguments (positions, a mode and a
  revision; a requirement's name) are the command layer's, in K2, and sample data refuses an argument. X and Shift+X
  act on the Target's position, or on the position given as the argument. The table's confirm gate on release is the
  command layer's; sample data releases at once.
- **As built in block 3, X on a hovered rail cell:** X pressed while the pointer is on a rail cell runs the table's
  `protection.orbit.set` where that orbit has no whole lock and `protection.orbit.unlock` where it has one, each with
  the orbit, and the key's notice names the row that ran. Only the shell's key path asks the rail: the same row run
  from the palette keeps its own meaning. The whole-orbit kind alone changes, so an orbit's other kinds show again
  after an unlock, and a position the solver protected keeps its mark through both.
  - The sample's reading: each orbit row takes one orbit (`O07`). The table's `protection.orbit.set` takes a list;
    its argument and both rows' confirm gate are the command layer's, in K2, and sample data locks and unlocks at once.
  - Known limits: X sits in the two view contexts, so on the rail it resolves through the view the pointer was on
    last, and with no view hovered before it does nothing. LV4's fixture still names `protection.orbit.set` as the
    row it waits for, because the real row is K2's.
- **As built in block 3, the commit keys (D03-P-24; ADR-D03.32):** `keymap.json` binds Ctrl+Enter in the global
  context and Ctrl+Shift+Enter in the editor context to `operation.execute`, and `operation.preview.commit` has no
  default key. `KeyRules` counts both rows as a commit, so a run never shares a key with either. The commit bar's
  hint lists the keys of `operation.execute`, and the editor's own commit key raises that row. In the shell the
  preview's keys take the commit key for RowsA's row, which commits the same preview.
  - The D02 gate scripts press Ctrl+Enter as a chord, so they follow the key map and need no edit. A script that
    runs `operation.preview.commit` by its id stays as it is: the row exists, and the Explore menu's one press is
    that row's own meaning.
- **Not built:** S and Shift+S, which wait for `setup.search`'s row (CR-D03-6).
- **Contradiction, open:** C, X and S are three of ADR-D02.42's placeholder seat keys (Z, X, C, S). The current
  behaviour is kept: the seat chords are not routed in this build, and over a view the key map's cap shows the view's
  binding. It is settled with the seat keys (XM1, at G6), which is the owner's call then.
- **As built, the order until then** (after the read of block 2): while the Jumble host holds a seat, a plain seat key
  is the seat's: the frame neither claims it nor runs a row on it (`ChromeFrame.KeyHeldBack`,
  `KeyMapModel.SeatTakes`). With no seat held, a plain C or X runs only the view's row. Shift+C and Shift+X are no
  seat keys and always run their rows. A known limit: the hold is the stand-in `jumble.seat.hold`, so a physical
  press with no seat held runs the view's row at key-down, because the chords are not routed (CR-19).
- **As built, text focus:** a key that types runs no row while a text field holds the focus, whether or not the field
  is editing (`ChromeFrame.TextFocusKeepsKeys`, which the shell turns on with D02). A field that is focused and not
  editing leaves a typed key unhandled, and the keymap used to take it.
- **Depends:** B10.
- **Machine:** L, F. 4 hours.

**C8. The strip's default and the block map in the views.** ADR-D03.21, .27; T3-Q1 (A), T2-Q5 (1); D03-C-14 (view half).
- **Set:** the strip's column at the seam as the default form (both forms exist).
- **Add:** the block map drawn from B10's sets: outlines with the style cue the views already have for an outlined
  set, and Global's anchors as chrome glyphs placed by `Chrome/Model/CorePlaces.cs`, as the strip's anchors are. If
  the views have no free cue, the outline shows its unavailable state and the step reports it (ADR-D03's section 9,
  item 4).
- **As built:** the strip was already a column at the seam by default. The core's outline channel has no free
  entry, so no sticker is outlined (section 9, item 4 stays a request). The block map is a chrome layer over each
  view: ADR-D01.77's placeholder rectangle round the members' places, and the same placeholder's square alone as
  the anchor. `block.anchor` is not a role yet, so the outline's role draws the anchor.
- **Machine:** L, F; the drawn outline is a window row. 7 hours.

Block 2: 31 hours, 6 steps and 1 check commit.

**Block 3: learning and input.**

**E7. The ladder as a sequence diagram.** ADR-D03.45; T5-Q1 (2); D03-L-03.
- **Add:** `levels.json` gains each level's `after` list, word for word the arrows of the learning sequence's figure;
  `Chrome/Model/Learn.cs` lays the levels out in columns by those arrows (a layout by rank, no crossing rule beyond
  the file's order); `Chrome/Ui/LearnPane.cs` draws nodes and arrows with the card, Try and the two marks on each
  node, and "not measured" on the transferred mark. Every node is reached by the keyboard. Console tests: the layout
  uses every level once; an arrow enables nothing.
- **Art:** the nodes are plain boxes and the arrows plain lines; the plates and the drawing are hooks.
- **As built:**
  - `levels.json` is format `magic600-d03-levels/2`. A level's `after` list holds the sources of the figure's arrows
    into it, in the figure's order: 22 of the figure's 31 arrows. The other 9 end at a step of the language path,
    whose own file (`learning-path.json`) holds that step's list; they are not copied here. One arrow comes from a
    step of the language path into a level (S1 to LJ6): it is in LJ6's list, S1 has no node, and LJ6's node names it
    in words.
  - The layout is by rank: LV0 to LV15 are one row of sixteen columns, and LJ1 to LJ6 are a second row under LV7 to
    LV12, because LJ1 comes after LV6. The layout reads the arrows alone; no mark or check moves a node.
  - A node is a plain box with the card's button, Try and the two marks, each mark in its own half of a line: open
    or passed, then transferred or "not measured" (`marks.not_measured`). The sample store measures no transfer, so
    every level it does not list reads "not measured"; telling "not transferred" from "not measured" is the learning
    store's, in K2.
  - The keyboard: a node's two controls take the focus. Open card (from the palette) gives the node the focus once
    the Learn layout shows, and Tab and the arrow keys move between nodes from there. Known limits: no key of its
    own puts the focus in the diagram, and while a node holds the focus the chrome keeps plain keys from the session,
    as it does for the Focus layer editor.
  - The diagram is wider than its column, so it scrolls sideways and follows the focus. The ladder's column now
    takes two fifths of the pane, and the open card's words sit under the diagram.
- **Machine:** L, F. 9 hours.

**E8. The unlock surfaces.** ADR-D03.35; T5-Q3 (1); D03-L-05.
- **Add:** what a reward unlocks reads on the LV8 and LV10 cards, in place; the slots `reward.unlock.*` and
  `moment.whole_puzzle` exist as named surfaces with no drawing of their own.
- **As built:**
  - `levels.json` gives a level a `reward`: null, or the proposed slot and the words. Three levels carry one: LV8
    (`reward.unlock.first_insertion`), LV10 (`reward.unlock.first_block`) and LV15 (`moment.whole_puzzle`). The
    words are words of the level's Reward line in the learning sequence. LV14's reward is the moment on its History
    entry (B9), so it has no surface here.
  - The open card shows "Reward:" and those words on one surface under the card's rows. The surface is a container
    with no drawing; its meta `slot` names the proposed slot. The three slots are proposed and not accepted, so no
    role was added to the design system.
  - With rewards off (`reward.set`; `appearance.rewards.set` until K2 SM-01) the surface keeps its place and its words are hidden.
  - The card says what the reward is. Whether it has been earned, and the content it opens, are not on sample data:
    the occasion is recorded by the learning store and the content is the theory book's, both in K2.
- **Machine:** L, F. 3 hours.

**A15. The Grip frame radial.** ADR-D03.47; T5-Q4 (1); D03-L-10 (part), D03-C-16.
- **Add:** in `Chrome/Model/GripFrame.cs`, the 12 frames as two-key paths: the corner that takes mark 1, then which of
  the remaining three marks becomes mark 2 in ascending order. Console tests: the 12 paths reach the 12 frames once
  each; a path resolves through the group and not through a list position; the present frame's entry says it is
  already set. The radial's sectors and digits follow the present frame (`Chrome/Model/RadialHold.cs`).
- **As built:**
  - `GripFrame.Paths()` gives the 12 paths. A path's first key is the present mark of the corner that takes mark 1;
    its second key counts the other three present marks upward and names the one whose corner takes mark 2. Its frame
    is the frame whose marks 1 and 2 sit on those two corners, found by the corners and never by a place in the cap's
    list. Two corners fix one frame, so the 12 paths reach the 12 frames once each, and the present frame is always
    the path 1 1.
  - Two draft rows, one request (CR-D03-14), no key. `grip.frame.radial` opens the menu at the pointer.
    `grip.frame.path` takes the two digits; it runs the table's `grip.select` with the cap and the frame the path
    stands for now, so the grip changes only through the table's row. The present frame's path is unavailable with
    "this frame is already set", and a frame the cap does not take says so.
  - The menu is made from the present frame each time it opens: four sectors of three entries, such as "Mark 3 to
    1, 2 to 2", each with its path's two digits. `RadialMenu` gains the sizes of its sectors (none for every keymap
    radial, which are unchanged). `RadialHold.Layout` stacks each sector's entries at the sector's direction, on the
    smallest ring at which no entry meets another or the hub, and the overlay draws that. The first digit marks its
    sector and the hub names the next key; the second chooses. While the opening key is held, the entry nearest the
    pointer is the one release runs.
  - The radial's id is not under `radial.`: those ids are the keymap's, and the menu is generated and not editable
    (A17 and A18 edit keymap radials only).
  - It needs the grip, which is the live Jumble session's: where the core is not open, both rows read "Grip needs a
    live Jumble session". The d03-ui check `GripFrameRadialTakesTwoKeys` plays the two keys on the mounted overlay
    with a sample cap's 12 frames.
  - From the first Godot run of that check: at a small density an entry's themed height is more than the nominal
    one, and two entries of a stack met by a fifth of a pixel. The overlay now measures an entry and gives
    `RadialHold.Layout` the size it really has.
- **Machine:** L, F. 6 hours.

**A16. The twist radial.** ADR-D03.48; T5-Q5 (2).
- **Add:** a radial of the gripped cap's 11 twists, offered in Draft only: the eight third-turns in inverse pairs and
  the three half-turns apart; each entry appends to the active phase exactly as its key does.
- **As built:**
  - `GripFrame.Twists()` gives the 11 twists as cycles on the present marks, in the notation of the twist keys'
    meanings. A cap's rotations act on its four corners as the 12 even orders, so the 11 that move something are
    eight third-turns and three half-turns. The third-turns stand in inverse pairs, by the mark each pair leaves in
    place; the half-turns stand apart.
  - One draft row with no key, `twist.radial` (CR-D03-15), opens the menu: five sectors, a pair for each of the four
    marks and the three half-turns. A path is 1 to 4 and then 1 or 2, or 5 and then 1 to 3.
  - An entry runs the table's `operation.phase.append_twist`, the row a twist key runs, with its twist as the
    argument. On sample data the twist is text: the cap, the frame its cycle is read in, and the cycle. The command
    layer resolves these to the row's cap and exact rotation in K2.
  - It is offered in Draft only. The row reads unavailable with no grip ("Grip needs a live Jumble session"), with
    no Draft (the Draft is sample data's until K2 supplies the draft service) and while the route is Direct.
  - So the menu opens only where the core is open and sample data is mounted. The console tests and the d03-ui
    check cover the twists, the layout and the two keys; the opened menu in the shell is a sitting row.
- **Machine:** L, F. 4 hours.

**A17. Editing a radial from its row.** ADR-D03.49 (part); T5-Q6.
- **Add:** `radial.edit` from the palette's row menu, as a layout-history step on the sample store; the keymap file
  carries the user's radials (`file.keymap.apply`, which A7 built).
- **As built:**
  - `radial.edit` is the table's row; no draft row was added. Its argument is the radial and one edit:
    `<radial> add <command> [argument]`, `<radial> remove <entry>` or `<radial> move <entry> <place>`, with entries
    counted from 1 (`Chrome/Model/RadialEdits.cs`). A menu keeps two to eight entries. Each refusal is in words: no
    such radial, no such command, an entry it already holds, a menu that would hold itself, a place it does not have.
  - The palette's row menu shows one more item for each radial of the keymap, "To" and the radial's label. A press
    runs `radial.edit` with that row, so the row menu, the typed line and a script all take the same path.
  - The edit is one layout-history step named "Radial menu" on the sample store. The edited menu joins the user's
    key overrides, which the layout state holds, so undo and redo put it back and bring it again. A refused edit
    records no step.
  - The keymap file carries the user's radials: the override file writes each edited menu whole, reads back the
    same, and is a key set file that `file.keymap.apply` takes. Dropping the own bindings drops the own radials.
  - An entry with an argument takes its label from the row's label and the argument. The Grip frame radial and the
    twist radial are generated and are not in the keymap, so `radial.edit` refuses them by name.
  - Without sample data nothing keeps the keys, so the row reads unavailable there (the keymap store is K2's).
- **Machine:** L, F. 4 hours.

**A18. The radial drag editor.** ADR-D03.49; T5-Q6 (2).
- **Add:** `Chrome/Ui/RadialEditor.cs`: the radial drawn open, entries dragged between sectors and in from the
  palette's rows; every drag has a keyboard twin (move entry left, right, out); each change is one `radial.edit` step.
- **As built:**
  - `radial.edit` with the radial alone opens that menu's editor; on a radial's own row the palette's row menu shows
    "Edit" and the radial's label. No row was added.
  - The editor draws the ring open, at the size a full menu of eight needs, so an edit moves no place. An entry
    dragged to another entry's place takes it, and one dragged out of the ring leaves the menu. Beside the ring a
    filter lists rows as the palette finds them, and a row dragged into the ring joins it. The ring's places are
    the "sectors" of a keymap radial; the two generated menus in sectors (A15, A16) are not editable.
  - The keyboard twins: on a focused entry Left, Right and Delete move it and take it out, and three buttons do the
    same; a press of a row, or Enter on it, adds it. The entries and rows take keyboard focus.
  - The editor edits nothing itself (`RadialEditorModel` in `Chrome/Model/RadialEdits.cs`): each gesture asks for
    one `radial.edit`, the shell runs it as one layout step, and the ring is drawn again from the keymap in force,
    also after `layout.undo` and `layout.redo`. A refused edit says why in the notice and leaves the selection.
  - A dragged entry shows no ghost under the pointer: the entry stays in its place until the drop. The drawn drag
    is a sitting row.
- **Machine:** L, F. 7 hours.

**A19. Settings search.** ADR-D03.9; T1-Q5 (a); D03-F-16.
- **Add:** a "Settings" group in the palette that lists every setting of Appearance, motion, keys and Tuning, each a
  live control in its panel; a mark on every value that differs from its default (`Chrome/Ui/AppearancePanel.cs`,
  `KeyMapPanel.cs`; Tuning's panel by hook to B).
- **As built:**
  - `Chrome/Model/Settings.cs` is the one list: each setting names its area, the panel and the control that hold it,
    its value and its default, both as the panel writes them. Appearance: theme, density, display scale, high
    contrast, the comparison character, scene look and rewards. Motion: reduced motion. Keys: the key set, the new-key
    marks and, where the host keeps them, the solver's own bindings. Tuning: the five seed knobs and, with the tuning
    panel, the colour of every role of the family in force.
  - The palette lists the list as the "Settings" group, under a heading, after the commands
    (`PaletteModel.Settings`). A search finds a setting by its label, its value, its area, the group's name and the
    word "changed", which lists every value that differs. A pinned setting stays with the pins. A setting's row is one
    draft row, `settings.show` with the setting's id (CR-D03-16): it opens the setting's panel and puts the focus on
    its live control. For a key setting it pins the key map open; for a role it switches Advanced on and narrows the
    panel's search to the role.
  - The mark is the tuning panel's own, an asterisk, with the default in its tooltip. The Appearance panel draws it
    beside each control that differs and holds a Rewards control, which until now was a row only. The tuning panel
    draws it after a knob's value; an overridden role already carried it. The key map's header holds the keys' live
    controls with the mark: the key set (a press takes the next one), the new-key marks, and the solver's own bindings
    (a press drops them), each asking for its row.
  - The theme's default is the family the window started with, because the shell follows the system's scheme. The
    new-key marks' default follows the levels: on once a level has opened keys.
  - Not built: a motion preset has no model yet (`motion.preset.set` is a row only), so reduced motion is the one
    motion setting. The solver's own bindings are listed only on sample data; the keymap store is K2's. The mark's
    glyph is the art line's to replace.
  - From the first Godot run of the d03-ui check: the scene look's setting named a control the panel does not have,
    so `settings.show` could not put the focus there. The panel and the list now take a choice's name from one
    place (`SettingsList.ChoiceControl`), and the check asks the panel for every setting's control.
  - After the read of block 3: a press of "Own" runs `keymap.defaults`, which drops the own bindings and the own
    radial menu edits and goes back to the default key set. On sample data it is now one layout-history step
    ("Key bindings"), as a key set and a radial edit are, so the layout's undo puts all three back; the control's
    tooltip says what it clears, and the notice names the radial menus it dropped.
- **Machine:** L, F. 6 hours.

Block 3: 39 hours, 7 steps.

**Block 4: the canvas.**

**C9. The state arrow's cases.** ADR-D03.24 to .26; T2-K2 (o).
- **Add:** `Chrome/Model/StateArrow.cs`: from the strip's state and a view's two anchors, one of the six cases of
  ADR-D03.25, with L_min, the 1.25 band and its memory (cleared at a commit and at a change of chart or pane), and the
  depth sign with its margin. `Chrome/Model/CorePlaces.cs` also returns each placed point's depth, and tells a point
  outside the pane from a point with no projection. Console tests: every case; the band; no case reads the residual;
  the arrow is absent wherever the strip shows `numeral.undefined`.
- **As built:**
  - `StateArrow.Of` reads the tuple and one view's two points and answers with a case and what is drawn: the arrow's
    two ends, or a mark and its place, by the ADR's instrument names. A point is placed, outside the pane or without
    a projection, and carries its depth (`SeenPoint`). Nothing is drawn yet; C10 draws it.
  - L_min is the host's, in pixels, with the pane's size (`ArrowMetrics`). The band is 1.25. The depth margin's first
    value is 0.08 in the units of the view's 3D picture; it is tuned at the sitting, with C10's row.
  - `ArrowMemory` is one view's memory of case (c). It holds for one committed revision, one chart and one pane; only
    two placed ends enter or leave (c).
  - `CorePlaces.Seen` gives a slot's point as a view sees it, and `Seer` hands that to a host. The anchors' own
    `Place` is the placed answer of the same function, so their places are as they were. A point at or beyond the 4D
    eye, or at a raw chart's own pole, has no projection for the arrow, although the picture places it.
  - Where the ADR is silent: in (d), a run to the edge shorter than L_min draws the directed outside mark alone, at
    the edge. With neither end placed nothing is drawn, and the case reads (d) where both ends are outside the pane
    and (e) otherwise. Where the strip shows `numeral.undefined` the case reads (f).
- **Machine:** L, F. 6 hours.

**C10. The arrow and the instruments in the views.** ADR-D03.13, .23, .24; T2-K2 (o), T3-K1; D03-C-15 (part).
- **Add:** each main view draws the case C9 gives, with the placeholder instruments (`arrow.state`, and the new marks
  as plain glyphs); a change of case is a cut. The dump names the case per view. A test of the click rule on both
  puzzles: a plain click picks, Ctrl+click twists, and no drag commits.
- **As built (the arrow):**
  - `Chrome/Ui/ArrowLayer.cs` is one view's layer. It lies over the block map and under the strip's anchors, takes
    no input, and draws what `StateArrow.Of` answers for that view's own two points. It reads the case again each
    frame and draws again when the case, the mark or an end has changed, so a change of case is a cut.
  - The placeholders are the art hooks list's (section 11.1), in the colour of `arrow.state`, because the design
    system has no slot for the new marks yet: the overlap mark is a ring at the Target's anchor, with a dot inside
    for "toward" and a cross for "away"; the outside mark is a short bar, on the pane's edge with a chevron where it
    has a direction. A derived Wanted piece has a dashed shaft. The arrow's square stands only at a placed head.
  - L_min is four times the grip mark's radius at the present density (`ArrowLayer.MinLength`). It, the band and the
    depth margin are first values for the sitting.
  - Only the shell turns the arrow on, with D02 on and sample data (`SampleMount.DrawArrows`). Global judges by the
    chart it draws; Local judges in the opening the core draws it in, and its memory of case (c) is also cleared
    when it changes between the cap's chart and a raw chart.
  - The dump (`c_views.arrow`) holds, per view, the case by its letter, the two ends, the mark and its place, and
    whether the Wanted piece is derived. It holds no length. `arrow_problems` judges it against the strip's anchors
    in the same dump, at every step where the base-pick and the Hopf-anchor runs check the anchors.
  - The d03-ui lane drives the layer through cases (b) to (e), the band and a change of chart, and the undefined
    strip, on points it names itself.
- **As built (the click rule):**
  - Two window scripts with their expectations in `renderer/shell/d03_c.py` and Linux tests on synthetic dumps.
    `d03-c-click-rule` runs on the Jumble puzzle, on the fixture and the cap of `grip-frame`: a plain click picks; a
    plain click at the grip's centre, where a Ctrl+click twists, only picks; Ctrl+click there commits exactly one
    twist; then a left drag, a right drag and a Ctrl+left drag, each from the gripped cap, commit nothing, are
    refused nothing and pick nothing. `d03-c-click-rule-base` runs the same clicks and drags on the base puzzle.
  - The base puzzle has no grip in this build (conflict 1 leaves grip twists there out), so its Ctrl+click twists
    nothing and the run checks only that it commits nothing. The run fails, and says why, on a build where the base
    puzzle shows a grip: the Ctrl+click must then be judged as the Jumble run's is.
  - The player gains two steps: `"ctrl": true` on a click, and `grip_pick`, a plain click at the grip's centre. The
    dump gains `c_views.pan_steps`, so a run can tell a pan from a turn.
  - The scripts inject their input inside the shell. They prove the shell's rule and nothing about Windows input,
    and the rate of accidental twists per 100 picks stays the acceptance run's. A unit's script can make the picks
    it counts: since the outside review (A-16) the solve test's units take the player's `pointer` step (D18).
- **Machine:** L, F; the drawn arrow and the two click-rule scripts are window rows. 6 hours.

**C11. Local plans.** ADR-D03.15; T2-Q1 (1); D03-C-01, C-05.
- **Add:** in `Chrome/Model/LocalPlan.cs`, a named preset: the framing, a focus predicate, the class opacities, the
  orbit highlight and the optional pending overlay; one row restores the default plan; a sample script sets a plan
  through the route scripts already have.
- **As built:**
  - `Chrome/Model/LocalPreset.cs` holds the preset (`LocalPreset`) and the plan Local has (`LocalPlans`). The file is
    new: D02's console test reads `LocalPlan.cs` whole to prove the framing rule reads nothing of the state, so the
    framing model stays as it was.
  - A preset names five things: whether Local re-frames on a selection; one of the predicate focus layers Local has;
    an amount from 0 to 1 for each element class it names; an orbit to highlight; the pending overlay's switch. It has
    no field for the pick layer or for how the inactive layers show, and no plan moves either.
  - Setting a plan is all or nothing: a preset Local cannot take is refused in words and changes nothing. The plan
    works on Local's own focus layers, so its focus, amounts and highlight are the ones the layer keys already show.
  - One draft row with no key, `view.local.plan.default` (CR-D03-12), restores the default plan. With the default
    plan in force and nothing changed by hand it reads unavailable and says so.
  - The scripts hold the plan (`LabScripts.Plans`), and both hosts hand them Local's layers. The sample entry
    `layout.orbit_plan` sets the working orbit's sample plan through the scripts' queue, as every sample entry runs.
    Its `.6cs` text is sample text; the binding for Local plans stays K2's.
  - Local's frame carries the plan's mark, "plan: " and the name, with a tooltip that says each part; under the
    default plan it carries none. Global never carries it.
  - The shell gives the plan its own framing rule (`ShellLocal.Plan`), and the plan's pending overlay is the script
    overlay the preview already has: the row `preview.overlay.script.toggle` runs where the two differ.
  - Not built here: the scene draws the stickers' amount as one of the core's three states (C13) and no other
    class's, and the highlight has no drawing in the core yet. "Per view" (D03-C-05) stays open: there is one plan,
    and it is Local's.
- **Machine:** L, F. 5 hours.

**C12. View presets and the pick layer.** ADR-D03.18, .19; T2-Q4 (1), T2-Q7; D03-C-08, C-10 (part).
- **Add:** presets are called from a held-key radial, from palette rows and from a switcher on the view border that
  shows the present preset's name; a preset stores definitions and never the pick layer; the pick-layer keys mount in
  frame mode; the `pick.layer` mark changes once per change and the status line names the layer. Console test: no
  preset changes the pick layer.
- **As built:**
  - `Chrome/Model/ViewPresets.cs`: a view preset is a name and the row that applies it. Global's presets are its
    three charts, by D02's rows `view.preset.global.*`; Local's are its plans (C11), on sample data. No entry and no
    plan has a field for the pick layer.
  - The three ways to call one: the preset's own palette row; the draft row `view.preset.radial` (CR-D03-12), which
    opens the presets of the view that keys go to as a radial menu whose entries run those rows; and the switcher on
    the view's border (`Chrome/Ui/PresetSwitcher.cs`), which shows "preset: " and the present name and lists the
    presets with the present one checked. A row that cannot run now is listed off with its reason. A view that
    offers no preset carries no switcher.
  - ADR-D03.18's "held key" is the key the keymap binds to the radial row, and the row opens the menu as the Grip
    frame radial's row does. Its default key is Shift+V in the two view contexts (block 5's first step, below); the
    draft radial rows of A15 and A16 have none.
  - The pick layer (`PickLayer`, same file): the view's frame keeps the layer's mark in the slot `pick.layer` and
    replaces it in place when the layer changes, never when the same layer is set again. Both sample hosts and the
    shell show the mark through `ViewFrame.ShowPickLayer`. The status line ends with "picks " and the layer where the
    host asks for it: the shell does, in both its modes. Look Lab's own host keeps the mark alone, as it had it, so
    its screens keep their words: the four words (two for each view) put two of Look Lab's workspaces over the A5
    sweep's word limits, which the first local sweep of the finished block showed.
  - The layer keys (6 to 0, and F10 for how the other layers show) mount in frame mode on the base puzzle only
    (`JumbleHost.OwnLayers(picks)`): ADR-D02's own views draw no pick layer, and its gate scripts stay as they were.
  - The shell mounts the presets with D02 on. Look Lab's own host mounts no switcher, because its registry holds no
    D03 row; the d03-ui check mounts one and stands in for the host.
  - The dump gains `global_preset`, `local_preset`, `pick_layers`, `preset_switchers` and `pick_words`, and the
    window script `d03-c-presets` judges them at every wait.
  - Not built here: what a click names by layer in the scene. The layer is display state until the core picks by
    layer (K2); the shell's click still picks a sticker.
- **Machine:** L, F; `d03-c-presets` is a window row. 7 hours.

**C13. Class opacity.** ADR-D03.20; T2-Q7 (3); D03-C-10 (part).
- **Add:** an amount from 0 to 1 per element class (`Chrome/Model/Gallery.cs`), with a control in the view's
  inspector section; the picking rule of ADR-D03.20 as a console test. The scene draws the nearest state the core has
  (full, dimmed, hidden) and the control says so, until the core's style table holds an amount.
- **As built:**
  - `Chrome/Model/ClassOpacities.cs` holds the rule: an amount of 1 is normal, 0 is hidden and anything between is
    dimmed. `FocusLayers.CanPick` now picks only a class at 1 (it picked down to 0.25 before). It is the rule in the
    model and nothing at run time calls it: only the console tests and the d03-ui check do. The shell's picking is
    the core's ID pass, which answers no instance for a dimmed or hidden piece. The amounts are the layers' own, one
    set for each view, kept as set from 0 to 1.
  - The Inspector's View section gains five fields, one for each class, after the shape fields; they follow the
    section's scope (both views, Global, Local). A field under 1 says beside its label what the scene does with it:
    "drawn dimmed" or "drawn hidden" for stickers, "kept, not drawn" for the other four classes. The label's tooltip
    says that the core draws three states until its style table holds an amount, and that only a class at 1 is
    picked.
  - The binding is the model's (`ClassOpacities.Bind`): an edit sets the amount on each view the scope writes, and an
    amount set elsewhere, such as a Local plan's (C11), shows in the section without counting as an edit.
  - The scene: stickers are the one class the core draws as a class. The shell's style path
    (`D02/ShellStyle.cs`, `Focus`) gives the view the state of its stickers' amount on every piece; a protection
    conflict still breaks through. The core's ID pass answers no instance for a dimmed or hidden piece, so a view
    whose stickers are under 1 picks nothing.
  - The core has one mode for each view, so a sticker class under 1 wins over the focus layer: its state is on
    every piece, the focus layer's members included, and the focus layer is not drawn until the class is back at 1.
    A hidden class hides everything, and a dimmed class dims everything alike, under a dimming or a hiding focus.
    Console test `D03C13AClassUnderFullTakesTheWholeView`.
  - After the read of block 4 (the integrator, 7 December 2026): the first rule drew the stronger of the two, so
    under a hiding focus layer the members of the focus layer drew full while the class was dimmed, and a full piece
    is picked. That contradicted ADR-D03.20, and the rule above replaces it. Known limit: under a hiding focus
    layer, lowering the stickers' amount from 1 shows the hidden pieces again, dimmed, until the core's style table
    holds an amount.
  - Only the sample mode has the Inspector, so the control is there (`--d02 --sample`); Look Lab's own View section
    stays its parameters. The dump gains `sticker_opacity` and `sent_modes`.
  - Not built here: a drawn amount (K2: an amount per class in the core's style table, and a G4 check for each
    amount that ships), and any drawing for the cells, grips, axes and orbit classes.
- **Machine:** L, F. 6 hours.

**C14. History views and the moved outline.** ADR-D03.16; T2-Q2 (3), T2-K3; D03-C-03, C-06 (part).
- **Add:** selecting a History entry binds the history views (`ViewBinding.At`) to that position on the sample
  history; hover binds nothing; the main pair's binding stays committed (a test). The main pair outlines the present
  places of the pieces the selected entry moved, with the cue D02 already uses for a moved set. In a Jumble session
  the history view reads unavailable. A Look Lab check script for the outline (the record's one Look Lab check).
- **As built:**
  - The selection is the History dock's own (`Chrome/Ui/SessionPanels.cs`, `HistoryPanel.Selected`): a press on an
    entry's row selects it and marks the row, a press on the selected row clears it, and Enter or Space does the same
    on a focused row. Hover selects nothing. A commit after an undo takes the entry off the line, and then it is no
    selection. Rows take a press only where a host follows the selection, so Look Lab's own dock and the shell's
    own History dock are as they were.
  - One history view, a free pane beside the pair. The table's `view.open` and `view.close`, each with the argument
    `history`, open and close it; no row is added. Its binding is `ViewBinding.At` after the selected entry's last
    move, counted in moves of the sample History, and the head's position with nothing selected. The pane's head
    carries the binding chip, as every free view does.
  - On sample data the view says its position, the entry and its moves in words, and says that the past state is
    drawn there once the core opens a snapshot. No scene is drawn in it.
  - The main pair's binding is never set by a selection (`Chrome/Ui/HistoryViewPanel.cs` binds its own pane only;
    console test `D03C14ASelectedEntryBindsTheHistoryView` and the lane's check both hold the pair's binding fixed).
  - The outline: the pieces an entry moved are the sample status map's, as the draft's preview reads them, so the
    outline draws on the bound sample state that map names and on no other. The style path
    (`D02/ShellStyle.cs`, `MovedNow`) asks for them each time the style is sent and draws them in the moved set's
    cue (palette entry 15, the half-turn flash's), under the hover's and the selection's outlines. The art hooks
    list's slot is `outline.history.moved`.
  - In a Jumble session both rows read "history views are not available in a Jumble session".
  - Only the shell turns it on, with D02 on and sample data. The dump gains `history` under the views: `selected`,
    `view_binding`, `pair_binding` and `moved`.
  - The Look Lab check is a check of the `d03-ui` mode (`Live/D03UiC.cs`, `HistoryOutlineFollowsTheSelection`), on
    Look Lab's own History dock with a handler of its own in the host's place. It prints
    `LOOKLAB_D03_HISTORY_OUTLINE entries=<n> outlined=<m>`, which `lane_d03.py` requires once with both counts above
    zero, and the lane's second injected fault, `d03-history-hover`, wires hover to the selection and must fail. It
    checks the rule and the wiring; how the outline looks on the pieces is the sitting's row 48.
  - Not built here: a past state drawn in the history view (K2: the core opens a snapshot at a position), more than
    one history view at a time, a style slot of the outline's own, and the moved pieces of a history that is not
    the sample's (K2: the engine's own record of what a transaction moved).
- **Machine:** L, F; the Look Lab check runs in the full tier's Godot lane. 8 hours.

**C15. Compare.** ADR-D03.17; T2-Q3 (1), T2-K1; D03-C-07.
- **Add:** a free view can be pinned and returned to committed; two states compare by a held flip
  (`Chrome/Ui/PreviewCompare.cs`); the split wipe is offered and reads unavailable with the reason that names the core
  change. A pin that the shell sets no cap on views of its own.
- **As built:**
  - The pin is on the binding (`Chrome/Model/ViewBinding.cs`, `Pinned`), so the chip in the pane's head says it:
    "history 5 of 8 · pinned", with the sentence in the tooltip.
  - `Chrome/Model/FreeViews.cs` holds each open free view's source. What drives a view offers it a source, and a
    pinned view declines it. The table's `view.pin` takes the view, and `on` or `off` after it; the view alone asks
    for the other of what it has. An unpinned view stays on its source until its driver acts again.
  - Returned to committed: the table has no row for it, so `view.committed` is a draft row (CR-D03-17) with no key.
    It unpins the view and puts it on the committed state; the next History selection moves it again. It does not
    change the selection.
  - The history view (C14) is the free view on sample data, named `history`. Its source is that record now. A
    selection offers it the entry's position; a change of the history counts a pinned position's moves again; a
    pinned view names the entry at its own position, whatever is selected. A view closed by its pane's own button
    is no free view any more.
  - The held flip is the preview view's (`Chrome/Model/Session.cs`, `PreviewModel.Flip`; the control in
    `Chrome/Ui/SessionPanels.cs`, beside the side button). Held by the pointer, or by Space on the focused control,
    a stage that shows one end shows the other in the same place; let go, it shows the first again. It changes no
    side and no preview. It is direct manipulation, as the scrub's click is, so the control runs no row. Its key
    is K, by a draft row (block 5's first step, below). With both ends side by side the control is off and says why.
  - Sample mode's stage is `Chrome/Ui/PreviewCompare.cs`, which draws what is shown now. The shell's drawn stage
    (`D02/ShellPreview.cs`) flips the opening it shows, the split's fall-back to one pane included, and its note
    says "Flip held".
  - The split wipe: the table's `view.compare.wipe` is carried by the shell with D02 on and always reads
    unavailable: "the split wipe needs two states drawn in one pane, a core change (ADR-D03.17); hold Flip in the
    preview view to compare two states".
  - No cap: the record holds any number of views and pins (console test `D03C15APinnedViewKeepsItsSource` pins
    twelve). How many panes draw stays the core's count.
  - Only the shell turns these on: the pin and the return with D02 on and sample data, the flip with D02 on. Look
    Lab's own preview view and History dock are as they were.
  - Not built here: a pin on the preview view or on a saved reference (K2: sample data holds one preview and no
    reference view), the split wipe (core: two states in one pane and its gate row), and the flip's motion, which
    stays a cut (art hooks, section 11.4).
- **Machine:** L, F. 5 hours.

**C16. Styles sent again after an adoption.** ADR-D03's section 9, item 4 (D02-18).
- **Failing check first:** after the shell adopts a new revision, the per-piece style words it had sent are sent
  again before the next frame.
- **Fix:** in the shell's style path (`renderer/shell/project/D02/ShellStyle.cs`, `ShellTint.cs`); no core change.
- **As built:**
  - What the path did. The shell sent the outline and fill words for the adopted revision only, at the step after
    the frame that adopted it. By the host's contract (`HostLibrary.SetPieceStyle`) the core drops both channels at
    an adoption, so the frame that adopts a revision draws no style word and the words come one frame late: at each
    committed twist, undo and redo. This is read from the code and the contract; no frame was drawn in this session.
  - The failing check: console test `D03C16AnAdoptedRevisionsFirstFrameDrawsTheStyleWords` plays the shell's step
    (plan, send, submit a frame) against a stand-in for the host that follows that contract. On the old rule it
    failed with "revision 2's first frame drew no style words".
  - The rule is `Chrome/Model/StyleSends.cs`: a step sends the adopted revision's words when they changed or that
    revision has none yet, as before, and it also sends ahead to the revision that is handed out but not adopted
    yet. The host holds those and sets them with the adoption, as it already does for the slice and the status
    channels.
  - `D02/ShellStyle.cs`: the words that go ahead are the ones that follow the pieces: the selection's and the
    hover's outlines and the error overlay, packed as the view styles in force read them. The words of the bound
    state (the tint, the overlay lines, the focus layer, the History entry's outline) still follow the revision's
    bind, one frame after its adoption, because its state is not known earlier. `ShellTint.cs` needed no change.
  - A held send is tried once for each pending revision and each change; a refusal leaves the adopted-only send.
    The dump gains `style_held` under the views: the revision and the host's answer.
  - After the read of block 4 (the integrator, 7 December 2026): the held send had no behavioural check. Its bytes
    and its record are now the model's (`StyleSends.Marks`, `StyleSends.Held`, `HeldSend`), and the shell's
    `SendHeld` only hands them to the host. Console test `D03C16TheHeldSendCarriesThePieceMarksOnce` holds the
    words and their order, the height mode's packing against `JumbleStyle.Encode`, and the record: against the
    stand-in host, a revision's first frame draws the pieces' marks; while the core has not finished a revision the
    send is made once, and again only at a change; a refusal counts as tried. For the words a held send can carry,
    the height mode's byte equals the plain byte today, so that part holds the function to `Encode` and cannot tell
    the two branches apart. A window check needs the core: it stays sitting row 50.
  - Not built here: the bound state's styles on the adopting frame (they need the new state's digests before its
    adoption), and the additive step that raises the style slots (core).
- **Machine:** L, F, S; the tint across a sweep is a window row. 4 hours.

**Carried over from the read of block 3** (the integrator, 7 December 2026), built with block 4's first step that
touches the shell's keys:
- X on a hovered rail cell (`SampleMount.OnRail` and the shell's `frame.KeyCommand` path) and the shell's commit-key
  path are proved by source-text checks only. Each gets one d03-ui check that drives the behaviour.
- Known limit: X on a rail cell does nothing until a view has been hovered, because the shell's key path asks the
  hovered view. The fix is to fall back to the view that holds the focus.
- **As built:**
  - The row a key runs is the solving surface's (`LabSolve.KeyRow`): the binding's own row, or the orbit's lock for X
    on a hovered rail cell. The sample mount hands it on and the shell's key path asks nothing else. The d03-ui check
    `XOnARailCellIsTheOrbitsLock` moves the pointer onto a cell, presses X twice through the frame's key path and
    sees the orbit lock and unlock, no position lock change, and X keep its own row off the rail. Look Lab's own
    host binds none of these keys, so the check stands in for the host, as the shell does.
  - The frame decides which key a pending preview takes ahead of a focused control (`ChromeFrame.PreviewKey`), and
    the shell names the rows. The d03-ui check `CommitKeysOnTheFramesKeyPath` sees Ctrl+Enter taken with a control
    focused, kept by a text field, an open overlay and a key capture, run `operation.execute` once and commit a
    sample session's preview as one History entry; in the editor's context Ctrl+Shift+Enter does the same.
  - The limit is closed for the rail: while the pointer is on a rail cell a view key goes to Global's context
    although no view was hovered yet (`ChromeFrame.ViewKeysWithoutHover`, which the shell sets with D02 on;
    `Keymap.Chain`, console-tested). Nothing else changes the chain, so a run driven by keys alone keeps its keys:
    a wider fallback would have let the chrome claim R, V, L and Enter before any hover.
  - The shell's own two lines (the key handler and the preview key's bookkeeping) stay pinned by source text; no
    lane here runs the shell.

**Folded in from the capture lane** (the integrator, 7 December 2026): seven of its scenes stopped at their first
step with the error lamp lit by a `FileNotFoundException` from the shell's start.
- Every sample start reads the caret's sample states (`tools/looklab/data/samples/caret-states.json`, D4) under the
  build's `sample-root`, and the shell build never staged that file. The read is caught and reported, so the lamp
  counted one failure from the opening, and those seven scripts are the ones whose expectations read the lamp.
- **As built:** `renderer/shell/build_shell.py` stages the file, and `tests/test_renderer_shell.py` stages a build
  and checks that every place the staged wiring reads under its root is there. The plant of the solve test refuses a
  change to the file, as it does for the other staged sample files. The lane's next run confirms it.

Block 4: 47 hours, 8 steps and 1 check commit, with the two carried-over checks.

**Block 5: frame and layouts** (after O-2 merges).

**Two capture-only scripts for milestone 1** (the integrator, 7 December 2026), so the capture lane can show what
blocks 3 and 4 added to the window.
- **As built:**
  - `d03-a-menus` (block 3): the radial editor on the view radial (`radial.edit`), Settings on one setting
    (`settings.show`), the command palette with a search, and the learning card LV8 (`learn.card.open`).
  - `d03-c-views` (block 4): the History view opened from the dock and following an entry (`view.open`), pinned
    (`view.pin`) with another entry selected, the presets' radial on Global (`view.preset.radial`), and the
    Inspector's View section on Global's scope.
  - Each runs in sample mode and expects only that every step found its control and that the error lamp is on with
    no error and no failure. Each is registered by its track's sidecar (`d03_a.py`, `d03_c.py`).
  - A History entry's label carries a name (`HistoryPanel.EntryName`) where the dock is followed, so a script can
    press an entry; the d03-ui lane checks the name and that a press on it reaches the row.
  - No lane here plays a window script, so the capture lane's run is their first play. The capture lane's tour
    names them on the capture branch only; that file is the capture lane's.
  - The capture lane's first run with them (the integrator, 7 December 2026): both played through. The same run
    showed the `smoke` script's expectation stale since A19: typing `tuning.` lists the nine draft rows and then the
    first rows of the Settings group, and each of those is the draft row `settings.show`, so it carries the mark as
    well (twelve marks for nine rows). The marks are right. The expectation now counts a mark for each row of the
    Settings group the dump shows, for as long as `settings.show` is a draft row, and no more than the palette's
    twelve rows (`tests/test_renderer_shell.py`). The cloud probe plays `smoke`, so it would have failed there too.
  - The same run's first play of `d03-e-ladder` found a defect of E2: from a layout that does not show Learn, the
    two Learn rows read "not in this build yet". The rows searched the scene tree for the Learn pane, and a pane
    outside the shown layout is out of the tree, so they ran only where Learn already showed. The rows now ask the
    frame for the pane by its id (`ChromeFrame.PaneContent`), and Open card lays the layout out before the card's
    node asks for the focus. The d03-ui lane checks that the frame answers a pane outside the layout and that a card
    opens in it; the rows' own lines are pinned by source text, and the capture lane's next run is the proof.
    The learning card in `d03-a-menus` was not shown for the same reason.
- **After the read of block 4** (the integrator, 7 December 2026): the comment on the shell's focus step says the
  rule as it is now (a class under 1 wins over the focus layer), and the held send's console test pins the height
  mode's bytes as fixed words.

**Two default keys** (the integrator's defaults, 7 December 2026; the sitting checks them, rows 51 and 52). C12 and
C15 left two keys open. Each key here is bound by no default binding, no other key set, no seat key of ADR-D02, none
of its held keys (Backslash, Down) and no pick-layer key (a console test).
- **As built:**
  - Shift+V opens the view presets' radial (`view.preset.radial`) in the two view contexts. V alone stays the view
    radial there. The menu is held by V, as every keymap radial is held by the last part of its key: release on an
    entry runs it, a tap leaves the menu open.
  - K holds the preview view's flip while a preview waits (the `preview` context). A key needs a row, so the flip
    has a draft row, `view.compare.flip` (CR-D03-18; `Chrome/Model/PreviewFlips.cs`). Run by a key, the flip lasts
    until that key comes up (`Chrome/Ui/KeyHold.cs`, which the shell mounts): the window losing the focus ends it
    too. Run from the palette, it stays until the row runs again; `on` and `off` say which.
  - The row follows the control: it needs a ready preview and a stage that shows one end, and reads unavailable with
    the control's own reason otherwise. The frame says "Flip held: showing before", and the key's notice carries it.
  - K was the last letter no binding had. Shift+V keeps both view radials on one key.
  - Known limit: a change of the preview while K is down (a scrub step) rebuilds the preview view, which lets the
    flip go, as it does for the control held by the pointer; press K again.
  - The d03-ui lane drives the key hold with key events; the shell's own lines are pinned by source text, and no
    lane here runs the shell.

**C17. Panel states.** ADR-D03.10, .11; T1-Q6 (a), T1-K2; D03-P-12, P-34.
- **Add:** `Chrome/Model/PanelStates.cs` holds two axes: content (empty, loading, error, ready, stale) and activity
  (idle, busy), so stale and busy can be set together; the plate, the stripes and the tab's ring with Cancel
  (`Chrome/Ui/PanelStateBox.cs`); a refused or budget-stopped slot never sets the error plate (a console test).
- **As built:**
  - The model keeps the two axes apart where a host turns them on (`PanelStates.TwoAxes`): the content is what it
    was, and the activity is what works in the panel, with the job where one runs (`PanelBusy`). Busy leaves the
    content alone, so a stale panel can be busy. The shell turns the axes on with D02; Look Lab's own host keeps the
    one state of ADR-D01.33, and its panels draw as they did.
  - The content draws in the panel. Empty, loading and error draw whole on the ground plate: the glyph, the word,
    the reason and the action (Retry on an error), under the slots `panel.plate.{empty, loading, error}`. Stale
    keeps its line with Refresh and draws stripes over the content (`panel.stale`); the content is not dimmed and
    stays in use under them.
  - The activity draws on the panel's tab, a rail button or a bottom tab (`PanelTabs`, called by the frame): an
    open ring (`panel.ring.busy`), what works there in the tab's tooltip, and Cancel beside the tab. While Esc has
    armed the stop of the panel's job (ADR-D03.53) the ring closes and holds a square (`panel.ring.armed`), so the
    two are told apart by shape. Nothing moves. Cancel takes the keyboard focus, as the plate's action does.
  - ADR-D03.11 is `PanelStates.OfSlot` and `SetSlot`: only a slot in error is the error plate. A refused and a
    budget-stopped slot read ready and idle, and a pending slot is busy over what the panel shows. Console test
    `D03C17ARefusedOrBudgetStoppedSlotIsNeverTheErrorPlate` goes over every slot state. No panel of the sample
    calls `SetSlot` yet: the tool panels of block 6 do.
  - In sample mode the sample's jobs show on their panels (`PanelJobs`): Tasks is busy with a running task and
    Scripts with a running script, by each origin's job that started last. Cancel beside the tab stops that job,
    and the jobs' own line says so. A busy state that names no job (the demo's) is let go by Cancel and says
    "cancelled" with its sentence.
  - The demo states (F12 in sample mode) now step empty, loading, error, stale, and stale with busy together,
    because busy no longer replaces the content. The demo leaves a panel's Cancel to the host.
  - The dump names each panel that is not ready and idle under the views (`panels`), by its content with "+busy"
    or "+armed". The script `d03-c-panels` plays the job, the arm, both Cancels and the demo states, and its
    expectation reads that dump. A bottom tab has a name (`DockTab_<id>`), so a script can press it.
  - The drawings are the defaults: the slots fix the names, and the art line paints them.
  - Not built here: the read revision per panel that lets real data say "Stale" ([K2] in ADR-D03.10). The health
    slot's words with no runtime (the rest of D03-P-34) are not addressed.
  - The d03-ui lane checks the plate, the stripes, the ring, Cancel and a frame laid out again on Look Lab's frame
    with the axes turned on for the check; the shell's own lines are pinned by source text, and no lane here runs
    the shell. Sitting row 53.
  - A finding of the capture lane's first play on a window (7 December 2026): a click on Cancel beside the tab,
    with the stop armed, stopped nothing. The press let the arm go, the tab was shown again, and Cancel was made
    anew before it saw the release. The Cancel that stands now stays the same button while its panel is busy.
- **Machine:** L, F. 6 hours.

**C18. Dragging a pane.** ADR-D03.3; T1-Q1 (a); D03-F-03, F-04.
- **Add:** a pane or tab drag draws its drop zones; a refused zone shows the invalid hint and `Frame.Drop`'s reason
  before the release; "Move pane" rows for the keyboard. No link-symbol drag for the pair.
- **As built:**
  - The frame's model says why a drop would be refused without making it (`FrameModel.DropReason`), and the drop
    itself refuses by the same line, so the reason before the release is the reason after it (a console test over
    every pane, target and zone).
  - The drag (`Chrome/Ui/PaneDrag.cs`; the shell turns it on with D02, and Look Lab's own host keeps its tabs as
    they were). A press on a free pane's tab, or on the empty part of its head, that moves 8 pixels starts a drag
    of that pane. The layer draws the edge zones of the pane under the pointer and fills the zone a release would
    take: an edge's outer quarter is that edge's zone and the middle is the tab zone (`PaneDrops.ZoneAt`), drawn
    where the dropped pane would lie. A hint in the zone says where the pane would go ("Editor: left of the views").
  - A zone the model would refuse is crossed and drawn in the invalid colour, and its hint says "Not here:" with
    the model's reason, before the release (D03-F-04's reason is now reachable). The release goes through the
    model: a refused one changes nothing and the frame says the reason in its notice, as it always did. Escape
    lets the drag go.
  - A group's shown tab can leave its own group: over that group its drop is made on another of the group's tabs.
  - The pair has no tab, so no drag starts on it, and no link-symbol drag was added.
  - "Move pane" is one draft row, `pane.move` (CR-D03-11; `PaneMoves`), with no default key: the palette and the
    command bar run it. A call takes one pane to an edge of the centre, alone and across its whole side
    (`FrameModel.MoveToEdge`). The argument names the edge (left, right, up, down), the pane after a colon, both or
    neither. With no pane it moves the free pane opened, shown or moved last; with no edge it steps that pane to the
    next edge, so the row alone, run again from the palette, takes a pane round the centre. The pair is "views": it
    moves the same way and keeps the larger share. A move is one layout-history step, as every layout change is.
  - This is one row with an argument and not four rows, so the owner accepts one id. The sitting says whether the
    palette's one row is enough or the four directions want rows or keys of their own.
  - The dump gives the centre's arrangement in one line under the views (`centre`); the script `d03-c-panes` plays
    the row and reads it.
  - The d03-ui lane drives the drag with pointer events on Look Lab's frame, with the drag turned on for the check
    and the targets' rectangles given by the check, because that lane runs before the frame is laid out. Where the
    zones lie on a real window, and the drag by a real pointer, are sitting row 54.
- **Machine:** L, F; the drag itself is a window row. 7 hours.

**C19. What a layout keeps.** ADR-D03.4, .5; T1-Q2 (a), T1-Q3 (a); D03-F-11.
- **Add:** each layout keeps its working arrangement for the session; "Save as" writes a named layout to the sample
  user store, "Reset" restores the preset, and no edit saves itself; "Load the session's layout" defaults to on and
  writes one notice when it takes effect; draft rows for export and check (CR-D03-8).
- **As built:**
  - The rules are one model (`Chrome/Model/LayoutKeeps.cs`), which the frame carries out for a host that gives it
    one (`ChromeFrame.Keeps`; the shell does with D02 on, and Look Lab's own host keeps its frame as it was, where
    selecting a layout again restores its preset).
  - Each layout keeps its working arrangement for the session: leaving a layout keeps the arrangement it had, and
    coming back shows it again against the layout's own, so it still reads "rearranged". Selecting the layout in
    use changes nothing. A layout whose own arrangement is refused is not entered.
  - "Save as" is offered in the top bar on a rearranged layout. The name is typed in place (Enter saves, Escape
    lets go); it has at most 24 characters and is never a preset's name or id. It runs the table's record write,
    `workspace.set`, with the argument `save:<name>`, so a refused name is said with its reason. The saved layout
    has a tab of its own after the presets and is the layout in use; the layout that was left keeps its edits.
    Saving under a name that is saved writes over it. The store's write count moves only here (a console test and
    the window script), and where the solver applies a layout file (A20), which writes each of the file's layouts
    as Save as does; ADR-D03.4 names both.
  - "Reset" restores a layout's own arrangement: the preset, or the layout as it was saved. With D02 on the bar's
    button runs the table's `work.layout.reset`, a step of the layout history, for the layout in use or for one
    named as `layout:<id>`; the row says when there is nothing to restore. `workspace.reset` does the same.
  - "Load the session's layout" is on by default. The session holds an arrangement per layout; the first time a
    layout opens, its arrangement takes effect, once, and one notice says so. After Reset it does not come back.
    The switch is the top bar's "Session layout" toggle and `workspace.set` with `session:on` or `session:off`;
    it decides at a layout's first opening only. A session layout that fails the check is refused whole.
  - The sample data: the sample session holds a layout for Gallery (its views wider), a layout that no other
    sample-mode script measures; the sample store, in memory, holds `sample-layouts.json` and
    `damaged-layouts.json`.
  - Two draft rows (CR-D03-8), with no key: `file.layout.export` writes the saved layouts to a file of the sample
    store (`magic600-layouts`, version 1: each layout's name and its arrangement in the frame's own stored form),
    and `file.layout.check` checks a file and loads nothing. One layout that is not a legal arrangement, a
    preset's name or a repeated name refuses the whole file, and the reason names the layout.
  - One validator on every route here: the frame's own (`FrameModel.Apply`, through
    `LayoutKeeps.ArrangementReason`) checks a layout's own arrangement, a session's layout and each layout of a
    file.
  - Left for K2: the session's per-layout state and the user's store in the session store, real files, and a row
    that loads a layout file (none is requested).
  - Checks: three console tests; the Look Lab check `ALayoutKeepsItsArrangement` on the bar; the window script
    `d03-c-layouts`. How the bar reads with a saved layout, the name field and the toggle is sitting row 55.
- **Machine:** L, F. 9 hours.

**C20. A layout preview.** ADR-D03.6; T1-Q4 (a); D03-F-12.
- **Add:** a sample script prepares a layout; a chip appears in the layout cell; the chip opens a schematic of named
  boxes that marks the panes the layout would close, with Apply and Dismiss; Apply is one layout-history step and
  nothing applies without it (a console test).
- **As built:**
  - A prepared layout is one model (`Chrome/Model/LayoutPreviews.cs`), for a host that gives the frame one
    (`ChromeFrame.Previews`; the shell does with D02 on, and Look Lab's own host keeps its frame as it was). A
    preview holds a whole layout value in the frame's own stored form, an id, a name, its source and the layout
    revision it was read at. Preparing it changes neither the frame nor the layout history.
  - A program prepares a layout by its change to a copy of the arrangement in force, or by a whole value; the
    frame's own validator (`FrameModel.Apply`) checks it on a copy, and a value it refuses is refused whole. A
    layout that would change nothing is said and not held. A new preview takes the held one's place.
  - The sample scripts: on a frame that holds previews the entries of the sample program `layout.6cs`
    (`side_by_side`, `stacked`, `studio`) prepare their layout and arrange nothing; `studio`'s density and key
    steps are not part of a layout preview and do not run there. On Look Lab's own frame they arrange it as before.
  - The chip is in the top bar, after the layouts' tabs: "Layout: Stacked". It opens a sheet in the window
    (`Chrome/Ui/LayoutPreviewSheet.cs`): the schematic's boxes are each open dock panel, the two main views by
    the pair's arrangement and ratio, and each group of panes with its tabs, in fractions of the frame; a box whose
    pane is not shown now is outlined in the preview's colour; one line under it names the panes the layout would
    close, with a cross. Enter is Apply and Delete is Dismiss; Escape closes the sheet and the chip stays.
  - Apply uses the held value and never a name: it runs the table's `work.layout.set` with the argument
    `preview:<id>` and is one step of the layout history, named "Layout preview: <name>", which `layout.undo`
    takes back. Dismiss lets the preview go and changes nothing.
  - A preview is stale after any layout change: a change of the stored arrangement, of the maximised pair, of the
    layout in use, of the density or of the labels (the frame names the last three to `LayoutPreviews.Rest`). The
    chip and the sheet say so, Apply is off with the reason, and the program runs again for a fresh one. A previews
    object that its host lets go is disposed and listens to the frame model no more.
  - Left for K2: the payload packet for `c600-layout-draft` and a route that carries a whole layout value from a
    program to the shell; until then a prepared layout lives in memory, on sample data.
  - Checks: two console tests (nothing applies without Apply; the schematic's boxes and what closes); the Look Lab
    check `APreparedLayoutIsAChipWithItsSchematic`; the window script `d03-c-layout-preview`. How the chip and the
    schematic read is sitting row 56.
  - Two findings of the capture lane's first play on a window (7 December 2026). The script's expectation was
    wrong: the stale preview was prepared with the history view open, so it would open that view again, and the
    dump says so. And the smoke scene, which runs with no core, never left its start: the flip row's stage was
    read from a preview that a session with no core does not have, so every dump threw. The stage is now set only
    where there is a preview. The script player ends a run whose dump fails, or whose step stands 60 seconds
    without its dump, with the reason in a "stopped" line, and the runner reports it last and names the step a
    stopped run reached.
- **Machine:** L, F. 6 hours.

**C21. A layout change says what changed.** ADR-D03.8; T1-Q7 (a).
- **Add:** one line in the layout label row and a one-time `layout.change` mark on each changed cell, for every
  change that is not the solver's own drag.
- **As built:**
  - One model names a change (`Chrome/Model/LayoutChanges.cs`), for a host that gives the frame one
    (`ChromeFrame.Changes`; the shell does with D02 on, once the window's first arrangement stands, and Look Lab's
    own host keeps its frame as it was). The frame notes each change at the change and names it when it is laid
    out again, before the bar is made.
  - The kinds are Layout, Focus, Maximise, Density and Labels. A layout step says the layout's name, or within one
    layout "opened" or "closed" with the pane's title, "views stacked", "views side by side" or "panes rearranged".
  - The line is in the top bar, after the layouts' tabs and the preview chip; it shares the bar's free room with the
    notice and is shortened where it does not fit. Its words are the kind, the last change, "(+N more)" for the
    others of a burst, "by" and the key, and "undo" with the key of `layout.undo`: "Layout: Analyse (+2 more) by 3;
    undo Ctrl+Alt+Z". Changes within two seconds of each other are one burst. The line stays until the next change.
  - Who made a change: a row that a key runs is the key's, and the shell names the key. A change with no key is the
    pointer's own while the pointer acts: from a button's press or release or a drag in the window's input until
    the frame's next process step, while a button is down, and at the drop that ends a pane drag. Everything else
    (a palette row, a script, an applied preview, an undo) is named without a key. The pointer's own step is not
    named and clears the line and the marks.
  - The undo key shows only while the layout history's newest step is the one in force (the host says so), so an
    undone step's line has none. Maximise is a step of the layout history as the other kinds are (ADR-D03.7; the
    outside review's A-8): no stored layout holds the maximised pair, so the history keeps it as a part of its own,
    and maximise's line shows the undo key too. Until that fix maximising made no step, and `layout.undo` after it
    took back the step before.
  - The mark is one layer over the frame, under the overlays (`Chrome/Ui/LayoutChangeMarks.cs`): an edge in
    `state.preview` on each cell that is new or lies elsewhere, drawn for three seconds and cleared with no curve.
    The cells are the schematic's boxes of C20: each main view, each open dock panel and each group of panes.
    Density and labels change every cell alike and mark none.
  - In focus mode the bar is not drawn, so the line is not seen while focus is on; the two views carry the mark,
    and the line of leaving focus shows when the bar is back.
  - Checks: two console tests (what is named and what is not; a burst and the undo key); the Look Lab check
    `ALayoutChangeSaysWhatChanged`; the window script `d03-c-layout-change`. How the line and the edge read, and
    how long they stay, is sitting row 57.
- **Machine:** L, F. 3 hours.

Block 5: 31 hours, 5 steps.

**Block 6: documents and tools.**

**D9. Document rows and keys.** ADR-D03.39, .44; T4-Q3 (1); D03-E-12.
- **Add:** Compile is Ctrl+B (`keymap.json`, editor and document contexts); every document row is offered in every
  mode and refuses outside sample mode with the reason that names K2's row.
- **As built:**
  - Compile is Ctrl+B in the D03 key overlay (`keymap-d03.json`), which loads only with D02 on; the default keys
    and the key sets are as they were. The keymap has five contexts and none of a document, so the key is bound at
    global: through the chain it reaches the editor and every document tab. The row decides the rest: on a script
    or a log it compiles, and on the Session tab it refuses with "the session records live".
  - A key whose row is refused is not the chrome's (the one router's rule), so with a session open Ctrl+B on the
    Session tab says nothing; the palette's row shows the key and the reason. A key that compiles says so in its
    notice: "Ctrl+B · Compile document · compiled clean".
  - The six `file.document.*` rows of the frozen table were offered in every mode since the documents' port
    (`ShellDocuments.Rows`), and outside sample mode each refuses with one reason, "the document services are not
    in this build yet" (12.11, T-4: it named LP4's document services, K2's wiring and ADR-D01.84, which stay the
    hook). D9 changes no code there and pins it. K2's plan names its flows and not yet a row for this one.
  - No row is added to the command table and no core interface changes.
  - Checks: one console test (the chord is free in the defaults, the key sets and the seat keys and resolves to the
    row in every context; every document row of the table has a handler); pins; two window scripts,
    `d03-d-compile-key` in sample mode and `d03-d-document-rows` outside it. The owner's sitting takes row 58.
- **Machine:** L, F. 3 hours.

**D10. Confirming an import.** ADR-D03.40; T4-Q4 (1); D03-E-17.
- **Add:** `file.log.import` on sample data: the file check gate, then a bar across the verified log's pane with
  Confirm and Cancel, in the form of the branch switch's gate; the views stay undimmed; preferences, layout and view
  are never applied (a console test).
- **As built:**
  - One model holds the two gates (`Chrome/Model/LogImport.cs`). The file check gate: the document shown is a log
    whose check passed on the bytes it has now, and whose file did not change on disk since; on sample data a log's
    compile is its check. The confirm gate: `file.log.import` with no argument asks, and the question is of one log
    at the bytes it was asked at.
  - The question is a bar at the top of the log's pane, across it (`ImportGateBar`, the first row of
    `DocumentBody`): "Import this log as the session?", then Confirm and Cancel, with the widgets of the branch
    switch's gate. Nothing lies over the log or the views, and nothing is dimmed.
  - Only the press of the bar's Confirm imports. The row with `confirm` from the palette, the command bar or a
    script imports nothing and says "Confirm is the solver's own action: press Confirm on the log's pane". Cancel,
    showing another document and a change of the log close the question.
  - On sample data the import shows the log's saved state as the sample session's: the strip, the rail and the
    Session tab's signature follow. The sample history keeps its entries. The import takes the log's facts only (its
    saved state, move count, time and model identity), so it never applies a layout, a view or preferences; a console
    test imports a log that carries all three and finds the frame's layout as it was.
  - Outside sample mode the row is offered and refuses with "the import of a log into the session is not in this
    build yet" (12.11, T-4).
  - Left for K2: the real import commit with its recovery checkpoint and undo journal, and `file.log.check` as a
    job on a file's bytes.
  - Checks: one console test; the Look Lab check `TheImportIsAskedOnABarAcrossTheLogsPane`; pins; the window script
    `d03-d-import`. The owner's sitting takes row 59.
- **Machine:** L, F. 6 hours.

**D11. "Use this log's layout".** ADR-D03.41; T4-Q8 (1).
- **Add:** a draft row (CR-D03-9), offered only on a log that passes `model_match`, that applies the log's layout as
  one layout-history step; it never applies the log's view or preferences.
- **Depends:** C19's layout values.
- **As built:**
  - The draft row is `file.log.layout`, "Use this log's layout", a workspace row with no key (CR-D03-9). One model
    holds its rules (`Chrome/Model/LogLayout.cs`).
  - It is offered on the log shown when that log passes `model_match` at the bytes it has now and carries a layout.
    The rest of the log's check is not asked for: a log whose final hash fails is no checked log and cannot be
    imported, and it still lends its layout. A log of another model's identity, a log with no layout and an argument
    are refused with the reason.
  - The layout is a whole value in the form the frame's own store writes, and it goes through the frame's one
    validator on a copy of the frame (ADR-D03.6): a value the validator refuses is refused whole and nothing moves.
    A layout that is in force already is refused as such.
  - The row runs as one step of the layout history, named "Layout of" and the log's name; `layout.undo` takes it
    back. The pane the log is read in stays: when the log's layout does not hold it, it is kept at the right of the
    views, in the same step. The layout in use keeps its tab, as after any rearrangement.
  - The log's view and preferences are never read, and the session is not touched.
  - Sample data: the sample store holds two more logs when it is given a layout, `with-layout.sample-log` of the
    sample model and `other-model.sample-log` of another model's identity. Their layout is the first layout's own
    with the two main views stacked. The logs that were open at the sample's exit are unchanged and carry none.
  - Outside sample mode the row is offered and refuses with "a log's stored layout is not in this build yet"
    (12.11, T-4).
  - Left for K2: the `LayoutRef` that names a log's layout, and the stored layout value with its payload packet.
  - Checks: one console test; pins; the window script `d03-d-log-layout`. The owner's sitting takes row 60.
- **Machine:** L, F. 4 hours.

**D12. Comparing two logs.** ADR-D03.42; T4-Q5 (1); D03-E-21.
- **Add:** a tab dragged into a split (C18's zones) compares two sample logs; the result reads "equal" or "different" at
  the level named, with each orbit's differing slots and the last entry the logs share.
- **As built:**
  - The model is `Chrome/Model/LogCompare.cs`. A comparison is of two checked logs: a log whose check did not pass
    on the bytes it has now is refused by name with its gate's words, and a log is not compared with itself. The
    result names two levels and reads each: "Saved state" (which piece each slot holds) and "History" (the entries,
    in their order). Each reads "equal" or "different". Where the histories differ the line gives the last entry the
    logs share, by its number and its text, or says that they share none, and a line gives each log's length.
  - Where the saved states differ, each differing orbit has a line in orbit-id order: its count and its first six
    slots in slot-id order, with the rest counted. The model keeps every slot.
  - Unknown is never equal: an orbit that is unknown in either saved state is listed as "unknown, not compared",
    and the saved-state level then reads "different" where another orbit differs and "not known" otherwise, never
    "equal". The sample's mid state has one such orbit.
  - The drag: with D02 on and in sample mode, a log's tab of the document row that moves 8 pixels starts a drag
    over C18's zones (`PaneDragRules`: a host's own drag on `PaneDragLayer`; `DocumentRow.TabMade`). Only the pane
    of the log shown takes the drop, at an edge; the middle zone and every other pane are crossed with the reason
    before the release. The release runs the row with the edge and the log, as the pointer's own action. Tabs of
    scripts and of the session do not drag, and Look Lab's own tabs are as they were.
  - The keyboard's way is one draft row with no key, `file.log.compare`, "Compare with log" (CR-D03-19). Its
    argument is the other log's name, with an edge and a colon before it (left, right, up, down) where it should not
    open at the right; with no argument it closes the comparison.
  - The two logs lie side by side as one named step of the layout history ("Compare a with b"), with equal shares
    of the room they split, and the row is refused where the same drop would change nothing. The compared log's
    pane carries the result as a block under its head (`Chrome/Ui/LogCompareBox.cs`): the two logs' names with
    Close, a line for each level, and the orbits' lines in a list that scrolls. It is a row of the pane and no
    overlay, and a pane that is not compared holds no block.
  - The comparison ends by Close on the block, by the row with no argument, by showing another document and when
    either log's bytes change; the compared log's pane then closes as one layout step and its tab stays.
    `layout.undo` takes the panes back like any layout step.
  - A comparison reads two logs: it changes no mechanical state, relabels nothing, ranks nothing and proposes no
    move. An import still takes only the log's facts; the comparison reads a log's entries from its own bytes.
  - Sample data: the endgame sample log is now a later log of the same solve, with one more entry than the mid log,
    so the two share their first two entries.
  - Outside sample mode the row is offered and refuses with "the replay of two logs is not in this build yet"
    (12.11, T-4).
  - Left for K2: the states of two replayed logs, with orientation at the saved-state level.
  - Checks: one console test; one Look Lab check (the block, and a host's drag on the zones); pins; the window
    script `d03-d-log-compare`. The owner's sitting takes row 61.
- **Machine:** L, F. 6 hours.

**D13. Notebook cells.** ADR-D03.38; T4-Q2 (1); D03-E-08 (part).
- **Add:** the notebook column as a building block: a cell is a declaration and a region of one module, each cell
  runs by its key on the sample runs, and editing a cell re-runs nothing.
- **As built:**
  - The model is `Chrome/Model/Notebook.cs`. A cell is a declaration of the frozen syntax (a fn, view, command,
    contract or type in column 1) with its lines: from the comment lines directly above its head to the last line
    before the next cell that is not blank. The edition line, the imports and the module's own comment are above the
    first cell and belong to no cell. Under the first cell every line that is not blank is in exactly one cell.
  - A cell runs where its declaration is an entry point (an exported fn or command). Any other declaration is read
    and edited and has no run.
  - The column is `Chrome/Ui/NotebookColumn.cs`, drawn for the host's widget `NotebookWidget`
    (`ScriptWidgets.Build`). Each cell is a block: its declaration's name, what a run may end in with its bound key,
    Run, its text in an editor that takes the height of its lines, and under it the result of its last run.
  - A cell runs by its key: Ctrl+Enter while the cell has the focus, its Run button, or a key bound to its entry
    point. Each goes through the host's run and its visible queue, as the palette would send it. Ctrl+Shift+Enter
    is the commit key, which a cell never takes.
  - Editing a cell replaces its region of the module, and nothing else. It asks for no run, of that cell or of any
    other. The result of a run before the edit stays under the cell, dimmed, and reads "edited since this run".
    A cell typed back to the text it ran at loses the note, and blank space at a cell's ends is no edit.
  - The code editor takes a cell's edit (`SixCsEditor.Take`), and an edit in the code editor shows in the cell.
  - A cell that is typed in is kept. While it has the focus the cells are held as they are (`Notebook.Held`), so a
    line break or a half-typed declaration stays in its cell; the module is split into its cells again when the
    cell is left. The column is kept through a redraw of its panel and through a frame that is laid out again, so
    the cell keeps its caret and the frame gives it its focus back. While a cell is typed in the script slots are
    not drawn again; what a changed declaration mounts follows when the cell is left.
  - It is not the default editor (ADR-D01.59): the column shows only where a program arranges it. The sample is
    the panel `census.notebook`, "Census notebook", with the cells of the census module. It is mounted by
    `panel.mount census.notebook` and by nothing else, in Look Lab and in the shell's sample mode.
  - On the sample runs the fibres cell's run opens the canvas pane the first time, as that entry does from the
    palette. The orbits cell's run mounts the census panel, which takes the dock from the notebook.
  - Left for K2: running a cell is the language runtime's.
  - Checks: one console test; one Look Lab check (the panel in the frame, and the column alone); pins; the window
    script `d03-d-notebook`. The owner's sitting takes row 62.
- **Machine:** L, F. 6 hours.

**D14. A log as a free view.** D03-E-16, D03-C-06 (part); ADR-D01.82.
- **Add:** a verified sample log opens a free view bound "saved", with its history scrub as a preview.
- **As built:**
  - The model is `Chrome/Model/LogView.cs`. Only a log whose check passed on the bytes it has now has a view
    (ADR-D01.82, rev6). A log whose check failed, a script and the session have none.
  - The view opens at the log's saved state. It says the state in words: what the log says of it (its moves and
    its time), how many orbits are exactly solved, and each other orbit's residuals in orbit-id order. An orbit
    that is unknown in the saved state is listed as unknown and is never counted as solved.
  - The log's history scrubs from before its first entry to its saved state, one entry at a time. A position
    before the last entry is a preview (ADR-D01.10): the view reads "Preview" with the entry it stands after. It
    shows in this view and nowhere else, and the pane's chip stays "saved": the source is still the log.
  - The view reads a log. Nothing is committed and no state changes: the session, its history, its preview and the
    main pair's binding are as they were. Making a log the session is the import's (D10).
  - The block is `Chrome/Ui/LogViewBox.cs`, a row of the log's pane above the log's details and its text
    (`DocumentBody.View`): Back, the scrub and Forward, the position, then the view's words. The scrub is direct
    manipulation, as the preview view's is, so it runs no row. Back is off at the log's start and Forward at the
    saved state.
  - The shell shows it in sample mode only (`ShellDocuments.ShowView`). Outside sample mode a log's pane is its
    text, as it was. The scrub stays where it was while another document is shown and comes back with the log;
    other bytes of the log are another view, at its saved state. The compared log's pane (D12) has its own view.
  - On sample data no state is drawn: the saved state and a past entry are said in words, and the view says that
    the drawing waits for K2. Drawing a second state is a core interface change (T4-K1), which is K2's and is not
    built here.
  - Left for K2: the log's states drawn in the view, by a replay of the log; D03-C-06's remaining part.
  - Checks: one console test; one Look Lab check (the block alone); pins; the window script `d03-d-log-view`. The
    owner's sitting takes row 63.
- **Machine:** L, F. 6 hours.

**B13. Cycles.** ADR-D03.33; T3-Q7 (A); D03-S-17 (part).
- **Add:** `Chrome/Model/Cycles.cs` and `Chrome/Ui/CyclesPanel.cs`: three panes, Before, Operation and After, on one
  layout of fixed positions from a sample cycles read; only the middle pane draws operation arrows, as chrome lines
  over the schematic, not scene arrows.
- **As built:**
  - The model is `Chrome/Model/Cycles.cs`. A read is one operation's cycles on one orbit: the piece in a cycle's
    slot goes to the cycle's next slot. With the piece each slot holds before, the read gives the piece each holds
    after.
  - The panel is `Chrome/Ui/CyclesPanel.cs`. Under its title are the orbits the read covers, each a button, then
    the read's summary and three panes side by side: Before, Operation and After. The three share one layout
    (`CyclesTool.Places`), which reads the cycles only, so a slot is at the same place in each. Before and After
    give the piece each slot holds. Only Operation draws the operation arrows, from each slot to the slot its
    piece goes to, with the placeholder `arrow.operation`: chrome lines in the panel, and no arrows of the scene.
  - Each cycle follows as text in cycle notation, then the tool's declaration (its boundary class and its
    principle record, a sample).
  - Unknown is never zero. An orbit the read does not cover is unknown and has no button. An orbit of which the
    operation moves no piece says so and draws no pane. Where the state does not know an orbit's pieces, the slots
    show with "?" and the panel says so.
  - A read that is no set of cycles (a slot twice, a cycle of one slot, a slot without its piece), a word the
    sample rule cannot evaluate and a tool without its declaration are refused with the reason, and nothing is
    drawn. The layout holds twelve cycles; the panel counts the cycles past them in words.
  - The operation is the Library's selection: a macro as it is, or a Template bound to the strip's roles. Any
    other record is no operation, and the panel says what it needs. The panel follows the selection and the
    state. It reads: it stages, previews and commits nothing, and it does not change the selection.
  - The sample read (`SampleCycles`) covers the five rail orbits the sample check measures and moves as many
    pieces of each as the macro's effect signature counts. It is demo data and says so.
  - The tool mounts as a program's panel does (ADR-D01.30): `panel.mount tools.cycles`, in Look Lab and in the
    shell's sample mode, framed as a built-in tool's. The solving surface's host gives the panel
    (`LabSolve.MountTools`); B14's tools use the same way in. No default layout holds the panel.
  - Left for K2: the kernel's cycles read; the frozen rows `view.cycle.select` and `view.cycle.page`, which take
    that read's result; arrows anchored in the scene (a core interface change).
  - Checks: one console test; one Look Lab check (the panel mounted in the frame); pins; the window script
    `d03-b-cycles`. The owner's sitting takes row 64.
- **Machine:** L, F. 9 hours.

**B14. The other built-in tools' slots.** D03-S-17 (part), D03-S-02, D03-S-13.
- **Add:** Residuals, Protection check, Macro facts, Compare macros and Structure each fill a host slot or an Analyse
  panel from sample results, through the slot model the setup slot uses, each with its principle-record stub and the
  one effect signature.
- **As built** (`Chrome/Model/BuiltInTools.cs`, `Chrome/Ui/ToolPanel.cs`):
  - Each of the five tools has a panel that mounts as a program's panel does (ADR-D01.30), as Cycles does:
    `panel.mount tools.residuals`, `tools.protection-check`, `tools.macro-facts`, `tools.compare-macros` and
    `tools.structure`, in Look Lab and in the shell's sample mode, framed as a built-in tool's. No default layout
    holds one.
  - A panel holds the tool's slot, drawn by the slot box the setup slot and the Jumble slots use, with Run, the
    result's lines once the tool has run, and the tool's declaration (its boundary class and its principle record,
    a sample stub). Protection check is of class protection; the other four are of class analysis.
  - Each tool fills one `ToolSlot`. A run is a request and its result on the session's one release sequence, the
    setup slot's. The result is taken as the answer to that request. When the tool's input is no longer the one on
    screen (another macro selected, another state, another working orbit), the result goes stale and its lines are
    dimmed; back at that input it shows again, with no new request.
  - Residuals reads the state: how many orbits are exactly solved and how many unknown, then a line for each orbit
    that is not exactly solved. Structure reads the working orbit's facts from the orbit atlas.
  - Protection check, Macro facts and Compare macros read the operation the Library selects, as Cycles does. Each
    shows that macro's effect signature, drawn by the Library's widget (ADR-D01.70). Macro facts gives the
    macro's length, its reduced length and what it moves in each of the five measured orbits. Protection check
    gives the sample check's verdict and names the protected orbit; a fail is a result, not a refusal.
  - Compare macros takes a second macro from buttons in its panel, one for each other macro of the Library. It
    refuses a run without one and never compares a macro with itself. Its result sets the two macros' lengths and
    effects side by side in orbit-id order, with one line on whether their effect signatures differ. It names no
    better macro and orders nothing by merit.
  - Unknown is never zero. An orbit the sample check does not measure reads "Other orbits: unknown", and an
    orbit whose residual is unknown reads as unknown. A word the sample rule cannot evaluate, and a tool without
    its class or its record, are refused with the reason, and no result shows.
  - The tools read. A run stages, previews and commits nothing, and changes neither the state nor the Library's
    selection. The results are demo data and say so.
  - Shared code touched: a slot box lets go of its slot when it is freed, so a panel that is drawn again leaves no
    handler behind.
  - Left for K2: the tools' modules and their kernel reads; each tool's shipped principle record; a place for the
    tools in the Analyse workspace's default layout, if the owner's sitting asks for one.
  - Checks: one console test; one Look Lab check (the five panels mounted in the frame); pins; the window script
    `d03-b-tools`. The owner's sitting takes row 65.
- **Machine:** L, F. 9 hours.

**D15. Instruments on the rail and the Library.** ADR-D03.23; D03-C-15 (part), D03-S-12.
- **Add:** `orientation.glyph.*` on the rail's cells in place of the rail's own glyph; `set.kind.*` on Library rows
  and in the focus-layer editor (by hook to C).
- **As built** (`InstrumentRoles` in `Chrome/Model/InstrumentPlaceholders.cs`, `Chrome/Ui/InstrumentMark.cs`):
  - `InstrumentRoles` names the role of each placed value: an orbit's orientation group, a Library set's kind, and
    a focus layer's kind, which is a set's kind (a live query, fixed pieces, watched positions). A value with no
    placeholder has no role, and its place then draws what it drew before.
  - The rail: each cell draws its orbit's orientation glyph in the box of the rail's own group glyph, through the
    one drawing call every placeholder uses, at that box's size. The cells' layout, the rail's height and the
    rail's screen words are as they were. The dump's rail cells name the instrument drawn (`d03.d.rail[].glyph`),
    on every cell or on none.
  - The Library: a set's row begins with its set-kind glyph in the place of the kind's icon, and ends with the
    kind's word. Rows of every other kind are as they were.
  - The focus-layer editor: each kind's button is led by its set-kind glyph and keeps its word.
  - A glyph in a row is an `InstrumentMark`: it draws the placeholder, takes no input, and its words where the
    screen is read are the value's word and the placeholder's letter.
  - Each place has a switch that is off until a host asks: `OrbitRail.Instruments`, `LibraryPanel.SetKinds` and
    `FocusLayerEditor.SetKinds`. Only the shell turns them on, with D02 on and sample data. Look Lab's own
    screens are as they were.
  - The word stays beside each set-kind glyph until the glyph reads alone at 16 px (the integrator's reading of
    A3, 7 December 2026); the owner's sitting judges that.
  - Left for the art line: the drawings (`docs/progress/1.0/adr-d03-art-hooks.md`).
  - Not placed here: `block.mark.*` (attained, protected, selected), which ADR-D03.23 puts in the views and on
    Library rows. C8 draws the block outlines and anchors only. The marks are step C22 of the second wave
    (section 12.7).
  - Checks: one console test; one Look Lab check (the three places, on and off); pins; the window script
    `d03-d-instruments` (the rail and the Library; the focus-layer editor opens only with a bound state, so its
    kinds are the Look Lab check's). The owner's sitting takes row 66.
- **Machine:** L, F. 4 hours.

**D16. Restore at start.** D03-E-13 (the rest; the integrator's answer of 7 December 2026).
- **Add:** at a start the documents come back as they were at exit: their contents, with a dirty and an untitled
  document kept as such; a document whose file changed on disk since then shows the disk-changed mark and offers
  both versions, the kept one and the file's. D3 of part 1 built the restore call and the mark; this adds the choice.
- **As built** (`DiskChoice` and `DocumentSet.Disk` in `Chrome/Model/Documents.cs`, `Chrome/Ui/DiskChoiceBar.cs`):
  - The restore is D3's. A document comes back with its contents at exit: a dirty one dirty, an untitled one
    untitled and never saved. Nothing is written at a start.
  - A document whose file changed holds both versions: the contents at exit, and the file on disk. Its pane holds
    a bar after the import's gate, a row of the pane and no overlay. The bar's line says what happened and which
    version the pane shows. Under it are three buttons: the other version in the pane, "Keep exit contents" and
    "Use file on disk". The line wraps and the buttons flow, so the bar fits a narrow pane.
  - The choice is one draft row with no key, `file.document.disk`, "Choose document version" (CR-D03-20), with
    three words. The bar's buttons run it.
    - `show` shows the other version in the pane and changes nothing else.
    - `keep` keeps the contents at exit. The document is then compared with the file as it is on disk, so it
      reads unsaved; the file is written only when the solver saves.
    - `file` takes the file on disk. The contents at exit are dropped, and a log is checked again.
  - The row is refused on a document whose file did not change, and without one of its words.
  - Until the solver chooses, "Save document" is refused on that document, and "Save document as" is refused
    under the document's own name, with the reason: a save never writes over the file's version unseen. This is
    a reason added to two rows of the table; it is listed for the integrator.
  - An exit before the choice keeps both versions, and the next start offers them again. The choice writes no
    file.
  - The sample has one changed file, `sweep.6cs`, so the window script chooses `keep`; `file` is the console
    test's and the Look Lab check's.
  - Outside sample mode the row waits for K2 with the other document rows.
  - After the read of block 6 (four minors, fixed at the start of block 7):
    - A path has one spelling wherever it is compared, read or written (`DocumentSet.NormalPath`: no outer spaces,
      `/` between parts, no `.` part, `..` taken with the part before it), so a save as under another spelling of
      the document's own path waits for the choice too.
    - A log that holds two versions waits for the choice in import, layout and compare, and while its pane shows
      the file on disk it carries no view block and no chip: both belong to the contents at exit.
    - A comparison names its two documents by their ids, so two logs of one name and the same bytes are not taken
      for each other.
    - The frame disposes the layout previews it replaces.
  - Left for K2: the real document store and its file watcher (a change while the program runs); a view of the
    two versions side by side, if the owner's sitting asks for one.
  - Checks: one console test; one Look Lab check (the bar alone, in a pane laid out as a document's); pins; the
    window script `d03-d-restore`. The owner's sitting takes row 67.
- **Machine:** L, F. 4 hours.

Block 6: 57 hours, 10 steps.

**Block 7: the test.**

**E12. One fixture where a unit completes a star cycle.** ADR-D03.62; T3-Q10 (A). Built before E9.
- **Add:** one fixture on sample data in which a unit names the Target, reads the strip, sets up, adds the star's
  word, checks and commits, so that the driver can time one whole cycle. No such fixture exists today. The canvas
  runs the word where it can; the time is labelled a model until K2 measures it.
- **If the build cannot deliver it:** E9 falls back to the per-star budget with the count table (the card's option
  B), and the human and machine times per star are measured in K2. The ADR says so.
- **As built** (`cycle_missing` in `renderer/shell/d03_e.py`, `cycled` in `renderer/shell/solve_test.py`):
  - The fixture is `lv8-star`, on the sample's mid-solve state: complete one star cycle for p2561 in the working
    orbit. p2561 is not reached by five presses of the Target key from the state's own Target, so naming it is
    part of the task. LV8 in `levels.json` still names no fixture, and its Try opens its card as before.
  - A unit completes the fixture only when its screens show six parts in order. Each is read from a line the
    window draws, never from a field the driver could fill:
    - named: the strip's Target cell reads the position;
    - set up: the setup slot's line reads "for p2561, the Target";
    - added: the Core line names the star's word bound to that Target and the two Buffers;
    - filled: the setup row's line says Prepare and Cleanup are set around Core, with the draft's twist count;
    - checked: the draft line's chip reads "Net · passed" or "Strict · passed";
    - committed: the last screen reads "Committed", with the same twist count.
  - Set up and added may come in either order after the naming. The fill comes after both, the check is read on
    any screen from the fill on, and the commit is on a later screen, the last one. The finder's own lines are not
    read: a line typed there is a request, not a result.
  - The driver's record of the unit lists the parts that are missing (`cycle_missing`), so a failed attempt says
    where the cycle stopped.
  - The public reference batch has an 18th unit, `ref18` (practitioner, `lv8-star`). It goes through the finder's
    typed mode for each of the five rows, because `setup.search`, `macro.add` and `setup.row.use` have no key.
  - The window script `d03-e-star` runs the same cycle by row in sample mode; its expectation is the same rule.
  - Two defects found on the way, both fixed:
    - A typed call split a macro's name at its spaces, so `macro.add Three-cycle on roles` named no macro. An
      argument whose kind is a union of references (`macro.add`, `operation.check`, `operation.preview`) now takes
      the rest of the line. A choice between listed words and an id stay one word.
    - `macro.add`'s line gave the Template's name, not its binding, so the screen did not say which Target the
      word was for. It now gives the bound macro's name.
  - A commit within the settle interval of the preview's last change (0.4 s) is refused, as before. The scripts
    wait before they commit, and E9 counts the interval as system response time.
  - Known limits, for E9, E11 and the sitting:
    - The canvas does not run the word in sample mode: the commit changes the sample's state at once. The machine
      time per star is therefore a model until K2.
    - LV8's card discloses no rows, and three of the cycle's five rows have no key. A unit that reads only its
      card cannot find them except through the finder. E11 records this as a finding of the learning curve; no row
      or key is added here.
    - No script here plays the commit key (Ctrl+Enter) on the sample's preview in the shell.
  - Checks: one console test (the fixture, the typed calls, the cycle on the models); one Look Lab check, which
    also checks that the commit inside the settle interval is refused (`LOOKLAB_D03_STAR_CYCLE`); the rule on
    synthetic screens, in order and with each part missing or out of place; the driver on synthetic plays; pins;
    the reference batch's own check. The owner's sitting takes row 68.
- **Machine:** L, F. 6 hours.

**E9. Track B's estimate.** ADR-D03.62; T3-Q10 (A); D03-T-04.
- **Add:** in `renderer/shell/solve_test.py`'s report, the layered sum over the 35 orbits: each orbit's stars at the
  human time per star plus that orbit's machine time per star, twice that for each wrong frame's two transfer stars,
  and a fixed overhead per orbit. The human time is the keystroke model's constant for one whole star cycle; the
  owner does not time it, so the result is labelled an estimate on sample data. The star counts come from a real
  scramble under each of the two targeting policies (follow the buffers' occupants, or take Targets in position-id
  order), stratified by orbit, and the sum is given as the interval between them. With no fixture from E12, only the
  per-star budget and the table of counts. It prints no verdict.
- **As built** (`estimate` and `klm` in `renderer/shell/solve_test.py`; `renderer/shell/star_counts.py` and its table,
  `renderer/shell/d03_estimate/star-counts.json`):
  - The star counts are counted on the public model, not taken from the round's record.
    - `star_counts.py` runs the retained 0.4 model headless on the package's own scramble of 1,000 twists, with the
      model's own planner, and applies every star with its full collateral. It reads the model and writes only its
      table.
    - The orbits are solved in an order in which no star moves a piece of an orbit already solved. Each count ends
      with the whole puzzle solved, which the tool checks against the model.
    - The table gives, for each orbit and policy, the insertions' stars, the wrong frames left at Home, the stars
      that turn the buffers' own pieces, the twists of all the star words together and the longest star word. It
      names its inputs by digest and its production command.
    - The whole count takes about twenty minutes. A test counts the first orbit again on the real model each time
      the driver's tests run, and checks the table's inputs against the files.
  - What the count gives on this scramble, for 176,520 pieces:
    - following the buffers: 174,138 stars (0.99 a piece) and 14,167 wrong frames;
    - position-id order: 346,096 stars (1.96 a piece) and 14,139 wrong frames;
    - the expected number of wrong frames is 14,470, as the ADR says;
    - a base star runs from 56 twists (O25) to 12,294 (O34), as the ADR says.
  - For the owner's bound these counts give 62.0, 53.3, 31.2 and 28.8 seconds a star, and 122.4 at the three-cycle
    floor. ADR-D03.62 carries the round's 61, 53, 31, 28 and 122 (a private record) and, since the second wave's
    first commit, cites this table beside them with the public numbers (the integrator's answer of 8 December
    2026). The difference is the scramble's own.
  - The human time for one star is the keystroke-level model's. Its operators have the published values (a key
    press 0.28 s, a point 1.10 s, a hand between keys and mouse 0.40 s, a button down or up 0.10 s, a mental act
    1.35 s).
    - Every played unit's record carries the physical time of its script (`klm`): its keys and its clicks. A wait
      is the window's, not the solver's.
    - The estimate takes the fastest star cycle a unit of the run completed, and adds one mental act for each of
      the cycle's six parts.
    - The settle interval adds no wait: the mental act before the commit is longer than 0.4 s.
  - The machine time for one star is a model with two ends, by what the canvas does with the word after the
    commit: the word is applied at once (no time, as sample mode does today), or every twist of the orbit's longest
    star word is shown at the design's durations (220 ms, then 110 ms a twist). K2 measures which holds.
  - The overhead for an orbit is a declared minute. Thirty-five of them change neither end.
  - The report's `estimate` carries the label "estimate on sample data", the counts, the human time with its
    cycle, eight cases (two policies, with and without transfers, two machine ends), the interval between the least
    and the greatest, and a row for each orbit at the two ends. It holds no verdict, and no branch that gives hours
    names the bound.
  - With no completed cycle in the run it gives only the budget per star for the bound, and the counts (the card's
    other option).
  - Two things decide the size of the result, and both are K2's to settle:
    - the keys of the cycle. The reference unit types its five rows in the finder: 118 keys, 41 seconds with the
      six mental acts. Three of the five rows have no key (E12).
    - whether the canvas plays a long star word. A word of 12,294 twists shown at 110 ms a twist takes 22 minutes.
  - Left for K2: the measured human and machine times, the Expert's declared policy, the overhead, and counts on
    more than one scramble.
  - Checks: the model's operators and the settle interval pinned to the product's source; the estimate with and
    without a completed cycle, both ends recomputed by hand from the table; the table's inputs, order and sums; the
    first orbit counted again on the real model.
- **Machine:** L. 6 hours.

**E10. The glance test's kit.** ADR-D03.63; T3-Q11 (A); D03-T-05.
- **Add:** the card's six questions, the frame list (both families, colour-vision simulation, high contrast, compact
  density) and the screening protocol for subscription subagents, at most 300 frames. The frames themselves come from
  a Windows window (section 12.6).
- **As built:**
  - **The kit** is `tools/looklab/data/learn/glance.json`. It holds the card's six questions, word for word
    revision 4's experiment 1 (the working orbit; the orbits locked as a whole; where the Wanted piece is; Home or
    Captured; Draft or Direct; and which orbit the screen suggests next, whose required answer is "none"), the
    states, the appearance arms, the screening protocol and the owner's card. It sits in the learn tree beside the
    fixtures, so the shell's build copies it with that tree; nothing in the product reads it.
  - **The frames.** A frame is one state of the sample's solving surface under one arm: six states, both families
    (graphite and paper) and five conditions (normal, the protan, deutan and tritan simulations, and high contrast),
    at the compact density, which is the shipped default. That is 60 frames, under the cap of 300 (84 since D17,
    which adds the two comparison arms as conditions). The states vary
    every answer the sample can vary: the working orbit (O25, O06, O17), the whole-orbit locks (the sample's seven,
    none, eight, two), the Wanted piece (in A, in the Target, at a position), the Target frame and the route.
  - **The truths** are what the sample says after a state's rows, and three readers hold the kit to them. A console
    test (`D03E10TheGlanceKitsStatesReadTrue`) runs the rows on the sample's model. A Look Lab check runs them on
    the lab's frame, with the lock rows routed as the shell's sample mode routes them, and reads the screen's words
    (`LOOKLAB_D03_GLANCE states=6 frames=60`; `frames=84` since D17). Each window script's expectation reads its
    dumps.
  - **The window scripts** are `d03-e-glance-s1` to `s6`, one per state, written from the kit by
    `python renderer/shell/glance.py --write` (`--check` says whether they are current). A script runs its state's
    rows and then each of the ten arms (fourteen since D17), each held for 1.5 seconds, and the capture workflow
    plays a script by its name. Its expectation (`renderer/shell/d03_e.py`) holds, for each frame, that the dump
    is the wait's, shows the family and the simulation the frame names, and says the kit's working orbit,
    whole-orbit locks, Wanted place and Target frame.
  - **Found by the first capture play** (a light Windows runner, 8 December 2026). The product starts in the
    family of the system's light or dark setting (ADR-D01.50), so a script that only stepped to the next family
    showed the families in an order that depends on the machine. A script now names each family before its arms,
    the first one too, by applying the shipped tuning preset of the family's name (`tuning.preset.apply`), and the
    kit's own rules hold each family to such a preset. The runner hands an expectation its own data and never the
    script, so the glance scripts' and `d03-e-fixtures`' expectations read their script from its file; the tests
    call both as the runner calls them.
  - **The screening.** `glance.py --brief` prints what a screening agent is given with one picture: the six
    questions and their answer forms, with no truth, no required answer, no state and no file's name. `glance.py
    --score FILE` scores a file of answers by question, by family and by condition against the 90% bar. A question
    left unanswered is wrong, the last one too. The protocol's seven sentences are in the kit: one picture and the
    brief and nothing else, one answer, no tool, at most 300 frames, and a screening result is never the glance
    test.
  - **The owner's card** is four of the frames (`s2-graphite-deutan`, `s3-paper-high-contrast`, `s4-paper-normal`,
    `s5-graphite-tritan`): 24 answers in two minutes, passing at 22. The owner may change the frames before the
    sitting; the bar and the questions stay.
  - **Known limits.**
    - A dump does not say the route, the density or high contrast, so a script's expectation cannot hold a frame
      to them. The route's truth is held on the model and on the lab's frame only. E11 adds the fields.
    - The states are states of the sample. Revision 4 asks for frames from fresh data, which waits for K2.
    - The test cannot compare yet. ADR-D03.31's tick arm is not built. ADR-D03.27's row arm is built (the strip
      lies as a row between the views when the views are stacked), and no row stacks the views, so no window script
      stages it. The kit names both under `comparisons`, and step D17 of the second wave adds them (section 12.7).
      Until then the frames confirm the built arrangement only. D17 has since built both arms and their frames.
    - No frame is captured here, no screening is run and no card is answered. A frame's picture comes from a
      Windows window: the capture workflow's pictures of the six scripts, or the owner's machine (sitting row 22).
  - Checks: `tests/test_d03_e.py` (the kit's rules, the scripts written from the kit, a frame's dump read against
    the kit, the brief, the scoring, the staging), LookLab.Tests and the Look Lab check `d03-ui`.
- **Machine:** L. 4 hours.

**E11. Fixtures and dumps for what the build now carries.** D03-L-06, D03-T-08.
- **Add:** fixtures for the levels whose surfaces blocks 1 to 6 built, and the dump fields each new surface needs.
  The acceptance run's sealed list is written after the build, and the binding rule of section 0.5 holds.
- **As built:**
  - **Which fixtures could be built.** Nine fixtures were blocked, each by the row its level's task needs. Each row
    was traced through the shell's sample mode. One is carried out now: `protection.orbit.set`, which the shell
    routes to the sample's lock rows (A14). The other seven rows (`object.locate`, `twist.apply`, `operation.check`,
    `macro.save`, `operation.reuse`, `set.save`, `keymap.edit`) have no handler in the shell or the sample, and are
    answered "not in this build yet". So one fixture is built and eight stay blocked: lv1-locate, lv2-return,
    lv6-draft, lv7-macro, lv9-reuse, lv11-sets, lv12-keys and lv13-orient. Rows near them are carried out (the
    Draft line's route, phase, policy, preview and commit; position protection), but none completes a blocked
    level's task, and no part-fixture is invented for one (PV-4).
  - **lv4-protect** is built on the mid-solve state: "Lock orbit O12 as a whole orbit." Its answer is a predicate
    on the last screen, the named orbit's line of the rail's screen text, which reads "none" at the start and
    "whole orbit" after the row. LV4's Try now opens it. The fixtures' file holds seven built fixtures and eight
    blocked ones.
  - **The driver.** A screen predicate now matches one line of a text of several, because the rail gives its 35
    lock lines as one text. The novice takes lv4-protect as its own level's unit, and the three profiles after it
    take it as practice. `renderer/shell/d03_reference/` gains ref19, the novice's unit, which types the lock row
    in the finder: 19 units. The driver's tests and the cloud rehearsal's unit on a fixture that is not built
    (u02, one line of `tools/cloud/windows/rehearsal_d03.py`) now name lv6-draft, which still is not.
  - **The build marks are held to the product** by one window script in sample mode, `d03-e-fixtures`, whose
    steps are the fixtures' file's: each blocking row is run and must be refused as a build gap, in the words the
    driver counts as one, and must lock nothing; then the lock row must make lv4-protect's predicate true on the
    screen and in the rail's cells. When a later build carries out a blocking row, the script fails and says to
    build that fixture.
  - **Dump fields.** `d03.a` is new, for what the frame draws and no word says: the density and high contrast
    that the frame's tokens were resolved with, and the Draft line's lit route mark, written only while the
    sample's Draft line is shown. The glance scripts' expectations now hold each frame to its density, to high
    contrast on or off, and to the kit's route, which closes E10's first limit. Track A's dump still writes
    nothing that no control draws (part 1's read). The other surfaces of blocks 1 to 6 were checked against the
    dump: the views' arrangement, the whole-orbit locks and the check chip's words are in it already. The
    protected positions, the Library's records that are not shown and the key map's edits are not, and no
    expectation reads them, so no field is added for them.
  - **A finding of the learning curve**, from E12, with no row or key added here. LV8's card discloses no rows.
    Of the star cycle's five rows, `setup.search`, `macro.add` and `setup.row.use` have no key, so a unit that
    reads only its card finds them through the finder alone. The sitting's row 68 asks the owner about both.
  - **The sealed list** is not written here. The acceptance run's list is Fable's to write after the build,
    outside a build session's reach, and section 0.5's binding rule holds: a binding may reword a defect and may
    never weaken it. What it binds to is now in place: the fixtures' file, the levels' file and the glance kit.
  - **Known limits.** The refusal words of the seven blocking rows were read from the shell's source and not
    from a run. The window script, ref19 and the new dump fields have no Windows evidence until CI's full tier
    and the cloud rehearsal's reference mode play them.
  - Checks: one console test (the fixture on the sample's model, the rows that cannot lock the orbit without it,
    the typed row, the eight blocked rows); `tests/test_d03_e.py` (the fixture, the script from the file, its
    expectation on synthetic dumps, the dump's pins); `tests/test_solve_test.py` (the predicate on a rail text,
    the reference unit); `tests/test_d03_a.py` (track A's dump). The shell's C# compiles offline on Linux.
- **Machine:** L, F. 8 hours.

Block 7: 24 hours, 4 steps.

### 12.5 Row requests

Draft rows in `command-rows-d03.json`, with no key unless a step above names one.

| Request | Row | Step |
|---|---|---|
| CR-D03-5 | The layout toggles for focus and maximise, with undo class layout | A13 |
| CR-D03-6 | `setup.search` | none: K2 |
| CR-D03-7 | The reward switch | B9 |
| CR-D03-8 | `file.layout.export`, "Export layouts" (kind file), and `file.layout.check`, "Check layout file" (kind query): they mirror `file.keymap.export` and `file.keymap.check`; the argument is the file's name; a file is checked whole | C19 |
| CR-D03-9 | `file.log.layout`, "Use this log's layout" (kind workspace): makes the layout that the log shown carries the frame's, as one step of the layout history; offered only on a log that passes `model_match`; no argument | D11 |
| CR-D03-10 | `target.block.next`: the row Shift+E runs. C, Shift+C, X and Shift+X run the table's rows | A14 |
| CR-D03-11 | `pane.move`, "Move pane": moves a centre pane to an edge; the argument is left, right, up or down, then a colon and the pane ("views" is the pair); none steps the pane used last to the next edge | C18 |
| CR-D03-12 | The Local plan's "restore default" and the preset switcher's rows | C11, C12 |
| CR-D03-13 | `script.bar`, "Command bar": opens the bar at the routed view's foot; Enter in a view context | D6 |
| CR-D03-14 | `grip.frame.radial` and `grip.frame.path`: the Grip frame radial and the row its entries run, with a path's two digits | A15 |
| CR-D03-15 | `twist.radial`: the gripped cap's twist radial, in Draft only | A16 |
| CR-D03-16 | `settings.show`: opens a setting's panel at its live control; the argument is the setting | A19 |
| CR-D03-17 | `view.committed`: returns a free view to the committed state and unpins it; the argument is the view | C15 |
| CR-D03-18 | `view.compare.flip`: shows the preview view's other state in the same place, held by its key or until run again; the argument is on, off or none | block 5, the default keys |
| CR-D03-19 | `file.log.compare`, "Compare with log" (kind workspace): opens another checked log beside the log shown and compares the two; the argument is the other log's name, or an edge (left, right, up, down), a colon and the name; none closes the comparison | D12 |
| CR-D03-20 | `file.document.disk`, "Choose document version" (kind app): chooses between the two versions of a document whose file changed on disk since the last exit; the argument is show (the other version in the pane), keep (the contents at exit) or file (the file on disk); it writes no file | D16 |
| CR-D03-21 | `history.copy`, "Copy history entries as script" (kind app): copies entries of the move history to the clipboard as .6cs text, a comment that names each entry and one statement for each move; it reads the history and changes nothing; the argument is `history:` and the entries' ids with commas between them, and none takes the History dock's selected entry | B16 |
| CR-D03-22 | `palette.show_all`, "Show all commands" (kind app): in a palette opened over a selection, lists every command, or only the selection's commands again; it changes nothing else and takes no argument; ADR-D01.18 asks for one key and names none, so the row has no key | A22 |
| CR-D03-23 | `session.timer.toggle`, "Start or pause timer" (kind workspace): starts the timer when it is paused and pauses it when it runs, so that one key can carry both; it is never refused, takes no argument and certifies nothing, as the table's `session.timer.start` and `session.timer.stop` do not; ADR-D01.71 asks for one key and names none, so the row has no key | B17 |
| CR-D03-24 | `orbit.jump`, "Jump to orbit by number" (kind workspace): arms the typed orbit jump, so that the next two digits select the working orbit as `orbit.switch` does with that orbit, and Esc lets go; it selects nothing by itself and takes no argument; ADR-D01.64 gives the jump to a held key, which a key map cannot bind and the finder cannot find, so the row is asked for with no key | A23 |
| CR-D03-25 | `file.layout.apply`, "Apply layout file" (kind workspace): reads a layout file whole as `file.layout.check` does and, when it passes, writes its layouts into the user's layouts as "Save as" writes one and shows the first, as one layout-history step; a file that fails loads nothing; the table has `file.keymap.apply` for a key map file and no row for a layout file, so the row is asked for beside CR-D03-8's two, with no key | A20 |

The ladder's two draft rows of part 1 (`learn.card.open`, `learn.level.try`) are requests too.

### 12.6 The owner's sitting

One sitting on the owner's machine, next week, on one product build of the merged head. It extends the table of
section 2, "GS", from row 12. This list is kept current as steps land.

| Row | What the sitting checks | From |
|---|---|---|
| 1 to 11 | Part 1's rows, which have not run yet | section 2, GS |
| 12 | The product opens and works: both puzzles, frame mode with sample data, each layout | priority of 7 December |
| 13 | The mouse bindings, zoom to 16 times and pan, by hand; the frame-rate gate with the pan drawn | fix-first items; O-1 |
| 14 | The window sizes 1280×720, 1600×900 and 1920×1080 with a side panel opened by hand | O-2 (the other session's build) |
| 15 | A real click on an open orbit's rail cell | D8; ADR-D03, section 10 |
| 16 | Esc: close the palette while the sample job runs (no stop); Esc twice with nothing open (stop); Rerun | A11, D7 |
| 17 | Typing with no field focused: which keys still act, and that each names itself | A10, A13 |
| 18 | The state arrow in Global and Local while the camera turns: arrow, overlap mark and outside mark, with no flicker at the band. With `--d02 --sample`: step the Target with E and see each view cut between the arrow, the ring (with its dot or cross) and the bar at the edge, never sliding between two of them; the arrow lies under the anchors and over the block map; in Local it stays inside the opening; judge whether L_min (four mark radii), the band and the depth margin (0.08) read well, and name new values if not | C9, C10 |
| 19 | The block map's outlines, the moved outline of a selected History entry and the tint after an adoption | C8, C14, C16 |
| 20 | Dragging a pane to a refused zone; a layout preview's Apply and Dismiss | C18, C20 |
| 21 | The radial drag editor and the Grip frame radial's two-key paths, by hand | A15, A18 |
| 22 | The glance test's frames, captured from the window: the six `d03-e-glance-*` scripts, each arm held for 1.5 seconds (84 frames since D17; `python renderer/shell/glance.py --frames` lists them). Then the owner's two-minute card: the kit's four frames, six answers each, passing at 22 of 24. The strip's row arm and the rail's tick arm have frames of their own since D17 (row 77) | E10, D17 |
| 23 | Cold start: the time the window holds the foreground (33 s on the run's instance) | the re-run's machine findings |
| 24 | The renderer gate with the full chrome, the preview view and four panes | section 2, GS row 11; ADR-D03, section 9 |
| 25 | The strip's readings: the Residual's sentence wraps inside the strip's width; a changed cell keeps its edge until the next command, and its tooltip says who changed it | B7, B8 |
| 26 | The command bar at the routed view's foot: where it sits, that it closes when it loses focus, and that Enter over a view opens it | D6 |
| 27 | The error lamp's tip and a Problems row after a sample file is taken away: the file's name, and no folder | D8 |
| 28 | The moment's mark on the History entry that earned it; its place kept with rewards off; undo withdraws the completion entry and the count | B9 |
| 29 | The Cards head: the count, fewer, more and "Remove all", and the refusal at the cap | B11 |
| 30 | The commit bar on one line at the default and comfortable densities, and whether both halves fit at 1280 by 720 with a side panel open | B12 |
| 31 | The block map: the placeholder outline in Local, the anchor in Global, the outline in Global when the block is selected in the Library, and that the strip's anchors stay readable over it | C8 |
| 32 | Shift+E, C, Shift+C, X and Shift+X over each view: the notice, the block map's change and the rail's lock words; Shift+E passing a member that sits on a buffer; the key map's caps for C and X over a view and away from one; C and X after `jumble.seat.hold` (no row runs); and a letter typed into a focused text field (no row runs) | A14 |
| 33 | E from the start tuple: it passes the positions of Buffer A and Buffer B, and with a named Target on a buffer the strip shows the invalid tuple until E leaves it | A14 (block 3) |
| 34 | X with the pointer on a rail cell, the first time before the pointer has been over any view: the padlock closes and the notice reads "Set protected orbits"; X again opens it and the orbit's other marks show again; X over a view still protects the position; the same row from the palette does not follow the pointer | A14 (block 3) |
| 35 | Ctrl+Enter commits a presented preview outside the editor, and the commit bar's hint lists Ctrl+Enter and Ctrl+Shift+Enter; in the editor Ctrl+Enter previews and Ctrl+Shift+Enter commits; the D02 gate scripts `preview` and `nu-band` pass with their Ctrl+Enter chords | D03-P-24 (block 3) |
| 36 | With `--d02 --sample`: the session cell's count after a twist, after the sample state changes to one with more orbits solved, after undo (the count returns), after another twist (the orbits are earned again, with their History rows on the new entry), and after undo and redo of that twist | B9 (block 3) |
| 37 | The Learn board's diagram: sixteen columns and two rows of nodes, the arrows (LV6 to LJ1 runs down a row), LJ6's words for S1, each node's two marks in their places with "not measured", the sideways scroll following the focus, Open card from the palette and then Tab and the arrow keys through the nodes, and the open card's words under the diagram at 1280 by 720 | E7 |
| 38 | The reward line on the LV8, LV10 and LV15 cards; with rewards off the line's place stays and its words are hidden; a card with no reward shows no such line | E8 |
| 39 | With a grip set on the live Jumble puzzle: "Grip frame menu" from the palette opens four stacks of three at the pointer, none over the hub or another stack at 1280 by 720; the present frame's entry is dimmed and says it is already set; two digits set the frame, and the marks and twist keys on the cap change with it; the same two digits name another frame afterwards | A15 |
| 40 | With a grip set, `--d02 --sample` and the route on Draft: "Twist menu" opens four pairs and the three half-turns, none over another; two digits append the twist's text to the active phase and the Draft line shows it; with the route on Direct the row is unavailable and says why | A16 |
| 41 | With `--d02 --sample`: right-click a palette row, press "To View and display", then hold V: the row is the last entry and runs as its palette row does; `layout.undo` takes it out and `layout.redo` brings it back; the keymap export (`file.keymap.export`) writes the edited menu, and the row refuses a ninth entry in words | A17 |
| 42 | The radial editor (`radial.edit radial.view`, or "Edit View and display" in the palette's row menu on that row) with `--d02 --sample`: drag an entry to another place and out of the ring; drag a row in from the list; Left, Right and Delete on a focused entry and the three buttons; each is one step in the layout history, and undo redraws the ring; the ring and the list fit at 1280 by 720; whether a drag needs a ghost under the pointer | A18 |
| 43 | With `--d02`: open the palette and type "settings": the group under its heading after the commands; change the density and the display scale in the Appearance panel and see the asterisk beside each, its tooltip naming the default; type "changed" in the palette and see the two rows; run one and see the Appearance tab open with the focus on that control. Hold the key map's key and see "Set", "New-key marks" and (with `--sample`) "Own" in its header; press "Set" and see the mark. Move a knob in the tuning panel and see the asterisk after its value; run a role's settings row and see Advanced open at that role. With `--sample`: bind a key and edit a radial menu, press "Own" and read its notice, then undo the layout and see the binding, the menu and the key set back. | A19 |
| 44 | `d03-c-click-rule` and `d03-c-click-rule-base` through `d02_run.py`, about a minute each: both pass. Then by hand on each puzzle: click, Ctrl+click and drag with each button for a minute, and say whether any twist came that was not meant | C10 |
| 45 | With `--d02 --sample`: run "orbit_plan" from the Scripts dock: Local's frame shows "plan: Orbit study" and its tooltip names each part; select a sticker and see that Local keeps its framing; run "Default Local plan" from the palette: the mark goes and Local re-frames on a selection again; the row then reads unavailable | C11 |
| 46 | `d03-c-presets` through `d02_run.py`, about half a minute: it passes. Then by hand with `--d02 --sample`: press the switcher on Global's border and choose "Hopf rings", then the one on Local's border; run "View presets" from the palette and choose by digit; press 6 to 0 and see only the aimed view's pick mark and status line change, once per press; with `--d02` alone on the base puzzle the same keys work, and in a Jumble session they do nothing | C12 |
| 47 | With `--d02 --sample`: open the Inspector, choose "Global" in the View section and drag "Stickers opacity" down: Global's pieces dim as soon as the amount leaves 1 and hide at 0, the label says "drawn dimmed" and then "drawn hidden", a click in Global picks nothing, and Local is as it was; click the label: Global is full and picks again. Drag "Cells opacity": the label says "kept, not drawn" and the scene does not change. Run "orbit_plan" and choose "Local": the plan's amounts show in the fields | C13 |
| 48 | With `--d02 --sample` on the sample state the status map names: move the pointer over the entries of "History (sample)": nothing changes. Click an entry: its row is marked and both main views outline the pieces it moved, where they are now, in the cue a half-turn's flash uses; hover and select a piece and see those outlines on top. Click another entry: the outline moves. Run "Open a view" with `history` from the palette: a History view opens beside the pair, its chip names the position, and its words name the entry and its moves; click entries and see the chip follow, while the pair's chips stay as they were. Click the selected entry: the outline goes and the view names the head. Run "Close a view" with `history`. In a Jumble session both rows read unavailable with the reason | C14 |
| 49 | With `--d02 --sample`: open the History view (row 48) and click an entry; run "Pin free view" with `history`: the chip says "pinned"; click other entries: the outline moves and the view stays, naming its own entry; run it again: the chip loses the word and the next click moves the view. Run "Return view to committed" with `history`: the chip says "committed" and the selection stays; click an entry: the view follows again. Stage a preview, open the preview view, set its side to "After" and hold "Flip": the stage shows "BEFORE" in the same place while it is held; with the side "Both" the control is off and says why. With `--d02` and no `--sample`, stage a preview and hold "Flip": the drawn opening changes and the note says "Flip held". "Compare with A/B wipe" reads unavailable in the palette with the reason that names the core change | C15 |
| 50 | With `--d02`, on the base puzzle and in a Jumble session: select a piece and leave the pointer on another, then commit twists, undo and redo: both outlines stay on their pieces through each one, and a recording stepped frame by frame shows no frame without them. In a dump after a twist, `style_held` names that twist's revision with code 0. With the contact tint on: the tint is drawn again on each head that is a sample state, as the gate's adoption check already requires | C16 |
| 51 | With `--d02`, the pointer on Global: hold Shift+V: the view presets' radial opens at the pointer; move to an entry and let V go: that preset is set and the border's switcher names it. Tap Shift+V: the menu stays open; Escape closes it. Do the same on Local with `--sample`. Check that V alone still opens the view radial, and say whether Shift+V is the key you want (the integrator's default) | block 5, the default keys |
| 52 | With `--d02 --sample`: stage a preview, open the preview view and set its side to "After"; hold K: the stage shows "BEFORE" in the same place and the key's notice says "Flip held"; let K go: it shows "AFTER" again. With the side "Both", K says why nothing flips. With no preview waiting, K does nothing. Run "Flip preview view" from the palette: it stays flipped until run again. Repeat the hold with `--d02` and no `--sample`. Say whether K is the key you want (the integrator's default) | block 5, the default keys |
| 53 | With `--d02 --sample`: open Tasks and press "Run task": the Tasks tab carries an open ring and a Cancel button beside it, and the tab's tooltip says what works there. Press Esc: the ring closes with a square in it. Press Cancel beside the tab: the task stops and the ring goes. Press F12 five times: every panel shows empty, loading and error whole on its plate (glyph, word, reason, and Retry on the error), then stale as stripes over content that still works, then stale and busy together, with a ring on each tab. Press Cancel beside Scripts: that panel stays stale and its ring goes. F12 again clears all. Say whether the ring and the stripes read well at a glance, and whether Cancel beside a rail button is in the way | C17 |
| 54 | With `--d02 --sample`: open the History view (it opens right of the views) and stage a preview, so the preview view opens too. Drag the History view's tab over the views: the edge zones show and the one under the pointer fills, with a hint that says where the pane would go. Hold it over the middle of the views: the zone is crossed and the hint says "Not here" with the reason, before you let go; let go there: nothing moves and the notice says the reason. Drop it on the views' top zone: it lies above them. Drag the History view's tab onto the preview view's middle: the two are tabs; drag the shown tab to the group's right zone: it leaves the group. Press Escape during a drag: it is let go. From the palette run "Move pane" several times: the pane goes round the centre's edges; in the command bar run `pane.move left:views`: the pair moves. Say whether the zones read well, whether 8 pixels starts a drag too easily, and whether one "Move pane" row is enough | C18 |
| 55 | With `--d02 --sample`: open the History view in Solve, so the Solve tab reads rearranged and the bar offers Reset and "Save as". Click Script, then Solve: Solve shows the History view again. Click the Solve tab once more: nothing changes. Click "Save as", type Solve and press Enter: the notice refuses a preset's name. Type Blocks and press Enter: a "Blocks" tab follows the presets and is in use. Click Solve: its edit is still there; click Reset: the preset is back. Click Gallery: its views are wider than the preset's and one notice says the session's layout is loaded; click Reset. Click "Session layout" to turn the switch off. From the palette run "Export layouts" with a file name, then "Check layout file" with that name and with damaged-layouts.json. Say whether the bar reads well with the saved tab, the name field and the toggle, and whether the toggle belongs in the bar | C19 |
| 56 | With `--d02 --sample`: open the History view, then from the palette run the sample script "stacked" (layout.6cs). Nothing moves; a chip "Layout: Stacked" shows in the top bar and the notice says a layout is prepared. Click the chip: a sheet shows the layout as named boxes, Global over Local, with the History view's box, and says "Closes no pane". Press Escape: the sheet closes and the chip stays. Close the History view: the chip reads stale; open it: Apply is off and the sheet says why. Run the script again, open the chip and press Enter: the pair is stacked, the chip is gone and the History dock's Layout tab has one new step, "Layout preview: Stacked"; Ctrl+Alt+Z takes it back. Prepare it once more and press Delete in the sheet: nothing changes. Say whether the schematic reads as the layout, whether the boxes' names fit, and whether the chip is found | C20 |
| 57 | With `--d02 --sample`: press 3. The layout changes to Analyse; a line after the layout tabs reads "Layout: Analyse by 3; undo Ctrl+Alt+Z" and each changed cell has a thin edge for about three seconds. Press F twice quickly: the line counts the changes before it ("+2 more"). Press M: the line has no undo key. Click another layout's tab, drag a splitter and drag a pane by its tab: no line is written for these, and the line that stood is gone. Run a layout script from the palette with Enter: its change is named without a key. Press Ctrl+Alt+Z: the line names that key and shows no undo key. Say whether the line is seen where it is, whether its words are right, whether the edge is seen and its three seconds suit, whether the line should clear by itself, whether a click on a palette row should count as the pointer's own step, as it does now, and whether a program's change made while a mouse button is held may go unnamed, as it does now | C21 |
| 58 | With `--d02 --sample`: open sweep.6cs from the document tabs and press Ctrl+B. The script compiles, its tab takes a lamp and the notice reads "Ctrl+B · Compile document · compiled" with the lamp's word. Open the palette and type "compile": the row shows Ctrl+B. Go to the Session tab: the palette's row is greyed with "the session records live", and Ctrl+B says nothing. Start again without `--sample`: each of the six document rows in the palette is greyed with the reason that names LP4's document services and K2's wiring. Say whether Ctrl+B suits, whether a key whose row is refused should say why, and whether the reason's words are right | D9 |
| 59 | With `--d02 --sample`: open endgame.sample-log from the document tabs and run "Import a checked log" from the palette. A bar across the top of the log's pane asks "Import this log as the session?" with Confirm and Cancel; nothing is dimmed and the log can be read under it. Press Cancel: the bar goes. Ask again and click another document's tab: the bar goes. Ask again and press Confirm: the notice reads "Imported endgame.sample-log: 3 moves · 01:23:45" and that the layout, the view and the preferences are as they were; the strip, the rail and the Session tab's signature show the log's saved state. Show bad-hash.sample-log: the palette's row is greyed with "the file check did not pass: final hash does not match". Say whether the bar is where you look, whether its words are right, whether Confirm should take the focus when the bar opens, and whether the import should bring the Session tab forward | D10 |
| 60 | With `--d02 --sample`: run "Open document" from the palette with with-layout.sample-log, then "Use this log's layout". The two main views stack, the log's pane stays at the right of them, and the notice reads "Using the layout of with-layout.sample-log; the view and the preferences are as they were". Open the History panel's layout list: the newest step reads "Layout of with-layout.sample-log". Press Ctrl+Alt+Z: the views are side by side again. Show mid.sample-log: the palette's row is greyed with "this log carries no layout". Open other-model.sample-log: the row is greyed with "the log does not pass model_match: model identity does not match". Say whether the row's name and its reasons are right, whether the log's pane should stay open as it does or close with the panes the layout does not hold, whether the row should show what it would change before it runs, as a prepared layout does, and whether a log that fails only its final hash should lend its layout, as it does now | D11 |
| 61 | With `--d02 --sample`: click mid.sample-log's tab, then drag endgame.sample-log's tab from the document row over the log's pane. The edge zones show; the middle and the other panes are crossed, with "Not here:" and the reason. Drop at the right edge: the two logs lie side by side, and the right pane's block reads "mid.sample-log and endgame.sample-log", "Saved state: different in ... orbits, ... slots; 1 orbit unknown", "History: different; the last shared entry is 2, C02 R02", the two lengths, and a line for each orbit with its slots. Drag bad-hash.sample-log's tab over the pane: every zone is crossed with "a comparison needs two checked logs". Press Close on the block: the right pane closes and the tab stays. From the palette run "Compare with log" with left:endgame.sample-log, then Ctrl+Alt+Z. Say whether the two levels and their words are right, whether six slots a line is the right number, whether "unknown, not compared" reads well, whether the block belongs on the compared pane or across both, and whether the compared pane should stay open when the comparison is closed | D12 |
| 62 | With `--d02 --sample`: from the palette run "Mount script panel" with census.notebook. The right dock shows "Census notebook" with two cells, orbits and fibres, each with Run. Press Run on fibres: "= 12" shows under it, and the canvas pane opens. Click in the fibres cell and type: the result dims and reads "= 12 · edited since this run", and nothing runs. Press Ctrl+Enter in the cell: it runs, and the result reads "= 12" again. Press Enter at the cell's end, then delete its closing brace and type it again: the text stays in the cell and the caret stays where it is. Open census.6cs in the code editor: it has the cell's edit. Say whether a cell reads well in the narrow dock, whether the cell should wrap its long lines, and whether a cell should keep the focus after its first run opens the canvas | D13 |
| 63 | With `--d02 --sample`: click mid.sample-log's tab. Its pane carries the chip "saved" and, above the log's text, a block: Back, a scrub and Forward, "Saved state · after entry 2 of 2", "2 moves, 00:12:34", the orbits line with "1 unknown", one line for each orbit that is not exactly solved, and a sentence that the state is drawn after K2. Press Back: it reads "Preview · after entry 1 of 2" and "Entry 1: C01 R01", and the chip still reads "saved". Drag the scrub to its left end: "Preview · before entry 1 of 2", and Back is off. Click census.6cs's tab, then mid.sample-log's: the scrub is where it was. Press Forward twice: the saved state again, and Forward is off. Click bad-hash.sample-log's tab: no block. The Global and Local views, the history and the preview are as they were throughout. Say whether the block reads as a view of a state and not as part of the log's text, whether a preview position is told apart from the saved state at a glance, and whether the scrub should start again at the saved state when the log is shown again | D14 |
| 64 | With `--d02 --sample`: from the palette run "Mount script panel" with tools.cycles. The right dock shows "Cycles" with a title that names Three-cycle A and an orbit, a button for each of O00, O02, O06, O17 and O34, a summary, and three panes side by side: Before, Operation and After. Press O06: "12 pieces in 4 cycles: 4 of length 3", four groups of three slots in each pane, at the same places in the three; Before and After carry a piece number at each slot and Operation carries arrows only. Press O17: "No piece of O17 goes to another slot", and no pane. Select Swap pair B in the Library: the panel shows it on the same orbit. Select a block in the Library: the panel says it needs an operation. The views, the history and the preview are as they were throughout. Say whether the three panes read at the dock's width or need a wider place, whether the piece numbers can be read beside the slots, and whether an arrow's direction is clear from the square at its head | B13 |
| 65 | With `--d02 --sample`: from the palette run "Mount script panel" with tools.macro-facts. The right dock shows "Macro facts" with "not run", Run, Three-cycle A's effect signature and the tool's declaration. Press Run: the slot reads "8 lines", and the lines give the macro's length, a line for each of O00, O02, O06, O17 and O34, and "Other orbits: unknown". Select Swap pair B in the Library: the slot reads "stale" and the lines are dimmed; select Three-cycle A again: the result shows as before. Unmount it and mount tools.compare-macros. Press Run: it says it takes another macro. Press "Swap pair B", then Run: both macros' facts side by side and one line on their effect signatures, with both signatures drawn. Mount tools.protection-check, tools.residuals and tools.structure in turn and press Run on each. The views, the history, the preview and the Library's selection are as they were throughout. Say whether a tool's result reads in the dock at its width, whether a stale result is told apart from a fresh one at a glance, whether the tools belong in the dock or in the Analyse workspace, and whether Compare macros should take its second macro from buttons or from the Library | B14 |
| 66 | With `--d02 --sample`: look at the orbit rail. Each cell carries a small square with a letter under its id (T, C2, C5, D5 or A5) and ticks under the square, in the place of the dot, bar and pentagon glyphs; the track, the marks and the rail's height are as before. Open the Library and its Sets branch: each of the three set rows begins with a square (Q, P or O) and ends with "Query set", "Piece set" or "Position set"; the macros' and the tools' rows are as before. With a Jumble sample state bound, run "Open focus layer": each of the three kinds is led by the same square as the set of its kind. Say whether the letters read at the rail's size or the rail needs a taller cell, whether the set-kind squares read alone at 16 px so the word can go, and whether the word belongs at the row's end or beside the glyph | D15 |
| 67 | With `--d02 --sample`: look at the document row. sweep.6cs's tab carries the warning mark. Click the tab. Above the script's text the pane holds a bar: "Changed on disk since the last exit · showing the contents at exit", and under it "Show file on disk", "Keep exit contents" and "Use file on disk". From the palette run "Save document": it is refused, and the reason says to choose a version first. Press "Show file on disk": the text is the file's (one more line break at its end), the line says so, and the button reads "Show exit contents"; press it and the text is the exit's again. Click census.6cs's tab: its pane has no bar. Click sweep.6cs's tab again and press "Keep exit contents": the bar and the tab's warning mark go, and the tab shows the unsaved dot. Run "Save document": the dot goes. Say whether the bar's words say plainly what each button does, whether "Use file on disk" needs a second confirmation because it drops the contents at exit, and whether the two versions should be shown side by side | D16 |
| 68 | With `--d02 --sample`: complete one star cycle by hand. Open the finder (Space) and run "Set current piece and destination" with p2561: the strip's Target cell reads p2561, and the Wanted cell says where its piece is. Run "Setup search": the setup slot reads "for p2561, the Target" and lists rows. Select Three-cycle on roles in the Library and add it to the draft (the Library's Enter, or "Add selected macro to Macro phase" from the finder): the line names the word with Target p2561 and the two Buffers. Run "Use setup row" with 1: the draft reads Prepare, Core and Cleanup, the preview shows the result, and the draft line's chip reads "Net · passed". Press Ctrl+Enter: the line reads "Committed", the history has one more entry, and the strip moves on. (A press within 0.4 s of the preview's change is refused because the preview has just changed. A hand is seldom that fast, and the Look Lab check holds the refusal, so this row does not ask for it.) Say whether the five steps can be found from LV8's card without the finder, which of "Setup search", "Add selected macro to Macro phase" and "Use setup row" should have a key, whether the refusal after a fast commit, if you met it, reads as a guard or as a fault, and how long one cycle took you by the clock (the estimate uses a model's constant, not your time) | E12 |
| 69 | With `--d02 --sample`: open Learn, open LV4's card and press Try. The task reads "Lock orbit O12 as a whole orbit." Hover a view, then hover O12's cell on the rail and press X (or run "Set protected orbits" with O12 from the finder): the status line reads "Locked O12: whole orbit", and the cell draws the whole-orbit lock. Say whether the lock reads on the cell at a glance | E11 |
| 70 | With `--d02 --sample`: from the finder run "Twist", "Check full effect", "Reuse steps", "Save frozen set" and "Change key". Each answers "not in this build yet" on the status line, and nothing else changes. These are the rows that still block a level's fixture | E11, B15, C25 |
| 71 | With `--d02 --sample`: select Three-cycle A in the Library and press Shift+Enter, so that it is the preview. Press Promote on the commit bar: a field "Macro name" takes its place. Type Swap pair B and press Enter: the status line says the Library already has a macro of that name, and the field stays. Type First cycle and press Enter: the status line says it is saved, the Library's Macros branch shows First cycle, the selection is where it was, and the preview is still pending. Press Promote and then Esc: the field goes, and the preview stays. Run "Save as macro" from the finder: the same field opens. Say whether the name field's place in the bar reads well, and whether a saved macro should be selected | B15 |
| 72 | With `--d02 --sample`: open the sample's History dock and click an entry's header so that it opens. Three tools show under the header. Press Copy and paste into any text editor: the text is a comment that names the entry and one statement for each of its moves. Press Replay: the entry's moves are the preview, and the history has no new entry. Press Save: a field "Macro name" takes the tool's place; type a name and press Enter: the Library's Macros branch shows it. Say whether the tools read well inside the open entry, whether a gesture that selects several entries is wanted, and which key, if any, Copy should have | B16 |
| 73 | With `--d02 --sample`: put the pointer on a cell of the orbit rail and press the finder's key. A line under the query reads "For orbit" and the orbit's name, and the list holds only that orbit's commands. Run the row that switches the working orbit: the working orbit is that orbit. Open it again on a cell and press "Show all": every command is listed; press it again: the orbit's commands. Click a macro in the Library, keep the pointer on its row and press the finder's key: the line names the macro, and the "Preview" row previews it. Say which key "Show all" should have, whether the pointer or the keyboard being on a thing reads as "over a selection", and whether the rows that say they do not take the selection in this build should be listed | A22 |
| 74 | With `--d02 --sample` in a window narrower than 1440 px (the left dock is folded to its rail): preview a Library macro alone, press Promote in the commit bar and save it under a name. The Library opens over the fold and shows the new row. Say whether the panel covers anything the save needs (the commit bar, the preview) and whether it should close again by itself | B15 |
| 75 | With `--d02 --sample`: open the finder, type `> object.locate pc1372` and press Enter. The notice says where the piece is, and both views draw one box round it. Commit a preview that moves the piece: the box follows it. Type `> object.inspect` and then `> object.inspect.clear`: the line is said again, then the box goes. Then type `> camera.zoom 2`, `> camera.zoom local out` and, after a Ctrl+left drag in Global, `> camera.center`. Say whether the box reads as a selection beside the block outlines, whether the zoom's speed is right, and which keys the rows should have | C25 |
| 76 | With `--d02 --sample`: open the Library and select Corner block. A square with S stands before its name, and beside its outline in each view that shows it. Protect each of the three positions its pieces sit at (set the Target to the position and press X): after the third a square with P joins the S, in the Library and in the views. Select a macro again: the S leaves the block and the P stays. Press C, so that the piece at the Target joins the working orbit's Home block: Global outlines that block with an S beside its square. Judge whether the squares read at this size beside a small outline, whether they crowd the outline's own square, and whether the Home block should carry "selected" when no block is selected in the Library. | C22 |
| 77 | With `--d02 --sample`, from the capture workflow's pictures of a glance script (`d03-e-glance-s1` to `s6`) or from a window that plays one: compare a state's `normal` frame with its `rail-ticks` frame and with its `strip-row` frame. In the tick frame a short tick stands at the rail's top and bottom edges before the cells at 5, 10, 15, 20, 25 and 30, and nowhere else. In the row frame the views are stacked and the strip lies as a row between them. Decide for each comparison whether the other arm reads faster or surer at a glance (ADR-D03.27, .31), and say whether the tick is large enough to be seen. | D17 |
| 78 | With `--d02 --sample`: open the finder and run "Start or pause timer". The Timer cell's lamp lights and its time counts. Run the row again: the lamp goes out and the time stays. Run it a third time: the time goes on from where it stopped. Press the cell's own button: it pauses and starts the same timer. Say which key the row should have (ADR-D01.71 gives the Timer one key and names none), and whether a start or a pause should say a word on the status line | B17 |
| 79 | With `--d02 --sample`: put the pointer on the mark "rotation" on Global's border. The pointer is a hand and the tooltip ends "Click to unlink." Click it: the mark on both borders reads "rotation unlinked", and a drag in Local turns Local alone. Click the mark on Local's border: both read "rotation" again and the views turn together. Say whether a click on a border mark is expected, whether the mark reads as something to click before the pointer is on it, and which key, if any, the link should have | C24 |
| 80 | With `--d02 --sample`: open the finder and run "Jump to orbit by number". The rail shows "O__" beside its label. Type 1 and 2: the working orbit becomes O12 and the "O__" goes. Run the row again, type 0 and press Esc: nothing changes and the "O__" goes. Hold O and type two digits, then let go: the held key works as before. Say whether the armed jump is easy to notice, whether it should let go after a few seconds without a digit, and which key should carry the row. | A23 |
| 81 | With `--d02 --sample`: open the finder, type `> theme.select paper` and run it. The window turns to the paper family. Run `> file.layout.apply sample-layouts.json`: two tabs, "Wide views" and "Plain", join the layout bar, the window shows Wide views, and the line says "Loaded 2 layouts". Press the layout undo: the window shows the layout it left, and the two tabs stay. Say whether loaded layouts that stay after the undo are what you expect, and whether a loaded file should show its first layout or leave the window as it is. | A20 |
| 82 | With `--d02 --sample`: narrow the window, or a side panel, until a line in a panel ends in "…" (a move under a History entry does). Rest the pointer on that line: the status line of the view the keys go to reads the line's whole text, and the other view's line does not change. Move the pointer off: the status line is the view's own again. A line that is drawn whole changes nothing. Say whether the status line is the right place beside the tooltip, which shows the same text a moment later, and whether a long text that wraps the status line over several rows moves the view too much. | A21 |
| 83 | With `--d02 --sample`: look under each view's status line. A row names the view's gestures, each with a small icon: "drag: turn", "right drag: turn in 4D", "wheel: zoom", "Ctrl+drag: pan" and "click: select"; rest the pointer on the row and the tooltip adds the menu and, in Global, the twist keys. Turn the wheel in Global: its status line ends with the zoom, as "zoom ×1.33". Turn the wheel in Local as far in as it goes: if the line reads "zoom ×16 asked, ×14.2 drawn", the core's limit stopped the zoom before the wheel's. Say whether the icons read as a drag, a wheel and a click, whether the five gestures are the right five in the right order, whether the row costs the view too much height, and whether the zoom should show when the view draws what was asked. | C23 |
| 84 | With `--d02 --sample`: set the Script layout, so the editor is beside the views, and click a sticker in Global. Press the left button on a sticker of the selected piece and drag it over the editor's text: a small label such as "sticker(41)" follows the pointer, the camera does not turn, and the release writes the reference into the text where the pointer is. Press on any other sticker, or on empty space, and drag: the camera turns as before. Click the selected piece without moving: it is still a click. Do the same from Local. Say whether a drag from the selected piece should carry its reference in place of turning the camera, whether the reference should name the sticker, the piece or the cell, and whether the gesture is easy to find (the view's row names it on its tooltip, "selection drag: reference"). | D18 |

### 12.7 The second wave

Part 1 left 29 rows out and took 23 in part (section 4). Part 2's steps close these: D03-F-03, F-04, F-06, F-11,
F-12, F-16, P-12, P-34 (part), C-01, C-03, C-05, C-06, C-07, C-08, C-10, C-14, C-15, C-16, S-01, S-03, S-05, S-08,
S-09, S-10, S-12, S-17, S-18, P-32 (part), E-08, E-12, E-16, E-17, E-21, L-03, L-04, L-05, L-10 and T-04.

Section 4 left 21 rows to A3's topics (20 name a topic, and D03-P-24 stays with A3 under PV-7). The integrator read
A3's conclusions for each (7 December 2026; a private record). They fall three ways:
- **Settled, no option** (4):
  - D03-P-07: high contrast stays a palette row with no key (PV-9). Nothing to build.
  - D03-P-24: the commit keys are a build fix, and they settle PV-7. Ctrl+Enter outside the editor raises
    `operation.execute`, and Ctrl+Shift+Enter does so inside it. The lab key map's Ctrl+Enter on
    `operation.preview.commit` goes, because that row has no default key. These rows may edit `keymap.json`. Built
    in block 3, with X on a hovered rail cell, as one step (A14's entry).
  - D03-F-04: the refused drop's reason lands with D03-F-03's drop-reason cue, in C18.
  - D03-S-12, the placement of `set.kind.*` only: the set-kind glyphs lead the set rows and the focus editor, and the
    word stays until the 16 px test passes. In D15.
- **Picked in part** (6), each built by the step of its pick, with the rest still open:
  - D03-C-16 by A15 (T5-Q4).
  - D03-S-07 by A14 (T3-Q4); how the scene's protection maps to the sample rail was not addressed.
  - D03-S-10 by A14 (T3-Q4).
  - D03-S-11 by T3-Q4: S and Shift+S, unbound until `setup.search` has a row (CR-D03-6).
  - D03-C-05 by C11 (T2-Q1); the row's words and "per view" with one plan were not addressed.
  - D03-P-34 by C17 (T1-Q6); the health slot's words with no runtime were not addressed.
- **Not addressed by A3** (11): D03-P-02 (rows that load a theme or a layout file), P-13 (full text on hover), P-21
  (Promote's name field), P-27 (copy as .6cs, save as macro, replay), F-02 (gesture icons, set and effective values),
  C-04 (a key for the camera link, and a click on the mark), C-17 (camera keys, keyboard zoom, locate), S-14 (the
  Timer's key), E-07 (drags out of a view), L-08 (the selection filter), L-09 (the orbit-jump key). These are the
  second wave: each is built at the frozen form ADR-D01 gives it, after block 7, and a key or a word that ADR-D01 does
  not fix stays a draft row with no key.

Rows outside those 21 that stay open:
- **Conflict 8's** (the editor's place): D03-P-06 (the open-source key), F-08, E-05 and E-10 (the LP4 editor into the
  editor pane), F-09 (the words "workspace" and "reference" in the data). The extraction does not cover them, and
  they stay open: the integrator puts conflict 8 on the owner's card at ADR-D03's exit if no record settles it.
- D03-E-13 is no longer open: it is a build row (the integrator's answer of 7 December 2026), step D16 in block 6.
- **Another line's:** D03-P-15 (the transforms' names: the language product), P-38 (the canvas primitive's
  scene-anchored marks: the core), P-41 and F-19 (scale steps, per-monitor DPI and the live Windows theme: the owner's
  machine), F-20 (no screenshot row exists), T-06 (latency and arrows: K2), T-09 (the art probe, after the instruments
  are placed).
- **Closed:** D03-G-01 (point 12) has no recorded content, and the owner does not recall it (7 December 2026).
  Nothing is built, and it reopens if its content is found.

One step joins the second wave from ADR-D03's own clauses, so that no clause is left unplaced (the integrator's
answer of 7 December 2026 to block 6's list):

**C22. Block marks in the views and on Library rows.** ADR-D03.23; ADR-D01.69; D03-C-14 (the marks), D03-C-15 (the
rest).
- **Add:** `block.mark.*` beside each block's outline in a view's block map, and before the name on the Library's
  block rows: attained, protected and selected, as separate marks, each from what the sample says of the block. Each
  is ADR-D01.77's placeholder square, drawn through the one drawing call every placeholder uses. By hooks to C8's
  layer and to the Library, off until the shell's sample mode asks, as D15's are. A block in none of the three
  states draws no mark, and a state the sample cannot tell draws none and is named in the step's record.
- **Machine:** L, F. 5 hours.
- **As built:**
  - `Chrome/Model/BlockStates.cs` reads the three facts, each from the solver's own lists and the sample's state.
    They are separate: a block carries none, one or several, and each mark is drawn alone, in the order attained,
    protected, selected.
  - Selected: the block is the active block (ADR-D03.22), which is the Library's selected block and, with none
    selected, the working orbit's Home block. It is the block the block keys act on.
  - Protected: the block's orbit is locked whole, or every position its members sit at now is one the solver
    protected (`protection.position.protect`). A displaced member is protected where it sits, not at its Home.
  - Attained: a Home block whose members are all at their Home positions, in an orbit whose orientation and
    frame counts the sample knows as zero.
  - What the sample cannot tell, so no mark is drawn for it. Orientation is an orbit's count in sample data, not
    a fact of a piece, so a Home block in an orbit with a misoriented piece is not told as attained, though its
    own members may be exact. A named (referenced) block's condition is relations in a common reference, which
    the sample does not hold, so a named block is never told as attained. The sample's identity and block locks
    are an orbit's flags and name no piece and no block, so they protect no block. K2's backend tells all three.
  - In a view the marks stand beside the block's role square, along the outline's top edge or beside the anchor
    (`BlockLayer.States`, `BlockLayer.StateMarks`). On a Library block row they stand before the name
    (`LibraryPanel.BlockMarks`), and where the screen is read each says its word and its placeholder's letter.
    Each is ADR-D01.77's placeholder, drawn through `InstrumentGlyphs.Draw`. The Home block has no Library row,
    so its marks show only in the views.
  - Both hooks are off until a host asks (`LabSolve.DrawsBlockMarks`). Only the shell turns them on, with D02 on
    and sample data. Look Lab's own screens are as they were, so the A5 sweep counts no word of them.
  - The dump lists what each place draws, as `d03.c_views.block_marks` (`Global`, `Local`, `Library`): the block
    and the mark's word. The base-pick run checks the lists at every step it checks the block map
    (`block_mark_problems`). The instruments' window script (`d03-d-instruments`) gains two steps: it selects the
    sample's block, reads the selected mark on its Library row and beside it in each view that draws it, and
    gives the selection back.
  - Checks: the console test `D03C22BlockMarksAreThreeSeparateFacts`, the Look Lab check's line
    `LOOKLAB_D03_BLOCK_MARKS`, and the pins in `tests/test_d03_c.py` and `tests/test_d03_d.py`. The marks in the
    shell's views and the two new steps have no Windows evidence until a full-tier run plays `d03-d-instruments`.
  - The A5 sweep on Linux counts 136, 235, 220, 194 and 277 words in 779 clicks: the step adds no word to a layout.
  - Left for the art line: the three drawings (`docs/progress/1.0/adr-d03-art-hooks.md`). Left for the owner's
    sitting: whether three squares beside a small outline read, and whether "selected" should mark the Home block
    when no block is selected in the Library (row 76).

One more joins it from E10, so that the glance test can compare what ADR-D03.27 and .31 leave to it:

**D17. The glance test's other arms.** ADR-D03.27, .31, .63; T3-Q1 (A), T3-Q5 (B); D03-S-03, D03-S-05.
- **Add:** the rail's tick arm, a tick every five cells, as a switch of the sample's rail that is off by default and
  that no stored layout keeps: ADR-D03.31's default stays "no ticks", and the arm exists only for the comparison.
  The strip's row arm is built already (the strip lies as a row between the views when the views are stacked), and
  no row stacks the views, so a window script cannot stage it: the step gives the kit's scripts a way to it without
  a new row in the command table (a sample layout whose views are stacked, set by the layout row the shell has), or
  it lists a draft row request.
- **Then:** the kit (`tools/looklab/data/learn/glance.json`) gains the two arms as conditions of each state, its
  scripts are written again, and the frame list stays under the cap of 300.
- **Machine:** L, F; the frames are window rows. 4 hours.
- **As built:**
  - The tick arm. `Chrome/Model/RailTicks.cs` is the rule: a tick stands at the boundary before every fifth cell
    of the rail, in the rail's draw order (before the cells at 5, 10, 15, 20, 25 and 30). `OrbitRail.Ticks` is
    the switch, off by default. The rail draws a tick as two short lines at the boundary, at its top and bottom
    edges, in the colour of the cell ids. A cell with a tick before it says `tick` in the rail's dump
    (`d03.d.rail`), and with the arm off the dump is what it was.
  - No row sets the arm, so the command table and the palette are as they were, and no layout or setting stores
    it. A window script sets it by a step of its own, `{"arm": "rail.ticks", "on": true}`, which the script
    driver (`D02Driver`) plays on the sample's rail and refuses for any other arm. A unit of the solve test
    cannot name the step: its step kinds are its own list.
  - The row arm needs no new row and no draft row request. The sample's layout program stacks the views: the
    row `script.layout.stacked` runs it, the shell holds the result as a layout preview, `work.layout.set
    preview:layout.stacked` applies it, and `layout.undo` puts the views side by side again. That is C20's
    sequence, which a Windows run has played. The program's run goes through the run queue, so the kit waits
    1.2 seconds after its row before Apply (`prepare_ms`; a run costs 0.6 seconds of queue time).
  - The kit has seven conditions for each state and family: the five appearance arms, `rail-ticks` and
    `strip-row`. That is 84 frames, under the cap of 300. Each comparison names its built arm (`normal`), its
    other arm and the questions its instrument answers: the strip's are Wanted and the Target frame, the rail's
    are the working orbit and the locked orbits.
  - `glance.py` writes the six window scripts from the kit again. A script's expectation holds every frame to
    its arm: ticks before exactly those six cells in the tick frames and none in any other, the pair stacked in
    the row frames and side by side in every other, and the state's truth read from the screen in all of them.
    A script's last dump shows no ticks and the views side by side.
  - `score` gains `by_comparison`: for each comparison, the share right in the frames of the built arm and in
    the frames of the other arm, on that comparison's questions only. It counts answers and decides nothing;
    the comparison is the owner's.
  - Checks: the console test `D03D17TheGlanceTestsOtherArms`; the Look Lab check, which plays both arms on
    every state of the kit and prints `LOOKLAB_D03_GLANCE_ARMS`; and the kit's tests in `tests/test_d03_e.py`.
    On Look Lab's own frame the layout program arranges the views at once, with no preview, so the preview
    sequence is checked only by C20's window script and by the glance scripts themselves.
  - No Windows evidence yet: the six scripts with their new steps have not been played in a window. A
    full-tier run plays them, and the capture workflow's pictures of them are the frames' pictures.
  - The A5 sweep on Linux counts 136, 235, 220, 194 and 277 words in 779 clicks: with the arm off the rail
    draws and says what it did.
  - Not built: an arm for the residual expansion or any other reading of the strip. The two comparisons are the
    ones ADR-D03.27 and .31 leave to the glance test.
  - Left for the owner's sitting: the comparison itself, and whether a tick of this size is seen at a glance
    (row 77).

The eleven rows A3 did not address get a step each. The rules of the wave:
- Each step builds the frozen form ADR-D01 gives the row, on sample data, by the seams the build has.
- A key ADR-D01 does not fix is not bound. Where a row is needed for it, the row is a draft row in
  `command-rows-d03.json` with no key, its request is listed in section 12.5, and the key is a row of the owner's
  sitting.
- A fixture of the ladder whose row a step carries out is built in that step, with its unit in the reference batch.
- The wave begins with the three minors that the read of block 7 left for it (a path's root, an inventory under a
  raw spelling, and a glance kit that does not load). The fourth, a real Windows dump kept as a regression fixture,
  is not done: the capture lane publishes pictures and its index only, and the window expectations run on each
  capture play and name the step that fails, which covers it.
- The read of the wave's first part left two more, built with its fixes: a server and its share are a path's root,
  so nothing climbs above the share and three slashes name no server; and an inventory that a hand gave one id
  twice restores both documents and keeps the first as the active one.

The order puts first what the reduced solve test needs first (the gap list's closing note names D03-P-27 and
D03-L-08): B15, B16, A22, C25, C22, D17, B17, C24, A23, A20, A21, C23, D18.

**B15. Promote saves the preview as a macro.** ADR-D01.11, .69; D03-P-21.
- **Add:** the commit bar's Promote opens a name field in the bar; Enter saves and Esc closes the field. The sample
  carries out `macro.save` with the name: the preview's word becomes a macro record of the Library, and the
  Library dock shows its row. Saving does not select, insert or execute (the command table's note on the row). A
  name in use is refused with its reason. Nothing is written to a file: the record lives with the sample, as the
  sample's other records do.
- **Then:** LV7's fixture is built if this row is all it waited for.
- **Machine:** L, F. 4 hours.
- **As built:**
  - `LibraryModel.Save` adds the record, opens the Macros branch and leaves the selection and the filter as they
    were; `Unsave` takes a save back by its name, and never a record the Library started with. A name is 1 to 40
    letters, digits, spaces, hyphens, underscores or full stops, begins with a letter or a digit, and is one
    record's whatever its kind and its letters' case.
  - The sample's host (`LabSolve`) saves the pending preview's word with its origins. With no preview, a whole
    repair or a word of no twists the row is refused with its reason, and in the shell the bar's Promote reads
    that before the press. A preview that is impossible, stale or refused is refused too, with its status in the
    reason (the read of the second wave's first part): a macro is a word the check has passed, and the bar's Commit
    is off for the same three (ADR-D01.11). A name of spaces alone is no name, and the row asks for one. The
    Library dock opens if it was closed, and the keyboard stays where it was.
  - Promote raises the row and never acts by itself (the A6 re-check's rule for a solving surface). The row with
    no name asks for the name: the host opens the bar's field, so the finder's "Save as macro" and a typed
    `macro.save` open it too. Enter raises the row with the name. The bar keeps the typed name while it repaints,
    keeps the field on a name the host refuses, lets it go when the host has saved, and lets it go with its
    preview.
  - Outside sample mode the shell carries out no `macro.save`, so Promote still reads "not in this build yet".
  - LV7's fixture `lv7-macro` is built: "Save a preview of your own to the Library under the name First cycle."
    Its predicate reads the Library's row of that name. The task names no move. Eight fixtures are built and seven
    are blocked. The window script `d03-e-fixtures` now also runs the save row with no preview (refused), previews
    a Library record alone and saves it. `renderer/shell/d03_reference/` gains ref20, the practitioner's unit: 20
    units.
  - Not built: the save has no undo. The table gives the row the undo class "workspace", and the sample has no
    workspace history; K2's session gives it one.
  - Checks: the console test `D03B15PromoteSavesThePreviewsWordAsAMacro`, the Look Lab check's line
    `LOOKLAB_D03_PROMOTE`, and the pins in `tests/test_d03_b.py`, `tests/test_d03_e.py` and
    `tests/test_solve_test.py`. The window script and ref20 have no Windows evidence until a full-tier run and the
    cloud rehearsal play them.
  - The cloud rehearsal's finding (8 December 2026): ref20 did not complete in the chrome lane, while the window
    script passed. The chrome lane plays the shell headless, where the engine's `--resolution` sizes no window
    (on Linux a headless window is 64 by 64 whatever it asks), so both side docks are folded to their rails and
    the saved row was on no screen. The save now shows the Library over the fold (`ChromeFrame.Reveal`, the
    explicit open of B31), and so do the Library's other openers and the History dock's name field. The Look
    Lab check saves in a window of 1280 by 720 and reads the row there.
  - The chrome lane's window (the integrator's ruling on that finding, 8 December 2026). Evidence: every dump
    states the window it was laid out in, in its own `window` object (`size`, the root window's width and
    height; `initial`, the size the engine gave it before the driver sized it, which is what a run before this
    fix was laid out in; `display_server`, its name; `folded`, the side docks the window folds), and the
    driver writes the first dump's into the unit's record (`window`) and into the unit's log as one line,
    `M600_D03_UNIT_WINDOW`, so a run on Windows says whether its headless window is as small. Track A's dump
    object is unchanged: it holds only what the frame draws. Fix: under the headless display server the
    shell's script driver gives the root window the played script's own resolution, which is the value the
    runner passes as `--resolution`; a real display server keeps the engine's window. Check: a chrome-lane
    unit fails when its window is not the size its record names or folds a side dock. After the read of that
    fix (its minors 1 and 2): a chrome-lane unit whose start dump states no window fails too, since it cannot
    be held to its record, and a side dock folded in any later dump fails the unit as the start's does. The
    window lane's window is recorded and not judged. The read's minors 3 and 4 are left: the shell's part is
    pinned as source text, and the dump states the window's size, not the viewport's.
    The limit on earlier records: if the rehearsal confirms that a headless window on Windows was as small, the
    chrome-lane units of the 6 December reduced run and the 7 December re-run played with both side docks
    folded, so a dock's panel was on screen only when an agent opened it. Their findings stand as recorded,
    with this condition named. The acceptance run plays after this fix. The shell is not run in a Linux
    session, so the sizing has no evidence until the Windows rehearsal's log lines state 1880 by 1080 with no
    dock folded; the same lines' `initial` settles what the earlier runs were laid out in. Checks: the class
    `ChromeWindow` in `tests/test_solve_test.py`.
  - The A5 sweep's trace now lists the texts it counts for each workspace, so that two builds' counts can be told
    apart word by word. On Linux the sweep counts 136, 235, 220, 194 and 277 words with 779 clicks, against 136,
    236, 227, 194 and 278 before the step: the sweep's press of Promote used to leave "Save as macro: not in this
    sample" on the status line at three counts, and now it opens the name field, which no count has in view. No
    layout gains a word.

**B16. The History dock's copy, save and replay.** ADR-D01.15; D03-P-27.
- **Add:** three buttons on the History dock, for the selected entries, in their order in the history: Copy as
  .6cs (the entries' statements on the clipboard), Save as macro (`macro.save`, B15's row, with the entries' word)
  and Replay as preview (`operation.preview` with the entries' word). With nothing selected each says so. Copy is a
  draft row with no key.
- **Machine:** L, F. 6 hours.
- **As built:**
  - An open entry of the History dock carries three tools under its header: Copy, Save as macro and Replay as
    preview. Each raises a row with the entry as `history:<id>` and never acts by itself: `history.copy`,
    `macro.save` and `operation.preview`.
  - The reference is `history:` and an entry's id, or several ids with commas between them. A comma may have
    spaces on either side, and a macro's name begins at the first word that no comma leads to: `history:t-0001,
    t-0003 Name` names two entries and the name. A word after a comma is always an id, so `history:t-0001, Name`
    is refused for the entry "Name" (the read of the second wave's first part: the first build ended the list at
    the first space and saved one entry under the next id as its name). The entries are read
    in their order in the history, whatever order they are named in. An undone entry is an entry of the line
    still. An entry on a kept branch is none: its branch's own replay row reaches it. A row that names no entry of
    the line is refused with its reason, and the hosts read that before the press.
  - `history.copy` is a draft row with no key, "Copy history entries as script" (CR-D03-21). The text is a comment
    that names each entry (id, name, origin, time) and then one statement for each of its moves. It goes to the
    system clipboard where the display has one; a headless run has none, and the sample keeps the last copy for
    the checks. With no entry named the row takes the dock's selected entry, and with none selected it says so.
  - `macro.save history:<ids> <name>` saves the entries' word as a macro, as B15 saves a preview's. With no name
    the host asks for it in the dock: a field takes the Save tool's place in the last of the entries, Enter raises
    the row with the name, and Esc lets go. A name the Library refuses keeps the field. Another row of the dock
    lets it go, and so does closing the entry. The history, the preview and the Library's selection stay as they
    were.
  - `operation.preview history:<ids>` brings the entries' moves back as one preview, checked like any other, with
    the source "history" and the ids. It never commits. A commit of one entry's replay is named as the entry was,
    and a commit of several entries' replay is named by their ids.
  - Different from the step's text: the tools act on the open entry and not on a selection of several lines. The
    dock has no gesture that selects several lines, and ADR-D01 fixes none, so a typed row names several entries
    and the gesture is a row of the owner's sitting. A move line alone is not a reference: the entry is the unit.
  - In the shell's sample mode the sample's own History dock carries the tools; its controls are not read before
    the press, so a refused row says why on the status line. Outside sample mode the shell's History dock has no
    entry, and `history.copy` answers as a draft row the build does not carry out.
  - Not built: the save has no undo, as B15's has none.
  - Checks: the console test `D03B16HistoryEntriesAreAWordAndScriptText`, the Look Lab check's line
    `LOOKLAB_D03_HISTORY_TOOLS`, and the pins in `tests/test_d03_b.py`. The clipboard itself has no evidence here:
    a headless run has none, and it is a row of the owner's sitting. The A5 sweep's counts are B15's (136, 235,
    220, 194 and 277 words, 779 clicks on Linux): the sweep opens no entry, so no layout gains a word.

**A22. The palette's selection filter.** ADR-D01.18; D03-L-08.
- **Add:** opened over a selection, the palette lists the rows that are valid for it, names the selection in its
  query line, and carries a "Show all" switch that lists every row again. The selection is what the sample has
  selected (a piece, an orbit of the rail, a Library record). The switch is a control of the palette and a draft
  row with no key: ADR-D01 says "one key" and names none.
- **Machine:** L, F. 6 hours.
- **As built:**
  - What is valid is read from the command table's typed arguments, and no list of rows is kept: a row is valid
    for a selection when the table gives it a required argument of a kind that takes the selection's kind. A piece
    takes `PieceId` and `CanonicalObjectRef`; an orbit takes `OrbitId`, `OrbitIds` and `CanonicalObjectRef`; a macro
    takes `MacroRevisionRef`, `MacroRevisionRefs`, `WordRef` and `ResolvedDraftRef|WordRef`; a block takes
    `BlockRef`. The palette's own row takes the object as an option, so it is not in its own list. A draft row has
    no typed arguments, so it is in no selection's list.
  - Each listed row carries the selection as its argument, as the host spells it, so a run acts on the selection.
    The sample's rows take one string each. An orbit of the rail is spelled `O12` for the orbit switch and the two
    orbit locks; a Library macro is spelled `macro:<name>` for its preview and by its bare name for its selection.
    A valid row that the sample cannot give the selection is listed with no argument and the reason "it does not
    take the selection in this build", unless it is unavailable for a reason of its own. A block is a selection
    that no sample row takes yet.
  - The list's order is the palette's own (pins, recency, frequency): the selection ranks nothing. A search is over
    the selection's rows. Typed mode names a row exactly and is never filtered.
  - A line under the query reads "For orbit O12" and carries the "Show all" switch, a toggle. Different from the
    step's text: the selection is named on its own line and not in the query's placeholder, which goes at the
    first typed letter.
  - `palette.show_all` is a draft row with no key, "Show all commands" (CR-D03-22). The switch raises the row and
    the host turns the list, so a key the solver binds to the row is the "one key"; the frame lets that key
    through while the palette is open. With the palette closed, or open over nothing, the row is refused.
  - The selection is read when the palette opens: the rail's cell under the pointer first, then the Library's
    selected record while the pointer is on its row or the keyboard is in the Library. It goes when the palette
    closes, and a second press of the finder while it is open keeps it. A built-in tool is no selection.
  - `command.find` with an argument opens the palette over the selection the argument names (`O12`, or `macro:`
    and a record's name), which is the table's own form of the row. It is the route with no pointer, for a typed
    line and for a window script.
  - Outside sample mode the shell has no selection, so its palette is as it was and `command.find` with an
    argument answers "not in this build yet".
  - Not built: a piece as a selection. No view of the sample keeps a picked piece; the kind and its argument kinds
    are in the model, and C25's `object.locate` gives the sample its first selected piece.
  - Checks: the console test `D03A22ThePaletteListsTheRowsOfItsSelection`, the Look Lab check's line
    `LOOKLAB_D03_PALETTE_OVER`, and the pins in `tests/test_d03_a.py`. The shell's routes have no Windows evidence
    until a capture plays `command.find` with an argument.
  - The A5 sweep on Linux counts 136, 235, 220, 194 and 277 words in 779 clicks, as before the step. Analyse counts
    226 in a faster run (limit 230): the six words of a notice that a press in the Script layout left stand for six
    seconds of the frames' own time, and they are counted when the count comes before they go. The step adds no
    word to a layout. The sweep's trace now names the notice that stands after each step.

**C25. LV1's camera rows.** The learning sequence's LV1 (its rows and its check); D03-C-17.
- **Add:** in the shell, `camera.zoom` with in, out or a factor, through the wheel's own zoom steps, and
  `camera.center` on the routed view. In sample mode, `object.locate` with a piece or a position: it is selected
  and outlined in both views at once, by the single outline role C8's layer draws; `object.inspect` names the
  identity and the position of what is selected on the status line. No key is bound.
- **Then:** LV1's fixture is built if `object.locate` is all it waited for.
- **Machine:** L, F; the outline in the two views is a window row. 6 hours.
- **As built:**
  - The reading is in the shared library (`Chrome/Model/LookRows.cs`): `CameraRows` reads the two camera rows and
    `ObjectRows` the three object rows. The model reads and computes; the host moves the view.
  - `camera.zoom` (the shell, with D02 on) takes `in`, `out` or a factor of the view's opening zoom, after `global`
    or `local` where a view is named; with none it is the view the keys go to. `in` and `out` are one notch of the
    wheel, and a factor is the notches from the present zoom to it, so the row goes through `ShellZoom.Wheel` and
    keeps the wheel's limits (0.5 to 16 times the opening zoom) and its transition. The row is refused, with its
    reason, for a form it does not take, a factor outside the limits, a view that is at the factor already, and
    a notch past a limit.
  - `camera.center` takes `global`, `local` or nothing, and puts that view's picture back in the middle of its
    pane (`ShellPan.Reset`), which is the way back from a Ctrl+left drag. It is refused while the picture has not
    been moved. A cell to centre on is refused: no view of this build turns to a cell by a row. This is narrower
    than the table's row, whose second argument is a cell.
  - `object.locate` (sample mode, both hosts) takes a piece (`pc0012`) or a position (`p0012`) of the working
    orbit, and a view's name after it, which is read and not needed. The object becomes the sample's selection.
    Both views outline it at once: each view's block layer draws one more box, with the placeholder of a named
    block's outline, where the view's projection shows the object's place. A piece is outlined where it is now, so
    the box follows a commit. The row says the object's line: where a piece is and its Home, or which piece a
    position holds.
  - `object.inspect` says the selection's line again, or the line of an object its argument names without
    selecting it. The line is the frame's notice, not a view's status line: the notice is the one line every row
    of the sample answers on. `object.inspect.clear` lets the selection go, and the box with it. In the shell the
    research pane keeps `object.inspect` with a research reference, which is asked first.
  - No key is bound to any of the five rows. They are the table's rows: no draft row was added.
  - `lv1-locate` is built: "Locate piece pc1372 of the working orbit and read the position it is at now", answer
    `p2745`. It is a value fixture, so the solve test also needs a dump that names the piece as the located object
    (`d03.c_views.located`, the `shown` rule of E-F11). The row with no argument is refused for its form, so only
    the task's piece completes the unit. Every profile of the sample's ladder now has a unit that can play: the
    newcomer takes it as its own level and the four after it as practice. The reference batch has a unit for it,
    ref21, in the chrome lane.
  - The fixtures' window script (`d03-e-fixtures`) now also runs the locate row with no argument and with the
    fixture's piece, zooms Global to twice its opening and Local one notch out, runs the centre row on a picture
    that was never moved, and zooms both back. Its expectation reads the dump's `located`, `zoom` and `panned`.
  - Checks: the console tests `D03C25TheCameraRowsReadAZoomAndACentre` and
    `D03C25LocateSelectsAPieceOrAPositionOfTheWorkingOrbit`, the Look Lab check's line `LOOKLAB_D03_LOCATE`, and
    the pins in `tests/test_d03_c.py`, `tests/test_d03_e.py` and `tests/test_solve_test.py`. The shell's two camera
    rows and the outline in the shell's views have no Windows evidence until a capture plays `d03-e-fixtures` and
    the rehearsal plays ref21.
  - The A5 sweep on Linux counts 136, 235, 226, 194 and 277 words in 779 clicks: the step adds no word to a layout
    (226 is the faster run's count of A22's record).
  - Not built: the palette opened over the located piece (A22's fourth kind). The located object is a standing
    selection, not what the pointer is on, and a palette that listed only a piece's rows after every locate would
    hide the rest.

**B17. The Timer's one row.** ADR-D01.71; D03-S-14.
- **Add:** a draft row that starts the Timer when it is stopped and pauses it when it runs, so that one key can
  carry both. No key is bound: ADR-D01.71 says "one key" and names none.
- **Machine:** L. 2 hours.
- **As built:**
  - `session.timer.toggle` is a draft row with no key, "Start or pause timer" (CR-D03-23). It starts a paused
    timer and pauses a running one (`SessionTimer.Toggle`), and the time is kept across a pause as it is with
    the table's two rows.
  - The row is never refused, and it says nothing: a start or a pause that worked says nothing either. The
    Timer cell's lamp, its time and its button's word show the change.
  - The shell carries it out with the Timer's other rows (`ShellSession`), with D02 on, in sample mode or not:
    the Timer is the shell's own and needs no sample.
  - The table's rows are as they were. `session.timer.start` and `session.timer.stop` still refuse the half
    that is already so, and the Timer cell's own button still runs one of them, so the cell works where the
    draft rows are not registered.
  - No key is bound, in either key overlay. The key is the owner's to name (sitting row 78).
  - The window script `d03-b-timer` plays the row in sample mode: it starts the timer, pauses it after 2.5
    seconds with at least two seconds shown, starts it again, and then runs beside the table's rows. Its
    expectation holds the Timer's state after every step, that the time never goes back, and that no refusal is
    on the status line until `session.timer.start` is refused on a running timer.
  - Checks: the console test `D03B17TheTimersOneRowStartsAndPauses` and the class `B17TimerRow` in
    `tests/test_d03_b.py`. The script has no Windows evidence until a full-tier run plays it.
  - Not built: a key, a shortcut hint on the Timer cell, and a change to the cell's button. The step's text
    asks for the row only.

**C24. The camera link's mark takes a click.** ADR-D01.41; D03-C-04.
- **Add:** a click on the link's mark, on either frame, runs `camera.link`, and the mark's tooltip says so. The
  row keeps no key.
- **Machine:** L, F. 2 hours.
- **As built:**
  - A view frame's mark can take a click. The frame names the glyphs whose marks do (`ChromeFrame.PressMarks`,
    empty until a host asks) and raises the press with the view's name (`ChromeFrame.MarkPressed`). Such a mark
    stops the pointer, so a click on it is not the view's, and it shows the pointing hand. The frame keeps the
    glyphs because the main views are made again at every rebuild.
  - The shell asks for the link's mark where the row is registered, with D02 on (`ViewLink.TakeClicks`). A left
    click on the mark, on Global's border or on Local's, runs `camera.link` with no argument, which toggles the
    link as the row always did: both marks change and the frame's line says the link.
  - The mark's tooltip ends with what the click does: "Click to unlink." on a linked mark and "Click to link."
    on an unlinked one. The frame's line after a change says the link alone.
  - Look Lab carries no `camera.link` row, so its mark takes no click and its tooltip is as it was. No other
    mark takes a click, and the copies of Global's frame-wide marks on a free pane's head take none.
  - The row keeps no key, in either key overlay.
  - The window script `d03-c-link-mark` clicks Global's mark, then Local's, runs the row with `off` and clicks
    Global's mark again. Its expectation holds the link, the one link mark on each frame with its word and its
    click's words, and the frame's line, after every change. The marks have names a script finds them by
    (`GlobalMark_mark_link`, `LocalMark_mark_link`).
  - Checks: the Look Lab check's line `LOOKLAB_D03_LINK_MARK` (the check stands in for a host: both frames'
    marks, a right press and a release, and the marks after a rebuild), the console test
    `D03CCameraLinkRowSwitchesTheLink`, and the class `C24LinkMarkClick` in `tests/test_d03_c.py`. The click in
    the shell has no Windows evidence until a full-tier run plays `d03-c-link-mark`.
  - The A5 sweep on Linux counts 136, 235, 220, 194 and 277 words in 779 clicks: Look Lab's marks are as they
    were.
  - Not built: a key for the row, a keyboard way to the mark (the row is in the finder), and a click on any other
    mark.

**A23. The orbit jump as a row.** ADR-D01.19, .64; D03-L-09.
- **Add:** a draft row that arms the typed jump: the next two digits select the working orbit, Esc lets go, and
  the rail says so beside its label while it is armed, as it does while its key is held. With the row a key map can
  bind the jump, and the finder finds it. The rail's own held key stays as the sample's host key, and the row
  keeps no key.
- **Machine:** L, F. 3 hours.
- **As built:**
  - `orbit.jump` is a draft row with no key and no argument, "Jump to orbit by number" (CR-D03-24). It arms the
    jump that the rail's held key holds, and it selects nothing by itself.
  - While the jump is armed the rail says so beside its label as it does for the held key: "O__", then "O1_"
    after one digit. The second digit selects the orbit through `orbit.switch`, and the armed jump lets go by
    itself, since no key is held whose release would. A later digit is no longer the rail's.
  - Esc lets go with nothing selected, and the rail takes that key. A pair that names no orbit (99) selects
    nothing and lets go as well. Running the row again starts the pair again.
  - An armed jump also lets go before a key that a text field would take, and when the rail is not on screen:
    the digits never go to a rail that cannot say so. The row is refused while the rail is hidden ("the orbit
    rail is not shown") and with an argument.
  - The held key is as it was: it holds the jump over many pairs and its release lets go. Pressed while the
    jump is armed, it takes the armed jump's place. Its release ends an armed jump too.
  - The armed state is beside the jump (`ArmedJump`, in a file of its own), because the jump's own file is the
    learn fixtures' pinned file. The rail holds, types and releases through it alone, and a test pins that no
    other code does.
  - The shell carries the row on the sample's rail (`RowsA`), so the finder finds it there and a key map can
    bind it. Look Lab's registry does not take the row; its check arms the rail directly.
  - The window script `d03-a-jump` runs the row and types 1 and 2, a lone 0 and Esc, 0 and 5, and 9 and 9, then
    runs the row with an argument. Its expectation holds what the rail says of the jump, the working orbit and
    the refusal after every step.
  - Checks: the console test `D03A23TheOrbitJumpAsARow`, the Look Lab check's line `LOOKLAB_D03_ORBIT_JUMP` and
    the class `A23OrbitJumpRow` in `tests/test_d03_a.py`. The row in the shell has no Windows evidence until a
    full-tier run plays `d03-a-jump`.
  - The A5 sweep on Linux counts 136, 235, 220, 194 and 277 words in 779 clicks: the rail says nothing more
    while no jump is armed.
  - Not built: a key for the row, a word on the frame's line when the jump is armed (the rail says it), and a
    jump of more or fewer than two digits.

**A20. Rows that load a theme and a layout file.** ADR-D01.2; D03-P-02.
- **Add:** `theme.select` with a family's id selects that family, and with none steps to the next as before. A
  draft row applies a layout file: the file is checked whole as `file.layout.check` checks it, and its layouts
  become the frame's as one step of the layout history. No key.
- **Leaves:** token overrides and a theme file by its path. Recordings are K2's.
- **Machine:** L, F. 5 hours.
- **As built:**
  - `theme.select` with a family's id (`graphite`, `paper`) selects that family, as one appearance step of the
    layout history. The family in use, selected again, changes nothing and makes no step. With no argument, or
    with the key map's `next`, the row steps to the next family as before, and `preset.next` still steps through
    the six presets.
  - An id that names no family is refused, and the reason lists the families. The shell refuses it with D02 on;
    Look Lab refuses it whenever an argument is given. Both hosts select through one helper (`ThemeRows`).
  - `file.layout.apply` is a draft row with no key, "Apply layout file" (CR-D03-25), beside `file.layout.export`
    and `file.layout.check`. Its argument is the file's name.
  - The file is read whole first, as `file.layout.check` reads it. One layout that fails refuses the file with
    the check's own words, and nothing is loaded. A file of no layout is refused too.
  - A file that passes is loaded as "Save as" writes: each of its layouts becomes a saved layout of the user's
    store, in the file's order, and a name that is saved already is written over, whatever its case. The frame
    then shows the file's first layout at its own arrangement, and its line says how many layouts were loaded,
    how many were saved over and which is shown. The layout it leaves keeps its edits.
  - The load is one step of the layout history, named "Layout file", where a layout history runs (the sample
    session's, in sample mode). Its undo shows the layout that was left. The saved layouts stay in the store, as
    they do after an undone "Save as": the store is not part of a layout step.
  - The row lives with its two sisters (`RowsC`), on the sample store's layout files. The dump's `a` object now
    states the theme family in use.
  - The window script `d03-a-files` selects paper and graphite, is refused slate, checks and loads the sample
    file, undoes the step, is refused the damaged file and a file that is not there, and opens the second
    loaded layout by its name. Its expectation holds the family, the layouts, the store's writes, the layout
    history's count and step name, and the frame's line.
  - Checks: the console test `D03A20AThemeByItsFamilyAndALayoutFile`, the Look Lab check's line
    `LOOKLAB_D03_FILE_ROWS` and the class `A20ThemeAndLayoutFile` in `tests/test_d03_a.py`. The rows in the
    shell have no Windows evidence until a full-tier run plays `d03-a-files`.
  - The A5 sweep on Linux counts 136, 235, 220, 194 and 277 words in 779 clicks: Look Lab's frame keeps no
    layouts, and its theme keys are as they were.
  - Not built: token overrides and a theme file by its path (the step leaves them), a file picker, a real file
    on disk (the files are the sample store's), and the removal of the loaded layouts by the step's undo.

**A21. A shortened label's full text in the status line.** ADR-D01.7; D03-P-13.
- **Add:** while the pointer is on a label that is drawn shortened, the routed view's status line shows the
  label's full text, and it goes when the pointer leaves. A label that fits writes nothing.
- **Machine:** L, F. 2 hours.
- **As built:**
  - The shared frame does it, so both hosts have it and the shell adds no code. At each process step the frame
    asks the window which control is under the pointer. If it is a label or a button of the frame's own that is
    drawn shortened, the status line of the view the keys go to shows its whole text, and so does that line's
    tooltip. The other view's line does not change.
  - Shortened is measured, not assumed: the text's width in the control's own font against the width the
    control is drawn in, less its style's margins and, for a button, its icon. A label that wraps is never
    shortened. A text that fits, an empty text and a control that is not on screen write nothing
    (`ChromeWidgets.Shortened`, `FullText.Of`).
  - A text of several lines is shown on one line. A key's notice comes before the full text, and the full text
    before the view's own line (`FullText.Line`). The view's line is back when the pointer leaves the control,
    when the text fits again, and it moves to the other view when the keys go there.
  - The labels that shorten take the pointer already and keep their tooltip, which shows the same text a moment
    later. A shortened label that lets the pointer through (the gallery's readouts) writes nothing, because the
    control under the pointer is then another.
  - The window script `d03-a-full-text` has the frame's line say a refusal far wider than the window, moves the
    pointer onto that line, off it and onto it again. Its expectation holds that one view's status line reads
    the whole refusal while the pointer is on the line, and that no view's does otherwise.
  - Checks: the console test `D03A21AShortenedLabelsFullText`, the Look Lab check's line
    `LOOKLAB_D03_FULL_TEXT` (a label of its own on the frame, a real pointer motion and the frame's process
    step) and the class `A21FullText` in `tests/test_d03_a.py`. The step has no Windows evidence until a
    full-tier run plays `d03-a-full-text`.
  - The A5 sweep on Linux counts 136, 235, 220, 194 and 277 words in 779 clicks, as before: no pointer rests on
    a shortened label while the sweep counts a screen's words.
  - Not built: a cap on the full text's length (a long text wraps the status line over several rows), the full
    text of a control outside the frame (a menu or a tooltip window), and a full text for a label that lets
    the pointer through.

**C23. The view status line's gestures and values.** ADR-D01.36, .45; D03-F-02.
- **Add:** each main view's line shows its gestures as icons with their words, and the view's set and effective
  values where the two differ (the zoom asked for against the zoom the view's limit allows), under the line's cap.
  Local gets its own line.
- **Machine:** L, F. 5 hours.
- **As built:**
  - Each main view has a row of its gestures under its status line. A gesture is the icon of what the hand does
    and the gesture in words: a drag (`gesture.drag`), the wheel (`gesture.wheel`), a click (`gesture.click`),
    and for a key the key binding's icon. The three new icons are in the icon set, on glyphs of the pinned icon
    font that no other icon uses. Where the icon font is not installed the words stand alone.
  - The row is a line of its own, so the hovered name no longer pushes a gesture out. It shows gestures from the
    first while their words stay under the line's cap of 96 characters, and its tooltip names every gesture.
    The row wraps by whole gestures, and a view with no gesture has no row.
  - The status line keeps the hovered element, the pick layer and the values, and no longer carries the
    gestures. A host still writes a gesture as "what the hand does: what it does"; the model reads the icon
    from the first part (`ViewGestures.Of`), so Look Lab's two lines became drags without a change to its host.
  - The shell names the gestures it takes in a view: "drag: turn", "right drag: turn in 4D", "wheel: zoom" and
    "Ctrl+drag: pan" with D02 on, "click: select" and "right click: menu" with a session open, and Global's
    twist keys last. The cap shows the first five; the menu and the keys are on the tooltip.
  - Local has the same row as Global without the keys. Before this step Local's line named no gesture.
  - A view's zoom is its set and effective value. At the opening zoom the line says nothing. Where the view
    draws the zoom the wheel asked for, the line ends "zoom ×1.33". Where the core's limit allows less, it
    says both: "zoom ×16 asked, ×14.2 drawn". The limit is the core's largest zoom over the view's opening
    zoom, the product the shell already caps before it sends a zoom (`ShellShape.ZoomLimit`).
  - The lines follow the zoom and the session once a frame and write only when one of them changed, so a wheel
    notch, a new opening shape and a session that opens after the chrome was made all reach the line.
  - The window script `d03-c-view-lines` turns the wheel in Global and in Local (the driver's wheel step takes
    `"in": "local"`). Its expectation holds each row's gestures, icons and tooltip, that no status line carries a
    gesture, and each line's zoom against the dump's own asked factor and limit. It prints whether the limit
    cut Local's largest zoom in the run's window, since Local's opening zoom follows its pane's shape.
  - Checks: the console test `D03C23TheViewLinesGesturesAndValues`, the Look Lab check's line
    `LOOKLAB_D03_VIEW_LINES` and the class `C23ViewLines` in `tests/test_d03_c.py`. The step has no Windows
    evidence until a full-tier run plays `d03-c-view-lines`; the glyphs are drawn only where the icon font is
    installed, which this Linux session's lane is not.
  - The A5 sweep on Linux counts 136, 235, 220, 194 and 277 words in 779 clicks, as before: the gestures' words
    moved from the status line to the row, and an icon is no word.
  - Not built: a set and effective pair other than the zoom (the pan is clamped without a word), a gesture
    row for a free view, the twist keys as the grip's key map names them (the row writes J, K and L), and
    icons that tell a left drag from a right drag.

**D18. A drag out of a view into the editor.** ADR-D01.58; D03-E-07.
- **Add:** a sticker kind of typed reference beside the cell's. A drag that starts on the selected piece in a view
  carries its reference to the editor; a drag that starts anywhere else turns the camera as before. If the two
  cannot be told apart without a new gesture, the step builds the reference kind and its drop, and lists the
  gesture for the owner.
- **Machine:** L, F; the drag is a window row. 5 hours.
- **As built:**
  - The two drags are told apart by where the press lands, so no new gesture is listed for the owner. A left
    press on a sticker of the selected piece arms a reference drag; a left press anywhere else is the camera's,
    as before. Ctrl+left stays the pan, on the selected piece as anywhere. The sticker is the hover pick at the
    press's own pixel, once it has returned, so a press before the pick returns, or one that no motion brought
    to its pixel, is the camera's. Global and Local take the gesture alike.
  - The reference is a new kind, `sticker(<number>)`, beside the cell's (`SixCsService.Reference`). It names the
    sticker under the pointer: the click selects the piece, and the hand chooses which of its stickers to name.
    It is text in the editor, as the cell's is; what a program reads from it is the language's wiring (K2).
  - A press that moves under the camera's three pixels is still a click. The first move past them starts the
    drag, once (`ViewDrag`, a model with no input type). A view's picture has no control as a drag's source, so
    the frame starts the drag (`ScriptDrag.Carry`): its data is the reference as text, which the editor's text
    takes as it takes a rail orbit's, and a small label of the reference follows the pointer.
  - The shell follows the press before the camera and the pan (`Shell.FollowViewDrag`). It marks none of the
    drag's events handled, so the control under the pointer takes the drop, and the release is no click.
  - The view's row names the gesture with a session open, "selection drag: reference", after the menu's. The
    cap shows the first five gestures, so it is on the tooltip.
  - The script driver has a `pointer` step: a move to fractions of a view's opening or to a named control on
    screen, a press and a release, one act a step, so a drag runs over several frames. A move with the button
    held is ten motions.
  - The window script `d03-d-view-drag` selects the base puzzle's corner sticker, presses on it and starts the
    drag. It sets the Script layout while the drag is in hand and drops on the editor's text. The layout is set
    during the drag so that the press lands on the default layout's corner sticker, which `d03-c-base-pick`
    shows is there. Whether the corner holds a sticker in the Script layout is printed and not judged.
  - Its expectation holds the drag's state at every step (`d03.d_view_drag`). From the press to the release the
    camera does not turn or pan and the selection stays. No text on screen holds the reference beside other
    words before the drop, and the editor's text in view holds it once after. A left drag from the opening's
    centre then turns the camera, starts no reference drag, and its release is no click.
  - Checks: the console test `D03D18ADragFromTheSelectedPieceCarriesItsReference`, the Look Lab check's line
    `LOOKLAB_D03_VIEW_DRAG` (the frame's drag, dropped on an editor) and the class `D18ViewDrag` in
    `tests/test_d03_d.py`. The shell's part compiles here and is not run. The Windows full tier ran the Look
    Lab check and the class, headless. No runner has played `d03-d-view-drag`: the capture runner has no GPU, so
    the core is not loaded there and the corner click selects no sticker. The script is unplayed, not passed,
    and the sitting's row 84 holds the drag.
  - After the read of the step: a press before the chrome exists is not the reference drag's, so its release
    still selects. A view's camera, zoom or pan change voids the hover pick for the press (`ShellPick.ViewMoved`),
    the one in hand and the one in flight, until a hover asked on a later frame returns; the press is the
    camera's until then. The hover's outline and the direct twist keep their own rule. A pane layout change and
    a twist are not followed this way.
  - Not built: a reference to the piece or to its cell from a view, a drag out of a free view, a mark on the
    view while the drag is in hand, and a script of the drag with the editor on screen from the start (the
    sitting's row 84 is that drag by hand).

At A1's size midpoints the eleven rows are about 46 agent hours, and C22 and D17 add about 9.

### 12.8 Estimate

| Block | Steps | Hours | Check commits |
|---|---|---|---|
| 1. The run's findings | 10 | 42 | 5 |
| 2. The solving surface | 6 | 31 | 1 |
| 3. Learning and input | 7 | 39 | 0 |
| 4. The canvas | 8 | 47 | 1 |
| 5. Frame and layouts | 5 | 31 | 0 |
| 6. Documents and tools | 10 | 57 | 0 |
| 7. The test | 4 | 24 | 0 |
| **Part 2** | **50** | **271** | **7** |

- **How large the remaining build is:** about 271 agent hours in 50 steps, so 50 commits plus 7 failing-check
  commits and the fixes that the full-tier runs ask for, in 7 pull requests. The second wave adds about 55 hours
  after block 7. The plan's figure for the rest of the build was about 350 agent hours at the size midpoints, an
  upper bound; part 2 is smaller because 8 picks need no build and the core changes are listed and not built.
- **At the measured pace.** D02's build was estimated at about 210 agent hours in 36 steps and ran in about five
  calendar days on parallel tracks: about 42 estimated hours a day. D03's part 1 was estimated at about 161 agent
  hours in 33 steps and ran in about a day and a half in five sessions, with 82 step commits for those 33 steps. At
  D02's pace part 2 takes about six calendar days; at part 1's pace, with four tracks at once, about two and a half.
  Fable builds it in one session with subagents in their own worktrees on the tracks' disjoint files, so the honest
  range is three to six calendar days, and block 5 cannot start before O-2 merges.
- **What limits it.** Nothing compiles C# before a full-tier run, so each block costs at least one run and each
  compile error another. Blocks 1 to 3 touch no drawing and can merge on the full tier alone; the window rows of
  blocks 4 to 6 are proven only at the sitting.
- **The owner:** one sitting next week (section 12.6): about 40 minutes for the rows the scripts play, with rows
  13, 16, 17 and 21 by hand, and about 20 minutes more for the hand rows that came later (44, 46, 68 and 84). The
  second figure is an estimate; no one has timed those rows.

### 12.9 After the second wave

The order from the end of the second wave to the acceptance run:

1. **The chrome lane's window.** Its own small pull request (the cloud rehearsal's finding on ref20, 8 December
   2026; B15's record). Each chrome-lane unit's run log states the root window's size, the display server and the
   two folds at the unit's start. The shell then sizes its root window from `--resolution` when the display server
   is headless, so the lane plays what its records name, and a check fails a chrome-lane unit that plays with a
   folded dock while its record names 1880 by 1080.
2. **Outside reviews** (owner, 8 December 2026, relayed by the integrator). Before ADR-D03 freezes, the finished
   candidate gets two outside reviews and their fixes. Codex reviews it on `gpt-6.2-astra`, one round, review only:
   ADR-D03, this framework and the critical-path code of part 2. Gemini (`gemini-4-neon`) reads the critical-path
   diffs, checks the milestone capture pictures as a UI check, and checks the screens' words against the word
   budgets. The integrator runs both calls. Fable fixes their blocker and major findings on a branch, as with the
   reads.
3. **The acceptance run** plays the fixed candidate, after steps 1 and 2.

### 12.10 The outside review's fixes

The Codex review of 8 December 2026 (one round, review only, on main at 9ba082e1) gave 39 findings in two shards:
A, on ADR-D03 and this section, and B, on part 2's critical-path code. Each was checked against the code before it
was answered. The fixes are one pull request; its table gives every finding's reply. What the build and its records
now say, by step:

| Finding | Step | What changed | Held by |
| --- | --- | --- | --- |
| A-2 | B7 | The Residual counts pieces not exact; where that count is not known the words state positions (B7's record) | Console test; the fixtures' digest refreshed |
| A-4 | B14 | With no selection in the Library, the tools that read an operation are refused with the words that ask for one. They read the first macro before | Console test |
| A-7 | A20, C19 | A layout file's names are read trimmed, as Save as takes them, so "Study" and " Study " are one name and the file is refused whole | Console test |
| A-8 | C21, A13 | Maximise is a step of the layout history (C21's record) | Console test; Look Lab check; the window script's three lines |
| A-9 | C18 | One check of a whole centre (`FrameModel`), asked by a stored arrangement, by a drop and by the keyboard's move, each as the layout it would give | Console test |
| A-13 | The solve test's driver | `catch_rate` is over every planted defect; `catch_rate_seen` is over those an attempt saw (the number F-2 gave) | Driver test |
| A-14, B-12 | The solve test's driver | A unit whose play failed completes nothing, and the report credits no attempt for it | Driver test |
| A-16 | The solve test's driver, D18 | A unit's script takes the player's `pointer` step; the keystroke model counts a hand, a point and a button act | Driver test |
| B-2 | D16 | Closing a document that has a version on disk and one from the exit asks for the choice first, as saving does | Console test |
| B-3 | D9 | A new document takes an id that no open document has | Console test |
| B-4 | D12 | A dragged log tab compares its own log, not the first open document of its name | Source pin (the shell is not run here) |
| B-5 | D9, D16 and the driver | A dump names a document by its file name and a short digest, never its folder; the driver withholds every dump of a unit when one holds a drive path, a network path or a path under a POSIX machine's own first folders, and its record names the field | Console test; driver test |
| B-6, B-7 | D18 | The reference drag's press is taken only from a pick of the revision and the view under the pointer, and never while an overlay is open | Source pins |
| read of #516, minor 1 | D18 | Four more view sends void the hover pick for the press: Global's view fields, Local's cap and focus, Local's shape and zoom, the raw clip | Source pin |
| B-8 | C20 | The dump gives the schematic's `closes` and `opens` only while the sheet is open (a dump holds only what is on screen) | The window script's expectation |
| B-9 | The solve test's driver | A record is written to a part file and renamed over the old one; an attempt's cap is refused when a record beside it cannot be read | Driver test |
| B-10 | The run driver (`d02_run.py`) | A run whose shell wrote no dump fails | Driver test |
| B-11 | The solve test's driver (12.9, item 1) | A chrome-lane check plays in the window its script names | Driver test |
| B-13 | The solve test's driver | LV1's locate answer needs the place on screen | Driver test |
| B-14 | E12 | The star cycle is read from the screen's own cells: the Core cell is the star's four twists, the fill's row is around it, and the commit follows the check with the same draft | Driver tests; Look Lab check |
| B-18 | The solve test's driver | The played script keeps its name where every twist is played | Driver test |

Not built, with the reason:

- B-1 (the sealed list in the driver's reach) is answered by the integrator: the list is read only by the driver,
  and no folder or dump an agent sees holds the list or a defect's id. One residual is on record: a hard kill
  between planting and the unit's clean-up leaves the planted copy of the data beside the unit's folder, outside
  what an agent reads.
- B-14's residual: keys or clicks after the last dump before the commit that change the draft and keep its twist
  count are not seen. The read of the fix added two cases that failed a whole cycle, and both now pass: a dump taken
  while another panel covers the draft line is passed over, and a typed word that the commit row's id begins with is
  taken as the commit's, as the finder runs an abbreviated row. What the draft was under the panel, and which row an
  abbreviation shared by several ids ran, join what the rule does not see.
- The capture of this branch failed the log comparison's window script at step 16, and no code was at fault. The
  frame has one notice line, the sample session's ten-second task says its end there, and in that run it fell after
  the step's own line; in main's capture it fell 0.4 s before it. The D expectations now pass one step of a run over
  where the frame reads the task's end (`said_problems` in `d03_d.py`); a second such step is still a problem. The
  A, B and C expectations read the same line and can meet the same race. A dump that records what the frame said
  since the dump before would settle it for every script, and is not built.
- B-9: a write or a rename that raises takes its part file away again. Withholding every raw file of a run that
  holds a rooted path is not built: `godot.log` and the run's session folder were not checked on a green Windows
  unit, and a path there would withhold a file in every unit.
- B-5 failed every reference unit of this branch's first cloud rehearsal (8 December 2026) with exit 1. Its rule
  read any rooted name of two names or more as a path. The sample references name a place in a document by its JSON
  pointer (`composed-s18c.json #/steps/0,/steps/1`), the Research panel shows them, and so every dump of the product
  held one. The cause was read from the dumps that main's green rehearsal printed, replayed through the driver. The
  rule now reads a drive path, a network path, or a path under one of a POSIX machine's own first folders (`/home`,
  `/Users`, `/tmp` and nine more); a POSIX path under any other folder is not seen, and the product plays on Windows
  in 1.0. The record names the field that held the path, never the path. The product's error log
  (`ErrorLog.cs`) keeps the wider rule, so it would shorten a JSON pointer in an error's line; that is not changed
  and not checked on a screen.
- The reference gate's line for a failed unit now carries the driver's first reason (`Get-ReferenceReason` in
  `run.ps1`): the first problem of a unit that played and failed, or else the driver's last line, with a drive path
  written as `<path>`. PowerShell does not run here, so only the script's text is pinned; the Windows fast tier
  parses it and the cloud rehearsal runs it.
- B-15, B-16 and B-17 are minors and are deferred.
- A-1, A-3, A-5, A-6 and A-10 are answered in ADR-D03's words, with a K2 hook where the canvas cannot do more.
- A-11, A-12, A-15 and A-21 are the owner's: ADR-D03's section 6 and section 10 record each with a proposed reading.

The shell changes (B-4 to B-8 and the read's minor) are compiled here and pinned by source tests. No runner has
played the shell with them.

### 12.11 The outside review's UI and text check

The Gemini review of 8 December 2026 (one round, review only) read the frames of main's window capture of that day
for the look (findings U-1 to U-32) and for the words (T-1 to T-27). The integrator sorted them into four groups:
capture timing to confirm, fixes for D03, items for K2's art and refinement step, and one question for the owner.
Each was looked up in the frames and in the code before it was answered. The fixes are one pull request.

Capture timing, confirmed from the frames: U-1 (the smoke scene's sixth frame has an unpainted window) is a frame
taken before the window's first paint, and U-2 (the import scene's last frame has no window) is a frame taken after
the script ended and the window closed. Neither is a product defect. The capture lane could drop a scene's frames
before the first paint and after the exit; that lane is not this build's to change.

| Finding | What changed | Held by |
| --- | --- | --- |
| U-4, U-7, U-10, U-15, U-16, U-21 | One cause. Every part that does not fit already scrolls (a dock's panel, the strip's column, a pane's list), but no scroll bar was drawn: the engine takes a bar's width from its track's margins, and the theme's track had none, so each bar had no width. The track now keeps `scrollbar.width` and stays undrawn; the grabber shows | Look Lab check (`AScrollBarHasItsWidth`); source pin |
| U-3 | Read-only text (a script or a log in its pane) is drawn in the text colour. A text box's read-only colour was not set, so the engine's half-clear grey was drawn. A document's text also wraps in its pane | Look Lab check; source pins |
| U-5 | A notebook cell's lines wrap in the dock's width | Source pin |
| U-6 | A setup row's line ("1  len 2  c517.3+ c292.0+") wraps on its own line with Fill and Alone under it. Beside the two buttons it was cut to "1  len …" | Look Lab check; source pin |
| U-8 | The history view's lines are drawn. They were made clipped and then set to wrap, and the engine gives such a label a height of one pixel | Look Lab check; a source scan of the shared UI for the pair |
| U-9, U-19, T-19 | A layout that names the history view after it closed opens it again, bound to the selection. A pane that a layout names and nothing holds reads "History view is not open: close this tab, or open it again" under its title; it read "Pane not available" under the raw id `history.view` | Look Lab check; source pins |
| U-11 | The top bar's chips ("no core", "sample", "D02 · …", the binding chip) read their colour role again when the frame is rebuilt or recoloured. They are made once and kept the colours of the theme they were made under | Look Lab check on the lab's chip; source pin for the shell's four |
| U-12, T-18 | "the timer is already running" (and "already paused") leaves the notice line when the timer's state changes | Console test; `d03_b.py` |
| U-13, T-10 | "Applied the layout Stacked" leaves the notice line when a layout step is taken back or again. Any other notice stays: only the applied layout's line is withdrawn | Look Lab check; `d03_c.py` step 10 |
| U-14, T-21, U-32 | The script player lays the frame out after its own step, so a frame no longer pairs a step's notice with the layout before it. A key or a click by hand was laid out in the same frame already | Source pin (the shell is not run here) |
| T-2 | The rail's head reads "Orbits · one admissible order · demo data"; the sentence it shortened is its tooltip | Source pin |
| T-3 | The setup slot shows the coverage in short, with the caps left out by the buffer each moves: "Guarded alphabet: 3 of 6 caps · excluded c217, c442 (A), c367 (B) · bound 3 · 126 of 126 tried · order: length, then menu order (demo data)". The whole sentence is its tooltip; a dump holds no tooltip, so the excluded caps stay on the line | Console test; `d02_run.py` |
| T-4, U-25 | The document rows' reasons name no milestone and no clause: "the document services are not in this build yet", and the like for the import, a log's stored layout and the replay of two logs. The D02 chip's tooltip names no ADR | `d03_d.py`; driver tests |
| T-5 | The three sample sentences of the log view and the history view end without "(K2)" | `d03_d.py`; console test |
| T-24, U-31 | A tool's declaration names its class in words: "Boundary class: named-target setup search" (it read `setup_search_named_target`) | Console test; `d02_run.py` |
| T-7 | The strip's change notice counts roles: "5 roles unset, 1 changed" (it said "cells") | Console test |
| T-8 | Jump to orbit with an argument: "run it with no argument, then type the orbit's two digits" | `d03_a.py`; driver test |
| T-9 | A comparison reads "equal" or "different" (it read "differ"); ADR-D03.42's words follow | `d03_b.py`, `d03_d.py`; console test |
| T-11 | Try shows the fixture's task on a line of its own over the views, which wraps and has a Close; the top bar cut it mid-word. The line is not shown in the Learn workspace, where the card shows the task | Look Lab check |

The window scripts' expectations that changed with these words: `d03_a.py` (the jump's reason), `d03_b.py` (the
steps at which the timer's refusal shows, and the comparison's word), `d03_c.py` (step 10 no longer says the
applied layout), `d03_d.py` (the document rows' reasons, the two sample sentences, the comparison's words) and
`d02_run.py` (the setup slot's declaration and coverage lines).

Not changed, with the reason:

- T-1 (the cap hint's 15 words): accepted ADR-D02.12 quotes the hint word for word, after the owner's report of
  26 November 2026. It goes on the D03-exit card.
- T-6 ("fails within on one instance", and the raw code `KN6:evidence.certificate_rejected`): "fails within" is
  ADR-D02.46's template, "on one instance" is the frozen archive's scope phrase, and the same clause asks for the
  record's code. It goes on the D03-exit card with two readings: the archive's phrase without "on", or the template
  without "within".
- T-27 ("F1 ›" in one hint and "Space ›" in another): by design. A hint names the key that opens the palette where
  it is shown: Space in sample mode, F1 outside it.
- U-28 (the chip reads "D02 · wj-ia-300" in some runs and "D02 · no state" in others): by design. The chip names
  the D02 sample state a run was started on, and the base puzzle's scripts start on none. The chip is a development
  chip; whether the product shows it is K2's.
- U-7 in part: in the Analyse layout at the capture's size the strip's column is still taller than the pair. It
  scrolls, and its bar now shows.
- The inspection frames over 50 words (the layout change's ninth frame, the import's twelfth, the log comparison's
  fourteenth, the log layout's ninth and seventeenth): no free sentence fills them. They hold a research record's
  fields (ADR-D02.46), the comparison's line for each orbit (ADR-D03.42), the log view's line for each orbit and a
  sample-data sentence. Whether rows of data count goes to the owner with the question below.
- Project words that stay: the Research rows that name CR-17 and ADR-D02.4 in a refusal, and the declaration
  refusals that name a field in its code spelling (no shipped tool shows one). They are K2's with the wording items.

For K2's art and refinement step, recorded only: U-17 (the footer wraps), U-18 (the rail's icons overlap when it
is narrowed), U-20 (an empty script panel slot has no label), U-22 and U-26 (single-letter rails and buttons), U-23
(macro rows show only "M"), U-24 (an unlabelled dashed square), U-29 (dock headers in capitals), U-30 (notices
start in lower case), and the wording items T-12 to T-17, T-20, T-22, T-23, T-25 and T-26.

For the D03-exit card, the owner's: whether the persistent hint lines, the sample-data footers and rows of data
count under the 20-word budget of a solving frame and the 50 of an opened inspection; T-1; T-6.

Deferred minors, from the reads of the Codex fixes: the driver's rooted-path rule misses `/run`, `/app`, `/work`,
`/workspace`, `/Applications` and a Git-Bash drive folder, and a `file:` URL; a dump key chosen by a user would be
named in the record's place; `Get-ReferenceReason` in `run.ps1` scrubs a drive path only up to its first space;
`ErrorLog.cs` shortens a JSON pointer in an error's line; scanning every raw file of a run for a rooted path waits
for a green unit's `godot.log` and session folder; the driver's `nearby` reads a half-written file; and A-2's
`HomeNotExact` is set only in the sample.

The shell's changes are compiled here and pinned by source tests, and Look Lab's lanes play the shared UI. No
runner has played the shell with them: the window capture of the scenes they touch is the integrator's to run.
