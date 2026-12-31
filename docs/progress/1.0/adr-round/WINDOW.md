# What the thirteen window packages share

Read this page, then your own brief (P1 to P13), and nothing else of this folder unless the brief names it. What a brief says goes before this page.

**You.** You work alone in the public repository Magic 600 Cell, in a worktree of your own. Start from `origin/claude/k2-adr-k0` (the window's skeleton, K0), merge the engine branches that your brief names, make the branch `claude/k2-adr-<package>` (`claude/k2-adr-p8`), commit in small steps and push it.
No pull request, never main, no force push. Read `AGENTS.md` first. Every path is relative to the repository. Do not search `research/`, `docs/wiki/` or `work/`. The clauses are in `docs/architecture/1.0/design/adr/ADR-D01-rev7-owner-picks.md` ("revision 7"); where an older text says otherwise, revision 7 wins.
Short paths: **M/** `tools/looklab/app/Chrome/Model/`, **U/** `tools/looklab/app/Chrome/Ui/`, **S/** `renderer/shell/project/`, **D/** `tools/looklab/data/design/`, **T/** `tools/looklab/tests/`, **H/** `renderer/bridge/host/src/`, **R/** `rust/`.

**Two halves.** The *model* is C# without Godot in `M/`, with its tests in `T/`. It needs no build of Godot and no window: `python tools/looklab/check.py`. Every brief says what of it can start at once. The *part* is the Godot control in `U/` and its adapter in `S/`; it needs K0's files below. Build and test the model first and push it on its own.

**What K0 gives.**
- `M/Parts.cs`: `IPart` (`Id`, `Title`, `Filled`, `Need`, `MayLeave`, `Shown(bool)`, `Changed`, and `Settle`, `Leave`, `Home` of `ISurfaceBody`; sizes stand only in `Parts.All`), the seats, and `Parts.All` with each part's id, name, seat, sizes and named points. `U/PartControl.cs`: `IPartControl` with its one `Body`, and `IDrawnForm`. `Title` is the words of its tab, `Filled` whether it has something to show: `false` takes no room. `global`, `local` and `band` belong to the frame and cannot be brought.
- One control for each part, made once. The window alone puts it into a seat, a tab, a drawer or the second window and takes it out. The part never asks where it stands, keeps its text, caret, place in a list and focus, and works nothing out while `Shown(false)` holds.
- `S/ShellParts.cs`: your part is one line of `Brought`. It takes the place of the frame's own part of the same id.
- `M/Needs.cs`: a part comes when it is first needed (`PartNeed`, an event of `M/SolveEvents.cs` and one line that says why) or when somebody reaches for it (`Needs.Reach`). No key, row or finder entry is refused because its part was not shown yet. A fact without an event of its own, such as the first macro saved, is told by your adapter with `Needs.Reach`; K0 is asked for a `PartNeed` that waits for that call, and until it is there such a part stands from the start.
- `S/ViewSeats.cs` is the one table of the core's panes: `Ask`, `Lay`, `Forget`. Nobody else calls `m6h_set_pane` or `m6h_clear_pane`.
- `M/StepsRow.cs`, `M/Room.cs`, `D/styles/plain/plans.json` (which part stands where).

**The look comes only from the style** (`M/PartStyle.cs`): `PartStyles.Now.Ink(part, role)`, `.Of(part)` for sizes, insets and type, `.Form(part)` with `Outline`, `Room` and `Point(name, size)`, `.Move(name)` for times, and `PartStates` for hover, pressed, chosen, focus, disabled, waiting, wrong, locked and busy. A part holds no colour, corner, margin, font size or time of its own, and does not read tokens itself: six styles follow.
Where the style has no role for a meaning, take the nearest one and name the missing one in your report. Put hit areas on the named points and do not let a form decide them. Build one plain form. Nothing moves under the pointer: a list that changes while the pointer is on it keeps its rows until the pointer leaves.

**Words.** Few words on the screen. Each control has an icon and a name of at most two words, shown as the names' setting says (`ButtonNames`, `M/RowFaces.cs`, through `ChromeIcons.Named`), and a tip with its key. The screen says lock, layer, step, shelf, goal, branch, style; never draft, direct, phase, protection, Prepare, Core or Cleanup. No text says better, best, good, recommended, next (except the solver's own Next) or safe.

**Acts.** Every act has a row of the command table where one exists, a mouse way and a key way, and the finder lists it. F7 and Shift+F7 go from seat to seat (K0 or the integrator sets them; a part only answers `GrabFocus`), the same keys do the same everywhere: Insert makes new, F2 names, Delete puts away, Space switches, `/` searches. Tab goes through a part's fields, the arrows through its items, Enter or Space acts, Esc goes one step out. Every row that changes something needs the solver's `UserEvent`; a program, a timer or a redraw never sends one.

**What is sent.** An argument that may be left out is left out and never sent as null. A refused row changes nothing in the engine, except where a brief says so; the part keeps what the solver typed and shows the sentence that `RowWords.Plain` (`M/Receipts.cs`) gives, never a code. An answer is taken only for the opening, the revision and the digest it was asked at; an older one is dropped. While `pending` is not empty the part says "not known yet" and asks again; it never shows an empty list in its place. `null` that is not pending is "not given".
**Two histories.** Commits: `session.undo`, `session.redo`. Changes of steps, macros, sockets, sets, blocks and roles: `desk.undo`, `desk.redo` (Ctrl+Alt+Z and Y), read with `SolveReadings.Desk()`. A part whose changes stand in the second one has a "Back" button that names the newest change (P1 writes it once: `U/DeskBack.cs`).

**A loose step.** The dial, the grips, the ring, the radial and the keys hand a turn to one place and never commit it. P1's first commit is that interface, `M/StepsHost.cs`; everybody else tests against a recording one.
```csharp
public interface IStepsHost
{
    StepsRow Row { get; }
    event Action? Changed;
    string? Put(RowStep turn, UserEvent asked);    // a loose step, or yes to the one that stands; null, or why not
    string? Lead(RowStep turn, UserEvent asked);   // the same from a drag that was let go: never a yes
    string? Add(RowStep macro, UserEvent asked);   // a macro at the end of the row
}
```
The `Word` of a turn is `TurnRing.Argument(cap, item)`: the cap from 0, a blank and the item of the pinned menu, 1 to 59 (1 to 11 with Jumble off).

**Files.** Edit only what your brief gives you. These are shared and closed: `S/Shell*.cs` that no brief names, `U/Chrome*.cs`, `U/Frame*.cs`, `M/Frame*.cs`, `M/SolveEvents.cs`, `M/ViewPanes.cs`, `S/ViewSeats.cs`, `D/keymap.json`, `D/command-*.json`, `D/screen-words.json`, `D/plans.json`, `M/Instead.cs`, `H/lib.rs` and the C interface, the command table, `T/Program.cs`, `renderer/shell/solve-state.json`, the language inventory and the fingerprints.
**What you need in them goes into one last commit of its own**, called "Lines for shared files": your line in `Brought` and in `ShellAdapters.All`, keys, words, closed rows of `M/Instead.cs`, your line in `T/Program.cs`, your members in `solve-state.json`. Keep it small and rebuild it when the base moves; the integrator joins it by hand and may do it otherwise. Everything else must build without that commit.

**A draft model** that a brief names was written by another model from an older text. The integrator hands you the file and its read. It is a draft to be read, not to be trusted: the brief and the engine's own test files win, and its tests are only a start. Take from it what is right and leave the rest out.

**The old way goes away.** When your part stands, delete the control, the texts and the tests that it replaces, unless sample mode (`M/Solving.cs`, `SampleMount.cs`) still uses them; then say so. Nothing new is built for sample mode. The rows keep their ids.

**Tests.** `T/Adr<package>Tests.cs`, a part of `Program` with one method that gives names and actions, as `T/K2SkeletonTests.cs` does. Write the tests of your brief first. A test uses an answer recorded from the engine's own tests, never one that you made up; where the engine half is not pushed, use the form in its brief and mark the test. Then `python tools/looklab/check.py --godot` (all tests of the window, no window opens).
A real window is opened only by the integrator or after asking, one at a time, never on somebody's own solve. Until then nothing is said to work in the window.

**Safety.** Fresh test data only. No private path, name or log in a file, a commit or a report. No new package, font or tool.

**Report.** Branch and last commit; what stands and what does not; the tests and their result; the commit with the lines for shared files; each place where the brief was wrong or did not decide, with what you did; what only the window can show; roles that the style lacks. At most 40 lines.
