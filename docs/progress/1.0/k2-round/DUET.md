# The queue for a builder in the cloud

For Claude working on a Linux machine of its own, without this project's Windows PC, its graphics card or its window. The integrator (Claude Opus, on the PC) keeps this page, takes what is finished into `claude/k2-round`, tries it in the real window and merges it into `main`. Fetch this page again before each piece: it may have changed.

## Set up once

- Clone the repository, branch `claude/k2-round`. Rust 1.100.1, .NET SDK 8 or newer (the projects are `net8.0`), Python 3.12 or newer with NumPy. What cannot be installed: say so in the status and take the pieces that do not need it.
- Window tests without a window, about three minutes: `dotnet build tools/looklab/tests/LookLab.Tests.csproj`, then the built `LookLab.Tests.dll` with the checkout's path and, for a part of them, beginnings of names (`AdrP3,K2Names`). Run all once before you change anything and write down what is red on Linux: that is your base.
- Rust: `cargo test --locked -p <crate>` in `rust/`, or `--manifest-path renderer/bridge/Cargo.toml -p c600-shell-host --test <file>` for the host. Tests behind `OS == windows` do not run here: name them.
- Drafts for five pieces: branch `claude/k2-drafts`, for example `git show origin/claude/k2-drafts:P3.patch > P3.patch`. They were written against older states and never joined, and may be wrong: take them in by `git apply --3way` or by hand, read them, and test them as your own code. A package that says `private:` beside one of these five means this file. Never merge that branch.

## How to work

1. Read `AGENTS.md`, [README.md](README.md) ("Rules for every piece") and the piece's package: "Stands already", your numbers, "Must never happen", "Meets others". Paths such as `M/`, `U/`, `S/` are explained at the head of each package. A package that names a private note: go on without it and say what is missing.
2. One piece, one branch `duet/<piece>` from the newest `claude/k2-round`, one fresh task of yours. Up to four pieces at a time, never two that write the same file.
3. Tests for what must never happen first, 5 to 15 for a piece, each seen red once. Then the code. Commit when a part is whole, with what ran and what did not.
4. Then a fresh task that wrote none of it reads the piece: lost work, a wrong result, a crash, a crossed human-solve boundary, a test made weaker. The author repairs; the reader looks at the repairs once more.
5. What was read goes into `duet/joined` (a branch from `claude/k2-round`, which you merge in again at the start of each day). There all window tests and the tests of the changed crates run, and `python tools/ci/renew.py`. Lists that two pieces extend (`renderer/shell/solve-state.json`, `tools/looklab/tests/Program.cs`, `data/design/keymap.json`, `tests/kn5.rs`) keep both sides.
6. `duet/joined` has one file of yours, `docs/progress/1.0/k2-round/DUET-STATUS.md`: for each piece its branch, commit, numbers done and not done, what ran, what did not, who read it, what the window still needs. Keep it true after each step, so that a new conversation can go on from it.
7. Then the next piece, without asking. A piece that is stuck after three real tries: write down why, leave it, take the next.

## Never

- The program chooses, ranks, filters or proposes a solving macro or a value for one, or acts without the solver's press.
- A change of `assets/`, cuts, IDs, seeds, frames, the format of a save, or what counts as solved.
- A look decided by you: no colour, size, corner or time of your own. Controls take them from `PartStyles`; what has no number in a package stays as `plain` has it.
- A push to `main`, `claude/k2-round` or any branch that does not begin with `duet/`; a pull request, a comment, an issue; a force push.
- "Works in the window" or "fast": you cannot see it. Say what was tested.
- Writing in what the PC builds at the same time: `P2`, `S7`, `GRAPHITE*`, `PAPER*`, `P8`, and the signs in `tools/design/signs/`; `Ui/Style/`, `Model/Style/`, `Model/PreviewPair.cs`, `Model/HeldPiece.cs`, `Ui/BeforeAfter.cs`, `Ui/CommitPart.cs`, `Ui/PolicyLine.cs`, `ShellChrome.cs` beyond the one line that a piece needs.

## The queue

In this order. "Model" means the classes without Godot and their tests; the control is then built from them.

| Piece | Numbers | From |
| --- | --- | --- |
| `p6-last-buffer` | P6.26, the engine of the last buffer; recorded answers of `work/experiments/magic600-04/endgame_library.py` as the fixture | [P6](P6.md) |
| `small-engine` | P3.27; P7.12 (test first, perhaps nothing to do); P7.43 | [P3](P3.md), [P7](P7.md) |
| `p3-tree` | P3.1 to P3.3, then the model halves of P3.10 to P3.12 and P3.26 | P3, draft `P3.patch` |
| `p7-notebook` | P7.13, P7.15, then P7.14, P7.26, P7.28 to P7.30 | P7, draft `P7.patch` |
| `p4-plan` | P4.1 to P4.3, P4.19 | [P4](P4.md) |
| `p6-desk` | P6.1, P6.2, the model halves of P6.11 to P6.13 and P6.19 to P6.21 | P6 |
| `p6-compare` | the engine halves of P6.22 to P6.25 | P6 |
| `p11-kept` | the kept models compile, their tests are seen red; P11.14; the models of P11.15 to P11.18 | [P11](P11.md), draft `P11.patch` |
| `w12-host` | the host halves of W12.7 and W12.25; W12.1 to W12.3 as far as no window is needed | [W12](W12.md) |
| `w3-marks` | W3.1 to W3.6 | [W3](W3.md), draft `k2-left.patch` |
| `w4-copy` | W4.4 to W4.7, then W4.1 to W4.3 and W4.13 | [W4](W4.md) |
| `w5-facts` | W5.1 to W5.8 | [W5](W5.md) |
| `p10-pane` | P10.1 to P10.6 and P10.14, then the model of the rings P10.21 to P10.23 | [P10](P10.md) |
| `p12-model` | P12.4, P12.6 to P12.8, P12.10 | [P12](P12.md) |
| `p13-model` | P13.2, P13.5 to P13.7 | [P13](P13.md) |
| `w6-w7` | W6.1 to W6.10 and W7.1 to W7.9, as far as no window is needed | [W6](W6.md), [W7](W7.md), draft `w2-window.patch` |
| `w8-pictures` | W8.1 to W8.6, then the model of the replay | [W8](W8.md) |
| `w9-lessons` | W9.1 to W9.3, the host halves of W9.14 and W9.22 with their tests | [W9](W9.md) |
| `ll` | LL.1 to LL.14, in the three pieces of the package; last, since it deletes much | [LL](LL.md) |

After the queue: the controls of P3, P4, P6 and P9 in `plain`, piece by piece as their packages cut them, compiled against Godot.NET.Sdk. If Godot 4.7.2 (.NET) runs there under a virtual screen, look at your own pictures of the bench before you call one done.
