# K2: the two expert units of the solver runs

Status: the requirements are the owner's ([decision](../../wiki/decisions/owner-decisions-2026-12-24-solver-run-expert.md), 24 December
2026), and so are ES's thresholds, its orbit tool and the weights
([decision](../../wiki/decisions/owner-decisions-2026-12-26-expert-automation.md), 26 December 2026). Everything marked **draft** is the integrator's proposal. The short tasks M1 to M11 of the
benchmark stay as they are. The expert units are two more, long ones: **ES** on the standard puzzle and **EJ** on the jumbling puzzle.

## 1. What both units share

- **A person uses the program.** The agent has the window, the keyboard, the pointer and what a person can read on the screen; no file, no
  engine and no outside calculation. A script is typed, run and corrected in the program's own editor. Time is counted as a person's:
  reading, thinking, typing, pointing and waiting.
- **Think first.** Before its first action on the puzzle the agent writes a plan and saves it as a document in the program. It compares at
  least three ways, estimates the time of each, says what the program does and what the person does at every step, and names what could prove
  the chosen way wrong. The report compares the plan with what happened. An attempt without a plan is not scored.
- **The boundary holds** ([solving aids](../../wiki/decisions/owner-decisions-2026-12-06-solving-aid-boundary.md)). The solver's own script
  may search, rank and combine; it reaches the puzzle only as a preview, and every commit is one action of the solver. The number of boundary
  findings must be zero.
- **The program is under test, not only the solver.** Each unit reports, panel by panel and function by function, where time went, what was
  missing and what a change would save. These rows feed the round of changes after run 1.
- **How it feels in the hands** is judged here too, at the first entry and after a break, as a person would feel it (owner, 25 December 2026):
  [k2-first-feel.md](k2-first-feel.md).
- Run 1 plays both units at small scale: of ES three orbits, a small, a middle and a large one, and of EJ height 4 only, through to a conclusion. Run 2 plays
  both in full, and each must pass (owner, 27 December 2026: [decision](../../wiki/decisions/owner-decisions-2026-12-27-solver-runs.md)).

## 2. ES: the standard puzzle

**Question.** How far do the present layout and the real functions let a person automate an orbit-first block-building solve, inside the
human-solve boundary, and how short does the solve become?

**Start.** The package's own scramble of 1,000 twists. The agent knows the [method](solving-workflow.md) and the program's own library and
cards. It gets no recorded solution.

**Reference.** The shortest complete restoration of a fully scrambled standard state in the repository is the round 11 schedule of the
[lattice restorer](../../../research/jumbling/restoration/09-general-method/METHOD.md) (section 6.4). It restored two synthetic states with
176,499 and 176,492 displaced pieces in 15,761,436 and 15,760,112 twists, by 88,352 and 88,350 factors: conjugated three-cycles and frame
corrections. The stage 03 checker replayed both to the identity on all 259,800 stickers.

- That is about 178 twists a factor. The longest orbit stays below 3,000,000 twists, the most that one recipe may hold.
- A program chose those factors, so the count is a target for a person with scripts, not a person's record.
- The older count in `renderer/shell/d03_estimate/star-counts.json` (194,020,462 twists, 174,138 stars) is that of 0.4's own planner. The
  owner said that it is not the base.
- That this restoration is the one the owner means is the integrator's reading. A lower count of 8,701,310 twists belongs to a state after 20
  random twists, which is not fully scrambled.

**What must be used**, each where it is the best tool, with the reason in the report:

- direct twists, and where they beat a script;
- the advanced piece filter: to choose a batch, to check it and to find what is left;
- different macros for different cases: position cycles, cycles that also set the frame, frames in pairs and triples, the buffers' end;
- the solver's own scripts, as many as help, with one tool that carries over from orbit to orbit;
- protection of finished orbits, checked on the complete effect of every preview.

**How the whole solve is measured (draft).**

1. The agent plays the whole solve itself. Every start of a script and every commit is an input of its own, made after the agent has seen the
   preview that the commit applies. The driver never repeats an input for it: a repeated input could no longer mean what it meant when it was
   shown, and the decision to commit would not be the solver's.
2. What it learned on one orbit it carries to the next inside the program, with its own scripts, keys and layouts. The report gives the
   number of inputs and the time for every orbit, so that it shows whether this grows easier.
3. The run ends with the whole puzzle exactly solved, checked on all 259,800 stickers. The time and the number of twists at which the colours alone
   were restored, if that came earlier, are written down beside the result and count for nothing (owner, 25 December 2026:
   [decision](../../wiki/decisions/owner-decisions-2026-12-25-solved-by-labels.md)).
4. The total time is a person's time for every input, for reading every preview once, for the plan and for writing and correcting the
   scripts, plus the measured waits. It is labelled "played by an agent, timed by a model of a person".

If the measured number of turns turns out to be more than a run can carry, the owner is asked together with the one estimate. Until then
nothing is shortened. (An earlier draft let the driver repeat shown inputs on the other orbits. It was dropped on 24 December 2026.)

**Pass (owner, 24 December 2026).** All three, on one played solve:

| Measure | Threshold |
| --- | --- |
| Factors that the solver's own scripts prepared, of all | at least 95% |
| Commits for the whole solve | at most 900 (about 100 factors each) |
| Total time of a person, thinking and scripting included | at most 100 hours |

The owner was also offered a stricter set (99%, 200 commits, 40 hours) and a milder one (90%, 4,500 commits, 300 hours).

**How the three numbers are counted (draft).** The integrator's reading, after the design of the checker. Where two readings were possible, the
stricter one stands.

1. A factor is what the reference counts: one conjugated three-cycle, also one that sets its frames, or one frame correction (a pair, a triple
   or the end of the buffers). A correction that is built from several cycles is one factor. The kinds are fixed in writing before the run.
2. The checker finds the factors in the words that were applied, each with its whole effect on all stickers. It takes no count from the solver.
   Where a word can be divided in more than one way, the 95% must hold for every one of them. If that cannot be shown, the answer is "not
   provable", which is not a pass.
3. A script prepared a factor when the whole factor lies in the output of a program of the solver's own, and the record ties that run, its
   output, the preview and the commit together. A fork of a built-in tool counts within the first point of the boundary and is listed apart. A
   word that was typed, recorded or imported, or whose origin is not known, is handwork.
4. The 95% must hold twice: over everything that was applied, given-up branches included, and over the branch that ends at the solved puzzle.
   So neither discarded script work nor discarded handwork improves the number.
5. A commit is every new step that the history of moves stores after the start: a batch, a correction, a direct twist, a partial undo, and also
   one that is undone later. Undo, redo and going back to a checkpoint are not commits. They cost time.
6. A direct twist has no preview before it: the input itself names the grip and the turn, and the window shows the state after it. The same holds
   for the key that applies a saved macro at once. Both are commits by hand, and twists by hand that make up a factor are a factor by hand.
7. The time is a range and not one number. Its upper end counts against the 100 hours, and only if the model also met the part of the owner's
   stretch that it was not fitted to. Time that the evidence cannot bound makes the answer "not provable".

- For comparison: factor by factor, the owner's upper bound of 3,000 hours leaves 122 seconds for each of 88,352 factors.
- How the 100 hours are made up, as a calculation and not a measurement: 900 commits at 90 seconds are 22.5 hours; plan, scripts and the ends
  of 35 orbits at one hour each on average are 35 hours; the rest is reserve for waits, wrong turns and reading.
- The twists are reported against the reference and do not decide.

### The orbit tool, automation and convenience (owner, 26 December 2026)

The owner's requirement, by an example: while restoring an orbit the solver develops with 600 Cell Script one extension for orbits that holds
everything in one place. It keeps the buffers and the protection in view, has a base of macros with a test of what is a star operation, joins
them in different ways, and shows on the puzzle itself how the pieces are carried to their places. It works for every piece, belongs to the
program in look and handling, and makes it easier to find one's way, above all for the eye. Other tools and other ways are welcome. The expert
level has the highest weight, and it asks for thinking like a person who restores the puzzle. The numbers below were
proposed by the integrator and confirmed by the owner the same day ([decision](../../wiki/decisions/owner-decisions-2026-12-26-expert-automation.md)).

**The tool.** ES asks for at least one such tool of the solver's own. It meets all eight lines, or ES is not passed.

| | The tool | How it is checked |
| --- | --- | --- |
| T1 | shows both buffers of the orbit, what stands in them and how it is turned | against the exact state, at 50 commits |
| T2 | names every locked thing that a word would move, before the preview | against the word's complete effect; none missed |
| T3 | keeps the solver's macros for this orbit and finds the ones that fit | the solver's own list |
| T4 | tests for a star: exactly one three-cycle through both buffers and the target on this orbit, nothing locked moved; otherwise it says which condition fails | 200 words of the checker, half of them near misses: no wrong yes, no wrong no |
| T5 | joins in at least four ways: there and back around a core, a commutator, a chain of several, a correction of frames in pairs or triples | each used at least once in the solve |
| T6 | shows for a chosen piece where it is, where it goes, the stops between and how it lies at the end, on the puzzle in the Global and the Local view | a second model reads the pictures of 50 previews and names the places: at least 95% right |
| T7 | is one tool for all 35 orbits and every piece; only its data differ | 20 places in each orbit: a right preview, or the right reason why there is none |
| T8 | is opened by its name, lives in the program's panels with its colours, keys and undo, and is there after a restart | played |

**Automation.** The three thresholds of the pass table stay. Two are added:

| Measure | Threshold |
| --- | --- |
| Time for the same ten pieces in each of three orbits: with the tool, against the built-in functions alone | at most one tenth |
| Inputs from a finished orbit to the first preview in the next one (lock, switch, buffers, tool) | at most 10 |

**Convenience**, counted over all commits of the solve, mostly what the eyes have to do:

| Measure | Threshold |
| --- | --- |
| Inputs from "what next" to a preview that can be committed | median at most 4, nine of ten at most 8 |
| The piece and its goal are in sight without turning the view or searching | at least 95% |
| Panels looked at before a commit | at most 2 |
| Words that have to be read before a commit | median at most 20 |
| The solver says before the commit what will move where, and is right (50 commits, drawn by the checker) | at least 95% |
| Time per factor in the last ten orbits against the first five, for factors of like length | at most half |
| From coming back after a break to the next preview | at most 2 minutes |

**Like a person.** Before each orbit the solver writes down in the program, in a few sentences, what it wants to do and why this way; it looks at
the result and changes the way when another one is better. One script that runs through the puzzle without the solver looking is no pass, even with
every number met. The boundary of 6 December holds: the solver's own tool may search and rank, its result is a preview, and each commit is the
solver's.

**Weights**, to compare run 1 with run 2 and to order the findings; points never make up for a missed threshold:

| Part | Points of 100 |
| --- | --- |
| ES: automation 16, convenience 14, planning and method 10 | 40 |
| EJ | 25 |
| M3, M6, M8, M10 (solver and expert) | 20 |
| M1, M2, M4, M5, M7, M9, M11 | 15 |

**What the program has to give for it.** There: the complete effect of a word on each orbit (`recipes.effect_report`, `orbit_report`), the checks
of locks (`protection.net_check`, `strict_check`), the setups to a place (`setups.setups_for`), stars by their table place (`recipes.star_step`).
Missing, and wanted before run 1:

1. a script that reads the solver's choices: the orbit, the buffers, the target, the picked pieces and the locks. Where every piece is and how it is
   turned it reads already, as long as Jumble is off;
2. a script that draws on the puzzle: marks at pieces and places, lines from stop to stop, in both views. Today it draws only in a panel of its own;
3. a click on a piece as the input of the solver's own tool, and a key or a button that runs it again;
4. the measured number of factors that one preview holds.

**Needed first.** A test on the real host that one script can prepare a preview with 100 and with 500 factors inside the step, memory and
recipe limits, with its time; and that a session with a whole solve can be saved, resumed and exported. The legacy log form ends at 2,000,000
twists and 10,000 entries, so a whole solve needs the 1.0 archive, whose replay limit is 100,000,000 twists.

- **100 factors a preview are not enough.** Packed orbit by orbit, the reference then needs 917 commits, before any correction or direct turn.
  A script has to prepare about 150 or more at a time. Calculated from `restore-summary.json` of the round 11 schedule, with the average
  length of each orbit's factors (the second state differs by at most one commit):

  | Factors in one preview, at most | Commits, if a preview is one typed word (at most 100,000 turns) | Commits, if it is a recipe |
  | --- | --- | --- |
  | 100 | 917 | 913 |
  | 150 | 630 | 618 |
  | 200 | 495 | 471 |
  | 300 | 364 | 325 |
  | 500 | 254 | 200 |

- The lengths differ much: a factor of O28 has 1,595 turns on average, one of O20 has 61. On O28 not even 100 factors fit into one word. The
  test therefore uses the real lengths of the longest and the shortest orbits, and not an average of the whole.

Until that test, the thresholds are not shown to be reachable. If it shows that they are not, the numbers go to the owner; nobody else changes
a threshold.

## 3. EJ: the jumbling puzzle

**Question.** With the present research framework, how far can a person observe a fully scrambled state in the program, put the object of study
into mathematics with 600 Cell Script and views drawn from it, and reach a result that holds beyond the one state?

**Start states (draft)**, all exact and replayable:

| State | Made by | What it holds |
| --- | --- | --- |
| Height 4 | seed 7301, 500 random twists | 122,499 pieces off, 755 of them at height 4, none higher |
| Height 6 | seed 7303, 500 random twists | 120,259 pieces off, 189 at height 4 and 87 at height 6 |
| Height 8 | a constructed word of 727 twists that takes seven pieces to height 8, then random twists that keep them there | not built yet |

- The first two rows are records of the [scramble census](../../../research/jumbling/restoration/11-scramble-census/README.md). After about 200
  random twists the number of pieces off hardly grows, so both are fully scrambled. No recorded random scramble of up to 3,000 twists passed
  height 6, so height 8 needs a constructed start (`SENIOR-REVIEW.md` of the general method, T15-01).
- For every height the checker holds at least three more states that the agent never sees.

**What must be used.**

- The program's own observation first: height and domain layers, cap map, cut slice, raw view, both charts, filters, and direct twists tried
  on a copy.
- 600 Cell Script for the mathematics: poses, trees, heights, domains, words, exact numbers and linear algebra from the library, and the
  solver's own functions.
- The canvas, heavily, for views that the solver defines: what is drawn, where, and which exact quantity gives position, colour and size. Each
  such view is saved with the question it was made for and the statement it led to or refuted.

**Pass (draft).** At least one result at a named height that

1. is stated exactly, with its conditions and the class of states that it speaks about;
2. says something about more than the state at hand: a rule, an invariant, a bound, a procedure with a guarantee, or a counterexample that
   ends a plausible rule. For instance, the record has no rule that always takes height 4 to height 2;
3. was written down before the checker's hidden states were opened, and holds on all of them where its conditions are met, at least three;
4. has a proof, or an exact check with its coverage; "found nothing" is never reported as "there is none";
5. came out of the program: the chain from view to conjecture to check can be repeated in the window;
6. is judged by two models that did not find it, each on its own first. A computation settles a difference.

How points 1 to 3 are checked (draft):

- The result is handed in as one sealed record: the text, the conditions and the statement as a program in 600 Cell Script, with the views, the
  question and the report that belong to it. After the hidden states are opened nothing in it changes, and there is no second try on them.
- The program answers two things for a state: whether the conditions hold, and whether the statement does. The checker finds the height and the
  class of the state itself. Fewer than three hidden states that meet the conditions is "not covered", which is not a pass.
- A counterexample need not occur in a hidden state. For this form, the rule that it ends was written down first and held on at least three
  states that the agent had seen, and the checker verifies the counterexample exactly.

A result that is already in the repository's research record is reported as found again and passes only with something added to it. The unit
also reports how far the program carried the work: which step the program did, which the person did, and which was not possible.

This is research inside the solver runs only. The owner stopped the research line itself on 20 October 2026, and it stays stopped.

## 4. What this changes in K2

- **Views drawn by scripts become a requirement.** Package C4 as designed lets a script show one whole number in a panel. EJ needs points,
  lines, labels, colour by an exact quantity, and a link from a mark to its piece or cap. This is a new package, **V1**, designed next and
  built before run 1. It adds to C4 and does not replace it.
- **The driver gets long units**: a planning phase, many hours, a pause and a continuation. Its present limits of 15 to 60 minutes fit M1 to
  M11 only. The solver sees the window as pictures and acts with keyboard and pointer, as a person does.
- **Four small tests come before more is built on them** ([k2-small-tests.md](k2-small-tests.md)): how many factors one preview can hold; a session with a whole solve that is closed,
  resumed, exported and replayed; a script that draws points and lines on the canvas; and the driver on the real window for one short task.
- **The time model is calibrated on a person.** The owner plays one short stretch in the window, and the model is held against it.
- **The one cost estimate** before run 1 covers both units. Nothing is spent before the owner's yes. The ceilings of both runs stand in the
  [plan](k2-plan.md).
- **Astra and Gemini** read every unit on their own and have a short hands-on by a complete script, unscored (owner, 27 December 2026).
- The checker needs the hidden states, the height 8 start and the time model.
- **The program records a run for the checker.** The history alone cannot tell which program made a word, which input led to a commit, or what
  the window showed at that moment. A switch that is off in ordinary use writes these down: inputs, runs and their outputs, previews, commits and
  what was visible. Nothing of it reaches the solver.
