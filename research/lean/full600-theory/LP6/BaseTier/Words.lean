import Mathlib

set_option linter.style.header false in
/-!
# LP6 L3: base-tier entries on words, protection and orbits

Source of every ruling: `rust/c600-check/policy/base-tier-v1.json` on the LP6 branch (B0). Each
theorem names the entry and quotes the part of its `lean` field that it proves.

## The model

Slots `S` and letters `L`. Each letter acts on the slots by a permutation `act a` (its generator's
slot permutation), and `inv a` is the inverse letter. A word is a chronological list of letters: the
first letter acts first, so the net map of `a :: w` is `wordAct w * act a` (`σ_r`, "the product of
w(r)'s generator permutations in chronological order", entries `frame_image` and `effect`).

A state is a labelling `ℓ : Equiv.Perm S`: `ℓ s` is the home slot of the sticker that slot `s` holds
(row `labels`); the solved state is `1`. A word `w` moves the sticker at `s` to `wordAct w s`, so
after `w` the labelling is `ℓ * (wordAct w)⁻¹` (entry `net_check`: "end label ℓ(σ_r⁻¹(s))").
-/

namespace LP6.BaseTier

variable {S L : Type*}

/-- Letters with their slot permutations and inverses. -/
structure Letters (S L : Type*) where
  act : L → Equiv.Perm S
  inv : L → L
  act_inv : ∀ a, act (inv a) = (act a)⁻¹

namespace Letters

variable (M : Letters S L)

/-- The net map `σ_w` of a chronological word. -/
def wordAct : List L → Equiv.Perm S
  | [] => 1
  | a :: w => wordAct w * M.act a

/-- The inverse word: the letters reversed, each inverted (the code's `inverse`). -/
def invWord (w : List L) : List L := (w.map M.inv).reverse

@[simp] theorem wordAct_nil : M.wordAct [] = 1 := rfl

theorem wordAct_cons (a : L) (w : List L) : M.wordAct (a :: w) = M.wordAct w * M.act a := rfl

theorem wordAct_append (u v : List L) : M.wordAct (u ++ v) = M.wordAct v * M.wordAct u := by
  induction u with
  | nil => simp
  | cons a u ih => rw [List.cons_append, wordAct_cons, ih, wordAct_cons, mul_assoc]

theorem wordAct_invWord (w : List L) : M.wordAct (M.invWord w) = (M.wordAct w)⁻¹ := by
  induction w with
  | nil => simp [invWord]
  | cons a w ih =>
    have : M.invWord (a :: w) = M.invWord w ++ [M.inv a] := by simp [invWord]
    rw [this, wordAct_append, ih]
    simp only [wordAct_cons, wordAct_nil, one_mul, M.act_inv, mul_inv_rev]

theorem length_invWord (w : List L) : (M.invWord w).length = w.length := by simp [invWord]

/-! ### `words.power` -/

/-- `power(w, n)`: `w` written out `n` times for `n > 0`, `w⁻¹` written out `−n` times for `n < 0`,
the empty word for `n = 0`, with no cancellation. -/
def power (w : List L) : ℤ → List L
  | (n : ℕ) => (List.replicate n w).flatten
  | Int.negSucc n => (List.replicate (n + 1) (M.invWord w)).flatten

theorem wordAct_replicate (w : List L) (n : ℕ) :
    M.wordAct (List.replicate n w).flatten = M.wordAct w ^ n := by
  induction n with
  | zero => simp
  | succ n ih =>
    rw [List.replicate_succ', List.flatten_append, wordAct_append, ih]
    simp [pow_succ']

theorem length_replicate_flatten (w : List L) (n : ℕ) :
    (List.replicate n w).flatten.length = n * w.length := by
  induction n with
  | zero => simp
  | succ n ih => rw [List.replicate_succ, List.flatten_cons, List.length_append, ih]; ring

/-- **`words.power`** ("length (power w n) = |n| · length w"). -/
theorem length_power (w : List L) (n : ℤ) : ((M.power w n).length : ℤ) = |n| * w.length := by
  cases n with
  | ofNat n => simp [power]
  | negSucc n =>
    have habs : |Int.negSucc n| = (n : ℤ) + 1 := by
      rw [Int.negSucc_eq, abs_neg]; exact abs_of_nonneg (by positivity)
    simp only [power, length_replicate_flatten, length_invWord, habs]
    push_cast; ring

/-- **`words.power`** ("power w n acts as the n-th power of w's action"). -/
theorem wordAct_power (w : List L) (n : ℤ) : M.wordAct (M.power w n) = M.wordAct w ^ n := by
  cases n with
  | ofNat n => simp [power, wordAct_replicate]
  | negSucc n =>
    simp only [power, wordAct_replicate, wordAct_invWord, zpow_negSucc, inv_pow]

/-! ### `recipes.star_word` -/

/-- `star_word(S, R, D)`: the literal word `S⁻¹ R⁻¹ D R S`, with no cancellation. -/
def starWord (Sw R Dw : List L) : List L := M.invWord Sw ++ M.invWord R ++ Dw ++ R ++ Sw

/-- **`star_word`** ("its action is the conjugate of D's action by the word R ++ S"). -/
theorem wordAct_starWord (Sw R Dw : List L) :
    M.wordAct (M.starWord Sw R Dw) =
      M.wordAct (R ++ Sw) * M.wordAct Dw * (M.wordAct (R ++ Sw))⁻¹ := by
  simp only [starWord, wordAct_append, wordAct_invWord, mul_inv_rev, mul_assoc]

/-- **`star_word`** ("its length is 2|S| + 2|R| + |D|"). -/
theorem length_starWord (Sw R Dw : List L) :
    (M.starWord Sw R Dw).length = 2 * Sw.length + 2 * R.length + Dw.length := by
  simp only [starWord, List.length_append, length_invWord]; ring

/-! ### `word_keys.key` and `word_keys.same_word` -/

/-- One swap of adjacent letters that the independence relation `I` relates. -/
inductive Swap (I : L → L → Prop) : List L → List L → Prop
  | swap (u v : List L) (a b : L) : I a b → Swap I (u ++ a :: b :: v) (u ++ b :: a :: v)

/-- Trace equivalence `~_I`: the equivalence generated by such swaps. -/
def TraceEquiv (I : L → L → Prop) : List L → List L → Prop := Relation.EqvGen (Swap I)

/-- The pinned relation `full-disjoint-support/1` relates only letters whose generators move disjoint
slot sets. -/
def DisjointSupport (I : L → L → Prop) : Prop := ∀ a b, I a b → (M.act a).Disjoint (M.act b)

theorem wordAct_swap {I : L → L → Prop} (hI : M.DisjointSupport I) {x y : List L}
    (h : Swap I x y) : M.wordAct x = M.wordAct y := by
  cases h with
  | swap u v a b hab =>
    simp only [wordAct_append, wordAct_cons, mul_assoc]
    rw [← mul_assoc (M.act b) (M.act a), ← (hI a b hab).commute.eq, mul_assoc]

/-- **`word_keys.key`** ("since I only relates letters with disjoint slot supports, x ~_I y implies
that x and y act identically on every state"). -/
theorem wordAct_of_traceEquiv {I : L → L → Prop} (hI : M.DisjointSupport I) {x y : List L}
    (h : TraceEquiv I x y) : M.wordAct x = M.wordAct y := by
  induction h with
  | rel x y h => exact M.wordAct_swap hI h
  | refl => rfl
  | symm x y _ ih => exact ih.symm
  | trans x y z _ _ ih₁ ih₂ => exact ih₁.trans ih₂

/-- **`word_keys.same_word`** ("same_word x y = true → ∀ s, s·x = s·y"), for any key with the
pinned key's defining property: `key w ~_I w`. So `key x = key y` gives `x ~_I key x = key y ~_I y`. -/
theorem same_word_act {I : L → L → Prop} (hI : M.DisjointSupport I) (key : List L → List L)
    (hkey : ∀ w, TraceEquiv I (key w) w) {x y : List L} (h : key x = key y) (ℓ : Equiv.Perm S) :
    ℓ * (M.wordAct x)⁻¹ = ℓ * (M.wordAct y)⁻¹ := by
  have hx := M.wordAct_of_traceEquiv hI (hkey x)
  have hy := M.wordAct_of_traceEquiv hI (hkey y)
  rw [← hx, ← hy, h]

theorem length_of_traceEquiv {I : L → L → Prop} {x y : List L} (h : TraceEquiv I x y) :
    x.length = y.length := by
  induction h with
  | rel x y h => cases h; simp
  | refl => rfl
  | symm x y _ ih => exact ih.symm
  | trans x y z _ _ ih₁ ih₂ => exact ih₁.trans ih₂

/-- **`word_keys.same_word`** ("the converse fails, since x = a a⁻¹ and the empty word act identically
but have different keys"). -/
theorem same_word_converse_fails (I : L → L → Prop) (a : L) :
    M.wordAct [a, M.inv a] = M.wordAct [] ∧ ¬ TraceEquiv I [a, M.inv a] [] := by
  refine ⟨?_, fun h => by simpa using length_of_traceEquiv h⟩
  simp [wordAct, M.act_inv]

/-! ### Protection: `protection.strict_check`, `protection.net_check` and the `protection` row -/

/-- A lock: pairs `(s, λ)` of a slot and the label it must keep. -/
def Holds (Lk : List (S × S)) (ℓ : Equiv.Perm S) : Prop := ∀ p ∈ Lk, ℓ p.1 = p.2

/-- The state after a word from `ℓ`. -/
def after (ℓ : Equiv.Perm S) (w : List L) : Equiv.Perm S := ℓ * (M.wordAct w)⁻¹

/-- **`net_check`** ("conflicts = the s in L with ℓ(σ_r⁻¹ s) ≠ λ"): the lock holds after the word
exactly when no pair of the lock is a conflict. -/
theorem holds_after_iff [DecidableEq S] (Lk : List (S × S)) (ℓ : Equiv.Perm S) (w : List L) :
    Holds Lk (M.after ℓ w) ↔ (Lk.filter fun p => decide (ℓ ((M.wordAct w)⁻¹ p.1) ≠ p.2)) = [] := by
  rw [List.filter_eq_nil_iff]
  simp [Holds, after]

/-- One step of the strict check: if the lock holds at `ℓ`, it holds after the letter `a` exactly when
`a` moves no slot of the lock ("labels are distinct": `ℓ` is a bijection). -/
theorem holds_step (Lk : List (S × S)) (ℓ : Equiv.Perm S) (h : Holds Lk ℓ) (a : L) :
    Holds Lk (ℓ * (M.act a)⁻¹) ↔ ∀ p ∈ Lk, M.act a p.1 = p.1 := by
  unfold Holds
  constructor
  · intro h' p hp
    have h1 := h' p hp
    have h2 := h p hp
    simp only [Equiv.Perm.coe_mul, Function.comp_apply] at h1
    have : (M.act a)⁻¹ p.1 = p.1 := ℓ.injective (h1.trans h2.symm)
    calc M.act a p.1 = M.act a ((M.act a)⁻¹ p.1) := by rw [this]
      _ = p.1 := by simp
  · intro h' p hp
    have : (M.act a)⁻¹ p.1 = p.1 := by
      rw [Equiv.Perm.inv_eq_iff_eq]; exact (h' p hp).symm
    simp only [Equiv.Perm.coe_mul, Function.comp_apply, this]
    exact h p hp

/-- The state after the length-`k` prefix of `w`. -/
def prefixState (ℓ : Equiv.Perm S) (w : List L) (k : ℕ) : Equiv.Perm S := M.after ℓ (w.take k)

theorem prefixState_succ (ℓ : Equiv.Perm S) (w : List L) (k : ℕ) (hk : k < w.length) :
    M.prefixState ℓ w (k + 1) = M.prefixState ℓ w k * (M.act (w.get ⟨k, hk⟩))⁻¹ := by
  unfold prefixState after
  rw [List.take_add_one, List.getElem?_eq_getElem hk, Option.toList_some, wordAct_append,
    wordAct_cons, wordAct_nil, one_mul, mul_inv_rev, mul_assoc]
  rfl

/-- **`strict_check`** ("refused_prefix = 0 if L fails at the head, else the least k ≥ 1 with
supp(m_k) ∩ slots(L) ≠ ∅ (labels are distinct)"): when the lock holds at the head, it holds at every
prefix of length at most `k` exactly when none of the first `k` letters moves a slot of the lock. So
the first failing prefix is the first letter whose support meets the lock's slots. -/
theorem holds_prefixes_iff (Lk : List (S × S)) (ℓ : Equiv.Perm S) (h0 : Holds Lk ℓ) (w : List L) :
    ∀ k, (hk : k ≤ w.length) → ((∀ j ≤ k, Holds Lk (M.prefixState ℓ w j)) ↔
      ∀ (i : ℕ) (hi : i < k), ∀ p ∈ Lk, M.act (w.get ⟨i, by omega⟩) p.1 = p.1) := by
  intro k
  induction k with
  | zero =>
    intro _
    simp only [Nat.le_zero, forall_eq, Nat.not_lt_zero, IsEmpty.forall_iff, implies_true,
      iff_true]
    simpa [prefixState, after] using h0
  | succ k ih =>
    intro hk
    have ihk := ih (by omega)
    constructor
    · intro hall i hi p hp
      have hprev : ∀ j ≤ k, Holds Lk (M.prefixState ℓ w j) := fun j hj => hall j (by omega)
      rcases Nat.lt_succ_iff_lt_or_eq.1 hi with hi | rfl
      · exact ihk.1 hprev i hi p hp
      · have hs := hall (i + 1) le_rfl
        rw [M.prefixState_succ ℓ w i (by omega)] at hs
        exact (M.holds_step Lk _ (hprev i le_rfl) _).1 hs p hp
    · intro hlet j hj
      have hprev := ihk.2 fun i hi => hlet i (by omega)
      rcases Nat.lt_succ_iff_lt_or_eq.1 (Nat.lt_succ_of_le hj) with hj | rfl
      · exact hprev j (by omega)
      · rw [M.prefixState_succ ℓ w k (by omega)]
        exact (M.holds_step Lk _ (hprev k le_rfl) _).2 (hlet k (by omega))

/-- **`strict_check`** ("Strict(L, w) ↔ refused_prefix = −1"): the lock holds at every prefix of the
word exactly when it holds at the head and no letter moves a slot of the lock. -/
theorem strict_iff (Lk : List (S × S)) (ℓ : Equiv.Perm S) (w : List L) :
    (∀ j ≤ w.length, Holds Lk (M.prefixState ℓ w j)) ↔
      Holds Lk ℓ ∧ ∀ a ∈ w, ∀ p ∈ Lk, M.act a p.1 = p.1 := by
  constructor
  · intro h
    have h0 : Holds Lk ℓ := by simpa [prefixState, after] using h 0 (Nat.zero_le _)
    refine ⟨h0, fun a ha p hp => ?_⟩
    obtain ⟨i, hi, rfl⟩ := List.getElem_of_mem ha
    exact (M.holds_prefixes_iff Lk ℓ h0 w w.length le_rfl).1 h i hi p hp
  · rintro ⟨h0, h⟩
    exact (M.holds_prefixes_iff Lk ℓ h0 w w.length le_rfl).2
      fun i hi p hp => h _ (List.getElem_mem _) p hp

/-! ### Orbits: `orbits.orbit_catalogue`, the `orbits` and `replay` rows, `macros.macro_report` -/

/-- Every generator maps the slots of each orbit onto themselves. -/
def OrbitInvariant {O : Type*} (orbit : S → O) : Prop := ∀ a s, orbit (M.act a s) = orbit s

theorem orbit_wordAct {O : Type*} {orbit : S → O} (h : M.OrbitInvariant orbit) (w : List L)
    (s : S) : orbit (M.wordAct w s) = orbit s := by
  induction w generalizing s with
  | nil => rfl
  | cons a w ih => rw [wordAct_cons, Equiv.Perm.coe_mul, Function.comp_apply, ih, h]

theorem orbit_wordAct_inv {O : Type*} {orbit : S → O} (h : M.OrbitInvariant orbit) (w : List L)
    (s : S) : orbit ((M.wordAct w)⁻¹ s) = orbit s := by
  have h2 : M.wordAct w ((M.wordAct w)⁻¹ s) = s := by simp
  rw [← M.orbit_wordAct h w ((M.wordAct w)⁻¹ s), h2]

/-- **`orbit_catalogue`, `orbits`** ("every generator maps the positions of each orbit onto
themselves, so orbit_catalogue O is the same at every state"): at every state reached from the
solved state by a word, the sticker in each slot belongs to that slot's orbit. -/
theorem orbit_label {O : Type*} {orbit : S → O} (h : M.OrbitInvariant orbit) (w : List L)
    (s : S) : orbit (M.after 1 w s) = orbit s := by
  simp only [after, one_mul]
  exact M.orbit_wordAct_inv h w s

/-- **`replay`, `macro_report`** ("each orbit's slot set is invariant under every generator, so
refused_prefix = the least k ≥ 1 with supp(m_k) ∩ slots(Π) ≠ ∅"): at every state reached by a word,
a letter moves a sticker of an orbit in `Π` exactly when it moves a slot of such an orbit, a test that
does not depend on the state. -/
theorem moves_orbit_iff {O : Type*} {orbit : S → O} (h : M.OrbitInvariant orbit) (Prot : Set O)
    (w : List L) (a : L) :
    (∃ s, M.act a s ≠ s ∧ orbit (M.after 1 w s) ∈ Prot) ↔ ∃ s, M.act a s ≠ s ∧ orbit s ∈ Prot := by
  simp only [M.orbit_label h]

end Letters

end LP6.BaseTier
