-- UNBUILT DRAFT: not yet checked by Lean; see LP6/README.md "What a build must confirm".
import Mathlib

set_option linter.style.header false in
/-!
# LP6 L2: the facts behind the repair list of 17 October 2026

Sources:

* the decision: `docs/wiki/decisions/owner-decisions-2026-10-17-repair-pairs.md` ("How it applies":
  the pairs `(x, d)`, each with its `y` and `z`, listed when the repair lowers N; an empty list says
  that no pair at that cap lowers N; no ranking, a neutral order by `x` in menu order, then by `d`);
* the method: `research/jumbling/manual/02-descent.md` section 2.3 ("The check": the change of N is
  the sum of three own-cut changes) and `research/jumbling/theory/restoration.md` section 2, M2
  (locality) and M4 (descents never cycle);
* the code: `repair_list` in `rust/c600-jumble/src/observe/cuts.rs` on the LP6 branch.

What is proved here, and what is a hypothesis:

* **M2 is a hypothesis.** restoration.md proves it from the geometry of the cuts (inside and outside
  pieces touch only on the cut; the twist moves the inside rigidly). It is the field `locality` of
  `Locality`, as the `Jumbling` library states earlier-stage results as hypotheses. From it,
  `threeTwist_delta` proves that the code's `delta`, the sum of the three own-cut changes, is the exact
  change of N, so a listed pair lowers N (`lowers_of_delta`).
* **The list.** `repairList` is the completed list of `repair_list`: for each non-identity item `x` of
  the cap's menu in the pinned order and each meeting cap `d` in cap-ID order, the pair's outcome is
  read, and a row `(x, d, y, z, delta)` is kept when `delta < 0`. The outcome itself (`y` and `z` best
  by the pinned tie rule, or no delta when a cap is blocked or closed) is an input. The theorems say
  that a row is listed exactly when its delta is negative (`mem_repairList`), that the list is empty
  exactly when no pair lowers N (`repairList_eq_nil_iff`), and that the order of the listed pairs is
  the enumeration order, which depends on the deltas only through their sign, so the list ranks
  nothing (`pairs_repairList`, `pairs_repairList_congr`).
* **Descent.** Every kept step lowers N, a natural number, so a descent of kept steps from `X` has at
  most `N(X)` steps (`descent_length_le`, restoration.md M4's argument).

Not formalized: the cancellation and budget stops (a stopped list has no rows and claims nothing),
and the measured counts of the decision (1 to 11 and 1 to 61 pairs), which are measurements.
-/

namespace LP6.RepairList

/-! ## Locality and the exact change of N -/

/-- The jumbled puzzle as M2 sees it: states `S`, caps `Cap`, twists `G`; the total misalignment
`N`, the misalignment `Nc c` of each cap, the twist `(c, g)` and the admissibility of a cap. -/
structure Locality (S Cap G : Type*) where
  N : S → ℕ
  Nc : Cap → S → ℕ
  twist : Cap → G → S → S
  admissible : Cap → S → Prop
  /-- restoration.md M2: for an admissible twist `(c, g)`,
  `N((c, g)X) − N(X) = N_c((c, g)X) − N_c(X)`. -/
  locality : ∀ c g s, admissible c s →
    (N (twist c g s) : ℤ) - N s = (Nc c (twist c g s) : ℤ) - Nc c s

namespace Locality

variable {S Cap G : Type*} (P : Locality S Cap G)

/-- The code's `delta` for a repair `(c, x)(d, y)(c, z)` from `s`: the change of `N_c` by `x`, of
`N_d` by `y` and of `N_c` by `z`. -/
def delta (s : S) (c d : Cap) (x y z : G) : ℤ :=
  let s1 := P.twist c x s
  let s2 := P.twist d y s1
  let s3 := P.twist c z s2
  ((P.Nc c s1 : ℤ) - P.Nc c s) + ((P.Nc d s2 : ℤ) - P.Nc d s1) + ((P.Nc c s3 : ℤ) - P.Nc c s2)

/-- **L2, the check** (02-descent.md section 2.3; `repair_list`'s "delta is the sum of the three
own-cut changes, which is the exact change of N"). When `c` is admissible at `s`, `d` after `x`, and
`c` after `x` and `y` (the code gives no delta otherwise), `delta` is the change of N. -/
theorem threeTwist_delta (s : S) (c d : Cap) (x y z : G) (hc : P.admissible c s)
    (hd : P.admissible d (P.twist c x s)) (hc' : P.admissible c (P.twist d y (P.twist c x s))) :
    (P.N (P.twist c z (P.twist d y (P.twist c x s))) : ℤ) - P.N s = P.delta s c d x y z := by
  have h1 := P.locality c x s hc
  have h2 := P.locality d y _ hd
  have h3 := P.locality c z _ hc'
  unfold delta
  simp only
  linarith

/-- A listed pair lowers N. -/
theorem lowers_of_delta (s : S) (c d : Cap) (x y z : G) (hc : P.admissible c s)
    (hd : P.admissible d (P.twist c x s)) (hc' : P.admissible c (P.twist d y (P.twist c x s)))
    (hneg : P.delta s c d x y z < 0) :
    P.N (P.twist c z (P.twist d y (P.twist c x s))) < P.N s := by
  have := P.threeTwist_delta s c d x y z hc hd hc'
  omega

end Locality

/-! ## The list -/

variable {X D Y Z : Type*}

/-- The completed list of `repair_list` at a named cap: `items` are the non-identity items of the
cap's menu in the pinned order, `meeting` the admissible misaligned caps meeting it in cap-ID order,
and `outcome x d` the pair's `(y, z, delta)`, or `none` when the pair has no delta. A row is kept when
`delta < 0`. -/
def repairList (items : List X) (meeting : List D) (outcome : X → D → Option (Y × Z × ℤ)) :
    List (X × D × Y × Z × ℤ) :=
  items.flatMap fun x => meeting.filterMap fun d =>
    match outcome x d with
    | some (y, z, δ) => if δ < 0 then some (x, d, y, z, δ) else none
    | none => none

/-- Whether the pair `(x, d)` lowers N: it has a delta and the delta is negative. -/
def Lowers (outcome : X → D → Option (Y × Z × ℤ)) (x : X) (d : D) : Prop :=
  ∃ y z δ, outcome x d = some (y, z, δ) ∧ δ < 0

/-- **L2, soundness and completeness.** A row is listed exactly when `x` is a non-identity item,
`d` a meeting cap, and the pair's outcome has that `y`, `z` and a negative `delta`. -/
theorem mem_repairList (items : List X) (meeting : List D) (outcome : X → D → Option (Y × Z × ℤ))
    (x : X) (d : D) (y : Y) (z : Z) (δ : ℤ) :
    (x, d, y, z, δ) ∈ repairList items meeting outcome ↔
      x ∈ items ∧ d ∈ meeting ∧ outcome x d = some (y, z, δ) ∧ δ < 0 := by
  unfold repairList
  simp only [List.mem_flatMap, List.mem_filterMap]
  constructor
  · rintro ⟨x', hx', d', hd', h⟩
    rcases ho : outcome x' d' with _ | ⟨y', z', δ'⟩
    · rw [ho] at h; simp at h
    · rw [ho] at h
      by_cases hδ : δ' < 0
      · rw [if_pos hδ] at h
        simp only [Option.some.injEq, Prod.mk.injEq] at h
        obtain ⟨rfl, rfl, rfl, rfl, rfl⟩ := h
        exact ⟨hx', hd', ho, hδ⟩
      · rw [if_neg hδ] at h; simp at h
  · rintro ⟨hx, hd, ho, hδ⟩
    exact ⟨x, hx, d, hd, by rw [ho, if_pos hδ]⟩

/-- **L2, the empty list.** The list is empty exactly when no pair at the cap lowers N
("An empty list says that no pair at that cap lowers N"). -/
theorem repairList_eq_nil_iff (items : List X) (meeting : List D)
    (outcome : X → D → Option (Y × Z × ℤ)) :
    repairList items meeting outcome = [] ↔
      ∀ x ∈ items, ∀ d ∈ meeting, ¬ Lowers outcome x d := by
  constructor
  · intro h x hx d hd ⟨y, z, δ, ho, hδ⟩
    have hm := (mem_repairList items meeting outcome x d y z δ).2 ⟨hx, hd, ho, hδ⟩
    rw [h] at hm
    simp at hm
  · intro h
    rw [List.eq_nil_iff_forall_not_mem]
    rintro ⟨x, d, y, z, δ⟩ hm
    obtain ⟨hx, hd, ho, hδ⟩ := (mem_repairList items meeting outcome x d y z δ).1 hm
    exact h x hx d hd ⟨y, z, δ, ho, hδ⟩

open Classical in
/-- **L2, the neutral order.** The listed pairs, in order, are the lowering pairs of the enumeration
by `x` in menu order, then by `d`: the order is the enumeration's and uses no value of `delta`. -/
theorem pairs_repairList (items : List X) (meeting : List D)
    (outcome : X → D → Option (Y × Z × ℤ)) :
    (repairList items meeting outcome).map (fun r => (r.1, r.2.1)) =
      items.flatMap fun x => (meeting.filter fun d => decide (Lowers outcome x d)).map (x, ·) := by
  unfold repairList
  rw [List.map_flatMap]
  congr 1
  funext x
  induction meeting with
  | nil => simp
  | cons d ds ih =>
    rw [List.filterMap_cons, List.filter_cons]
    rcases ho : outcome x d with _ | ⟨y, z, δ⟩
    · have hl : ¬ Lowers outcome x d := by
        rintro ⟨y, z, δ, h, -⟩; rw [ho] at h; simp at h
      simp only [hl, decide_false]
      simpa using ih
    · by_cases hδ : δ < 0
      · have hl : Lowers outcome x d := ⟨y, z, δ, ho, hδ⟩
        simp only [hδ, if_true, hl, decide_true, List.map_cons]
        rw [ih]
      · have hl : ¬ Lowers outcome x d := by
          rintro ⟨y', z', δ', h, h'⟩
          rw [ho] at h
          simp only [Option.some.injEq, Prod.mk.injEq] at h
          obtain ⟨-, -, rfl⟩ := h
          exact hδ h'
        simp only [hδ, if_false, hl, decide_false]
        simpa using ih

/-- **L2, no ranking.** Two outcome tables with the same lowering pairs list the same pairs in the same
order, whatever their deltas. -/
theorem pairs_repairList_congr (items : List X) (meeting : List D)
    (o₁ o₂ : X → D → Option (Y × Z × ℤ)) (h : ∀ x d, Lowers o₁ x d ↔ Lowers o₂ x d) :
    (repairList items meeting o₁).map (fun r => (r.1, r.2.1)) =
      (repairList items meeting o₂).map (fun r => (r.1, r.2.1)) := by
  classical
  rw [pairs_repairList, pairs_repairList]
  congr 1
  funext x
  congr 1
  exact List.filter_congr fun d _ => by simp [h x d]

/-! ## Descent -/

/-- **L2, descent** (restoration.md M4's argument). A sequence of states in which every step lowers
N, as every kept repair does, has at most `N` of its first state steps. -/
theorem descent_length_le {S : Type*} (N : S → ℕ) :
    ∀ (l : List S), l.Chain' (fun a b => N b < N a) → ∀ s ∈ l.head?, l.length ≤ N s + 1
  | [], _, s, hs => by simp at hs
  | [a], _, s, hs => by simp
  | a :: b :: l, h, s, hs => by
    simp only [List.head?_cons, Option.mem_def, Option.some.injEq] at hs
    subst hs
    rw [List.chain'_cons] at h
    have := descent_length_le N (b :: l) h.2 b rfl
    simp only [List.length_cons] at this ⊢
    omega

end LP6.RepairList
