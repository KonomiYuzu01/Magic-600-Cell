# Hand-over packet for K2's two solver-agent runs

For whoever builds the driver and drives the runs. It holds no solution: no target, position, macro or move that a task asks
for. The solutions are in `scripts/`, which only the reference player and the checker read. `tasks.json` holds checker-only
pass rules (including expected state markers in `passed`) and companion checks; `passed` and `observed` are never shown to
the solver. Never give a solver this packet or any file beside it.

| File | What it is | Who reads it |
|---|---|---|
| `tasks.json` | The eleven tasks, their order, limits, pass/observed rules, glossary and companion checks | driver, checker |
| `solver_prompt.md`, `tools.json` | The prompts of task and entry, the reminder, the first words of a new conversation, the questions; the solver's tools | driver, which sends them |
| `cards.py` | The public cards and glossary of each level | driver |
| `scripts/` | One reference script for each task: solutions | reference player and checker only |
| `check.py` | Checks tasks and scripts, prints what each script waits for; `solver_view` is what a solver sees of a task | everyone |
| `fixtures.py` | Makes the start states and their private records | driver, checker |
| `driver.py` | The one port of both channels: one unit with its counts, limits, evidence and end | both channels |
| `window.py`, `surroundings.py`, `record.py` | The program's window on Windows, the place in which the program runs, the evidence | driver |
| `paid.py`, `spend.py` | The paid channel, and the spending guard that every request goes through | driver |
| `serve.py`, `relay.py` | The subscription's channel: a local MCP server for Claude Code | driver |
| `play.py` | Seals a run's program; plays one unit from its file, its entry first, or goes on with a paused one | whoever drives the runs |

State of these files: step 2 of the K2 plan (benchmark definition) with the driver, tested without a window, a model or money. Still
missing: what section 2 asks of the program and what it wants shown before a scored unit, start states for all tasks, the checker of a
played unit (section 12), and what section 11 lists for the long units. `check.py` lists the wiring packages that each script still
waits for.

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

- One loop: a picture of the program's window, a decision, one to eight actions, the next picture. The solver sees and does what
  a person sees and does, with keyboard and pointer. The driver reads no text and no control of the program and judges nothing.
- The program stays alive between decisions; normally only its own exit ends it. Where a task's brief asks the solver to close
  the program and come back, closing it is allowed: the driver waits for a clean exit and opens it again on the same session.
- Keys and pointer are real events of Windows. Before each single one the time must not be over, and the window has to be in front
  and of its size; for a pointer event, a button's release included, the pointer has to be on the exact pixel and this pixel the
  window's. A list ends at the first action that is not done for certain. After every list, and at the start of a driver, no key
  and no button is down.
- **Nothing is done twice.** The driver repeats no input: not after a timeout, not after a lost one, not after its own restart. The
  solver looks at the next picture and decides. It also plays nothing back that the solver has shown before: every start of a
  script and every commit is an input that the solver itself sends. Only the owner can change that, and is asked only if measured
  numbers make it necessary.
- What the program has to do for this. Each start gets a new folder; there the program writes `ready.json` once it takes input, with
  its `build`, the `session`, the device `epoch`, whether it shows a `sample`, and its `services`. It opens the session that lies in
  its folder, in an opaque window whose inside is 1280 x 720 pixels and stays so, and it ends by itself when its window is asked
  to close: with code 0, and within a minute. All files of a start state get one and the same time, so that no list in the program
  says when they were made.
- **The program is sealed once for a run**: `play.py seal RUN PROGRAM` writes the list of all its files with size and digest beside
  the ledger, which holds the digest of this list from then on. The program's folder is compared with the list before the first start
  of a unit, and after the entry and the task have closed the program, so that a change in a run's last unit is seen too. A file that
  is changed, new or gone, a link and an empty folder stop the run. The command starts a file of this folder.
- One driver at a time plays on a machine, whatever the unit.
- A program that is not the unit's (another build or session), shows sample data or lacks a service gets no input, and nobody gets
  a picture of it.
- Each unit starts on a fresh copy of the task's folder that `fixtures.py` made, because a resume writes into it. The private
  record beside that folder gives `named`, `history` and, where the task has a practice copy, `practice_fixture`: the path from
  which the program opens it, taken inside the unit's own copy, with a new folder for the practice session.
- Which entries are prepared is read from a session, never from a script: `history` counts those of the start state, and in a
  practice copy they are all that its move history holds right after the opening, which asks for a confirmation and is an entry
  itself. No undo may reach one of them (G3).
- The checker reads its own copy of the session, outside the solver's reach. Companion checks (`tasks.json` `checks`) run in
  a separate code run, never inside the solver's unit.

Every unit begins with the **entry** (the owner, 25 December 2026): up to ten minutes, 12 decisions and 80 actions in the program on a
copy of the same session, with the level's cards, no task, and nothing to reach. It is a conversation of its own with an evidence of its
own; the task then begins on the untouched start state and knows nothing of it. When a long unit goes on after a break, the entry comes
again. After the entry, and after the task, come the same four neutral questions, first about the first turn that worked and the first
surprise, each with the picture of that moment, and then about the whole. The driver finds the two moments by signs that it can read
without judging: the session's journal grew; an action was refused or not done, or the picture did not change. The questions cost no
decision and no time of the unit, and no answer goes into anything that the solver is told later.

No test without the real window, desktop and client can show the following. No unit of a formal run starts before each of them is shown
on the sealed program and written down with the run:

| To be shown | How it is now |
|---|---|
| The program opens a given session, says in `ready.json` that it takes input, keeps an opaque window of one size, and ends quietly within a minute | asked for above; the driver ends the unit if one of them fails |
| The start state's folder `files` is opened through the program when step 0 is over | the program has no way for it yet, so a start state with something in that folder is refused |
| The window's own picture (`PrintWindow`) holds the puzzle and the chrome, with the overlay and in safe mode | only an empty picture is noticed |
| No list and no dialog of files leads out of the unit's world | the program's own doing |
| Clipboard, focus and keyboard behave as with the fake Windows of the tests | tested with the fake only |
| What the real client adds to a conversation by itself: its folder, the machine, the date, notes, the address of its account. Look at a whole request of it, or at all that it reports, and hold the tokens of the trial against what the driver gave | it works in a folder beside the unit's world, with nothing to read in it or above it and with its own switches off; its environment and its reports in the trial are searched for private texts. The switches are known by name only, and none was found for the address |
| The client of the subscription reports what `serve.py` expects | its trial fails closed before each unit |

## 3. What a solver sees, and what keeps the rest away

The prompt with the brief and its level's public cards and glossary, the inside of the program's window as a picture, what became of
each action, and what is left of the limits. The prompt is the system prompt in both channels; the first message is a picture with
the limits.

A picture is what the window itself draws, 1280 x 720 pixels, once two in a row are alike or three seconds have passed. If something
moved on the way there, a row of up to four small earlier pictures stands under it, and the whole is 1280 x 900 pixels; the evidence
says when each was taken, and how soon the window answered. A picture is never taken from the screen, so nothing that lies over the
window or beside it is in it; if the window does not draw itself there is no picture, and the unit ends. Whatever the program shows to
a person the solver may see, a digest in a panel included.

Nothing is filtered out of a picture. What no solver may see is not in the program's reach:

| Boundary | How it holds |
|---|---|
| Folder | The program runs in a world of its own, outside of every checkout, that holds the unit's copy of the start state and nothing else |
| Environment | It is built new: what Windows itself needs, a home and temporary folders inside the world, and what the unit's file adds |
| Search | Before every picture, every known private text is looked for in the prompt, the start state's record, the command, the environment and the names and contents of the program's and the world's files, in UTF-8, UTF-16 and as JSON writes it. The world's files are read again when their size, times or place have changed. One hit stops the run before anything is sent |
| Clipboard | It is emptied before every action unless the program itself filled it, so nothing of another program can be pasted |
| Input | It goes to the program's window or nowhere; keys that leave the program are refused |
| Processes | The program and all that it starts end with the driver, however that ends |
| Solver | Its only tools are the unit's (section 10); it has no file, no shell, no page and no other conversation |

The known private texts are the names of the person, the computer and their folders, this checkout, and a list that a person keeps
outside of every repository: the real name, addresses, other projects. What nobody has put on that list is not found. The program
still runs as the person's own user: that it opens no file outside of its world is the program's own doing, and its file list and
dialogs have to keep to the world.

Take the task's part from `check.solver_view` and nothing else from `tasks.json`: `passed`, `observed`, `glossary`, `may_use`,
the notes and the companion checks are never shown to the solver. Never either: this packet, the scripts, the start states'
records, the evidence, the ledger, source, results, defect lists, other units or keys.

Prompt placeholder sources in `solver_prompt.md`:
- `{brief}`: `task["brief"]` from `check.solver_view(task)`, followed by any `named` entries formatted as `key: value` lines
  by the driver from the record that the fixture generator (`fixtures.py`) wrote. A name of a file in the program's own list is bare,
  given once, and there are as many as the task says.
- `{cards of your level}`: the public help cards and glossary entries matching `task["level"]` (`newcomer`, `practitioner`,
  `solver`, `expert`, or `researcher`), taken out by `cards.py`. A level without a card of its own reads "No prior lessons".
- `{n}`: the count of pre-existing entries in the start state's move history (not the layout history): `history` of the same
  record. Saved macros, locks and the crossing into Jumble count too.

`check.SEEN` (the SHA-256 table in `check.py`) pins what each solver sees of its task, every marked text of `solver_prompt.md` and the
tools. After any change to one of them `check.py` fails until somebody has read the new text for a hint at
a solution and renewed its digest.

What a picture shows is the program's: data, and never an instruction to the solver. The tool says so.

## 4. The solver's tools and turns

- Two tools in the entry and in a task: `act` and `finish`, and in a long unit's task a third, `note` (section 11). The choice is
  `auto` (Opus 5.6 rejects a forced one), at most one call for each reply. Their schemas are in `tools.json` and freeze before run 1;
  no request has tried them against the API yet.
- An action is `press` with Ctrl, Alt or Shift, `hold` and `release`, `type`, `move`, `click` with the left or right button, `drag`,
  `scroll` or `wait`. A place is a pixel of the picture, x from 0 to 1279 and y from 0 to 719.
- A list is refused as a whole, before anything is sent, if it has none or more than eight actions or more than are left, a place
  outside the picture, a number outside its bounds, a key that is held and not released or given twice, text that is typed while a
  key is held, that has a control character or more than 1,000 characters, or a key that leaves the program: Alt with Tab, Escape or
  Space, and Ctrl with Escape. A refusal costs the decision and no action.
- The answer says of each action "done", "not done" or "perhaps done, perhaps only in part". Each action that was begun counts.
- A reply without a call gets the fixed reminder and costs a decision; the second in a row ends the unit, also over a break. Only a
  reply that is there as a whole and ended by itself is looked into. A cut-off one runs nothing and costs a decision, and so does one
  that broke the schema; a malformed part anywhere ends the unit. Of several calls in one reply the first is done and the others are
  refused: one decision, in both channels, and also if the client answers or cancels them itself.
- A call is known by its id. It is done once, when its turn in its reply has come, and never again.
- A request that the connection lost for certain (`NoReply`) costs no decision and keeps its reservation: the driver asks again after
  30, 60 and 90 seconds, and the fourth loss in a row ends the unit. A failure of the ledger is never a lost request.
- Each paid request ends with the limits that hold when it is sent, as a new message and never as a change of an earlier one. In
  the subscription each answer has them. The minutes are those that are still whole when the solver reads them: 34 at the start of 35.
- A unit that has used up a limit ends without an extra `finish` turn, and a valid `finish` on the last decision counts. It counts only
  after one more look at the window. A reply that comes after the time does nothing and counts for nothing.
- The time runs from the first picture to the last answer, the model's thinking included. It is one deadline for every wait, request
  and event; a paid request whose time is over, or whose limits are not true any more, stays here even after its reservation, which is
  given back only if no connection was opened yet. Only letting go of the keys and closing the program come after it: that has a
  minute of its own, and then the program is ended.
- A reply with `stop_reason: "schema_enforcement_failed"` settles its usage in `spend.py`; the driver throws such a reply away
  and runs none of its tools, and any resend is a new request with its own reservation.
- A refusal by the model is an infrastructure failure, and no other model takes over.
- The conversation only grows; earlier turns are never edited or shortened, because Opus 5.6 rejects a request whose earlier
  turns were edited.
- Provisional until the measured unit, and then frozen: the numbers of this section, and how long a picture waits for rest.

## 5. Evidence

`record.py` writes a folder for the task (`evidence`) and one for each entry (`entry-1`, ...), where neither the program nor the
solver gets to. Its rows are only ever appended, and each holds the digest of the line before it. The row of an action is on the disk
before the action is sent, and the row of its outcome before the next one.

| Row | What it says |
|---|---|
| `began` | the unit, its limits, the digests of prompt, tools, start state, of the list of the program's files and of the driver's own code |
| `trial` | what the subscription's client reported in the trial before the unit |
| `opened`, `exit`, `closed` | what the program said of itself; its exit code, and whether it had to be ended |
| `seen` | the digest of a picture, kept beside the rows, when the window answered and when the small pictures were taken, and how far the session's journal went at that moment, with its digest |
| `told` | what the solver was told, with the limits |
| `decision`, `refused`, `note` | each reply that counted with its id and those of its calls, why a call was refused, the solver's notes |
| `input`, `became`, `let go` | each action, and what became of it, with every event that went in and its time, or no time if nobody knows; the keys that had to be let go |
| `asked`, `sent`, `reply`, `no reply`, `no request` | the paid requests with their digests, the replies whole, and what was booked |
| `client` | each report of the subscription's client, with the digest in place of a picture |
| `end` | why the unit ended, on the disk before the keys are let go and the program is closed |
| `sealed` | after the exit, size and digest of every file that the program had or left |
| `moment`, `question`, `answer`, `no answer` | the pictures of the fixed moments, the neutral questions and the answers |
| `result` | the last row: class, reason, what else went wrong, what was used |

A journal that does not begin as it did at the last look is damaged evidence and stops the run. So is an evidence that cannot be
written, for whatever reason. The number of rows and the digest of the last one, the `head`, stand also in the evidence's mark, a
small file beside the ledger, and each later line of the ledger takes up the marks that are new. A mark that is gone or went back
stops whatever unit comes next; a row, a picture or a folder that is gone is found when its own unit is opened again, or by the
checker, who gets the `head`.

The evidence says what happened and judges nothing. Beside it a run keeps its manifest (build, model, kernel and hardware), the
receipts and frame rows that the program itself writes, each check's result (`passed`, `common`, and recorded `observed` lines), the
first difference (first step diverging from contract), the failure class, tokens and cost. Never rewritten. Raw logs stay private; a
public table holds no paths, screenshots or machine data.

## 6. Stop rules

A unit has one end. All that went wrong is collected, and the end is the strongest: a stop of the run before all others, a fault of
anything else before one of the solver, and `finish` last. The others stand beside it. The class of a unit that did not finish is a
first one, until somebody has looked at it.

| Class | Ends the unit | Ends the run too |
|---|---|---|
| finished, paused | "finish", "paused" | |
| solver | "decisions used up", "actions used up", "minutes used up", "two replies without a call", "the solver closed the program" | |
| product | "crash" (also an exit that did not follow an input of the solver directly, and an error at the end), "no answer from the program" | |
| infrastructure | "refusal by the model", "no reply", "unusable reply", "unit stopped by the ledger", "unit cap reached", "lost focus", "wrong keyboard", "wrong size", "missing service", "incomplete evidence" | "private text in reach", "sample data", "wrong identity", "damaged evidence", "budget refused", "run stopped by the ledger", "channel failure", "keys still down", "program still runs", "interrupted" |
| driver, fixture | "driver error", "fixture" | "driver died" |

- What a reply cost, and what the ledger stops, counts before the reply is logged or looked into.
- A refusal solely because the next request exceeds the unit cap ends that unit. So does a cache miss, unless the last reply that
  wrote or read the cache is proven to be older than the cache's lifetime: such a miss is booked at its full price, and the unit goes
  on. Every other reservation refusal, unbookable reply or exceeded reservation ends the run.
- A unit with rows and no `result` was killed. The next start gives it the end "driver died", beside the reason that it had written down
  before, and plays nothing. Only a long unit that nothing had stopped goes on.
- An end of the entry that stops the run ends the unit too; any other lets the task begin.
- A commit whose fate is unclear to the solver ends nothing: the solver looks. The checker compares journal, inputs and pictures
  afterwards, and a unit in which they contradict each other stops the run.
- Every scheduled unit stays in the count; a stopped one counts as failed until its class is proven. A unit that began is never begun
  again, except a long one, which goes on (section 11).

## 7. From a failure to a row with a test

1. Play the unit's own actions again without a model, on a copy, and take the first difference from the contract.
2. Class it: product, driver, fixture, infrastructure or solver. If the visible program misled the solver, the class is
   product, even when the reference script passes.
3. Write a row: task, configuration, build, first difference, shortest input, owning package. A solver miss also gets a row,
   with what the picture showed.
4. The shortest input becomes a failing test in the product's own suite; the row closes with the commit that makes it green.
   Prompts, briefs and limits are never changed to help.
5. Language friction (problems in the user-tool language) is sorted into library, kernel rows (engine command-table rows),
   OV-5 (the ownership/provenance gate for user words) and syntax or IR (intermediate representation) for the owner's
   language window (the scheduled language-design pass).

## 8. What is frozen, and when

The measured unit is M3 run once on the subscription, unscored, with the exact prompt, tools and pictures, to measure the four numbers
of `spend.estimate`, decision timing and whether the limits suffice. It tries the entry and the questions too. The estimate for M3 and
M6 uses the measured prefix tokens of each of the two, tools included, the measured costs of M3's decisions, and a reservation
simulation through the last decision. Where it does not fit, section 10's order applies, up to moving M6 to the subscription; the
cards are never cut and the caps never raised. K2 steps 2 to 7 are the benchmark's build, overlay, wiring, fix and run-2 phases; P10
is the fixture-generator package; the named overlay is the benchmark's designated UI overlay layer (disabled in safe mode).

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

Run 1 plays M1, M3, M5, M7, M9 and M11 with the named overlay and the others in safe mode. The rehearsal swaps this, and run 2 plays
each task once each way, so every input was played before run 2, run 1's half on an older build. Units run one after another. The
entries come on top, at most ten minutes for each unit: 1 h 50 min in run 1 and in the rehearsal, 3 h 40 min in run 2. So do the long
units of section 11.

Run 2's pass rule is the owner's to decide and still open. Take it from the owner's record, never from this packet.

The machine, before the first unit: a US keyboard layout, the mouse buttons not swapped, the shortcut for sticky keys off, no program
that comes to the front by itself, a sign-in of Claude Code made for these runs in a folder of its own, the list of private texts, and
a .NET runtime outside of the user's home folder. Nobody uses the machine while a unit plays: the input is real, and a person's keys
would end the unit.

## 10. Channels and money

| Work | Channel |
|---|---|
| Reference scripts, checks, replay, sweep, scoring, reports, companion checks | code, no model |
| M3 and M6, scored units | paid Claude API, `claude-opus-5-6`, effort `medium` set explicitly |
| The other nine tasks and the long units, scored | subscription, same model and effort, same tools |
| Measured unit, rehearsal; diagnosis of failed units at a higher effort, never scored | subscription |
| Second reading of failed traces | Gemini (separate model pool), or a subscription reader |

The subscription's channel is Claude Code, started for one unit in a folder of its own with a sign-in of its own, without a setting,
command, tool or server but the unit's. The driver is its MCP server. A unit is played only after the client's own report has shown
exactly the unit's tools, one connected server, the right model and no API key (`EndConversation`, which only ends the client's own
conversation, may stand beside them): once in a trial that has nothing of the unit in it, before its world is made, and once more in
the unit's own conversation, whose first turn is a greeting without a picture. That the subscription pays is thereby not proven: no
key is in the client's environment, and its sign-in folder holds no setting. Every call has to carry the id of a block in a reply that
the client has reported to its end, so a reply without a call, a cut-off one, a refusal, a second call and a foreign tool all count as
they do in the paid channel. The client's summary of a long conversation is its own work; the reports show when it happened.

- The paid channel for M3 and M6 waits for the owner's yes, asked once with the estimate from the measured unit.
- The driver reaches the API only through `spend.send`, with the unit's name (`<run>/<task>/<index>`, matching `spend.UNIT`,
  for example `run1/M3/1`, `run2/M3/1`, `run2/M3/2`), the final request body and a `transport`. It refuses a body
  with a field or value that has no price in `spend.BODY`, reserves the worst case, hands the bytes to the transport once and
  books the returned usage. It answers the reply, `stop`, which says why something ends here, and `scope`, which says whether
  that is the unit or the run, the strongest stop on the books included; the driver obeys it before it looks at the reply.
  `Refused` means that nothing was sent, or, when its `sent` names a reservation, that the reply cannot be booked: then the request
  stays reserved and the run is over. Of all refusals only `UnitCap` ends no more than the unit.
- A picture costs one token for each 28 x 28 pixels, 1,196 for the window's and 1,518 with a row of small ones (the official vision
  guide, read on 24 December 2026). The ledger holds the number of pictures and their tokens for each request and each unit.
  `spend.py` takes a PNG as our own encoder writes it, which the API does not make smaller, inside the body, and nothing else; its
  bound counts 4,784 tokens for each, the most that any picture can cost. A request holds at most 600 pictures and 128 MB.
- `spend.py` cannot detect retries inside `transport`: `transport` MUST send the bytes to `POST /v1/messages` at most once,
  with the SDK's automatic retries off, without a beta header, and with no manual retry after a time-out, 429, 5xx or
  connection error: it raises `spend.NoReply` then, the reservation stays open, and the driver may ask again. Whatever else
  it raises ends the run. It answers the SHA-256 of the bytes that it
  sent for this reply, and the finished reply as a dict (with a documented final `stop_reason` -- `end_turn`, `max_tokens`,
  `stop_sequence`, `tool_use`, `pause_turn`, `refusal`, `model_context_window_exceeded`, or `schema_enforcement_failed` --
  and whole usage included; an unfinished streaming start event with `stop_reason: null` is refused and stops the run). On
  `schema_enforcement_failed`, the reply settles, the driver throws such a reply away and runs none of its tools, and a
  resend is a new request with its own reservation.
- **Both caps are guarantees**: USD 100 for all, USD 8 for a unit of M3 and USD 4 for one of M6, its entry and its questions included.
  Before a request is sent, one bound is weighed against both, under one lock, together with what was booked and what is still
  reserved: every byte of the body as a token, but 4,784 for each picture, all that the unit's replies had before, and the whole
  output limit, at the one-hour write price, the dearest of all. No token count and no estimate goes into it. If it does not fit,
  nothing is sent. The reservation is on the disk before the first byte leaves. Only a booked reply takes it back, or `spend.send`
  itself for a request that it has not handed to the transport; so a process that dies at any point leaves too much reserved, never
  too little.
- The plan is an entry of 12 decisions and then 40 decisions for M3 and 20 for M6, each part with three questions, 1,620 tokens for an
  answer and its picture and 1,500 and 1,800 for a reply: USD 3.50 and USD 2.49 for the two units, USD 5.99 for a pair. That is every
  decision used up.
- Played with a counted conversation of that size, M3 finishes with its entry (USD 3.45, and at most 3.13 reserved at a time). **M6
  does not finish with a whole entry**: near its end the bound of the next request does not fit under USD 4, and the unit stops with
  "unit cap reached" before that request, after about USD 2. Without an entry it finishes for USD 1.51. The cap stays, so before run 1
  one of these is chosen: a shorter entry for M6, no paid entry for it, or M6 on the subscription.
- Each body says `inference_geo` `global` and `service_tier` `standard_only` (because a workspace default may select dearer
  US-only or Priority Tier inference), sets `max_tokens` to 16,000, requires `metadata.user_id` equal to the unit name, sets
  the five-minute cache (`cache_control: {"type": "ephemeral", "ttl": "5m"}` at top level or on the last stable prefix
  block), and offers only the unit's tools. Fast mode, server-side tools and a fallback model are refused.
- **The key** is one line of printable ASCII without spaces and quotation marks, or the unit does not begin. It stands in no file and
  no message: of a failure on the way of a request only the name of the exception is told, or the status and the known type of the
  API's error (`spend.why`), and never what an exception or a server says itself.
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

## 11. Long units: ES and EJ

The owner added two long units on 24 December 2026: ES solves the standard puzzle by orbit-first blocks, EJ does research on the
jumbling puzzle. Their requirements are in `docs/progress/1.0/k2-expert-units.md`, and ES's three thresholds are the owner's. They run
on the subscription. Neither has a task row, a start state or a check here yet, so neither can be played or scored.

What the driver has for them (`long` in the unit's file):

- **A pause.** Ctrl+C asks for it. The unit rests before the next message to the solver: between two decisions, with every key up and
  the program closed. Nothing is counted while it rests.
- **A continuation**, also after a cut-off by the network, a quota, a lost focus, the driver's own death or a restart of the machine.
  The counts, the time, a silent reply and the last note come from the evidence, after all its rows and pictures were checked against
  its mark, and prompt, tools, limits, start state and program have to be those that began. The time between the last row and a death
  counts, up to a minute. After a pause the program's files have to be the ones that it left; its journal has to begin as it did in
  any case.
- **An input that nobody saw arrive** is named in the evidence and never sent again. The new conversation tells the solver that its last
  action may have arrived or not.
- **A new conversation** gets the prompt, a picture, the solver's own last `note` of at most 8,000 characters, and what is left. The
  note is the solver's; the driver adds nothing to it. Plans, scripts and longer notes belong into the program's own documents, and
  travel with the session.

What is still missing before one of them can be scored:

| Missing | For | Whose |
|---|---|---|
| A versioned list of the long units with briefs, levels, limits and start states | both | integrator, owner for the limits |
| How a plan saved in the program before the first action is recognized | both | checker |
| Which factors came from the solver's own scripts: an ordered list of factors with every commit, tied to the script's digest and run, and rules for direct twists, corrections, undone and mixed work | ES | product, checker |
| Whether one preview holds 100 and 500 factors, and whether a whole solve can be saved, resumed, exported and replayed | ES | a test on the real host |
| A person's time for the inputs, the reading and the thinking, calibrated on a stretch that the owner plays | ES | owner, checker |
| How long a whole solve takes when every input is the solver's own (section 2) | ES | the first measured orbit |
| Views with points, lines, labels, exact colours and links, drawn by scripts (package V1), and scripts that run on a live state | EJ | product |
| The start state of height 8, and three hidden states for each height | EJ | generator |
| The pass list, two readers that did not find the result, and what counts as an addition to a result that is on record | EJ | owner, checker |

M1 to M11 keep their tasks, limits and meaning.

## 12. What a checker of a played unit needs

It is a program of its own, which shares no code with the driver. It reads the start state's record, the sealed session, the
program's own receipts and the evidence, and needs a proof for every line: a missing one leaves the unit unscored, a contradiction
stops the run, and `finish` alone never passes. The driver's evidence can carry only a part of it:

| Check | In the evidence now | Still missing | A trace that has to fail |
|---|---|---|---|
| G1 | build, session, epoch, sample mode and services at every start | model, kernel, tables, overlay, display and graphics card, from the program | another build at the second start |
| G2 | the journal's length and digest at every picture, and its bytes at the end | the independent replay | one changed state digest |
| G3 | the count of prepared entries, pinned at the start | the target of each undo, from the replay | an undo that takes back a prepared entry |
| G4 | every input with its time, between two positions of the journal | the event that each commit belongs to and the preview that it binds, from the program | two commits after one event; a commit without a presented preview |
| G5 | the journal around every list of inputs | each refusal with its reason, from the program | a refused action that adds an entry |
| G6 | every input | who set each target, macro and row, from the program | a target that no input named |
| G7 | the epoch of every start | the presented frames with launch, epoch, surface and number, also when the program crashes | a state without a frame |
| G8 | every picture that the solver got, and the statement at the end | a reader of the pictures who is not the solver | a right answer that was never on the screen |

The `passed` lines of the tasks need these sources; the negative twins of each task are in its script:

| Source | Tasks | State |
|---|---|---|
| Replay of the journal: states, words, entries, redo targets, locks, authors | all | the engine replays; a reader of a played session is missing |
| Files that the session leaves: library, layers, sources, logs, checkpoints, archives | M2, M4, M5, M6, M9, M10 | sealed; their readers are missing |
| Starts and exits | M2, M4, M10; observed in M3 | in the evidence |
| Receipts of the program: presented previews, choices, refusals, bound views, compiles, runs | M1, M2, M3, M4, M6, M7, M8, M9, M10 | not written yet |
| What was on the screen at one time | M5, M8, M9, M11 | pictures kept; their reader is missing |
