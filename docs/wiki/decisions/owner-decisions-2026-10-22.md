---
id: owner-decisions-2026-10-22
type: decision
status: verified
visibility: public
summary: Owner answers of 22 October 2026, given for now - every recommended option of the re-plan and of design-table topic DT-J1; schedule option B with the 2.5 freeze at about stage day 34; the branch-only jumbling records come to main; ENG-0J starts; W-J runs in the renderer selection; design-table card limits; a one-off NumPy install in the cloud session for EN2's J1 tests; and an owner exception to the review rule for finding EN2A-002-R2 of pull request #124.
related: [owner-decisions-2026-10-02, owner-decisions-2026-10-03, owner-decisions-2026-10-09-jumbling, owner-decisions-2026-10-17-jumbling-pr, owner-decisions-2026-10-17-repair-pairs]
supersedes: []
claims:
  - {id: replan-q1-records-to-main, evidence_kind: decision, checked_at: 2026-10-22}
  - {id: replan-q2-eng-0j-starts, evidence_kind: decision, checked_at: 2026-10-22}
  - {id: replan-q3-wj-in-selection, evidence_kind: decision, checked_at: 2026-10-22}
  - {id: replan-q4-option-b, evidence_kind: decision, checked_at: 2026-10-22}
  - {id: dt-j1-batch, evidence_kind: decision, checked_at: 2026-10-22}
  - {id: design-table-card-limits, evidence_kind: decision, checked_at: 2026-10-22}
  - {id: numpy-cloud-session, evidence_kind: decision, checked_at: 2026-10-22}
  - {id: en2a-002-r2-exception, evidence_kind: decision, checked_at: 2026-10-22}
---

# Owner decisions, 22 October 2026: re-plan answers and the DT-J1 batch

The owner gave these answers in chat messages in Chinese, accepting every recommended option "for now"; this page records them in English. The owner may revisit any of them.

## Re-plan

The questions are in section 5 of the [re-plan](../../progress/1.0/replan-2026-10-22.md).

1. **Q1 (a): the branch-only jumbling records come to `main`.** The six decision records, the five handoff pages and the briefing line with the repair-list exception go to `main` in a documentation-only pull request. Draft pull request #112 stays a draft. This changes the [17 October rule](owner-decisions-2026-10-17-jumbling-pr.md) that kept #112's pages off `main` until it merges.
2. **Q2 (a): ENG-0J starts now** on the parts that need no further owner answer. These are EN1 (revision 2, with a proposal for state-contract section 5 through an Astra plan check) and EN2 (the harness and the store).
3. **Q3 (a): the renderer selection runs W-J** on the selected candidate (RH-17).
4. **Q4: option B (cut).**
   - The 2.5 freeze holds 600-cell-Full in full.
   - Jumble enters with its rules, data, interfaces, command rows and renderer feature list. Its look and motion values enter as provisional defaults, which the owner tunes later through an ADR revision.
   - No G-step of 600-cell-Full is waived, and no gate is relaxed.
   - The freeze target moves to about stage day 34.
   - The owner gave no stage day. The count stays at 16, the lower bound on the record, until the owner corrects it.
     Replaced on 3 November 2026: the schedule is set aside; stage day counts and target days do not bind
     ([decision](owner-decisions-2026-11-03.md)).

## Design table

5. **DT-J1 closes on two rounds.** No third round runs.
6. **The DT-J1 batch** (the outcome of [jumble-solver-aids](../../progress/1.0/design-table/topics/jumble-solver-aids.md)):
   - O1 (b): the cap map keeps its fixed layout, with a threshold that the solver sets on N_c or the floor and no default; no sort.
   - O2 (a): the height counts and u are both shown.
   - O3 (b): the covers query takes one cap that the solver names and answers in both directions.
   - O4 (b): the solver's own checks at the named cap are kept for the revision, in the order tried.
   - O5 (a): no unlock lists, existence tests or V search in 1.0.
   - O6 (b): the ν marks and the static table, plus a check of a set of corrections that the solver drafts. The program never shows the combination.
   - O7 (a): the 36 corrections ship as constructions that the solver selects by id. This is the one named exception to the rule that no research word becomes program content, and it extends the 3 October ruling on selected constructions to them.
   - O8 (1): a solve ends on the sticker test. Jumble turns off at N = 0 and ν = 0 through a label checkpoint certified by G = 𝒦, and 600-cell-Full's tools run after the crossing. No separate pose fact is shown. The change to state-contract section 5 goes through EN1's Astra plan check.
   - O9 (a): the repair list opens with no row focused.
   - O10 (b): a repair is committed once, after a preview that the solver can step through twist by twist.
   - O11 (b): each repair row also shows its change in N as a numeral, in a fixed column. This adds one field to the rows that the [17 October exception](owner-decisions-2026-10-17-repair-pairs.md) names.
7. **Card limits from the next topic.** In round 1 each role gives at most six cards. In round 2 each role gives at most four, each answering other cards by ID.

## Tools

8. **NumPy for EN2's J1 tests in the cloud session: option (a).**
   - EN2's tests run the J1 reference engine, which needs NumPy. The allowlisted `engine-python` entry covers Windows only, so an install on Linux is a source outside the allowlist.
   - The owner allowed a one-off install of NumPy 2.3.5 in the cloud session, from the hash-pinned `tools/python/engine.txt`, into a virtual environment outside the repository.
   - The allowlist, the lockfile and the installer are unchanged. The permission covers that session only, not other sessions or machines.
   - Option (b), running J1's checks only on Windows CI or the owner's machine, was not taken. Windows CI still runs them.

## Review

9. **EN2A-002-R2 in pull request #124 (EN2 slice 3): option (a), merge under an owner exception.**
   - EN2A-002-R2 was the new major finding of #124's second scoped verification round: the research centroid cache took the resolved target of a linked cache file. When that target has no `.npy` suffix, `np.save` appends one, so it would have opened a path other than the one checked.
   - Commit `13bec8a` keeps the checked `home_centroids.npy` name. Its regression test, `test_centroid_cache_inside_repository_is_refused` in `tests/test_jumbling_leads_repair.py`, models the link and records the path that `np.save` opens.
   - The review rules allow at most two scoped verification rounds, so no Codex review verified that fix. The owner accepted it under an exception to the review rule, with that regression test as the adjudicating experiment.
   - Options (b), an Astra re-check, and (c), no cache file, were not taken.
   - The exception covers this finding in #124 only. The review rules are unchanged.

## Effect

- **Pages.** The re-plan (section 7), the DT-J1 topic, the design-table protocol, the renderer selection packet E-2.4-05, the renderer experiment plan and the stage 2 schedule record these answers.
- **Next.** The documentation-only pull request of Q1; EN1 and EN2; the next design-table topic, DT-M1.
- **Unchanged.** The human-solve boundary of 2 October 2026 holds, with the exceptions and extensions named above. The research stays stopped.
