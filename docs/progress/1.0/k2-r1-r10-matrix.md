# K2: the issues R1 to R10 and their tests

Status: 24 December 2026, written with package P0 and corrected after its independent review. The issues are those that ADR-D03's
acceptance run showed ([decision](../../wiki/decisions/owner-decisions-2026-12-09-d03-acceptance.md), section 3). The packages are
those of the [wiring plan](k2-wiring-1-plan.md). "To write" means that no test exists yet. For R8 to R10 the package is the plan's
where it names one; otherwise it is proposed here.

Test files: **K** is `tools/looklab/tests/K2P0Tests.cs`; **U** is `tools/looklab/app/Live/D03UiA.cs`, which runs in the d03-ui lane.
"Checked on" says what a test looks at:

- **Model**: the test runs the C# model that the front end uses, with no control and no window.
- **Source text**: the test reads that the source holds the wiring. It runs nothing. The product shell's own wiring is checked only so.
- **Mounted control**: the test drives the control on Look Lab's frame, headless. This is neither the product shell nor its window.

Nothing in this table was seen in the product window.

| Clause | Test | Checked on | Package |
|---|---|---|---|
| R1. A rail click that would unset roles asks first and changes nothing | K `K2P0R1ASwitchThatUnsetsRolesIsAsked`, U `ARailClickAsksBeforeItUnsetsRoles` | Model, mounted control | P0 |
| R1. The question has the keyboard; Confirm, Cancel and Escape answer it, and declining leaves everything as it was | U `ARailClickAsksBeforeItUnsetsRoles` | Mounted control | P0 |
| R1. A switch with nothing to lose is not asked, and the way back restores the roles | K `K2P0R1ASwitchThatUnsetsRolesIsAsked` | Model | P0 |
| R2. An unknown frame is told apart from a known one, with its reason | K `K2P0R2AnUnknownFrameSaysWhy` | Model | P0 |
| R2. The hover text and the opened cell say it | U `AnUnknownFrameIsSaidOnTheRail` | Mounted control | P0 |
| R2. While the solving numerals are undefined, neither gives the count | K `K2P0R2AnUndefinedRailGivesNoFrameCount`, U `AnUndefinedRailGivesNoFrameCount` | Source text, mounted control | P0 |
| R2. The rail draws a mark for it | To write, after the owner's pick | - | P10 |
| R3. Set Target with no position names nothing and says what it needs | K `K2P0R3SetTargetWithoutAPositionNamesNothing` | Model | P0 |
| R3. A buffer's role alone moves nothing; the step runs only as `next`, and passes the Target and the other buffer | K `K2P0R3ABufferRoleAloneMovesNothing`, `K2P0R3ABufferTakesOnePositionAndNoMore` | Model | P0 |
| R3. A piece, an orbit, a repeated prefix or a part too many is no position: it is refused and nothing changes | K `K2P0R3OnlyAPositionNamesATargetOrABuffer`, `K2P0R3ABufferTakesOnePositionAndNoMore` | Model | P0 |
| R3. A picked piece still becomes the Target | K `K2P0R3SetTargetWithoutAPositionNamesNothing` | Source text | P0 |
| R4. With no text field focused the first key always runs its row, and so do further keys at a hand's pace (E, then A 120 ms later) | K `K2P0R4SeparateKeysStillRun` | Model | P0 |
| R4. Two different keys less than 60 ms apart, which a machine or a paste types, start a run: the first key runs, the second does not. Only two twist keys both run | K `K2P0R4TypedTextRunsNoSeriesOfKeys`, `K2P0R4AMixedBurstIsTyping` | Model | P0 |
| R4. Such a run goes on only while each further key comes within 60 ms; the next key at a hand's pace runs at once | K `K2P0R4ABurstEndsWithItsPace` | Model | P0 |
| R4. After a frame longer than 60 ms no run begins: the shell cannot tell how far apart the keys were, so both run | K `K2P0R4AStallBeginsNoRun` | Model, source text | P0 |
| R4. A word begun in a text field stays text after the field lost the focus, through a stall as well: none of the rest runs until a pause of 0.8 s | K `K2P0R4TypedTextRunsNoSeriesOfKeys`, `K2P0R4AStallBeginsNoRun` | Model | P0 |
| R4. On the default key map no printing key without Ctrl, Alt or Meta commits, deletes, resets, undoes or redoes, except the twist keys and the two keys named below | K `K2P0R4NoSingleKeyCommitsOrUndoes` | Model | P0 |
| R4. Twist chains and menus keep their keys | K `K2P0R4SeparateKeysStillRun` | Model | P0 |
| R4. The shell asks before any key runs | K `K2P0R4TheShellAsksBeforeAnyKeyRuns` | Source text | P0 |
| R4. An unbound key does nothing; the held orbit key ends with the window's focus | U `HeldAndUnboundKeysDoNothingMore` | Mounted control | P0 |
| R4. A held orbit key leaves a text field its digits, and its release ends the jump whatever modifiers are down | K `K2P0R4AHeldOrbitKeyLeavesATextFieldItsDigits`, U `AHeldOrbitKeyLeavesATextFieldItsDigits` | Model, source text, mounted control | P0 |
| R5. Enter on a typed role keeps it and asks for the position | K `K2P0R5ATypedRoleIsKept`, U `TheTypedRoleStaysInThePalette` | Model, mounted control | P0 |
| R5. A typed command id with a role comes before every pinned, used or named row | K `K2P0R5ATypedIdWinsOverPinnedAndUsedRows`, U `TheTypedRoleStaysInThePalette` | Model, mounted control | P0 |
| R5. A search that ends in a buffer's role ("buffer b") lists the row that asks for the position before every pinned, used or named step; a whole alias still names its row | K `K2P0R5ATypedRoleComesBeforeARankedStep`, U `TheTypedRoleStaysInThePalette` | Model, mounted control | P0 |
| R5. The hint spells a call as the echo does | K `K2P0R5TheHintSpellsTheCallAsTheEchoDoes` | Model | P0 |
| R5. The console does not echo a refused call | K `K2P0R5ARefusedCallIsNotEchoed`, U `ARefusedCallLeavesNoEcho` | Model, source text, mounted control | P0 |
| R5. The command bar does not echo a refused call | K `K2P0R5TheBarAndTheScriptRowsEchoNoRefusedCall` | Model, source text | P0 |
| R5. A program's run is echoed when it starts, after the package policy's answer, so a package's preview that is refused when asked or at its turn has no echo | K `K2P0R5TheBarAndTheScriptRowsEchoNoRefusedCall`, U `AQueuedRunRefusedAtItsTurnLeavesNoEcho` | Model, source text, mounted control | P0 |
| R6. No example of the palette, the rail or the solving rows names an answer | K `K2P0R6NoExampleIsAnAnswer` | Model, source text | P0 |
| R6. No refusal or hint of Locate or Inspect offers a piece or a position | K `K2P0R6LocateAndInspectOfferNoObject` | Model, source text | P0 |
| R7. F1 answers for the control under the pointer or the focus, or says that there is no help | K `K2P0R7F1AnswersForTheControlOrSaysThereIsNone` | Model, source text | P0 |
| R8. "Check full effect" runs | To write | - | P5 |
| R8. A Library macro leads to the active phase | To write | - | P5 |
| R8. The template is open where it is needed | To write | - | P5 |
| R8. Commit with no preview says why it does nothing | To write | - | P4 |
| R8. Macros with different effects have different signatures | To write | - | P5 |
| R9. The solver can make a preview of their own by a visible control | To write | - | P5 |
| R9. "Save as macro" says why it is unavailable | To write | - | P5 |
| R9. The recording rows work while a recording runs | To write | - | P5 |
| R10. The History buttons work | To write | - | P4 |
| R10. Library and History rows are readable in full | To write | - | P10 |
| R10. Settings rows show names, not token ids | To write | - | P5 |
| R10. A layout echo names the tab that changed | To write | - | P5 |
| R10. Gallery reads "(rearranged)" only after a change | To write | - | P5 |
| R10. The cap labels and their sum are right | To write | - | P5 |

## What R4 does and does not promise

A single printing key with no text field focused is a shortcut by the accepted key map. Time does not tell a person's stray word
from shortcuts pressed on purpose, so nothing guesses it: a word typed by hand with no field focused runs the rows of its letters.
What bounds the harm is the key map. Two rows break the property today; their keys are unchanged:

- R over the Global view is `view.reset`. It resets the camera and no puzzle state.
- Shift+C over either view is `block.remove`, in the overlay `keymap-d03.json` that the shell puts over the default map with Jumble on.

The left-hand preset, which is not the default, also binds Z to `session.undo` and X to `session.redo`.

## Open after P0

- R3: E, A and B and the strip's clicks hand over `next`, `A:next` and `B:next`, so they step in sample mode. No open part is known.
- R4: `KeyMapPanel.cs` keeps its own note of a held key when the window loses the focus.
- R6: `JumbleHost.cs`, `PieceFilterUi.cs`, `Session.cs`, `GripFrame.cs` and `Library.cs` still show concrete examples.
- R7: the product scripts that open the palette with F1 must use the palette's own key.
- Every row above: the product window.
