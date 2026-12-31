# P5-H. Locks as layers: places, pieces, groups and orbits, judged at every commit

You work alone in the public repository Magic 600 Cell. Start from `origin/claude/k2-adr-r0` (it stands on `origin/claude/k2-b`), make the branch `claude/k2-adr-p5h`, commit in small steps and push it. No pull request, never main.
Read `AGENTS.md` first (rules). Every path below is relative to the repository; C/ is `rust/c600-command/src/`, H/ is `renderer/bridge/host/src/`. Line numbers are those of `origin/claude/k2-b` before R0; look for the name. Do not search `research/`, `docs/wiki/` or `work/`.

**Goal.** Today only whole orbits can be locked. A lock becomes a layer with a name and a switch, which holds places, pieces, groups or orbits. The engine judges every change of the puzzle against the closed layers, before it is made.

**Clause (ADR-D01.65, revision 7).** "A lock is a layer with a name and a switch. It holds places, pieces, groups or whole orbits; a group is a stored set or a block. A lock on a place stays with the place, and a lock on a piece goes along with
the piece when the layer was open in between. A commit, a step back or forward, a repair, a change of branch or a return that would move something that a closed layer holds is refused, before it is made, with the layer's name and the step at
which it happens … Only the solver's switch opens a layer, and nothing closes it again by itself; no step back or forward opens or closes one. What a closed layer holds stays held: a set or a block in it cannot be changed or removed until the layer is open. While a closed layer cannot be judged, because its set
is missing or a place has no whole piece on it, every change of the puzzle is refused with that reason, until the solver opens it. Under Net the end of the word counts, under Strict every turn of it. … An orbit that was locked before this revision is a closed layer with the orbit's name."

**What is there.** The judge for pieces is built and tested, and nothing in the product calls it: `ProtectedPieces` `rust/c600-kernel/src/lib.rs:597`, `protected_pieces` `:1163`, `piece_protection` (Net) `:1179`, `strict_piece_protection` `:1197`. For orbits:
`protection` `:1098`, `strict_protection` `:1122`. The layer keeps `protected: ProtectedSet` and `policy` (C/`layer.rs:1145`, `:1147`) and asks them in many places: the gate of a commit `:3107`, the build of a preview `:4211` and `:4262`, `undo` `:5075`, `rollback_press` `:5135`,
returns `locked_on` C/`layer/marks.rs:257`, repairs and parts of a draft (search for `self.protected`). A transaction stores the locked orbits and the policy (C/`store.rs:146`, `:159`). With Jumble on the judge goes by pieces (`protected_pieces`, C/`jumble.rs:160`; `derived_after`, C/`layer.rs:815`).
`protection.orbit.unlock`: C/`layer/roles.rs:26`, `:331`. Stored sets: C/`sets.rs`. R0 made C/`layer/locks.rs` with the prefixes `lock/` and `block/` and H/`readings/locks.rs`, both empty, the types of the records `lock/<n>`, `block/current` and `block/home` with their readers and writers (use those), and the seat `free(names of the records) -> Result`, which `desk.undo` and `desk.redo` ask before they write and which lets everything through until you fill it.

**Files you own.** C/`layer/locks.rs`, H/`readings/locks.rs`, new `rust/c600-command/tests/locks.rs`; C/`sets.rs`; the line of the dispatch for `set.save` and the line of the receipt for `block.joined`; in `layer.rs`, `marks.rs`, `roles.rs` and `layer/preview.rs` only the lines that ask the judge. Three other packages work beside you in files of their own: keep those edits small.

**Do it in three pushes.**
1. **One question.** All those places call one function, `Locks::judge(base, word or effect) -> Free | Held(Vec<{layer, step, pieces, orbits}>) | Unjudged{layer, why}`: all closed layers that would be touched and not only the first, in the order of their numbers. For now it holds the orbits only. No test changes its answer.
2. **Layers.** `protection.layer.save`, `.switch`, `.remove`. Record `lock/<id>`: `{"name":"Cross","on":true,"holds":{"places":[812],"pieces":[7],"groups":["set/ring"],"orbits":[3]}}`; at most 64 layers, 4,096 single members each, a group by name and read when it is judged.
   These rows, the orbit rows, the place rows and `protection.policy.set` stand in no history: no undo and no redo opens or closes a lock. Letting something go (`on: false`, a removed layer, a member taken out of a closed one) asks once through the gate `confirm`; closing asks nothing.
   A place is judged by the piece that stands there in the base state. A group is a stored set or a block: a set of kind `position` is places, one of kind `identity` is pieces, a block holds both its places and the pieces that it names. A set that is a query has no fixed members and is refused as a group, with that sentence.
   A set or a block that a closed layer holds cannot be saved anew, changed or removed, by its row or by `desk.undo`: that is what `free` answers.
   **Locked orbits stay where they are**, in `ProtectedSet` and in the transaction. They are no records `lock/<id>`, do not count toward the 64, and are shown among the layers with `"layer":null,"orbit":3`. A layer with `orbits` in `holds` locks these orbits beside them, and an orbit is free only when neither holds it.
   One more function for the map (P4-H): `of_orbit(orbit) -> none | partial | whole`.
3. **The older single rows**, which nobody built: `protection.position.protect`/`.release` (the place joins or leaves a layer named "Places", made when it is missing), `block.add_current`/`.add_home`/`.remove` (a block is the solver's list of places with the piece that belongs there, the present one or the home one),
   `set.save` pressed by the solver with its `members`. Their arguments: `docs/progress/1.0/command-table.json`. When all pieces of a block stand right after a commit, the receipt says so once: the event `block.joined` has no source today.

**What the window asks.** `{"read":"solve.locks"}` →
```json
{"policy":"strict","layers":[{"layer":{"record":"lock/2","version":3},"orbit":null,"name":"Cross","on":true,"places":1,"pieces":1,"orbits":[3],"groups":[{"name":"ring","kind":"position","members":40,"missing":false}],"slots":212,"unjudged":null},
  {"layer":null,"orbit":5,"name":"O05","on":true,"places":0,"pieces":0,"orbits":[5],"groups":[],"slots":…,"unjudged":null}],"omitted":0}
```
`{"read":"solve.locks","layer":{…},"slots":true}` gives the slots that the layer holds now, ascending. A preview's answer gains `"touched":[{"layer":{…},"name":"Cross","step":5,"pieces":[7],"more":0}]`, all closed layers and not only the first; `step` is null under Net.

**Must never happen.** A change of the puzzle, by whatever way, that moves something a closed layer holds. A layer that lets something pass because it could not judge: a missing group, or a place without a whole piece on it with Jumble on, refuses the switching on; if it comes later, **every** change of the puzzle is refused while that layer is closed, also one that seems not to touch it, with the layer's name and the reason, and `unjudged` says it in the reading. Opening the layer always works. An old solve whose
locked orbits mean something else than before, or whose replay is judged by new rules. A layer opened or closed by the program, by a script, or by a step back or forward in either history. A refused commit that leaves a preview, a token or a record changed. An orbit judged otherwise than today under Net or Strict.

**Tests first.**
1. A slow judge written plainly in the test (apply turn by turn, compare the stickers) against yours: 2,000 random words of 1 to 40 turns with random layers, Net and Strict, both answers and the first step.
2. Every way that changes the puzzle, one by one, against a closed place, piece, group and orbit: commit, part of a word, `session.undo`, `session.redo`, rollback, return to a mark, repair, twist, scramble (not judged, as today: say what it does), import (judged, as today: C/`layer/documents.rs:714`), `session.branch.*` through the one function. For each also a closed layer that cannot be judged.
3. Lock a place, open it, turn, close it: another piece is held. The same with a piece: the same piece is held elsewhere.
4. Old journals with locked orbits: the same digests, hints and refusals. A stop at every record of a save and a switch. In a new journal: close a layer, open one, undo and redo in both histories: no layer changes. `desk.undo` of a set that a closed layer holds is refused and leaves the history as it was; after the layer is open it goes through.
5. A word of 3,000 turns with 64 layers is judged within 50 ms in release; name what you measured.

**Checks on Linux** (no window needed): `cd rust && cargo test --locked --offline -p c600-kernel -p c600-command -p c600-session -p c600-jumble`; the host as in R0's report (`renderer/bridge/Cargo.toml`, `-p c600-shell-host`), otherwise say that it was not run; `cargo fmt`, `cargo clippy -D warnings`.

**Report.** Branch and commit after each push; a table of all ways that change the puzzle with the line where each asks the judge; what is refused with Jumble on and why; the measured time; anything in this brief that turned out wrong.
