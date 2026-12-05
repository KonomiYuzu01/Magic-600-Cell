-- UNBUILT DRAFT: not yet checked by Lean; see LP6/README.md "What a build must confirm".
import Mathlib

set_option linter.style.header false in
/-!
# LP6 L1: the floor N_c ≥ |In_c − Out_c|

Sources:

* the floor as LQ2's base tier reads it: `docs/wiki/decisions/owner-decisions-2026-11-26-lq2.md`,
  decision 5 ("State-dependent facts are N_c with its floor"), and the rim fields
  `N_c, In_c, Out_c, A_c, F_c, at_floor` that the base tier's own tools read through `rim_summary`
  (`rust/c600-jumble/src/observe/cuts.rs`, `Rim`, on the LP6 branch);
* the definition of the rim sets and of N_c: `research/jumbling/theory/restoration.md`, section 2
  ("Rim sets", "Definition");
* the floor and its invariance under the cap's own twists: `research/jumbling/manual/02-descent.md`,
  section 2.1 ("It never changes In_c or Out_c, so no twist of this cap alone can bring N_c below
  the floor |In_c − Out_c|") and the release check in `cuts.rs` ("the floor changed under a twist at
  the cap" is an error).

Two readings are formalized.

1. **The code's counts** (`Code`). `cuts.rs` counts each occupied cut cell of a cap by an occupancy
   code `occ` (0: both sides held, 1: only the lower side, 2: only the upper side):
   `n_in += (occ ≠ 1)`, `n_out += (occ ≠ 2)`, `aligned += (occ = 0)`, and sets
   `N_c = n_in + n_out − 2·aligned`, `F_c = |n_in − n_out|`, `at_floor = (N_c = F_c)`.
   `Code.floor_le_n` proves `F_c ≤ N_c` for every list of codes (codes other than 0, 1, 2 included,
   so no input validity is assumed), and `Code.n_sub_floor` gives the exact gap.
2. **The theory's sets** (`Rim`). For a cap `c` and each domain `D`, `In_D(c)` and `Out_D(c)` are
   finite sets of cut cells; `In_c = Σ_D |In_D|`, `Out_c = Σ_D |Out_D|`,
   `A_c = Σ_D |In_D ∩ Out_D|` and `N_c = Σ_D |In_D △ Out_D|`. `Rim.nC_eq` proves the manual's
   `N_c = In_c + Out_c − 2·A_c`, `Rim.floor_le_nC` the floor, and `Rim.floor_le_nC_twists` that no
   sequence of twists of the cap alone brings N_c below the floor of the starting state.

The twist is modelled as restoration.md section 2 and M2 describe it: the twist carries the inside
pieces rigidly by `g` and leaves the outside pieces in place. Inside cells of domain `D` become inside
cells of domain `g·D` (a bijection of the domains, `e`), each moved by an injective map of the cut
cells (`σ D`), and the outside sets do not change. That the geometry realizes a twist in this form
is a hypothesis of the model (it is how `cuts.rs`'s `score` computes N_c after a twist), not a
theorem here.
-/

namespace LP6.Floor

/-! ## The code's counts -/

namespace Code

/-- The counts of `cuts.rs`'s `Rim`: `n_in`, `n_out` and `aligned`. -/
structure Counts where
  nIn : ℤ
  nOut : ℤ
  aligned : ℤ

/-- `Rim::add`: one cut cell with occupancy code `occ` (0 both sides held, 1 only the lower,
2 only the upper). -/
def add (r : Counts) (occ : ℕ) : Counts where
  nIn := r.nIn + if occ ≠ 1 then 1 else 0
  nOut := r.nOut + if occ ≠ 2 then 1 else 0
  aligned := r.aligned + if occ = 0 then 1 else 0

/-- `rim_of`: the counts of a cap's cut cells, from zero. -/
def rimOf (cells : List ℕ) : Counts := cells.foldl add ⟨0, 0, 0⟩

/-- `Rim::n`: `N_c = In_c + Out_c − 2·A_c`. -/
def n (r : Counts) : ℤ := r.nIn + r.nOut - 2 * r.aligned

/-- `Rim::floor`: `F_c = |In_c − Out_c|`. -/
def floor (r : Counts) : ℤ := |r.nIn - r.nOut|

/-- `Rim::fields`' `at_floor`. -/
def atFloor (r : Counts) : Prop := n r = floor r

/-- The invariant of the fold: `0 ≤ aligned ≤ n_in` and `aligned ≤ n_out`. -/
def Inv (r : Counts) : Prop := 0 ≤ r.aligned ∧ r.aligned ≤ r.nIn ∧ r.aligned ≤ r.nOut

theorem inv_add {r : Counts} (h : Inv r) (occ : ℕ) : Inv (add r occ) := by
  obtain ⟨h0, h1, h2⟩ := h
  unfold Inv add
  by_cases ha : occ = 0
  · subst ha; simp; omega
  · by_cases hb : occ = 1
    · subst hb; simp; omega
    · by_cases hc : occ = 2
      · subst hc; simp; omega
      · simp [ha, hb, hc]; omega

theorem inv_foldl (cells : List ℕ) : ∀ {r : Counts}, Inv r → Inv (cells.foldl add r) := by
  induction cells with
  | nil => intro r h; simpa using h
  | cons a l ih => intro r h; simpa using ih (inv_add h a)

theorem inv_rimOf (cells : List ℕ) : Inv (rimOf cells) :=
  inv_foldl cells (by unfold Inv; simp)

/-- **L1, code form.** For every list of occupancy codes, `F_c ≤ N_c`. -/
theorem floor_le_n (cells : List ℕ) : floor (rimOf cells) ≤ n (rimOf cells) := by
  obtain ⟨h0, h1, h2⟩ := inv_rimOf cells
  unfold floor n
  rw [abs_sub_le_iff]
  constructor <;> omega

/-- The exact gap: `N_c − F_c = 2·(min(In_c, Out_c) − A_c)`, so `N_c` is at its floor exactly when
the aligned cells are all the cells of the smaller side. -/
theorem n_sub_floor (cells : List ℕ) :
    n (rimOf cells) - floor (rimOf cells) =
      2 * (min (rimOf cells).nIn (rimOf cells).nOut - (rimOf cells).aligned) := by
  unfold floor n
  rcases le_total (rimOf cells).nIn (rimOf cells).nOut with h | h
  · rw [min_eq_left h, abs_of_nonpos (by omega)]; ring
  · rw [min_eq_right h, abs_of_nonneg (by omega)]; ring

theorem atFloor_iff (cells : List ℕ) :
    atFloor (rimOf cells) ↔
      (rimOf cells).aligned = min (rimOf cells).nIn (rimOf cells).nOut := by
  unfold atFloor
  have := n_sub_floor cells
  constructor <;> intro h <;> linarith

end Code

/-! ## The theory's rim sets -/

/-- The rim of one cap at one configuration (restoration.md section 2): for each domain `D`, the cut
cells whose upper chamber holds a piece of `D` inside the cap (`In D`), and those whose lower
chamber holds a piece of `D` outside the cap or the core (`Out D`). -/
structure Rim (Dom Cell : Type*) [DecidableEq Cell] where
  In : Dom → Finset Cell
  Out : Dom → Finset Cell

namespace Rim

variable {Dom Cell : Type*} [Fintype Dom] [DecidableEq Cell]

/-- `In_c = Σ_D |In_D(c)|`. -/
def inC (X : Rim Dom Cell) : ℕ := ∑ D, (X.In D).card

/-- `Out_c = Σ_D |Out_D(c)|`. -/
def outC (X : Rim Dom Cell) : ℕ := ∑ D, (X.Out D).card

/-- `A_c = Σ_D |In_D(c) ∩ Out_D(c)|`: the cells held on both sides by one domain. -/
def aC (X : Rim Dom Cell) : ℕ := ∑ D, (X.In D ∩ X.Out D).card

/-- restoration.md's definition: `N_c = Σ_D |In_D(c) △ Out_D(c)|`. -/
def nC (X : Rim Dom Cell) : ℕ := ∑ D, (symmDiff (X.In D) (X.Out D)).card

/-- `|I △ O| + 2·|I ∩ O| = |I| + |O|`. -/
theorem card_symmDiff_add (I O : Finset Cell) :
    (symmDiff I O).card + 2 * (I ∩ O).card = I.card + O.card := by
  have hs : symmDiff I O = (I \ O) ∪ (O \ I) := rfl
  have hd : Disjoint (I \ O) (O \ I) := disjoint_sdiff_sdiff
  rw [hs, Finset.card_union_of_disjoint hd]
  have h1 := Finset.card_sdiff_add_card_inter I O
  have h2 := Finset.card_sdiff_add_card_inter O I
  rw [Finset.inter_comm O I] at h2
  omega

/-- The manual's formula (02-descent.md section 2.1): `N_c = In_c + Out_c − 2·A_c`. -/
theorem nC_add (X : Rim Dom Cell) : X.nC + 2 * X.aC = X.inC + X.outC := by
  unfold nC aC inC outC
  rw [Finset.mul_sum, ← Finset.sum_add_distrib, ← Finset.sum_add_distrib]
  exact Finset.sum_congr rfl fun D _ => card_symmDiff_add _ _

theorem nC_eq (X : Rim Dom Cell) : (X.nC : ℤ) = X.inC + X.outC - 2 * X.aC := by
  have := X.nC_add
  omega

theorem aC_le_inC (X : Rim Dom Cell) : X.aC ≤ X.inC :=
  Finset.sum_le_sum fun D _ => Finset.card_le_card Finset.inter_subset_left

theorem aC_le_outC (X : Rim Dom Cell) : X.aC ≤ X.outC :=
  Finset.sum_le_sum fun D _ => Finset.card_le_card Finset.inter_subset_right

/-- **L1.** The floor: `N_c ≥ |In_c − Out_c|` (02-descent.md section 2.1; `cuts.rs`'s `F_c`). -/
theorem floor_le_nC (X : Rim Dom Cell) : |(X.inC : ℤ) - X.outC| ≤ X.nC := by
  have h := X.nC_add
  have hi := X.aC_le_inC
  have ho := X.aC_le_outC
  rw [abs_sub_le_iff]
  constructor <;> omega

/-- The face match (02-descent.md section 2.1, "The test"): when one twist aligns every inside face
(`A_c = In_c`), then `In_c ≤ Out_c` and `N_c = Out_c − In_c`, the floor. So a cap with
`In_c > Out_c` cannot pass. -/
theorem faceMatch (X : Rim Dom Cell) (h : X.aC = X.inC) :
    X.inC ≤ X.outC ∧ (X.nC : ℤ) = X.outC - X.inC := by
  have h1 := X.nC_add
  have h2 := X.aC_le_outC
  constructor <;> omega

/-- A twist of the cap (restoration.md section 2, M2): the inside cells of domain `D` become inside
cells of domain `e D` (`e` is `D ↦ g·D`), moved by the injective map `σ D` of the cut cells; the
outside sets stay. -/
def twist (X : Rim Dom Cell) (e : Dom ≃ Dom) (σ : Dom → Cell ↪ Cell) : Rim Dom Cell where
  In D := (X.In (e.symm D)).map (σ (e.symm D))
  Out := X.Out

/-- A twist of the cap never changes `In_c` (02-descent.md section 2.1). -/
theorem inC_twist (X : Rim Dom Cell) (e : Dom ≃ Dom) (σ : Dom → Cell ↪ Cell) :
    (X.twist e σ).inC = X.inC := by
  unfold inC twist
  simp only [Finset.card_map]
  exact Equiv.sum_comp e.symm (fun D => (X.In D).card)

/-- A twist of the cap never changes `Out_c` (02-descent.md section 2.1). -/
theorem outC_twist (X : Rim Dom Cell) (e : Dom ≃ Dom) (σ : Dom → Cell ↪ Cell) :
    (X.twist e σ).outC = X.outC := rfl

/-- A sequence of twists of one cap, applied in order. -/
def twists (X : Rim Dom Cell) : List ((Dom ≃ Dom) × (Dom → Cell ↪ Cell)) → Rim Dom Cell
  | [] => X
  | t :: ts => (X.twist t.1 t.2).twists ts

theorem inC_twists (X : Rim Dom Cell) (ts : List ((Dom ≃ Dom) × (Dom → Cell ↪ Cell))) :
    (X.twists ts).inC = X.inC ∧ (X.twists ts).outC = X.outC := by
  induction ts generalizing X with
  | nil => exact ⟨rfl, rfl⟩
  | cons t ts ih =>
    obtain ⟨h1, h2⟩ := ih (X.twist t.1 t.2)
    exact ⟨h1.trans (X.inC_twist t.1 t.2), h2.trans (X.outC_twist t.1 t.2)⟩

/-- **L1, the floor under the cap's own twists.** No sequence of twists of the cap alone brings
`N_c` below the floor `|In_c − Out_c|` of the starting configuration, and the floor itself does not
change (02-descent.md section 2.1; the release check of `cuts.rs`). -/
theorem floor_le_nC_twists (X : Rim Dom Cell) (ts : List ((Dom ≃ Dom) × (Dom → Cell ↪ Cell))) :
    |((X.twists ts).inC : ℤ) - (X.twists ts).outC| = |(X.inC : ℤ) - X.outC| ∧
      |(X.inC : ℤ) - X.outC| ≤ (X.twists ts).nC := by
  obtain ⟨h1, h2⟩ := X.inC_twists ts
  have h := (X.twists ts).floor_le_nC
  rw [h1, h2] at h ⊢
  exact ⟨rfl, h⟩

end Rim

end LP6.Floor
