# Principle record: `linalg`

Generated from the record file (D0, EV5.3); edit the record, not this page.

- Record file: [`docs/progress/1.0/principle-records/linalg.json`](../../../docs/progress/1.0/principle-records/linalg.json) (`df4ae5b8b4e13f743ae45bda1483259f006f1a5c0c483600ffec4ada24ab71f8`)
- Module reference: [`linalg`](../reference/linalg.md)
- Tool: library
- Format: `c600-principle-record-draft` version 1
- Admission: current: complete, bound to this module and written against its current decomposition

A record supplies the means of understanding a tool's principle. It does not certify that anyone understands it (EV5.3, EV5.16), and a cited statement's word is that statement's word only.

## Specification

- Entry: rank_f2
  - Function: the rank over F2 of the integer rows, read modulo 2
  - Inputs: rows: List<List<Int>>
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: Nat
  - Puzzle: any: the entry reads no puzzle state; the instance's matrix is a plain example, not puzzle data
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L6
  - Domain: every rectangular integer matrix
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the answer is one value, never an empty collection
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope: The evidence covers its recorded matrices; the lemma covers every matrix over the field. Integers are read modulo the field's prime, so a value outside 0 to p - 1 is its residue.
- Entry: solve_f2
  - Function: rank, solvability and one solution x of rows · x = rhs over F2
  - Inputs: rows: List<List<Int>>; rhs: List<Int>
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: record {rank, solution, solvable}
  - Puzzle: any: the entry reads no puzzle state; the instance's matrix is a plain example, not puzzle data
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L6
  - Domain: every rectangular integer matrix with a right-hand side of its height
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer: An empty solution goes with solvable = false: the system has no solution over F2.
  - Negative scope: solvable = false means no x over F2 solves the system; it asserts nothing about which states twists reach.
  - Outside scope: The evidence covers its recorded matrices; the lemma covers every matrix over the field. Integers are read modulo the field's prime, so a value outside 0 to p - 1 is its residue.
- Entry: rank_f5
  - Function: the rank over F5 of the integer rows, read modulo 5
  - Inputs: rows: List<List<Int>>
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: Nat
  - Puzzle: any: the entry reads no puzzle state; the instance's matrix is a plain example, not puzzle data
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L6
  - Domain: every rectangular integer matrix
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the answer is one value, never an empty collection
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope: The evidence covers its recorded matrices; the lemma covers every matrix over the field. Integers are read modulo the field's prime, so a value outside 0 to p - 1 is its residue.
- Entry: solve_f5
  - Function: rank, solvability and one solution x of rows · x = rhs over F5
  - Inputs: rows: List<List<Int>>; rhs: List<Int>
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: record {rank, solution, solvable}
  - Puzzle: any: the entry reads no puzzle state; the instance's matrix is a plain example, not puzzle data
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L6
  - Domain: every rectangular integer matrix with a right-hand side of its height
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer: An empty solution goes with solvable = false: the system has no solution over F5.
  - Negative scope: solvable = false means no x over F5 solves the system; it asserts nothing about which states twists reach.
  - Outside scope: The evidence covers its recorded matrices; the lemma covers every matrix over the field. Integers are read modulo the field's prime, so a value outside 0 to p - 1 is its residue.

## Justification

- Kind: lemma
  - Statement: Gaussian elimination over a prime field keeps the row space and the solution set
  - Text: Swapping rows, scaling a row by a nonzero element and subtracting a multiple of one row from another keep the row space and the solution set; in echelon form the rank is the number of pivots and the system is solvable when no row reads 0 = c with c nonzero.
  - Evidence:
    - Path: rust/c600-library/tests/ct_lb1_01.rs
    - Sha256: f91ff19a795e497c598d7509c974345187ada1646e111f0d15c79c62be67f1cc
    - Basis: exact_computation
    - Check: producer
    - Label: LB1 ranks and solutions against an independent elimination (LP2 test)

## Worked instance

- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Level: L6
- Input:
  - Rows:
    - Item:
      - 1
      - 2
    - Item:
      - 3
      - 4
  - Rhs:
    - 1
    - 1
  - Source: a plain example matrix over F5; it comes from no correction library and is no correction combination
- Expected:
  - Claim: rank_f5
    - Value: 2
    - From step: 2
  - Claim: solvable
    - Value: true
    - From step: 3
  - Claim: solution
    - Value:
      - 4
      - 1
    - From step: 4
- Fixture: rust/c600-docs/tests/ct_lb6_01.rs::fixture_linalg

## By hand

- Step map:
  - Map:
    - Node: linalg.rank_f5
      - Statement: Gaussian elimination over a prime field keeps the row space and the solution set
      - Step: step 2
    - Node: linalg.consistent_f5
      - Statement: Gaussian elimination over a prime field keeps the row space and the solution set
      - Step: step 3
    - Node: linalg.solve_f5
      - Statement: Gaussian elimination over a prime field keeps the row space and the solution set
      - Step: step 4
  - Unmapped nodes:
    - base:And
    - base:ExactAdd
    - base:ExactEq
    - base:ExactLess
    - base:FieldInverse
    - base:FieldMul
    - base:FieldSub
    - base:Index
    - base:Length
    - base:Not
    - base:Or
    - base:Push
    - base:Repeat
    - base:Residue
    - base:ToField(F2)
    - base:ToField(F5)
    - linalg.augmented
    - linalg.consistent_f2
    - linalg.eliminate_f2
    - linalg.eliminate_f5
    - linalg.field_rows_f2
    - linalg.field_rows_f5
    - linalg.minus_multiple_f2
    - linalg.minus_multiple_f5
    - linalg.pivot_at
    - linalg.pivot_row_f2
    - linalg.pivot_row_f5
    - linalg.rank_f2
    - linalg.reduce_f2
    - linalg.reduce_f5
    - linalg.scaled_f2
    - linalg.scaled_f5
    - linalg.solution_f2
    - linalg.solution_f5
    - linalg.solve_f2
    - linalg.swap_f2
    - linalg.swap_f5
    - linalg.width
  - Unmapped steps:
    - step 1
- Reason:
  - Statement: Gaussian elimination over a prime field keeps the row space and the solution set
  - Idea: Elimination keeps what the rows span and what solves the equations while making the matrix triangular; the rank is the number of pivots.
  - Terms: none
- Failure:
  - Hypothesis: the modulus is a prime, so every nonzero element has an inverse
    - Outcome: counterexample modulo 4, which is not a field: 2·x = 1 has no solution although 2 is nonzero, so elimination's division step fails
- Not meant: A rank or a solution over F2 or F5 asserts nothing about which states twists reach (the catalogue row's note). The instance is a plain example: it is no correction combination, and the program never shows a combination of corrections for a target (owner, 22 October 2026, O6 (b)).
- Givens:
  - Name: row 1
    - Value:
      - 1
      - 2
    - Leaf: input named by the caller
  - Name: row 2
    - Value:
      - 3
      - 4
    - Leaf: input named by the caller
  - Name: right-hand side
    - Value:
      - 1
      - 1
    - Leaf: input named by the caller
- Steps:
  - Check: Over F5, subtract 3 times row 1 from row 2: [3 - 3, 4 - 6] = [0, -2] = [0, 3], and the right-hand side becomes 1 - 3 = -2 = 3. The matrix is triangular with pivots 1 and 3, both nonzero.
    - Result: true
  - Check: Two nonzero pivots: rank 2.
    - Result: 2
  - Check: Rank 2 on 2 unknowns: every right-hand side has a solution.
    - Result: true
  - Check: 3·x1 = 3, so x1 = 1; x0 + 2·1 = 1, so x0 = -1 = 4 in F5. Check: 4 + 2 = 6 = 1 and 3·4 + 4 = 16 = 1.
    - Result:
      - 4
      - 1
- Prerequisites:
  - Terms:
    - f5
  - Records: none
- Leaf specs:
  - None: the decomposition reaches no kernel leaf: the module is pure (LG3.2), so every part of it is a base part of the IR

## Binding

- Source sha256: 479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107
- Closure sha256: 925f2cd0875f66fa09250659f357177d2f5186972b0b24b85386d51c0ec4e0ed
- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Decomposition sha256: d309b4ac02ea093ab0e349e5f7f5683dd44bde5ee1e1fb5cd030f432ff72b087
- Statements:
  - Gaussian elimination over a prime field keeps the row space and the solution set

## Review

Reviewed by the mathematician on 23 November 2026 (EV5.1, LP4-11) at 1775302f: the derivation's steps, the reason, the failure example and what an answer does not mean. It found M1 (blocker: the instance came from the correction library and solved for a correction combination, against the owner's O6 (b)), fixed in c152350f with a plain example matrix over F5 whose entries are all givens. The mathematician's scoped re-check of 23 November 2026 confirmed the fix: the elimination holds mod 5 and no correction rows are left. The leaf specifications and test paths are engineering bindings and were not part of the review.

## Entries

- rank_f2
- solve_f2
- rank_f5
- solve_f5

## Level

L6
