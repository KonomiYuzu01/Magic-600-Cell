# ADR-D03 plan: a full A1 to A4 for the complete canvas and UI/UX

Status: plan of 6 December 2026, written by the ADR-D03 plan session for the integrator. **It is a plan: it accepts
nothing, freezes nothing and starts nothing.** Each step after A1 starts on the integrator's go, within the owner's
recorded decisions, and the owner may overrule any selection here. A1, the gap list, is written with this plan:
[adr-d03-a1-gap-list.md](adr-d03-a1-gap-list.md).

A1 is public, unlike ADR-D02's A1 to A3, which stayed private under `work/adr-d02/` on the owner's machine: D03's A1
reads only public inputs (the frozen ADR text, public hand-overs, owner decisions and the shell's source). A2 to A4 read
private inputs and stay private under `work/adr-d03/` in the main checkout, as D02's did.

Inputs:
- The owner decisions on ADR-D03:
  - [evening decisions of 22 November 2026](../../wiki/decisions/owner-decisions-2026-11-22-adr-line-evening.md),
    items 2 (point 12 moves to ADR-D03), 3 (the complete canvas and UI/UX on sample data) and 4 (the learning-curve
    solve test);
  - [order to release](../../wiki/decisions/owner-decisions-2026-11-26-release-order.md), decision 3 (a full A1 to A4;
    finished only after the reduced run) and "Superseded in part" (the full run becomes two: stage 2's constructive
    run in K2 and stage 3's acceptance run);
  - [ADR-D02 A4](../../wiki/decisions/owner-decisions-2026-11-26-adr-d02-a4.md), section 4 (Track B's bar);
  - [ADR-D02 build](../../wiki/decisions/owner-decisions-2026-11-26-adr-d02-build.md), sections 14 and 15 (ADR-D01 as
    the base of D02's build, which moved much of D03's sample-data canvas into D02; one shared UI library and reuse
    first);
  - [log flow](../../wiki/decisions/owner-decisions-2026-11-26-log-flow.md) (ADR-D03 builds the document tabs on sample
    data);
  - [D02 freeze](../../wiki/decisions/owner-decisions-2026-12-01-d02-freeze.md) (J0's reach half joins D03's
    solver-agent list);
  - [design and art path](../../wiki/decisions/owner-decisions-2026-11-22-design-art-path.md) (stage 2's usable
    framework, the four freeze rounds, no API on the design and art line) and
    [A7 freeze](../../wiki/decisions/owner-decisions-2026-11-23-a7-freeze.md);
  - [sprint](../../wiki/decisions/owner-decisions-2026-11-30-sprint.md) (review, Codex, Gemini and GCP rules).
- The frozen design system: ADR-D01 revisions 3a to 6 in `docs/architecture/1.0/design/adr/`
  ([README](../../architecture/1.0/design/adr/README.md)), and
  [ADR-D02](../../architecture/1.0/design/adr/ADR-D02-jumble-research.md). Cited, never edited.
- Hand-overs to D03: [art hooks](adr-d02-art-hooks.md), [solver-agent list](adr-d03-solver-agent-list.md),
  [art-capacity probe](art-capacity-probe.md), [level-game learning sequence](level-game-learning-sequence.md) and
  [reduced Taste Lab plan](taste-lab-reduced-plan.md).
- The templates: [ADR-D02 plan](adr-d02-plan.md) and [ADR-D02 build framework](adr-d02-build-framework.md).
- The product shell as built: `renderer/shell/` with what it mounts from the shared library
  (`tools/looklab/app/Chrome/`, `tools/looklab/data/design/`, and in sample mode
  `tools/looklab/app/Live/SampleMount.cs`).

Evidence kind: design records from source and documents only. Nothing here is Windows, DirectX, input, performance or
human evidence. This plan was written in a Linux cloud session; it ran no product window.

## 1. What ADR-D03 decides

ADR-D03 builds the complete canvas and UI/UX in the product shell, on sample data, without the backend or servers. Its
frame is ADR-D01's, frozen at A7, and ADR-D02's surfaces, frozen with D02's build on 1 December 2026. So ADR-D03 adds
no host rule and edits no frozen text. It decides what the frozen frame leaves open (arrangements, defaults, placements
and the words within the budgets), builds what is not yet in the product, and proves the result with the learning-curve
solve test.

| Row | What | Source | Settled; not reopened | Open in ADR-D03 |
| --- | --- | --- | --- | --- |
| D3-1 | The complete canvas and UI/UX in the product shell on sample data | Evening decisions, item 3 | No backend or servers; K2's greybox stage is unchanged and wires the rows | Everything ADR-D01 requires that the shell does not yet carry (A1) |
| D3-2 | The base already in the product | D02 build decision, section 14 | D02 carried ADR-D01 revision 6 on sample data as its base; one shared UI library; reuse first (section 15) | Finishing, fixing and integrating what D02's base left: Look-Lab-only, partial, broken and unbuilt items |
| D3-3 | Document tabs on sample data | ADR-D01.84 (`ADR-D01-rev5-documents.md:70-78`); log flow decision | The tab form of revision 5 and revision 6's R-3 and lamp rules | Arrangement and defaults only |
| D3-4 | The placeholder instruments placed on the canvas | Art hooks, section 1 | Their values and the placeholder contract (`D02InstrumentPlaceholders`) | Where each group is placed; the drawing is the art line's |
| D3-5 | The learning surfaces the solve test discloses | Level-game sequence, sections 2, 6 and 8 | The rules R1 to R6 and the human-solve boundary; B-1's reading (owner, 1 December 2026) | The Learn ladder's form and the new slot names, which the owner accepts at K2's card |
| D3-6 | Point 12 of A5's stage 10 | Evening decisions, item 2 | Moved to ADR-D03 | Its content is not in the public record (A1 row D03-G-01) |
| D3-7 | Acceptance: the learning-curve solve test, reduced run inside D03 | Evening decisions, item 4; order to release, decision 3 | Agents play solvers; no human sessions; validity rests on planted UX defects; agreement between agents is never a pass criterion; UX sign-off stays the owner's | The profiles, the defects, the scoring rubric and the reduced run's scope (section 7) |
| D3-8 | Track B, the base puzzle | ADR-D02 A4 decision, section 4 | Upper bound of 3,000 hours of real time for a true expert's full solve without jumbling, real time including waits and overhead | How the reduced run estimates it, and how the K2 and stage 3 runs measure it |
| D3-9 | J0's reach half of ADR-D02's Track J | D02 freeze decision; solver-agent list | The driver, its caps and its pass lines | Only the run, inside D03's solver-agent run |

Out of scope:
- the backend wiring, the engine and server rows, and D02's open findings, which went to K2;
- colour values, materials, icons, glyph drawings, sound and signature moments: freeze rounds 3 and 4 in K2's art line;
- Nexus cards (K2), the promotion line and the language product (LP6);
- any edit to ADR-D01's or ADR-D02's frozen text, and any new aid. A conflict found against frozen text is recorded for
  the owner, never patched (A1, section "Conflicts").

## 2. What may start and what waits

| Work | State | Waits for |
| --- | --- | --- |
| A1, the gap list | Done with this plan | |
| A2, the precedents | Ready to run | The owner's private tool analyses in the main checkout (section 4) |
| A3, the design-table rounds | Packets can be drafted from A1 now | A2's precedents, before round 1 runs |
| A4, the owner's pick page | | A3 |
| The ADR text, its read and Fable's build framework | | A4 |
| The ADR-D03 build | | The framework and the integrator's go |
| The reduced solve-test run and J0's reach half | | The build; J0's reach half may run earlier (section 7.5) |
| The decision page | | The reduced run |
| LP6 | Runs in parallel | K2 starts only when ADR-D03 and LP6 are both done |

Rules for A1 to A4:
- **No paid API.** The design and art line uses no API until the owner says so (22 November 2026). A1 to A3 and the
  reduced run use the subscription: the integrator and Claude subagents. No Codex and no Gemini.
- **No owner rating data goes to a subagent or a model:** Taste Lab exports, ratings, picks and cards, and
  `work/adr-line/a4/`. A Taste Lab candidate is cited by ID only. Comparisons that need the owner's taste go to A4.
- **Files.** A1 is this plan's companion page. A2 to A4 write only under `work/adr-d03/` in the main checkout,
  git-ignored. At the end of each step, one status line is added to this plan.
- **Owner time.** Questions reach the owner once per milestone, on one card with the recommended option first.

## 3. A1: the gap list

Done: [adr-d03-a1-gap-list.md](adr-d03-a1-gap-list.md).

Method:
1. Every item of ADR-D01 revisions 3a to 6 that asks for something visible or operable, with each later amendment
   applied, and every hand-over to D03 (sections 1 and 2 of the inputs).
2. For each, its current state in the product shell and what the shell mounts: `real` (the shell's own session),
   `sample` (sample mode), `partial`, `looklab-only`, `none`, `broken`, `k2-row` (present, waiting for a row K2 wires)
   or `value` (a look for rounds 3 and 4), with a file reference.
3. The gap ADR-D03 must close on sample data, whether closing it needs the owner's taste (and so goes to A4), and a
   rough size: S under 2 agent hours, M 2 to 8, L over 8.
4. Conflicts between frozen texts, and between the texts and the shell, are listed and not resolved.

Acceptance:
- Every ADR-D01 item with a visible or operable consequence appears in at least one row; pure rules are listed once.
- Every row has a source clause and a file reference or the place searched.
- No row reopens a frozen item or an owner decision.

## 4. A2: reuse of the tool analyses

A2 cannot run in a cloud session: its inputs are the owner's private records, and copying them out of the owner's
machine would be an upload. It runs in the main checkout as soon as the files below are in place.

What the owner provides (in the main checkout, as they already are):
- `work/adr-line/out/a1/`: ADR-D01's collection of 48 professional tools;
- `work/adr-line/out/a2/`: the reverse-engineering records;
- `work/adr-line/out/a3/`: the pairing records;
- `work/d03-inputs/`: the J0 reach inputs (`work/d03-inputs/j0-reach/`, used by section 7.5, not by A2).

Not read: the A4 figure folder (a4-figs), `work/adr-line/a4/` and anything from Taste Lab, which hold the owner's picks. The class rule of
ADR-D01's evidence section holds: source and public reference only.

Which A1 rows need precedents: every row that is open and marked `taste: yes`, or whose gap is a layout, an
arrangement, a default or an interaction pattern the frozen text leaves open. Rows that are pure porting of a frozen
form (`gap: port`), K2 rows and value rows need none. The gap list marks each row that needs precedents with `A2+T<n>` in its
`Next` column: 20 rows (D03-P-12, P-25, P-32, F-03, F-07, F-11, F-12, F-16, C-01, C-03, C-07, C-10, C-14, S-01, S-05,
S-17, E-08, E-21, L-03 and L-10). The patterns to look for:
- dock and layout models with named presets, layout undo and refused drops (D01.36 to D01.38);
- linked views with an unlinkable camera, a binding chip and an A/B wipe (D01.41, D01.42);
- inspector tiers, numeric fields with a value ladder, pinned cards (D01.22 to D01.24);
- command palettes, scoped keys, held quasi-modes, radial menus and a drawn key map (D01.18 to D01.21, D01.74);
- bottom panels with Problems, Console and Tasks; diagnostics in an editor; quick fixes (D01.25 to D01.28, D01.57);
- document tabs with dirty marks, a signature, an overflow list and split compare (D01.79 to D01.83);
- a quiet status rail of many items with lengths and locks (D01.64) and a relationship strip (D01.62);
- in-product learning ladders, help cards at the cursor and disclosure of keys (D01.73, level-game sequence);
- the component gallery and density tables (D01.33, D01.45).

What A2 does with each kind of record:
- **A1 tool collection:** for each row, name up to three tools that solve the same problem, with the feature's name and
  where it lives in the tool, from the record. No new collection and no web search.
- **A2 reverse-engineering records:** where a record describes the mechanism (states, keys, order of events), quote the
  mechanism in one or two lines and say what of it fits the frozen frame and what would break it (the human-solve
  boundary, the commit rules, outcome-neutral motion).
- **A3 pairing records:** where a record already pairs a tool pattern with an ADR-D01 item, reuse the pairing and cite
  it; do not redo the pairing.
- A row with nothing found reads "none found". Precedents are never invented; a precedent that is not in the records is
  not cited.

Output: `work/adr-d03/a2-precedents.md`, one block per row that needs precedents.

Acceptance:
- Every row marked for A2 has precedents or "none found".
- Every source is a public reference or the owner's own record; nothing from a third-party tool is committed.

Size: about 0.5 agent day, as D02's.

## 5. A3: the design-table rounds

"Full" means the complete materials and the full protocol of the
[design table](design-table/README.md), where D02 had one lean round of three packets (later allowed up to three
rounds). The changes:

| | D02 | D03 |
| --- | --- | --- |
| Rounds | One round, everyone at once (three ran on the owner's allowance) | Two rounds per topic: round 1 in parallel, round 2 cross-examination by card ID; a third only on new evidence |
| Packets | Three topics | Five topics (below) |
| Materials | A1 rows, A2 precedents, the limits | Those, plus the as-built shell for each row (source references and, when run in the main checkout, text dumps of the sample-mode screens from `renderer/shell/d02_run.py`), the hand-overs, the level-game sequence, the art-capacity probe's layout findings and D02's carried findings that touch shared surfaces |
| Card limits | none set | Round 1: at most six cards per role; round 2: at most four, each answering others by ID |

Who: the four roles as subscription subagents, `front-end-designer`, `interaction-artist`, `mathematician` and
`engineer-advisor`. The integrator carries the exchange and settles each topic in the protocol's order: the filter
(contract, protection, the human-solve boundary, the renderer gate, data safety, owner requirements), then a
demonstrated engineering failure, then the core workflow, legibility, cost and notation.

The five topics, with A1's row groups:
1. **T1 Frame and layouts:** the window, docks, the centre pane group, the four layouts, focus mode, maximise, density,
   labels, settings search and the D2 states (A1 rows marked T1).
2. **T2 Canvas:** linked Global and Local, free views, the binding chip, the A/B wipe, camera links, the instruments'
   placement, anchors and markers, focus layers, blocks in the views (rows marked T2).
3. **T3 Solving surface:** the strip, the rail, the draft line and commit bar, the Library, the tools, the setup slot,
   the top-bar cells, direct twists, pinned cards and the completion moment (rows marked T3), with Track B's
   method (D03-T-04) and the glance test (D03-T-05).
4. **T4 Documents, editor and diagnostics:** the tabs, the editor pane, the console, the bottom panel, the command bar
   (rows marked T4).
5. **T5 Learning and input:** the Learn layout's ladder, the help card, the key map and its disclosure, the palette,
   radial menus, the practice copy and rewards' slots (rows marked T5).

Each packet holds its A1 rows and A2 precedents and these limits:
- ADR-D01's frozen frame: framework items, slot names and the frozen document forms; the inspector tiers; the D2 states;
  `numeral.undefined`; outcome-neutral motion (J-9); the six cuts (ADR-D01.78);
- ADR-D02's frozen surfaces, which D03 hosts and does not reopen;
- the human-solve boundary and the 17 October exception;
- the text budgets of about 20, 50 and 80 words per screen by context;
- one G4-checked sticker palette per family, and the look-cost envelope of the PHS.52 revision;
- no value work: colours, glyph drawings, motion curves and sound go to rounds 3 and 4.

What each role adds:
- **Front-end designer:** arrangements and defaults from the core orbit-first workflow
  ([solving workflow](solving-workflow.md)) and the learning path.
- **Interaction artist:** legibility, state roles with shape cues and placement of the instruments; no values.
- **Engineer advisor:** cost against the renderer gate and the envelope, and reuse: which shared-library part each
  option uses, which needs new code, and whether it needs a K2 row.
- **Mathematician:** terms (`docs/progress/1.0/glossary/build.py --check`) and the truth of each encoding to the
  600-cell; and for section 7, a check of Track B's estimation method.

How options and recommendations are given: two or three options per open question, recommended first, each with a cost
note, a reuse note and the mathematician's check, and each marked `owner: taste` or `integrator`. Questions the frozen
text or a recorded decision settles are closed by the integrator with the citation, not sent to the owner.

What goes to A4: every option marked `owner: taste`; the solve-test choices of section 7 that are the owner's (the
profiles, the defect count and authors, the scoring rubric, Track B's method); and any conflict with frozen text.

Output: `work/adr-d03/a3-round/`: the packets, each role's cards per round, and the outcome per topic.

Acceptance:
- Every A1 row whose `Next` column names a topic has two or three options with a recommendation, a cost note and a
  mathematician's check.
- No option reopens a frozen item or breaks the human-solve boundary.
- Each surface the solve test needs (section 7.6) is in a packet.

Size: about 2.5 agent days (five topics, two rounds each), against D02's 1.5 for one round of three.

## 6. A4: the owner's pick page

One card through the workbench (`tools/workbench/ask.py`), with the recommended option first, as D02's A4. It carries:
- the taste questions from A3, grouped by topic;
- the solve test's owner choices (section 7);
- point 12's content, if the owner has not given it by then (A1 row D03-G-01);
- the conflicts A1 recorded, as proposals only;
- the data each pick needs, made offline from public sources (layout drawings from the shell's own sample-mode dumps,
  word counts per screen, counts of rows per surface).

The answers are recorded in a decision page. Owner time: about 45 to 60 minutes.

## 7. The acceptance benchmark: the learning-curve solve test

The owner's decision: agents play solvers at different points of the learning curve, really solve and score
convenience and experience; there are no human sessions; validity rests on planted UX defects; a reduced run happens
inside ADR-D03 before its decision page; the full run becomes stage 2's constructive run (in K2) and stage 3's
acceptance run. The solve-test plan that the owner adopted on 23 November 2026 is cited in public only for Track J; the
plan itself is not in the repository. This section restates what the public record holds and proposes the rest; the
proposals go to A4.

### 7.1 Tracks

- **Track B, the base puzzle (600-cell-Full, Jumble off).** Profiles Newcomer to Expert solve level fixtures on the
  learning ladder, and the Expert profile produces the key number: an estimated full solve time, judged against the
  owner's bar of at most 3,000 hours of real time, waits and session overhead included. In the reduced run the estimate
  is built from measured per-operation costs on the shell (keystrokes, palette searches, previews, commits, recoveries
  per stage) multiplied by the stage counts of the orbit-first workflow, and is labelled an estimate on sample data. The
  K2 constructive run and the stage 3 run measure it on the real backend. The method is checked by the mathematician
  in A3 and picked by the owner at A4.
- **Track J's reach half (J0).** ADR-D02's J0 driver run (section 7.5).
- Track J's other bars (J1 to J4) stay ADR-D02's: J2 to J4 run after K2's greybox, as ADR-D02's section 14 says.

### 7.2 Profiles

The level-game sequence (section 8) proposes six profiles pinned to level exits, and says ADR-D03's A1 decides them.
A1 adopts the proposal as the plan's recommendation (gap-list row D03-T-02); the owner confirms it at A4.

| Profile | Has passed | In the reduced run |
| --- | --- | --- |
| Newcomer | nothing | LV0 to LV2 from the cards alone |
| Novice | LV0 to LV4 | name targets and run first drafts |
| Practitioner | LV0 to LV9 | place pieces with its own macros, on sample fixtures |
| Solver | LV0 to LV14 | finish orbits exactly, where the shell's real session carries the twists |
| Expert | all solving levels, LV12's keymap, S1 to S4 | the per-operation costs behind Track B's estimate |
| Researcher | LJ1 to LJ6, S5 to S7 | J0's reach half only; open research stays Track J's |

Each agent's brief holds only the cards and glossary terms of the levels it has passed, and never the source, the
defect list, other runs or the samples.

### 7.3 Planted UX defects

The template is D02's J0 find half (`adr-d02-build-framework.md`, section 7):
- at least 24 defects, about four per profile's disclosed surfaces, behind one fault switch in the product build
  (proposed `M600_D03_FAULT`), half written by the integrator and half by Fable, sealed at a checkpoint before any
  agent runs;
- kinds: a missing or wrong state, an unreachable command, a key that changes meaning silently, a word over budget, a
  pattern that reads by colour alone, a wrong default, a broken flow step and a boundary leak (a surface that suggests
  a move);
- each agent sees text dumps of the screens it reaches (as D02's run folders keep `d02-screen.jsonl`), clean and faulted runs mixed;
- bar: at least 80% of planted defects found, with false alarms counted and reported;
- isolation is enforced: the agent works where it can read only its brief and its run's dumps (D02-05's lesson,
  `adr-d02-astra-round-1.md`, "The freeze review").

### 7.4 Scores

Convenience and experience are scored per profile on a rubric fixed before the run: task completion, operations per
task against the workflow's floor, recoveries, words read, keys learned and the agent's free comments. Scores are
synthetic and are never a pass criterion by agreement; the gates are the defect catch rate, completion of the fixtures
each profile can reach, J0's reach half and a boundary count of zero. UX sign-off stays the owner's.

### 7.5 J0's reach half

As [the solver-agent list](adr-d03-solver-agent-list.md) says, with no change: 30 names drawn by the integrator, one
key script written by an isolated agent, one revision, a cap of 2 scripts, 12 dumps, 90 minutes and about 2,000 words,
and the driver `renderer/shell/track_j.py --reach`, which calls no model. It needs `work/d03-inputs/j0-reach/` and the
owner's Windows machine for one product window of about 40 seconds. It runs against D02's frozen build, so it can run
before D03's build; the plan runs it with the reduced run to share the sitting.

### 7.6 Surfaces the benchmark needs

A3 checks that each is in a packet and the build carries it: the Learn ladder with "Try" and the practice copy;
keyboard reach for every command through the palette; the key map with disclosure; the level fixtures loaded in the
practice copy; text dumps of every surface a profile reaches; the fault switch; and a boundary ledger.

### 7.7 The reduced run, re-runs and cost

- **When:** after D03's build, on sample data and the shell's real session where it has one, on the owner's machine.
- **Unit:** one profile on one level fixture. Each unit is a step script written by the agent and played by a driver
  with no model calls (the J0 pattern), so a unit re-runs without re-briefing. A failed unit gets one revision; a third
  attempt is refused.
- **Cost:** subscription only. Per unit about 15,000 to 30,000 tokens (a brief of one to three cards, two or three
  dumps, one script and one revision). The reduced run has about 30 units (six profiles, three to eight fixtures each)
  plus the defect-finding reads, so about 0.6 to 1.2 million tokens in all, and about 4 to 6 hours of runner time.
- **Not proven by the reduced run:** facts from the engine where only samples exist, Track B's real-time bar, J1 to J4,
  human evidence, performance and real keyboards. These belong to K2's runs and stage 3.

## 8. After A4

1. **The ADR text.** ADR-D03 in `docs/architecture/1.0/design/adr/`, written from A4's answers, with its framework
   items and slot names proposed for freeze round 2 with K2. One read by a fresh Claude subagent. Under the sprint
   rules, Codex Astra reviews it only as large content, once, if the integrator or the owner calls it.
2. **Fable's build framework,** as for D02: steps, checkpoints, the fault switch's defects (Fable's sealed half), the
   reduced run's driver and the gate sitting. The owner settled on 25 November 2026 that Fable writes the framework and
   Opus builds, on the subscription.
3. **The build.** Opus builds one step per commit in the product shell and the shared library, reuse first, with the
   per-step checks of D02's framework (`tests/test_renderer_shell.py`, `tools/looklab/check.py`, `build_product.py`).
   Critical-path code (`renderer/*`) gets one read by a fresh smaller Claude subagent before its pull request merges.
   One gate sitting on the owner's machine: the renderer gate with the full chrome and the preview view and A/B wipe.
4. **The reduced run** (section 7), with J0's reach half.
5. **The decision page.** The owner reads the run's report and decides; ADR-D03 is finished only then.

## 9. Estimates

These bind nothing. Per the order to release (decision 9), schedules come from measured pace: D02 went from its plan
(23 November) through A1 to A4 (24 to 26 November) to its freeze (1 December) in about eight calendar days.

| Step | Agent days | Owner time |
| --- | --- | --- |
| A1, the gap list | done | none |
| A2, the precedents | about 0.5 | about 10 minutes to confirm the files are in place |
| A3, five topics, two rounds | about 2.5 | none |
| A4, the pick page | about 0.5 | about 45 to 60 minutes |
| The ADR text and its read | about 0.5 | none |
| Fable's build framework | about 0.5 | none |
| The build | about 10 to 15 (118 rows; about 420 agent hours at size midpoints, an upper bound) | one gate sitting, about 30 minutes attended |
| The reduced run and J0's reach half | about 1 | about 30 minutes to start and close the sittings |
| The decision page | | about 15 minutes |

At D02's measured pace (about 210 estimated agent hours built in about five calendar days on parallel tracks), A2 to
A4 take about three to four calendar days and the build about six to ten, so ADR-D03 could finish about twelve to
fifteen days after A2 starts. That ends after the release target of 20 December 2026 before K2 has started; the gap
list's conflict 10 records the tension for the owner. Two levers that do not cut scope: start the build's rows marked
`build` (82, on frozen forms with no design question) beside A2 and A3 instead of after A4, and order first what the
reduced run needs (gap list, "Totals").
