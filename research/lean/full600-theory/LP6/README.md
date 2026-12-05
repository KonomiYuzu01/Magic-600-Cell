# LP6: the narrow Lean line, items L1 to L3

**Status: UNBUILT.** Every statement and proof here is a draft that no Lean compiler has checked. The
session that wrote them could not install the Lean toolchain (elan is not on the allowlist,
`tools/toolchain.lock.json`; the owner decides under `AGENTS.md` "Ask the owner"). Nothing here is
evidence until `lake build` and `#print axioms` below have run.

Plan: `docs/progress/1.0/language-lp6-plan.md` on the LP6 branch, sections 1, 5 (L1 to L3) and 7.

## Theorems and sources

| Item | Lean | Statement | Source |
| --- | --- | --- | --- |
| L1 | `LP6.Floor.Code.floor_le_n` | `F_c ≤ N_c` for the counts `cuts.rs` makes from any list of occupancy codes | LQ2 decision 5; `rust/c600-jumble/src/observe/cuts.rs` `Rim` |
| L1 | `LP6.Floor.Code.n_sub_floor`, `atFloor_iff` | `N_c − F_c = 2·(min(In_c, Out_c) − A_c)`; `at_floor` exactly when `A_c = min(In_c, Out_c)` | the same |
| L1 | `LP6.Floor.Rim.nC_eq` | `N_c = In_c + Out_c − 2·A_c` with `N_c = Σ_D |In_D △ Out_D|` | `research/jumbling/theory/restoration.md` §2; manual `02-descent.md` §2.1 |
| L1 | `LP6.Floor.Rim.floor_le_nC` | `|In_c − Out_c| ≤ N_c` | manual §2.1 |
| L1 | `LP6.Floor.Rim.faceMatch` | `A_c = In_c` gives `In_c ≤ Out_c` and `N_c = Out_c − In_c` | manual §2.1, "The test" |
| L1 | `LP6.Floor.Rim.inC_twist`, `outC_twist`, `floor_le_nC_twists` | a twist of the cap keeps `In_c`, `Out_c` and the floor; no sequence of the cap's own twists goes below the floor | manual §2.1; `cuts.rs` release check |
| L2 | `LP6.RepairList.Locality.threeTwist_delta`, `lowers_of_delta` | under M2 (a hypothesis), the code's `delta` is the exact change of N, so a listed pair lowers N | decision of 17 October 2026; manual §2.3; restoration.md M2 |
| L2 | `LP6.RepairList.mem_repairList` | a row is listed exactly when its delta is negative | decision, "How it applies"; `cuts.rs` `repair_list` |
| L2 | `LP6.RepairList.repairList_eq_nil_iff` | the list is empty exactly when no pair at the cap lowers N | decision |
| L2 | `LP6.RepairList.pairs_repairList`, `pairs_repairList_congr` | the listed pairs come in enumeration order (x, then d); the order depends on the deltas only through their sign | decision, "No ranking" |
| L2 | `LP6.RepairList.descent_length_le` | a chain of N-lowering steps from X has at most N(X) steps | restoration.md M4 |
| L3 | `LP6.BaseTier.Linalg.rankMod_reindex` | rank mod p is invariant under row permutations | `base-tier-v1.json` `rank_f2`, `rank_f5` |
| L3 | `LP6.BaseTier.Linalg.mulVec_eq_sum_columns`, `solutions_eq_add_ker`, `card_ker`, `card_solutions` | a solution is a combination of the corrections giving b; solutions are `x + ker M`, `p^(n − rank M)` of them | `solve_f2`, `solve_f5` |
| L3 | `LP6.BaseTier.Letters.length_power`, `wordAct_power` | `|power w n| = |n|·|w|`, action `σ_w^n` | `words.power` |
| L3 | `LP6.BaseTier.Letters.wordAct_starWord`, `length_starWord` | `S⁻¹R⁻¹DRS` acts as the conjugate of D by `R ++ S`; length `2|S| + 2|R| + |D|` | `recipes.star_word` |
| L3 | `LP6.BaseTier.Letters.wordAct_of_traceEquiv`, `same_word_act`, `same_word_converse_fails` | trace-equivalent words act identically; equal keys give equal action; `a a⁻¹` and `[]` act alike but are not equivalent | `word_keys.key`, `word_keys.same_word` |
| L3 | `LP6.BaseTier.Letters.holds_after_iff` | a lock holds after r exactly when the conflict list is empty | `protection.net_check`, row `protection` |
| L3 | `LP6.BaseTier.Letters.holds_step`, `holds_prefixes_iff`, `strict_iff` | the first failing prefix is the first letter moving a lock slot; Strict ↔ no such letter | `protection.strict_check`, row `protection` |
| L3 | `LP6.BaseTier.Letters.orbit_wordAct`, `orbit_label`, `moves_orbit_iff` | generator-invariant orbits stay invariant under every word; a letter moves a sticker of a protected orbit exactly when it moves a slot of one, whatever the state | `orbits.orbit_catalogue`, rows `orbits`, `replay`; `macros.macro_report` |

## Hypotheses (not proved here)

- restoration.md M2 (locality) is the field `Locality.locality`.
- A twist of the cap is modelled as a bijection of the domains with injective cell maps on the inside
  sets and unchanged outside sets (restoration.md §2, M2; `cuts.rs` `score`).
- Generator orbit invariance (`OrbitInvariant`) and disjoint supports of independent letters
  (`DisjointSupport`) are hypotheses about the model.

## Open

- The ranks of the 36 correction rows (34 over F2, 2 over F5): computed in Rust, not proved.
- `seeds.stage_order` (Kahn order), `guarded_setups.setups_for` and the `setups` row (table data),
  the `trees` entries (2-adic valuation, icosian tree), `quadratic.sign_q5` and `compare_q5`
  (they rest on the exact arithmetic primitives), `structure.compare`.
- The link from restoration.md's rim sets to the code's occupancy codes (both readings are stated,
  separately).

## What a build must confirm

1. Install elan and `leanprover/lean4:v4.36.0`, then run `lake exe cache get` and `lake build` in
   `research/lean/full600-theory`. All three libraries, `LP6` included, build with no errors and no
   `sorry`.
2. Run `#print axioms` on every theorem in the table above. Only `propext`, `Classical.choice` and
   `Quot.sound` may appear.
3. Mathlib names that drafting could not check, the most likely fixes:
   - `Finset.card_union_of_disjoint`;
   - `Matrix.rank_submatrix`, `Matrix.submatrix_map`;
   - `Module.natCard_eq_pow_finrank`, `Module.finrank_fintype_fun_eq_card`;
   - `List.chain'_cons`, `List.filter_eq_nil_iff`;
   - `Int.abs_negSucc`, `zpow_negSucc`.
