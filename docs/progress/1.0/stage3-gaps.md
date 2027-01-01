# Stage 3: what the catalogue and the journeys do not reach

The gap reader's page (S3-04 of [stage3-packages.md](stage3-packages.md)), 31 December 2026. The reader did not write the journeys. Everything here is
a proposal: the integrator enters reasons in the ledger, and what is marked "owner" is the owner's to decide. No written proposal for the 35 items was
found in the tree, so each row below is a first one.

## 1. The items that nothing names

`python -B tools/stage3/build_scenarios.py --gaps` named 35 of 411 items before this read and names 38 after it. D03-P-09 has a journey now (J-060). Four
items lost the only journey that named them, because that journey used things the program does not have.

"Reason" means: a candidate for the ledger's list `without_check`. "Replaced" names the later decision; "revision 7" is
[ADR-D01-rev7-owner-picks.md](../../architecture/1.0/design/adr/ADR-D01-rev7-owner-picks.md).

| Item | What it says, in short | Proposal |
| --- | --- | --- |
| ADR-D01.34 | An embedded web frame only where Godot's controls are not enough | Reason: a condition for the builders; nothing of the kind is in the tree. A one-line test is still cheap: the package's file list holds no web runtime |
| ADR-D01.53 | Command icons: one set for each family, told apart by shape alone, a simple form below 20 px (revision 7) | Needs a test after the art round: every command that shows an icon has one in each family, and no two shapes are alike in one ink at 20 px. Reading them is a hand part of S3-17 |
| ADR-D01.54 | Glyphs for content after a legibility test at 16 px; until then icons with labels | Needs the 16 px test, a hand part of S3-17. Until it passes, a test that content rows carry a label |
| ADR-D01.63 | Next: a bookmarked piece with keys to set, clear and activate it | The three rows `target.next.*` and the reading are built (P4-H: `rust/c600-command/src/layer/next.rs`, `tests/plan.rs`). To be built in the round of the ADR changes: the mark on the strip and the keys in P5, the sign on the rail in P4. Revision 7 says what activating it keeps. "Follow piece" is another function. Then needs a journey: set, switch the orbit, activate, one step back |
| D03-S-04 | The same bookmark: its mark, its glyph on the rail, its keys | As ADR-D01.63 |
| ADR-D02.51, D02-ITEM-51 | The researcher agent works only through the module; provider, model and budget need the owner's yes | Reason: says how a test run is made, not what the program does |
| ADR-D02.53, D02-ITEM-53 | Time budgets of the runner for each depth | Reason: as .51 |
| ADR-D02.54, D02-ITEM-54 | The bars J0 to J4 | Not a reason as a whole. J1 states things that a program can check: every research act by keyboard (J-063 to J-068 do not cover research) and a boundary count of zero. Needs a keyboard run through the research rows. J2 to J4 belong to a full Track J run: owner |
| ADR-D02.55, D02-ITEM-55 | The owner's target for the jumbled puzzle | Owner: whether progress is substantive is the owner's judgement by the clause itself |
| ADR-D02.56, D02-ITEM-56 | When Track J runs: reduced, then full | Owner: whether solver run 2 takes the place of the full run |
| ADR-D03.55 | Agents play solvers at points of the learning curve | Reason: the method of a test |
| ADR-D03.57 | The six profiles | Reason: the method of a test |
| ADR-D03.58 | How defects are planted and sealed | Reason: the method of a test |
| ADR-D03.59 | The reduced run did not pass its catch rate; the run on the finished build decides | Owner: the clause asks for a run on the finished build, and no package of stage 3 is that run by name |
| ADR-D03.61 | Friction with the language is recorded by layer | Reason: the method of a test |
| D03-P-05 | The main views show the committed state, a preview only as a mark | Reason: replaced by revision 7's ADR-D01.4 item 3, which J-090 checks |
| D03-P-38 | Drawing for scripts, with marks at places of the scene, roles and a way back to the line | In part. J-071 checks the drawing, its marks, the pick and that it is out of date after a turn. Marks on the puzzle (`83dd3c1e2`, layout `puzzle`) and the way from the drawing to its line (`3bc32f919`, F12) are in the program and in no journey. Still to build, in P9: the same way from a mark on the puzzle, the outline of a set, and what kind of picture a drawing is |
| D03-P-39 | Packages of other authors: digest, consent, taking it back | Not in the program, only in the lab's sample. To be built in the round of the ADR changes, since 1.0's scope is not cut (owner, 31 December 2026): P7-H2's second part, the sheet in P7, the list of consents in P11. Then J-059 comes back |
| D03-F-01 | One window with a top bar and three docks | Reason: replaced by revision 7's ADR-D01.36; J-087 checks the new form |
| D03-F-06 | The Solve layout: Library left, History right | Reason: replaced by revision 7's ADR-D01.36 |
| D03-F-10 | Layouts are undone in the layout history | Reason: replaced by revision 7's ADR-D01.14: the layout has no history |
| D03-F-14 | A compact grid, borders before shadows, no nested cards | Needs a test for the style `plain`, for which revision 7 keeps it: a walk through the tree of controls that finds a bordered panel inside another one |
| D03-S-20 | Painted surfaces, the moment of a finished orbit among them | Needs a hand part of S3-17 after the art round, and a picture in S3-18 |
| D03-E-10 | Any number of log and script tabs beside the pair | Reason: replaced by revision 7's ADR-D01.79; J-081 checks the box |
| D03-E-11 | The live solve is the first tab and is saved at exit | Reason for the tab: replaced by revision 7's ADR-D01.79. The other half is checked: J-036 and J-096 leave without a question |
| D03-E-19 | The session's tab with its live signature and the mark of a recording | Reason for the tab: replaced as D03-E-11. A recording is now a marked stretch of the history: J-076 |
| D03-V-03 | The sticker palette passes the checks for colour vision; the owner picks | Needs a test: the check run over the palette of every shipped style. The pick is the owner's |
| D03-V-04 | Icons by meaning, glyphs after a 16 px test | As ADR-D01.53 and .54 |
| D03-T-04 | An estimate of the Expert's whole solve against 3,000 hours | Owner: the method is still to be picked |
| D03-T-05 | The glance test of strip and rail | The test exists and does not name the item: `renderer/shell/glance.py` with its scripts `d03-e-glance-*`. Name it there, and make its scripts anew after the ADR round |
| D03-T-07 | The reach half of J0 | A driver exists and does not name the item: `renderer/shell/track_j.py`. Needs one run on the build under test |
| D03-T-09 | The probe of how much art the canvas can hold | Reason once the art round has landed: the frame rate of S3-15 on the real styles measures the same thing. Until then open |
| D03-G-01 | A point moved from another list; no public text says what it is | Owner |

**Four clauses are in no list at all.** Revision 7 adds ADR-D01.85 (the seats of the parts), .86 (the second window), .87 (the picture of the fourth
direction) and .88 (opening, the end of a day, handing over). The generator's `ADR_FILES` names neither revision 6 nor revision 7, so `--gaps` cannot show
them and a journey that names one is refused. J-087, J-085, J-086 and J-077 check them; add the two files, build the catalogue again, and write the four
names into these journeys.

**A name that is not found.** The scan reads window scripts called `d02_*` and `d03_*` only. `glance.py`, `track_j.py` and the tests in Rust are not read,
so an item can be checked there and still be listed.

## 2. What was missing, and the journey that has it now

| Source | What was missing | Why a user gets there | Journey |
| --- | --- | --- | --- |
| `operation.check`, ADR-D01.6 | A turn, a lock and an undo while a check runs; a second long act | Checks take seconds, and nobody waits for them | J-091 |
| `file.log.export`, `file.document.save` | The program ends in the middle of writing a file | A power cut, or Windows restarts for an update | J-092 |
| ADR-D01.14 | Undo and redo over an import, a reset and both Jumble changes | Ctrl+Z held down | J-093 |
| D03-P-04 | One lock against every way that moves pieces | Locks are what a solver relies on for days | J-094 |
| ADR-D01.9 | A preview whose state changed and then came back | A turn and its undo while the preview stands | J-095 |
| D03-P-26 | Typing in a script while the puzzle changes; Ctrl+Z with the focus here and there | Both are open side by side | J-096 |
| `file.document.save`, `session.reset` | A full disk for everything but turns | Pictures and logs fill a disk | J-097 |
| `file.log.check` | Logs of 0.4 and MPUlt, names in Chinese, a file that changes before the yes | Old logs are the first thing a user brings | J-098 |
| The importer | A folder of 0.4 while 0.4 still has it open | Both programs are on the same machine | J-099 |
| ADR-D03.12, ADR-D01.35 | The smallest window, the largest text and the keyboard alone, together | Low sight on a laptop | J-100 |
| ADR-D01.29 | Stages of the solver's own: wrong, too heavy, and in safe mode | The language invites them | J-101 |
| `session.scramble` | No journey scrambled a new solve | It is every user's first evening | J-102 |

Two were taken out: J-059 (packages of other authors: see D03-P-39) and J-030 (its steps stand in J-094).

**Still missing.** The page stops at 100 journeys, so these have no place yet:

| Source | Missing | Why a user gets there |
| --- | --- | --- |
| `file.document.save_as`, `command.find` | A name typed with an input method for Chinese; no key of the composition may turn the puzzle | Every name that is not Latin |
| ADR-D01.35 | A held turn key when the window loses the focus | Alt+Tab in the middle of a turn |
| ADR-D03.12 | The window moves to a screen with another scale | A laptop at a desk. A hand part of S3-17 fits |
| `session.resume` | The solve's folder is moved, renamed or read-only | Folders are tidied, and cloud folders lock files |
| ADR-D01.6 | The graphics device is lost while a preview stands, seen in the window | A driver update. The host's own tests have it (`renderer/bridge/host/tests/own_stage.rs`), no journey does |
| `jumble.scramble` | A scramble with Jumble on: a job of many seconds, a hidden word, one commit, one step back | The first evening with the jumbling puzzle |
| `research.runs` | The research room by the keyboard alone | J1 of ADR-D02.54 asks for it |

**By area.** Nothing more was found missing in: commit and undo, protection, macros, filters, import. Start and resume, documents, views and
layouts, Jumble, research: the rows above. Overlay and safe mode: three questions of the catalogue are open (`safe-mode-own-code`, `safe-mode-own-settings`,
`safe-mode-rest`), so J-057 names them and expects nothing. Shaders of the solver's own: J-101 is the only journey, and which control shows a stage is not
decided yet.

## 3. Does a name mean a check? Thirty items drawn

Drawn with a fixed seed (`random.seed(20261231)`, 30 of the 372 items that something named on that day). "In part" counts as no. **Sixteen of thirty are
checked as they are stated, fourteen are not.** The bar of S3-04 is three, so all named items have to be read before round 1.

| Item | Checked? | What was found |
| --- | --- | --- |
| ADR-D01.5 | in part | The lint finds colours written by hand, but no sizes, spacing or type |
| ADR-D01.6 | in part | Stop, progress in place and no dialog: J-023, J-058, J-091. Not that each panel has its five states |
| ADR-D01.8 | in part | One preview, the inverse, the commutator, a macro laid by hand. Not that a word of another author is refused in a solve |
| ADR-D01.30 | in part | The panel and its refusals. Not hot reload, the list of errors, the restart, the placeholder |
| ADR-D01.31 | no | Only J-086 named it, which holds no drawing by a script. J-071 names and checks it now |
| ADR-D01.66 | yes | J-090, and the settling lamp in `d02_run.py` |
| ADR-D01.68 | yes | `D02PortSetupTests.cs` for the rules, J-079 for laying by hand |
| ADR-D01.72 | in part | J-012 checks the claim, not its mark in the history. J-077 does now |
| ADR-D01.78 | yes | `test_d03_b.py` for the six cuts, J-077 for the sheet |
| ADR-D01.82 | in part | The saved state and the import, yes. Revision 7's third pane, no |
| ADR-D02.18 | yes | Clip, caption, second chart and its name: `D02RawTests.cs` and the script `raw` |
| ADR-D02.45 | yes | All rules but the step into the debugger |
| ADR-D03.3 | yes | A drop says its reason before it is made: `D03CTests.cs`, script `d03-c-panes` |
| ADR-D03.7 | no | The tests hold the layout history, which revision 7 takes away |
| ADR-D03.8 | in part | The line and the marks, yes. The undo key in the line falls with revision 7 |
| ADR-D03.26 | yes | No length in the dump, and the model reads no residual |
| ADR-D03.32 | yes | One line or two, the chip, the commit keys |
| ADR-D03.56 | yes | The counting; the gate itself needs a run |
| D02-ITEM-41 | yes | Every name and synonym against the clause |
| D03-P-15 | in part | J-017 has the four compositions now. Power and the marked part are named by no row |
| D03-P-21 | yes | Its window script `d03-a-history` is marked as missing in `tools/perf/d03/rows.json` |
| D03-P-28 | no | The test only keeps the sample's undo away from the real solve. J-075 names and checks it now |
| D03-P-30 | in part | A pick fills the facts; J-066 now names it for the page of a piece. Not the view's scope and the preview's values |
| D03-P-33 | yes | J-069 |
| D03-P-37 | in part | Only the panel of a missing program |
| D03-C-04 | yes | The row `camera.link` and a click on the mark |
| D03-C-06 | yes | The binding to a log's state and to a place in the history |
| D03-E-13 | yes | On the sample's files; J-036 and J-042 have the program's |
| D03-T-06 | in part | The round trip on the model's text. Not the latency and the arrows |
| D03-T-08 | yes | The shape of each dump, and one dump for each layout |

Most of the "yes" rows rest on tests of the lab's model and on sample data (`tools/looklab/tests/`, `--sample`). They prove the rule, not that the
program's window follows it on a real solve.

## 4. What could not be judged

- Clicks, targets, keys and texts of the window: they wait for the ADR round and the style ([stage3-packages.md](stage3-packages.md), section 2).
- Journeys with `needs`: they were checked against the briefs in `adr-round/`, not against code. The window packages P1 to P13 have no brief yet.
- No journey was played from start to end. The 46 `headless` ones use 76 commands. 60 of them were tried on the real host on Linux, without a window, one by
  one or in short chains. The ten research rows and `evidence.word` were only read against the source; `macro.compose`, `macro.variant.create`, `set.save`
  and `protection.position.protect` are not built yet; `app.exit` stands for the host's clean end, which was tried. The `runner` and `gpu` journeys were only
  read against the source.
- J-002 is K2's task M2 and follows its script, which undoes a layout step. Revision 7 takes that history away, so the script needs a new form.
- Ten open questions of the catalogue stand in journeys in place of an expectation: `undo-of-a-new-session` (J-001), `refusal-code` (J-002, J-031), `no-job`
  (J-023), `mode-already-set` (J-025), `retained-turns-with-jumble-on` (J-031), the three of safe mode (J-057), `preview-at-session-switch` and
  `exit-with-a-job` (J-074). Two more steps are open in a brief: whether typed text outlives a kill (J-080, P7-H1), and which act binds a run to the sentence
  of a claim (J-084, P9-H).

## 5. What the player no longer calls "as stated"

The read of the player on 31 December 2026 found that it called two kinds of unproved outcome "as stated". Both have the result `not shown` now, and planted
faults turn it red (`renderer/bridge/host/tests/stage3/planted.rs`, `tests/test_stage3_player.py`). Against the round before, 35 entries changed their
result, and no entry became "not as stated".

| Rows | Entries | From | To | Why |
| --- | --- | --- | --- | --- |
| `filter.open` | Seven contexts, all but `no_solve` | as stated | not shown | `completed(view_published)` is stated. The job's receipt names no kind, and the job gives nothing that shows one |
| `operation.phase.select`, `macro.select`, `input.destination.set`, `command.find`, `session.history`, `session.completion`, `view.open`, `view.close`, `explore.set` | `undo-none` and `slot-map-kept`, 18 in all | as stated | not shown | The only receipt is `accepted` (finding F09), so no completed action is there whose undo or slot map could be looked at |
| `session.resume` | `slot-map-kept` | as stated | not shown | As above |
| `worksheet.save`, `worksheet.load`, `grip.rebind`, `filter.apply`, `jumble.scramble`, `workspace.set` | `undo-workspace` | as stated | not shown | One undo goes a step back, and nothing that the player reads had changed: it cannot tell whether the right thing came back |
| `work.layout.set` | `undo-layout` | as stated | not shown | As above, in the history of the layout |
| `worksheet.compare` | `job` | not played | not shown | The job runs and ends before a stop can reach it |
| `recording.play` | `job` | not played | as stated | Its sample plays a step now that a stop can interrupt |

The samples of `recording.play` and `research.archive.import` were made anew on the way: the first one's only step waited for the solver, and the second one
brought in what was there already, so both showed nothing.

**An entry that is not played** can turn red now. A reason that names a code is held against the host's palette, and each other reason must stand in `left_out`
of `tools/stage3/player_findings.json`, for the entries that it is given for.

**An entry that shows nothing** turns red in the same way, unless it stands in `not_shown` of that file with its reason. So a check that was shown in one round
and is not in the next one is never only a number in the counts, and an entry of the list that shows something again has to leave it.

**Still open in the player,** to be dealt with together:

| What | What can slip through | What it takes |
| --- | --- | --- |
| A stated refusal without a code takes any code (`renderer/bridge/host/tests/stage3/judge.rs`) | A row that is refused for the wrong reason | The catalogue names the code of each refusal; the open questions `refusal-code` and `no-job-code` first |
| The watch for a hang stands inside an entry only (`worker.rs` there) | A host that hangs while a context is made, or at its end | One watch over the whole worker |
| A receipt names no completion kind, though the command layer knows it | `filter.open` cannot be judged, and no window can say what a job was | A field `kind` in the host's receipts, a change of the product |
| Six of the seven `undo-` checks above | An undo that brings back the wrong value | A read for each: the work sheets, the applied filter, the scramble, a value of the workspace, the arrangement. `grip.rebind` needs none: its check `slot-map-new` shows that one undo brings the old map back |
| No read says at which step a playback waits | A playback that stands at the wrong step | A read of the playback's state |
| A recording with a step that only reached `accepted` cannot be played on | Follows from F09 | F09's repair |
