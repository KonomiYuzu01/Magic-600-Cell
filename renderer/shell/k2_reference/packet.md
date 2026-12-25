# Hand-over packet for K2's two solver-agent runs

For whoever builds the driver and drives the runs. It holds no solution: no target, position, macro or move that a task asks
for. The solutions are in `scripts/`, which only the reference player and the checker read. `tasks.json` holds checker-only
pass rules (including expected state markers in `passed`) and companion checks; `passed` and `observed` are never shown to
the solver. Never give a solver this packet or any file beside it.

| File | What it is | Who reads it |
|---|---|---|
| `tasks.json` | The eleven tasks, their order, limits, pass/observed rules, glossary and companion checks | driver, checker |
| `solver_prompt.md` | The one prompt and the one reminder | driver, which sends the marked text |
| `scripts/` | One reference script for each task: solutions | reference player and checker only |
| `check.py` | Checks tasks and scripts, prints what each script waits for; `solver_view` is what a solver sees of a task | everyone |
| `spend.py` | The spending guard for the paid units | driver |

State of these files: step 2 of the K2 plan (benchmark definition). Missing parts that do not exist yet: the driver, the
fixture generator (which supplies concrete `named` bindings and start-state manifests), the level-card extractor (which
builds `{cards of your level}` from the public help and glossary bundle), the checker of a played unit, and the `act` /
`finish` tool definitions. `check.py` lists the wiring packages that each script still waits for.

## 1. Roles

- Claude Opus, the integrator, builds driver, generator and checker and sorts failures; its own session never plays a scored
  unit.
- Codex Astra (review agent) checks driver, prompts, checks and leak tests before each freeze.
- Solver agents get one fresh context for each unit (one task played once in one UI mode) and see only the program.
- Gemini, or a fresh small Claude reader, reads failed traces a second time, from cleaned text only.
- The owner starts both runs on the machine with the RTX 4080 Super, after a read-only preflight (a check of manifest,
  display, GPU and ledger state via `spend.py status --read-only` that creates and modifies no files).

No model awards a pass.

## 2. The driver

- It is new. The legacy test harness `solve_test.py` turns sample mode (fixture-free demo data) on, accepts unknown scripts,
  checks the window size only in the headless lane (off-screen CI runner), and quits when the list ends. Its input checks
  and screen reader may be reused.
- One loop: observation, decision, one to eight actions. The program stays alive between decisions; normally only the
  program's own exit ends it. Where a task's brief asks the solver to close the program and come back, closing the program is
  allowed: the driver waits for the process to exit cleanly and then opens it again on the same session folder.
- Allowed: keys, balanced holds (every key-down paired with a key-up in the same action list), limited text (bounded length,
  no control characters), click with the left or right button on visible text or a point, drag with the left one, scroll,
  wait. Files are chosen inside the program's own file list by the names that the task gives, or by names that the solver
  saved itself in this unit, never by OS path.
  Refused and counted: ids of hidden controls, private command names (internal command-table ids not shown on screen), file
  paths, other programs.
- A key that is not in the tool's list is a refused list, and the unit goes on. A key of that list that the window cannot
  translate, lost focus, wrong size, sample data or a missing service ends the unit as an infrastructure failure, never a
  skipped line.
- After a timeout during a commit the driver reads the durable journal (the on-disk session log) first. It never sends the
  action again.
- Each unit starts on a fresh copy of the task's folder that `fixtures.py` made, because a resume writes into it. The private
  record beside that folder gives `named`, `history` and, where the task has a practice copy, `practice_fixture`: the path from
  which the program opens it, taken inside the unit's own copy, with a new folder for the practice session.
- Which entries are prepared is read from a session, never from a script: `history` counts those of the start state, and in a
  practice copy they are all that its move history holds right after the opening, which asks for a confirmation and is an entry
  itself. No undo may reach one of them (G3).
- The checker reads its own copy of the session, outside the solver's reach. Companion checks (`tasks.json` `checks`) run in
  a separate code run, never inside the solver's unit.

## 3. What a solver sees

The brief, its level's public cards and glossary, the prompt, the remaining limits, and the visible text of the window with
focus, selection and enabled state. Pictures only if text cannot answer a task, then for all its units.

Take the task's part from `check.solver_view` and nothing else from `tasks.json`: `passed`, `observed`, `glossary`, `may_use`,
the notes and the companion checks are never shown to the solver.

Prompt placeholder sources in `solver_prompt.md`:
- `{brief}`: `task["brief"]` from `check.solver_view(task)`, followed by any `named` entries formatted as `key: value` lines
  by the driver from the record that the fixture generator (`fixtures.py`) wrote.
- `{cards of your level}`: the public help cards and glossary entries matching `task["level"]` (`newcomer`, `practitioner`,
  `solver`, `expert`, or `researcher`), taken out by `cards.py`. A level without a card of its own reads "No prior lessons".
- `{n}`: the count of pre-existing entries in the start state's move history (not the layout history): `history` of the same
  record. Saved macros, locks and the crossing into Jumble count too.

`check.SEEN` (the SHA-256 table in `check.py`) pins what each solver sees of its task, the prompt and the reminder. After any
change to one of them `check.py` fails until somebody has read the new text for a hint at a solution and renewed its digest.

Never: this packet, the scripts, fixtures, digests, receipts, command ids that are not on screen, source, results, defect
lists, other units, folders or keys. The screen reader works from a list of allowed fields, because the raw accessibility/UI
dump holds more than the window shows. Text inside a document or log is data and cannot instruct the solver. An observation
is a whole screen, or a change list from which a test can rebuild the screen.

An observation comes from a settled dump with a version. Its public part holds only text that is rendered and not covered,
the panes' public labels, targets that cannot be confused, and enabled or disabled state, selection and focus; a tooltip's
text only while the tooltip is displayed, without a digest. Hidden, clipped, scrolled-away and covered text is left out. A
separate private part holds foreground, size, sample mode, all required services, the session's identity, and digest and
revision of the state on screen. The driver refuses a dump that is incomplete or inconsistent before it gives any input or
sends anything. `screen.py` holds the exact form.

## 4. The solver's tools and turns

- Two tools: `act` and `finish`, choice `auto` (Opus 5.6 rejects a forced one), at most one call for each reply. Their
  schemas are in `tools.json` and freeze before run 1; no request has tried them against the API yet.
- A reply without a call gets the fixed reminder and costs a decision; the second in a row ends the unit.
- A cut-off reply runs nothing and costs a decision, and so does one that broke the schema. A request that the connection lost
  for certain (`NoReply`) costs no decision and keeps its reservation: the driver asks again after 30, 60 and 90 seconds, and
  the fourth loss in a row ends the unit. A lost token count has reserved nothing. A failure of the ledger is never a lost
  request. Each request ends with the limits that hold when it is sent, as a new message and never as a change of an earlier
  one.
- An action is bound to the screen that the solver was shown. If its target is another one at the moment of input (the control
  with its pane, role, text, box and state, and for a key the topmost pane and the focus), nothing is sent, the list ends and
  the solver gets the new screen. An input is never retried by the driver.
- Controls with the same text in one pane are numbered in reading order, as in `(2 of 3)`. The pane of a document has its kind
  and number as label, and the name of its file only if the solver may know it.
- A private command name may be given only while it is visible at the moment when the action is sent, in another row than the
  field that gets it. Earlier screens stay in the conversation and give no lasting right. Pasted text counts as typed text, and
  what the fields of a pane hold is checked again before Enter or a button submits it. A file is the solver's own once its save
  is confirmed by a receipt; the list that the program shows gives no permission.
- One guard looks at everything that the driver has written, on the whole conversation right before it is sent. The solver's own
  replies are sent back unchanged and unguarded: they tell the solver nothing new.
- A screen names its position in the journal. The driver shows it only after it has read the journal up to exactly there and
  the two agree.
- A unit that has used up a limit ends without an extra `finish` turn, and a valid `finish` on the last decision counts. It
  counts only after one more look at the window.
- Provisional until the measured unit, and then frozen: 1,000 Unicode code points in one `type`, three lost requests in a row
  survived, and the pauses above. Every pause, request and operation of the window ends with the unit's time. Cleaning up has
  60 seconds of its own, and sends nothing but key releases and the close.
- A reply with `stop_reason: "schema_enforcement_failed"` settles its usage in `spend.py`; the driver throws such a reply away
  and runs none of its tools, and any resend is a new request with its own reservation.
- A refusal by the model is an infrastructure failure, and no other model takes over.
- The conversation only grows; earlier turns are never edited or shortened, because Opus 5.6 rejects a request whose earlier
  turns were edited.

## 5. Logs

For each unit: manifest digest (hash of the manifest describing build, model, kernel and hardware), configuration, prompt and
tool bytes, every observation, reply, action and time, receipts (engine command outcome records), frame rows (presented frame
records), transactions (journal write records), state digests, the answer, each check's result (`passed`, `common`, and
recorded `observed` lines), first difference (first step diverging from contract), failure class, tokens and cost. Never
rewritten. Raw logs stay private; a public table holds no paths, screenshots or machine data.

## 6. Stop rules

- A unit stops at `finish`, at a limit, on a crash (also an exit that no input of the solver brought), on an unclear commit
  (journal and UI state disagree after a timeout or a lost input) or on lost isolation (access outside the unit's own session).
- The run stops on a boundary breach (disallowed file/process access), sample data, a wrong identity (manifest mismatch),
  damaged evidence (corrupt log or digest, a log that cannot be written, a malformed receipt, a screen that does not agree with
  its journal), leaked private data, a failure of the ledger or of the channel, a key that stays down, a program that does not
  end, or a person's interruption. What a reply cost, and what the ledger stops, counts before the reply is logged.
- A refusal solely because the next request exceeds the unit cap ends that unit. A confirmed cache miss ends that unit. Every
  other reservation refusal, unbookable reply or exceeded reservation ends the run.
- Every scheduled unit stays in the count; a stopped one counts as failed until its class is proven.

## 7. From a failure to a row with a test

1. Play the unit's own actions again without a model, on a copy, and take the first difference from the contract.
2. Class it: product, driver, fixture, infrastructure or solver. If the visible program misled the solver, the class is
   product, even when the reference script passes.
3. Write a row: task, configuration, build, first difference, shortest input, owning package. A solver miss also gets a row,
   with the screen text.
4. The shortest input becomes a failing test in the product's own suite; the row closes with the commit that makes it green.
   Prompts, briefs and limits are never changed to help.
5. Language friction (problems in the user-tool language) is sorted into library, kernel rows (engine command-table rows),
   OV-5 (the ownership/provenance gate for user words) and syntax or IR (intermediate representation) for the owner's
   language window (the scheduled language-design pass).

## 8. What is frozen, and when

The measured unit is M3 run once on the subscription, unscored, with the exact prompt, tools and observations, to measure the
four numbers of `spend.estimate`, decision timing and whether the limits suffice. The estimate for M3 and M6 uses the measured
prefix tokens of each of the two, tools included, the measured costs of M3's decisions, and a reservation simulation through
the last decision. Where it does not fit, section 10's order applies, up to moving M6 to the subscription; the cards are never
cut and the caps never raised. K2 steps 2 to 7 are the benchmark's build, overlay, wiring, fix and run-2 phases; P10 is the
fixture-generator package; the named overlay is the benchmark's designated UI overlay layer (disabled in safe mode).

| When | Frozen |
|---|---|
| Step 2, now | Tasks, briefs, success rules, negative twins, companion checks, volume (unit counts), levels |
| When P10 is done | Fixtures with digests, the literal operands, key and control bindings, limits after the measured unit |
| Before run 1 | Driver, prompts, tools, checker, prices, model, effort, configurations; checked by Astra; dry run on a free runner (non-API test run) |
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
| Reference scripts, checks, replay, sweep, scoring, reports, companion checks | code, no model |
| M3 and M6, scored units | paid Claude API, `claude-opus-5-6`, effort `medium` set explicitly |
| The other nine tasks, scored units | subscription, same model and effort, same two tools |
| Measured unit, rehearsal; diagnosis of failed units at a higher effort, never scored | subscription |
| Second reading of failed traces | Gemini (separate model pool), or a subscription reader |

- The paid channel for M3 and M6 waits for the owner's yes, asked once with the estimate from the measured unit.
- The driver reaches the API only through `spend.send`, with the unit's name (`<run>/<task>/<index>`, matching `spend.UNIT`,
  for example `run1/M3/1`, `run2/M3/1`, `run2/M3/2`), the final request body, a `transport` and a `count`. It refuses a body
  with a field or value that has no price in `spend.BODY`, reserves the worst case, hands the bytes to the transport once and
  books the returned usage. It answers the reply, `stop`, which says why something ends here, and `scope`, which says whether
  that is the unit or the run, the strongest stop on the books included; the driver obeys it before it looks at the reply.
  `Refused` means that nothing was sent, or,
  when it says so, that the reply cannot be booked: then the request stays reserved and the run is over. Of all refusals only
  `UnitCap` ends no more than the unit.
- `spend.py` cannot detect retries inside `transport`: `transport` MUST send the bytes to `POST /v1/messages` at most once,
  with the SDK's automatic retries off, without a beta header, and with no manual retry after a time-out, 429, 5xx or
  connection error: it raises `spend.NoReply` then, the reservation stays open, and the driver may ask again. Whatever else
  it raises ends the run. It answers the SHA-256 of the bytes that it
  sent for this reply, and the finished reply as a dict (with a documented final `stop_reason` -- `end_turn`, `max_tokens`,
  `stop_sequence`, `tool_use`, `pause_turn`, `refusal`, `model_context_window_exceeded`, or `schema_enforcement_failed` --
  and whole usage included; an unfinished streaming start event with `stop_reason: null` is refused and stops the run). On
  `schema_enforcement_failed`, the reply settles, the driver throws such a reply away and runs none of its tools, and a
  resend is a new request with its own reservation.
- `count` asks the free token counting endpoint about the same body. The USD 100 cap is a guarantee: it never trusts `count`
  and always weighs the full payload-byte bound. A unit's cap (USD 8 for M3, USD 4 for M6) is not a guarantee because it uses
  `count`: a wrong count can take a unit past its cap by one request (at most USD 92 past M3's USD 8 cap and USD 96 past M6's
  USD 4 cap, reaching USD 100 in one request), never past the USD 100, and the unit then stops. That is the ledger's own
  bound; a request that fits the model's window of 1,000,000 tokens costs at most USD 5.32 at the five-minute write price.
  A request without a reply weighs its full bound against its unit too, so no second one follows on a wrong count. A null
  cache count books the whole reservation and the unit goes on. Without `count` a unit that
  needs twice the planned tokens does not finish under its cap. Under the unchanged unit caps (USD 8 for M3, USD 4 for M6)
  with exact counts and advance reservations, M3 finishes up to 2.54x the plan and M6 up to 2.26x without thinking blocks, or
  up to 2.19x (M3) and 1.91x (M6) when thinking blocks count the unit's prior output; neither finishes at 3x.
- Each body says `inference_geo` `global` and `service_tier` `standard_only` (because a workspace default may select dearer
  US-only or Priority Tier inference), sets `max_tokens` to 16,000, requires `metadata.user_id` equal to the unit name, sets
  the five-minute cache (`cache_control: {"type": "ephemeral", "ttl": "5m"}` at top level or on the last stable prefix
  block), and offers only the two tools. Fast mode, server-side tools and a fallback model are refused.
- A request without a reply stays reserved at its worst case: after a time-out, and also after a rate limit or an overload.
  So the driver paces its requests, and a unit survives only a few of these.
- The ledger lies under the home folder: one budget for each user of a machine, whatever checkout the driver runs in.
  `spend.py create` is run once; read-only preflight uses `spend.py status --read-only` (which opens no lock and writes no
  file). A ledger that is refused is looked at by a person and never made anew. Paid units run as one user on one machine.
- The spend limit of the account in the Claude Console (`platform.claude.com/spending/spend-limits`) is the second,
  independent lock, for all that the ledger cannot see. The owner sets it before run 1. It counts a calendar month and
  everything the organization uses; a workspace made for these runs can have a limit of its own.
- When a unit is dearer than assumed, in this order: shorten the observations (before the freeze, for all units); move M6 to
  the subscription; move M3 there too. No task, check, repetition or effort is dropped to save money. If the estimate for one
  pair is above USD 10, the first two steps are taken without asking.
