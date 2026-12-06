# ADR-D03 A1: the gap list

Status: A1 of [the ADR-D03 plan](adr-d03-plan.md), 6 December 2026. A list, not a decision: it accepts nothing,
freezes nothing and reopens no frozen item or owner decision. It compares what ADR-D01 (revisions 3a to 6, frozen at
A7), ADR-D02's hand-overs and the owner decisions require of the full UI/UX with what the product shell carries now
(branch head `8215ffa8`). It is public because its inputs are public.

Evidence kind: source reading only, in a Linux cloud session. No product window ran. "Real" and "sample" below mean
that the code path exists in the shell; they are not Windows, DirectX, input or human evidence.

## How to read a row

- **ID:** `D03-<group>-<nn>`. Groups: P preview, commit, history and core rules; F frame and layouts; C canvas; S
  solving surface; E editor, documents and diagnostics; L learning, help and input; V values, look, motion and sound;
  T the solve test; G general.
- **Source:** the requirement's clause. D01 = `docs/architecture/1.0/design/adr/ADR-D01-design-system.md`; R4, R5, R6 =
  `ADR-D01-rev4-solving-surface.md`, `ADR-D01-rev5-documents.md`, `ADR-D01-rev6-a6-fixes.md` in the same folder. A
  later revision wins over an earlier one.
- **State:** `real` (in the product shell on the shell's own session data); `sample` (in the shell in sample mode,
  `launch.py --sample`, through `SampleMount`); `partial` (some parts; the gap names the rest); `looklab-only`;
  `none` (built nowhere); `broken`; `k2-row` (present, waiting for a row that K2 wires; nothing more for D03 on sample
  data); `value` (a look for freeze rounds 3 and 4).
- **Evidence:** where the state was read. Prefixes: `shell/` = `renderer/shell/project/`; `Chrome/` =
  `tools/looklab/app/Chrome/`; `Live/` = `tools/looklab/app/Live/`; `design/` = `tools/looklab/data/design/`.
- **Gap:** what ADR-D03 must close on sample data, or "none", "K2" or "art line".
- **Taste:** `yes` when closing the gap needs the owner's taste or a default the frozen text leaves open; such rows go
  through A2 and A3 to A4.
- **Size:** S under 2 agent hours, M 2 to 8, L over 8; "–" for none.
- **Next:** `A2+T<n>` (precedents, then A3 topic n), `T<n>` (A3 topic only), `build` (port or build to a frozen form,
  no design question), `K2`, `art` (rounds 3 and 4) or `owner`.

The A3 topics are T1 frame and layouts, T2 canvas, T3 solving surface, T4 documents, editor and diagnostics, T5
learning and input (plan, section 5).

## What the shell already carries

D02's build carried ADR-D01 revision 6 as its base (owner, 26 November 2026,
[decision](../../wiki/decisions/owner-decisions-2026-11-26-adr-d02-build.md), section 14). In frame mode the shell
mounts the shared chrome (`Chrome/`): the frame with top bar and three docks, the locked Global and Local pair, the
History dock on the session, Appearance, Tuning, Cards, the palette over the 216-row command table plus D02's rows,
the key map, help cards, radial menus, the context menu, the commit bar, the Timer and Session cells and D02's Jumble
and research surfaces (`shell/ShellChrome.cs:123-300`). In sample mode `SampleMount` (`Live/SampleMount.cs`) adds the
relationship strip and orbit rail, the draft line, the Library, the inspector strip and panel, Problems, Console and
Tasks, the editor, the Scripts dock and script panel slots, the pick-layer keys and the panel states; outside sample
mode those panes read "not in this build yet" (`shell/ShellChrome.cs:28-40`). Document tabs are sample-only
(`shell/D02/ShellDocuments.cs:13`). So most of D03's gap is finishing, connecting and placing, not building from
nothing; the rows below say which.

## P: preview, commit, history and core rules

| ID | Requirement | Source | State | Evidence | Gap | Taste | Size | Next |
|---|---|---|---|---|---|---|---|---|
| D03-P-01 | Framework rules plus one default set held as data (D01.1) | D01:68 | real | `shell/ShellChrome.cs:104-123` | none | no | – | – |
| D03-P-02 | Scripts reach the design system by entry points, views and data files; each change is a layout-history step (D01.2) | D01:73 | sample | `Live/LabScripts.cs:46-47,246`; `Live/LabDemo.cs:70` | Commands that load theme, keymap and layout files in frame mode; recordings are K2's | no | M | build |
| D03-P-03 | Commit only by the solver's own key-down or pointer on a host control (D01.4) | D01:87 | real | `shell/D02/ShellPreview.cs:299-301`; `Chrome/Model/RepairPreview.cs:168-174` | none | no | – | – |
| D03-P-04 | Every commit rechecks revision, full-state hash and protected orbits and stops at the preview on failure (D01.4) | D01:90 | real (repair) | `Chrome/Model/RepairPreview.cs:178-179`; `Chrome/Model/Session.cs:139-150` | Other preview sources wait for K2's commit rows | no | – | K2 |
| D03-P-05 | Main views show the committed state; a preview only as a pending marker (D01.4) | D01:92 | real | `shell/D02/ShellPreview.cs` (pending chip); `Live/SampleMount.cs:252` | none | no | – | – |
| D03-P-06 | Provenance mark by author class; one key opens the source (D01.4, R4) | D01:94; R4:34 | partial | `Chrome/Model/Scripts.cs:214-228`; `Chrome/Ui/ScriptPanels.cs:619-658` | No single open-source key; the preview overlay uses the old plain script frame | no | S | build |
| D03-P-07 | High contrast and a keyboard-only path to every command, never switched off (D01.4, D01.35) | D01:95; D01:266 | partial | `Chrome/Ui/AppearancePanel.cs:80-82`; `Chrome/Ui/ChromeFrame.cs:23` | No row or key for high contrast; many chrome buttons cannot take focus; a keyboard-only audit | no | M | build |
| D03-P-08 | No built-in ranking, suggestion or fix from puzzle state (D01.4) | D01:96 | real | `Chrome/Model/Commands.cs:221-222` | none | no | – | – |
| D03-P-09 | State and encoding roles mean the same in every theme (D01.4, R4) | D01:98; R4:35 | value | `design/status-patterns.json` | art line | yes | – | art |
| D03-P-10 | Protection conflicts and complete-operation effects break through focus, dim and hide (D01.4) | D01:101 | partial | `shell/D02/ShellStatus.cs` | See D03-C-13 and D03-S-07 | no | – | build |
| D03-P-11 | Tokens by name only, lint-checked (D01.5) | D01:104 | partial | `Chrome/Model/Tokens.cs:359` | The lint covers `Chrome/Ui` only; extend it to the shell's own C# | no | S | build |
| D03-P-12 | Empty, loading, error, stale and busy states for every view and panel; no modal dialogs (D01.6) | D01:107 | sample | `Live/SampleMount.cs:58-62,204-210`; `shell/ShellChrome.cs:141` | Real conditions drive panel states; no loading state found; the designed words per state | yes | M | A2+T1 |
| D03-P-13 | No fixed-width text slot; shortened labels show full text on hover and in the status line (D01.7) | D01:109 | partial | `Chrome/Ui/ChromeFrame.cs:17-18` | Full text in the status line on hover | no | S | build |
| D03-P-14 | One pending preview; sources: typed twists, own macros, programs, Library macros, built-in tools (D01.8, R4) | D01:115; R4:36 | partial | `Chrome/Model/SampleCheck.cs:116-126`; `shell/D02/ShellPreview.cs` | Library macro and program previews in frame mode on sample data; live previews are Jumble repairs only | no | M | build |
| D03-P-15 | Built-in transforms of R4: inverse, power, concatenation, commutator, conjugate, transport, marked part; quick fixes follow them (D01.8, D01.28) | R4:36; D01:228 | partial | `Chrome/Model/Editor.cs:16,28-33,134-142` | Still revision 3a's list; add power, concatenation, commutator, transport and marked part | no | M | build |
| D03-P-16 | Research output refused at a solving preview anywhere in the provenance chain (R6 J-8) | R6:59 | partial | `Chrome/Model/Boundary.cs:41-46` | Checks only the word's own origin; check the whole chain | no | S | build |
| D03-P-17 | A replaced preview gets a new id and mark; the commit key is ignored while it settles (D01.9) | D01:122 | real | `Chrome/Model/Session.cs:51,94-96,131`; `shell/D02/ShellPreview.cs:373-374` | none | no | – | – |
| D03-P-18 | Release numbers on every preview, check and tool job; late results discarded (R6 J-4, N-1) | R6:44; R6:116 | partial | `Chrome/Model/ToolSlots.cs:54,190-214`; `Chrome/Model/Session.cs:49-185` | The preview model has no release number | no | M | build |
| D03-P-19 | The preview view: collateral, witness, per-orbit and protection effects, scrub, stepping (D01.10) | D01:127 | real (repair) | `shell/D02/ShellPreview.cs`; `Chrome/Ui/SessionPanels.cs:322-379` | none for repairs; base-puzzle previews on sample data with D03-P-14 | no | – | build |
| D03-P-20 | Rows `preview.side.*` and `session.branch.replay` (R6 Q5) | R6:65-70 | sample | `design/command-rows-draft.json`; `shell/D02/ShellPreview.cs:18,88-96` | Draft rows; a row request to the integrator for the command table | no | S | build |
| D03-P-21 | Slim commit bar: statement, source, count, status, scrub, inline parameters; Promote (D01.11) | D01:133 | partial | `Chrome/Ui/SessionPanels.cs:72-76,181-197`; `shell/ShellChrome.cs:488-494` | Promote sends `macro.save`, which no handler takes; inline parameters in sample mode only | no | S | build |
| D03-P-22 | Commit a prefix up to the scrub point, rechecked as its own preview (D01.12) | D01:139 | sample | `Chrome/Model/Session.cs:165-185` | In frame mode on sample previews | no | S | build |
| D03-P-23 | Repairs commit whole, with the reason on the bar (R6 J-6) | R6:97-100 | real | `Chrome/Model/Session.cs:100-101,136-141`; `shell/D02/ShellPreview.cs:65,311` | Verify the two-twist repair is whole-only too | no | S | build |
| D03-P-24 | One-key preview-and-commit for the solver's own macros and twists only (D01.12) | D01:139 | none | none found in `shell/`, `Chrome/`, `Live/`, `design/` | The binding and its refusal for scripts and recordings | no | M | build |
| D03-P-25 | Direct twists by grips; ghost while a modifier is held; a click or drag-release commits one twist (D01.13) | D01:143; R4:38 | partial | `shell/D02/ShellGrip.cs:176-185`; `Live/LabDemo.cs:177` | A plain click is a pick and Ctrl+click twists; no drag-release commit (conflict 7) | yes | M | A2+T3 |
| D03-P-26 | Move and layout histories with their own keys, never mixed, surviving restarts (D01.14) | D01:150 | partial | `shell/ShellChrome.cs:136-138,466-473` | Restart survival is K2's session store | no | – | K2 |
| D03-P-27 | History dock: .6cs headers, rollback cursor, Roll to here, partial undo, copy, save as macro, replay, completions, signatures (D01.15, R4) | D01:159; R4:39 | broken | `Chrome/Ui/SessionPanels.cs:456-591`; `shell/ShellChrome.cs:495-505` | Real dock buttons other than completion answer "not in this build yet"; copy as .6cs, save as macro and replay are missing everywhere | no | M | build |
| D03-P-28 | Abandoned redo kept as a branch; replay as a preview; select with a confirm gate (D01.16, R6) | D01:166; R6:65-70 | sample | `Live/LabDemo.cs:102,222-246`; `Chrome/Ui/SessionPanels.cs:513-522` | Real branches are K2's; the sample History's undo may reach the real session (`Live/SampleMount.cs:26,213`), to verify | no | S | build |
| D03-P-29 | One registry; every surface action resolves through it, no widget-only actions (D01.17, R6) | D01:173; R6:65-70 | partial | `shell/ShellChrome.cs:179,257-268` | Promote and the History buttons are widget actions without row handlers | no | S | build |
| D03-P-30 | Inspector tier 1 strip and tier 2 panel: Selection facts, View with scope, Preview parameters (D01.22, R4, R6) | D01:196; R4:41; R6:86 | sample | `Live/SampleInspect.cs:58-75`; `Live/SampleMount.cs:42-48,143-151` | Placeholder outside sample mode; facts from real picks and the orbit catalogue from a rail cell unverified | no | M | build |
| D03-P-31 | Numeric fields: drag, ladder, typed value, `=` binding, provenance, label reset (D01.23) | D01:201 | sample | `Chrome/Model/Inspect.cs:9-35,185-198`; `Chrome/Ui/InspectorPanels.cs:27-61` | `=` evaluated in the runtime is K2's | no | – | K2 |
| D03-P-32 | Capped pinned cards, one reference state, Tracked piece; floating band, hover readouts and swatch popovers as building blocks (D01.24, R4) | D01:209; R4:42 | partial | `shell/D02/ShellCards.cs:41-73`; `Chrome/Model/PinnedCards.cs:10,25,92-99` | Cards only with Jumble on; the building blocks have models and no widgets | yes | M | A2+T3 |
| D03-P-33 | Diagnostics when editing pauses; error overlay on cells; status per item (D01.25) | D01:215 | sample | `Chrome/Ui/ScriptPanels.cs:16-19,80-83,186`; `shell/D02/ShellError.cs` | In frame mode with the editor (D03-E-05) | no | S | build |
| D03-P-34 | In-place progress, the quiet status slot, Esc cancels, a commit stales queued previews (D01.26) | D01:220 | sample | `Live/SampleInspect.cs:72,92-102`; `Chrome/Model/Inspect.cs:339-348` | No runtime health in the real status slot; no panel ring | no | S | build |
| D03-P-35 | Bottom panel: Problems, Console, Tasks with badges, filters, Find Last Error, links, completion flash (D01.27) | D01:224 | partial | `Chrome/Model/Inspect.cs:269-311`; `Chrome/Ui/InspectorPanels.cs:279-357` | Console and Tasks are placeholders outside sample mode; no completion flash | no | S | build |
| D03-P-36 | Script building blocks: panels, parameters, tables, trees, charts, overlays, free views, canvas (D01.29) | D01:237 | sample | `Chrome/Ui/ScriptWidgets.cs:39-48`; `Chrome/Ui/ScriptPanels.cs:638-658` | Tables and trees unverified | no | M | build |
| D03-P-37 | Mount points, stable ids, pins, placeholders, hot reload, error list, restart, safe mode; slot states (D01.30, R4) | D01:241; R4:44 | sample | `Live/LabScripts.cs:46-47,140-141,189-247` | Restoring panel ids is K2's; the missing-script placeholder unverified | no | S | build |
| D03-P-38 | Canvas primitive with R4's scene-anchored marks, pick to line, roles, graph layout, declared basis, exact numerals (D01.31, R4) | D01:246; R4:45 | partial | `Chrome/Ui/ScriptPanels.cs:697-742`; `Live/LabScripts.cs:22-23,96` | The R4 additions are missing; the canvas pane is a placeholder outside sample mode | no | L | build |
| D03-P-39 | Packages installed from local files with digest, manifest and revocable consent (D01.32) | D01:250 | sample | `Live/LabScripts.cs:24,31,97,128-133` | none on sample data; real install K2 | no | – | K2 |
| D03-P-40 | Godot chrome themed from tokens with the D3D12 views embedded (D01.33) | D01:258 | real | `shell/ShellChrome.cs:123,174-177`; `shell/Magic600Shell.csproj:1` | none | no | – | – |
| D03-P-41 | Named UI scale steps with per-monitor fractional DPI; virtualised lists; the component gallery (D01.33) | D01:258 | partial | `shell/ShellChrome.cs:122,221-222` | DPI read once at start; no virtualised long lists; per-monitor DPI needs the owner's machine | no | M | build |
| D03-P-42 | The checks of D01's consequences: settle, live binding, append-only undo, history separation, run and commit keys, package refusal | D01:477-482 | looklab-only | `tools/looklab/tests/Program.cs:114,120,140,144,291` | Shell-side tests in `tests/test_renderer_shell.py` | no | M | build |

## F: frame and layouts

| ID | Requirement | Source | State | Evidence | Gap | Taste | Size | Next |
|---|---|---|---|---|---|---|---|---|
| D03-F-01 | One window: top bar, left, right and bottom docks, one panel each (D01.36) | D01:271 | real | `Chrome/Model/Frame.cs:66-105`; `shell/ShellChrome.cs:28-36` | none | no | – | – |
| D03-F-02 | Status line under each main view: hovered element, gesture icons, set and effective values, capped (D01.36, D01.45) | D01:271; D01:317-319 | partial | `Chrome/Model/Frame.cs:291-307`; `shell/ShellChrome.cs:683-690` | Fixed strings today; feed hover names from picks, gesture icons and set/effective values, free views included | no | M | build |
| D03-F-03 | Centre pane group: locked pair, free views and editor as peer panes with splits and tabs (D01.36) | D01:272 | partial | `Chrome/Model/Frame.cs:147-196` (model); `Chrome/Ui/ChromeFrame.cs:708,734` (splitters only) | No pane or tab drag in the UI; `Frame.Drop` is reached only from code | yes | M | A2+T1 |
| D03-F-04 | The pair cannot close or tab-hide; a refused drop shows its reason (D01.36) | D01:273-274 | real | `Chrome/Model/Frame.cs:150-153,171`; `Chrome/Ui/ChromeFrame.cs:498-501` | Reachable only from code until D03-F-03 lands | no | S | build |
| D03-F-05 | Maximise either view maximises the pair; focus mode keeps only the pair (D01.36) | D01:275 | real | `shell/ShellChrome.cs:419-423`; `Chrome/Model/Frame.cs:116-117` | none | no | – | – |
| D03-F-06 | Solve layout: Library left, History right with the inspector on demand, bottom collapsed, one-line command bar (R4 .36) | R4:46 | partial | `design/workspaces.json:5-16`; `Chrome/Ui/ScriptWidgets.cs:235`; `Live/SampleMount.cs:89` | Command bar and inspector-on-demand only in sample mode; mount them in Solve | no | S | build |
| D03-F-07 | Scripts re-tile freely within the locked-pair rule (D01.37) | D01:276-278 | sample | `Live/LabScripts.cs:342-354` | Three canned `script.layout.*` entries only; no script API for new splits or layouts | yes | M | A2+T1 |
| D03-F-08 | No floating or detached windows in 1.0 (D01.37) | D01:278 | broken | `shell/Editor/EditorPanel.cs:87,122` | The LP4 greybox editor is a free-positioned panel outside the frame; move it into the editor pane or retire it | no | S | build |
| D03-F-09 | Shipped layouts Solve, Script, Analyse, Learn (D01.38, R4 .38) | D01:279-280; R4:47 | partial | `design/workspaces.json:3-150`; `shell/ShellChrome.cs:39,209-211` | All four switch; outside sample mode Script's editor and Analyse's canvas and preview panes are placeholders; a fifth "Gallery" layout ships; data and rows still say "workspace" and "reference" | no | M | build |
| D03-F-10 | Layouts undo in the layout history and reset to their preset (D01.38) | D01:281 | real | `Chrome/Model/LayoutTracker.cs:33,77-83`; `shell/ShellChrome.cs:425-428,466-472` | none | no | – | – |
| D03-F-11 | Layouts edited from the UI, saved per user and in the session, "load session's layout" switch, export (D01.38) | D01:279-281 | none | `Chrome/Model/Frame.cs:198-237,344-376` (store and read-only presets) | Save-as, named user layouts, persistence on the sample store, the switch and an export row | yes | M | A2+T1 |
| D03-F-12 | A program prepares a layout preview; applying it is the solver's action (D01.38) | D01:282-283 | none | none found: `Chrome/Model/`, `Live/LabScripts.cs`, `shell/ShellChrome.cs` | A layout-preview object from a script and an explicit apply | yes | M | A2+T1 |
| D03-F-13 | A layout never changes capabilities; Explore (commits paused) is signalled on every view frame (D01.39) | D01:284-287 | partial | `Chrome/Model/Explore.cs:30-36`; `shell/D02/ShellExplore.cs:35`; `shell/ShellChrome.cs:698-700` | Mark drawn on Global and Local only; add it to free views (preview, documents) | no | S | build |
| D03-F-14 | Compact grid, borders before shadows, no nested cards (D01.44) | D01:310-312 | value | `design/system.json:4-11` | art line | yes | – | art |
| D03-F-15 | Labels off by default with a labels toggle (D01.44) | D01:313 | real | `Chrome/Ui/ChromeFrame.cs:167-169,569` | none | no | – | – |
| D03-F-16 | Search always covers every setting (D01.44) | D01:313 | none | `Chrome/Ui/TuningPanel.cs:258` (roles only) | One settings search over appearance, motion, keys and tuning | yes | M | A2+T1 |
| D03-F-17 | The advanced switch never hides a value that differs from its default (D01.44) | D01:313-314 | broken | `Chrome/Ui/TuningPanel.cs:306-312` | Overridden roles disappear when Advanced is off; show them | no | S | build |
| D03-F-18 | One density table; compact, default, comfortable; compact ships (D01.45) | D01:315-316 | real | `design/system.json:4-11`; `Chrome/Model/Appearance.cs:34,45` | none; values in round 3 | no | – | – |
| D03-F-19 | Tuning panel follows Windows light and dark (D01.50) | D01:344-347 | partial | `Chrome/Model/Tuning.cs:89,151,184,333,375`; `shell/ShellChrome.cs:118-120,155,415-418` | Windows theme read at start only, not followed live; the panel exists only with D02 on | no | S | build |
| D03-F-20 | Overrides flagged and resettable; "non-standard colours" mark; screenshots carry the token set (D01.51) | D01:348-352 | partial | `Chrome/Model/ColourMark.cs:14-34`; `shell/ShellChrome.cs:430-432,701-702` | Mark on Global and Local only; recordings (`shell/ShellChrome.cs:129-131`) carry no token set | no | S | build |

## C: canvas

| ID | Requirement | Source | State | Evidence | Gap | Taste | Size | Next |
|---|---|---|---|---|---|---|---|---|
| D03-C-01 | Global and Local always committed; previews are separate views; scripts shape Local per workflow (D01.40) | D01:291-293 | partial | `shell/ShellChrome.cs:682`; `shell/D02/ShellPreview.cs:164,189`; `Chrome/Model/LocalPlan.cs:25` | No script hook to shape Local per workflow | yes | M | A2+T2 |
| D03-C-02 | Selection and hover shared by both views (D01.41) | D01:294-295 | real | `shell/D02/ShellPick.cs:39`; `shell/D02/ShellStyle.cs:181` | Jumble only today (`shell/Shell.cs:625-647`); extend picks to Jumble off | no | S | build |
| D03-C-03 | Shared history cursor read by every view (D01.41) | D01:294 | none | `Chrome/Model/ViewBinding.cs` (`At` has no caller) | History-row hover and select drive free views | yes | M | A2+T2 |
| D03-C-04 | Linked 4D rotation, unlinkable; named camera links marked on both frames (D01.41) | D01:295-296 | partial | `shell/D02/ShellLocal.cs:99-124`; `Chrome/Model/ViewLink.cs:20-25` | No row or UI to unlink (`camera.link` is a row request) | no | S | build |
| D03-C-05 | Local re-frames on selection; auto-frame off per view or by script (D01.41) | D01:296-297 | partial | `shell/D02/ShellLocal.cs:97`; `Chrome/Model/LocalPlan.cs:25,51` | No row, UI or script switch | no | S | build |
| D03-C-06 | Free views carry a binding chip: committed, preview, saved reference, history position (D01.42) | D01:298-299 | partial | `Chrome/Ui/BindingChip.cs:11`; `shell/D02/ShellPreview.cs:189` | Only "preview" is used; saved-reference and history-position bindings are never made | no | S | build |
| D03-C-07 | Pin, A/B wipe, return to committed; no numbered link channels (D01.42) | D01:299-300 | none | none found: `Chrome/Ui/`, `shell/D02/ShellPreview.cs` (side by side, not a wipe) | Pin, A/B wipe and return-to-committed on free views; the wipe is in the renderer gate at full detail | yes | M | A2+T2 |
| D03-C-08 | Pick layers on single keys beside each view; one cycle key normal, dimmed, hidden (D01.46) | D01:320-321 | sample | `Live/SampleMount.cs:96-99,124-128`; `Chrome/Model/Gallery.cs:185-196` | Keys 6 to 0 and F10 exist only in sample mode; mount them in frame mode | no | S | build |
| D03-C-09 | A focus layer is a predicate with a display state and its count; 0.4 filters are layers (R4 .46) | R4:48 | partial | `Chrome/Model/Gallery.cs:203-245`; `Chrome/Model/PieceFilter.cs:9-17` | Counts on sample pose rows; the engine filter is K2's | no | – | K2 |
| D03-C-10 | Opacity per element class, orbit highlight, saved view presets (D01.46) | D01:321-322 | partial | `Chrome/Model/Gallery.cs:197-200` (no caller); `design/command-rows-d02.json:97-107` | UI and scene wiring for class opacity and orbit highlight; user-saved presets | yes | M | A2+T2 |
| D03-C-11 | Picking follows visibility; conflicts and complete-operation effects break through (D01.46, D01.4) | D01:322-324; D01:101-102 | partial | `shell/D02/ShellStyle.cs:56-63`; `shell/D02/ShellPick.cs` (no visibility check found) | Refuse picks on dimmed or hidden pieces unless the core already does; verify | no | S | build |
| D03-C-12 | Anchors in Local, markers in Global; position anchors stay, piece anchors follow (R4 .62) | R4:14; R4:87 | sample | `Live/SampleMount.cs:163-192`; `shell/Shell.cs:223-232` | Global anchors are null under the Hopf chart (`shell/Shell.cs:228`); show them in every Global mode | no | S | build |
| D03-C-13 | Sticker status patterns: protected, conflict, unchecked prefix, preview, stale (R4 .65) | R4:17; R4:89 | partial | `shell/D02/ShellStatus.cs`; `design/status-patterns.json` | Unchecked and stale come only from a sample fixture; feed them from the sample draft's prefix and staleness | no | M | build |
| D03-C-14 | Blocks in the views: outline home and referenced, attained, protected and selected marks; add and remove keys (R4 .69) | R4:21; R4:94 | none | `Chrome/Model/Library.cs:93` (note only); `docs/progress/1.0/command-table.json` (`block.add_current`, no handler) | Block outlines and marks in both views, the block rows and keys, on sample data | yes | L | A2+T2 |
| D03-C-15 | Placeholder instruments placed on the canvas: `arrow.*`, `orientation.glyph.*`, `set.kind.*`, `block.mark.*`, `block.outline.*` | `docs/progress/1.0/adr-d02-art-hooks.md:7-31`; R4:29 | none | `Chrome/Ui/InstrumentGlyphs.cs:9` (no caller outside tests) | Place each group: arrows in Cycles and the preview, orientation glyphs on rail cells (replacing the rail's own glyph), set kinds in Library rows and the focus layer editor, block marks in views and Library | yes | M | T2 |
| D03-C-16 | Grip frame marks on the selected grip; the radial menu changes the frame (R4 .75) | R4:27; R4:95 | real | `shell/D02/ShellGrip.cs`; `Chrome/Model/GripFrame.cs:13`; `Chrome/Ui/GripMarks.cs:7` | Frame changes go through `grip.frame.next`; confirm the radial carries it | no | S | build |
| D03-C-17 | LV1's camera bindings: `object.inspect`, `object.locate`, `view.local`, `view.global`, `camera.center` | `docs/progress/1.0/level-game-learning-sequence.md:113` | partial | `design/keymap.json` (`view.local`, `view.global`); `Chrome/Model/ViewPanes.cs` | Build `object.locate`, `camera.center` and `object.inspect` on the canvas; no keyboard zoom exists (`shell/D02/ShellZoom.cs:20-27`) | no | M | build |
| D03-C-18 | Picks, anchors and status patterns on the base puzzle (Jumble off), the Track B puzzle | Evening decisions, item 4; `shell/Shell.cs:625-647` | partial | `shell/Shell.cs:625-647` (picks only with Jumble on and a session) | Picks, hover, status bytes and the strip's anchors on 600-cell-Full with Jumble off | no | M | build |

## S: solving surface

| ID | Requirement | Source | State | Evidence | Gap | Taste | Size | Next |
|---|---|---|---|---|---|---|---|---|
| D03-S-01 | Every core-loop step has a host key and a host surface (R4 .61) | R4:13 | partial | `design/keymap.json` (E, A, B, H, N, Q, P, J, U, Y); `Live/LabSolve.cs:30-33` | No default key for setup search, block members, lock or protection set; commit only through the sample bar | yes | M | A2+T3 |
| D03-S-02 | Tool slots: seven states, typed results, digest and parameter match, coverage, release numbers (R4 .61, R6) | R4:13; R6:49-55,110-112,117 | sample | `Chrome/Model/ToolSlots.cs:12-120`; `Chrome/Ui/SetupSlotView.cs` | Only the setup slot uses it; every built-in tool's slot follows D03-S-17 | no | M | build |
| D03-S-03 | Relationship strip: Target and Occupant, Wanted, Buffers A and B, Target frame, Residual (R4 .62) | R4:14; R4:86 | sample | `Chrome/Ui/SolvingSurface.cs:129-252`; `Live/LabSolve.cs:84` | The arrangement waits for the glance test (D03-T-05); otherwise none | yes | S | T3 |
| D03-S-04 | Next bookmark: strip-end mark, rail glyph, keys to set, clear, activate (R4 .63) | R4:15 | sample | `Chrome/Ui/SolvingSurface.cs:204-207`; `Chrome/Model/Solving.cs:390-394` | none on sample data | no | – | – |
| D03-S-05 | Orbit rail: 35 cells with id, group glyph, residual length, solved, three-valued lock, working, Next (R4 .64) | R4:16; R4:88 | sample | `Chrome/Ui/OrbitRail.cs:160-200` | Group glyph is the rail's own drawing, not `orientation.glyph.*`; rail orientation and grouping not settled | yes | S | A2+T3 |
| D03-S-06 | Rail selection by click or key plus two digits; expansion; hover; order setting (R4 .64) | R4:16 | sample | `Chrome/Ui/OrbitRail.cs:44-131,164-186` | `rail.moment.complete` not drawn | no | S | build |
| D03-S-07 | Protection kinds as distinct marks; set by pick and key or a rail lock (R4 .65) | R4:17 | partial | `shell/D02/ShellStatus.cs` (`protection.pick.set`); `Chrome/Ui/OrbitRail.cs:204-225` (locks read-only) | Locks cannot be set from the rail; rail locks not fed from the scene's protection; no default key | no | M | build |
| D03-S-08 | Check-mode chip Net and Strict with passed, failed, unchecked (R4 .65) | R4:17; R4:90 | sample | `Chrome/Ui/DraftLine.cs:71-74` | The frame-mode commit bar has no chip | no | S | build |
| D03-S-09 | Draft line: Prepare, Core, Cleanup, Draft and Direct, Goal, check chip, settling lamp; Goal never gates (R4 .66) | R4:18; R4:91 | sample | `Chrome/Ui/DraftLine.cs:8-81`; `Chrome/Model/Solving.cs:436-619` | Frame mode has the D02 commit bar only; one commit bar for both modes | yes | M | T3 |
| D03-S-10 | Name Target by pick and key, radial or context menu, or stepping unfinished positions and block members (R4 .67) | R4:19 | partial | `Chrome/Model/Solving.cs:160-161,334-347`; `design/context-menus.json` | No block-member stepping; E names a Jumble cap in D02 rather than a strip Target (`shell/ShellChrome.cs:544`) | no | M | build |
| D03-S-11 | Setup slot under Target: neutral rows with lengths, fills Prepare and Cleanup, empty answer names its family (R4 .68) | R4:20; R6:110 | sample | `Chrome/Ui/SetupSlotView.cs:13`; `Chrome/Model/SetupSearch.cs:51-135` | No default key; otherwise none | no | S | build |
| D03-S-12 | Library dock: one tree, glyph and signature rows, filter, Enter adds, Shift+Enter previews, Templates bind roles (R4 .69) | R4:21 | sample | `Chrome/Ui/LibraryPanel.cs:10-109`; `Chrome/Model/Library.cs:40-193` | Rows use `library.set.*` icons, not the `set.kind.*` slot | no | S | build |
| D03-S-13 | One effect signature in Library, Compare, preview and History (R4 .70) | R4:22 | partial | `Chrome/Model/Library.cs:20-38`; `Chrome/Ui/SessionPanels.cs:363,535` | Sample only; the Compare tool is missing (D03-S-17) | no | M | build |
| D03-S-14 | Timer cell: time, running lamp, one key (R4 .71) | R4:23; R4:92 | real | `shell/D02/ShellSession.cs:38-52`; `Chrome/Model/SessionCells.cs:8-47` | No default key for `session.timer.*` | no | S | build |
| D03-S-15 | Session cell: lamps expanding to counts, log head, revision, state hash, identity (R4 .71) | R4:23 | partial | `shell/D02/ShellSession.cs:132-140`; `Chrome/Model/SessionCells.cs:54-110` | State hash always waits for its row; show the sample digest on sample data | no | S | build |
| D03-S-16 | Practice copy marked on every view border (R4 .71) | R4:23; R4:92 | sample | `shell/D02/ShellSession.cs:74-120` | Global and Local only; free and preview views too | no | S | build |
| D03-S-17 | Built-in tools: Residuals, Protection check, Setup search, Macro facts, Compare macros, Cycles, Structure (R4 .76) | R4:28 | partial | `Chrome/Model/Library.cs:95-98` (names only); `Chrome/Model/SetupSearch.cs` | Six of seven missing; each needs a slot or Analyse panel and its principle record stub; Cycles needs Before, Operation, After and arrows | yes | L | A2+T3 |
| D03-S-18 | Completion entry in History after an exact check; first-orbit moment slot; no acknowledgement (R4 .72) | R4:24; R4:93 | sample | `Chrome/Model/SessionCells.cs:123-149`; `Chrome/Ui/SessionPanels.cs:472-499,593-606` | `rewards=off` by default hides the slot; draw the moment surface | yes | S | T3 |
| D03-S-19 | No surface for the six cuts (R4 .78) | R4:30 | real | none found in `shell/`, `Chrome/`, `design/` | none; keep a negative test as tools land | no | S | build |
| D03-S-20 | Art-painted surfaces: grounds, borders, key-map body, figure plates, empty states, completion moment (R4 .77) | R4:29 | real | `Chrome/Ui/ChromeTheme.cs:73-82`; `Chrome/Ui/PanelStateBox.cs:17` | The completion moment has no style of its own; art line | no | – | art |

## E: editor, documents and diagnostics

| ID | Requirement | Source | State | Evidence | Gap | Taste | Size | Next |
|---|---|---|---|---|---|---|---|---|
| D03-E-01 | Caret drives the preview of the state after the caret line; pin, go to pinned, Pause (D01.43) | D01:301-304 | sample | `Chrome/Ui/ScriptPanels.cs:91,246-249,325-327`; `Live/LabScripts.cs:110-114` | Follows the entry point at the caret, not the state after the line | no | M | build |
| D03-E-02 | Picking a sticker or overlay reveals its .6cs line; stable colour per output (D01.43) | D01:304-306 | partial | `Chrome/Ui/ScriptPanels.cs:153`; `Chrome/Model/Editor.cs:224-229` | Reveal only from a legend; view picks do not reveal | no | M | build |
| D03-E-03 | Editor folding, collapsible inline outputs, stale outputs dimmed, select unused, error underline (D01.46) | D01:324-326 | sample | `Chrome/Ui/ScriptPanels.cs:24,311-321,351,398-409` | Collapsible inline outputs not found | no | S | build |
| D03-E-04 | Maths by backslash input everywhere text is typed; notation check (D01.48) | D01:334-336 | partial | `Chrome/Model/Editor.cs:49-74`; `Chrome/Ui/ScriptPanels.cs:256-283` | Editor only; not in the palette, command bar or `=` fields; no notation check | no | M | build |
| D03-E-05 | .6cs editor pane on CodeEdit with completion, hovers, diagnostics; console REPL and .6cs log echo below (D01.57) | D01:378-382 | partial | `Chrome/Ui/ScriptPanels.cs:21-24`; `Live/SampleInspect.cs:61,73`; `shell/Editor/EditorPanel.cs:94-103` | Sample editor in the frame; the LP4 editor library floats outside it (D03-F-08); echo prints command ids, check it is .6cs; semantic tokens and hovers from the language product are K2 | no | M | build |
| D03-E-06 | Ctrl+Enter runs in the editor, commit is Ctrl+Shift+Enter there; stale results dim with Rerun; run queue and Abort (D01.58) | D01:383-389 | sample | `Chrome/Ui/ScriptPanels.cs:49-50,105,242`; `design/keymap.json:201-208` | Runtime restart on Abort is K2's | no | – | K2 |
| D03-E-07 | Drag a cell, sticker, orbit or macro into the editor to insert a typed reference (D01.58) | D01:389 | partial | `Chrome/Ui/ScriptWidgets.cs:267-271`; `Live/LabScripts.cs:430-444` | Add view stickers and cells, rail orbits and Library macros as sources | no | M | build |
| D03-E-08 | Palette typed mode, one-line command bar over the selection, `=` fields; notebook column as a building block (D01.59) | D01:390-393 | partial | `Chrome/Ui/CommandPalette.cs:69,132`; `Chrome/Ui/ScriptWidgets.cs:232-262` | Typed mode and bar only in sample mode; notebook column not found | yes | M | A2+T4 |
| D03-E-09 | No external-editor support in 1.0 (D01.60) | D01:394-395 | real | none found, as required | none | no | – | – |
| D03-E-10 | Log and .6cs tabs beside the pair, any number (R5 .79) | R5:19-21 | sample | `shell/D02/ShellDocuments.cs:22-63`; `Chrome/Ui/DocumentTabs.cs:9` | A script body is read-only (`Chrome/Ui/DocumentTabs.cs:225`); mount the editor in a script tab | no | M | build |
| D03-E-11 | Live-session tab first, always there, saved at exit (R5 .79) | R5:22 | partial | `Chrome/Model/Documents.cs:231,407` | Saving at exit is LP4 and K2 | no | – | K2 |
| D03-E-12 | New, Open, Save, Save as, Compile, Close rows with default keys (R5 .79) | R5:23; R5:77 | sample | `Chrome/Model/Documents.cs:400-414` | No default keys; rows refused outside sample mode | yes | S | T4 |
| D03-E-13 | Restore at start: exit contents, dirty and untitled kept, disk-changed mark with both versions (R6 R-3) | R6:105-106 | partial | `Chrome/Model/Documents.cs:363-391` (not called by `shell/D02/ShellDocuments.cs`) | Call restore on the sample store; draw the disk-changed tab | no | S | build |
| D03-E-14 | Log contents: identity, histories, final hash, view and layout, embedded scripts, preferences (R5 .80) | R5:25-32; R6:104 | k2-row | `Chrome/Model/Documents.cs:120-140` | The format is LP4's, the wiring K2's | no | – | K2 |
| D03-E-15 | Compile: script check; log gates; a failed log opens read-only; the Problems tab (R5 .81, R6) | R5:34-43; R6:23-27 | partial | `Chrome/Model/Documents.cs:59-100,166-177`; `Chrome/Ui/DocumentTabs.cs:237-241` | Problems show in the document body; route them to the shared Problems tab | no | S | build |
| D03-E-16 | A verified log opens as a free view of its saved state, chip "saved", history scrub as a preview (R5 .82, R6) | R5:46; R6:25 | partial | `Chrome/Model/Documents.cs:176`; `shell/D02/ShellDocuments.cs:96-101` | Text pane only; build the free view of the saved sample state with its scrub | no | M | build |
| D03-E-17 | Import commit `file.log.import` with file-check and confirm gates, recovery checkpoint, preferences kept (R5 .82) | R5:47-53 | none | none found in `shell/`, `Chrome/` | The import commit and its gates on sample data | yes | M | T4 |
| D03-E-18 | Tab: name, dirty dot, pin, signature; log 35 residual ticks drawn as the rail draws; script compile lamp (R5 .83, R6) | R5:55-63; R6:15-18 | sample | `Chrome/Ui/DocumentTabs.cs:66-94`; `Chrome/Model/Documents.cs:185-202` | Verify the ticks follow R6 (longer means more left, solved mark) | no | S | build |
| D03-E-19 | Session tab with live signature and recording mark (R5 .83) | R5:63 | sample | `Chrome/Ui/DocumentTabs.cs:68,94` | none | no | – | – |
| D03-E-20 | Overflow as a searchable list, also from the palette (R5 .83) | R5:64 | partial | `Chrome/Ui/DocumentTabs.cs:20-44,166-182` | The palette route is missing | no | S | build |
| D03-E-21 | Drag a tab into a split to compare two logs (R5 .83) | R5:65 | none | none found in `Chrome/Ui/DocumentTabs.cs` | Drag-to-split compare of two sample logs; shares D03-F-03 | yes | M | A2+T4 |
| D03-E-22 | The log and document flow as stage 2's sixth flow on sample data (ADR-D01.84) | R5:70-78; `docs/wiki/decisions/owner-decisions-2026-11-26-log-flow.md:32-62` | partial | `shell/D02/ShellDocuments.cs:13` | The sum of D03-E-10 to E-21; K2 wires the rows | no | – | build |

## L: learning, help and input

| ID | Requirement | Source | State | Evidence | Gap | Taste | Size | Next |
|---|---|---|---|---|---|---|---|---|
| D03-L-01 | F1 help card at the cursor with a geometry figure, links to Learn; no help panel in Solve (R4 .73) | R4:25; R4:96 | real | `Chrome/Ui/HelpCard.cs:23-100`; `shell/ShellChrome.cs:265,406,453` | The card's word budget is not verified | no | S | build |
| D03-L-02 | Key map as a keyboard, held or pinned, context per hovered view, never silent changes (R4 .74) | R4:26; R4:96 | real | `Chrome/Ui/KeyMapPanel.cs:11-195`; `Chrome/Model/KeyMap.cs:10-303` | Disclosure state missing (D03-L-04) | no | – | – |
| D03-L-03 | Learn layout's level ladder: card, Try, passed and transferred marks; `learn.level.*` slots | `docs/progress/1.0/level-game-learning-sequence.md:83-86,379-386` | partial | `Chrome/Ui/LearnPane.cs:8-70` (glossary only) | Ladder rows, Try, the marks, the slots and the ladder's command rows | yes | L | A2+T5 |
| D03-L-04 | Key-map disclosure state `keymap.key.disclosed` and `keyboard.disclosure.set` | `docs/progress/1.0/level-game-learning-sequence.md:48-52,383` | none | `Chrome/Model/KeyMap.cs:10` (five states) | A sixth key state and the row; the slot is the owner's at K2's card | yes | M | T5 |
| D03-L-05 | In-place rewards `reward.unlock.*` and `moment.whole_puzzle`, switchable off | `docs/progress/1.0/level-game-learning-sequence.md:384-385`; D01:368-369 | none | none found in `shell/`, `Chrome/`, `design/` | In-place surfaces only; slots and drawings are the owner's and the art line's | yes | M | T5 |
| D03-L-06 | Level fixtures opened by Try in the practice copy (state, digest, task, answer predicate) | `docs/progress/1.0/level-game-learning-sequence.md:53-56,434-437` | partial | `shell/D02/ShellSession.cs:88-99` (practice mark only) | Fixture loading and Try; the fixture data is owed and authored offline | yes | L | T5 |
| D03-L-07 | Bind any key to a command or .6cs entry; keymap presets switch and export (D01.3, D01.21) | D01:82; D01:190 | partial | `shell/ShellChrome.cs:339-353`; `Live/SampleMount.cs:92,238` | Binding to entries, overrides and export only in sample mode | no | S | build |
| D03-L-08 | Palette: own-use ranking, binding, location, unavailable reason, help, bind, pin, alias, typed mode, selection filter (D01.18) | D01:178 | partial | `Chrome/Model/Commands.cs:192-254`; `Chrome/Ui/CommandPalette.cs:64-169` | No selection filter or "show all"; typed .6cs and Bind only in sample mode; uses and pins not kept | no | M | build |
| D03-L-09 | Keys scoped by context, hover then focus, a focus indicator, held quasi-modes, typed orbit jump (D01.19, R4) | D01:183; R4:40 | partial | `Chrome/Model/Commands.cs:89`; `Live/SampleMount.cs:85` | Orbit jump only on the sample rail | no | S | build |
| D03-L-10 | Held radial menus for grip twist directions and view toggles, user-editable, with .6cs entries (D01.20) | D01:187 | partial | `shell/ShellChrome.cs:409-410,458-463`; `design/keymap.json` (view and workspace radials) | No twist-direction radial on the grip; no editing | yes | M | A2+T5 |

## V: values, look, motion and sound

| ID | Requirement | Source | State | Evidence | Gap | Taste | Size | Next |
|---|---|---|---|---|---|---|---|---|
| D03-V-01 | Type roles ui, content and code; Plex Sans, Plex Serif, Lilex; tabular figures (D01.47) | D01:330-333 | real | `design/system.json:130-200`; `Chrome/Ui/ChromeFonts.cs:6-57` | none; ramps in round 3 | no | – | art |
| D03-V-02 | OkLCH-seeded tokens per family; three scene looks per family (D01.49) | D01:340-343 | real | `Chrome/Model/Tokens.cs:120-125,256-260`; `design/themes/graphite.json` | none; values in round 3 | no | – | art |
| D03-V-03 | Sticker palette passes G4 and CVD checks; owner picks among passing (D01.52) | D01:353-354 | value | `Chrome/Model/SceneLook.cs:15-38` | Owner pick in round 3 | yes | – | art |
| D03-V-04 | Tier-1 icons by semantic id (Lucide placeholder); tier-2 glyphs after a 16 px test (D01.53, D01.54) | D01:358-363 | value | `design/icons.json:4-5`; `Chrome/Ui/InstrumentGlyphs.cs:9` | art line | yes | – | art |
| D03-V-05 | Motion only on change, from the table; commit before animate; queue; reduced motion; rewards switchable (D01.55) | D01:364-369 | real | `Chrome/Model/MotionUses.cs`; `Chrome/Model/MotionQueue.cs`; `design/motion.json` | none; curves in G5 | no | – | art |
| D03-V-06 | Outcome-neutral motion; drags with no snap; exact states update on release (R6 J-9) | R6:63 | real | `Chrome/Model/Gallery.cs:44` | none | no | – | – |
| D03-V-07 | Sound cue slots with visual equivalent and mute; event-to-ID table v1 (D01.56, R6 R-4) | D01:370-374; R6:74-83 | value | `design/motion.json:91-131`; `Chrome/Ui/Gallery.cs:493` | Mute only in the Gallery; audio after G5 | no | – | art |
| D03-V-08 | `numeral.undefined` distinct from zero, stale, pending, unknown (R6 J-3) | R6:85 | real | `Chrome/Model/ToolSlots.cs:220`; `Chrome/Model/NuBand.cs:67,114` | none | no | – | – |

## T: the solve test

| ID | Requirement | Source | State | Evidence | Gap | Taste | Size | Next |
|---|---|---|---|---|---|---|---|---|
| D03-T-01 | The learning-curve solve test, reduced run inside ADR-D03 before its decision page | `docs/wiki/decisions/owner-decisions-2026-11-22-adr-line-evening.md` item 4; `docs/wiki/decisions/owner-decisions-2026-11-26-release-order.md` decision 3 | none | the solve-test plan of 23 November 2026 is not in the repository | Driver, units, rubric and report (plan, section 7) | yes | L | owner |
| D03-T-02 | Learner profiles pinned to level exits; "ADR-D03's A1 decides the profiles" | `docs/progress/1.0/level-game-learning-sequence.md:416-432` | none | proposal text only | A1 recommends the six proposed profiles (plan, section 7.2); the owner confirms at A4 | yes | – | owner |
| D03-T-03 | Planted UX defects behind a fault switch, sealed, with isolation enforced | Evening decisions, item 4; `docs/progress/1.0/adr-d02-astra-round-1.md` (D02-05) | none | D02's switch is `M600_D02_FAULT` (`docs/progress/1.0/adr-d02-build-framework.md`, section 7) | The D03 switch, at least 24 defects, sealed half by Fable, an isolated reading place | yes | M | owner |
| D03-T-04 | Track B: the Expert's estimated full solve time against at most 3,000 hours of real time | `docs/wiki/decisions/owner-decisions-2026-11-26-adr-d02-a4.md:100-104` | none | no recorded method in the repository | Estimation method on sample data, checked by the mathematician, picked by the owner | yes | M | T3 |
| D03-T-05 | Glance test of the strip and rail (90% bar, both families, CVD, high contrast) | R4:147 | none | none found in `tools/looklab/` | Run on D03's canvas; it settles D03-S-03 and D03-S-05 | yes | M | T3 |
| D03-T-06 | R4's other gates: truth round trip, residual latency, gate batch 1 additions, anchored arrows | R4:148-152 | none | none found in `tools/looklab/tests/`, `renderer/shell/d02_scripts/` | Truth round trip on sample data; latency and arrows need the kernel, K2 | no | M | build |
| D03-T-07 | J0's reach half of ADR-D02's Track J | `docs/progress/1.0/adr-d03-solver-agent-list.md:7-52` | real (driver) | `renderer/shell/track_j.py`; `renderer/shell/j0_reach/example-script.json` | Draw 30 names, one isolated key script, one run and at most one revision; inputs in `work/d03-inputs/j0-reach/` | no | S | build |
| D03-T-08 | Text dumps of every surface a profile reaches, for the agents | Plan, section 7.6 | partial | `renderer/shell/d02_run.py` (D02 surfaces) | Extend the screen dump to D03's surfaces | no | M | build |
| D03-T-09 | Re-run the art-capacity probe on D03's canvas for the placeholders | `docs/progress/1.0/art-capacity-probe.md:246-250` | none | probe code on an unmerged branch (`docs/progress/1.0/art-capacity-probe.md:252-254`) | Run the probe once D03-C-15 lands | no | S | build |

## G: general

| ID | Requirement | Source | State | Evidence | Gap | Taste | Size | Next |
|---|---|---|---|---|---|---|---|---|
| D03-G-01 | Point 12 of A5's stage 10 moved to ADR-D03 | `docs/wiki/decisions/owner-decisions-2026-11-22-adr-line-evening.md` item 2 | unknown | no public text names point 12's content | The owner or A2's private A5 records name it; then it becomes rows | yes | – | owner |
| D03-G-02 | Two new slots `tint.jumble.off_lattice` and `line.jumble.overlay` | `docs/progress/1.0/adr-d02-art-hooks.md:33-41` | value | `Chrome/Model/JumbleOverlay.cs:22`; `Chrome/Model/JumbleTint.cs:45` | none for D03; the owner accepts them at the freeze card | no | – | owner |
| D03-G-03 | Layout defects: view status lines truncate, the Preview chip touches its top edge, History shows "Repai" | `docs/progress/1.0/art-capacity-probe.md:164-168` | broken (recorded) | not verified in code | Fix in D03's layout | no | S | build |

## Totals

152 rows.

| Group | Rows | | State | Rows |
|---|---|---|---|---|
| P preview, commit, history, core rules | 42 | | partial | 58 |
| E editor, documents, diagnostics | 22 | | sample | 33 |
| F frame and layouts | 20 | | real | 29 |
| S solving surface | 20 | | none | 19 |
| C canvas | 18 | | value | 6 |
| L learning, help, input | 10 | | broken | 4 |
| T solve test | 9 | | looklab-only, k2-row, unknown | 1 each |
| V values, look, motion, sound | 8 | | | |
| G general | 3 | | | |

- **Taste:** 39 rows need the owner's taste; 4 of them are art-line values (rounds 3 and 4), so 35 reach A4 through
  A3 or directly as owner items.
- **Next step:** 82 rows are build work on a frozen form; 20 need A2's precedents before A3 (marked `A2+T<n>`); 11 go
  to A3 without precedents; 5 are owner items (the solve test's choices and point 12); 8 are K2's; 9 are the art
  line's; 17 need nothing.
- **Size of D03's work** (118 rows that are build, A3 or owner work): 52 S, 54 M, 6 L. At the size midpoints (S 1.5, M 5,
  L 12 agent hours) that is about 420 agent hours, an upper bound: most rows connect or extend models that the shared
  library already has. D02's framework estimated about 210 agent hours, and its build ran from 26 November to its
  freeze on 1 December with parallel tracks.
- **The six L rows:** block outlines and marks (D03-C-14), the six missing built-in tools (D03-S-17), the canvas
  primitive's R4 additions (D03-P-38), the Learn ladder (D03-L-03), level fixtures with Try (D03-L-06) and the solve
  test's driver and report (D03-T-01).
- **Broken:** the floating LP4 editor panel (D03-F-08), the Advanced switch that hides overrides (D03-F-17), the real
  History dock's buttons (D03-P-27) and the art probe's layout defects (D03-G-03).
- **Defects to verify early** (found in source, not run): the sample History's undo may reach the real session
  (D03-P-28); a layout undo through the dock also prints "not in this build yet" (`shell/ShellChrome.cs:470,495-505`);
  research refusal checks only the word's own origin (D03-P-16); previews carry no release number (D03-P-18).

What the reduced solve test needs first (plan, section 7.6): D03-L-03, D03-L-06, D03-L-04, D03-L-08, D03-P-07,
D03-C-18, D03-T-03, D03-T-08 and D03-P-27. The build framework orders these first.

## Conflicts recorded, not resolved

Each is recorded for the owner or the integrator. None is resolved here, and no frozen text is edited.

1. **Click on a grip.** ADR-D01.13 says a click or drag-release commits one twist (D01:143-146). D02's build made a
   plain click a pick and Ctrl+click the twist (`shell/D02/ShellGrip.cs:176-185`); there is no drag-release commit.
2. **Who builds the canvas.** The evening decisions (item 3) and ADR-D01.84 give the complete canvas, and the document
   tabs, to ADR-D03; the ADR-D02 build decision (section 14) moved ADR-D03's canvas on sample data into D02's build,
   yet the art hooks say D02 placed none of the instruments and that "ADR-D03's canvas places them". This list reads
   the two together: D02 carried the base, D03 finishes it.
3. **ADR-D02's status line** still reads "Proposed" (`docs/architecture/1.0/design/adr/ADR-D02-jumble-research.md:3`),
   while the owner froze D02 on 1 December 2026.
4. **The solve-test plan of 23 November 2026** is cited as adopted (ADR-D02 section 14; the ADR-D02 plan's inputs; the
   ADR-D02 A4 decision, section 4), but it is not in the repository. The A4 decision says that plan scored Track B
   "only between 0.4 and the floor"; no method is recorded in public.
5. **Nexus cards.** The order to release (decision 5) says Nexus cards start to enter the product in K2; the reduced
   Taste Lab plan says the owner ruled them out of the product on 1 December 2026
   (`docs/progress/1.0/taste-lab-reduced-plan.md:59`), with no decision page.
6. **Astra rounds for D03.** The ADR-D02 build decision says D02 and D03 each get two Astra rounds; the sprint rules
   allow at most one Codex round per large item.
7. **API for solver-agent runs.** D02's framework records the owner's rule that only K2's two solver runs use the API
   (`docs/progress/1.0/adr-d02-build-framework.md:1921-1922`); the sprint's Gemini pool funds "solver-agent and stage 3
   runs". The plan keeps D03's run on the subscription.
8. **Inside ADR-D01** (text that later revisions settle or leave ambiguous): the editor's place (D01.57's right column
   against R4:46's Script layout only); the console in two places (D01:224 and D01:372-373); one panel per dock
   (D01:271) against tabbed docks (ADR-D02.47's tuning tab beside History); tool slots' seven states against the D2
   view states, which have "loading" and "busy" (R6:49-55, D01:107); the old terms "workspace" and "Reference" in
   D01:283 and in the shell's data (`design/workspaces.json`, which also ships a fifth "Gallery" layout).
9. **Rewards default.** `rewards=off` by default hides the first-orbit moment slot that R4's ADR-D01.72 asks for
   (`Chrome/Ui/SessionPanels.cs:593`). The default is the owner's.
10. **The schedule.** The target is a release before 20 December 2026; K2 starts only when D03 and LP6 are done, and
    then runs its own A1 to A4, the greybox wiring, two solver runs and the art round. This is a timing tension, not a
    text conflict.
