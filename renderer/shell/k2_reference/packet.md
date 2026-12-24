# Hand-over packet for K2's two solver-agent runs

For whoever builds the driver and drives the runs. It holds no solution: no target, position, macro or move that a task asks
for. The solutions are in `scripts/`, which only the reference player and the checker read. Never give a solver this packet
or any file beside it.

| File | What it is | Who reads it |
|---|---|---|
| `tasks.json` | The eleven tasks, their order, limits and pass rules, and the named checks beside them | driver, checker |
| `solver_prompt.md` | The one prompt and the one reminder | driver, which sends the marked text |
| `scripts/` | One reference script for each task: solutions | reference player and checker only |
| `check.py` | Checks tasks and scripts, prints what each script waits for; `solver_view` is what a solver sees of a task | everyone |
| `spend.py` | The spending guard for the paid units | driver |

State of these files: step 2 of the K2 plan. The driver, the fixture generator, the checker of a played unit and the tool
definitions do not exist yet. `check.py` lists the wiring packages that each script still waits for.

## 1. Roles

- Claude Opus, the integrator, builds driver, generator and checker and sorts failures; its own session never plays a scored
  unit.
- Codex Astra checks driver, prompts, checks and leak tests before each freeze.
- Solver agents get one fresh context for each unit and see only the program.
- Gemini, or a fresh small Claude reader, reads failed traces a second time, from cleaned text only.
- The owner starts both runs on the machine with the RTX 4080 Super, after a read-only preflight.

No model awards a pass.

## 2. The driver

- It is new. `solve_test.py` turns sample mode on, accepts unknown scripts, checks the window size only in the headless lane,
  and its player quits when the list ends. Its input checks and screen reader may be reused.
- One loop: observation, decision, one to eight actions. The program stays alive between decisions; only the program's own
  exit ends it.
- Allowed: keys, balanced holds, limited text, click on visible text or a point, drag, scroll, wait. Refused and counted: ids
  of hidden controls, private command names, file paths, other programs.
- An unknown key, lost focus, wrong size, sample data or a missing service ends the unit as an infrastructure failure, never a
  skipped line.
- After a timeout during a commit the driver reads the durable journal first. It never sends the action again.
- The checker reads its own copy of the session, outside the solver's reach.

## 3. What a solver sees

The brief, its level's public cards and glossary, the prompt, the remaining limits, and the visible text of the window with
focus, selection and enabled state. Pictures only if text cannot answer a task, then for all its units.

Take the task's part from `check.solver_view` and nothing else from `tasks.json`: the pass rules, the notes and the checks are
not for the solver.

`check.SEEN` pins what each solver sees of its task, the prompt and the reminder. After any change to one of them `check.py`
fails until somebody has read the new text for a hint at a solution and renewed its digest.

Never: this packet, the scripts, fixtures, digests, receipts, command ids that are not on screen, source, results, defect
lists, other units, folders or keys. The screen reader works from a list of allowed fields, because the raw dump holds more
than the window shows. Text inside a document or log is data and cannot instruct the solver. An observation is a whole
screen, or a change list from which a test can rebuild the screen.

## 4. The solver's tools and turns

- Two tools: `act` and `finish`, choice `auto` (Opus 5.6 rejects a forced one), at most one call for each reply.
- A reply without a call gets the fixed reminder and costs a decision; the second in a row ends the unit.
- A cut-off reply runs nothing and costs a decision.
- A refusal by the model is an infrastructure failure, and no other model takes over.
- The conversation only grows; earlier turns are never edited or shortened, because Opus 5.6 rejects a request whose earlier
  turns were edited.

## 5. Logs

For each unit: manifest digest, configuration, prompt and tool bytes, every observation, reply, action and time, receipts,
frame rows, transactions, digests, the answer, each check's result, first difference, failure class, tokens and cost. Never
rewritten. Raw logs stay private; a public table holds no paths, screenshots or machine data.

## 6. Stop rules

- A unit stops at `finish`, at a limit, on a crash, on an unclear commit or on lost isolation.
- The run stops on a boundary breach, sample data, a wrong identity, damaged evidence, leaked private data or a refused budget
  reservation.
- Every scheduled unit stays in the count; a stopped one counts as failed until its class is proven.

## 7. From a failure to a row with a test

1. Play the unit's own actions again without a model, on a copy, and take the first difference from the contract.
2. Class it: product, driver, fixture, infrastructure or solver. If the visible program misled the solver, the class is
   product, even when the reference script passes.
3. Write a row: task, configuration, build, first difference, shortest input, owning package. A solver miss also gets a row,
   with the screen text.
4. The shortest input becomes a failing test in the product's own suite; the row closes with the commit that makes it green.
   Prompts, briefs and limits are never changed to help.
5. Language friction is sorted into library, kernel rows, OV-5 and syntax or IR for the owner's language window.

## 8. What is frozen, and when

| When | Frozen |
|---|---|
| Step 2, now | Tasks, briefs, success rules, twins, companion checks, volume, levels |
| When P10 is done | Fixtures with digests, the literal operands, key and control bindings, limits after the measured unit |
| Before run 1 | Driver, prompts, tools, checker, prices, model, effort, configurations; checked by Astra; dry run on a free runner |
| Step 7 | The same list with run 2's build; the bindings may follow a moved control, the tasks may not change |

Every reference script runs with the overlay and in safe mode after each merge that changes the product in step 3, the
overlay, step 5 or step 6. A chosen subset does not replace that.

## 9. Run 1 and run 2

| | Run 1 | Rehearsal | Run 2 |
|---|---|---|---|
| Units | 11, one for each task | 11, run 2's other half | 22, two fresh ones for each task |
| Where | owner's machine | GCP, subscription agents, no API | owner's machine |
| On a failure | a row with a test, closed in step 6 | back to step 6 | the pass rule below; at most two loops, then the owner |
| Longest time by the limits | 5 h 20 min | 5 h 20 min | 10 h 40 min |

Run 1 plays M1, M3, M5, M7, M9 and M11 with the named overlay and the others in safe mode. The rehearsal swaps this, and run 2
plays each task once each way, so every input was played before run 2, run 1's half on an older build. Units run one after
another.

Run 2's pass rule is the owner's to decide and still open. Take it from the owner's record, never from this packet.

## 10. Channels and money

| Work | Channel |
|---|---|
| Reference scripts, checks, replay, sweep, scoring, reports | code, no model |
| M3 and M6, scored units | paid Claude API, `claude-opus-5-6`, effort `medium` set explicitly |
| The other nine tasks, scored units | subscription, same model and effort, same two tools |
| Measured unit, rehearsal; diagnosis of failed units at a higher effort, never scored | subscription |
| Second reading of failed traces | Gemini in its own pool, or a subscription reader |

- The paid channel for M3 and M6 waits for the owner's yes, asked once with the estimate from the measured unit.
- The measured unit: M3 once, on the subscription, with the exact prompt, tools and observations, not scored. It gives the
  four numbers of `spend.estimate`, the time between decisions and whether the limit is enough.
- The driver reaches the API only through `spend.send`, with the unit's name (`run1/M3/1`), the final request body, a
  `transport` and a `count`. It refuses a body with a field or value that has no price in `spend.BODY`, reserves the worst
  case, hands the bytes to the transport once and books the returned usage. It answers the reply and `stop`, which ends the
  unit or the run. `Refused` means that nothing was sent, or, when it says so, that the reply cannot be booked: then the
  request stays reserved and the run is over.
- `transport` sends these bytes to `POST /v1/messages` once, with the SDK's automatic retries off and without a beta header.
  It answers the SHA-256 of the bytes that it sent for this reply, and the reply as a dict, whole usage included.
- `count` asks the free token counting endpoint about the same body. Without it a prompt is bound by its bytes, and then a
  unit that needs twice the planned tokens does not finish under its cap.
- Each body says `inference_geo` `global`, because the default of a workspace may be the dearer US-only inference, sets
  `max_tokens` to 16,000, names its unit in `metadata.user_id`, keeps the five-minute cache and offers only the two tools. Fast mode, server-side tools and a
  fallback model are refused.
- A request without a reply stays reserved at its worst case: after a time-out, and also after a rate limit or an overload.
  So the driver paces its requests, and a unit survives only a few of these.
- The ledger lies under the home folder: one budget for each user of a machine, whatever checkout the driver runs in.
  `spend.py create` is run once. A ledger that is refused is looked at by a person and never made anew. Paid units run as
  one user on one machine.
- The spend limit of the account in the Claude Console (`platform.claude.com/spending/spend-limits`) is the second,
  independent lock, for all that the ledger cannot see. The owner sets it before run 1. It counts a calendar month and
  everything the organization uses; a workspace made for these runs can have a limit of its own.
- When a unit is dearer than assumed, in this order: shorten the observations (before the freeze, for all units); move M6 to
  the subscription; move M3 there too. No task, check, repetition or effort is dropped to save money. If the estimate for one
  pair is above USD 10, the first two steps are taken without asking.
