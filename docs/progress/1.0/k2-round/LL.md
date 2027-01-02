# LL. The old pages of the lab and their tests go

The pages LL3 to LL8 of the Look Lab (swipe and compare, greybox, palette and cost, linked greyboxes, the G1 catalogue, the G2 shot) chose forms that are chosen long since. They go together with their tests; the program's own surfaces and the folder's name stay.

Needs: nothing | Before: nothing waits for it | Size: M | Pieces: 3

Order of the owner, 1 January 2027: pages and tests go in this round, in one clean-up; the surfaces of the program and the name `tools/looklab` stay as they are. Paths here begin at `tools/looklab/`.

## Stands already

- The program is built from `app/Chrome`, `data/design`, `data/samples`, `data/learn`, a few files of `app/Live` (`LIVE_FILES` in `renderer/shell/build_shell.py`) and `core`. None of them names a page LL3 to LL8.
- **But the live lab does.** `app/Live` runs on `app/LabApp.cs`, which attaches `LL3.ModeControls`, `LL4.GreyboxControls`, `LL5.LabControls` and `LL6.LinkedViews`; `LabFrame.cs`, `LabInspect.cs`, `LiveSession.cs`, `Sweep.cs` and `K2SightUi.cs:118` use `app.Linked`, `app.Greybox` and `LL4.GreyboxCanvas`. The checks `a5-live`, `a5-sweep`, `d03-ui` and the `k2-*` lanes stand on it and stay. So these ties are cut first.
- Most tests named LL6 and LL7 hold `core` files that the program uses (views, turns, Hopf rings, framing, colouring). They are kept under other names.

## To build

**Cut the ties**
- **LL.1** The Local view beside Global, with its stage, its shape and its choice by Ctrl+F7, moves out of `LL6/LinkedViews.cs` into `app/Live/LabViews.cs`, without layouts, command table and the preview of colour vision. `LabApp.Linked` keeps its name and the members that `app/Live` reads: `Local`, `LocalStage`, `LocalChoice`, `LocalChoices`, `Shape`, `FocusCells`.
- **LL.2** `LabApp.cs` no longer attaches the mode controls, the greybox and the lab controls; its panel keeps the parameters and the status. `LabFrame` has no pane "Greybox" and no button for it; `Sweep.cs`, `LiveSession.cs:255` and `K2SightUi.cs:118` lose those names.
- **LL.3** `lane_a5.py`: the new numbers of `parts=` and `checks=`; `LiveSession.cs:190` reloads another data file than `data/layouts/split-views.json`. Each fault in `FAULTS` still fails for its own reason.

**Take out the pages**
- **LL.4** Folders `app/LL3` (6 files), `app/LL4` (5), `app/LL5` (11), `app/LL6` (2), `app/LL7` (2), `app/LL8` (5): 31 files, about 2,830 lines.
- **LL.5** `app/Entry.cs`: the modes `stills`, `shot`, `ll8-capture` (lines 23, 67 to 69) and the calls in lines 42 to 47. Mode names that end up nowhere answer "unknown mode" as others do.
- **LL.6** `lane_ll3.py` to `lane_ll8.py`; in `check.py` lines 466 to 471, 484 to 486 and 491, the arguments `--stills` and `--shot` with what only they use (`stills_report`, `stems`), and their words in the help and in the head of the file.
- **LL.7** `core/Shot.cs`, and from `core/Layouts.cs` the classes `CommandCatalogue`, `LayoutSpec`, `FlowScript`, `FlowMetrics`, `CostTable`, after a search that nothing in `app/Chrome`, `app/Live`, `renderer/shell` or the kept tests names them.
- **LL.8** Data: `data/flows` (6 files), `data/layouts` (4), `data/shots/g2.json`, `data/cost.json` with its line in `data/make_defaults.py`, `presets/g1-*.json` (7). `presets/default.json`, `data/parameters.json`, `opening.json`, `local-view*.json`, `samples`, `learn`, `design` and all of `fixtures` stay.

**Take out the tests, and keep what guards the program**
- **LL.9** Away: `tests/LL3Tests.cs`, `LL4FlowTests.cs`, `LL8Tests.cs`, `ll3_capture_test.py`, `ll4_harness_test.py` to `ll8_harness_test.py`; of `LL5Tests.cs` all but `LL5HarnessTests`; of `LL6Tests.cs` `LL6Arrangement`; of `LL7Tests.cs` `LL7G1Presets`; of `LayoutTests.cs` the tests of flows, costs and layouts (`FlowDefaults`, `FlowRefusals`, `FlowTiny`, `CostDefaults`, `CostRefusals`, `PairedLayoutRefusals`); their lines in `tests/Program.cs` (50 to 54, 64 to 68, 166 to 203) and the links in `LookLab.Tests.csproj` 12 to 21.
- **LL.10** Kept under new names, with no change of what they check: `LL5HarnessTests` as `HarnessTests.cs`; the rest of `LL6Tests.cs` as `LocalShapeTests.cs`; the rest of `LL7Tests.cs` as `GlobalLayoutTests.cs`. A test whose subject is a shader or a class of a removed page goes with the page; one list in the pull request names each of these and why.
- **LL.11** `tests/harness_test.py` (the lists near lines 427 and 430) names the lanes that are left. `check.py --godot` and `tests/test_ci_headless.py` still agree with `windows-headless.yml`.

**Words**
- **LL.12** `tools/looklab/README.md`: the sections from "Layouts" to "Costs" (416 to 508), LL3, LL4, LL5, LL6, the G1 catalogue and the G2 shot (576 to 939) become one paragraph that names the last commit that had them; the sections on the Hopf rings and the framing stay where they describe `core`. `rust/README.md` (near 4712), the comments in `app/LookViewport.cs:55` and `app/shaders/cells.gdshader:39`.
- **LL.13** The shader's branch for the preview of colour vision goes only if the picture of the kept lanes stays the same byte for byte; otherwise it stays with its comment.
- **LL.14** For the integrator at the next exit: one line in the wiki that the seven structure modes and the four greybox layouts of `owner-decisions-2026-10-22-g1.md` are no longer kept as running pages, and where they can be found in the history.

## Must never happen

1. A file of the program changes its bytes: `build_shell.py` stages the same files with the same digests before and after, except `core`, whose kept classes are unchanged.
2. A test that guards `core`, `app/Chrome` or the harness disappears without its name in the list of LL.10.
3. A check says "pass" with nothing run: the numbers of tests and lanes are written down before and after, and the difference is the list.
4. Documents that quote a page as evidence (`docs/progress`, `docs/wiki`, the renderer's freeze) are edited.

Tests first: the digest list of the staged shell before the change, kept as the comparison; the list of test names before.

## Meets others

- It may run at any time, but alone in `check.py`, `tests/Program.cs`, `LookLab.Tests.csproj`, `app/LabApp.cs` and `app/Live/LabFrame.cs`; window packages add tests in files of their own. Start it when no branch waits with changes in `app/Live`.
- The styles (GRAPHITE, PAPER) use `app/Live` for their pictures: piece 1 before their lanes are written, or after they are joined, not between.

## Done when

`python tools/looklab/check.py --godot` passes, and on the owner's machine `--godot-gpu`; a search for `LL3` to `LL8` in `tools/`, `tests/`, `renderer/` and `.github/` finds only the README's paragraph; the staged shell has the digests of before; `tests/test_renderer_shell.py`, `tests/test_d02_drawing.py`, `tests/test_d03_a.py` and `tests/test_ci_headless.py` pass. The number of tests before (about 1,949) and after, and the time of the lane in CI, stand in the pull request.

## Cut into pieces

1. The ties: LL.1, LL.2, LL.3.
2. Pages, lanes and their tests together: LL.4, LL.5, LL.6, LL.9, LL.10, LL.11 (mostly deletions, so more lines than usual).
3. Core, data and words: LL.7, LL.8, LL.12, LL.13, LL.14.

## Not here

- Renaming the folder, moving `app/Chrome`, the Taste Lab (`tools/tastelab`): the owner keeps them.
- The program's own preview of colour vision, if one is ever wanted, is a matter of the styles.
- An earlier private note says that nothing in `app/Live` uses the pages. The code says otherwise (above), so the ties are a piece of their own.
