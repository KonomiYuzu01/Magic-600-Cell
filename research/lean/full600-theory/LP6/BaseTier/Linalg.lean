-- UNBUILT DRAFT: not yet checked by Lean; see LP6/README.md "What a build must confirm".
import Mathlib

set_option linter.style.header false in
/-!
# LP6 L3: the `linalg` entries of the base tier

Source: `rust/c600-check/policy/base-tier-v1.json` on the LP6 branch (B0), entries `linalg.rank_f2`,
`linalg.rank_f5` (ruled in) and `linalg.solve_f2`, `linalg.solve_f5` (ruled out).

* `rank_f2` and `rank_f5` are ruled in because they return one invariant of the supplied matrix, and
  the elimination's choice of the first nonzero pivot row cannot change it: the rank over `ZMod p` of
  the matrix reduced mod `p` is the same for every order of its rows (`rankMod_reindex`).
* `solve_f2` and `solve_f5` are ruled out by a counterexample: with the corrections' rows as the
  columns of `M` and `b` the part of `ν` in the field, a solution `x` is a combination of corrections
  that produces `ν` (`mulVec_eq_sum_columns`), and the solutions are `x + ker M`, a set of
  `p ^ (n − rank M)` combinations among which the free-unknowns-0 rule selects one
  (`solutions_eq_add_ker`, `card_solutions`).

The specific ranks of the 36 correction rows (34 over F2, 2 over F5, so 4 and `5^34` combinations)
are computed by the Rust library (`c600-library/src/lib.rs:64`) and are not proved here; the
theorems hold for every rank. The elimination code itself is not modelled: the entries' facts are
about the rank and the solution set, which the code's output is specified to be.
-/

namespace LP6.BaseTier.Linalg

variable {m n : Type*} [Fintype m] [Fintype n] [DecidableEq n]

/-- `rank_f2` (`p = 2`) and `rank_f5` (`p = 5`): the rank over `ZMod p` of the integer matrix reduced
mod `p`. -/
noncomputable def rankMod (p : ℕ) [Fact p.Prime] (A : Matrix m n ℤ) : ℕ :=
  (A.map (Int.cast : ℤ → ZMod p)).rank

/-- **`rank_f2`, `rank_f5`** ("the rank is invariant under permutations of M's rows, so the
first-pivot choice does not affect it"). -/
theorem rankMod_reindex (p : ℕ) [Fact p.Prime] (A : Matrix m n ℤ) (e : m ≃ m) :
    rankMod p (A.submatrix e id) = rankMod p A := by
  unfold rankMod
  rw [← Matrix.submatrix_map]
  exact Matrix.rank_submatrix _ e (Equiv.refl n)

variable {K : Type*} [Field K]

/-- **`solve_f2`, `solve_f5`** ("M.mulVec x = b, i.e. Σᵢ xᵢ·rowᵢ = ν"): a solution is a combination
of the columns of `M` (the corrections' rows) that gives `b`. -/
theorem mulVec_eq_sum_columns (M : Matrix m n K) (x : n → K) :
    M *ᵥ x = ∑ j, x j • fun i => M i j := by
  ext i
  simp [Matrix.mulVec, dotProduct, Finset.sum_apply, mul_comm]

/-- **`solve_f2`, `solve_f5`** ("the solution set is x + ker M"). -/
theorem solutions_eq_add_ker (M : Matrix m n K) (b x : n → K) (hx : M *ᵥ x = b) (y : n → K) :
    M *ᵥ y = b ↔ y - x ∈ LinearMap.ker M.mulVecLin := by
  rw [LinearMap.mem_ker, Matrix.mulVecLin_apply, Matrix.mulVec_sub, hx, sub_eq_zero]

/-- The kernel of `M` has `|K| ^ (n − rank M)` elements (rank–nullity). -/
theorem card_ker [Fintype K] [DecidableEq K] (M : Matrix m n K) :
    Nat.card (LinearMap.ker M.mulVecLin) = Fintype.card K ^ (Fintype.card n - M.rank) := by
  have hrn := LinearMap.finrank_range_add_finrank_ker M.mulVecLin
  rw [Module.finrank_fintype_fun_eq_card] at hrn
  have hr : M.rank = Module.finrank K (LinearMap.range M.mulVecLin) := rfl
  rw [Module.natCard_eq_pow_finrank (K := K), Nat.card_eq_fintype_card]
  congr 1
  omega

/-- **`solve_f2`, `solve_f5`** ("|ker M| = 2^(36 − 34) = 4", "5^(36 − 2)"): when `M x = b` has a
solution, it has exactly `|K| ^ (n − rank M)` solutions; with fewer than `n` independent columns the
free-unknowns-0 rule selects one of several combinations. -/
theorem card_solutions [Fintype K] [DecidableEq K] (M : Matrix m n K) (b x : n → K)
    (hx : M *ᵥ x = b) :
    Nat.card {y : n → K // M *ᵥ y = b} = Fintype.card K ^ (Fintype.card n - M.rank) := by
  rw [← card_ker M]
  apply Nat.card_congr
  exact
    { toFun := fun y => ⟨y.1 - x, (solutions_eq_add_ker M b x hx y.1).1 y.2⟩
      invFun := fun z => ⟨z.1 + x, (solutions_eq_add_ker M b x hx _).2 (by simpa using z.2)⟩
      left_inv := fun y => by ext; simp
      right_inv := fun z => by ext; simp }

end LP6.BaseTier.Linalg
