# P8-H. Jumble: what stands after a repair, and the line of N

You work alone in the public repository Magic 600 Cell. Start from `origin/claude/k2-b`, make the branch `claude/k2-adr-p8h`, commit in small steps and push it. No pull request, never main.
Read `AGENTS.md` first (rules). Every path below is relative to the repository. Do not search `research/`, `docs/wiki/` or `work/`.

**Goal.** With Jumble on, N counts the pieces that lie across a cut, and a cap is blocked while a piece lies across its rim. The window shows both as gauges, and lets the solver put up to three rows of the repair list side by side.
You build the two answers that this needs: what would stand after a word, and how N went since the start.

**Clauses (ADR-D02, amended by ADR-D01 revision 7).** D02.22: "Three gauges: N, blocked caps, pieces across the named cap. A preview adds a dashed needle beside the old one, also where it starts from N = 0; a line shows N and the numbers of pieces by height since the start. No colour, mark or word says
good or bad." D02.5, .32, .33: "Up to three rows that the solver puts side by side also show N and the caps that stay blocked. The list keeps its order and marks none. The number of blocked caps is worked out only for these rows and for the one preview that stands in the views, and never for the list."

**What is there.** The host answers questions about the jumbled state in `renderer/bridge/host/src/jumble/mod.rs`: `QueryKind`, `parse_request` `:223`, `handle_jumble_observe` `:342`, the C function `m6h_jumble_observe` `:395`, pages, four
kept answers; `jumble/compute.rs` runs one question beside the frame on a copy of the state, with a stop flag. The engine: `State::survey` `rust/c600-jumble/src/state.rs:1351`, `Status` `:175`; `rust/c600-jumble/src/observe/cuts.rs`
(`rim_summary_until` `:97`, `repair_list` `:1019`, whose rows are x, d, y, z, delta in a neutral order); `rust/c600-jumble/src/observe.rs` (`seam_facts_until` `:1408`, `height_totals_until` `:917`); the end state of a word as in
`rust/c600-command/src/layer/preview.rs:140`.

**First task: measure.** Nobody knows what "all 600 caps after a word" costs in Rust; a research script in Python took about 30 s. Release build, states of height 2, 6 and 8 (fixtures of `rust/c600-jumble/tests`), one word of three
twists: milliseconds for the end state, for N, for the state of all 600 caps, and for one named cap. Measured on 31 December: at most 0.38 s for all 600 caps. So there is one answer with everything in it, and no second one.

**Files you own.** New `renderer/bridge/host/src/jumble/after.rs`; in `jumble/mod.rs` and `jumble/compute.rs` two new kinds of question; `renderer/bridge/host/tests/jumble_observe.rs` (add). If the engine lacks a function that stops at a
flag, add it beside its sibling in `rust/c600-jumble/src/observe/cuts.rs` with its own test in `rust/c600-jumble/tests/`. **No new C function, no change of the C interface's version, no new command row.**

**What the window asks** (through `m6h_jumble_observe`, in the form that its present questions have; these members are new):
```json
{"kind":"after","letters":[…],"cap":17}
{"kind":"after","n":{"now":14,"then":11},"blocked":{"now":46,"then":39,"stay":[3,17,…]},"cap":{"id":17,"now":2,"then":1},"heights":{"now":[2,9,3],"then":[2,8,1]},"above_6":{"now":1,"then":0},"largest":{"now":8,"then":null},"head":"<digest>"}
{"kind":"trend","after_step":0,"limit":500}
{"kind":"trend","steps":[[1204,14,[2,9,3,0]],[1205,null,null]],"next":1206,"head":"<digest>"}
```
`letters` is a word as the preview takes it; use the reader that the preview of a menu word uses, not a second one. The answer does not repeat the word: each call is answered for the word that it names, so the window keeps answer and row together itself. `stay` is ascending by cap number, not by any merit. `cap` may be left out, and then `"cap":null` stands in the answer: the default cap that Local shows is no named cap. `heights` counts the pieces of height 2, 4 and 6, and `largest` is the largest height where `above_6` is not 0.
`trend` gives one row `[step, N, [n2, n4, n6, above 6]]` for each commit since Jumble went on, and nothing more: no blocked caps, whose number is worked out for three rows and one preview only (ADR-D02.33), and no floor, which belongs to a cap and not to a step.
Nothing in a journal holds N or the heights per commit: compute them from the states in one pass, keep them in memory by the state's digest, answer `null` for what is not computed yet, and go on beside the frame. Write nothing into the journal.

**Must never happen.** The solve's state, its journal or its preview changes through a question. An answer computed at one head is shown beside another: every answer carries the digest it was computed at, and one for an older head is
dropped. A field, an order or a word that says that one row is better than another; a sum of several rows; more than four `after` answers kept at once: three rows side by side and the one preview that stands in the views. A fifth pushes out the oldest; a repeated question makes its answer the newest. A question that stops the frame. A thread that lives on after the session closes.

**Tests first.**
1. `after` against doing it: for 50 random legal words on states of height 2, 6 and 8, apply the word to a copy and take `survey` and the rim summary of all caps; every number must be equal.
2. The word that undoes the last one gives `then` = the state before it.
3. A commit between question and answer: the old answer is not delivered. Closing the session while it computes: no thread, no panic.
4. An illegal word, a cap outside 0..599 and Jumble off are refusals with a plain sentence. At N = 0 with Jumble on it answers: the first twist from a lattice state equals doing it.
5. `trend` over a journal of 40 commits with undo and redo: the rows, heights included, equal a slow recomputation, and undone steps are not in it.
6. The repair list before and after this change is byte for byte the same.
7. Three rows and a preview asked in turn, twice: the second time nothing is computed. `largest` at heights 2, 6 and 8, and after a word that goes from 8 to 6.

**Checks on Linux** (no window needed): `cd rust && cargo test --locked --offline -p c600-jumble`. The host is a workspace of its own and is so far tested on Windows only: try
`cargo test --locked --offline --manifest-path renderer/bridge/Cargo.toml -p c600-shell-host --test jumble_observe`. If it does not build on Linux for reasons that are not yours, say so with the first error, and move the arithmetic of
`after` into `rust/c600-jumble/src/observe/` so that it is tested there. `cargo fmt` and `cargo clippy -D warnings` for what you touched. Give long suites `--release`.

**Report.** Branch and last commit; the table of the measured times with the machine's processor; what a step of `trend` costs with and without the heights; what does not build or was not run; anything in this brief that turned out wrong.
