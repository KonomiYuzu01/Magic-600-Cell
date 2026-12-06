# Principle record: `quadratic`

Generated from the record file (D0, EV5.3); edit the record, not this page.

- Record file: [`docs/progress/1.0/principle-records/quadratic.json`](../../../docs/progress/1.0/principle-records/quadratic.json) (`c62d14ec9835d5fb4528d02d60f4084d6adb2e340f4aea1628a9b28c524e1827`)
- Module reference: [`quadratic`](../reference/quadratic.md)
- Tool: library
- Format: `c600-principle-record-draft` version 1
- Admission: current: complete, bound to this module and written against its current decomposition

A record supplies the means of understanding a tool's principle. It does not certify that anyone understands it (EV5.3, EV5.16), and a cited statement's word is that statement's word only.

## Specification

- Entry: sign_q5
  - Function: the sign of an exact number a + b√5 with a and b rational: -1, 0 or 1
  - Inputs: x: Q5
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: Int: -1, 0 or 1
  - Puzzle: any: the entry reads no puzzle state; the instance's values are 600-cell-Full's
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L5
  - Domain: every Q5 value
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the answer is one value, never an empty collection
  - Negative scope: -1 means x < 0 exactly, by exact comparison with no rounding.
  - Outside scope: The test evidence covers its recorded numbers; the lemma covers every Q5 value, and nothing lies outside Q5 for the entry's type.
- Entry: compare_q5
  - Function: the sign of x - y: -1 when x < y, 0 when x = y, 1 when x > y
  - Inputs: x, y: Q5
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: Int: -1, 0 or 1
  - Puzzle: any: the entry reads no puzzle state; the instance's values are 600-cell-Full's
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L5
  - Domain: every pair of Q5 values
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the answer is one value, never an empty collection
  - Negative scope: -1 means x < y exactly.
  - Outside scope: The test evidence covers its recorded numbers; the lemma covers every pair of Q5 values.

## Justification

- Kind: lemma
  - Statement: 2 < sqrt(5) < 3, and the sign of a + b sqrt(5) is decided by exact comparison of rationals
  - Text: Since 4 < 5 < 9, 2 < √5 < 3. A number a + b√5 with a and b of the same sign has that sign; with opposite signs its sign is that of the larger of a² and 5b², taken with its own term's sign.
  - Evidence:
    - Path: rust/c600-library/tests/ct_lb1_01.rs
    - Sha256: f91ff19a795e497c598d7509c974345187ada1646e111f0d15c79c62be67f1cc
    - Basis: exact_computation
    - Check: producer
    - Label: LB1 Q5 signs against the kernel (LP2 test)

## Worked instance

- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Level: L5
- Input:
  - Phi:
    - 1
    - 1
    - 2
  - One:
    - 1
    - 0
    - 1
  - One minus phi:
    - 1
    - -1
    - 2
  - Form: [a, b, d] is (a + b sqrt(5)) / d; phi is the golden ratio of the 600-cell's vertex coordinates
- Expected:
  - Claim: compare_phi_one
    - Value: 1
    - From step: 2
  - Claim: sign_one_minus_phi
    - Value: -1
    - From step: 3
- Fixture: rust/c600-docs/tests/ct_lb6_01.rs::fixture_quadratic

## By hand

- Step map:
  - Map:
    - Node: quadratic.compare_q5
      - Statement: 2 < sqrt(5) < 3, and the sign of a + b sqrt(5) is decided by exact comparison of rationals
      - Step: step 2
    - Node: quadratic.sign_q5
      - Statement: 2 < sqrt(5) < 3, and the sign of a + b sqrt(5) is decided by exact comparison of rationals
      - Step: step 3
  - Unmapped nodes:
    - base:ExactAdd
    - base:ExactLess
    - base:ExactMul
  - Unmapped steps:
    - step 1
- Reason:
  - Statement: 2 < sqrt(5) < 3, and the sign of a + b sqrt(5) is decided by exact comparison of rationals
  - Idea: An exact number with a square root of 5 is compared with zero by squaring, never by a decimal approximation, so a sign is never wrong by rounding.
  - Terms: none
- Failure:
  - Hypothesis: the comparison is exact
    - Outcome: weaker conclusion: with a decimal approximation of √5 the sign of a number very close to 0 can come out wrong; only exact arithmetic gives the sign
- Not meant: A sign says nothing about which pose or piece a number belongs to.
- Givens:
  - Name: phi
    - Value: (1 + sqrt(5))/2
    - Leaf: the model's vertex coordinates
  - Name: one
    - Value: 1
    - Leaf: input named by the caller
- Steps:
  - Check: 4 < 5, so 2 < √5.
    - Result: true
  - Check: φ - 1 = (√5 - 1)/2 > (2 - 1)/2 > 0, so compare(φ, 1) = 1.
    - Result: 1
  - Check: 1 - φ = (1 - √5)/2 < (1 - 2)/2 < 0, so its sign is -1.
    - Result: -1
- Prerequisites:
  - Terms:
    - orientation
  - Records: none
- Leaf specs:
  - None: the decomposition reaches no kernel leaf: the module is pure (LG3.2), so every part of it is a base part of the IR

## Binding

- Source sha256: 977355831afcd1ccf94202dbe1adb96177afef4b0b884aedf8f988401d9f3f51
- Closure sha256: e37ce314b5e5a7fc1eb86ebf0bb884e0f5e60026ebb60721137e56c2577d4f7d
- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Decomposition sha256: bf933a9f7d75ea7ffef9ca8d9c57c9d3dd02ba44e1f20b7c2f9d5bf0030e93ce
- Statements:
  - 2 < sqrt(5) < 3, and the sign of a + b sqrt(5) is decided by exact comparison of rationals

## Review

Reviewed by the mathematician on 23 November 2026 (EV5.1, LP4-11) at 1775302f: the derivation's steps, the reason, the failure example and what an answer does not mean; no finding. The leaf specifications and test paths are engineering bindings and were not part of the review.

## Entries

- sign_q5
- compare_q5

## Level

L5
