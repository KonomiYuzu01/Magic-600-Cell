# P3-H. The solve as a tree: goals, branches, marked stretches, and the log that keeps them

You work alone in the public repository Magic 600 Cell. Start from `origin/claude/k2-adr-r0` (it stands on `origin/claude/k2-b`), make the branch `claude/k2-adr-p3h`, commit in small steps and push it. No pull request, never main.
Read `AGENTS.md` first (rules). Every path below is relative to the repository; C/ is `rust/c600-command/src/`, H/ is `renderer/bridge/host/src/`. Line numbers are those of `origin/claude/k2-b` before R0; look for the name. Do not search `research/`, `docs/wiki/` or `work/`.

**Goal.** The engine has kept all lines of a solve from the start, but the solver cannot name them or go to them. You build what the time line and the full list need: goals, branches, stretches, one reading of the tree, and their place in the log.

**Clauses (revision 7).** ADR-D01.15: "Rows are gathered under the goal that the solver named; steps without a goal stand under 'no goal'. A step belongs to one goal at most. A finished goal folds to one row … and can be undone as a whole, which is one act of the solver and as many ordinary steps back as it holds."
ADR-D01.16: "A solve is a tree. The solver may open a branch at any step, name it, go to it, take it over as the line that stands, or drop it. Turning after steps back opens a branch by itself, and the steps of the old line stay on it. A dropped branch is hidden and never deleted … Going to a branch … says first how many
steps back and forward the way is, asks once, and is checked against the closed layers. The turns of the line that stands count. The record says beside them how many turns were tried on other lines. … Nothing is rewritten in place."
ADR-D01.2: "A recording is a marked stretch of the move history": two ends that can be moved, a name asked for at the end, commits only.

**What is there.** The move tree `nodes`, `head` (C/`layer.rs:1155`); the way between two nodes `way` (C/`layer/earlier.rs:136`) and `replay_to` (`:103`); a return to a mark as one new commit (`return_to_mark`, C/`layer/marks.rs:194`, `way_to` `:231`); pages of the history with their reading number
(C/`layer/history.rs:262`, `:219`), where `branch` is "unavailable" (`:20`, `:421`, `:508`); steps back as one gesture `rollback_press` (C/`layer.rs:5135`); recordings C/`recording.rs:52`, `convert` `:709`. The older store shows how a change of line behaves: `rust/c600-session/tests/branches.rs` (`Row::SwitchLine`: a commit row with a token,
undone like any commit). What counts as commits and turns of a solve: C/`layer/solve_record.rs:211`. R0 made C/`layer/branches.rs` (`branch/`), C/`layer/goals.rs` (`goal/`), H/`readings/{goals,tree}.rs`, all empty.

**Files you own.** Those four, C/`recording.rs`, `rust/c600-log/src/log.rs` and `record.rs`, `session_log` in `rust/c600-session/src/documents.rs:955` (another package works in that file: touch this function only), new `rust/c600-command/tests/{goals,branches}.rs`; in C/`layer/history.rs` the lines on `branch`.

**Do it in four pushes.**
1. **Goals.** Record `goal/<n>`: `{"name","done","from","to"}`, `from` the action after which it began, `to` null while it is open. One goal is open at a time; beginning another ends it. A step belongs to the goal that was open when it was made, on whatever branch. `done` is the solver's text of a test; nothing here runs it.
2. **Branches.** A branch is a line of the tree, named by its last step: `branch/<n>`: `{"name","head","dropped"}`. Lines without a record are listed too, without a name. `session.branch.select` and `.open` move the head through one durable commit of their own kind that counts no turns; the undo of it goes back to where the solver stood.
   Both ask the judge of the locks through the function that a return uses today (`locked_on`, C/`layer/marks.rs:257`); package P5-H replaces its inside. `.take` makes a branch the line that stands, `.drop` hides it; the line that one stands on cannot be dropped.
3. **Stretches.** `recording.start` and `.stop` mark ends; moving an end is a new version of the record `{"name","branch","first","last"}`. `convert` and playback read the steps from the tree. Recordings of the older form stay readable, playable and convertible to the same bytes.
4. **The log.** The record is `c600-log-draft`, version 1. It has extensions (`log.rs:55`, `:383`): one with `required: false` is kept unread by an older build, one with `required: true` makes it refuse the log (`:768`). So there is no version 2. Goals, names and states of branches, stretches and the plan of the orbits go
   into extensions that are not required, each only if the solve has any. A closed layer of places or pieces goes into a required one: a build that ignored it would open the solve unlocked. A solve that uses none of this gives the same bytes as before. An import takes them over; a damaged one is a problem of the step `format`.

**What the window asks.** `{"read":"solve.tree","from":null,"limit":500}` →
```json
{"lines":[{"line":1,"branch":{"record":"branch/2","version":1},"name":"other corner","from":118,"head":164,"steps":31,"turns":212,"dropped":false,"stands":false}],
 "goals":[{"goal":{"record":"goal/3","version":2},"name":"first ring","done":null,"from":90,"to":131,"steps":28,"turns":140,"line":0}],
 "stretches":[{"name":"cycle a","line":0,"first":120,"last":126,"turns":36}],"stands":{"line":0,"step":187},"next":null}
```
`{"read":"solve.goals"}` gives the goals alone. `{"read":"solve.tree","way":164}` gives `{"back":22,"forward":31,"turns":245,"held":[],"possible":true,"why":null}` and changes nothing.

**Must never happen.** A step that no line holds any more. Two lines that stand. A history that was rewritten: numbers, digests and older records stay. A goal's undo that stops in the middle without saying where, or that a closed layer lets through in part unseen. A switch of branch that counts turns. A dropped branch missing from a log.

**Tests first.** (1) 500 random acts (turn, back, forward, open, select, take, drop, goal) against a plain model in the test: lines, heads, counts, digests. (2) A stop at every record of each act, `rust/c600-session/tests/crash.rs:51` as the pattern. (3) Old journals and logs: the same digests and bytes. (4) A log out and in: the same tree, names and goals.
(5) A way over a crossing (Jumble on or off) and one above 3,000,000 turns is refused with the reason. (6) 20,000 steps on 200 lines: a page of the tree within 50 ms in release; name what you measured.

**Checks on Linux** (no window needed): `cd rust && cargo test --locked --offline -p c600-command -p c600-session -p c600-log`; the host as in R0's report, otherwise say that it was not run; `cargo fmt`, `cargo clippy -D warnings`.

**Report.** Branch and commit after each push; names and form of the extensions; the kind of the new transaction; what a solve with Jumble on still cannot put into a log (today it converts to none); anything in this brief that turned out wrong.
