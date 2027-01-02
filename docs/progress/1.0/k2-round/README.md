# The last round of K2: windows, looks, wiring windows and run 2

Owner, 1 January 2027: the windows of the ADR round and the art round are one round; each small piece is joined at once and tried in the real window; function first, then the look. The concrete packages are written down before the work stops, and nothing may be left out later.

This folder is that list. A package is one file. Each of its numbers (`P6.4`) is one thing that can be ticked. `check.py` keeps the books:

```
python docs/progress/1.0/k2-round/check.py            # the form: numbers, pieces, registers, references
python docs/progress/1.0/k2-round/check.py --open     # what is not done yet, by package
python docs/progress/1.0/k2-round/check.py --open P6  # of one package
```

A number is done when `state.tsv` has a line `number<TAB>commit<TAB>what was tried`. The one who joins a piece writes the line in the same commit as the join. **The round is done only when `--open` names nothing** except what an owner decision took out, which also has a line, with the decision's page in place of a commit.

`register-<letter>.tsv` leads from every item of every source (the briefs of the round, the clauses of revision 7, the pages of wiring round 2, the style format and its 136 parts for six styles, the owner's decisions, the lists of faults) to the number that builds it, or to the reason why none does. Whoever finds an item without a row adds the row first and the number second.

## What is joined already

Branch `claude/k2-round`. All engine halves of the ADR round; the back end of wiring round 2 (import from 0.4, backup, practice copies, starts of lessons, films and pictures, resume of long solves); the frame (K0); turning and the row of steps (P1); the piece page and the locks (P5); the style reader, the baker of materials, the bench and the light baker (S1, S2, S3, GB1); what an arrangement changed in the private record (W15). S4, the controls, was in work when this was written: see `state.tsv`.

## Order

1. **S5 to S9**, the base that all six styles share.
2. In parallel, each joined as soon as it is done: the windows **P2, P6, P8, P9, P3, P4, P10, P11, P7, P12, P13** in this order where two of them write the same registry; the two reserved styles **GRAPHITE** and **PAPER**, then **GRAPHITE-EXPANDED**, **PAPER-EXPANDED**, **GRAPHITE-BOLD**, **PAPER-BOLD**; the wiring windows **W3, W4, W5, W12** (needed by run 2; W4 is the practice copy with its choice of what comes along) and then **W6, W7, W8, W9**; **SOUND** with P11's list of sounds; **LL** at any time, alone in its files.
   **The first style proves the smoothness** (1 January 2027, after the owner asked how the program will be as smooth as the passed pages): as soon as GRAPHITE has its ground, keys, pins and the play of a commit, JOINT-LOOK.30 is measured for it in the real program, beside its page, on the same machine. The other five styles are built only when it holds; if it does not, the way of building is changed first. What is seen and felt is built by Claude; Gemini Neon writes data and checks.
   **Questions of detail in the six styles go to the owner** (1 January 2027): whoever builds a style writes down each place where the page and the program cannot agree, where the page shows nothing, or where there are several ways, and builds the nearest to the page meanwhile. The integrator puts them into one card, the recommended option first. The owner also decides for each whether a moving picture is made; none is made before.
3. **JOINT-LOOK**: all six styles in the real program beside the pages that the owner passed.
4. One check of the whole round. Its pieces have reached main by then with the pull request of each day, read before it.
5. **DRIVER** and **JUDGE**, all that is left of them (owner, 1 January 2027: only when the windows, the looks and the wiring are done, since places, keys and words change until then).
6. **REHEARSAL**, then run 2.

## Rules for every piece

The owner set a new way of working on 1 January 2027 ([decision](../../../wiki/decisions/owner-decisions-2027-01-01-workflow.md)); it is in this list.

- **One builder, one piece, one fresh context, at most 3 hours.** A piece that is larger is cut again before it starts. At most three builders write at the same time, never in the same file; the table "Meets others" of each package names who meets whom.
- **Tests first** for the cases under "Must never happen", a few that matter, each seen red once. Then the code. While building, only the tests of what was changed run, in about a minute.
- **Join on the same day.** A piece waits for nobody. What could lose work, give a wrong result or cross the human-solve boundary is read by somebody else before the join. Everything else of a day is read together once, before the day's pull request.
- **After each join, a short way through the real window.** A piece is done when it was tried there, not when its tests are green.
- **The whole suites run on GitHub, once each evening.** What is red is repaired first the next morning.
- **Only five kinds of faults are repaired before stage 3**: lost work, a wrong result, a crash, a crossed human-solve boundary, and what blocks run 2. Everything else goes to `../stage3-collected-faults.md`. Quality is not lowered by this: a piece that does not do what its numbers say is not done.
- **The same fault twice**: stop and change the structure.
- **The human-solve boundary.** No part chooses, ranks or proposes a solving macro, none executes without the solver's press, and a preview of an own tool says so. Lists of possible moves stand in a neutral order.
- **.NET 8 only**: no `JsonElement.DeepEquals`, `.Index()`, `CountBy`, `OrderedDictionary<>`, `Convert.ToHexStringLower`, no C# 14 `field`. The machine's newer SDK compiles them and GitHub does not.
- **Registries that a new member needs**: `renderer/shell/solve-state.json` (each field of a model), `renderer/shell/start-surfaces.json`, `docs/progress/1.0/command-table.json` by its script, `tools/ci/run_headless.py` for a new Python test, `rust/c600-command/tests/kn5.rs` for a new public `&mut self` function of the command layer, the digests of wiki claims (`python tools/wiki/lint.py` names them).
- **Looks change no behaviour.** No style changes a word, a key, an order of focus or what a press does. The puzzle keeps its frame rate; the window round it costs at most 2 ms at rest on the RTX 4070 laptop.
- **Words**: English on the screen, few of them; a piece's page is the place for its exact words.
- **Nothing private** goes into the repository: no solve, no picture of one, no path of a machine.

## The checks of a join

| What | How |
| --- | --- |
| window tests of the piece | `LookLab.Tests <root> <beginnings of test names>`; all of them once after the join |
| the shell compiles | `python renderer/shell/build_shell.py` with its check, on Windows |
| engine | `cargo test -p <crate>` of the changed crate; the host library with `--lib --test evidence` whenever a row writes something new |
| lists and digests | renewed by one command, once it stands; until then by `tools/wiki/lint.py` and the quick source suites |
| the real window | the short way, with one step more for the new piece |
| everything else | GitHub's full tier, in the evening |

## What the registers do not say

- These clauses have no row, because no package was found that changes them: ADR-D01.11, .35, .39, .44, .47, .49, .53, .56, .71; ADR-D02.37; ADR-D03.4, .7, .12, .13, .34, .37, .48, .53. Whether each holds in the program was not looked at: the joint check of the round does it.
- `done:` rows were checked by a search for the code or the test and for a caller in the program, not by running them.
- Not decided yet: whether EJ of run 2 has height 4 only (run 1's card fixed it for run 1). No result was found for the 26 look-only parts of ADR-D03 and for its small points.

## Private sources

Some packages name `private: <file>`. These files are the owner's or hold raw material, and they are not in the repository: the six living pages of the styles with their hand-overs, the music and sounds, the notes of paused builders and the patches of unfinished worktrees. They travel with the owner's drive. What a builder needs from them is written out in the package; the file is for a second look.
