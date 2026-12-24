# K2: the issues R1 to R10 and their tests

Status: 24 December 2026, written with package P0. The issues are those that ADR-D03's acceptance run showed
([decision](../../wiki/decisions/owner-decisions-2026-12-09-d03-acceptance.md), section 3). The packages are those of the
[wiring plan](k2-wiring-1-plan.md). "To write" means that no test exists yet. For R8 to R10 the package is the plan's where it names
one; otherwise it is proposed here.

Test files: **K** is `tools/looklab/tests/K2P0Tests.cs`; **U** is `tools/looklab/app/Live/D03UiA.cs`, which runs in the d03-ui lane.
The shell itself is not built by either, so K reads the shell's wiring from its source. No row below was checked in the product window.

| Clause | Test | Package |
|---|---|---|
| R1. A rail click that would unset roles asks first and changes nothing | K `K2P0R1ASwitchThatUnsetsRolesIsAsked`, U `ARailClickAsksBeforeItUnsetsRoles` | P0 |
| R1. The question has the keyboard; Confirm, Cancel and Escape answer it, and declining leaves everything as it was | U `ARailClickAsksBeforeItUnsetsRoles` | P0 |
| R1. A switch with nothing to lose is not asked, and the way back restores the roles | K `K2P0R1ASwitchThatUnsetsRolesIsAsked` | P0 |
| R2. An unknown frame is told apart from a known one, with its reason, in the model | K `K2P0R2AnUnknownFrameSaysWhy` | P0 |
| R2. The hover text and the opened cell say it | U `AnUnknownFrameIsSaidOnTheRail` | P0 |
| R2. The rail draws a mark for it | To write, after the owner's pick | P10 |
| R3. Set Target with no position names nothing and says what it needs | K `K2P0R3SetTargetWithoutAPositionNamesNothing` | P0 |
| R3. A buffer's role alone moves nothing; the step runs only as `next` | K `K2P0R3ABufferRoleAloneMovesNothing` | P0 |
| R3. A picked piece still becomes the Target | K `K2P0R3SetTargetWithoutAPositionNamesNothing` (source) | P0 |
| R4. Text typed with no field focused runs no series of keys | K `K2P0R4TypedTextRunsNoSeriesOfKeys` | P0 |
| R4. Separate keys, twist chains and menus keep their keys | K `K2P0R4SeparateKeysStillRun` | P0 |
| R4. The shell asks before any key runs | K `K2P0R4TheShellAsksBeforeAnyKeyRuns` (source) | P0 |
| R4. An unbound key does nothing; the held orbit key ends with the focus | U `HeldAndUnboundKeysDoNothingMore` | P0 |
| R5. Enter on a typed role keeps it and asks for the position | K `K2P0R5ATypedRoleIsKept`, U `TheTypedRoleStaysInThePalette` | P0 |
| R5. The hint spells a call as the echo does | K `K2P0R5TheHintSpellsTheCallAsTheEchoDoes` | P0 |
| R5. A refused call is not echoed as if it ran | K `K2P0R5ARefusedCallIsNotEchoed` | P0 |
| R6. No example of the palette, the rail or the solving rows names an answer | K `K2P0R6NoExampleIsAnAnswer` | P0 |
| R7. F1 answers for the control under the pointer or the focus, or says that there is no help | K `K2P0R7F1AnswersForTheControlOrSaysThereIsNone` | P0 |
| R8. "Check full effect" runs | To write | P5 |
| R8. A Library macro leads to the active phase | To write | P5 |
| R8. The template is open where it is needed | To write | P5 |
| R8. Commit with no preview says why it does nothing | To write | P4 |
| R8. Macros with different effects have different signatures | To write | P5 |
| R9. The solver can make a preview of their own by a visible control | To write | P5 |
| R9. "Save as macro" says why it is unavailable | To write | P5 |
| R9. The recording rows work while a recording runs | To write | P5 |
| R10. The History buttons work | To write | P4 |
| R10. Library and History rows are readable in full | To write | P10 |
| R10. Settings rows show names, not token ids | To write | P5 |
| R10. A layout echo names the tab that changed | To write | P5 |
| R10. Gallery reads "(rearranged)" only after a change | To write | P5 |
| R10. The cap labels and their sum are right | To write | P5 |

## Open after P0, in files that P0 did not own

- R3: `tools/looklab/data/design/keymap.json` still binds E, A and B with no position, so in sample mode these keys refuse until their
  arguments are `next`, `A:next` and `B:next`. The strip's tips and clicks (`SolvingSurface.cs`) still speak of stepping.
- R4: `KeyMapPanel.cs` keeps its own note of a held key when the window loses the focus.
- R6: `LookRows.cs`, `JumbleHost.cs`, `PieceFilterUi.cs`, `Session.cs` and `Library.cs` still show concrete examples.
- R7: the product scripts that open the palette with F1 must use the palette's own key.
