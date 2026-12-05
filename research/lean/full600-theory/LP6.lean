-- UNBUILT DRAFT: not yet checked by Lean; see LP6/README.md "What a build must confirm".
import LP6.Floor
import LP6.RepairList
import LP6.BaseTier.Words
import LP6.BaseTier.Linalg

/-!
# LP6's narrow Lean line, items L1 to L3

Proofs that the 1.0 language product's boundary policy relies on (LP6 plan, sections 1 and 5).

* `LP6.Floor` (L1): the floor `N_c ≥ |In_c − Out_c|` that LQ2's base tier reads as a state-dependent
  fact, in the code's counts and in the theory's rim sets, and its invariance under the cap's own
  twists.
* `LP6.RepairList` (L2): the facts behind the repair list of 17 October 2026.
* `LP6.BaseTier.*` (L3): the stated facts of the base-tier entries of
  `rust/c600-check/policy/base-tier-v1.json` that this library proves; `README.md` lists the
  entries left open.
-/
