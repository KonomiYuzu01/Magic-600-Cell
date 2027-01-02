# REHEARSAL. From the finished driver to run 2 passed

Purpose: everything that only a real window, a real client and the real laptop can show is shown before a scored unit begins, so that run 2 passes the first time.

Needs: DRIVER and JUDGE ticked whole, one sealed build, the owner's RTX 4070 laptop | Before: README.md steps 1 to 5 | Size: L | Pieces: 9

## 2. Stands already

- `rehearse.py` and `handson.py` play scripts through the real driver and window without a model; `program.py` lays out a program folder; `fixtures.py` makes the start states; `pack.py` packs the folder that travels.
- On the other machine one command: `go` (checks, seals, plays or goes on), `go check`, `go signin`, `go state`, `go rest`, `go again UNIT`, `go judge`. `ready.py` says in plain words what the machine lacks. All of it ran on fakes alone.
- `packet.md` section 2 has the table of what only the real window and client can show; of its nine lines only the practice copy was seen, on another build.
- Small tests A and B (`k2-small-tests.md`) passed without a window: 150 and 500 factors in one preview, and a whole solve saved, resumed and replayed. C and D were never run.
- Run 2: 24 units. M1 to M11 twice each (number 1 in safe mode for M4, M6, M8, M10 and with the named overlay for the others; number 2 the other way round), ES, EJ. By the limits at most 770 decisions and 16 hours for the short ones, 50 and 22.5 hours for the long ones, and before each short unit ten minutes of free entry (3 h 40 min): about 92 hours of play in all at the most.

## 3. To build

### Entry conditions, each on the build that run 2 uses
- **REHEARSAL.1** One commit of main is named as the build of run 2. Program, host, judge and start states are built from it and from nothing else, and their digests are written down.
- **REHEARSAL.2** The view does not jump under the pointer. At 1280 x 720 the name of the chosen sticker wraps to two lines and the view moves by 12 px, so a press on a grip can hit another cell (`tools/looklab/app/Chrome/Ui/ChromeFrame.cs`, `ViewFrame`, `StatusRow`, about line 147). It belongs to the frame (K0), which has no package in this round, so it is repaired here: the line under a view keeps its height whatever it says, and the full text stays in its tip. Test first, a lane at 1280 x 720 in every style: choose the sticker with the longest name in Global and in Local; the slot's rectangle is the same before and after, and the same pixel hits the same cap. Then once in the real window.
  - In the same place, for run 2: at 1280 x 720 with a preview open, only 5 px of the first kept step show under it in Steps, and the second lies below the edge until the keys are in the rows (walk of 1 January 2027). The rows keep the height of one whole row, or the panel says with its count that there are more.
- **REHEARSAL.3** Every visible row and button works or says why it does not: one sweep through all parts, menus, the finder and the sheet of keys, with the overlay and in safe mode. Known from the last plays and looked at first: Tab leaves the open finder and the open sheet of a new solve, and Enter then presses what lies behind. [plan step 7, H1]
- **REHEARSAL.4** The six flows pass end to end in the real window: a turn with preview and commit; a block under locks; a `.6cs` macro written and run; a repair with Jumble on; the research output; logs and documents. [plan step 7]
- **REHEARSAL.5** Every finding of run 1 is closed: `feel.py check LIST` ends with 0. A finding that needs the owner names the decision. Seven repairs of run 1 stood in the code on 29 December and had not been seen in the window: Chinese input in the line of a draft, the button Open, the mark of a newer file, solves in other folders, the foot of the views at 1280 x 720, a cap with a list, the number in a tooltip. What no window round has shown since is looked at once. [plan step 7]
- **REHEARSAL.6** The quick look, two minutes, on the laptop's RTX 4070: the heaviest row `RPI79` with the style that a fresh solve opens with, and once with the heavy overlay: at least 30 frames a second on average, 99% of the frames within 33.3 ms, no frame generation. The evidence names the card. [31 December; plan, overlay]
- **REHEARSAL.7** The build stands on a clean folder without the checkout: the program, the judge and the driver start from the packed folder, and nothing of the machine that built it is in it.
- **REHEARSAL.51** One script mixes turns, looking around, steps of the desk, arrangements and earlier states in one solve, with the overlay and in safe mode: each history changes only its own part. [plan step 2; H6]
- **REHEARSAL.52** With all 259,800 stickers, near and at the zoom that shows the whole: what is hidden or faded, the outlines and the piece that a click picks agree, in the dark and in the light family. [plan step 5; H7]
- **REHEARSAL.53** With REHEARSAL.6, two minutes more on the same card: the heaviest row with one own stage at the ceiling (256 operations for a vertex and 256 for a fragment). If it misses the bars the ceiling becomes 128, then 64; if it still misses, own stages are not in 1.0. A value that was found on the RTX 4080 SUPER says nothing about this card. [plan step 5, Ceilings; 31 December]

### The scripted plays, without a model
- **REHEARSAL.8** M1 to M11 with the named overlay: `playable: 11 of 11`.
- **REHEARSAL.9** M1 to M11 in safe mode: `playable: 11 of 11`.
- **REHEARSAL.10** The judge says Passed of each of these 22 plays, and its drill runs over their records (JUDGE.3).
- **REHEARSAL.11** Measured in the same plays: the longest time between a key's press and the moment at which the window heard it (the judge drops what is later than 1 s; run 1 had at most 393 ms). Above 500 ms the cause is found first.
- **REHEARSAL.12** `close_probe.py` passes on this build: the window is gone within 2 seconds of the close and the process ends with 0. And a practice copy whose journal is damaged closes by itself inside a unit, and does not stay open for half a minute.
- **REHEARSAL.13** Small test C (a view that a script draws) and D (the driver with a fixed list on M1, stopped once in the middle of a held key: no key and no button is down afterwards).
- **REHEARSAL.48** On Windows once: a practice copy of a solve with 600 macros and 200 scripts is made and opened; the change into it holds the window for one frame of at most about 60 ms. Measured on Linux only so far. [W4]
- **REHEARSAL.49** On Windows once: a solve that was open is renamed, backed up and deleted, each after its window was closed; the mark that keeps other writers out is gone before each. [W16]

### What the packet wants to see
- **REHEARSAL.14** The program opens a given session, says in `ready.json` that it takes input, counts its previews, keeps one size, and ends quietly within a minute.
- **REHEARSAL.15** The start state's folder `files` opens in the program, and a name in it is typed as `files/<name>`.
- **REHEARSAL.16** A practice copy opens, is driven and closes, and the unit's window comes back; the same with an own script open in it.
- **REHEARSAL.17** The window's own picture holds the puzzle and the chrome, with the overlay, in safe mode, and while another window lies over it.
- **REHEARSAL.18** No list and no dialog of files leads out of the unit's folder: each dialog of the program is opened once and looked at.
- **REHEARSAL.19** A preview is on the next picture whenever it was counted, also after a long computation and for a script's preview.
- **REHEARSAL.20** Clipboard, focus, and a US and a Chinese keyboard behave as with the fakes; a program that comes to the front by itself ends nothing of a long unit.
- **REHEARSAL.21** What the real client adds to a conversation by itself (folder, machine, date, notes, address of the account): a whole request is looked at once, and the tokens of the trial are held against what the driver gave.
- **REHEARSAL.22** The client reports what `serve.py` expects: its list of tools, its quota lines, its end. The version is the one that is packed, and it does not update itself.

### Breaks, on purpose
- **REHEARSAL.23** In one trial unit on the laptop, once each: `go rest` and on; the driver killed; the program killed; the window closed by its cross; the lid closed for five minutes; the network off for five minutes; Windows restarted. After each the same command goes on, nothing is lost or done twice, and the record is kept whole.
- **REHEARSAL.24** One change to the API and back for real: a trial packed with `--carry`, the quota's end played by the driver's own switch, ten decisions over the API, and back. The ledger holds each request, and the key stands in no file.
- **REHEARSAL.50** On the laptop, once: ES's largest start state is closed and opened again; from the opening to the next preview it takes at most 2 minutes. The time is written here and at W12.20. Measured on Linux only so far. [`k2-fast-resume.md`; 26 December]

### Trials with a solver, none of them scored
- **REHEARSAL.25** Short units first, from the pool `practice` (USD 30, hard in code), in this order until the pool is used up: M3, M6, M8, M10, M4, M9, M5, M2, M7, M1, M11. They look for faults of the driver. What they find about the window goes on the list like a finding of run 1. [72 hours]
- **REHEARSAL.26** ES in part, on the subscription, with the sealed driver: from the plan to the end of the second orbit that it finishes, with one night's break. Taken from it: decisions, actions, minutes and megabytes for each orbit, the inputs from one orbit to the next, and whether each tool of the judge gets what it needs. [31 December]
- **REHEARSAL.27** EJ in part, the same way: plan, one observation, one conjecture that is sealed, one look at the hidden states of a height that run 2 does not use. [31 December]
- **REHEARSAL.28** From both the whole run is worked out. If ES or EJ would need more than 80% of a limit, or ES more than 40 GB on the disk, the owner hears it before run 2 and not in the middle of it.
- **REHEARSAL.29** All tools of the judge run once on these two: the samples, the solver's tool without a window, the second model with its 40 pictures held against a person's eye, both readers, one difference settled by a computation, the verdict page.
- **REHEARSAL.30** The owner plays 30 minutes on a fresh solve: reads previews, turns, writes a line of script, at their own pace, with the recorder on. From it come the charges for a person's time (JUDGE.33). [28 December]
- **REHEARSAL.31** The hands-on of Astra and of Gemini Neon, unscored: `handson.py` plays the script, somebody looks at every picture before a reader gets it, each reader gets the pictures and the sheet alone. Paid from their own shares. [27 December]
- **REHEARSAL.32** Every fault found so far has a row, a test and a repair. If the program changed, REHEARSAL.1, 8, 9 and 10 run again, and the trial that found it. The same holds for a change of the driver, a prompt, a task or a limit.

### Sealing and packing
- **REHEARSAL.33** Frozen from here on, with digests in one list: the driver, the prompts, tasks, cards, limits, the judge, the charges, the questions to the readers and to the second model. Astra has read the driver and the prompts, and a free GitHub runner has packed the folder and played it with fakes. [plan step 7]
- **REHEARSAL.34** `pack.py OUT --run run2 --program FOLDER --starts FOLDER --client EXE --judge EXE --private FILE --carry`. It refuses a hidden start state, a reference script, a private text, an undecided limit, and a judge that does not belong to the program.
- **REHEARSAL.35** The hidden states, the readers' files and the reference scripts stay at home, on another drive than the folder.

### The laptop
- **REHEARSAL.36** The folder is copied to the top of a drive under a short plain name (at most 60 characters with the path, not in the user's folder). `go check` holds every file against its digest.
- **REHEARSAL.37** What `go check` calls CHANGE is put right by the owner: mains, sleep Never, updates paused for longer than the run, sticky keys off, mouse buttons as usual, 40 GB free, scale and size of the screen left alone from then on. What it calls LOOK the owner looks at.
- **REHEARSAL.38** `go signin` opens the client with the run's own folder, and the owner signs in there themselves. No agent types or sees a password or a code.
- **REHEARSAL.39** The key for the paid way: the owner types it into the window from which they start the run, as the page `HOW.txt` says. It stands in no file and is never given to an agent. In the Console the owner sets the limit to what the ledger allows, and looks up when the credit ends: it has to outlast the run.
- **REHEARSAL.40** The shares are written down before the first call: `calls.py begin run2 CALLS CREDITS` (5,600 credits), Gemini's pool `solver-run2` (USD 40), `spend.py` (USD 80, of it 55 and 25). Each stops by itself.
- **REHEARSAL.41** The first `go` opens the program once without a solver and seals it with the card that it really draws with. It must be the RTX 4070; if it is the chip's own card, the owner sets it in Windows' graphics settings and seals again.

### The day, and after
- **REHEARSAL.42** The order: `go check`; the quick look of REHEARSAL.6 if the laptop was restarted or updated since; `go`. The 22 short units first, M1 to M11 and again, then EJ, then ES. Nothing else uses the subscription, and nobody uses the laptop while a unit plays. The long units may rest at any time (`go rest`).
- **REHEARSAL.43** One page for the owner in Chinese, not in the repository: what they see while it plays, the one command, and each message that begins with NEEDS YOU with what to do.
- **REHEARSAL.44** After each short unit `go judge`. A unit that is not Passed stops nothing by itself, but before ES begins somebody looks at it: a fault of the program is repaired before 50 hours are played on it.
- **REHEARSAL.45** At the end the whole folder goes home; the judge runs there again, the second model and the readers do their part (Astra and Gemini Neon read each of the 24 units alone, its report too: how the program feels, and panel by panel where the time went, what was missing and what a change would save), and the page with 24 verdicts is made (JUDGE.42). The moment at which the colours alone were right stands beside ES.
- **REHEARSAL.46** If a unit failed: the cause becomes a row with a test and a repair in the program, never a hint to the solver; then only the units that it touches are played again, sealed anew. At most two such rounds, then the owner decides. [plan step 9]
- **REHEARSAL.47** When all 24 are Passed: one page for the owner, the finding list with its ADR clauses, stage 2 freezes. The points (ES 40, EJ 25, M3, M6, M8 and M10 together 20, the others 15) only compare run 2 with run 1 and order the findings; they make up for no missed threshold. The owner signs the client out and takes the key out of the Console. [29 December]

## 4. Must never happen

- A scored unit begins on a build, a text or a limit that no rehearsal played. A trial counts for run 2, or its notes or pictures reach a solver.
- A hidden state, a reference script, a key or a private text lies in the folder that travels.
- A result of a cloud machine or of fakes is called evidence for the real window.
- An agent signs in, types a key, buys credit or accepts terms for the owner.
- The run goes on for hours while its record is lost, a cap is reached, or the wrong card draws.
- A fault that the run found is answered by coaching the solver.

## 5. Meets others

- DRIVER and JUDGE get every fault back as a row with a test; they are repaired there and ticked again.
- REHEARSAL.2 changes `ChromeFrame.cs`, which all window packages use: no other piece is at work on it then, and the click places of DRIVER.21 are taken after it. It is therefore the first piece here and is done before DRIVER's piece 7.
- The looks are finished (JOINT-LOOK) before a place is taken. A look that changes later sends the places back.

## 6. Done when

- All numbers stand in `state.tsv` with what was tried and seen.
- The evidence of REHEARSAL.6 names the card, the driver version and the build. The evidence of 8 to 24 lies in the private folders with its digests in the list of 33.
- Run 2's page says 24 of 24 Passed.

## 7. Cut into pieces

1. The jump of the view: REHEARSAL.2; C# and a lane, at most 100 lines, then the real window
2. Entry conditions: REHEARSAL.1, REHEARSAL.3 to REHEARSAL.7, REHEARSAL.51 to REHEARSAL.53
3. Scripted plays and their verdicts: REHEARSAL.8 to REHEARSAL.13, REHEARSAL.48, REHEARSAL.49
4. The packet's table: REHEARSAL.14 to REHEARSAL.22
5. Breaks: REHEARSAL.23, REHEARSAL.24, REHEARSAL.50
6. Trials with a solver and the tools of the judge: REHEARSAL.25 to REHEARSAL.29
7. People: REHEARSAL.30 to REHEARSAL.32
8. Seal, pack, laptop: REHEARSAL.33 to REHEARSAL.41
9. The run: REHEARSAL.42 to REHEARSAL.47

## 8. Not here

- The long frame-rate gate and the long-session runs: dropped by the owner on 31 December; the two-minute look stands in their place.
- Stage 3: the full volume of acceptance, batch reads of code and scenarios (USD 50 of the credit). Stage 4: the ZIP, the page on GitHub.
- Contradiction: the plan (step 8) rehearses on GCP; the owner's word of 31 December puts the trials of both long units on the RTX 4080 Super machine, which is not there after 3 January. Here both are played on the laptop, under a run name of their own. GCP keeps heavy suites without a window.
- Contradiction: the plan freezes the driver and the prompts before the rehearsal ("Run 2 passes", 5); here they are frozen after the trials (REHEARSAL.33), since the trials look for their faults. What changes after a play sends that play back (REHEARSAL.32), so no unit begins on an input that was not played.
- Contradiction: the plan puts 30 minutes of the owner and the budgets before run 1; the owner moved them before run 2 on 28 December.

## For the owner

1. The rehearsal and both trials on the laptop itself, two to three days before run 2, instead of GCP or the other machine? Recommended: yes. Nothing else shows that laptop's card, screen, keyboard and sleep.
