# DRIVER. What is left of the driver of solver run 2

**Finished:** everything that stand-ins can show. Branch `claude/k2-run2-driver`, `dc4bb2926`: pause, death, end of the quota and back, packing, the start on another machine; 456 single faults and 17 pairs, no failure.
**Not finished:** the owner's limits of 1 January, the rule for playing a unit again, the "what next" mark, the stop when the program's record is lost, the texts, and every key and click place of the new windows.
**Never done:** a read by somebody who did not write it, GitHub's checks, the join, a real window, a real client or API, the new judge on Windows, the laptop (the last four are JUDGE and REHEARSAL).

Purpose: the driver plays 24 units over days on another machine, and none of them ends or stays unproven through its fault.

Needs: every package of the round joined, and the branch above | Before: all packages of the round come first (README.md step 5; owner, 1 January 2027); no piece of this page starts earlier | Size: L | Pieces: 9

Only one thing is not put off: a fault of the PROGRAM or of its private record is repaired where it is found.

## 2. Stands already

All in `renderer/shell/k2_reference/` of the branch, tested on fakes alone (`tests/fakes.py`: no window, no input, no network, no model, no judge).

- `driver.py` (one unit), `window.py` (pictures and input), `record.py` (evidence), `private_record.py` (the program's rows), `serve.py` (subscription), `paid.py` and `spend.py` (API and money), `play.py` (one start of a unit).
- `conduct.py` (the whole run), `start.py` (`go`), `ready.py` (what the machine lacks), `pack.py` (the folder that travels), `judge_runs.py` (`go judge`).
- `tasks.json` and `check.py`: the short units of run 2 have half as many steps again (`run2_limits` [3, 2], rounded up), and M2 has its new words. Nothing to do there but DRIVER.16.
- `rehearse.py`, `rehearse.json`, `scripts/B1.json` to `B11.json`, `handson.py`, `handson/`: the scripted plays. The repairs of 31 December stand in the data (one Enter in B6.1, Escape before B7.4a, new places for B9.1b, B9.4a, B9.5) and were never replayed.
- `tests/test_k2_run2.py` names what may never happen (A1 to A7, B1 to B8, C1 to C7); `tests/k2_drill.py` is the fault drill.
- The digest `c218152839f277e02ad66bd075619a08c6a1889e0edb06895abfc0c57cbbe4b4` of run 2's texts was read for hints on 31 December and found clean. It is good only for the texts as they stood then.

## 3. To build

### The join
- **DRIVER.1** The branch is merged with the line that holds the finished round (9 commits, 34 files, +3683/-434). By hand: `private_record.py` and `tests/test_k2_driver.py` (W15 changed both), `tools/ci/run_headless.py`, `tasks.json`, `fixtures.py`. Afterwards every suite of "Done when" is green on the join.
- **DRIVER.2** One whole read of the branch and of the pieces below by somebody who wrote none of it (Astra, or a fresh Claude on a smaller model), with the diff, this page and `test_k2_run2.py`'s head, without the author's conclusions. The second look only asks whether the findings are repaired and nothing else broke. [AGENTS.md, Reads and repairs; plan, "Run 2 passes" 5]
- **DRIVER.3** GitHub's fast tier is green on the final head, then the full tier once (`workflow_dispatch`, `tier: full`). New there: `test_k2_run2.py` and the shares of the drill, each below the time budget of `run_headless.py`; a runner's short temp folder name (`RUNNER~1`) is one of the cases.

### Limits and money
- **DRIVER.4** `long_units.json`, `run2.limits`: ES 11000 decisions, 60000 actions, 3000 minutes; EJ 900, 5400, 1350. They are `null` today and `play.py` and `pack.py` refuse them. The note `limits_are` and `test_no_text_of_this_machine_and_no_open_limit_gets_in` follow; a `null` must still be refused. [card 1]
- **DRIVER.5** The short units' limits are held against the table once by a test: decisions/actions/minutes M1 23/120/23, M2 45/270/53, M3 60/450/90, M4 38/240/45, M5 38/225/38, M6 30/210/53, M7 23/135/30, M8 30/195/38, M9 30/180/38, M10 38/240/45, M11 30/180/30. [card 1]
- **DRIVER.6** In `run2` only ES and EJ may ever go over the API. A paid request of a short unit is refused in `spend.py` by the unit's name, whatever `run.json` says: 55 + 25 is the whole 80, and M3's old cap of 8 and M6's of 4 belong to run 1. [card 1; 27 December]
- **DRIVER.7** Two pools beside the run, each a hard cap in code with its own run name: `practice` USD 30 (plays of short units before the run) and `pictures` USD 40 (the second model, JUDGE.31). Today `spend.py` knows 100 = 80 + 20. The new sum is 80 + 30 + 40 = 150. The reserve of USD 23 has no name there, so nothing can book it. [72 hours]

### Playing a unit again
- **DRIVER.8** `go again UNIT` (`start.again`) takes a short unit only if the `result` row's reason is `no reply` or `lost focus`. Any other end, also of the classes `infrastructure` and `driver`, is refused with: `NEEDS YOU: UNIT ended by REASON. Only a client that did not answer or a lost focus lets a unit be played again.` A long unit is never played again: it goes on. [card 2]
- **DRIVER.9** The new one counts and the old one does not. `run.json` `again` names the pair; `go judge` and the last lines of the run say `UNIT: ended by its surroundings, not counted; played again as UNIT2`. Both folders stay untouched. After the second replay of the same unit the driver asks a person instead of laying out a third. [card 2]
- **DRIVER.10** The words follow: `conduct.py` (its message after such an end), the `HOW.txt` that `pack.py` writes, `packet.md` section 14. None says any more that the owner decides whether the second counts.

### What the driver writes, and when it stops
- **DRIVER.11** One row `what next` in the unit's log for each commit: `driver.py`, `Unit.stands`, at the moment at which the commit's result first stands on the screen, before the picture that the solver gets. Fields: `order` (the action of the commit) and the running time. None before the first commit, none twice, none for a practice copy; undo, redo and a return get none. If the result did not stand within `RESULT`, there is no row and the log says why. The solver is not told of it. [card 3]
- **DRIVER.12** A lost record stops the unit at once. The program says `lost` in a row of its own (JUDGE.10); `Results.row` takes it, `Unit.proven` raises `incomplete evidence` before the next press, `conduct.py` says `NEEDS YOU: the program's record of UNIT ended at TIME`. Today the program falls silent and only its last row says it, so the driver would play on for hours that prove nothing.
- **DRIVER.13** The same without the program's word: at every look that stands, the number of `action` rows told is held against the number of actions in the solve's journal (the driver reads its length already). Fewer rows than actions, twice in a row with a second between, ends the unit as DRIVER.12 does.

### What a solver reads
- **DRIVER.14** `long_units.json`, ES, the demand on ten inputs: "From the moment the last commit of a finished orbit stands on the screen to the first preview in the next orbit there are at most 10 inputs; looking around counts." The demand on 4 and 8 inputs begins at the same moment: "From the moment a commit stands on the screen to the next preview that can be committed ...". [card 3]
- **DRIVER.15** `handover.md` on imports: own scripts can use each other now. Instead of "so copy the functions that you need again": a script imports a module of yours by name and version, `import c "cycles@3";`; every save is a new version, and a script stays on the version that it names. Checked against the program before it is written: whether an imported own module may prepare (line 25 says it prepares nothing), and "The scripts stay the same" in step 7. EJ's `checker.6cs` still imports nothing. [P7-H2, LB7]
- **DRIVER.16** Every text that a solver sees uses the window's present words: `tasks.json` glossary, `may_use` and `passed` (today "draft", "phase", "Prepare, Core and Cleanup", "the three phases"; M4 "loaded into a phase"), the words for a prepared action (saves, roles and locks are no entries of the move history any more), `solver_prompt.md`, `tools.json`, the cards. What a task asks for stays the same. [P1; WINDOW.md, Words]
- **DRIVER.17** After DRIVER.4 and 14 to 16 somebody who changed none of them reads each changed text for a hint at a solution, then its digest goes into `check.SEEN` (`check.digests` prints it). That reader may see `packet.md` and the scripts; a solver never does. A solver is never told that a start position is known from run 1. [card 4]

### Keys, places and scripts of the new windows
- **DRIVER.18** A turn by key is two presses: the first shows it, the same key again makes it. `rehearse.json` `twist_keys` (0:1 J, 0:2 K, 0:3 L, 0:5 Shift+K, 0:9 Shift+L) and `rehearse.twist_key` press, wait until `previews` counted it, and press again. A held key makes nothing. [P1; card 5]
- **DRIVER.19** Steps that only add a loose turn (`draft_twist`, B1.3) press the turn's key and then `+`. Enter in a view makes what stands there, `F4` opens the command bar, `Space` still opens the finder that `palette_call` types into, `J` is `twist.apply`; `Q` and `P` are free, so nothing may press them for a target or a phase. [P1]
- **DRIVER.20** The reference scripts `B1` to `B11` are gone through step by step against the present command table: commands that are gone (the choice of a phase, adding to a phase), new expected rows (steps of the desk, locks by layers, lines of the history, arrangements by hand), and each `expect`. Draft words stand in B1, B2, B3, B4, B6, B8. A step that the window can no longer do is changed in the script and never in the task.
- **DRIVER.21** All click places are taken once, in the sealed build, at 1280 x 720, in the style that a fresh solve opens with, with the named overlay and in safe mode. The 46 steps: B1.3, B1.7a; B2.2a, B2.2b, B2.3; B3.1b, B3.2a, B3.2b, B3.3a, B3.3b, B3.3d, B3.5a, B3.5b, B3.5c; B4.3, B4.4a, B4.5, B4.6d, B4.6e; B5.2a, B5.3, B5.4a, B5.5a, B5.5c, B5.6; B6.1, B6.2a, B6.2b, B6.6; B7.2; B8.3a, B8.3b, B8.4a; B9.1a, B9.1b, B9.2a, B9.2b, B9.3a, B9.3b, B9.4a, B9.4b, B9.5; B10.4b, B10.5; B11.1, B11.2.
- **DRIVER.22** The 18 entries of `before` are tried the same way: B1.2a, B1.7b, B3.1b, B3.2a, B3.2b, B5.2a, B5.3, B5.5a, B5.5c, B5.6, B6.2b, B6.3b, B6.4, B7.2, B7.4a, B9.2b, B10.4a, B11.2. So are the walk C5 and the five `says`.
- **DRIVER.23** Where a place can be had from the program (a named point of a part, `M/Parts.cs`), the script names the part and the point instead of a pixel, and `rehearse.py` asks for it. Pixels stay only for the puzzle itself. So the next change of a look breaks no script.
- **DRIVER.24** The 20 reasons in `uncompared` are gone through: a step stays "not compared" only where the record truly says nothing of it. Of the old list: `expect.outcome` is compared in research steps too; M9 is asked for both its imports; M6 takes only the preview that its step made; a step left out at a preview has its row.
- **DRIVER.25** The hands-on scripts `handson/astra.json` (19 steps) and `handson/neon.json` (16) are written anew for the new windows: other pieces, places, orbits and caps than the reference scripts, at most 30 steps and five minutes each. [27 December]
- **DRIVER.26** The start states are made anew by the sealed build's own generator (`fixtures.py`), `tests/test_k2_fixtures.py` runs whole, EJ's cases too (they were skipped on the join), and the files that the judge wants of EJ are there.

### Findings and papers
- **DRIVER.27** `feel_list.py` for run 2: an answer file belongs to its unit by the digest of the unit's evidence, and a command that the program sent by itself is not the first thing that the solver did. A unit whose private record was lost stands in the list with the word of a person beside it. The branch for run 1's second part goes away.
- **DRIVER.28** The papers say what is so: `packet.md` section 2 (what REHEARSAL has shown), 10 (M3 is played on the subscription in run 2), 11 (limits set, the table "What is still missing"), 12 and 13 (keys); `checking.md` (its table of missing readers is that of December); `k2-expert-units.md` ("V1 is designed next"); `stage3-journeys.json`, J-076 (a way in the history over a change of Jumble is taken and no longer refused, see P3). Nothing of them goes to a solver.

## 4. Must never happen (tests first)

- A unit that ended by a refusal, a limit, a crash or the solver's own end is played again, or two plays of one unit both count.
- A limit is raised, or a unit begins with one that is `null`, or other limits stand in the prompt than in the code.
- A paid request of a short unit in `run2`; a request that takes a pool, a unit or the sum over its cap; a booking on the reserve.
- A `what next` row before the result stood, two for one commit, one for a commit whose result never stood, or a word of it to the solver.
- The unit goes on for more than ten seconds and one decision after the program's record was lost.
- A solver reads a word that was not read for hints, a key that the window does not know, or a hint at a known start.
- A held turn key that makes a turn. A scripted step called `ok` although the record says something else.

## 5. Meets others

- JUDGE: the row `what next` (DRIVER.11 writes, JUDGE.17 and 18 read), the row `lost` (JUDGE.10 writes, DRIVER.12 reads), the pins `tasks` and `tasks_digest` (each change of `tasks.json` needs the judge built from the same commit), the pool `pictures`. Join order: JUDGE.10 before DRIVER.12, the texts before the judge's last build.
- REHEARSAL plays everything that only real things can show, and hands back faults as numbers with a test.
- `tools/ci/run_headless.py` is a shared registry. `rehearse.json`, `scripts/` and `tasks.json` have one writer at a time, in the order of the pieces.

## 6. Done when

- `python tests/test_k2_driver.py`, `test_k2_run2.py`, `test_k2_reference.py`, `test_k2_cuts.py`, `test_k2_rehearse.py`, `test_k2_handson.py`, `test_k2_feel.py`, `test_k2_handoff.py`, `test_k2_hidden_states.py`, `test_k2_pictures.py`, `test_k2_start.py`, `test_k2_fixtures.py`, `test_ci_headless.py` and `k2_reference/check.py` end without a failure, and the drill does in all its shares: every single case, every named one, the 17 pairs and 90 pairs of a new seed.
- In the real window: `rehearse.py` plays each of M1 to M11 with the overlay and in safe mode, and says `playable: 11 of 11` both times. One break in the middle of a file save shows that DRIVER.12 stops within ten seconds (by hand: a build whose record is made to fail once).
- `pack.py` packs the folder with the limits of DRIVER.4 and refuses it with a `null`.

## 7. Cut into pieces

1. The join: DRIVER.1; builder on Windows. No change of behaviour.
2. Limits and money: DRIVER.4 to DRIVER.7; Python and tests only.
3. Playing again: DRIVER.8 to DRIVER.10; Python and words.
4. The two rows: DRIVER.11 to DRIVER.13; Python, the drill gets a fault `record_lost` at every place.
5. The texts: DRIVER.14 to DRIVER.17; one writer, another reader.
6. Keys and scripts: DRIVER.18 to DRIVER.20, DRIVER.24; against the fake window first.
7. Places: DRIVER.21 to DRIVER.23; in the real window, sealed build, one task after the other.
8. Hands-on, starts, findings, papers: DRIVER.25 to DRIVER.28
9. Read and GitHub: DRIVER.2, DRIVER.3; last, over all pieces together.

## 8. Not here

- The judge, the readers, the second model and the rows of the program: JUDGE. The real window, client, API, laptop and the day itself: REHEARSAL.
- Stage 3: two practice copies side by side in the pictures; the rules that `worth()` and `Before.stops` repeat from `Unit.decide`; a short name in small letters joined to others in the search for private words.
- Contradiction: `packet.md` section 10 has M3 scored on the paid API. The owner's caps for run 2 (55 + 25 of 80) leave nothing for it, so the newer word wins: M3 plays on the subscription.
- Contradiction: `packet.md` section 14 and `start.again` let every unit of the classes `infrastructure` and `driver` be played again. The card of 1 January names two causes only, and it wins.
- Contradiction: the plan counts ten inputs "from a finished orbit", the judge from the press of the commit. The card says from the result on the screen, and it wins.
