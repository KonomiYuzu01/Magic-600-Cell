# Stage 3 as task packages

Status: a proposal for the integrator, written on 31 December 2026 beside K2. The rules of stage 3 stand in [stage3-plan.md](stage3-plan.md) and
are not repeated here; this page says who does what, with which command, and when a piece is done. **Nothing on this page has been run on Windows.**
Where a time stands, its source stands beside it.

## How to hand a package over

Give the agent section 1 and the one package. Beyond the pages that the package links, nothing else is needed: each package names its files, its
commands and the check that ends it.

| Word | Meaning here |
| --- | --- |
| `<round>` | `r1`, `r2`, `r3` or `r4` |
| `<build>` | The build identity that `product.json` of the product build carries |
| small, medium, large | One agent in one step; one agent in several steps on one branch; to be split between agents |
| headless | Needs no window and no graphics card; Linux or a cloud session will do |
| window | Opens the program's real window; nobody touches the machine meanwhile, and one program runs at a time |
| GPU | A window on a machine with a graphics card: the owner's machine |
| runner | A free GitHub-hosted Windows runner: a window, but no graphics card and no 4D picture |

## 1. What holds for every package

1. **Work only on what the package names.** Stage 3 adds no feature and no refactor. A wish goes to the integrator in one line.
2. **A branch or worktree of your own.** Only the integrator merges and edits `main`. A code change on a critical path (`rust/*`, `renderer/*`,
   `schemas/*`, `tools/agents/*` and the rest of `tools/agents/critical_paths.json`) gets one read by somebody who did not write it.
3. **A finding counts only with a reproduction:** a script that fails, or exact steps where no script can reach. Without one it is entered as
   `unconfirmed` and nobody repairs it.
4. **Say what was run.** A result names the command, the commit, the build and the exit code. A run without a graphics card proves nothing about
   Windows with DirectX, input, long sessions or speed. Evidence from the owner's machine names the graphics card.
5. **Private things stay private.** Folders under `work/` are not committed. Pictures, logs and databases of the owner's machine leave it for no
   service. The public ledger names the build, the scenario and the script, and no path. Nobody opens `work/loop-memory/`.
6. **Never on a person's session.** Every run uses a new folder and a fresh copy of made data.
7. **Output goes to a file;** read its last lines or search it.
8. **Stop and report** when the same step has failed twice for a reason that you do not understand, when a run would cost money that the package does
   not name, or when the package's stop condition holds. Report what you saw, not what you assume.

Commands are written for the repository root. `python` is the engine environment (`tools/.venv/engine/Scripts/python.exe` on Windows,
CPython 3.14.7 with NumPy 2.3.5). Blocks marked `powershell` are for Windows. A block with a loop has not been tried here, since this page was
written on Linux.

## 2. The packages in order

"After" names what must be finished first. Packages in the same step can run side by side, except that the owner's machine does one thing at a time.

| Step | Package | Where | Size | After | Fits |
| --- | --- | --- | --- | --- | --- |
| Before, beside K2 | [S3-01](#s3-01-answer-the-catalogues-open-questions) Answer the catalogue's open questions | headless | small | nothing | Integrator; the owner for the questions that change what a user sees |
| | [S3-02](#s3-02-the-faults-that-can-wait) The faults that can wait | headless, some GPU | large | the end of run 2 | Integrator lists; Claude subagents or Astra repair, one module each |
| | [S3-03](#s3-03-write-the-journeys) Write the journeys | headless | medium | nothing | One Claude subagent |
| | [S3-04](#s3-04-look-for-gaps) Look for gaps | headless | small | S3-03 | A second Claude subagent, or `gemini-4-neon` |
| | [S3-05](#s3-05-the-catalogue-player) The catalogue player | headless, then runner | large | S3-01 for the open rows only | Astra or a Claude subagent |
| | [S3-06](#s3-06-the-sharded-runner-workflow-design) The sharded runner workflow | runner | medium | nothing | Claude subagent |
| | [S3-07](#s3-07-the-owners-night-command-design) The owner's night command | headless, then runner | medium | nothing | Claude subagent or Astra |
| | [S3-08](#s3-08-the-screening-script-design) The screening script | headless | small | S3-06 for more pictures than the capture workflow's | `gpt-6.2-sol` or a Claude subagent |
| | [S3-09](#s3-09-the-batch-read) The batch read | headless, paid | medium | the end of run 2 | Claude subagent builds; the integrator starts it |
| Round 1, day 0 | [S3-10](#s3-10-fix-the-build-under-test) Fix the build under test | Windows | small | stage 2's freeze | Integrator |
| Round 1, day | [S3-11](#s3-11-the-full-headless-regression) The full headless regression | headless and runner | medium | S3-10 | Any agent; slow suites overnight |
| Round 1, night | [S3-12](#s3-12-the-window-scripts) The window scripts | GPU | medium | S3-10 | The night command; else an agent at the machine |
| | [S3-13](#s3-13-the-other-window-programs) The other window programs | GPU | small | S3-10 | as S3-12 |
| | [S3-14](#s3-14-the-reference-scripts-and-the-six-flows) The reference scripts and the six flows | GPU | medium | S3-10 | as S3-12 |
| | [S3-15](#s3-15-the-frame-rate-quick-look-and-gate-rows) The frame rate: quick look and gate rows | GPU | small | S3-10 | as S3-12 |
| | [S3-16](#s3-16-play-the-catalogue-and-the-journeys) Play the catalogue and the journeys | runner and GPU | medium | S3-03, S3-05, S3-10 | as S3-12 |
| Round 1, day after | [S3-17](#s3-17-the-parts-that-need-a-hand) The parts that need a hand | GPU, a person | medium | S3-12 | The owner, with the sitting's guide |
| | [S3-18](#s3-18-screen-the-pictures) Screen the pictures | headless, paid | small | S3-06, S3-08 | `gemini-4-neon`; flagged pictures to a Claude subagent |
| | [S3-19](#s3-19-explore-under-a-cap) Explore under a cap | GPU or runner | medium | S3-05, S3-16 | Claude subagents, two at a time |
| Every day | [S3-20](#s3-20-the-daily-triage) The daily triage and the ledger | headless | small | the first result | Integrator |
| | [S3-21](#s3-21-repair-one-fault) Repair one fault | as the fault needs | small each | its row in the ledger | One agent for each module |
| Round 2 | [S3-22](#s3-22-round-2) Again, and the blind spots | as round 1 | medium | the first batch of repairs | Night command, S3-03's writer |
| Round 3 | [S3-23](#s3-23-round-3) Confirm the release candidate | as round 1 | medium | the second batch of repairs | Night command, integrator |
| End | [S3-25](#s3-25-the-exit-record) The exit record | headless | small | S3-23 | Integrator; the owner signs off |

What may not run side by side:

- S3-12 to S3-16 share the owner's machine: one after another, in that order, except that S3-15 goes first because it needs a quiet machine.
- Two repairs (S3-21) in the same module. The integrator gives each module to one agent.
- S3-11's slow suites with anything that is timed on the same machine.

What can: S3-01 to S3-09 beside each other, as far as the next paragraph allows; S3-11 beside every night; S3-18, S3-20 and S3-21 beside each other.

**What may start before the ADR round and the art round have landed.** Both rounds change the window, so only what does not depend on how the window looks
or what its texts say may start now: the workflow (S3-06), the night command (S3-07) and the screening script without its planted pictures (S3-08); the
script of the batch read, not the read itself (S3-09); lane A of the catalogue player, which has no window (S3-05); the journeys as titles, sources and
command ids (S3-03); the slow suites of S3-11 as a rehearsal; the ledger's form and its test (S3-20); and those questions of S3-01 that the ADR round does
not touch. Everything else waits for both: lane B's window scripts, the journeys' clicks, drags and expected texts, the gap reader (S3-04), the list of
put-off faults for the window (S3-02), the planted pictures, and S3-10 to S3-19 whole. When the ADR round has landed, build the catalogue again first: it
stops at every new command without a rule, and `--gaps` shows the new ADR items.

## 3. Before round 1

### S3-01 Answer the catalogue's open questions

- **Goal.** Each of the 26 questions in [stage3-scenarios.md](stage3-scenarios.md) has an answer with a source.
- **Why.** 742 of 1,776 command scenarios and 23 of 1,247 row checks have no stated outcome. A check without an outcome cannot fail.
- **Files.** Read the questions on the page. Write only [scenario_rules.json](../../../tools/stage3/scenario_rules.json); the builder makes
  `stage3-scenarios.json` and the page. A question whose answer is a new rule for the user needs its clause, table note or decision page first.
- **Order.** The four with the most scenarios: `safe-mode-rest` (191), `read-only-workspace` (89), `no-solve-workspace` (67),
  `jumble-rows-with-jumble-off` (63). One sentence such as "safe mode changes no command but these" settles most of them.
- **Commands.**

  ```bash
  python -B tools/stage3/build_scenarios.py
  python -B tools/stage3/build_scenarios.py --check
  python -B tests/test_stage3_scenarios.py
  ```

- **How to answer.** In `contexts` find the rule with `"ask": "<question>"`. Replace `ask` by `expect` (`completes`, `refused` or `depends`),
  `says` (one sentence), `sources` (the clause, `table:<command>`, `code:<code>` or the file) and, for a refusal, `codes`. Take the question out of
  `questions`. The builder stops on a source or a code that does not exist and on a question that no rule asks any more.
- **Needs.** Headless. **Size.** Small, but each answer is a decision.
- **Accepted when** the builder runs, the test is green, and the page's table of questions holds only those that the integrator has put off by name in
  the ledger's `rounds` entry.
- **Stop** when an answer would change a frozen contract: that is a version of its own and goes to the owner.
- **Fits** the integrator. An agent may propose answers with their sources, never decide them.

### S3-02 The faults that can wait

- **Goal.** The list of faults that earlier reads and runs put off is in one place, and each is repaired, refused or decided.
- **Why.** The rule of 25 December 2026 put a fault that appears only in an imagined case on a list instead of holding up a merge. Since 31 December 2026
  every fault waits for stage 3 but lost data, wrong results, crashes, a crossed human-solve boundary and what would block the second solver run
  (`AGENTS.md`, "Reads and repairs"), so the list also holds faults that ordinary use meets, and it ends here. The plan's exit asks for no open
  blocker or major, and the owner decides each minor.
- **File.** The table below, on this page. The integrator fills it from the read reports, the pull requests' "can wait" lists, the run 1 and run 2 rows and
  ADR-D03's open rows. Agents work only from the table.

  | Id | Module (folder) | What happens, and when | Found in | Weight | Reproduction | Decision |
  | --- | --- | --- | --- | --- | --- | --- |
  | W-001 | | | | blocker, major or minor | script or steps | repair, leave, or ask the owner |

- **Steps.** (1) The integrator fills the table and merges rows that are the same fault. (2) One agent for each module writes the missing
  reproductions and strikes out what no longer happens, with the command that shows it. (3) Rows that are left go into the ledger (S3-20) and are
  repaired as S3-21 says, module by module. (4) Minors go to the owner as one list.
- **Commands.** For each row its reproduction. For the module, after its repairs, the checks that `AGENTS.md` "Verification" lists for the area.
- **Needs.** Headless for `rust/` and the tools; a window for faults in `renderer/shell/`. **Size.** Large; one package for each module.
- **Accepted when** no row is empty, every row marked `repair` names a check that failed before the repair and passes after it, and every row marked
  `leave` names who decided it.
- **Stop** when a repair needs a second try at the same idea: independent diagnosis first (S3-21).
- **Fits** the integrator for the list; Astra or Claude subagents for the modules; Astra's own faults go to somebody else.

### S3-03 Write the journeys

- **Goal.** 50 to 100 composed journeys: how a real user chains things together, in a file that the player and the gap finder read.
- **Why.** The catalogue checks each command alone in each context. Faults that lie between two steps need a story: an undo after a saved macro, a
  second day after a crash, a Jumble exit with a script open.
- **Read first.** The titles and steps in `renderer/shell/k2_reference/tasks.json`, `scripts/B1.json` to `B11.json` there, the six flows in
  [k2-backend-inventory.md](k2-backend-inventory.md), and the list that this prints:

  ```bash
  python -B tools/stage3/build_scenarios.py --gaps
  ```

  It names the ADR items and framework rows that no window script, sitting row, test or journey names and that have no reason in the ledger: 108 of 411
  when this page was written.
- **Write** `docs/progress/1.0/stage3-journeys.json`, format `magic600-stage3-journeys/1`, an object with `format` and `journeys`. Each entry:

  | Field | Holds |
  | --- | --- |
  | `id` | `J-001` and on; never used twice |
  | `title` | What the user wants, in one line |
  | `source` | The rows it checks: ADR items, framework rows, command ids, a K2 task. At least one |
  | `start` | The start state, by name: a context of the catalogue, a fixture state (`wj-ia-300`, `nu-c0`) or a K2 task's start (`M3`) |
  | `steps` | A list; each step has `do` (a command id with its argument, or a key, click, drag, typed text or wait) and `expect` (what the screen, the receipt or the journal shows) |
  | `ends` | What must be true at the end: state digest unchanged or changed, files that exist, what reopens |
  | `runs` | `headless`, `runner` or `gpu` |
  | `must_fail` | One planted change that has to turn the journey red |

- **Spread.** The eleven K2 tasks and the two expert units enter unchanged, by name. Of the rest at least: ten through two flows or more, eight with
  Jumble switched on and off, eight that end in a crash, a full disk or a closed window and go on the next day, six in the research panel, six with
  import and export, six with a customisation overlay or in safe mode, six by the keyboard alone, six with a script of the solver's own.
- **Rules.** A solver never gets a solving step from the program: no journey expects one. A journey that needs an answer the catalogue calls
  `unstated` names the question instead of an expectation.
- **Every item gets a check.** The plan's section 3.1 asks for at least one check for each of the 411 items. So each item that `--gaps` prints ends in
  one of three ways: a journey names it in `source` and really checks it; it becomes a hand part of S3-17, a row of the sitting that names it; or the
  integrator enters it in the ledger's list `without_check` with `item`, `reason` and `by`. A reason is that the item says nothing that the program does (a
  rule for the authors, a record of a choice) or that a later decision replaced it (name it). "Hard to script" and "no time" are no reasons. The writer
  proposes, the integrator enters.
- **Needs.** Headless. **Size.** Medium: ten journeys in a commit.
- **Accepted when** the file parses, ids are unique, every command id is in `command-table.json`, every source exists in the catalogue or the K2
  tasks, `python -B tools/stage3/build_scenarios.py --gaps` exits 0, which it does only when no item is left without a check or a named reason, and the
  gap reader (S3-04) has signed the file. Add these checks to `tests/test_stage3_scenarios.py`; that a journey with an unknown command turns it red is the
  test of the test.
- **Stop** at 100 journeys, and report the items that are left; they are the integrator's to place, not the writer's to drop.
- **Fits** one Claude subagent. It writes no code.

### S3-04 Look for gaps

- **Goal.** A second reader says what the catalogue and the journeys do not reach.
- **Why.** The writer cannot see what the writer did not think of.
- **Give the reader** the journeys' titles and sources, the output of `--gaps`, the table "Checks of a command's own row" of
  [stage3-scenarios.md](stage3-scenarios.md) and the six flows. Do not give it the writer's reasoning.
- **It returns** at most 30 lines, each with a source row, the missing situation, and why a user would get there. "Nothing missing in area X" is an
  answer too, for each of: start and resume, commit and undo, protection, macros, filters, views and layouts, Jumble, research, documents, import,
  overlay and safe mode, shaders of the solver's own.
- **And it tests the mentions.** `--gaps` counts an item as covered when something names it, and a name is not yet a check. The reader draws 30 of the named
  items, opens what names each, and says whether it checks what the item states. If more than three do not, all named items are read before round 1.
- **Needs.** Headless. **Size.** Small.
- **Accepted when** each line has become a journey or a reason in the commit message why not, the 30 answers stand in that message, and `--gaps` exits 0.
- **Stop** after one round. Round 2 opens the question again with what round 1 found (S3-22).
- **Fits** a Claude subagent that did not write the journeys, or `gemini-4-neon` in the review pool (`tools/agents/gemini_call.py --task deep-read`).

### S3-05 The catalogue player

- **Goal.** A program plays the catalogue (command scenarios, row checks, read checks) and the journeys, and compares what happened with what is stated.
- **Why.** 1,044 of the 1,776 command scenarios have a stated outcome, ten of them with one part still open. By hand nobody plays them; as a table they
  check nothing.
- **Two lanes.** Most outcomes are receipts, and a receipt needs no window.

  | Lane | Plays | How |
  | --- | --- | --- |
  | A, headless | Outcome, code, "a refusal changes nothing", undo, reopen; journeys marked `headless` | A test in `renderer/bridge/host/tests/` over the real host and runtime with the fake render core, as `k2_factors.rs` there does |
  | B, window | What only the screen shows: the control's availability, focus, the preview's fate, view rows; journeys marked `runner` or `gpu` | Window scripts made from the entries and played through `d02_run.run` |

- **Files to make.**

  | File | Holds |
  | --- | --- |
  | `tools/stage3/sample_arguments.json` | For each argument type of the command table (about 150) one valid value in each context |
  | `renderer/bridge/host/tests/stage3_catalogue.rs` | Lane A |
  | `tools/stage3/play_window.py` | Lane B: writes an entry's window script to `work/stage3/scripts/`, registers what the entry expects, plays it. `d02_run.py`'s own command line refuses a script without an entry in its table `EXPECT`; do as `renderer/shell/d02_layout.py` and `track_j.py` do: set `d02_run.EXPECT[name]` and call `d02_run.run(..., path=<script>)` |
  | `tests/test_stage3_player.py` | Both on made entries |

- **What it leaves.** `work/stage3/<round>/results.jsonl`, one line for each entry played: `id`, `lane`, `build`, `result` and `reason`. `result` is
  `as stated`, `not as stated`, `not played`, `not shown` for an entry that was played and whose outcome nothing proves, or, for an entry whose outcome is
  `unstated`, `seen` with what happened. Read, never write:
  `stage3-scenarios.json` and `stage3-journeys.json`. After the last line the player prints the left-over items: those of the 411 whose every check was
  `not played` or `not shown` (S3-16 says what becomes of them).
- **Steps.** (1) Prove lane A with five commands in `standard`: `session.undo`, `macro.save`, `view.global`, `operation.preview.cancel` and one that is refused.
  Show the integrator the output. (2) Add the contexts one at a time, in the catalogue's order. (3) The 1,247 row checks and the 83 read checks. (4) Move
  to lane B only what lane A cannot see, and list it. (5) The journeys, once S3-03 has written them.
- **Commands.**

  ```bash
  cargo test --release --locked --offline --manifest-path renderer/bridge/Cargo.toml -p c600-shell-host --test stage3_catalogue
  python -B tools/stage3/play_window.py --round r1 --entry J-001
  python -B tests/test_stage3_player.py
  ```

- **Needs.** Lane A headless; lane B a runner, and the GPU for what draws the puzzle. **Size.** Large: one package for each context after the first.
- **Accepted when** every entry has a result line, the count of `not played` is printed with its reasons, a planted wrong outcome in a copy of the
  catalogue turns the run red, so does each journey's `must_fail`, and an `unstated` entry is reported but never judged.
- **Stop** after step 1 if the host cannot answer without a window: report what is missing, and plan lane B for all. A scenario that does not behave as
  stated is a finding, not a reason to change the rule.
- **Fits** Astra or a Claude subagent; the read by the other.

### S3-06 The sharded runner workflow (design)

Design only. No workflow has been added.

- **Goal.** One dispatch plays the scripted catalogue on free Windows runners, in parallel, and judges what a runner can judge.
- **Why.** `windows-capture.yml` plays scenes one after another on one runner and records a scene's exit code without judging it. For a night's worth
  of scripts that is too slow, and a red script stays unseen.
- **Files to make.**

  | File | Holds |
  | --- | --- |
  | `.github/workflows/stage3-window.yml` | Jobs `plan`, `play` (matrix) and `report`; `permissions: contents: read`, no secret, actions pinned by commit as in `windows-capture.yml` |
  | `tools/stage3/runner_lane.json` | For each script: `judged`, `picture only` with the reason, or `not here`; and its seconds in the last run |
  | `tools/stage3/runner_plan.py` | Reads the lane file and the asked names; prints the matrix, balanced by seconds; refuses a script that the lane file does not name |
  | `tools/stage3/runner_report.py` | Joins the shards' `index.json`; prints the table; decides the exit code |
  | `tests/test_stage3_runner.py` | The plan and the report on made inputs |
  | `tools/cloud/windows/capture.ps1` and `capture_play.py` (changed) | Today `capture.ps1` plays every scene with `wj-ia-300` and writes only that fixture. Take each scene's state, or none, from the lane file, write the fixtures that the shard needs, and play a made script through S3-05's `play_window.py` |

- **Inputs of the dispatch.** `set` (`scripts`, `catalogue`, `journeys`, `all`, or `night` for S3-07's rehearsal; the middle three need S3-05), `names`
  (optional, the same pattern as the capture workflow's `scenes`), `shards` (1 to 8, default 5).
- **A shard.** Checks out the commit, runs `tools/cloud/windows/rehearse.ps1 -Phase prepare` and `-Phase setup` exactly as `windows-capture.yml` does,
  then `tools/cloud/windows/capture.ps1 -Scenes <its names>`. Each shard builds the program itself at first. Sharing one build between shards saves
  the setup but uploads a build folder; decide that after the first measured run, not before.
- **What a runner can judge.** The runner carries no core, so a scene plays on the chrome lane and its picture has no puzzle in it. A script goes to
  `judged` only after it has passed there three times in a row; until then it is `picture only`. Scripts whose expectation reads drawn frames
  (`gate-*`, `motion`, `sweep`) are `not here`.
- **The report fails** when a judged script did not exit 0, when a shard is missing, or when fewer scripts were played than planned. It names a
  `picture only` script that passed, as a candidate for `judged`.
- **Caps.** 8 shards; 180 minutes a job; 8 minutes and 120 pictures a scene; one run for each branch at a time, a newer one cancels it; pictures kept
  for one day; only sample data, only GitHub-hosted runners. It costs nothing in a public repository.
- **When it runs.** By dispatch. The plan's wish, after each merge and nightly, comes only after three green dispatch runs, and is the integrator's
  switch.
- **Try it.** GitHub dispatches a workflow only when its file is on the default branch. So the integrator merges the workflow file first, and it is then
  dispatched on the package's branch with two names, one that passes and one that a copy of the lane file wrongly calls `judged`.
- **Needs.** Free Windows runners; headless for the plan, the report and their tests.
- **Size.** Medium. **Accepted when** the tests are green, that dispatch goes red for the wrong one and only for it, and a dispatch with `set=scripts`
  accounts for every script of the folder.
- **Stop** when setup takes more than half of a job's 180 minutes: report the times and propose the shared build.
- **Fits** a Claude subagent; the read by somebody else, since `.github/` decides what `main` trusts.

### S3-07 The owner's night command (design)

Design only. Nothing has been built.

- **Goal.** The owner types one command before going to bed. In the morning one page says what passed.
- **Why.** The owner's machine is the only place with the graphics card, and the owner's time is the scarcest thing in stage 3.
- **Builds on** `tools/perf/d03/sitting.py` and its wrapper `sitting.ps1`: phases, `-Resume`, `-DryRun`, the quiet-machine wait, the build check, no
  sleep while it runs. Reuse its functions; do not copy them.
- **Files to make.** `tools/stage3/night.ps1` (wrapper), `tools/stage3/night.py`, `tools/stage3/night_plan.json` (the parts in order, each with its
  command, its limit in minutes and what it needs), `tests/test_stage3_night.py` (on fakes, as `tests/test_d03_sitting.py`).
- **Inputs.**

  | Switch | Meaning |
  | --- | --- |
  | `-Round r1` | Names the round and chooses its parts: `r1` and `r3` all; `r2` and `r4` the names under `next_night` in the ledger (S3-20) |
  | `-Hours 8` | The cap. No part starts whose limit would end after it |
  | `-Only <part>` | One part |
  | `-Resume <stamp>` | Goes on with a night that was cut off: same build, played parts are kept |
  | `-DryRun` | Prints every command and starts nothing |
  | `-Rehearse` | For a free runner: every part once with one script, on the chrome lane, never evidence |

- **Where things are.** It reads `work/stage3/<round>/paths.json` (S3-10): the build, the fixtures, the engine, the .NET folder, the output folder.
- **Before it starts, it checks and says at once** what is missing: a clean checkout, a product build of this commit, the fixtures, at least 100 GB
  free, an administrator PowerShell (PresentMon needs it), no running copy of the program, mains power. It prints the parts with their limits.
- **Then it asks two questions,** as `sitting.py` does: is the graphics card's overclock off, and is frame generation off? Only the person at the machine
  can know. The answers become `--declare overclock=...` and `--declare frame_generation=...`; the command never fills them in itself. A "no" leaves out
  every part that PresentMon measures, and the summary says so on its first line. After the two answers it asks nothing more. `-DryRun` and `-Rehearse`
  measure nothing and do not ask.
- **The parts, in this order:**

  | Part | Plays | From |
  | --- | --- | --- |
  | 1 | The quick look at the frame rate, after the quiet-machine wait | S3-15 |
  | 2 | The gate rows: the 14 rows of `gate_d02.py`, the rows `G5S`, `G7T`, `G10S` and `G11S` through PresentMon, and `--occlusion`. With part 1, which plays `RPI79`, these are all 19 `gate-` scripts | S3-15 |
  | 3 | The 105 other window scripts, and the second `sweep` | S3-12 |
  | 4 | The other window programs | S3-13 |
  | 5 | The reference scripts: every play of the table there, the damaged overlays too | S3-14 |
  | 6 | The catalogue's lane B and the journeys marked `gpu` | S3-16 |

  A part that fails does not stop the next one. A part whose program does not exist yet is reported as `not run`, so that the command can be built before
  S3-05 is done.
- **The quick look's exit code is 3 when all is well,** since the tool calls a short run `insufficient`. Judge it by its line, as S3-15 says.
- **It stops early,** and says so on the first line of the summary, after three starts in a row in which the window did not open, at a graphics driver
  event, or below 20 GB of free disk.
- **What it leaves** in `work/stage3/<stamp>/`: `night.log`, a folder for each script, `summary.json` and `summary.md`. The summary holds build, graphics
  card, script, exit code, seconds and count of mismatches, and no path, so that it can be read into the ledger. Everything else stays on the machine.
- **Exit codes.** 0 all passed; 1 something failed; 2 refused before the start; 3 stopped early or parts were left out.
- **Needs.** Headless to build and test on fakes; a runner for the rehearsal; the owner's machine only for the real night.
- **Size.** Medium. **Accepted when** the tests show each early stop, a resume that plays nothing twice, a red script that turns the night red and
  lets the next one run, a full disk that is refused, and a "no" that leaves out the measured parts; when a test compares `-DryRun` with the folder
  `renderer/shell/d02_scripts/` and finds each of its scripts, the `gate-` ones too, and finds `--occlusion`, the programs of S3-13 and the plays of
  S3-14; and when `-Rehearse` has ended once on a free runner (`set=night` of S3-06's workflow).
- **Stop** when `sitting.py` cannot be reused without changing what the sitting does: report the two functions that are in the way.
- **Fits** a Claude subagent or Astra.

### S3-08 The screening script (design)

Design only. Nothing has been built, and no picture has been sent.

- **Goal.** A cheap model looks at every picture of a runner night and names the few that a person or a stronger model should see.
- **Why.** A script checks what it was told to check. A clipped label or an empty panel passes it.
- **Files to make.** `tools/stage3/screen.py`, `tools/stage3/screen_prompt.md`, `tests/test_stage3_screen.py` (with a fake in place of the network).
- **Inputs.** A folder with `index.json` (`magic600-windows-capture/1`) and its PNG files, as the runner workflow leaves them. It refuses a folder without
  that index, an index whose commit is on no pushed branch, and every path under `work/loop-memory/`. The owner's machine writes no such index, so its
  pictures cannot get in by mistake.
- **What it does.** Takes the last picture of each scene, drops pictures with the same SHA-256, puts 20 in a batch with one line for each on what the
  scene should show, taken from the script's `note`, and calls the existing wrapper for each batch. Files under `work/` are ignored by Git, so each one,
  the prompt too, needs its own `--allow-ignored`:

  ```bash
  python tools/agents/gemini_call.py --task stage3-batch --prompt-file <prompt> --allow-ignored <prompt> --file <picture> --allow-ignored <picture> --max-output-tokens 16384 --hard-cap-gbp 0.65 --out <answer>
  ```

- **The answer** for each picture: `fine`, `look at this` with what and where, or `cannot tell`. A picture that the answer leaves out counts as `cannot
  tell`. The last two go to a Claude subagent in the subscription, together with the scene's name.
- **Can it see?** Each run mixes in four pictures with a planted fault (clipped text, empty panel, two overlapping labels, wrong theme) and four clean
  ones. If it misses more than one of the planted four, its verdicts are not used for that night.
- **One call, reckoned.** Before a call the wrapper books its worst case, and it refuses the call when that is above `--hard-cap-gbp` or above what the
  pool has left. The worst case holds the answer's limit and 32,768 tokens for thinking, whatever the call really uses. Prices of `gemini-4-neon` in
  `tools/agents/gemini_models.json`, GBP = USD x 71 / 94:

  | Part | Tokens | USD per million | USD | GBP |
  | --- | --- | --- | --- | --- |
  | Thinking 32,768 + answer 16,384 | 49,152 | 15 | 0.7373 | 0.5569 |
  | Input: text and 20 pictures, at most | 40,000 | 3 | 0.1200 | 0.0906 |
  | Together | | | 0.8573 | 0.6475 |

  0.6475 is below the cap of 0.65, so this call passes. With the wrapper's default of 65,536 a call books GBP 1.19 before any picture, and even
  `--max-output-tokens 1` books GBP 0.37: a lower cap would refuse every call. The limit of 16,384 counts the thinking too, so an answer can be cut off; the
  pictures that it then leaves out are `cannot tell`. The wrapper asks the service for the real count of the input before it books.
  If that is above 40,000, about 2,000 for a picture, the call is refused and the script halves the batch.
- **Caps.** The pool `stage4` holds GBP 3.44 and pays for stage 4's text too, where one call with the default limit books GBP 1.19. So stage 3 may use GBP
  2.00: 1.30 in round 1's night, and 0.70, which is one batch, in round 3. The script keeps this beside the wrapper's ledger, by what the calls really
  cost. A call starts only while the night's cost so far plus 0.65 is within the night's limit, so in round 1 calls go on until GBP 0.65 is spent.
- **What a call really costs is not known yet.** The wrapper's dry run cannot say: it counts one token for each byte of a picture. Send one batch, read its
  cost from the ledger, multiply by the number of batches, and let the integrator report that once before the second goes out.
- **What does not fit** is listed by name as `not screened`, never dropped silently. Order the pictures so that the panels changed since the last screened
  night come first.
- **Needs.** Headless; paid within the caps above, and nothing paid for the tests.
- **Size.** Small. **Accepted when** the tests show each refusal, the table's call passing `gemini_call.reserve` with an empty ledger and the same call
  refused at a cap of 0.55, the night's limit that stops the next batch, the missing answer that becomes `cannot tell`, and the planted pictures that decide
  whether the night counts.
- **Stop** at the night's limit. A second pool or a higher limit is the integrator's to give.
- **Fits** `gpt-6.2-sol` or a Claude subagent.

### S3-09 The batch read

- **Goal.** A second pair of eyes reads the code of the critical paths against its contract, and the catalogue for wrong outcomes, in one cheap batch.
- **Why.** The owner set USD 50 of Claude API credit aside for it on 31 December 2026 (`docs/wiki/decisions/owner-decisions-2026-12-31-72-hours.md`, on
  `main`). The plan does not name it yet.
- **Files to make.** `tools/stage3/batch_read.py`, `tools/stage3/batch_prompt.md`, `tests/test_stage3_batch.py` (with a fake in place of the network).
- **The route.** The Message Batches API of the Claude Platform; that is where the half price comes from, and a single message costs the full one.
- **The model.** Claude Opus, the exact name as `MODEL` in `renderer/shell/k2_reference/spend.py`. No other model without the integrator's word.
- **The key** comes only from the environment (`ANTHROPIC_API_KEY`). It stands in no file, argument, log or error text, and without it the script says so and
  sends nothing.
- **The booking** as in `spend.py`: the worst case first, then what the reply cost. That file's ledger and caps belong to K2's runs, so this script keeps
  its own. The batch prices are read from the provider's price page on the day and written into the script with that date.
- **What is read.** Three sets, in this order, each item one request with its contract beside it: (1) commit, journal, recovery and lock
  (`rust/c600-session`, `rust/c600-command`) against KN5 and the persistence clauses; (2) the host's boundary (`renderer/bridge/host/src`); (3) the
  catalogue's rules (`tools/stage3/scenario_rules.json`) against the clauses that they cite.
- **Never sent.** Anything under `work/`, a database, a key, a picture. The script sends only files that `git ls-files` names.
- **Caps in code.** USD 50 in all, booked before a batch is sent at its worst case; one retry; no second batch while one is open. A dry run prints the
  files, the count and the worst case; the integrator reports that estimate once.
- **What comes back** are leads. Each becomes a finding only with a reproduction (S3-20); the others are dropped with a reason.
- **Needs.** Headless, paid. **Size.** Medium. **Accepted when** the tests show the cap, the refusal of an untracked file and a lost answer that is
  booked at its worst case; and when every lead of the real batch has a reproduction or a reason.
- **Stop** when the first 20 leads bring no reproduction: do not send the next set.
- **Fits** a Claude subagent for the script; the integrator starts it. The money is the owner's: nothing is sent for any other purpose.

## 4. Round 1

### S3-10 Fix the build under test

- **Goal.** One commit, one product build, one set of made data. Every result of the round names them.
- **Why.** Two results from two builds cannot be compared, and a repair that lands in the middle of a night spoils it.
- **Commands** on Windows, in this order. The product build takes about half an hour (`tools/perf/d03/README.md`).

  ```powershell
  git status --short                 # must print nothing
  git rev-parse HEAD
  python -B renderer/shell/build_product.py
  python -B renderer/shell/build_d02_fixtures.py --state wj-ia-300 --state ia-40 --state nu-c0 --state deep-2 --state wj-ia-end
  cargo build --release --locked --offline --manifest-path renderer/bridge/Cargo.toml -p c600-shell-host --bin c600-k2-fixtures
  cargo build --release --locked --offline --manifest-path rust/Cargo.toml -p c600-k2-judge
  python -B renderer/shell/k2_reference/fixtures.py <a new folder outside the checkout>
  ```

- **Then** write two things. The round's entry in the ledger (S3-20): commit, build identity, Windows version, graphics card, driver version, display
  size. And, for the machine only and never committed, `work/stage3/<round>/paths.json` with the keys `build` (the folder under
  `work/build/c9-product/`), `fixtures` (K2's start states, from the last command), `godot` (the folder of the pinned Godot), `dotnet` (a folder with
  .NET 10) and `out` (a folder outside the checkout). The night command and S3-14 read it.
- **Owns** the round's entry in the ledger and `work/stage3/<round>/paths.json`. **Model:** Claude Opus, as the integrator. **Never** a second build under the
  same round, or a build from a checkout with changes.
- **Needs.** Windows with the build tools; the machine that will play the nights. **Size.** Small.
- **Accepted when** `build_product.py` ends with `PASS: product build`, both fixture tools exit 0, and the entry is committed.
- **Stop** when the build needs a change to the source: that is a repair (S3-21), and the round waits for it.
- **From here on** nothing but repairs from the ledger goes into the branch that the round tests, and nothing at all while a night runs.
- **Fits** the integrator.

### S3-11 The full headless regression

- **Goal.** Every check that needs no graphics card, the slow ones included, on the round's commit.
- **Why.** It is cheap, it needs no night on the owner's machine, and a red one here explains many red windows.
- **Order.**

  1. **The three workflows,** by hand, on the round's branch. They hold every headless check on Windows and Linux, the replays with
     `JUMBLING_FULL_REPLAY=1` of the candidate, the corrections and the command route, and the comparison of both systems.

     ```bash
     gh workflow run windows-headless.yml --ref <branch> -f tier=full
     gh workflow run linux-rust.yml --ref <branch> -f tier=full
     gh workflow run lp2-full.yml --ref <branch>
     ```

  2. **Four full replays that no workflow runs in full.** The ordinary run takes a part of each.

     ```bash
     JUMBLING_FULL_REPLAY=1 python tests/test_jumbling_x1_witness.py
     JUMBLING_FULL_REPLAY=1 python tests/test_jumbling_store_j1.py
     JUMBLING_FULL_REPLAY=1 python tests/test_jumbling_nu.py
     JUMBLING_FULL_REPLAY=1 python tests/test_jumbling_j1_replay.py
     ```

  3. **The slow Rust tests that no workflow runs.** 75 Rust tests carry `#[ignore]`; `lp2-full.yml` runs three of them, and about half of the rest only
     measure. The table names those that judge something. "Measured" is one run on a Linux machine with 4 cores on 31 December 2026, in which each passed;
     the other times come from the tests' own notes:

     | Command (in `rust/`, unless it says otherwise) | What it adds | Time |
     | --- | --- | --- |
     | `cargo test --release --locked --offline -p c600-checkers --test kn6_r4 -- --ignored` | Stages 15 to 17: 13 whole gates and traces | 930 s, measured |
     | `cargo test --release --locked --offline -p c600-checkers --test kn6_s14 -- --ignored` | All level tables rebuilt | 146 s, measured |
     | `cargo test --release --locked --offline -p c600-checkers --test kn6_s19 -- --ignored` | Three mutation gates | 85 s, measured |
     | `cargo test --release --locked --offline -p c600-checkers --test s18 -- --ignored --skip ct_lb5_05_lattice_replay_in_place` | Three long replays | about 2 hours together |
     | `cargo test --release --locked --offline -p c600-checkers --test s18 -- --ignored ct_lb5_05_lattice_replay_in_place` | The lattice phase, 13,231,266 letters | about 11 hours |
     | `cargo test --release --locked --offline -p c600-research --test lp5_exit_sweep -- --ignored --nocapture --skip ct_lb5_05_lattice_replay` | The exit sweep and two replays | about 5.5 hours |
     | `cargo test --release --locked --offline -p c600-research --test lp5_exit_sweep -- --ignored --nocapture ct_lb5_05_lattice_replay` | The lattice phase by the second route | 11 to 30 hours |
     | `cargo test --release --locked --offline -p c600-session --test orders -- --ignored` | Every order of three file operations | 155 s, measured |
     | `cargo test --release --locked --offline -p c600-library --test research_ct_lb5_06_preflight -- --ignored` | Every claim group's preflight | 6 s, measured |
     | `cargo test --release --locked --offline -p c600-jumble --test live_reads -- --ignored` | Every menu item at all 600 caps | 16 s, measured |
     | In `renderer/bridge/`: `cargo test --release --locked --offline -p c600-shell-host --test overlay -- --ignored agc10_prefixes` | The overlay reopened after each prefix of three changes | 44 s, measured |
     | In `renderer/bridge/`: `cargo test --release --locked --offline -p c600-shell-host --test scramble -- --ignored the_longest_jumbled_scramble_is_committed_and_opens_again` | The longest jumbled scramble | 893 s, measured |
     | In `renderer/bridge/`, with `C600_K2_JUDGE` set to the path of the built `c600-k2-judge`: `cargo test --release --locked --offline -p c600-shell-host --test evidence -- --ignored the_judge_confirms_the_record` | The run's judge reads the record of six scenes and agrees. **Windows only:** on Linux the command ends green with 0 tests | not measured |
     | In `renderer/bridge/`: `cargo test --release --locked --offline -p c600-shell-host --test k2_factors -- --ignored --nocapture test_a_factors_in_one_preview` | Test A of [k2-small-tests.md](k2-small-tests.md): how many factors fit into one preview | 29 s, measured |
     | In `renderer/bridge/`, with the judge built in release first: `cargo test --release --locked --offline -p c600-shell-host --test k2_factors -- --ignored --nocapture test_b_whole_solve_kept` | Test B there: a whole solve is kept, opens again and is judged | 411 s, measured |
     | In `renderer/bridge/`: `cargo test --release --locked --offline -p c600-shell-host --test solves -- --ignored five_hundred_long_solves_come_as_fast` | 500 solves with journals of 50 MB hold up no frame. Needs 25 GB of free disk where the file system writes empty space out | 1 s, measured |

  4. **The language package:** `python tools/release/language_package.py check`.

- **None of it is left out.** `AGENTS.md` "Verification" and the plan's section 1 want the slow and full-replay suites in stage 3, and no decision drops
  them. Round 1 runs steps 1 to 4 and starts the two lattice runs. Round 3 runs everything on the release candidate, also when no file of those crates has
  changed: start the lattice runs first, as soon as the candidate is named, since the exit record waits for them.
- **Owns** `work/stage3/<round>/headless/`, one log for each command, and no file of the repository. **Model:** `gpt-6.2-sol`, or a Claude subagent on a smaller
  model. **Never** skip, shorten or disable a test so that a suite turns green.
- **Needs.** Headless; one row of step 3 needs Windows, without a window. Step 3 without the two lattice runs fits one night. The lattice runs go into the
  background of a machine that times nothing else, or onto a cloud machine with the owner's word (Spot, with `--max-run-duration`).
- **Size.** Medium. **Accepted when** every command's exit code and summary line stand in the round's entry and all are 0. "Filtered out" is not
  "passed", and neither is "0 passed": the count of tests that ran stands beside each.
- **Stop** at a red one after one rerun on the same commit: enter it (S3-20) and go on with the rest.
- **Not part of it.** The native regression of the 0.4 host (`tests/native/NativeHostRegression.cs`): the 0.4 line has ended, and 1.0 does not use
  that host. The workbench's window test is a tool's test and stays with changes to the workbench.
- **Fits** any agent that can wait.

### S3-12 The window scripts

- **Goal.** Each script of `renderer/shell/d02_scripts/` is played once on the round's build, and its result line is kept.
- **Why.** They hold the expectations of ADR-D02 and ADR-D03 for the real window. During K2 only those of a changed step are played.
- **First compare** the folder with this page, since K2 still adds scripts. This prints the scripts that no table below names; give each a group:

  ```bash
  python -c "import pathlib; t=pathlib.Path('docs/progress/1.0/stage3-packages.md').read_text(encoding='utf-8'); q=chr(96); print([p.stem for p in sorted(pathlib.Path('renderer/shell/d02_scripts').glob('*.json')) if q+p.stem+q not in t])"
  ```

- **One script:**

  ```powershell
  python -B renderer/shell/d02_run.py --script two-views --state wj-ia-300 --out work/stage3/r1/window/two-views
  ```

  It ends with `M600_D02_RUN_PASS script=... mismatches=0` (exit 0), or `M600_D02_RUN_FAIL` and one line for each mismatch (exit 1). Exit 2 means that
  the script was not played: a missing fixture or a folder that is there already.
- **A group,** one script after another. Set the round, the group's state (`""` for none) and its names:

  ```powershell
  $round = "r1"; $state = "wj-ia-300"; $names = "bind", "covers"
  $folder = "work/stage3/$round/window"; New-Item -ItemType Directory -Force $folder | Out-Null
  foreach ($n in $names) {
    $a = @("-B", "renderer/shell/d02_run.py", "--script", $n, "--out", "$folder/$n")
    if ($state) { $a += "--state", $state }
    & python @a *> "$folder/$n.log"
    "$n $LASTEXITCODE" | Tee-Object -Append "$folder/results.txt"
  }
  ```

- **The groups.** The night command plays all; by hand a group is one sitting. 105 scripts here; the 19 `gate-` scripts are in S3-15.

  | Group | State | Scripts |
  | --- | --- | --- |
  | A. Start, camera, keys (10) | none | `smoke`, `zoom`, `rotate`, `seed7001`, `key-map`, `radial-hold`, `motion`, `sweep`, `base-local`, `raw-off` |
  | B. Panels on sample data (8) | none | `binding-chip`, `documents`, `library-branch`, `rail-locks`, `research`, `research-pane`, `setup`, `signature` |
  | C. The Jumble views (22) | `wj-ia-300` | `bind`, `covers`, `explore-menu`, `fit-1280`, `fit-2000`, `focus-layer`, `frame-layers`, `help-card`, `hopf`, `overlays`, `pick`, `pinned-cards`, `q3b`, `raw`, `ring-sheet`, `scene-look`, `slice`, `status-patterns`, `timer`, `tint`, `twist-row`, `two-views` |
  | D. Repair and tuning (6) | `wj-ia-300` | `repair`, `repair-keys`, `tuning`, `tuning-revert`, `tuning-save`, `tuning-wide` |
  | E1. Named caps (3) | `ia-40` | `cap-prompt`, `host`, `name-cap` |
  | E2. The nu band (1) | `nu-c0` | `nu-band` |
  | E3. State written in the script (6) | none | `cap-hover`, `error-overlay`, `grip-frame`, `grip-keycaps`, `local-hide`, `preview` |
  | F. Files, jumps, preview, timer (8) | none | `d03-a-files`, `d03-a-full-text`, `d03-a-jump`, `d03-a-menus`, `d03-b-cycles`, `d03-b-preview`, `d03-b-timer`, `d03-b-tools` |
  | G. The solving surface (18) | none | `d03-c-base-pick`, `d03-c-click-rule`, `d03-c-click-rule-base`, `d03-c-fit-1280`, `d03-c-fit-2000`, `d03-c-hopf-anchors`, `d03-c-layout-change`, `d03-c-layout-preview`, `d03-c-layouts`, `d03-c-link-mark`, `d03-c-marks`, `d03-c-panels`, `d03-c-panes`, `d03-c-presets`, `d03-c-residuals`, `d03-c-status`, `d03-c-view-lines`, `d03-c-views` |
  | H. Documents and logs (12) | none | `d03-d-compile-key`, `d03-d-document-rows`, `d03-d-documents`, `d03-d-dump`, `d03-d-import`, `d03-d-instruments`, `d03-d-log-compare`, `d03-d-log-layout`, `d03-d-log-view`, `d03-d-notebook`, `d03-d-restore`, `d03-d-view-drag` |
  | I. Learn, glance, star (9) | none | `d03-e-fixtures`, `d03-e-ladder`, `d03-e-star`, `d03-e-glance-s1`, `d03-e-glance-s2`, `d03-e-glance-s3`, `d03-e-glance-s4`, `d03-e-glance-s5`, `d03-e-glance-s6` |
  | J. The small window (2) | in the program | `layout-1280`, `layout-1280-repair`, both through `d02_layout.py` below |

  ```powershell
  python -B renderer/shell/d02_layout.py --script layout-1280 --out work/stage3/r1/window/layout-1280
  python -B renderer/shell/d02_layout.py --script layout-1280-repair --out work/stage3/r1/window/layout-1280-repair
  ```

- **Good to know.** `motion` refuses a state. `sweep` without a state commits its twists; play it a second time with `--state wj-ia-300`, where cap C1 is
  blocked and all four presses must be refused. `d03-a-menus` and `d03-c-views` only take pictures; look at them. The glance scripts are made by
  `python -B renderer/shell/glance.py --write`, and `--check` says whether they are current.
- **Owns** `work/stage3/<round>/window/`. **Model:** none, the night command plays; by hand a Claude subagent. **Never** change a script or its expectation to
  make it pass.
- **Needs.** GPU, the fixtures of S3-10, and a display of at least 2000 x 1200, since 36 of these scripts open a window of that size. A click or another
  window in front fails a run: the scripts check that the program neither takes nor loses the foreground.
- **Size.** Medium. About 1 to 1.5 hours of machine time for all: about 15 minutes of written waits, the starts and the closes (an estimate, not
  measured). A run is stopped after 240 seconds.
- **Accepted when** `results.txt` has a line for each script of the groups A to J, with the two of J and the second `sweep` added by hand, and every
  line that is not 0 has its row in the ledger.
- **A red script.** Play it once more alone. Red again: enter it with the script as its reproduction. Green the second time: enter it as `unconfirmed`
  with both logs, since a script that fails one time in two is a finding of its own.
- **Stop** when three scripts in a row end with "the shell did not start": the build or the machine is at fault, not the scripts.
- **Fits** the night command (S3-07); before it exists an agent at the machine, with nobody using it.

### S3-13 The other window programs

- **Goal.** What the scripts cannot show: how the program closes, whether the keys alone reach every row, and how fast it starts.
- **Commands,** each into a new folder:

  | Program | Command | Passes with |
  | --- | --- | --- |
  | The close | `python -B renderer/shell/close_probe.py --out work/stage3/r1/close` | `M600_CLOSE_PROBE_PASS`: the window gone within 2 seconds, the process within 1,800 |
  | The close, without an event log | the same with `--no-events` and another folder | the same line |
  | Every Jumble and research row by keys alone | `python -B renderer/shell/track_j.py --reduced --only j1 --out work/stage3/r1/j1` | `M600_D02_J1_PASS`, exit 0; what it could not run is listed under `not_run` with the reason |
  | The glance scripts are current | `python -B renderer/shell/glance.py --check` | exit 0, headless |
  | The cold start, three times | `python -B renderer/shell/launch.py --cold-start --out work/stage3/r1/cold-1`, then `cold-2` and `cold-3`; it waits 20 seconds after the last exit and quits at its first correct frame. Then `python -B tools/perf/c9/cold_start.py work/stage3/r1/cold-1 work/stage3/r1/cold-2 work/stage3/r1/cold-3` | `met`: each of the three at most 3.0 seconds (charter E3) |

- **Why.** A close that hangs or a row without a key is met every day, and no script of S3-12 looks at either.
- **Owns** the folders `close`, `j1` and `cold-1` to `cold-3` of `work/stage3/<round>/`. **Model:** as S3-12. **Never** end a program that this package did not
  start.
- **Needs.** GPU, S3-10. **Size.** Small; the close can take up to half an hour because the program checks the whole journal.
- **Accepted when** each has its line in `results.txt`, and each red one its row in the ledger.
- **Stop** when the close probe reports a window that no longer answers: keep the folder, enter a blocker, and do not start the next program over it.
- **Fits** as S3-12.

### S3-14 The reference scripts and the six flows

- **Goal.** All eleven reference scripts of K2's benchmark pass in the program's real window: as they are, with a customisation overlay, and in safe
  mode; and a damaged overlay never stops a start.
- **Why.** The plan's exit asks for every reference script. They are also the only scripts that play the six flows from start to end:

  | Flow | Scripts |
  | --- | --- |
  | 1. One cap twist with preview and commit | B1, B2 |
  | 2. One block, orbit first, under protection | B3, B5 |
  | 3. Write and run a `.6cs` macro | B6, B4 |
  | 4. Jumble repair | B8, B7 |
  | 5. The research panel | B9 |
  | 6. Logs and documents | B10, B6 |
  | Finding the tools | B11 |

- **One small change first.** `unit.py` fixes which tasks start in safe mode: M4, M6, M8 and M10 always, the others never. So today no script runs
  both ways. Give `rehearse.py` a switch `--safe on|off` that passes `safe=` to `unit.make`, which takes it already, with a test in
  `tests/test_k2_rehearse.py`. If run 2's frozen driver may not be touched, which the integrator says, a copy of the call in `tools/stage3/` does as well.
- **Commands.** `<build>`, `<godot>`, `<dotnet>`, `<fixtures>` and `<out>` are the entries of `work/stage3/<round>/paths.json` (S3-10). First the two
  program folders:

  ```powershell
  python -B renderer/shell/k2_reference/program.py <build> <godot> <dotnet> <out>/program
  python -B renderer/shell/k2_reference/program.py <build> <godot> <dotnet> <out>/program-overlay --overlay renderer/shell/k2_reference/overlays/C5
  ```

  Then the plays, each `python -B renderer/shell/k2_reference/rehearse.py <tasks> --program <program> --start <fixtures> --out <folder> <switch>`:

  | Play | Tasks | Program | Switch | Folder | Last line |
  | --- | --- | --- | --- | --- | --- |
  | As it is | `all` | `<out>/program` | `--safe off` | `<out>/plain` | `playable: 11 of 11` |
  | With an overlay | `all` | `<out>/program-overlay` | `--safe off` | `<out>/overlay` | `playable: 11 of 11` |
  | In safe mode, the overlay on the disk | `all` | `<out>/program-overlay` | `--safe on` | `<out>/safe` | `playable: 11 of 11` |
  | What an overlay may not do | `C5` | `<out>/program-overlay` | none | `<out>/c5` | `playable: 1 of 1` |
  | Four damaged overlays | `M1` | four copies, see below | `--safe off` | `<out>/damaged-1` to `-4` | `playable: 1 of 1` each |

  Then the judge over the first three. It exits 0 when each unit passed, 1 when one did not, 2 when there was none:

  ```powershell
  python -B renderer/shell/k2_reference/judge_runs.py <out>/plain <out>/overlay <out>/safe --judge rust/target/release/c600-k2-judge.exe --start <fixtures>
  ```

- **The damaged overlay.** Four copies of `program-overlay`: its `overlay/overlay.json` cut off in the middle, empty, with an unknown version, and with
  one changed value. Play M1 with each. The program must start, the script must pass, and the report's line `customisations` must say `set aside` or
  `unreadable`, except for the changed value, where it says what is in force.
- **Owns** `<out>`, and for the switch `renderer/shell/k2_reference/rehearse.py` and `tests/test_k2_rehearse.py`. **Model:** Astra or a Claude subagent for the
  switch, none for the plays. **Never** change a reference script, an overlay of `overlays/` or the judge.
- **Needs.** GPU, S3-10. **Size.** Medium. The machine time is not measured for all eleven; the driver holds back each press until the picture stands.
- **Accepted when** every play ends with the last line of the table, the judge exits 0, and the four damaged overlays are reported as stated.
- **Stop** when a script and the program disagree on what is right. A reference script is changed only by the integrator: run 2 was judged by it.
- **Fits** the night command; the change to `rehearse.py` fits a Claude subagent or Astra.

### S3-15 The frame rate: quick look and gate rows

- **Goal.** The heaviest row meets the bars on the owner's machine with everything on the screen; the gate rows play without a fault.
- **Why.** It is the plan's fourth exit criterion. Since 31 December 2026 the look of two minutes decides, and the long runs are dropped.
- **The quick look,** from an administrator PowerShell in front on the desktop, on mains power, with nothing else running. The two `--declare` are statements
  of the person at the machine: ask first, and write `off` and `false` only when they said so.

  ```powershell
  python -B tools/perf/d02/presentmon_run.py check
  python -B tools/perf/d02/presentmon_run.py run --row RPI79 --short-trace --runs 1 --state wj-ia-300 --foreground --declare overclock=off --declare frame_generation=false
  ```

- **How to read it.** The tool was written for the long runs, so it never says `met` here, and it exits 3 also when all is well. Judge by the line
  `D02_PM_GATE`:

  | `verdict` | Means for the quick look |
  | --- | --- |
  | `insufficient` with only `insufficient-runs`, `short-trace` and `state-overridden` as reasons | The bars were met: it is asked for more runs only after the bars have held |
  | `not-met` | A bar was missed. The bars: at least 30 fps on average, a 99th percentile of at most 33.3 ms, at most 7.0 GiB of video memory |
  | `invalid` | The run says nothing. Its reasons name what was wrong; repeat it once |

  The tool lets a 99th percentile of up to 33.4 ms pass. Write the number into the record, not only the verdict.
- **The gate rows, once each, for their function.** Their three cold runs of 192 seconds belong to the dropped long runs. One pass shows that the script
  plays, the panes are right and no graphics driver event comes:

  | Row | Script | Command: `python -B renderer/shell/gate_d02.py --foreground --row ...` |
  | --- | --- | --- |
  | One view, tint, sweeps | `gate-g1` | `G1 --out work/stage3/r1/gate/g1` |
  | Two views, all line layers | `gate-g2` | `G2 --out work/stage3/r1/gate/g2` |
  | Two views, most certificate points | `gate-g3` | `G3 --out work/stage3/r1/gate/g3` |
  | Chain and slice | `gate-g4` | `G4 --out work/stage3/r1/gate/g4` |
  | Chain and raw view | `gate-g5` | `G5 --out work/stage3/r1/gate/g5` |
  | Ring sheet and chain | `gate-g6` | `G6 --out work/stage3/r1/gate/g6` |
  | Hopf rings and chain | `gate-g7` | `G7 --out work/stage3/r1/gate/g7` |
  | Simulation matrix held | `gate-g8` | `G8 --out work/stage3/r1/gate/g8` |
  | G1 with Local | `gate-g9` | `G9 --out work/stage3/r1/gate/g9` |
  | Three panes | `gate-g10` | `G10 --out work/stage3/r1/gate/g10` |
  | Three panes, the heaviest case | `gate-g11` | `G11 --out work/stage3/r1/gate/g11` |
  | Full chrome and preview | `gate-d11` | `D11 --out work/stage3/r1/gate/d11` |
  | Full chrome, four panes | `gate-d24` | `D24 --out work/stage3/r1/gate/d24` |
  | Pan at 16 times zoom | `gate-d13` | `D13 --out work/stage3/r1/gate/d13` |

  The scripts `gate-g5s`, `gate-g7t`, `gate-g10s`, `gate-g11s` and `gate-rpi79` have rows only on the PresentMon route: the command of the quick look with
  `--row G5S`, `G7T`, `G10S`, `G11S` or `RPI79`. The pieces that each chart shows are counted by
  `python -B renderer/shell/gate_d02.py --occlusion --out work/stage3/r1/gate/occlusion`.
- **Three looks more,** each the quick look's command: once with a heavy customisation overlay in force (the overlay's own condition in
  [k2-plan.md](k2-plan.md)), once with a solver's own shader at its ceiling, and once on the RTX 4070 Laptop GPU if the round runs on another card. For the
  first two the tool has no switch when this page is written; K2's art step adds it with the row that it measures.
- **Owns** `work/stage3/<round>/gate/` and the tool's own `work/gate-d02-pm/`. **Model:** none, the night command plays; a Claude subagent reads the lines.
  **Never** declare what nobody has said, change a setting of the graphics card, or give a number without the card's name.
- **Needs.** GPU, S3-10, an administrator PowerShell, PresentMon 2.6. **Size.** Small. The quick look takes about two minutes; a `gate_d02.py` row measures for
  60 seconds after 10 of warm-up, and a row at `deep-2` opens slowly, since 3,321 twists are replayed.
- **Accepted when** the quick look's line, the graphics card, the driver and the display stand in the round's entry with the bars met, and every row has
  exited 0 or has its row in the ledger.
- **Stop** at a graphics driver event (`presentmon_run.py` exits 6, or a reset in the Windows log): nothing more is measured until its cause is known.
- **Fits** the night command, as its first two parts.

### S3-16 Play the catalogue and the journeys

- **Goal.** Every catalogue entry with a stated outcome and every journey has been played on the round's build and has a result.
- **Why.** It is what makes round 1 the full sweep: S3-12 to S3-14 play what somebody thought of while building.
- **Order.** (1) Lane A of the player (S3-05), headless. (2) Journeys marked `headless`. (3) Lane B and the journeys marked `runner`, through the sharded
  workflow (S3-06). (4) Journeys marked `gpu`, in the night command.
- **Commands.**

  ```bash
  python -B tools/stage3/build_scenarios.py --check
  cargo test --release --locked --offline --manifest-path renderer/bridge/Cargo.toml -p c600-shell-host --test stage3_catalogue
  gh workflow run stage3-window.yml --ref <branch> -f set=all
  python -B tools/stage3/play_window.py --round r1 --runs gpu
  ```

  The last three exist only after S3-05 and S3-06.
- **Owns** `work/stage3/<round>/results.jsonl` and the logs beside it. **Model:** a Claude subagent for the lanes A and runner, none at night. **Never** change an
  outcome of the catalogue to what the program does: that is a decision with a source (S3-01).
- **Needs.** S3-03, S3-05 and S3-10; the runner and the GPU for their lanes. **Size.** Medium.
- **Accepted when** `results.jsonl` has one line for each of the 1,776 command scenarios, 1,247 row checks, 83 read checks and every journey; the counts of
  each `result` stand in the round's entry; each `not as stated` has its row in the ledger; `not played` is grouped by reason; and no item is left over.
- **What is left over.** An item of the 411 is checked when a script, journey, test or hand part that checks it was played in this round. If all its checks
  were `not played`, it is left over, and the integrator places it the same day: into `next_night`, if the reason has gone; as a hand part into S3-17, if no
  script can reach it; or into the ledger's `without_check`, by S3-03's rule. Round 3 does not begin while one is left over.
- **Stop** when more than one scenario in five is not as stated in a context: the set-up of that context is wrong. Look at five by hand first.
- **Fits** any agent for the lanes A and runner; the night command for the rest.

### S3-17 The parts that need a hand

- **Goal.** The owner tries what only real hands show: mouse, keys, drag, hover, Esc, radial menus, resizing, reading in motion.
- **Why.** Injected input proves nothing about Windows input. The sitting has 57 such parts.
- **Command,** from an administrator PowerShell in front on the desktop. It opens each window, asks, and saves after every answer:

  ```powershell
  & tools\perf\d03\sitting.ps1 -Only hand-input
  & tools\perf\d03\sitting.ps1 -Resume <stamp> -Only hand-input
  ```

- **Before it,** the integrator takes out the parts that K2 has overtaken, and adds one part for each new thing with no script: the user shader's editor,
  the scripts that set filters, the styles of the art round. The rows are generated: `python -B tools/perf/d03/make_rows.py`, and `--check`.
- **What else the owner looks at,** ten minutes, with any solve: is something slow, does something jump, is something unreadable? Each answer is one row in
  the ledger, in the owner's words.
- **Owns** `tools/perf/d03/make_rows.py` with the `rows.json` that it writes, and `work/d03-sitting/<stamp>/`. **Model:** Claude Opus prepares and writes up; the
  answers are the owner's. **Never** answer in the owner's place, and no picture or log of the sitting leaves the machine.
- **Needs.** GPU, and a person for about 2 h 45 min (the README's estimate); it can be cut into sittings with `-Resume`. **Size.** Medium.
- **Accepted when** every part has `p`, `f` or a note, and each `f` has its row with the steps as its reproduction.
- **Stop** when the owner has had enough: the rest stays open and is named in the round's entry.
- **Fits** the owner, with an agent that prepares and writes up.

### S3-18 Screen the pictures

- **Goal.** The runner nights' pictures are looked at once, cheaply, and the odd ones by a stronger reader.
- **Steps.** (1) Fetch the pictures within a day, since they are deleted then: `gh run download <run id> --dir work/stage3/r1/pictures`. (2) One batch of the
  screening script (S3-08); the integrator reports the estimate that follows from its cost. (3) The rest, within the night's limit. (4) Give each picture
  marked `look at this` or `cannot tell`, with its scene's name and what it should show, to a Claude subagent, at most 20 at a time. (5) What that reader
  confirms becomes a finding with the scene's script as its reproduction.
- **Why.** Clipped, overlapping or empty things are seen by nobody else on a runner.
- **Owns** `work/stage3/<round>/pictures/` and the verdicts beside them. **Model:** `gemini-4-neon` for the first look, a Claude subagent for the second.
  **Never** a picture from the owner's machine, whatever it shows.
- **Needs.** Headless; paid within the cap of S3-08. **Size.** Small.
- **Accepted when** the planted pictures were found, every picture has a verdict or stands in the list `not screened`, and every flag has a finding or one line
  why not.
- **Stop** at the night's limit, and when the planted pictures were missed twice.
- **Fits** the two models above; the integrator starts the paid part.

### S3-19 Explore under a cap

- **Goal.** Find what neither a script nor a journey reaches, by letting an agent use the program with a purpose.
- **Why.** Scripts find what somebody expected to break.
- **Charters,** one for each agent, with one sentence each: (1) build a block and change your mind three times; (2) use only the keyboard; (3) write a
  small tool and make every mistake a beginner makes; (4) go into Jumble with a protected block and come back; (5) open, close, crash and reopen in odd
  places; (6) make the window small, the text large, the theme dark; (7) import somebody else's log and overlay; (8) read a filter somebody else saved.
- **One small program first.** Nothing plays a charter today: `renderer/shell/d03_agent.py` and `solve_test.py` play ADR-D03's units only. Make
  `tools/stage3/explore.py`, with a test on fakes: it takes the agent's next steps (at most six), adds them to the steps so far, plays the whole list from
  a fresh start through S3-05's `play_window.py`, and gives back the screen's record of the last steps. So every observation comes with the script that
  shows it. Take the messages' form (screen out, keys in, a refused reply asked for once more) from `d03_agent.py`.
- **Where.** A chrome-only charter (2, 3, 6, 7) can run on a runner; the others need the GPU.
- **Caps, in `explore.py`.** Two charters at a time; 60 steps and 45 minutes for each; no second try. In the subscription, no API.
- **It returns** at most ten observations for each charter, each with the script that led there. An observation is not a finding until that script has shown
  it a second time.
- **Owns** `tools/stage3/explore.py`, `tests/test_stage3_explore.py` and `work/stage3/<round>/explore/`. **Model:** Claude subagents, two at a time.
  **Never** beyond the caps, and never on a solve of the owner's.
- **Needs.** S3-05, and S3-16 first, so that no one explores what a script has already shown broken. **Size.** Medium.
- **Accepted when** each charter has been played once and each observation has been replayed or struck out.
- **Stop** when two charters in a row bring only what the ledger already has: the program is explored as far as this method reaches.
- **Fits** the subagents above; Astra or `gemini-4-neon` for a charter that Claude has played without result.

## 5. Every day of stage 3

### S3-20 The daily triage

- **Goal.** One ledger says what is broken, how bad it is, how to see it, who has it and what became of it.
- **Why.** Three nights, a workflow and several agents report the same fault in different words.
- **File.** `docs/progress/1.0/stage3-ledger.json`, format `magic600-stage3-ledger/1`, written by the integrator only, public: no path, no name, no log text.

  | In `rounds` | Holds |
  | --- | --- |
  | `round`, `commit`, `build` | Which round, on what |
  | `machine` | Windows version, graphics card, driver, display size |
  | `parts` | For each package: `passed`, `failed` or `not run` with the reason, the counts, and the command |
  | `put_off` | Questions and checks that the integrator left out of the round, by name |
  | `next_night` | What the next night plays: names of scripts, journeys, catalogue entries and K2 tasks. The night command reads it |

  | In `without_check` | Holds |
  | --- | --- |
  | `item`, `reason`, `by` | An ADR item or framework row that has no check, why, and who decided it (S3-03). `build_scenarios.py --gaps` reads this list and refuses an unknown item or an empty reason |

  | In `findings` | Holds |
  | --- | --- |
  | `id` | `F-001` and on; never used twice |
  | `what` | One sentence: what happens, and what should |
  | `where` | The command, the panel or the file, and the module that owns it |
  | `scenario` | The catalogue entry, journey, script or sitting row that showed it |
  | `build` | The build on which it was seen |
  | `reproduction` | The command of a script that fails, or numbered steps; empty means `unconfirmed` |
  | `weight` | `blocker`, `major` or `minor`, by the plan's section 8 |
  | `state` | `unconfirmed`, `open`, `in repair`, `repaired`, `same as F-...`, `owner decides`, `left by the owner`, `no fault` |
  | `repair` | The commit, and the check that failed before it and passes after it |

- **Steps, once a day,** in this order. (1) Read the night's summary, the workflow's report and the agents' returns. (2) Same place and same wrong thing: one
  row. (3) Without a reproduction: one agent tries for an hour, then the row rests. (4) Weigh it by its consequence, not by its look: lost data, wrong
  results, a crash, a crossed human-solve boundary and what ordinary use meets come first. (5) Give each module's open blockers and majors to one agent
  (S3-21). (6) Minors go to the owner's list, once a round, in one card. (7) Write `next_night`.
- **Why the file has no code yet.** The catalogue's test shows how such a file is checked. The first triage adds `tests/test_stage3_ledger.py`: the form,
  ids used once, a `repaired` row with its check, an `open` row with its reproduction, no path in any text.
- **Needs.** Headless. **Size.** Small, every day. **Accepted when** nothing that a report named is missing from the ledger, and the two lists (repairs of
  the day, `next_night`) are written.
- **Stop** taking in new minors when more than ten blockers and majors are open.
- **Fits** the integrator. A subagent may merge duplicates and propose weights.

### S3-21 Repair one fault

One package for each row, or for the rows of one module. Fill in the first line and hand it over with the rest.

- **The row:** `F-...`, its reproduction, its module, the files that may change (three to five), the files that may not, the check for the area.
- **Goal.** The reproduction passes, and nothing else changes.
- **Why.** Stage 3 ends only when no blocker and no major is open, and a hasty repair late in the stage costs more than the fault did.
- **The seven measures** of the plan's section 7, as they bind you:

  | Measure | What you do |
  | --- | --- |
  | 1. Find faults in K2 | If the row was known in K2, say why no check held it: that check is missing |
  | 2. Reproduce first | Run the reproduction before you change anything. It must fail. Keep its output |
  | 3. Triage once a day | Repair only your row. What you see beside it is one line to the integrator |
  | 4. Repair in parallel | Your module is yours alone. A file outside it: stop and ask |
  | 5. Two tries | A second try that fails ends your work. Write down both ideas and what they showed. A model that did not try gives the diagnosis, then the solver of `AGENTS.md` "Escalation" |
  | 6. No feature, no refactor | The narrowest place that is responsible. If the structure is at fault, and the same kind of fault has come twice, say so instead of patching |
  | 7. The owner's machine at night | You do not have it by day. A repair that needs the window waits for the night's list |

- **Steps.** (1) Reproduce. (2) One sentence: the cause, and what proves it. (3) For saves, concurrency or recovery, write the test of what must never happen
  first. (4) Repair. (5) The reproduction, then the area's checks from `AGENTS.md` "Verification". (6) Add the reproduction to where it is played from now on:
  a test in the module, a script in `renderer/shell/d02_scripts/`, or a journey. (7) One read by somebody who did not write it, if the path is critical.
- **Commands.** The reproduction; for a Rust crate `cargo test --locked --offline -p <crate>` in `rust/`; for the shell its Python test and its script.
- **Needs.** What the reproduction needs. **Size.** Small; if it is not, say so before you begin.
- **Accepted when** the check failed before and passes after, both outputs are named in the commit message, the area's checks pass, and the read has no open
  blocker or major.
- **Stop** after two tries, at a frozen contract, or when the reproduction does not fail on your commit: then the row goes back as `unconfirmed` with your
  output.
- **Fits** one agent for each module: Claude subagents and Astra; `gpt-6.2-sol` for text and layout.

## 6. Rounds 2 and 3, and the end

### S3-22 Round 2

- **Goal.** The repairs hold, they broke nothing beside them, and the blind spots of round 1 are played.
- **Why.** A repair is a change like any other, and round 1 has shown where the catalogue does not look.
- **What is played** on a new build (S3-10 again):

  | Set | How it is chosen |
  | --- | --- |
  | Everything that was not green in round 1 | From `results.txt` and the ledger |
  | What a repair touched | For each changed file its module's window group (S3-12), its reference script (S3-14), its catalogue context and its journeys |
  | A random fifth of the rest | Drawn with the round's commit as the seed, so that it can be drawn again |
  | New journeys | The writer (S3-03) gets the findings of round 1 and writes at most 20 for what they have in common |
  | The headless regression | S3-11, steps 1 and 2; step 3 for the changed crates, since round 3 runs it whole |
  | The quick look | S3-15's first command, if `renderer/` or `rust/c600-display` changed |

- **The draw:**

  ```bash
  python -c "import pathlib,random,subprocess; r=random.Random(subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip()); n=sorted(p.stem for p in pathlib.Path('renderer/shell/d02_scripts').glob('*.json') if not p.stem.startswith('gate-')); print(sorted(r.sample(n,len(n)//5)))"
  ```

- **Needs.** As round 1. **Size.** Medium: one night and one day.
- **Accepted when** every repaired finding is green on the new build, each new red one is in the ledger, and no blocker is without an agent.
- **Stop** when more new blockers appear than were repaired: something structural is wrong, and the integrator decides before round 3.
- **Fits** the night command; the integrator chooses the sets.

### S3-23 Round 3

- **Goal.** The full regression passes on the release candidate.
- **Why.** Rounds 1 and 2 ran on builds that have changed since; only a run on the candidate says anything about what is released.
- **Before it.** No open blocker or major; no item left over (S3-16); the owner has decided on the minors; the candidate's commit is named and nothing more
  goes in.
- **What is played.** S3-10 to S3-16, whole, on one build: the 19 gate scripts and every slow suite of S3-11 too, with the lattice runs started first. S3-17
  only for what changed since the owner tried it.
- **If something is red.** A blocker or major starts round 4: only its area is repaired and played again, on a new candidate, together with the quick look
  and S3-11's first step. After round 4 the owner decides. There is no round 5.
- **Needs.** As round 1. **Size.** Medium: one night, one day, and the lattice runs in the background, up to 30 hours by their own notes.
- **Accepted when** all four lines of the plan's section 2 that do not need the owner are true on this one build.
- **Stop** at the second blocker: end the night's list, but do not begin a repair before the triage has seen both.
- **Fits** the night command and the integrator.

### S3-25 The exit record

- **Goal.** One page from which the owner can sign, or say what is missing.
- **Why.** The release is the owner's decision, and it needs what holds and what was not looked at in one place.
- **File.** `docs/progress/1.0/stage3-exit.md`: the plan's five exit criteria, each with `holds`, the build, the command and the count; what was not run and
  why; the slow suites, each with its result on the candidate; the items without a check, with their reasons; the graphics card of the quick look and its
  three numbers; the open minors with the owner's decision; what stage 3 does not show (long sessions, other graphics cards, macOS and Linux).
- **Commands.** The numbers come from the ledger. Before it is handed over:

  ```bash
  python -B tools/stage3/build_scenarios.py --check
  python tests/test_agent_rules_sync.py
  python tools/wiki/lint.py
  ```

- **For the owner** one page in Chinese, in chat and not in the repository (`CLAUDE.md`), and one question: is this the release?
- **Needs.** Headless. **Size.** Small. **Accepted when** each `holds` names a result that a second person can find, and the owner has answered.
- **Stop** when a criterion holds only with an explanation: it does not hold.
- **Fits** the integrator. The wiki records the milestone afterwards.

## 7. For stage 4

Not a package of stage 3. By the owner's decision of 26 November 2026 stage 3 is acceptance and bug fixes, and stage 4 packages and releases
([decision](../../wiki/decisions/owner-decisions-2026-11-26-release-order.md)). So nothing here is built in stage 3, and stage 3's exit does not wait for it.
The text is kept for stage 4; the number S3-24 is not used again.

### The package on a clean Windows

- **Goal.** The program that stage 4 will release starts and works on a Windows that has never seen a developer's tool.
- **Why.** A missing library is found by the first stranger if nobody looks before. The repository has no packager
  for 1.0: `packaging/` belongs to 0.3, and `tools/release/language_package.py` covers the language product only.
- **Part 1, headless: what belongs into it.** Write `docs/progress/1.0/package-inventory.md`: each file or folder, where it comes from, its licence, why it
  is needed. Start from the ten parts that `renderer/shell/build_product.py` lists and from the layout that
  `renderer/shell/k2_reference/program.py` makes (build, engine, runtime, without logs and records). In it: Andrey Astrelin's credit for Magic Puzzle
  Ultimate first, `CREDITS.md`, `THIRD_PARTY_NOTICES.md`, `licenses/`, the notices of Godot, .NET and the Rust crates; the research library and the
  research archive's checkers (CT-LB5-12). Not in it: Managed DirectX, the stage records, the theory book, debug files, logs, test fixtures, any path of the
  machine that built it.
- **Part 2, a start without tools.** Today `launch.py` starts the program: it runs the Godot engine on the shell's project and names the core, the host, the
  runtime and the assets in `M600_*` variables. A stranger has no Python. Either a small `Magic600Cell.exe` sets the same names to the folders beside it
  (`FIXED_ENV` and `command` in `renderer/shell/k2_reference/unit.py` are the list), or the shell finds its parts by itself. The integrator chooses; it is a
  change on a critical path, made after stage 3 has accepted the program, so the reference scripts (S3-14) are played once more on it. It also needs the
  place of the user's data and the sentence for each missing part.
- **Part 3, the packer.** `tools/release/package_product.py`: a build in, one folder and its ZIP out, with a list of SHA-256; the same input gives the same
  list. `--check <folder>` compares a folder with the inventory and fails for a file too many or too few, for a private path in any file, and for a DLL that
  may not be given away. Tests in `tests/test_package_product.py` with a small made build. No signing: a key is the owner's matter.
- **Part 4, the clean machine.** Windows 11 without development tools: a fresh virtual machine or a GCP Windows instance (Spot, with `--max-run-duration`,
  after the owner's word; `tools/cloud/README.md` has the way). Without a graphics card this shows the start and the messages, never the picture or the
  speed. On it, with the network off:

  | Check | Passes when |
  | --- | --- |
  | Unpack into a folder with a space and a letter outside ASCII in its name; start by double-click | The window opens, or one clear sentence says what the machine lacks |
  | Start without the C++ runtime, without .NET, and on a machine without a usable graphics card | The sentence names what is missing; no silent end |
  | New solve, ten turns, close, start again | The solve is there, with its ten turns |
  | Safe mode by its key | It starts; the overlay stays untouched |
  | A 0.4 database is imported | The importer reads a copy; the original's bytes are the same after it |
  | Two starts at once | The second says that the solve is open |
  | A user without administrator rights; the program folder read-only | It starts; what it writes lies in the user's own folder |
  | Remove the folder | Nothing of the program is left but the user's own data, and the page says where that is |

- **Needs.** Parts 1 and 3 headless, with a Windows build for the last test; part 2 Windows; part 4 a clean Windows, then once the owner's machine for
  the picture.
- **Size.** Large: four packages. **Accepted when** `--check` passes on the candidate's folder and turns red for a planted path and a planted DLL, and every
  line of part 4 has its result, with its build.
- **Stop** when a component's licence does not clearly allow passing it on: leave it out and ask. Nothing is uploaded or published here.
- **Fits** Astra for the start and the packer; a Claude subagent for the inventory and the checks.
