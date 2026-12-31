# P4-H. The solver's own plan of the 35 orbits, the time spent on each, and the page of a day

You work alone in the public repository Magic 600 Cell. Start from `origin/claude/k2-adr-r0` (it stands on `origin/claude/k2-b`), make the branch `claude/k2-adr-p4h`, commit in small steps and push it. No pull request, never main.
Read `AGENTS.md` first (rules). Every path below is relative to the repository; C/ is `rust/c600-command/src/`, H/ is `renderer/bridge/host/src/`. Do not search `research/`, `docs/wiki/` or `work/`.

**Goal.** The solver orders the 35 orbits in a map of their own, writes a note, a tool and two buffers for each, and sees the time spent there. After a finished orbit a sheet of four lines says what the solver planned next. At the solver's request one page ends the day. You build the record and three readings; map, sheet and page are drawn elsewhere.

**Clauses (revision 7).** ADR-D01.64: "Its tiles stand in the order that the solver gives them by dragging or by keys. A tile shows what is left, the lock, a note and the time spent there without pauses, and an orbit can be put aside. Until the solver has moved a tile, the map has the rail's order. … the program orders nothing, marks
no first unfinished orbit and names no next one."
ADR-D01.78: "It has four lines, read from the solver's own plan: which orbit is next in the solver's own order, its note, its tool and its buffers. Each line can be changed, and each is taken over by its own tick. Where the solver has made no order or no note, the line is empty; the program fills none."
ADR-D01.88: "At the solver's request, one page ends the day: what was done today, what is kept and where, and one line for tomorrow that the solver writes. It never appears by itself." And: "Later the map stands there first, with yesterday's line above it."

**What is there.** The clock of a solve C/`layer/timer.rs`: `session.timer.start`/`.stop` write records with UTC and seconds, a gap above 60 seconds freezes it (`Pulse::sample`), `solve_time` `:122`. The working orbit is the record `solving/orbit`, which `orbit.switch` writes (C/`layer/roles.rs:24`, `:114`). The date of an action: `utc_of`
(C/`layer/solve_record.rs:144`). What was done after an action: `work` (`:211`) with commits, turns, macros and days; the whole record `:228`. The solver's words on a solve, a record with undo `none` and the text before kept: `SOLVE_NOTE_ROW` in the same file, a good pattern for the plan. Finished orbits: `completion` (C/`layer/completion.rs`).
R0 made the row `solve.plan.set {plan: PlanEdits}`, C/`layer/plan.rs` with the prefix `plan/`, and H/`readings/{plan,day}.rs`, all empty.

**Files you own.** Those three and new `rust/c600-command/tests/plan.rs`. In `timer.rs` and `solve_record.rs` only reading functions, added at the end of the file; nothing that is there changes.

**The record** `plan/<solve>`, one for each solve, undo `none`, the version before stays readable:
```json
{"order":[4,1,7],"orbits":{"4":{"note":"with the long cycle","tool":{"record":"macro/ring","version":2},"buffers":[812,40],"aside":false}},"tomorrow":"finish the third ring","told":true}
```
`order` holds the tiles that the solver moved, in the solver's order; `[]` is no order. `PlanEdits` is a list of at most 64 edits, all or none: `{"set":"note","orbit":4,"to":"…"}` with `set` one of `order`, `note`, `tool`, `buffers`, `aside`, `tomorrow`, `told` (the sheet on or off); `to: null` takes it away. Notes and the line for
tomorrow: 500 characters. The tool names a macro or a module of the solver or a shipped one, the buffers two places of that orbit.

**What the window asks.**
```json
{"read":"solve.plan"} → {"order":[4,1,7],"tiles":[{"orbit":4,"left":36,"pieces":120,"locked":false,"note":"…","tool":{"record":"macro/ring","version":2,"name":"ring","missing":false},"buffers":[812,40],"aside":false,"seconds":5400}],
  "next":{"orbit":4,"note":"…","tool":{…},"buffers":[812,40]},"tomorrow":"…","told":true,"seconds_elsewhere":220}
{"read":"solve.day","since":"2026-12-31T00:00:00Z"} → {"since":"…","commits":41,"turns":380,"seconds":7260,"finished":[3],"goals":["first ring"],"macros":[{"name":"ring","times":6}],"marks":2,"documents":3,"unsaved":0,"tomorrow":"…"}
```
- `tiles` always has 35 in the rail's order; the window puts them in the solver's. `left` is null where it is not known, as with Jumble on.
- `next` is the first orbit of `order` that is neither finished nor put aside. Without an order it is null. Nothing else ever fills it.
- `seconds`: the running time between two switches of the orbit, without pauses. All tiles and `seconds_elsewhere` (no working orbit) together are the seconds of `solve_time`, to the second.
- The engine knows no local midnight: the window gives `since`. Seconds of a stretch that began before `since` count from there on.

**Must never happen.** An order, a next orbit, a note, a tool or a buffer that the program chose, also as a default, a hint or a sorting. Seconds that count a pause, a gap or a closed program. A plan of one solve in another one: a new solve begins with none; a practice copy takes that of its solve along and gives nothing back.
A plan edit that takes away the redo of turns, changes the state's revision or makes a preview stale. Tomorrow's line lost at an exit.

**Tests first.**
1. Without a plan: `order` is `[]`, `next` null, every note null, in a fresh solve, after a scramble and after a finished orbit.
2. The order by edits against a plain list in the test, 500 random ones; an orbit twice, 35, −1, a fixed centre: refused, and nothing of that call is kept.
3. Time: 300 random runs of start, stop, switch, gap, kill and reopen with a clock made by hand: the sum is exact, no tile is negative, a stretch over midnight is cut at `since`.
4. `next` with all orbits finished, all put aside, and a finished one in front; a tool or a set that was removed: `missing`, never another one in its place.
5. A stop at every record of an edit; two edits at one revision; an older solve without a plan opens as before and replays to the same digest.
6. No string of `plan.rs` and no name of a member says "recommended", "best", "should" or "suggest".

**Checks on Linux** (no window needed): `cd rust && cargo test --locked --offline -p c600-command -p c600-session`; the host as in R0's report, otherwise say that it was not run; `cargo fmt`, `cargo clippy -D warnings`.

**Report.** Branch and last commit; the JSON as it is now, where it differs from this brief; how the time is taken from the records and where up to how many seconds can be missing; what was not run; anything in this brief that turned out wrong.
