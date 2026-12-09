---
id: owner-decisions-2026-12-09-d03-acceptance
type: decision
status: verified
visibility: public
summary: Owner decisions of 9 December 2026 on ADR-D03's acceptance - after the first acceptance run caught 35% of the planted defects (bar 80%), the owner chose a re-run on a new sealed list; the D03 budget cap rose from USD 40 to USD 50 so the re-run could start; the re-run caught 44% (8 of 18), and 19 of 21 units completed; the owner accepted ADR-D03 with the catch rate below its bar as a recorded exception, the issues the runs showed go to K2's wiring round 1, and the device sitting still stands before the wiring starts; the owner then froze ADR-D03 with its build as it stands, the sitting staying open by record; the sitting walks only the checks that need real input, the look-only checks move to K2's wiring round 1, and ADR-D02's open PresentMon reruns join it.
related: [owner-decisions-2026-12-07-adr-d03-a4, owner-decisions-2026-12-06-d03-run-and-language, owner-decisions-2026-11-30-sprint, owner-decisions-2026-11-26-release-order]
supersedes: []
claims:
  - {id: d03-rerun-chosen, evidence_kind: decision, checked_at: 2026-12-09}
  - {id: d03-cap-usd-50, evidence_kind: decision, checked_at: 2026-12-09}
  - {id: d03-accepted-with-catch-exception, evidence_kind: decision, checked_at: 2026-12-09}
  - {id: d03-issues-to-k2-round-1, evidence_kind: decision, checked_at: 2026-12-09}
  - {id: d03-frozen, evidence_kind: decision, checked_at: 2026-12-09}
  - {id: d03-sitting-scope, evidence_kind: decision, checked_at: 2026-12-09}
---

# Owner decisions on ADR-D03's acceptance and freeze (9 December 2026)

**How the decisions came about.** ADR-D03's acceptance is the learning-curve solve test
([plan](../../progress/1.0/adr-d03-plan.md), section 7). Its bar is that agents find at least 80% of the planted
defects, with false alarms counted. Twenty-one agent units play the shell's fixtures on a GCP Windows Spot instance,
two attempts each. A separate writer seals the defects, and the same writer judges the findings. The sealed lists,
the seeds, the batches and the judged results stay in the private record.

## 1. The first acceptance run and the re-run

- **First run, 8 December 2026**, on sealed list 4.
  - It caught 6 of 17 planted defects that the units met: 35%.
  - Its issues A1 to A15 were fixed in #521.
  - The owner then chose a re-run on a new sealed list, the recommended option of the D03-exit card.
- **Re-run, 9 December 2026**, on sealed list 5, build `8d036ab73`. It ran on a T4 instance.
  - Every planted unit started.
  - It made 31 attempts with 26 answers. No attempt failed to build or run.
  - It caught 8 of 18 planted defects: 44%, with 18 false alarms. The boundary count passed.
  - 19 of the 21 units completed their task. The two that did not (the star-template and macro-recording fixtures)
    were stopped by the product issues R8 and R9 below.
  - Most misses were small changes in places the units' tasks did not lead the agents to look.

## 2. The budget cap

The D03 ledger counts each run's worst case, not its billed cost. After the first run it held USD 37.98, so the
re-run's four-hour worst case (USD 6.12) was refused at the USD 40 cap. The owner raised the cap to USD 50 (#522). The
ledger now holds USD 44.10. Each VM deletes itself when its suite ends, so a run is billed for about an hour.

## 3. ADR-D03 is accepted, with one exception

The owner accepted ADR-D03 on the results above. The catch rate stayed below its 80% bar in both runs, and the owner
recorded this as an exception instead of running a third time.

- **The device sitting still stands.** The owner's sitting on the device checks what headless runs cannot. K2's
  wiring starts after it passes.
- **The issues the runs showed go to K2's wiring round 1** ([K2 plan](../../progress/1.0/k2-plan.md), step 3). Each is
  fixed as a product defect with a test, never by coaching the agents:
  - R1. One plain click on a rail cell switches the orbit and unsets the roles, with no confirmation and no undo.
  - R2. The rail does not mark unknown-frame orbits, and "unknown" gives no reason.
  - R3. Set Target with no position still names a Target the program picks.
  - R4. Typed characters with no field focused fall through to global keys.
  - R5. In the buffer flow, Enter on a typed role drops the role. A refused call is echoed as if it ran, in a
    different spelling from the hint.
  - R6. The palette hint's example position is one task's answer. It changes before any further agent run.
  - R7. F1 is labelled as contextual help but opens the palette.
  - R8. The star-template flow:
    - "Check full effect" is not built.
    - A Library macro is only selected, and nothing leads to the active phase.
    - The template is folded away.
    - Commit with no preview fails silently.
    - The sample macros share one effect signature.
  - R9. The macro-recording flow:
    - There is no visible way to make one's own preview.
    - "Save as macro" gives no reason when it is unavailable.
    - The recording rows are unavailable while the session reads as recording.
  - R10. Smaller text and state issues:
    - The History buttons are not built.
    - Library and History rows are cut short.
    - Settings rows show internal token ids.
    - A layout echo names a different tab.
    - Gallery is marked "(rearranged)" when nothing was rearranged.
    - The cap labels and their sum are wrong.

## 4. ADR-D03 freezes

Later the same day the owner decided, in Chinese (translated here): "Freeze D03."

- **ADR-D03 is frozen** (d03-frozen), with its build as it stands on main. That is the product code of `8d036ab73`
  (#521), which the re-run played. The pull requests after it (#522 and the record of this page) changed only the
  cloud tools and the records.
  - The two outside reviews before the freeze ran on 8 December 2026: Codex on GPT-6.2 Astra, one round, and Gemini.
    Their fixes are recorded in the [build framework](../../progress/1.0/adr-d03-build-framework.md), sections 12.10
    and 12.11.
  - ADR-D03's framework items and slot names enter UI/UX freeze round 2 with K2, as the ADR states.
- **What stays open by record**, as at ADR-D02's freeze:
  - **The device sitting.** It covers rows 1 to 84 of the framework's sections 2 ("GS") and 12.6. It runs on the
    owner's machine before K2's wiring starts. A row that fails there goes to K2 as a fix with a test; it does not
    reopen the freeze. Its scope is in section 5.
  - **R1 to R10.** They go to K2's wiring round 1, as in section 3.
  - **The run harness.** It still files the answers of the three screen-judged fixtures under the screen findings,
    not under their units. K2 fixes this before its run 1.

**What this page does not do.** It changes no frozen text of another ADR and admits no Windows/DirectX or performance
result; those come only from the device sitting. It does not lower the bar of K2's own runs: run 2 still has to pass
the first time ([K2 plan](../../progress/1.0/k2-plan.md)).

## 5. The device sitting's scope

The sitting's runner is `tools/perf/d03/sitting.py` ([README](../../../tools/perf/d03/README.md)). Its first count
had 68 of the 84 rows checked by hand, about 3.5 to 4 hours at the keyboard. Asked how to run the hand part, the owner
chose, in Chinese (translated here), "only the rows that need this machine's feel (recommended)" (d03-sitting-scope).
The owner also asked that ADR-D02's open PresentMon reruns join the same sitting.

- **Walked by hand on the owner's machine:** the 57 hand parts that need real Windows input or feel. That covers the
  mouse, the keys, dragging, hovering, zoom and pan, Esc, typing, the radial menus, resizing by hand, the keyboard-only
  row 2, and the timing of a response. The runner estimates about 2 h 45 min at the keyboard.
- **Moved to K2's wiring round 1:** the 26 hand parts that only look. They check text, labels, layout, marks, colours
  or the state after a command. K2 checks them from capture-workflow screenshots, with a Gemini pre-check, and the
  owner sees the flagged ones. The runner lists them as moved, not as not run.
- **Unattended, in the same sitting:**
  - the scripted rows;
  - D03's gate rows 11, 24 and 13's pan, as harness rows D11, D24 and D13 of `renderer/shell/gate_d02.py`, scored by
    PresentMon against the unchanged bars;
  - ADR-D02's reruns under [R5](../../architecture/1.0/renderer/ADR-R01-R5-jumble-rows.md), section 4. They cover
    R5's rows 1 to 3 (scenes G4, G5, G6, G7, G10 and G11), three cold runs each.
- **Left out, with the reason recorded:**
  - R5's row 4 (G1, G9, G8) waits for D02-18 in K2.
  - R5's row 5 has no geometry.
  - Row 1's script, `d03-a-history`, does not exist, because the History buttons are not built (R10).

## The rule-file pins

The briefing is an input of the format packet, so its pin is refreshed under FP.1:
- `docs/development-guide/AGENT_BRIEFING.md`, SHA-256
  `77c323cbbe46678e6c11786205a4a287f0513c2ff4e1ffa5a96c87025c1e244c` to
  `01505a2ed51b5aba24e5477e0cd54aa18904bbfcc4c76039633fb750218b7b02`;
- `input_commit`, `94a4fe3863c4b89b2ee4d1cda9547d79511440d1` to `fcd762b0a2524ccaa8022cecbded648e82985a35`, the last commit that edits it.

The packet cites none of the edited lines. The candidate files, `candidate_sha256` and every other pin are unchanged.
