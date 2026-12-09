---
id: owner-decisions-2026-12-09-k2-waits-for-taste-lab
type: decision
status: verified
visibility: public
summary: Owner decision of 9 December 2026 - K2's work waits until the owner has finished the reduced Taste Lab selection, and none of it starts before then, the parts that need no owner machine included; the twelve other questions put to the owner that day stay open with the owner and are recorded here with their recommended options for K2's opening card.
related: [owner-decisions-2026-12-09-k2-render-core, owner-decisions-2026-12-01-nexus-cards, owner-decisions-2026-12-09-d03-acceptance, owner-decisions-2026-11-26-release-order]
supersedes: []
claims:
  - {id: k2-waits-for-taste-lab, evidence_kind: decision, checked_at: 2026-12-09}
  - {id: k2-questions-kept-open, evidence_kind: decision, checked_at: 2026-12-09}
---

# Owner decision: K2 waits for the Taste Lab selection (9 December 2026)

On 9 December 2026 the integrator put thirteen questions on K2 to the owner, each with a recommended option. The owner
answered the first and kept the others open: "K2's work all waits until I have finished the Taste Lab selection, so it
is not done now. Record the questions above; I keep my choice for now."

## 1. K2 waits for the reduced Taste Lab selection

- None of K2's work starts until the owner has finished the reduced Taste Lab round, step 1 of the
  [K2 plan](../../progress/1.0/k2-plan.md) ([the round](../../progress/1.0/taste-lab-reduced-plan.md)).
- This answers the first question, whether to start now the parts of K2 that need no owner machine (the backend
  inventory, each K2 line's plan and the art preparation): not now.

## 2. The questions the owner keeps open

They go on K2's opening card once the Taste Lab selection is done, with the recommended option first, as the K2 plan
says under "Open for K2's opening card". They are recorded as they were asked.

2. **How the art work splits.** Recommended: the art preparation that does not depend on run 1 is done on sample
   data, in parallel with wiring round 1 and with no paid API: the two theme families and their scene looks, the
   icons, the motion table, the sound table and the learning text. The art and refinement step then keeps the
   landing, the refinement and the frame-rate gate. Other option: all art starts after run 1.
3. **Funding of the two formal runs.** Recommended: the subscription, as ADR-D03's acceptance runs used; Gemini
   assists within its GBP 35 pool; no paid API, and the USD 300 ceiling step stays unset. Other option: the API on
   Opus at effort max, as the order of 27 November wrote.
4. **ADR-D03's two open results.** Recommended:
   - The acceptance run's 19 of 21 test units completed counts as a pass. The two units not completed were blocked by
     two product defects, in the star template and in macro recording, which are in K2's first round of fixes.
   - The Jumble test of whether a solver finds the features (26 of 30 found) is no longer an ADR-D03 gate; a new test
     after K2 replaces it.
5. **Four works that no step holds yet.** Recommended:
   - The Jumble research's last three rounds (about 110 machine hours) start after wiring round 1, in parallel with
     the art, on free runners first; any GCP spend is asked separately.
   - Fable's reduced mathematical review runs after wiring round 2.
   - The second batch of performance gate rows joins the art step's final frame-rate run, so that the owner sits once.
   - The five-day living test goes into stage 3 as a long-session run.
6. **One Esc with a preview open and a task in the background.** Recommended: close the innermost transient surface
   first, then discard the preview, and only when there is neither, prepare to stop the task.
7. **Whether the twist radial menu can be edited.** Recommended: no; it lists every legal twist of the gripped cap.
   The owner's own saved menus stay editable, for example "View and display" on V held.
8. **A left drag that starts on a selected piece.** Recommended: it drags out a reference to that piece, and a left
   drag elsewhere rotates the 3D view as before. The current build already does this, so the owner may answer after
   trying it in ADR-D03's device sitting. Other option: a left drag always rotates the view.
9. **Ctrl with a left drag.** Recommended: it stays pan (the owner's choice of 1 December 2026), and a twist takes
   only Ctrl with a click. Other option: Ctrl with a drag on a gripped piece may also commit a twist.
10. **Letter shortcuts act only in the view under the pointer.** Recommended: yes. It removes at the root the
    shortcuts that typing without focus fired in both of ADR-D03's acceptance runs.
11. **Tabbed docks and the fifth layout, Gallery.** They conflict with the rule of one panel per column. Recommended:
    keep both, and change the rule at the second UI/UX freeze round to allow tabs. Other option: back to one panel
    per column, without Gallery.
12. **Scene materials: fog, glow, edge brightness and edge width.** Recommended: in K2 the render core draws these
    four, measured through the frame-rate gate with the six core changes accepted the same day
    ([decision](owner-decisions-2026-12-09-k2-render-core.md)); a scene look that fails the gate loses that effect.
    Other option: 1.0's themes ship without these four, and the three scene looks differ only by background and
    palette.
13. **The new slot names and the 49 draft commands.** Recommended: accept every new slot name that ADR-D02 and
    ADR-D03 proposed, frozen at the second UI/UX freeze round. The draft commands are gone through one by one in
    wiring round 1: those the interface uses become commands, and the others are removed.

## Readings and notes (the integrator's, not rulings)

- ADR-D03's device sitting belongs to ADR-D03, not to K2, and stays as planned: it runs before K2's wiring
  ([decision](owner-decisions-2026-12-09-d03-acceptance.md)).
- Three items the integrator settles itself wait with K2: the layout storage format, which the integrator writes;
  whether the missed clicks on the orbit strip come from the product or from the test tool, found in wiring round 1;
  and the Jumble's seat keys, for which a proposal without key conflicts goes to the owner at wiring time.
