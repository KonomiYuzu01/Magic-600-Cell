# K2: the plan

Status: the owner's K2 order of 27 November 2026 (recorded in `adr-d02-build-framework.md`, "K2's order"), with the
owner's additions of 7 and 11 December 2026. This page is the basis of K2's opening card in step 2, which names K2's lines
and puts the open items below to the owner once. It replaces the K2 part of the order of 26 November 2026
(`docs/wiki/decisions/owner-decisions-2026-11-26-release-order.md`, decision 5): the wiring comes before the art, and
two solver-agent runs replace the one full run. No Codex plan check under the sprint rules. The wiki records both
owner decisions (`docs/wiki/decisions/owner-decisions-2026-12-07-k2-plan.md`).

## What the owner set on 7 December 2026

- Run 2, at full volume, must pass the first time. It confirms and does not discover: every task it measures has been
  shown to pass before it starts. The measures are under "Run 2 passes the first time" and go on K2's opening card.
- A rehearsal runs before run 2.
- Both formal solver-agent runs, run 1 and run 2, run locally on the owner's machine.
- A second wiring round follows the art and refinement round.
- The art and refinement round is K2's largest step and gets the most depth.

## What the owner set on 23 December 2026

[Decision](../../wiki/decisions/owner-decisions-2026-12-23-final-sprint.md). Where it differs from the text below, it wins.

- Before K2 starts, the owner finishes step 1 and reads a study of Hyperspeedcube 2.0 against ADR-D03. The study's
  proposals are candidates for K2's steps; ADR-D03 stays frozen. K2 then waits for the owner's word.
- Astra takes the work this plan gave to Fable: the solver-agent hand-over packet and the check of the driver and the
  prompts.
- The full frame-rate gate, run 1 and run 2 run on the owner's RTX 4080 Super machine. The thresholds are unchanged,
  the evidence names the GPU, and an acceptance script that takes `-Adapter` gets the adapter's full name.
- The study is done ([comparison](k2-hsc-comparison.md)), and the owner put its ten candidates H1 to H10 into the steps below
  ([decision](../../wiki/decisions/owner-decisions-2026-12-23-k2-candidates.md)). An unbuilt row refuses in plain words without K2's row name, and camera and
  view-filter steps stay outside both histories in 1.0.
- Done before that gate: `tools/perf/d02/gate_conditions.py` holds a stock memory clock for each GPU, with a test: 8001 MHz for the
  RTX 4070 Laptop GPU and 11501 MHz for the RTX 4080 SUPER, the maximum that this machine's driver reports (`nvidia-smi`, 24 and
  25 December 2026). A GPU without a value is refused. `renderer/acceptance/finalize_run.py` expects the RTX 4080 SUPER unless
  `--adapter` names another card. The thresholds are unchanged.
- The two formal runs together have ceilings of USD 100 (Claude Platform, Opus 5.6), USD 50 (Gemini API) and 7,000 ChatGPT Credits
  (Astra), split 1:4 between run 1 and run 2, under hard caps in code and after one reported estimate (owner, 27 December 2026:
  [decision](../../wiki/decisions/owner-decisions-2026-12-27-solver-runs.md)).

**K2 started on 24 December 2026** (owner: [decision](../../wiki/decisions/owner-decisions-2026-12-24-k2-start.md)): step 1 is done, with no Nexus cards.

## What the owner set on 24 December 2026

[Decision](../../wiki/decisions/owner-decisions-2026-12-24-k2-planning-first.md). Where it differs from the text below, it wins.

- A1 to A3 end in one private web page with animated drawings, and the owner picks on it. Step 3 was to start only after that; later the
  same day the owner let the part that no pick affects start at once, P0 and P1 first, then P2, P3, P8 and C1 side by side
  ([decision](../../wiki/decisions/owner-decisions-2026-12-24-k2-wiring-now.md)). Icons, layout, look and wording wait for the picks.
- What the owner picks goes into the program in step 5, after run 1 and together with the art round and the suggestions that the run gives;
  it is not part of wiring round 1 (owner, later the same day). Wiring round 1 therefore keeps the look that the program has now.
- A small part of the wiring follows the picks and comes before run 1 (owner, the same evening): it prepares for the new tools and programs
  that later steps use, and it lets the solver agent run properly. The integrator reads the first as the command rows, data and slots that the
  picked controls need, without their look, and the second as the driver, its tools, the fixture generator, the level cards and the
  checker's private route.
- The same part also prepares the large round of changes that follows run 1 (owner, 24 December 2026, later that evening): it leaves the
  interfaces and hooks that the round needs. The integrator reads this as: the layout, the look and the controls can then change without
  another change to the host, the command layer or the formats below them. The list of hooks is written when the picks are in and show
  what will change.
- The round holds two to three times the content of ADR-D01's A1 to A4: [scope](k2-planning-scope.md).
- The page gives very detailed options for the icons, the cut in words, colour and material feel, and light fog and shaders. The render
  core draws the light fog and the shaders that the owner picks, each held to the frame-rate gate.
- The customisation layer is built together with wiring round 1, no longer after it.
- The film's script (step 11) waits until K2 is nearly over. Since 29 December 2026 it waits until stage 4 has released the program ([decision](../../wiki/decisions/owner-decisions-2026-12-29-film-and-styles.md)).
- The USD 100 of Claude credit pays only part of the solver agent and is spent sparingly: a fixed, cached prompt prefix, the batch price for
  judgements that need one answer, a higher effort only for units that failed, and one measured unit before the estimate.
- The expert level of both runs is two long units of its own, one per puzzle ([decision](../../wiki/decisions/owner-decisions-2026-12-24-solver-run-expert.md)):
  requirements and thresholds are in [k2-expert-units.md](k2-expert-units.md). A standard solve passes with at least 95% of its factors
  prepared by the solver's own scripts, at most 900 commits and at most 100 hours of a person's time (owner). Before run 1 they need views
  that a script draws, long units in the driver, and a test of how many factors one preview can hold.
- The owner's picks are in (25 December 2026: [decision](../../wiki/decisions/owner-decisions-2026-12-25-k2-picks.md)): [k2-picks.md](k2-picks.md) says what goes
  into the wiring now and what waits for step 5. Functions that are not built are not shown, and everything that is there gets its backend.
- Every level of both runs, the short tasks included, also judges how the program feels to a real person who has just entered it, and gives its
  suggestions from there (owner, 25 December 2026: [decision](../../wiki/decisions/owner-decisions-2026-12-25-solver-run-first-feel.md)).
  The working form is [k2-first-feel.md](k2-first-feel.md); the suggestions feed step 5. They mainly propose changes to the ADRs, the UI and the UX,
  large ones included (owner, 28 December 2026: [decision](../../wiki/decisions/owner-decisions-2026-12-28-solver-feedback.md)).

## The steps, in order

0. **Entry.** K2 starts when ADR-D03 and LP6 are both done. LP6 froze on 6 December 2026. Before step 3, a backend
   inventory lists each part as built, partly built or not built, with its measured cost. The [inventory](k2-backend-inventory.md)
   of 24 December 2026 has the parts; the costs are not measured yet.
   By the owner's decision of 9 December 2026, no K2 work starts before the owner has finished step 1
   ([decision](../../wiki/decisions/owner-decisions-2026-12-09-k2-waits-for-taste-lab.md)).
1. **Reduced Taste Lab** (the owner): about 250 class A and 250 class B images in the rating window. It gives the
   private picks and the brief that K2's art script may read (`taste-lab-reduced-plan.md`).
2. **A1 to A4 for each K2 line**, ending in K2's opening card.
   - It writes the art script and the list of data still to wire, from the picks and the art hooks of ADR-D02
     (`adr-d02-art-hooks.md`) and ADR-D03.
   - It fixes the benchmark. Run 1 and run 2 use the same benchmark.
   - It writes a reference script for each benchmark task.
   - One reference script mixes twists, camera, layout edits and past states, and checks that each history changes only its
     own domain (H6 of the [comparison](k2-hsc-comparison.md)).
   - It asks the API questions for both runs once.
   - The front-end designer and the interaction artist return.
3. **Wiring round 1** (the greybox): the product shell on the real backend, solve flow first.
   Its design and packages: [plan](k2-wiring-1-plan.md).
   - The six usable flows run end to end, each control a command-table row. What the flows do not use stays on
     sample data.
   - Hand-offs: ADR-D02's build framework and Astra round 1 (`adr-d02-astra-round-1.md`), LP6's exit packet
     (`language-lp6-exit-packet.md`), the IR freeze packet (`language-ir-freeze-packet.md`), and ADR-D03 (the gap
     list rows marked K2 in `adr-d03-a1-gap-list.md`, and ADR-D03 itself once the owner's A4 picks are in).
   - The friction and issues of ADR-D03's runs (private record) are fixed here as product defects, each with a test,
     never by coaching the agents. The acceptance re-run's issues R1 to R10
     ([decision of 9 December 2026](../../wiki/decisions/owner-decisions-2026-12-09-d03-acceptance.md)) come first, and R6
     before any further agent run.
     The device sitting's 26 look-only parts (`tools/perf/d03/sitting.py --only hand-look`) are checked in the same
     round, from capture-workflow screenshots with a Gemini pre-check (owner, 9 December 2026).
   - From the [comparison](k2-hsc-comparison.md), each with its check: rows that work or say why, with Reset view wired (H1);
     closing the program and continuing the same solve (H2); nothing lost without a word (H3); refused turns (H4); the
     keyboard (H5); filters on real data (H8); visible long operations (H9).
   - The minors that the reads of ADR-D03's track fixes deferred until after the re-run (pull requests 493, 494 and
     495) go into this round's fixes:
     - `FixEscapeDoesOneThing` and `F5Minors` check the source's shape or a comment, not the behaviour;
     - the ShortcutSheet.cs pin (its hash and line count) is brittle;
     - `Unavailable` in RowsC.cs does not test sample mode itself;
     - `revealedAt` holds until the next caret signal, and TextEdit's caret signal is still deferred;
     - `EchoSince` keeps its count across a console re-mount and carries echo lines while the console panel is hidden
       or scrolled;
     - a stray sentence in `Execute`'s doc comment, and a doc comment above the wrong member;
     - Look Lab's `LabFrame.cs` keeps the Escape pattern that track A fixed in the shell;
     - no lane mounts a JumbleHost, so the host's own naming of the cap is checked on Windows only.
   - Comments that still call route B provisional ("accepted for now", pending the three owner-machine checks) are
     brought in line with its revision (`docs/architecture/1.0/renderer/ADR-R01-route-b.md`) when this round next
     edits their files: `renderer/core/include/sa2_interop.h`, `renderer/shell/project/CoreSurface.cs` (which also
     says the surface was never launched) and `renderer/bridge/host/src/lib.rs`.
   - Done when the six flows and every reference script pass.

**With wiring round 1: the customisation overlay** (owner, 11 December 2026:
[decision](../../wiki/decisions/owner-decisions-2026-12-11-customisation-overlay.md); built together with step 3 since
24 December 2026). It is done before run 1 and carries no number, so the step numbers here keep their meaning.

- Three zones. The kernel (engine, checkers, model files, policy table, session store) is read-only and checked by
  digest at startup. The product zone (layouts, panels, menus, command presentation, themes, keymaps and the built-in
  modules written in `.6cs`) changes only through one versioned overlay, and one key starts without it (safe mode).
  The user zone is the solver's own. Every overlay write is previewed, confirmed and undoable.
- It builds on the data layouts, the command layer's layout history and keymap, the design tokens, the script
  customisation routes, the policy table's `forked_built_in` class and ADR-D01.4.
- It builds:
  - the library's layout, density, keymap and theme functions on the command layer's rows;
  - the overlay file, its damage handling and safe mode;
  - forking and reverting a built-in `.6cs` module;
  - a solver's own view in a panel slot, with the second batch of script customisation;
  - the kernel's startup digest check and the overlay's digest in run and evidence records;
  - ADR-D01.4 enforced against overlays, with the safe-mode entry protected.
- No new effect, IR version or policy row; shaders still compile offline.
- Its cost is kept down (owner, 11 December 2026): one pull request, checked by CI's fast tier and the sprint read
  only; no Codex, Gemini, GCP or API spend; one builder at a time; the existing checks run with an overlay and in safe
  mode instead of a new suite; no sitting or run of its own. No part of it moves
  behind 1.0 (owner, 31 December 2026: [1.0's scope is not cut](../../wiki/decisions/owner-decisions-2026-12-31-adr-round.md)).
  Checks, model and effort are never cut.
- Done when the six flows and every reference script pass with an overlay and in safe mode, a damaged overlay never
  stops startup, and a frame-rate check with a heavy overlay passes on the owner's machine in the next sitting there.

4. **Run 1** (formal, on the owner's machine). Smaller, but an acceptance of the complete program on its backend: the
   six flows, Jumble on and off, research and the tool walk-through. It reports where the benchmark falls short and
   proposes refinements. It is run 2's dress rehearsal at small scale, with the same benchmark and driver. Every
   shortfall becomes a row with a test that reproduces it.
   - Before it starts, the program's parts for it are finished, and each of the eleven short tasks is played from start to end by a script in the real
     window. The remaining automatic judges may follow the run and judge from its kept record (owner, 28 December 2026:
     [decision](../../wiki/decisions/owner-decisions-2026-12-28-run-1-order.md)).
   - **Over since 29 December 2026.** All thirteen units are played and judged. The order of the work that follows is the owner's
     ([decision](../../wiki/decisions/owner-decisions-2026-12-29-after-run-1.md)): first the repairs, then the ADR changes of the picks and
     of the feedback, then colour and art with user shaders, and last the driver and the judges, which must be fail-safe for run 2's long
     tasks. The first three are steps 5 and 6 below; the last comes before step 7.
5. **Art and refinement** (the largest step).
   - First the delta wiring and its six-flow checks, then the art and refinement landing, then one full frame-rate
     gate. Each art candidate carries its measured look cost.
   - Paper and Graphite each get three styles of the whole window: conservative (the first-round picks), expanded and bold. The further, the more each component has an art form of its own, held in balance by design. The owner picks the
     directions on the second page of questions; no style is built before that (owner, 29 December 2026: [decision](../../wiki/decisions/owner-decisions-2026-12-29-film-and-styles.md)).
     Since 30 December 2026 the expanded and the bold styles have directions of their own: retro technology for Paper, terminal and
     industrial technology for Graphite ([decision](../../wiki/decisions/owner-decisions-2026-12-30-style-directions.md)).
   - It holds the former freeze rounds 3 and 4: two theme families with three scene looks each, the icon ADR, the
     H-03 motion table, the sound table after the G5 audition, signature moments, rewards, learning content and the
     text review (fewer words per screen).
   - Two fixed checks from the [comparison](k2-hsc-comparison.md): visibility, outlines and picking with all 259,800 stickers
     (H7), and a narrow dock at a large display scale in both themes (H10).
   - The art line uses no API until the owner says so.
   - The six render-core changes of ADR-D03 section 9 are accepted for K2
     ([decision of 9 December 2026](../../wiki/decisions/owner-decisions-2026-12-09-k2-render-core.md)). Each is
     built where K2 first needs it; a quick look measures them (owner, 31 December 2026: [decision](../../wiki/decisions/owner-decisions-2026-12-31-scripts-glsl-frame-rate.md)).
   - User shaders (owner, 27 December 2026), after run 1 and only in a solver's own views; Global and Local never take one, and they are
     off by default.
     - GLSL can be written directly in a `.6cs` stage and becomes the same checked definition (owner, 31 December 2026: [decision](../../wiki/decisions/owner-decisions-2026-12-31-scripts-glsl-frame-rate.md)).
     - A solver writes a stage in `.6cs`, never raw HLSL (LQ7, 6 November 2026). The checker, the HLSL generator and the core's run-time
       compile exist; the core's product frames do not run a user stage yet, and the shell has no entry for one.
     - First the vertex stage (an own 4D to 3D projection), then the fragment stage (colour), each with two or three examples to edit.
     - The picked light, fog and highlights are built-in shaders and not part of this item. The customisation overlay's rule that shaders
       compile offline stays for the overlay; a user stage compiles at run time with DXC (owner, 18 November 2026).
     - **Accepted under PHS.52** (owner, 29 December 2026: [decision](../../wiki/decisions/owner-decisions-2026-12-29-core-changes.md)):
       running user stages in the core's product frames, for one view at a time. It is not among the six changes above.
     - It is measured with the light and the fog by this step's quick look. If it fails there, it is not in 1.0.
     - **Ceilings** (owner, 27 December 2026). The program allows what the gate has measured, and nothing above it.
       - The row is `RPI79`'s workload with the built-in light, fog and highlights and one user view at its ceiling: 256 operations per
         vertex, 256 per fragment, loops of at most 8 rounds, two deep. If 256 fails, 128 is next, then 64. The two-minute quick look finds
         the value; the row's three formal runs are dropped (owner, 31 December 2026).
       - Known so far: a vertex stage of 9 and a fragment stage of 6 operations met the bars on the RTX 4070 Laptop GPU
         ([C9, U5](../../wiki/evidence/c9-sitting-results.md)). It ran at the 60 Hz refresh, so it shows no headroom. 256 has never run on a GPU.
       - The overdraw allowance of 108 was sized for a whole window. A view in a smaller pane needs a sizing of its own, or its stage stops.
       - Only the operations of RPI.70's first tier are open today. `sqrt`, then `sin`, `cos`, `exp2` and `log2`, open when their error rules
         are stated and tested.
       - A ceiling found on the RTX 4080 SUPER says nothing about a weaker card, so one quick look on the RTX 4070 Laptop GPU comes before the
         release.
     - Not in 1.0: textures, transparency, full-screen effects and compute stages.
   - **The crystal look** (owner, 27 December 2026), in three levels. The model is the crystal draft of the program's icon: real sticker shapes
     as tinted glass, ray traced, about three minutes for one still. A frame has 33 ms, so the program does not reach that picture in motion.
     1. In the solving scene the picked bright glaze stays in every view, Local near too: a sticker's colour is read at a glance.
     2. Local near in the looking scene (hold), and the display scene, get a real-time imitation: hard facet reflections, a
        slight colour split at the edges, thin parts clear and thick parts deep, a warm light at the centre against cool light outside, a
        little glow. No sticker is seen through another, and there are no inner reflections and no light beams. Global gets it in the
        display scene only.
     3. Stills are ray traced ahead of time at the draft's quality: the opening picture, the window after a whole solve, the README and the
        film's close-ups. A puzzle solved by its labels looks the same for every solver, so that window's still is a true picture; it is
        rendered in the program's own sticker colours, not in the draft's five. A solve by colours alone keeps its own picture with the
        pieces that are left. The tracer's source and inputs come into the repository with the first still that ships.
     - The owner picks from pictures of the real renderer. The imitation's look cost is measured like any other, and it passes the one full gate
       together with the other light. If it fails there, both scenes keep the glaze.
     - **Accepted under PHS.52** (owner, 29 December 2026: [decision](../../wiki/decisions/owner-decisions-2026-12-29-core-changes.md)):
       the imitation changes the render core and is not among the six changes above.
6. **Wiring round 2.** Its engine halves may be built while step 5 runs (owner, 27 December 2026).
   - It wires what step 5 added: new data, slots and refinement behaviour.
   - It wires the parts that run 2's benchmark touches and that still run on sample data.
   - It wires the second batch of script customisation, if that batch stays in 1.0.
   - It closes every row from run 1, each with its test green.
7. **Run 2's entry gate.** All of these hold on the build that run 2 uses:
   - every reference script passes;
   - the six flows pass end to end;
   - the quick look at the heaviest row meets the frame-rate bars on the owner's machine;
   - every row from run 1 is closed;
   - every visible row works or says why (H1, swept again);
   - the driver and the prompts are frozen, built only from tested modules, checked by Astra and dry-run on a free
     runner.
8. **Rehearsal** on GCP with subscription agents and no API: run 2's benchmark, prompts and driver at reduced scale.
   It must pass; otherwise the work returns to step 6. Its results are functional evidence only, and a cloud GPU
   never replaces the local gate.
9. **Run 2** (formal, on the owner's machine): full volume and constructive, until the whole benchmark passes. At
   most two fix-and-rerun loops follow, then the owner decides. Steps 6 to 8 aim to need none.
10. **Language revision window:** one owner card on the kernel-row, OV-5 and syntax or IR friction; whether `6cs-2`
    can sit beside `6cs-1`; renaming the identifiers that still end in `-draft`
    (`docs/wiki/decisions/owner-decisions-2026-12-06-d03-run-and-language.md`).
11. **Promotion scripts and tool installs.** No longer part of K2 or of stage 2 (owner, 29 December 2026: [decision](../../wiki/decisions/owner-decisions-2026-12-29-film-and-styles.md)): the film becomes a
    large production, and its complete script is set after stage 4 has packaged and released the program. Blender and Audacity are pinned and approved in one batch when the art round needs them.
    The film's concept script comes from the owner, and the film runs 3 to 10 minutes
    ([decision](../../wiki/decisions/owner-decisions-2026-12-10-promotion-film.md)).
12. **Freeze 2.5 and stage 2**, as soon as run 2 has passed (owner, 29 December 2026); step 10's card goes with it. UI/UX round 2 freezes ADR-D02's and ADR-D03's framework items and slot names. The
    owner signs off the twist menu.

## Less time for the frame-rate gate

Since 31 December 2026 the long runs are dropped altogether (owner: [decision](../../wiki/decisions/owner-decisions-2026-12-31-scripts-glsl-frame-rate.md)): the full gate of step 5 and of run 2's entry gate, and stage 3's
long-session run. The quick look below decides, with the same bars, wherever this plan says "full gate". What follows is the state before.

The owner asked on 27 December 2026 for shorter frame-rate tests. The bars, the three cold runs per row and the 180 s window stay.

Where the time goes (estimates of `presentmon_run.py`, from the pace of 27 November 2026 on the RTX 4070 Laptop GPU; not yet measured on
the RTX 4080 Super): a run at `deep-2` takes about 14 minutes, and about 10 of them are the reopen of its 3,321 twists and the check at
the close, which replays them twice more. The 14 PresentMon rows, eleven of ADR-D02 and three of ADR-D03, would take about 9 h 10 min that way.

In force now:

- While a look or an effect is being worked on, it gets one quick look at the heaviest row, about two minutes:
  `python -B tools/perf/d02/presentmon_run.py run --row RPI79 --short-trace --runs 1 --state wj-ia-300 --foreground --declare overclock=off --declare frame_generation=false`.
  It finds a costly effect early and is never gate evidence.
- The full gate runs only where this plan or an owner decision names it (step 5, run 2's entry gate, and the core change that run 1 needs:
  [26 December](../../wiki/decisions/owner-decisions-2026-12-26-wiring-priority.md)), once for everything that landed, and unattended.
  No single effect gets a full gate of its own.
- Every row but one runs at `wj-ia-300` (300 twists) instead of `deep-2` (owner, 27 December 2026).
  - The 14 rows then take about 3 h 33 min, and a run about 4.5 minutes.
  - The drawing load is the same: every view draws all sticker slots at 18,288,000 vertex evaluations a frame in either state, and on
    27 November 2026 the peak VRAM of two views was 0.29 GB in both.
  - `RPI79`, the heaviest combination, stays at `deep-2`, so a long solve is still measured.
  - What is lost: the other rows no longer show whether a long history slows a twist in their own views.
  - A dry run of `G5S` on the RTX 4080 SUPER on 27 December 2026 was valid, so the route works there (`insufficient` by design, never gate
    evidence). `D11`, `D13`, `D24` and `G7T` started, played and closed on a Windows runner without a GPU. How long the rows really take
    is not measured yet.

## Run 2 passes the first time

ADR-D03's runs showed that a run without a reference gate, or with an untested prompt, measures the harness instead
of the program. So:

1. One benchmark, fixed in step 2, serves both runs. Run 1 is run 2 at small scale: all short tasks, three orbits of the standard expert unit, height 4 of the
   Jumbling one. In run 2 each of the 22 short units and both expert units passes by itself (owner, 27 December 2026).
2. Every benchmark task has a reference script that passes on the current build. The reference scripts and the
   six-flow checks run again after every merge that changes the product in step 3, the customisation overlay, step 5
   or step 6, and an art landing may not turn one red.
3. Run 2 starts only through its entry gate (step 7).
4. The rehearsal (step 8) runs run 2's exact inputs before run 2 and must pass.
5. The driver and the prompts are frozen before the rehearsal, built only from tested modules, checked by Astra and
   dry-run on a free runner. The same holds for run 1.
6. Defects that the runs find are fixed in the product, each with a test, never by coaching the agents.

## The formal runs on the owner's machine

- Run 1 ran on the RTX 4080 Super machine; run 2 runs on the owner's RTX 4070 laptop, after unscored trials of both
  long units on the RTX 4080 Super
  ([decision](../../wiki/decisions/owner-decisions-2026-12-31-72-hours.md)). Their results are actual
  Windows/DirectX evidence for that build. Performance claims still need the PresentMon gate.
- The owner starts each run from commands the integrator gives, after a read-only preflight. The integrator does not
  attach to the owner's computer.
- A run's inputs and outputs never take in `work/loop-memory/`, personal databases, private Taste Lab images or keys.
- GCP takes the rehearsal and the heavy headless suites only.

## Open for K2's opening card

The card asks these once, with the recommended option first. The owner put K2 after the reduced Taste Lab
selection on 9 December 2026 and kept that day's questions open; they are listed, with their recommended options,
in the [decision](../../wiki/decisions/owner-decisions-2026-12-09-k2-waits-for-taste-lab.md).

- **K2's lines and step 5's split.** Recommended: prepare the art work that does not depend on run 1 on sample data,
  in parallel with step 3 and with no API: the themes and scene looks, the icon ADR, the motion table, the sound table
  and the learning text. Step 5 then keeps the landing, the refinement and the gate.
- **Funding of the formal runs.** Settled by the owner on 27 December 2026 ([decision](../../wiki/decisions/owner-decisions-2026-12-27-solver-runs.md)).
  The USD 300 ceiling step is not set.
- **Nexus cards.** The order of 26 November has them enter the product in K2. On 1 December the owner ruled them out
  of the program (`taste-lab-reduced-plan.md`), recorded on 9 December
  ([decision](../../wiki/decisions/owner-decisions-2026-12-01-nexus-cards.md)).
- **Items no step holds yet:** Track J's J2 to J4 (after K2's greybox, about 110 runner hours), the reduced M5
  review, gate batch 2 and the five-day living test.
- **Owner items from earlier lines:** the new slots and ADR-D02's draft command rows, the scene-materials route
  (`art-capacity-probe.md`, section 6), the rewards default and the grip-click conflict (`adr-d03-a1-gap-list.md`).
