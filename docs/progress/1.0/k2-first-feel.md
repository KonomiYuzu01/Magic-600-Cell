# K2: how the program feels in the hands, at every level of the solver runs

Status: the requirement is the owner's ([decision](../../wiki/decisions/owner-decisions-2026-12-25-solver-run-first-feel.md), 25 December 2026):
every level of the solver runs judges how the program feels to a real person who has just entered it, and gives its suggestions from there.
How this is done, below, is the integrator's **draft**.

## 1. Who enters

The levels are those of the benchmark's tasks M1 to M11, and the two long [expert units](k2-expert-units.md).

| Level | The person | The first minutes should answer |
| --- | --- | --- |
| Newcomer (M1, M11) | has turned a cube, never a puzzle in four dimensions | What am I looking at? What happens if I do this? Can I take it back? |
| Practitioner (M2, M4, M5, M7) | knows the window, has made some turns | Where was I yesterday? Where is the thing that I used last time? |
| Solver (M3, M8, M10) | solves by a method, thinks in pieces and orbits | How fast do I get from what I want to a preview of it? |
| Expert (M6) | writes scripts, comes from other puzzle programs | Do my hands find their keys? Does my own tool feel like a part of the program? |
| Researcher (M9) | wants an answer that can be checked | What is known, what is open, and where do I see why? |
| ES, the whole standard solve | works for days | Does the hundredth orbit step tire me, or did the program learn with me? |
| EJ, the jumbled puzzle | looks for a pattern | Can I play with what I see until I understand it? |

## 2. What is played

1. **A free entry comes first, at every level.** The person opens the program with no task, for up to ten minutes of modelled time, and does what they would do. Only then come the tasks. In the long units the entry is repeated after a break: the
   program is closed, and the person comes back to it.
2. **The solver sees what a person sees.** For the entry and around its own inputs it gets pictures of the window, and short rows of frames where something moves, not only the visible text. Colour, weight, motion and empty space are part of the feel.
3. **Notes at fixed moments, always afterwards:** after the entry, after the first turn that worked, after the first surprise or dead end, after each task, at the end. The same neutral questions each time: what did you expect, what happened, how was
   it, what would you do now. The notes are not counted as the person's time, and nothing in them helps with the next task.

## 3. What is measured beside the notes

- the time to the first turn of one's own, and to the first result that was wanted;
- the words on the screen, and the words that had to be read, before the first action;
- wrong tries, refused actions, look-ups and ways back;
- changes between keyboard and pointer, and things that had to be kept in mind;
- the time from an input to the first visible answer of the window;
- the same numbers when a thing is done for the second and the fifth time: a program that is good to learn gets lighter.

## 4. The suggestions

The suggestions are mainly changes to the design: the layout, finding one's way, what hands and keys do, what is shown and said, and the rules behind these. Large changes are welcome, also those that would change an accepted ADR
([decision](../../wiki/decisions/owner-decisions-2026-12-28-solver-feedback.md), 28 December 2026).

Each level hands in at most ten, in order of weight. Each gives the moment, the evidence (picture, number, note), what this person feels there (lost, slowed, tired, bored, or pleased), the likely cause, the change, whether it is large or small,
the rule of the design that would have to give way, and how one would see that it helped. Things that are plainly broken take none of the ten places and have a list of their own. A third list names what already feels right and must not change.

A second reader, another model, writes its own list from the same record before it sees the first one. Where the two differ, both views are shown.

## 5. What counts

- A unit without its report on the feel is not complete. The report never turns a failed task into a passed one, or the reverse.
- "A person of this level would be lost here, or would give up" is a finding like a failed task: it gets a row, a test where one is possible, and is closed before run 2.
- What is plainly broken gets a row in the same way, and is closed before run 2.
- After the run each suggestion gets the ADR clause that it would change, or "none". A suggestion changes nothing by itself: the owner chooses in the art and refinement round after run 1, from a list in which the large changes come first. Run 2 plays the same moments again and compares.
- There is no score to reach. The owner may set one after run 1.

## 6. What a model cannot tell

A model has no hands and no ears, does not get tired and is not delighted. Its notes are an estimate of a person's, and the report calls them so. The numbers of section 3 are measured. Before the refinement round the owner tries the few strongest
suggestions at the program itself, in the same short sitting that sets the charges of time, and the owner's word stands above every report.

## 7. Needed before run 1

- The driver gives pictures and rows of frames at the moments of section 2 and keeps them with the unit's private record. Nothing but the program's own window is in them.
- The neutral questions join the frozen prompts. They are tried once on a build that is not scored, to see that they do not lead.
- A form for the report, the same for every level, and the measures of section 3 from the program's own record of inputs.

**Where it stands (25 December 2026).** The people, moments, questions, form and measures are data in `renderer/shell/k2_reference/feel.json`. The
driver asks the questions after the entry and after the task, hands out the form as the last question of a task, takes the report back and says
in the unit's result whether it is there. `feel.py` gives a second reader the same form and, with `--blind`, the record without the first report.
Tested with stand-ins only; no model has answered the form yet, and whether it leads is not tried.

| Measure of section 3 | From |
| --- | --- |
| Time, decisions and actions until the session's journal grew for the first time | the driver. Whether it was a turn and not a lock or a layout: the recorder names the first command that did something |
| Time from an input to the first visible answer | the driver, from pictures a tenth of a second apart |
| Lists that the driver refused, actions that were not done, lists after which the picture was the same | the driver |
| Changes between keyboard and pointer | the driver |
| Time to the first result that was wanted | **missing**: the recorder says what a command did, and only the answers say whether that was wanted |
| Words on the screen, and words that had to be read, before the first action | **missing**: the visible texts at each picture; the recorder holds no text |
| Actions that the program refused, each with its reason, and steps that were undone | the recorder |
| Look-ups, and panels and modes that were left again | **missing**: the window opens and closes them by itself, and the recorder has no row for it |
| Things that had to be kept in mind | **missing**: the visible texts, and a reader |
| Presses, refusals and time for the first, the second and the fifth time of the same command | the recorder |

The recorder is the program's own private record of a run ([k2-expert-units.md](k2-expert-units.md), section 4). It is built, and `feel.py read`
takes these numbers from it (28 December 2026): from a whole record only, and otherwise it says why there are none. Tried on the
records of rehearsals, which a script played.
