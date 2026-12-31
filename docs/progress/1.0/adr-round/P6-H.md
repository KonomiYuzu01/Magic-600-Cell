# P6-H. Where a macro can lie: rigid copies of a macro, checked by permutation

You work alone in the public repository Magic 600 Cell. Start from `origin/claude/k2-b`, make the branch `claude/k2-adr-p6h`, commit in small steps and push it. No pull request, never main.
Read `AGENTS.md` first (rules). Every path below is relative to the repository. Do not search `research/`, `docs/wiki/` or `work/`.

**Goal.** The solver has a macro that works at one place of the puzzle and wants to use it at another. The window lets the solver drag it over the puzzle; the engine says at which places it can lie. You build that
engine half: the rigid copies of a macro through a named position, what each copy moves, and the legal word of one copy.

**Clause (ADR-D01.68, revision 7).** "The solver may lay a macro on the puzzle by hand. It stops at every place where a rigid copy of it lies, says which of the solver's roles that copy holds there, and becomes a preview when the
solver lets go. The program lists no place as better, jumps to none and never says that a place solves something."

**The mathematics that is there.** The rotation group K+ has 7,200 elements: `rust/c600-jumble/src/kplus.rs` (`ORDER` `:18`, `KPlus` `:67`, `compose(i, j)` with j first `:211`, `a4` `:260`, `a4_word` `:268`, `word_matrix` `:289`).
Its exact action on sticker slots is `Tables::slot_image` (`rust/c600-jumble/src/levels.rs:358`), on pieces `Tables::image` (`:333`). A letter is a signed primitive id: cap c has a half turn 2c+1 and a third turn ±(2c+2).
If a word has net N, its copy under rotation s has net s·N·s⁻¹. A letter at cap c with element g becomes the element s·g·s⁻¹ at cap s(c), written by `a4_word` as **one to three** letters. So a copy may be longer than the
original: report its length, never hide it. Proper rotations only; mirror images are not in this round.

**Files you own.** New `rust/c600-jumble/src/rigid.rs` (with one `pub mod` line in its `lib.rs`), new `rust/c600-jumble/tests/rigid.rs`, new `renderer/bridge/host/src/readings/places.rs`, new `renderer/bridge/host/tests/places.rs`.
In `rust/c600-command/src/recording.rs` one word: the visibility of `source_text` (`:845`); P3-H rewrites the rest of that file. In `renderer/bridge/host/src/readings.rs`: two match arms in the dispatch (`:147-165`), two rows of the request table in its head comment, one `mod` line beside `:88`. Read only: `rust/c600-kernel/src/lib.rs` (`word` `:986`, `effect`
`:1008`, `Effect` `:494`), `rust/c600-command/src/macros.rs` (`Macro` `:128`), `layer/library.rs`, `layer/names.rs:490` (`exact_context`), `renderer/bridge/host/src/readings/effects.rs`
(the pattern of a worker thread beside the frame: kept results, a waiting list, a stop flag, the answer "pending") and `renderer/bridge/host/src/roles.rs:51` (the solver's target and buffers).

**`rigid.rs`** offers, without the command layer: `copies_through(ctx, tables, effect, position) -> Vec<Copy>` in ascending number of the rotation, equal nets given once under their lowest number; `copy_word(ctx, letters, rotation) -> Vec<i64>`.

**What the window asks** (through the existing call `m6h_solve_read`; no new C function, the C interface stays at its version):
```json
{"read":"macro.places","macro":{"record":"macro/…","version":3},"at":{"position":20871},"limit":24,"after":null}
{"value":{"places":[{"rotation":512,"moves":[[20871,20904],[20904,20990]],"holds":["target","buffer_a"],"turns":14}],"next":600,"pending":false}}
{"read":"macro.placed","macro":{"record":"macro/…","version":3},"rotation":512}
{"value":{"letters":[13,-88],"turns":14,"effect":[[33,3,3]],"source":"edition …"}}
```
`moves` holds pairs of positions `[from, to]` of the orbit of `at`, at most 200, with `"more":true` when cut. `holds` names those of `target`, `buffer_a`, `buffer_b` (from the solver's roles) that the copy moves. `effect` rows are
`[orbit, pieces, stickers]`. `source` is `.6cs` text in the form of `rust/c600-command/src/recording.rs:845` (`source_text`): reuse that function by making it `pub`, do not write a second one.
While the worker computes, `pending` is true and `places` holds nothing. A macro without a word, an unknown version, a position outside the puzzle and Jumble on are refusals with a plain sentence.

**Must never happen.** A copy whose effect is not the image of the original's effect. An order, mark, count or field that ranks places or says that one solves. A letter outside the 1,200 legal turns. A reading that changes state or
waits in the frame for more than 2 ms. An old answer given for a new version of the macro.

**Tests first.**
1. For 200 random words of 1 to 12 letters and random rotations: `kernel.effect(copy_word(w, s))` equals the image of `kernel.effect(w)` slot by slot under `slot_image`, all 259,800 slots.
2. Every letter of every copy is legal; the copy under rotation 0 is the word itself; the copy of a copy is the copy under the composed rotation, as a permutation.
3. `copies_through` against a slow loop over all 7,200 rotations, for three macros in different orbits: same set, same order, no net twice.
4. No place for a position that the macro cannot reach (another orbit).
5. In the host: roles named, a page with `after`, a stale version, Jumble on, a second question while the first computes.

**Checks on Linux** (no window needed): `cd rust && cargo test --locked --offline -p c600-jumble --test rigid`, then `cargo test --locked --offline -p c600-jumble`. The host is a workspace of its own and is so far tested on Windows only:
try `cargo test --locked --offline --manifest-path renderer/bridge/Cargo.toml -p c600-shell-host --test places`. If it does not build on Linux for reasons that are not yours, say so with the first error, keep the logic in `rust/`
under test and leave the host file as thin as possible. `cargo fmt` and `cargo clippy -D warnings` for what you touched.

**Report.** Branch and last commit; the measured time of `copies_through` and of one `macro.placed` (release build, a macro of 14 turns); the longest growth of a copy that you saw; what does not build or was not run; anything in this
brief that turned out wrong. **Second part, only when asked** (after the package R0 is in, from the branch in which it is joined): `rust/c600-command/src/layer/sockets.rs` with `macro.socket.set`, which stands in the second history (`desk.undo`) and whose record R0 has made (`macro-socket/`), and
`macro.variant.create` and `macro.compose`: they stand in the command table, and nobody has routed them, so their place in `LAYER_ROWS`, in `native_gates` and in the dispatch is yours. You narrow the form of `SocketList`, which R0 admits unread up to 256 KiB.
