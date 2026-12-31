# The class law of one cap: what one twist does to the left heights

Status: proved here; the exact check is `class_law.py` (`results/class-law.json`). The main formula was already on record as Lemma Φ of [card 6](cards/card-6-blocking-structure.md). The solver agent found it again on its own in the first K2 run (28 and 29 December 2026, unit EJ, jumbled puzzle at height 4), with a proof that treats the lattice and the other places alike. Two reviewers judged its text independently and found no false step. This page is the corrected version, which nobody but its author has reviewed, and [What is new](#what-is-new) says which part adds to the record.

Menu I_a only. The page speaks of left heights. It says nothing about blocked caps or about the misalignment N.

## Words

The model is that of card 6. The left position of a piece is a vertex p of the 5-regular tree, v₀ is the place of the lattice, and the left height is h = d(v₀, p), which is even. A piece is on the lattice exactly when h = 0 (its right position is always v₀).

- For a cap c, Λ is the group of its 60 menu items, T its 12 retained items, and u the class centre of c: a neighbour of v₀ that every item of Λ fixes.
- An item t sends an inside piece from p to t p. Its **class** is the vertex w = t⁻¹v₀.
- Φ is the sum of max(h − 2, 0) over all pieces.
- F is the number of inside pieces of height at least 2 whose branch is not u.
- O is the number of inside pieces of height at least 4 whose branch is u. For a neighbour w ≠ v₀ of u, D(w) is the number of those whose path from v₀ goes through u and then w. So the four numbers D(w) add up to O.
- L is the number of inside lattice pieces, S the number of inside pieces of height 2 in branch u, and P(w) the number of inside pieces at w. So the four numbers P(w) add up to S.

## Statements

Let the cap be clean, at any reachable configuration.

1. **Heights know only the class.** After item t an inside piece has height d(p, t⁻¹v₀), and an outside piece keeps its height. The 60 items form five classes of 12: T (w = v₀), and four classes of jumbles, one for each other neighbour w of u. So the 60 items give at most five tables of heights, and two items of one class give every piece the same height.
2. **Φ.** A retained item leaves Φ unchanged. A jumble of class w changes it by 2F − 2D(w). Over the 48 jumbles the changes add up to 96F − 24·O.
3. **Landing.** A jumble of class w changes the number of lattice pieces by P(w) − L. Over the four classes these changes add up to S − 4L.
4. **The same law without a special place.** For a neighbour w of u let B(w) be the number of inside pieces at distance at least 3 from u whose path from u starts with w. After an item of class w the inside pieces contribute C − 2B(w) to Φ, with one constant C for all five classes, while the outside pieces' contribution stays fixed. Here F = B(v₀), and D(w) = B(w) for w ≠ v₀.

Consequences for one cap, from the two counts F and O alone:

- If O ≤ F, no jumble at this cap lowers Φ.
- If O > 4F, some class lowers Φ, by at least 2⌈O/4⌉ − 2F.
- Four trials, one for each class of jumbles, show everything that the cap can do to the heights.

## Proof

**The place u.** The left factors of Λ are n x n⁻¹ for the unit icosians x, where n is the pole of the cap, and u = n v₀ (card 6: the neighbours of v₀ are the class centres). Every unit icosian fixes v₀, so every item fixes u. Λ modulo scalars is the simple group A₅. It acts on the five neighbours of u, and the action is not trivial: a jumble moves v₀, since otherwise it would keep the lattice. A simple group that acts non-trivially acts faithfully, and A₅ acts faithfully on five points only transitively, with stabilisers of order 12, because it has no subgroup of index 2, 3 or 4. The stabiliser of v₀ is T.

**Statement 1.** The cap is clean, so each piece lies wholly inside or wholly outside. For an inside piece d(v₀, t p) = d(t⁻¹v₀, p), because t keeps distances. The vertices t⁻¹v₀ are the five neighbours of u, each for 12 items.

**Statements 2 and 4.** Let k = d(p, u). It is odd, because h is even and u is next to v₀. For a neighbour w of u, d(p, w) = k − 1 if the path from u to p starts with w, and k + 1 otherwise. For k = 1 the contribution max(d − 2, 0) is 0 in both cases. For k ≥ 3 it is k − 3 or k − 1. Adding over the inside pieces gives C − 2B(w). A retained item has w = v₀ and changes nothing, so a jumble of class w changes Φ by 2B(v₀) − 2B(w). A piece counts in B(v₀) exactly when h = k − 1 ≥ 2 and its path from v₀ does not go through u, which is the definition of F. For w ≠ v₀ it counts in B(w) exactly when h = k + 1 ≥ 4 and its path runs v₀, u, w, which is the definition of D(w). Each class has 12 items, so the sum is 12·(4·2F − 2·O).

**Statement 3.** After an item of class w a piece is on the lattice exactly when p = w. The L lattice pieces of the cap have p = v₀ ≠ w and leave. The pieces at the four vertices w ≠ v₀ are those of height 2 in branch u.

**Consequences.** D(w) ≤ O for every w, and the largest of four numbers that add up to O is at least ⌈O/4⌉. ∎

Nothing here uses the configuration beyond "the cap is clean", so the law holds before each letter of an admissible word.

## Check

`class_law.py` takes random left positions (products of up to eight left factors of menu items) and forms, with exact quaternions, all 60 products at each of the five classes of caps. It compares every height with the statements for a single piece, and the statements for a configuration are sums of these. It tests the law and not the program: whether the program's counts agree is a separate question.

In the program the solver's own script compared the values of Φ with F and O at every one of the 71 open caps that it tried, 60 items each, on three configurations. One of the three holds only heights 0 and 2 and tests little. No cap with both F and O above 0 was among them, so that case rests on the proof and on the check above.

## What is new

| Part | On record before |
| --- | --- |
| Change of Φ for a jumble, 2F − 2D(w) | Lemma Φ, card 6 |
| Lowering items form a coset of 12 | card 6, "Lowering coset" |
| Landing of the pieces at w | Lemma P, [PROOFS-GF.md](../restoration/07-general-family/PROOFS-GF.md) |
| Four representatives stand for the 48 jumbles | `restoration/13-tutorial-runner/scripts/height_descent_experiment.py` |
| **Sum over the jumbles 96F − 24·O** | new |
| **O > 4F suffices for a descent of at least 2⌈O/4⌉ − 2F, and O ≤ F rules one out** | new |
| **Landing sum S − 4L** | new |
| **One formula for all five neighbours of u (statement 4)** | new |

The additions are elementary. Their use is practical: two counts sort the clean caps before a single jumble is tried.

## What it does not give

- **N is not a function of the class.** At one cap two items of the same class changed N by −152 and −34 while the numbers of pieces at heights 0, 2 and 4 changed alike. So choose the class for the heights first, and then one of its 12 items for N.
- It does not say which cap to take, and nothing about caps that are blocked.
- Between O > F and O ≤ 4F the two counts do not decide: the four numbers D(w) are needed.
