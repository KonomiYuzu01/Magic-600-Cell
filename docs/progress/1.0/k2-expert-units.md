# K2: the two expert units of the solver runs

Status: the requirements are the owner's ([decision](../../wiki/decisions/owner-decisions-2026-12-24-solver-run-expert.md), 24 December
2026), and so are ES's three thresholds. Everything marked **draft** is the integrator's proposal. The short tasks M1 to M11 of the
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
- Run 1 plays both units at small scale, run 2 in full (draft).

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
3. The run ends with the whole puzzle exactly solved, checked on all 259,800 stickers.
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

1. A commit keeps its recipe of 1 to 256 steps. A step is a factor if its exact effect on an orbit is one three-cycle of pieces, with or without
   their frames, or one frame correction for a pair, a triple or the end of the buffers. Its effect on other orbits can be anything the rules allow.
2. A hand commit counts one unit per turn, regardless of its step boundaries. The model tables show that turn 2 is a three-cycle on O00,
   so the count must allow a factor of one turn. The share holds on an exactly solved run with at least one credited step and at least
   19 credited steps per hand unit. Otherwise the share is "not provable".
   *Planned, once the program records where each entry came from:* a saved macro applied by hand, alone or between a setup and its inverse,
   counts the factors of the macro's own effect, and the turns of a macro made by hand count once, when it is saved. The replay has to confirm
   that the committed word is exactly that; everything else stays at one unit per turn. Without the record, 26 macros of 178 turns use up the
   whole allowance of the reference schedule. Counting the pieces that a hand commit brings home cannot replace the record: a necessary hand
   factor may bring none home, and the same turns allow two complete counts on opposite sides of 95%.
3. A commit counts as scripted when the evidence ties its entire recipe to the solver's own script run and output, the preview and the commit.
   The report counts eligible forks of built-in tools separately. A typed, recorded or imported word and any commit of unknown origin count as handwork.
4. A scripted step earns one credit if a piece of an orbit on which it is a factor comes home in position and frame in that step and stays home
   through the end of the chronological replay. A step can earn only one credit and a piece can supply only one permanent homecoming. A step
   that could have been left out still earns its credit if it meets this rule. The rule counts who prepared the factor. The report lists credited
   steps with a qualifying piece that had been home earlier and lists the commits of given-up branches.
5. Each new entry in the move history counts toward 900, including a batch, correction, direct twist, partial undo and every commit on a given-up
   branch. Undo, redo and returning to a checkpoint cost time. Replay includes them when checking whether pieces stayed home and which commits
   were undone or discarded.
6. A direct twist or a key that applies a saved macro at once counts as handwork. The input names the action and the window shows its result.
7. The time judge prices each key press, button press, drag, scroll, character inserted or removed between accepted text versions, and one
   reading of each preview. It charges a plan for the solve and one for each of the 35 orbits, a decision per commit, a check per script start,
   a design or correction per distinct started script text, and a diagnosis per commit that was undone or discarded. It adds the full duration
   of every job, including overlaps with other jobs and thinking. The owner approves the table and the owner's stretch together before play.
   A used class needs a charge and at least five stretch rows, or one for a thinking class. Every used-class row must fit its charge. Measured
   waits need no stretch rows. Missing support gives "not provable". This is the time of the fixed-charge model. The evidence format and charge
   table are in the [owner stretch guide](../../../renderer/shell/k2_reference/owner_stretch.md).

- For comparison: factor by factor, the owner's upper bound of 3,000 hours leaves 122 seconds for each of 88,352 factors.
- How the 100 hours are made up, as a calculation and not a measurement: 900 commits at 90 seconds are 22.5 hours; plan, scripts and the ends
  of 35 orbits at one hour each on average are 35 hours; the rest is reserve for waits, wrong turns and reading.
- The twists are reported against the reference and do not decide.

**Needed first.** A test on the real host that one script can prepare a preview with 100 and with 500 factors inside the step, memory and
recipe limits, with its time; and that a session with a whole solve can be saved, resumed and exported. The legacy log form ends at 2,000,000
twists and 10,000 entries, so a whole solve needs the 1.0 archive, whose replay limit is 100,000,000 twists.

- **100 factors a preview are not enough.** Packed orbit by orbit, the reference then needs 917 commits, before any correction or direct turn.
  At 103 the reference fits into 900 commits however its factors are spread over the 35 orbits, with nothing left for a correction. At
  about 150 some 270 commits stay free, so that is what a script should prepare at a time. Calculated from `restore-summary.json` of the round 11 schedule, with the average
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
- **Four small tests come before more is built on them**: how many factors one preview can hold; a session with a whole solve that is closed,
  resumed, exported and replayed; a script that draws points and lines on the canvas; and the driver on the real window for one short task.
- **The time model is calibrated on a person.** The owner plays one short stretch in the window, and the model is held against it.
- **The one cost estimate** before run 1 covers both units. Nothing is spent before the owner's yes.
- The checker needs the hidden states, the height 8 start and the time model.
- **The program records a run for the checker.** The history alone cannot tell which program made a word, which input led to a commit, or what
  the window showed at that moment. A switch that is off in ordinary use writes these down: inputs, runs and their outputs, previews, commits and
  what was visible. Nothing of it reaches the solver.
