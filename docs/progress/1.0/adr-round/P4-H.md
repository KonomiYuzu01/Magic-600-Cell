# P4-H. The solver's own plan of the 35 orbits, the time spent on each, the page of a day, and Next

You work alone in the public repository Magic 600 Cell. Start from `origin/claude/k2-adr-r0` (it stands on `origin/claude/k2-b`), make the branch `claude/k2-adr-p4h`, commit in small steps and push it. No pull request, never main.
Read `AGENTS.md` first (rules). Every path below is relative to the repository; C/ is `rust/c600-command/src/`, H/ is `renderer/bridge/host/src/`. Do not search `research/`, `docs/wiki/` or `work/`.

**Goal.** The solver orders the 35 orbits in a map of their own, writes a note, a tool and two buffers for each, and sees the time spent there. After a finished orbit a sheet of four lines says what the solver planned next. At the solver's request one page ends the day. You build the record and three readings; map, sheet and page are drawn elsewhere. The solver can also keep one piece for afterwards, which is Next: a small part at the end.

**Clauses (revision 7).** ADR-D01.64: "Its tiles stand in the order that the solver gives them by dragging or by keys. A tile shows what is left, the lock, a note and the time spent there without pauses, and an orbit can be put aside. The tiles that the solver has placed stand first, in the solver's order; the others follow apart from them in the rail's order, and that is no order of the solver's. … the program orders nothing, marks
no first unfinished orbit and names no next one."
ADR-D01.78: "It has four lines, read from the solver's own plan: which orbit is next in the solver's own order, its note, its tool and its buffers. Each line can be changed. The orbit, the tool and the buffers have a tick each, and tool and buffers need the orbit's; the note is only shown. One press takes over the ticked lines together, after one question that names what it lets go: the orbit is switched first, then the tool … is the chosen one, then both buffers are set. All of it is checked before anything is changed, and a tool whose version is gone is refused by name and never replaced. Taking over runs nothing, prepares nothing and closes no lock. Where the solver has made no order or no note, the line is empty and has no tick; the program fills none."
ADR-D01.88: "At the solver's request, one page ends the day: what was done today, what is kept and where, and one line for tomorrow that the solver writes. It never appears by itself." And: "Later the map stands there first, with yesterday's line above it."

**What is there.** The clock of a solve C/`layer/timer.rs`: `session.timer.start`/`.stop` write records with UTC and seconds, a gap above 60 seconds freezes it (`Pulse::sample`), `solve_time` `:122`. The working orbit is the record `solving/orbit`, which `orbit.switch` writes (C/`layer/roles.rs:24`, `:114`). The date of an action: `utc_of`
(C/`layer/solve_record.rs:144`). What was done after an action: `work` (`:211`) with commits, turns, macros and days; the whole record `:228`. The solver's words on a solve, a record with undo `none` and the text before kept: `SOLVE_NOTE_ROW` in the same file, a good pattern for the plan. Finished orbits: `completion` (C/`layer/completion.rs`).
R0 made the rows `solve.plan.set {plan: PlanEdits}` and `solve.plan.take {plan: PlanRef, orbit: OrbitId, tool: Bool, buffers: Bool}`, C/`layer/plan.rs` with the prefix `plan/`, H/`readings/{plan,day}.rs`, all empty, and the type of the record `plan/<solve>` with its reader and writer: use that one.
**What R0 leaves to you.** The dispatch checks neither the forms nor `confirm` for the rows of the engine: your handler does both. An argument of a row that may be left out is refused as `null` (C/`forms.rs`): it is left out. `OrbitId` has no form there, so any value reaches you: 0 to 34 and nothing else. `solve.plan.take` names a version of this solve's plan, which means nothing in another solve: add it to `unrecorded` (C/`layer.rs`), beside `solve.plan.set`.

**Files you own.** Those three and new `rust/c600-command/tests/plan.rs`. In `timer.rs` and `solve_record.rs` only reading functions, added at the end of the file; nothing that is there changes (P3-H changes `work` in the second one). In C/`layer/roles.rs` only the lines that say which row may write which record (`:28`, `:100`), so that `solve.plan.take` may write the working orbit, the Target and both buffers, and what Next needs (below); for Next also H/`roles.rs` and one line of `confirmed_by_layer` in C/`recording.rs`.
In H/`lifecycle.rs` the one place where a practice copy takes over the open solve (`:736`): the record `plan/` and Next go along.

**The record** `plan/<solve>`, `<solve>` being the action that began the solve, one for each solve; its edits stand in no history, the version before stays readable:
```json
{"order":[4,1,7],"orbits":{"4":{"note":"with the long cycle","tool":{"record":"macro/ring","version":2},"buffers":[812,40],"aside":false}},"tomorrow":"finish the third ring","told":true}
```
`order` holds only the tiles that the solver has placed, in the solver's order; `[]` is no order. The map shows them first and the others apart from them; a tile that is dropped among the others has no place any more. So the program never turns the rail's order into the solver's. `PlanEdits` is a list of at most 64 edits, all or none: `{"set":"note","orbit":4,"to":"…"}` with `set` one of `order`, `note`, `tool`, `buffers`, `aside`, `tomorrow`, `told` (the sheet on or off); `to: null` takes it away. `orbit` is left out for `order`, `tomorrow` and `told`, as `{"set":"order","to":[4,1,7]}`, and refused there. Notes and the line for
tomorrow: 500 characters. The tool is one of three: a macro `{"record":"macro/ring","version":2}`, an own module `{"module":"cycles@3"}`, a shipped module `{"module":"words"}`. The buffers are a pair of places of that orbit that differ; one side may still be null, `[812,null]`, and an edit gives the whole pair.

**Taking the plan over** is `solve.plan.take`: one action of the second history, so one `desk.undo` brings back the orbit, the Target and both buffers from before. It checks in this order, and changes nothing before all of it holds:
1. `plan` is the present version of this solve's plan, and `orbit` is its `next` as the reading gives it; otherwise the answer says that the plan has changed.
2. With `tool`: the plan has one for this orbit, and exactly this version is there. With `buffers`: both sides are set, both are places of this orbit, and they differ. What is missing is named.
3. The gate `confirm` asks once, and only if a Target or a buffer that is set would be let go; it names them. Where the solver works on this orbit already, nothing is let go but the buffers that change.

Then one transaction holds all the writes: where the orbit changes, the orbit, no Target, and both buffers as the plan has them or none without `buffers`; where the solver works on it already, the two buffers (the journal lists the writes of an action by name, as `orbit.switch` does). Where nothing would change it is refused, as a switch to the present orbit is. The engine keeps no chosen tool: the receipt names it with its version, and the window makes it the chosen one on the shelf. Nothing is prepared, run, locked or unlocked. The lock of the finished orbit stays a press of its own (`protection.orbit.set`).

**What the window asks.**
```json
{"read":"solve.plan"} → {"order":[4,1,7],"tiles":[{"orbit":4,"left":36,"pieces":120,"lock":"none","note":"…","tool":{"record":"macro/ring","version":2,"name":"ring","missing":false},"buffers":[812,40],"aside":false,"seconds":5400}],
  "next":{"orbit":4,"note":"…","tool":{…},"buffers":[812,40]},"tomorrow":"…","told":true,"seconds_elsewhere":220}
{"read":"solve.day","since":"2026-12-31T00:00:00Z"} → {"since":"…","commits":41,"turns":380,"seconds":7260,"finished":[3],"goals":["first ring"],"macros":[{"name":"ring","times":6}],"marks":2,"documents":3,"unsaved":0,"tomorrow":"…"}
```
- `tiles` always has 35 in the rail's order; the window puts them in the solver's. `left` is null where it is not known, as with Jumble on.
- `lock` is `none`, `partial` (a closed layer holds some places or pieces of the orbit) or `whole`. Ask one function for it, `of_orbit` in C/`layer/locks.rs`, which P5-H writes. Before P5-H is joined a function of your own answers `none` or `whole` from the locked orbits; P5-H brings `partial`. Name the line.
- `next` is the first orbit of `order` that is neither finished nor put aside. Without an order it is null. Nothing else ever fills it.
- `seconds`: the running time between two switches of the orbit, without pauses. All tiles and `seconds_elsewhere` (no working orbit) together are the seconds of `solve_time`, to the second.
- The engine knows no local midnight: the window gives `since`. Seconds of a stretch that began before `since` count from there on.
- What is counted belongs to the day of its own action, whatever sitting that lies in: it counts when the action's own time (`utc_of`) is `since` or later, and an action without a time counts in no day.
- `macros` are those used, not those made. `documents` and `unsaved` are numbers of open documents; their names and shelves the window has from `m6h_documents`. There is no reading of an earlier day: the history is there for that.

**Next, the piece kept for afterwards** (ADR-D01.63). Revision 7: "activating it is one act of the second history: it switches to the orbit of the piece where that is another one, makes the kept pair the Target and lets Next go. The row of steps stays as it is, and one step back brings back the orbit, the Target, the buffers and Next. The solver alone sets Next; the program neither fills nor proposes it."
- The rows stand in the command table and nobody has routed them: `target.next.set {piece, destination}`, `.clear {bookmark}`, `.activate {bookmark}`, with the keys Shift+N, Alt+N and N. Their place in `LAYER_ROWS`, in `native_gates` and in the dispatch is yours. `PieceId`, `PositionId` and `BookmarkRef` have no form yet; `BookmarkRef` is `{"record":"solving/next","version":n}`.
- One record, `solving/next` = `{"piece","destination"}`, of this solve only and reserved for these rows. There is one Next; a new one takes the place of the old one. `.set` refuses what `target.current.set` refuses for a pair in the piece's own orbit. A commit and a switch of the orbit leave it.
- `.activate` is one transaction with the writes of `orbit.switch` where the orbit changes, then the Target as `target.current.set` writes it, and Next as null. A buffer that stands at the destination is refused as it is for the Target. It asks nothing, as `orbit.switch` does. With Jumble on all three are refused as the other roles are.
- `solve.roles` gains `"next":{"piece":7,"destination":7,"orbit":3,"at":812,"version":2}` or null; `at` is where the piece stands.

**Must never happen.** An order, a next orbit, a Next, a note, a tool or a buffer that the program chose, also as a default, a hint or a sorting. Seconds that count a pause, a gap or a closed program. A plan of one solve in another one: a new solve begins with none; a practice copy takes that of its solve along and gives nothing back.
A plan edit that takes away the redo of turns, changes the state's revision or makes a preview stale. Tomorrow's line lost at an exit.

**Tests first.**
1. Without a plan: `order` is `[]`, `next` null, every note null, in a fresh solve, after a scramble and after a finished orbit.
2. The order by edits against a plain list in the test, 500 random ones; an orbit twice, 35, −1, a fixed centre: refused, and nothing of that call is kept.
3. Time: 300 random runs of start, stop, switch, gap, kill and reopen with a clock made by hand: the sum is exact, no tile is negative, a stretch over midnight is cut at `since`.
4. `solve.plan.take`: each of the four combinations of `tool` and `buffers`, with old roles set and without; a missing tool, an older version of it, one buffer of another orbit, both the same, no buffer; a plan that was changed between the reading and the press; an orbit that is not `next`. Each refusal leaves all roles, the plan and the preview as they were. After it: no preview, no run, no commit, the same locks. One `desk.undo` brings everything back, also after a reopen.
5. `next` with all orbits finished, all put aside, only one tile placed and that one finished (null), and a finished one in front; a tool or a set that was removed: `missing`, never another one in its place.
6. A stop at every record of an edit and of a take-over; two edits at one revision; an older solve without a plan opens as before and replays to the same digest.
7. Next: set, replaced, cleared, activated in the same orbit and in another one, with and without buffers; one `desk.undo` brings back all of it, also after a reopen; a commit, a switch and a reopen leave it; a new solve begins without one; an older version of `bookmark` is refused; no script and no playback reaches the rows.
8. No string of `plan.rs` and no name of a member says "recommended", "best", "should" or "suggest".

**Checks on Linux** (no window needed): `cd rust && cargo test --locked --offline -p c600-command -p c600-session`; the host as in R0's report, otherwise say that it was not run; `cargo fmt`, `cargo clippy -D warnings`.

**Report.** Branch and last commit; the JSON as it is now, where it differs from this brief; how the time is taken from the records and where up to how many seconds can be missing; what was not run; anything in this brief that turned out wrong.
