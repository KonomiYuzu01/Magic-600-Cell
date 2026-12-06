# LP6: the narrow Lean line, items L1 to L3

**Status: built** (6 December 2026). `lake build` succeeds for all three libraries with no `sorry`,
`admit`, `native_decide` or new axiom. `#print axioms` on all 54 theorems of `LP6` lists only
`propext`, `Classical.choice` and `Quot.sound` (some fewer); the output is below. No CI job builds
Lean.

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

## Build

- Toolchain: elan 4.1.2 (`elan-x86_64-unknown-linux-gnu.tar.gz` from the v4.1.2 GitHub release,
  SHA-256 `f81c2e48c1588d4612cd2c8851947898a45ac8d72748a07dff3a5694f1cf589b`) and Lean 4.36.0
  (commit `611c117b`, `lean-4.36.0-linux.zip` from the v4.36.0 GitHub release, SHA-256
  `92a996be487b48e1c2f2985be6b150490475c94d02f5a5e26665a9dab780902a`), linked into elan with
  `elan toolchain link` because elan's self-update check could not reach GitHub's release page.
  Lake 5.0.0; Mathlib at the pinned `fc4f59e5`.
- Commands, in `research/lean/full600-theory`: `lake exe cache get`, then `lake build` (167 s with the
  Mathlib cache, building `ArchonFull600Theory`, `Jumbling` and `LP6`).
- Axioms: a file importing `LP6` with `#print axioms` for each theorem, run with `lake env lean`.

## Changes made while building

The proofs were repaired; no proposition's meaning changed. Four statements changed in form only:

- `Linalg.solutions_eq_add_ker` and `card_solutions`: the right-hand side `b` had the wrong type
  (`n → K`); it is now `m → K`, the only type for which `M *ᵥ x = b` is well formed.
- `RepairList.descent_length_le`: `List.Chain'` is named `List.IsChain` in the pinned Mathlib.
- `Letters.holds_prefixes_iff`: the bound `k ≤ w.length` is a named hypothesis, so the index proof
  in the statement can use it.
- `Letters.holds_after_iff`: takes `[DecidableEq S]`, which the conflict filter's `decide` needs.

## Axioms

```text
LP6.Floor.Code.inv_add: [propext, Classical.choice, Quot.sound]
LP6.Floor.Code.inv_foldl: [propext, Classical.choice, Quot.sound]
LP6.Floor.Code.inv_rimOf: [propext, Classical.choice, Quot.sound]
LP6.Floor.Code.floor_le_n: [propext, Classical.choice, Quot.sound]
LP6.Floor.Code.n_sub_floor: [propext, Quot.sound]
LP6.Floor.Code.atFloor_iff: [propext, Classical.choice, Quot.sound]
LP6.Floor.Rim.card_symmDiff_add: [propext, Classical.choice, Quot.sound]
LP6.Floor.Rim.nC_add: [propext, Classical.choice, Quot.sound]
LP6.Floor.Rim.nC_eq: [propext, Classical.choice, Quot.sound]
LP6.Floor.Rim.aC_le_inC: [propext, Classical.choice, Quot.sound]
LP6.Floor.Rim.aC_le_outC: [propext, Classical.choice, Quot.sound]
LP6.Floor.Rim.floor_le_nC: [propext, Classical.choice, Quot.sound]
LP6.Floor.Rim.faceMatch: [propext, Classical.choice, Quot.sound]
LP6.Floor.Rim.inC_twist: [propext, Classical.choice, Quot.sound]
LP6.Floor.Rim.outC_twist: [propext, Classical.choice, Quot.sound]
LP6.Floor.Rim.inC_twists: [propext, Classical.choice, Quot.sound]
LP6.Floor.Rim.floor_le_nC_twists: [propext, Classical.choice, Quot.sound]
LP6.RepairList.Locality.threeTwist_delta: [propext, Classical.choice, Quot.sound]
LP6.RepairList.Locality.lowers_of_delta: [propext, Classical.choice, Quot.sound]
LP6.RepairList.mem_repairList: [propext, Quot.sound]
LP6.RepairList.repairList_eq_nil_iff: [propext, Classical.choice, Quot.sound]
LP6.RepairList.pairs_repairList: [propext, Classical.choice, Quot.sound]
LP6.RepairList.pairs_repairList_congr: [propext, Classical.choice, Quot.sound]
LP6.RepairList.descent_length_le: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Letters.wordAct_nil: [Quot.sound]
LP6.BaseTier.Letters.wordAct_cons: [Quot.sound]
LP6.BaseTier.Letters.wordAct_append: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Letters.wordAct_invWord: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Letters.length_invWord: [propext]
LP6.BaseTier.Letters.wordAct_replicate: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Letters.length_replicate_flatten: [propext]
LP6.BaseTier.Letters.length_power: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Letters.wordAct_power: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Letters.wordAct_starWord: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Letters.length_starWord: [propext]
LP6.BaseTier.Letters.wordAct_swap: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Letters.wordAct_of_traceEquiv: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Letters.same_word_act: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Letters.length_of_traceEquiv: [propext]
LP6.BaseTier.Letters.same_word_converse_fails: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Letters.holds_after_iff: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Letters.holds_step: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Letters.prefixState_succ: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Letters.holds_prefixes_iff: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Letters.strict_iff: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Letters.orbit_wordAct: [Quot.sound]
LP6.BaseTier.Letters.orbit_wordAct_inv: [propext, Quot.sound]
LP6.BaseTier.Letters.orbit_label: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Letters.moves_orbit_iff: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Linalg.rankMod_reindex: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Linalg.mulVec_eq_sum_columns: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Linalg.solutions_eq_add_ker: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Linalg.card_ker: [propext, Classical.choice, Quot.sound]
LP6.BaseTier.Linalg.card_solutions: [propext, Classical.choice, Quot.sound]
```
