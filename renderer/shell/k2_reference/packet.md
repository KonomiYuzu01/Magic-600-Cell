# Hand-over packet for K2's two solver-agent runs

For whoever builds the driver and drives the runs. It holds no solution: no target, position, macro or move that a task asks
for. The solutions are in `scripts/`, which only the reference player and the checker read. `tasks.json` holds checker-only
pass rules (including expected state markers in `passed`) and companion checks; `passed` and `observed` are never shown to
the solver. Never give a solver this packet or any file beside it.

| File | What it is | Who reads it |
|---|---|---|
| `tasks.json` | The eleven tasks, their order, limits, pass/observed rules, glossary and companion checks | driver, checker |
| `solver_prompt.md`, `tools.json` | The prompts of task and entry, the reminder, the first words of a new conversation, the questions, the form of the report; the solver's tools | driver, which sends them |
| `feel.json`, `feel.py` | How the program feels: people, moments, questions, form and measures; takes the report back, and reads out what a unit left about it | driver, second reader |
| `feel_list.py` | Makes one list from all reports of a run, and says what of it is still open (section 7) | whoever drives the runs |
| `cards.py` | The public cards and glossary of each level; for a long unit also its hand-over | driver |
| `handover.md` | The method and the tools that the solver of a long unit knows, without a seed, a place or a result | driver |
| `scripts/` | One reference script for each task: solutions | reference player and checker only |
| `check.py` | Checks tasks and scripts, prints what each script waits for; `solver_view` is what a solver sees of a task | everyone |
| `checking.md` | What a checker of a played unit needs | whoever builds the checker |
| `fixtures.py`, `ej_words.json` | Makes the start states and their private records; the words of EJ's start states: solutions | driver, checker |
| `driver.py` | The one port of both channels: one unit with its counts, limits, evidence and end | both channels |
| `window.py`, `surroundings.py`, `record.py` | The program's window on Windows, the place in which the program runs, the evidence | driver |
| `paid.py`, `spend.py` | The paid channel, and the spending guard that every request goes through | driver |
| `serve.py`, `relay.py` | The subscription's channel: a local MCP server for Claude Code | driver |
| `play.py` | Seals a run's program; plays one unit from its file, its entry first, or goes on with a paused one; finds imported macros in the judge's reports | whoever drives the runs |
| `facts.py` | What a program is by its own files: its build, kernel, tables, overlay and models | `play.py` |
| `calls.py` | How many calls of Codex a formal run may still make; starts each of them | whoever drives the runs |
| `private_record.py` | The private record of an attempt, if the unit's file asks for one | driver, checker |
| `handson.py`, `handson/` | Plays a short unscored hands-on in the program's window and makes its pictures and sheet; the scripts of the two outside readers | whoever drives the runs; a reader gets only what it makes |

State of these files on 28 December 2026: the benchmark, the driver with both channels, and the generator of the start states are there.
All of it was tested without the program's window, a model or money, on stand-ins for them, and nothing was played yet. All eleven tasks
have a start state, and the three visible and nine hidden ones of EJ are made. Missing: what makes
the folder that `play.py seal` wants (section 2), what section 2 wants shown before a scored unit, the measured unit (section 8), and what
section 11 lists for the long units. The list of wiring packages that `check.py` prints for each script is the plan's: which of them have
been merged since, it does not know.

## 1. Roles

- Claude Opus, the integrator, builds driver, generator and checker and sorts failures; its own session never plays a scored
  unit.
- Codex Astra (review agent) checks driver, prompts, checks and leak tests before each freeze.
- Solver agents get one fresh context for each unit (one task played once in one UI mode) and see only the program.
- Astra and Gemini each read every unit of both runs on their own, the passed ones too: why something failed, how the first minutes feel, and
  what they suggest (owner, 27 December 2026). A run's list of units names both readings of each, and its report is not finished before.
- Gemini, or a fresh small Claude reader, also reads failed traces a second time, from cleaned text only.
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
- **The actions of a reply end at a preview.** Before every action the driver asks how many previews the program has put up. If there is
  one that came after the solver's last picture, nothing more of the list is done, whether it came from an action of this list, from a
  computation that took its time, or while the solver was thinking. What was left out is never kept for later: the solver gets the picture
  and one sentence that says so, and decides again. So a preview and its commit are always two decisions with a picture between them, in
  both channels alike. An action is never cut in two for this, and between two actions the driver waits a quarter of a second, so that
  what the first one brings can come up. The last look at the count is right before an action's first event, after its row and the clipboard:
  an action that ends there was begun and counts, and nothing of it went in.
- **Nothing is done twice.** The driver repeats no input: not after a timeout, not after a lost one, not after its own restart. The
  solver looks at the next picture and decides. It also plays nothing back that the solver has shown before: every start of a
  script and every commit is an input that the solver itself sends. Only the owner can change that, and is asked only if measured
  numbers make it necessary.
- What the program has to do for this. Each start gets a new folder; there the program writes `ready.json` once it takes input, with
  its `build` (which it only repeats from its environment), the `session`, the device `epoch`, whether it shows a `sample`, and its `services`. Beside it, and before it, it makes an
  empty file `previews`, and adds one line for every preview that can be committed, no later than it shows it, whoever asked for it and
  also when it takes the place of another one. The driver counts the lines and reads nothing in them; without the file no unit is played.
  The program opens the session that lies in its folder, in an opaque window whose inside is 1280 x 720 pixels and stays so, and it ends by itself when its window is asked
  to close: with code 0, and within a minute. All files of a start state get one and the same time, so that no list in the program
  says when they were made.
- **The program is sealed once for a run**: `play.py seal RUN PROGRAM` writes the list of all its files with size and digest beside
  the ledger, which holds the digest of this list from then on. The program's folder is compared with the list before the first start
  of a unit, and after the entry and the task have closed the program, so that a change in a run's last unit is seen too. A file that
  is changed, new or gone, a link and an empty folder stop the run. The command starts a file of this folder.
- **The seal says what the program is**, by its own files (`facts.py`): its build, the kernel and the tables that its library holds, which
  have to be this checkout's, its two models, and the run's customisations; and it names the graphics card and the screen of the machine.
  A person reads all of it in the answer of `seal`. Each start is held against it before the first picture, and so before the first paid
  request: the files, the build and the models of the start state, the card that the program's own log names, the screen that its window is
  on, and whether it laid the overlay aside. What differs is a "wrong identity" and stops the run; what a start does not show is
  "incomplete evidence". The program does not say its kernel, tables and overlay itself yet: one export of the host that `ready.json`
  repeats would be a better witness than its files. The screen counts with its size and scale alone. They are looked at before a unit begins
  too, and if somebody has changed them, none begins ("wrong size"). In a long unit another card or screen is a pause, and an overlay
  that the program laid aside is only written down: a power cut can tear that file, and a unit of 100 hours does not end over it.
- **`c600-k2-judge` is sealed with it**, where it comes along (section 14). It holds every solve against its own kernel, so one that was built from
  another kernel than the program would refuse each unit, and only when that is over. The two kernels are compared when the folder is packed and
  again at the first start, before the program is opened, and no other one than the sealed gives a verdict.
- That folder holds one product build of `build_product.py`, the engine, and, in `overlay`, the run's customisations. It holds nothing else:
  the build's own logs and caches (`product.json`'s path of Godot, CMake's log, `.godot/mono/temp`) name the person, and the search finds them.
  Each unit gets a copy of `overlay` in its world, or starts in safe mode, as its file says.
- **A formal run is `run1` or `run2`**, and the seal says whether a run is one. No other name begins with "run", here and in the ledger. The
  sealed folder has the run's name in `run.json`, so no unit plays another run's program or draws on its share.
- **No imported macro counts in a formal run** (owner, 26 December 2026). The prompt of its tasks says so in its last line. After the unit
  `play.py imported REPORT...` reads the judge's reports of its solves; one use, or a report that does not say, and the unit is not passed. A
  log that is taken up as a whole (M10), taken back and put back is no macro.
- The practice copy is a second process of the program with a window of its own. The picture is always that of the program's window in front,
  input goes to that one, and its previews are counted with the others. When it has closed, the unit's own window comes to the front again.
  In a unit with a private record, the copy inherits only the pipe handle under a launch number derived from its parent's (`(launch << 32) | k`),
  writes whole rows into the same stream apart from the solve, and must record both its opening and its stop.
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
without judging: the session's journal grew; an action was refused or not done, or the picture did not change. After a task the last
question is the form of the **report on the feel**, the same for every level: at most ten changes to the design in order of weight,
large ones included, then what is plainly broken in a list of its own, and what must not change. An answer that does not fit the form
is asked for once more. The questions cost no decision and no time of the unit, and no answer goes into anything that the solver is
told later. The result says in `report` whether the report is there: without it a unit is not complete, and its end stays the same.

`feel.py read` computes from the evidence what the driver can measure: the time, decisions and actions until the session's journal grew,
how soon the window answered, wrong tries, and changes between keyboard and pointer. From a private record that was kept whole it takes
the first thing that was done and by which command, the presses until a preview was up, what the program refused and why, the steps that
were undone, and the same numbers for the first, second and fifth time that a command did something. The other measures of
`docs/progress/1.0/k2-first-feel.md` are named there as missing, each with the reason: the first result that was wanted, the words on the
screen, look-ups, steps out of a panel or a mode, and what had to be kept in mind.

No test without the real window, desktop and client can show the following. No unit of a formal run starts before each of them is shown
on the sealed program and written down with the run:

| To be shown | How it is now |
|---|---|
| The program opens a given session, says in `ready.json` that it takes input and in `previews` when it puts one up, keeps an opaque window of one size, and ends quietly within a minute | asked for above; the driver ends the unit if one of them fails |
| The start state's folder `files` is opened through the program when step 0 is over | the program opens it by itself, because it lies beside the folder of the session; a name in it is typed as `files/<name>` |
| The practice copy opens, is driven and closes, and the unit's window comes back | shown by the rehearsal of M6 in the real window (28 December 2026), on a build that is not the sealed one |
| The window's own picture (`PrintWindow`) holds the puzzle and the chrome, with the overlay and in safe mode | only an empty picture is noticed |
| No list and no dialog of files leads out of the unit's world | the program's own doing |
| A preview is on the next picture whenever `previews` has counted it, also after a long computation and with a script's preview | the picture is taken at rest, at least a tenth of a second after the count |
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
| Search | Before every picture, every known private text is looked for in the prompt, the start state's record, the command, the environment and the names and contents of the program's and the world's files, in UTF-8, UTF-16 and as JSON writes it. The world's files are read again when their size, times or place have changed. One hit stops the run before anything is sent. Once the program has closed there is one more look, at the graphics driver's caches too, which nobody can read before; no picture comes after it, so a hit is written into the row `sealed` and the result and stops nothing |
| Clipboard | It is emptied before every action unless the program itself filled it, so nothing of another program can be pasted |
| Input | It goes to the program's window or nowhere; keys that leave the program are refused |
| Processes | The program and all that it starts end with the driver, however that ends |
| Client | Each conversation of the subscription's client, its trial too, has a new folder beside the world, so that nothing that it leaves there reaches a later one |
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
- The answer says of each action "done", "not done" or "perhaps done, perhaps only in part". Each action that was begun counts. If the rest
  was left out for a preview, it adds: "What is not done was left out, because the program has put something up that you have not seen
  yet." It does not say what came up: that is the window's to say. Such a decision is counted, and is no refusal.
- A reply without a call gets the fixed reminder and costs a decision; the second in a row ends the unit, also over a break and over the
  driver's death. A whole reply that stands in the evidence without its decision, because the driver died in between, is one decision. Only a
  reply that is there as a whole and ended by itself is looked into. A cut-off one runs nothing and costs a decision, and so does one
  that broke the schema; a malformed part anywhere ends the unit. Of several calls in one reply the first is done and the others are
  refused: one decision, in both channels, and also if the client answers or cancels them itself. If the client still asks for a call of
  a reply that was thrown away, it gets the words that the solver gets for such a reply, and nothing is done or counted for it.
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
- Provisional until the measured unit, and then frozen: the numbers of this section, how long a picture waits for rest, and the quarter of
  a second between two actions.

## 5. Evidence

`record.py` writes a folder for the task (`evidence`) and one for each entry (`entry-1`, ...), where neither the program nor the
solver gets to. Its rows are only ever appended, and each holds the digest of the line before it. The row of an action is on the disk
before the action is sent, and the row of its outcome before the next one. The evidence's mark holds each row before the log gets it. So
if a power cut breaks a row off, the next driver completes it, or takes it away where it only said what was to come and was never done.

| Row | What it says |
|---|---|
| `began` | the unit, its limits, whether its run is formal, what each start has to show of itself, the digests of prompt, tools, start state, of the list of the program's files and of the driver's own code |
| `trial` | what the subscription's client reported in the trial before the unit |
| `opened`, `exit`, `closed` | what the program said of itself, and the card, the screen and the overlay that this start showed, with the digest of the customisation file that it found (`customised`); its exit code, whether it had to be ended, and in a long unit whether a press of the solver `asked` it to close |
| `seen` | the digest of a picture, kept beside the rows, when the window answered and when the small pictures were taken, how many previews had come up before the large picture was taken, and how far the session's journal went at that moment, with its digest; in `front` the driver's own click on the title bar, where Windows had not given the window the front |
| `told` | what the solver was told, with the limits, and the row of the look (`seen`) whose picture went with it |
| `decision`, `refused`, `note` | each reply that counted with its id and those of its calls, and `on` which picture it followed: the row that told it, its look, its digest and its previews; why a call was refused; the solver's notes |
| `left out` | the actions of a list that were not begun, because a preview had come up that the solver had not seen |
| `input`, `became`, `let go` | each action, and what became of it, with every event that went in and its time, or no time if nobody knows; the keys that had to be let go |
| `asked`, `sent`, `reply`, `no reply`, `no request` | the paid requests with their digests and that of the last picture in them, the replies whole, and what was booked |
| `client` | each report of the subscription's client, with the digest in place of a picture: what it says that the solver got |
| `end` | why the unit ended, on the disk before the keys are let go and the program is closed |
| `sealed` | after the exit, size and digest of every file that the program had or left, and in `private` where a private text stood then |
| `found` | in a long unit, before anybody plays again: what lies in the program's folder now (`files`), where the last driver sealed nothing or something is not as it was sealed: `since` which row, what is `new`, `other` and `gone`, and what was laid `aside` |
| `moment`, `question`, `answer`, `no answer` | the pictures of the fixed moments, the neutral questions and the answers |
| `report` | the report on the feel as the form wants it, or what keeps the answer from being it |
| `record` | only with a private record: that it began, goes on (with what the driver `mended`, if the one before had died), was kept (sizes and digests of its files, and in `unseen` the launches whose end nobody saw), was lost (why) or stayed open |
| `result` | the last row: class, reason, what else went wrong, what was used |

So each delivered picture is tied to the decision after it. That a preview was whole and in sight on that picture, and that the commit
took this one and no other, only the program can say. The look that `finish` takes is told to nobody, and no `told` names it.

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

This section is for units that are not long; what it means for a long one stands in section 11. A unit has one end. All that went wrong is collected, and the end is the strongest: a stop of the run before all others, a fault of
anything else before one of the solver, and `finish` last. The others stand beside it. The class of a unit that did not finish is a
first one, until somebody has looked at it.

| Class | Ends the unit | Ends the run too |
|---|---|---|
| finished, paused | "finish", "paused" | |
| solver | "decisions used up", "actions used up", "minutes used up", "two replies without a call", "the solver closed the program", "closed over unsaved text" (exit code 4 after an input of the solver; where the driver closes the window it stands beside the end and changes nothing) | |
| product | "crash" (also an exit that did not follow an input of the solver directly, and an error at the end), "no answer from the program" | |
| infrastructure | "refusal by the model", "no reply", "unusable reply", "unit stopped by the ledger", "unit cap reached", "lost focus", "wrong keyboard", "wrong size", "missing service", "incomplete evidence" | "private text in reach", "sample data", "wrong identity", "damaged evidence", "budget refused", "run stopped by the ledger", "channel failure", "keys still down", "program still runs", "interrupted" |
| driver, fixture | "driver error", "fixture" | "driver died" |

- What a reply cost, and what the ledger stops, counts before the reply is logged or looked into.
- A refusal solely because the next request exceeds the unit cap ends that unit. So does a cache miss, unless the last reply that
  wrote or read the cache is proven to be older than the cache's lifetime: such a miss is booked at its full price, and the unit goes
  on. Every other reservation refusal, unbookable reply or exceeded reservation ends the run.
- A unit with rows and no `result` was killed. The next start gives it the end "driver died", beside all that had stopped it by its own rows,
  and plays nothing. That is the reason in its `end`, and also what a later row shows: a program that ended with an error or had to be ended, a
  key that stayed down, a record that was lost. What stopped the run in an entry ends the unit also if the driver died right after it; no client
  and no program starts again. A long unit goes on after all of this, if none of its four ends stands there.
- An end of the entry that stops the run ends the unit too; any other lets the task begin.
- A unit whose file asks for a private record ends as "incomplete evidence" once that is lost, before its next request and its next
  press, and never goes on; a record that is lost in the entry ends the unit too. One that had finished stays finished, without the
  questions, and its result says `lost`. Every unit of a formal run asks for one. A part of the record that was sealed and is gone or changed
  when the unit wants to go on is lost as well, that of an earlier entry too: it ends the unit, and not the run. What no driver sealed, because
  it died, the next one mends in a long unit, and goes on in it: the driver's own rows come back from the evidence, and what the program said at
  last and nobody wrote down is gone, which a row says.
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
5. The reports on the feel go the same way, in one list for the run:
   - The second reader gets `feel.py form` and `feel.py read EVIDENCE --blind`, and `feel.py take FILE UNIT` keeps its list with the unit.
     The file's name has to hold the unit's, as in `run2.M1.1.json`.
   - `feel.py gather RUN --out FOLDER` writes `list.json` and `list.md`. A unit that failed or stopped is a fault, and so is each thing
     that is plainly broken and each place where a person would give up; everything else is a suggestion. In `list.md` the changes to the
     design stand before the units, large ones first. What the checker says of a unit is handed on with `--passed UNIT` or
     `--failed UNIT`, once; in run 1 and run 2 the list stays open until every finished unit has its verdict. Until a unit has its second
     list, the solver's stays out. If the owner's word lets it in without one, no second list is taken for that unit any more.
   - In `list.json` a fault gets `closed`: a commit with the test (`FILE` or `FILE::NAME`) or the walk that shows it, or the owner's word.
     A suggestion gets `choice`: taken, later or no, and whose word it is. Each change that a reader suggests gets `clause`, by hand and
     after the run: the ADR clause that it would touch, like `ADR-D03.16`, or `none`. Gathering again keeps all three. What is missing
     needs the owner's word, and needs it again when its reason has changed.
   - `feel.py check LIST` ends with 1 and names what is open. Run 2 does not begin before it ends with 0 for run 1.
6. Language friction (problems in the user-tool language) is sorted into library, kernel rows (engine command-table rows),
   OV-5 (the ownership/provenance gate for user words) and syntax or IR (intermediate representation) for the owner's
   language window (the scheduled language-design pass).

## 8. What is frozen, and when

The measured unit is M3 run once on the subscription, unscored, with the exact prompt, tools and pictures, to measure the four numbers
of `spend.estimate`, decision timing and whether the limits suffice. It tries the entry and the questions too. The estimate for M3
uses the measured prefix tokens, tools included, the measured costs of its decisions, and a reservation simulation through the last
decision. Where it does not fit, section 10's order applies; the cards are never cut and the caps never raised. K2 steps 2 to 7 are
the benchmark's build, overlay, wiring, fix and run-2 phases; P10 is the fixture-generator package; the
named overlay is the benchmark's designated UI overlay layer (disabled in safe mode).

| When | Frozen |
|---|---|
| Step 2, now | Tasks, briefs, success rules, negative twins, companion checks, volume (unit counts), levels |
| When P10 is done | Fixtures with digests, the literal operands, key and control bindings, limits after the measured unit |
| Before run 1 | Driver, prompts, tools, the parts of the checker that stand, prices, model, effort, configurations, the limits and orbits of the long units; checked by Astra; dry run on a free runner (non-API test run) |
| Step 7 | The same list with run 2's build; the bindings may follow a moved control, the tasks may not change |

Every reference script runs with the overlay and in safe mode after each merge that changes the product in step 3, the
overlay, step 5 or step 6. A chosen subset does not replace that.

## 9. Run 1 and run 2

| | Run 1 | Rehearsal | Run 2 |
|---|---|---|---|
| Units | 11, one for each task | 11, run 2's other half | 22, two fresh ones for each task |
| Where | owner's machine | GCP, subscription agents, no API | owner's machine |
| On a failure | a row with a test, closed in step 6 | back to step 6 | the pass rule below; at most two loops, then the owner |
| Longest time by the limits | 5 h 20 min | 5 h 20 min | 16 h 6 min |

Run 1 plays M4, M6, M8 and M10 in safe mode and the others with the named overlay (`unit.py`). The rehearsal swaps this, and run 2 plays
each task once each way, so every input was played before run 2, run 1's half on an older build. Units run one after another. The
entries come on top, at most ten minutes for each unit: 1 h 50 min in run 1 and in the rehearsal, 3 h 40 min in run 2. So do the long
units of section 11, in run 1 at most 25 and 15 hours.

- **When.** The units of run 1 start as soon as they are ready, at any hour (owner, 28 December 2026).
- **Before every part of the checker stands** run 1 may be played (owner, 28 December 2026). The missing parts follow and work from the kept
  record, and no bar moves. A unit without a verdict is reported as not judged, never as passed; one whose record lacks a fact that its
  verdict needs is played again, under a new number and within the run's budget. For run 2 every part stands beforehand.
- **Run 2 passes** only if every unit passes by itself, the 22 short ones and both long ones; nothing is averaged (owner, 27 December 2026).
- **Before run 2** both long units are tried once in part, unscored, on the subscription, and the owner plays the 30 minutes that a person's
  time is reckoned from (owner, 28 December 2026). Run 1 gives no verdict on time.

The machine, before the first unit: a keyboard with the keys of a US one, whatever its language, the mouse buttons not swapped, the shortcut for sticky keys off, no program
that comes to the front by itself, a sign-in of Claude Code made for these runs in a folder of its own, the list of private texts, and
a .NET runtime outside of the user's home folder. The folder of that sign-in lies outside of the home folder too: its path stands in the
client's environment, and a path through the home folder names the person, so that no unit would begin. Nobody uses the machine while a
unit plays: the input is real, and a person's keys would end the unit.

## 10. Channels and money

| Work | Channel |
|---|---|
| Reference scripts, checks, replay, sweep, scoring, reports, companion checks | code, no model |
| M3, scored | paid Claude API, `claude-opus-5-6`, effort `medium` set explicitly |
| The other ten tasks and the long units, scored | subscription, same model and effort, same tools |
| Measured unit, rehearsal; diagnosis of failed units at a higher effort, never scored | subscription |
| Second reading of failed traces | Gemini (separate model pool), or a subscription reader |

The subscription's channel is Claude Code, started for each conversation in a new folder of its own with a sign-in made for the runs,
without a setting, command, tool or server but the unit's. The driver is its MCP server. A unit is played only after the client's own report has shown
exactly the unit's tools, one connected server, the right model and no API key (`EndConversation`, which only ends the client's own
conversation, may stand beside them): once in a trial that has nothing of the unit in it, before its world is made, and once more in
the unit's own conversation, whose first turn is a greeting without a picture. That the subscription pays is thereby not proven: no
key is in the client's environment, and its sign-in folder holds no setting. Every call has to carry the id of a block in a reply that
the client has reported to its end, so a reply without a call, a cut-off one, a refusal, a second call and a foreign tool all count as
they do in the paid channel. The client's summary of a long conversation is its own work; the reports show when it happened.
If the client reports that the quota is used up (`rate_limit_event` with the status "rejected") and no reply begins after that, the unit
ends as "no reply" within seconds, with the time of the reset in its note: a long unit pauses, and no decision is counted.

- **Codex**: the owner's share is 1,400 credits for run 1 and 5,600 for run 2 (27 December 2026). No record of a call says what it cost, so
  `calls.py` counts calls. Before a run the owner reads the balance and writes it down once with the number of calls that the run may make
  (`calls.py begin RUN CALLS CREDITS`), and reads it again after the run (`calls.py after RUN CREDITS`); `calls.py status RUN` shows both with
  their times. Each call goes through `calls.py call UNIT ...`, which counts it on the disk before it starts, and never
  takes it back. The last one that fits is the last one; a file that was changed allows none.
- **The owner's yes** (28 December 2026, with the estimate): run 1 may cost USD 20 of the Claude Platform, USD 10 of the Gemini API and 1,400
  ChatGPT Credits. M3 alone is paid, at most USD 8 a play; `play.py` refuses a paid unit of any other task.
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
- **Every cap is a guarantee**: USD 100 for all, of it USD 80 for `run2` and USD 20 for `run1` with every other run (owner, 27 December
  2026), and USD 8 for a unit of M3, its entry and its questions included. The USD 4 that `spend.py` holds for M6 are drawn on by no unit.
  Before a request is sent, one bound is weighed against both, under one lock, together with what was booked and what is still
  reserved: every byte of the body as a token, but 4,784 for each picture, all that the unit's replies had before, and the whole
  output limit, at the one-hour write price, the dearest of all. No token count and no estimate goes into it. If it does not fit,
  nothing is sent. The reservation is on the disk before the first byte leaves. Only a booked reply takes it back, or `spend.send`
  itself for a request that it has not handed to the transport; so a process that dies at any point leaves too much reserved, never
  too little.
- The plan is an entry of 12 decisions and then 40 decisions for M3, each part with three questions and the task with the form of the
  report besides, 1,620 tokens for an answer and its picture and 1,500 for a reply: USD 3.57 for a unit of M3. That is every decision
  used up. A report that is asked for a second time comes on top; the cap holds it too.
- The measured unit (28 December 2026) had 37 replies of the task with 1,481 bytes in the mean, and 2,938 at most without the report's. A unit whose
  replies are all as large as that and as long as the plan says still plays to its end (`tests/test_k2_driver.py`).
- Played with a counted conversation of that size, M3 finishes with its entry (USD 3.52, and at most 3.15 reserved at a time). M6 with a
  whole entry does not fit under USD 4, because the bound of its last requests has to stay free: it is played on the subscription, entry
  included.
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
- When M3 is dearer than assumed, first shorten the observations (before the freeze, for all units), then move it to the subscription.
  No task, check, repetition or effort is dropped to save money. If the estimate is above USD 8, the first step is taken without asking.

## 11. Long units: ES and EJ

The owner added two long units on 24 December 2026: ES solves the standard puzzle by orbit-first blocks, EJ does research on the
jumbling puzzle. Their requirements and how they are counted are in `docs/progress/1.0/k2-expert-units.md`. `long_units.json` holds both
(briefs, levels, `may_use`, `passed`, `start`), with run 1's limits and ES's three `orbits`, and in `run2` what is different there;
`check.py` checks it for both runs, with the digests in `SEEN` (`ES` and `ES run2`), and `check.of_run` puts together what one run plays.

| Run 1 (owner, 28 December 2026) | Decisions | Actions | Time | Plays |
|---|---|---|---|---|
| ES | 1,000 | 6,000 | 25 h | the three `orbits`, a small, a middle and a large one, in their order |
| EJ | 600 | 3,600 | 15 h | height 4, through to a conclusion |

- **How ES's solver learns its orbits.** `solver_view` never shows `orbits`. In run 1 the brief names them in one sentence, in their order and
  as the window writes them, and says nothing else of them; `check.py` holds the sentence against `orbits` and still refuses any other orbit in a
  brief. Run 2 has all 35 orbits, and a sentence that says so in its place.
- **What run 2 asks for stands in the task** (owner, 31 December 2026): the demands and their numbers follow the brief, in the solver's own voice.
  They say what is measured, and nothing of how it is reached. The short tasks keep their words, M2 excepted, and have half as many steps again: `run2_limits`
  in `tasks.json` times decisions, actions and minutes, rounded up. How much a unit used stands in the `used` of its result. M2 has other words in run 2,
  because what the solver arranges by hand is no step of a history any more. Each `began` row names the text that the solver got: `tasks`, the version, 1 for
  run 1's words and 2 for run 2's, and `tasks_digest`, the SHA-256 of the file that they come from. `c600-k2-judge` has to be built with the same file.
- **What is refused.** The file of both units says `subscription`, never `paid` (section 14 says when run 2 goes on over the API), and `long` in it must be
  `true` for them and `false` for M1 to M11. `play.py` refuses a formal unit with an open (`null`) limit, run-1 ES while `orbits` is `null`, and
  so the long units of run 2, whose limits are still the owner's to decide. A trial unit may supply limits of
  its own in the unit's file, and with `words` play the words of run 2; a formal one may do neither.
- **Start states.** ES's is made with `fixtures.py --task ES` (full standard puzzle scrambled by `session.scramble`, 1,000 turns from a fixed
  seed in the recipe, committed as the program does it, no lock, no macro, first shipped layout; the seed never stands in any text the solver
  reads). EJ's twelve are made with `fixtures.py --ej`; the visible one for height 4 is `EJ4`, and the nine hidden ones are named to nobody.
- **How the hidden states stay out.** `fixtures.py --ej` writes all twelve into one folder. `unit.py` copies the one state that the unit's
  `start` names, with its record, into a folder of the unit's own and holds it against the record; the unit's file names only that folder.
  `play.py` refuses any unit whose start folder holds a hidden state, also one whose file was written by hand. The world gets a copy of the one
  state and never its record, and the path of the start folder is one of the texts that the search looks for before every picture.

What the driver has for them (`long` in the unit's file):

- **A pause.** Ctrl+C asks for it. The unit rests before the next message to the solver: between two decisions, with every key up and
  the program closed. Nothing is counted while it rests.
- **Four things end it, and nothing else does** (`driver.ENDS`): the solver's own end (`finish`, or two replies without a call); a used-up limit; evidence that contradicts itself, the private record too; another program or start state than those that
  began. What the client, the network, the disk, the clock, the program or the machine do is a pause, whatever class section 6 gives it, and
  the next start goes on. A `finish` counts from the moment its reply is on the disk; what goes wrong after it stands in `beside`.
- **What a pause cannot get round.** It gives no decision, action or minute back, and a death costs one minute. After five starts in a row without
  a new decision `stops_run` tells a person, and so it does after a fault that would stop a run of short units, and after a crash: that is a
  program that ended or was silent at two starts in a row. The unit can still go on.
- **Time that is nobody's.** If the driver itself stood still for more than a minute (the machine slept), a look had no answer, or the client said
  no word for more than a minute, that time is written into the next row (`stood`) and is none of the unit's. A look without an answer is taken once
  more before the unit rests.
- **A long turn is not a silent one.** A turn may take as long as the unit has minutes, as long as the client says anything, and it says something every
  half minute. After ten minutes without a word (`serve.STILL`) nobody is there: the unit rests, and the next start asks for that reply anew.
- **A program that closes** in good order is opened again in the same conversation, and the solver is told: also if the solver closed it, because one
  wrong key would else end a unit of thirty hours. `asked` in the row `exit` says whether a press of the solver did it.
- **A result is seen before the next commit.** Between two actions of one list the driver waits until the program's own rows say that the last
  commit's result stood on the screen, for ten seconds at most (`Unit.stands`). Without a private record there are no such rows and no such wait.
- **A row that the disk does not take** is tried again for five seconds, then cut off, and the unit rests. The next start names the last whole row, and
  writes the missing one down if it tells of something that had happened.
- **A new conversation in good time.** After 160 decisions in one conversation (80 over the API) the unit rests by itself in the same way, and whoever plays it
  starts it again at once: a conversation that reaches the model's window would be shortened or ended by the client. The last ten messages
  before it tell the solver how many decisions are left in this conversation, so that it can write its note.
- **A continuation**, also after a cut-off by the network, a quota, a lost focus, the driver's own death or a restart of the machine.
  The counts, the time, a silent reply and the last note come from the evidence, after all its rows and pictures were checked against
  its mark, and prompt, tools, limits, start state and program have to be those that began. One place in the driver reads all of this
  (`driver.Before`). Nobody knows when a driver died, so each death costs one minute after the last row, however late somebody starts again.
  In each break the program's files have to stay as they are, and its journal has to begin as it did. If a dead driver sealed nothing, the next one
  writes down what it finds before anything else (`found`), and from then on that is compared. A file that turned up there is no fault of the unit: it is
  laid beside the evidence (`strays`). The caches of the graphics driver may change.
- **An entry's number is taken before its world is copied.** If the driver dies while it copies, the half copy stays where it is and nobody
  plays in it: the next entry has the next number. The unit's own world is only made once more if no entry was played yet.
- **An input that nobody saw arrive** is named in the evidence and never sent again. The new conversation tells the solver that its last
  action may have arrived or not.
- **A new conversation** gets the prompt, a picture, the solver's own last `note` of at most 8,000 characters, and what is left. The
  note is the solver's; the driver adds nothing to it. Plans, scripts and longer notes belong into the program's own documents, and
  travel with the session.

What is still missing. Run 1 may be played before the parts of the checker are there, if the record holds the facts that they need (section 9):

| Missing | For | Whose | Needed |
|---|---|---|---|
| How a plan saved in the program before the first action is recognized | both | checker | for a verdict |
| Which factors came from the solver's own scripts: an ordered list of factors with every commit, tied to the script's digest and run, and rules for direct twists, corrections, undone and mixed work | ES | product, checker | for a verdict |
| Whether one preview holds 150 and 500 factors, and whether a whole solve can be saved, resumed, exported and replayed, in the window (`docs/progress/1.0/k2-small-tests.md`) | ES | product | before run 2 |
| Two readers that did not find the result, and more hidden states if fewer than three meet its conditions | EJ | checker | for a verdict |
| A person's time for the inputs, the reading and the thinking, from the stretch that the owner plays | ES | owner, checker | before run 2 |
| How long a whole solve takes when every input is the solver's own (section 2), and the limits of both units for run 2 | both | run 1, then the owner | before run 2 |

M1 to M11 keep their tasks, limits and meaning.

- **Run 1's later part, `run1b`.** The short units of run 1 and its first ES showed on 29 December 2026 that the program did not serve all
  that the rules allow a solver's scripts, and that nobody had told the solver of a long unit the method and the tools. A sealed program is
  never changed, so the long units are played on a repaired one under the name `run1b`, with a seal of its own, run 1's limits and its share
  of the money. `play.py` refuses any other task there. What run 1 recorded before stays as it is, and is reported apart.
- **The hand-over** (`handover.md`) stands behind the level's cards of ES and EJ: the method and the tools, without a seed, a place or a
  result. `check.py` holds its digests like those of every other text that a solver sees.

## 12. Script rehearsal (`script` channel)

`unit.py` builds a unit's file and disjoint folders (`unit/`, `worlds/`, `records/`) for `play.py` from a task id, a program
folder and an empty output folder, with safe mode for M4, M6, M8 and M10 and the named overlay for the others; each `M600_*`
variable is set in one place only. It makes the units of every channel; with `--channel subscription` it takes the unit's name (`--unit`), the
client's command (`--client`, once for each part) and the sign-in's folder (`--login`). For ES and EJ see section 11.

`rehearse.py TASK... --program FOLDER --out FOLDER` plays the reference scripts through the real driver, window, surroundings
and private record on a third channel, `script`, without a model, network, API key, ledger or `run1`/`run2` seal. Its units
are named `rehearse/<task>/<n>` and are refused by `paid` and `subscription`, so they can never be scored or resumed as a paid
unit. The script client drives `Unit` via command search (`Space`, `> <row> <args>`, `Enter`), the script's `key`, driver
start/restart, or the small control table `rehearse.json` (which holds no answer outside the script). After each step it checks
the private record and journal against `expect`, marks uncomparable steps `not compared` (never `ok`), writes sanitized
`report.json` and `report.md` without local paths, and ends with `playable: X of 11`. A task is playable only when every step
is `ok` or `not compared` for a reason named in `rehearse.json` and its private record is kept whole.

A step beside the solve is held against the record of its own place (`beside.py`). In a practice copy only the rows of that copy's
process count, its journal has to grow by what it told, and nothing is pressed while the other window stands in front. In a research
session the row's own command has to begin and end there, the report and the reproduction have to be about the run of the check, and the
check has to have read an imported file. In both, the solve's journal has to stay as it was when it was left, but for its layout, and
the step back needs the end that the copy or the session told. A row that came before the step's first press belongs to the step before.
After each step the rehearsal waits for the work that goes on beside the window, and looks again if that ended after the last picture:
the driver holds back what is pressed at something that no picture has shown.

The report names the customisations that each start said were in force, and a play whose program names another file than the one in
the program folder's `overlay` is not playable. A walk of `rehearse.json` (`rehearse.py C5 ...`) starts as its task does and then has
steps of its own: its pictures show them, and a step that moves the solve fails. The program folder of the walk C5 is made with
`program.py ... --overlay renderer/shell/k2_reference/overlays/C5`: customisations that give a key to help and ask for more than they may.

## 13. The hands-on of the two readers

Each of the two outside readers, Codex Astra and Gemini Neon, tries the program for a few minutes in both runs (owner, 27 December 2026).
`handson.py` plays a script that was written beforehand, `handson/astra.json` or `handson/neon.json`, in the program's real window, and the
reader gets the pictures and `sheet.md` and writes what it notices. The scripts are short: at most 30 steps and five minutes.

- **How it plays.** Through the same driver, window, surroundings and private record as `rehearse.py`, on the channel `script`, with the run's own
  program folder (`program.py`) and start states (`fixtures.py`): `handson.py SCRIPT PROGRAM OUT --start FOLDER --private FILE`. The session, the
  evidence and the records lie in `OUT-run`, beside the reader's folder and never in it. `OUT` is made only when every step went through, and it
  holds nothing but the pictures and the sheet.
- **What the sheet says.** Of each step: what was sent, what the picture has to show, and what the program itself wrote down of it. The
  script names every command that the program takes in a step, in its order. A step whose record says something else (another command, one
  more or one less, another outcome, or a puzzle that changed when it should not have) ends the run, and there is no sheet. Whether a
  picture shows what the sheet says, no code can tell: **a person or the integrator looks at every picture before a reader gets them**, and
  a picture of something else is a reason to repair the script and play it again.
- **Private text in a picture.** The search reads only the script and the sheet, so a person or a model looks at every picture for one
  before it goes out.
- **Unscored.** There is no score, no pass rule and no comparison with a task. The questions ask only what the reader saw, and what felt slow,
  hidden or unclear.
- **Who pays.** Each reader's hands-on is paid from its own share of the run (section 10), and no call goes past the counter of that share. It
  is never booked in `spend.py`, which holds only the share of the Claude API.

| Reader | Script, start state | The call | Counted |
|---|---|---|---|
| Astra | `astra.json`, M5 | `calls.py call run1/M5/1 --kind ... --packet ...` (`run2/M5/1` in run 2) | as one call of the run's ChatGPT share, on the disk before it starts |
| Neon | `neon.json`, M7 | `tools/agents/gemini_call.py --task solver-run1 --hard-cap-gbp ...` (`solver-run2` in run 2) | in the run's pool of the Gemini share, whose worst case is reserved before it is sent |

- **The calls.** The unit's name says only which start state the hands-on had; a reading of the scored unit is a call of its own under the same
  name. Whoever writes down the number of a run's calls (`calls.py begin`) counts the hands-on in. Gemini takes only files inside the checkout:
  the reader's folder is copied under `work/`, and each file is named with `--file` and `--allow-ignored`.
- **Nothing of it enters a unit.** The start states are those of M5 and M7, and the pictures show how some of the program's moves are made. So no
  picture, note or answer of a hands-on goes into a solver's prompt, card, start state or evidence. **Whoever changes `solver_prompt.md`, the
  cards or a task's text does not get the readers' notes before both runs are over**; what the notes find wrong with the program goes to its
  builders as a finding about the window, without the script. The scripts use other pieces, places, orbits and caps than the reference scripts.

## 14. Run 2 on the owner's machine

`conduct.py RUN` plays the units of a run in their order, each start in a process of its own, and goes on by itself after every pause. It keeps nothing
that the next one needs, so it can be killed at any moment, and the same command goes on. `conduct.py RUN rest` asks for a rest, `conduct.py RUN state` says
in one line how it stands, and `ready.py RUN` says before all that in plain words what the machine lacks.

- **The end of the quota.** The client says with about one decision in twenty how much of each window of the quota is used. From 95% of the five hours, or 99% of a week, a long unit's
  conversation ends after ten more decisions, so that its solver can write its note. A quota that ends at once is a pause like any other. A short unit has one conversation and no
  second one, so it does not begin from 85% (97%) on.
- **What comes then.** If the window begins anew within an hour, the run waits. Else a long unit goes on over the API until that moment, and then goes back. Without a key, without the
  word `carry` in `run.json`, or without room under its cap, it waits. No run but `run2` and the unscored ones does this.
- **A change of the way is a pause and a start**, so nothing is lost, counted twice or done twice that a pause would keep. Each start says in `began` which `way` it goes, and each
  decision says it again. A conversation over the API has 80 decisions, because each pays for all that was said before it.
- **Money.** The caps are `spend.py`'s: USD 80 for the run, of it at most 55 for ES and 25 for EJ. The key stands in the environment alone, and the subscription's client never gets it.

**The journey.** `pack.py` puts all that the run needs into one folder: the program, the driver's modules with the files that they read, the judge, the client, a Python of
its own, and the start states of its units. It refuses what may not travel: a hidden start state or a reference solution is never copied, a text that names this machine, its
person or a folder of it stops the packing, and so do limits that the owner has not decided. Every file's digest stands in `driver/packed.json`. On the other machine a person
types `go` in that folder, and nothing else:

| Command | What it does |
|---|---|
| `go` | the first time holds every file against its digest, makes the ledger if there is none, and lays the units out; each time says what the machine lacks, and goes no further while something has to be changed; the first time opens the program once without a solver and seals it; then plays, or goes on |
| `go check` | the same up to what the machine lacks |
| `go signin` | opens the client with the run's own sign-in folder; the person signs in |
| `go state`, `go rest`, `go judge` | one line on how it stands; a pause after the next decision; the verdicts of the short units that are over |
| `go again UNIT` | lays out another unit of the same task and mode, under a new number, if the class of the first one is infrastructure or driver; both stay on the record, and the owner says whether the second counts. The verdicts and the run's last lines name it as ended by the surroundings and played again |

The first look at the program costs no unit. It shows what this machine does not give it (a library, a driver, the keyboard, the front of the screen), and the card that it draws
with: in a laptop the screen often hangs on another one. The seal names that card, and a formal run begins on the card that the owner named alone. `pack.py` lays the C runtime
beside what Rust made, because a new Windows does not have it. It lays the model's files beside the judge, and lets it replay the two solves that every build holds: so
another kernel, model or menu than the program's shows before the folder travels. If it cannot do that on the other machine, `go judge` says so, and calls no unit unprovable.

`run/run.json` is written last, and no unit begins before that: a first start that is killed begins anew and throws away only what it had made itself. What a person has to put
right says CHANGE and stops the start; what a person has to decide says LOOK. The checks are `ready.judged`: Windows, the card, the size and scaling of the screen, the keyboard's
layout, swapped buttons and sticky keys, the mains, sleep and the lid, updates, the clock, the path, the free disk, the sign-in, the key if it may be needed, and the ledger.
