# What a checker of a played unit needs

For whoever builds and runs the checker of K2's solver-agent runs. It was section 12 of `packet.md`, which is the driver's contract and
says nothing of how a unit is judged. No solver sees this file either.

It is a program of its own, which shares no code with the driver. It reads the start state's record, the sealed session, the
program's own receipts and the evidence, and needs a proof for every line: a missing one leaves the unit unscored, a contradiction
stops the run, and `finish` alone never passes. The driver's evidence can carry only a part of it:

| Check | In the evidence now | Still missing | A trace that has to fail |
|---|---|---|---|
| G1 | build, session, epoch, sample mode, services, graphics card, screen and overlay at every start; model, kernel and tables from the sealed files (`facts.py`) | model, kernel and tables from the program itself | another build at the second start |
| G2 | the journal's length and digest at every picture, and its digest at the end (the bytes stay in the unit's world) | the replay is there for one closed session (`rust/c600-k2-judge`); how it is held against the pictures is not, nor what writes its `EXPECT.json`, which always names the `jumble` block, because a single turn needs that menu too | one changed state digest |
| G3 | the count of prepared entries, pinned at the start | the target of each undo, from the replay | an undo that takes back a prepared entry |
| G4 | every input with its time, between two positions of the journal; for every decision the picture that the solver had, and how many previews had come up before it | the event that each commit belongs to, the preview that it binds, and that this preview was whole on that picture, from the program | two commits after one event; a commit without a presented preview |
| G5 | the journal around every list of inputs | each refusal with its reason, from the program | a refused action that adds an entry |
| G6 | every input | who set each target, macro and row, from the program | a target that no input named |
| G7 | the epoch of every start | the presented frames with launch, epoch, surface and number, also when the program crashes | a state without a frame |
| G8 | every picture that the solver got, and the statement at the end. The look that `finish` takes is told to nobody: no `told` names it | a reader of the pictures who is not the solver | a right answer that was never on the screen |

In a formal run `play.py imported` has to find no use of an imported macro in the replay of every solve of the unit.

The `passed` lines of the tasks need these sources; the negative twins of each task are in its script:

| Source | Tasks | State |
|---|---|---|
| Replay of the journal: states, words, entries, redo targets, locks, authors | all | `c600-k2-judge replay` reads one closed solve: states, words, entries, redo targets, recorded origins. Locks and the tasks' own lines are missing |
| Files that the session leaves: library, layers, sources, logs, checkpoints, archives | M2, M4, M5, M6, M9, M10 | sealed; their readers are missing |
| Starts and exits | M2, M4, M10; observed in M3 | in the evidence |
| Receipts of the program: presented previews, choices, refusals, bound views, compiles, runs | M1, M2, M3, M4, M6, M7, M8, M9, M10 | not written yet |
| What was on the screen at one time | M5, M8, M9, M11 | pictures kept; their reader is missing |
