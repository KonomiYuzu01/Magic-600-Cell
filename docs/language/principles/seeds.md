# Principle record: `seeds`

Generated from the record file (D0, EV5.3); edit the record, not this page.

- Record file: [`docs/progress/1.0/principle-records/seeds.json`](../../../docs/progress/1.0/principle-records/seeds.json) (`b28ae476e67be581f56bfd7391a173b73bb26f86f75a85a8b4738b164a463395`)
- Module reference: [`seeds`](../reference/seeds.md)
- Tool: library
- Format: `c600-principle-record-draft` version 1
- Admission: current: complete, bound to this module and written against its current decomposition

A record supplies the means of understanding a tool's principle. It does not certify that anyone understands it (EV5.3, EV5.16), and a cited statement's word is that statement's word only.

## Specification

- Entry: seed_report
  - Function: a seed's whole effect: its own orbit's pieces and stickers, its collateral orbits and its support
  - Inputs: orbit; seed: a recipe
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: the seed report record
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L2
  - Domain: every orbit and recipe at the head
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the report is one record; an empty collateral list means the seed moves no other orbit
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope: The atlas covers the model's 35 seeds. Rows the caller makes up are outside it: stage_order orders them as given, and its answer then says nothing about the model's seeds.
- Entry: stage_order
  - Function: an order of the given orbits in which each comes before every orbit its seed's collateral moves, with the rows a cycle holds back
  - Inputs: seeds: rows {orbit, collateral}
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: record {cycle, order}
  - Puzzle: any: the entry reads no puzzle state; the instance's values are 600-cell-Full's
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L2
  - Domain: every list of rows
  - Tie rule:
    - None: ties keep the caller's order: the first listed ready row is placed first, never the orbit ID order
  - Empty answer: An empty order goes with an empty input; an empty cycle means every row was placed.
  - Negative scope: A nonempty cycle names the rows no order can place; it says nothing about other seeds.
  - Outside scope: The atlas covers the model's 35 seeds. Rows the caller makes up are outside it: stage_order orders them as given, and its answer then says nothing about the model's seeds.

## Justification

- Kind: lemma
  - Statement: Kahn's argument: in a finite list of rows, repeatedly placing the first listed row with no unplaced predecessor places each row before every row its collateral names, and leaves unplaced exactly the rows on a cycle or held behind one
  - Text: The proof is Kahn's argument (A. B. Kahn, "Topological sorting of large networks", Communications of the ACM 5, 1962). A row is placed only when every row whose collateral names it is placed, so it comes after all of them. Placing a row removes its edges. The rows neither on a cycle nor held behind one form a finite set that holds all their predecessors and has no cycle, so while any of them is unplaced, one of them has no unplaced predecessor; hence every such row is placed. A row on a cycle, or held behind one, always keeps an unplaced predecessor, so it is never placed.
  - Evidence:
    - None: a proof: Kahn's argument, written out in the text; the test below checks finite instances only
- Kind: replay
  - Statement: stage_order places its rows in Kahn's order, first listed ready row first, and lists the rows it cannot place
  - Text: The library's test runs stage_order on listed rows, in order, backwards, with ties, with a cycle, a self-edge and rows held behind a cycle, and compares each answer with Kahn's order. It is exact computation over these finite instances: a check of the module, not a proof of the lemma.
  - Evidence:
    - Path: rust/c600-library/tests/seeds.rs
    - Sha256: 47be73b3fdfcbf0757f6f413e2fe07bbc1a4ea003dd576f012bde7fa4d520262
    - Basis: exact_computation
    - Check: producer
    - Label: LB2 stage order on listed rows, cycles included: exact computation on finite instances (LP3 test)
- Kind: lemma
  - Statement: technical-report@85b1fe6626f1276aac29bbe2d51d7a973eb63934:Triangular stage invariant
  - Text: The technical report's proposition, at the commit that last changed it: with the certified setup and frame coverage, the orientation corrections and an acyclic raw-seed collateral graph, solving every orbit before the orbits its seed's collateral moves keeps each completed orbit solved at later macro boundaries. The next raw seed fixes the completed orbits, since its collateral lies on later orbits, and every conjugate of it by a legal setup fixes them too. It holds at macro boundaries only (Net): during a macro, pieces of completed orbits can move and return.
  - Evidence:
    - Path: research/Full_600cell_Technical_Report.tex
    - Sha256: 484ff58e22f67775dad340c7a83fdee257c67128895b32172d83a13a3883746c
    - Basis: theorem
    - Check: producer
    - Label: Technical report, Proposition 'Triangular stage invariant'

## Worked instance

- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Level: L2
- Input:
  - Rows:
    - Orbit: 30
      - Collateral: none
    - Orbit: 26
      - Collateral:
        - 30
  - Source: assets/seed_atlas.json, orbits 30 and 26
- Expected:
  - Claim: order
    - Value:
      - 26
      - 30
    - From step: 3
  - Claim: cycle
    - Value: none
    - From step: 4
- Fixture: rust/c600-docs/tests/ct_lb6_01.rs::fixture_seeds

## By hand

- Step map:
  - Map:
    - Node: seeds.in_degrees
      - Statement: Kahn's argument: in a finite list of rows, repeatedly placing the first listed row with no unplaced predecessor places each row before every row its collateral names, and leaves unplaced exactly the rows on a cycle or held behind one
      - Step: step 1
    - Node: seeds.first_ready
      - Statement: Kahn's argument: in a finite list of rows, repeatedly placing the first listed row with no unplaced predecessor places each row before every row its collateral names, and leaves unplaced exactly the rows on a cycle or held behind one
      - Step: step 2
    - Node: seeds.released
      - Statement: Kahn's argument: in a finite list of rows, repeatedly placing the first listed row with no unplaced predecessor places each row before every row its collateral names, and leaves unplaced exactly the rows on a cycle or held behind one
      - Step: step 3
    - Node: seeds.unplaced
      - Statement: Kahn's argument: in a finite list of rows, repeatedly placing the first listed row with no unplaced predecessor places each row before every row its collateral names, and leaves unplaced exactly the rows on a cycle or held behind one
      - Step: step 4
  - Unmapped nodes:
    - base:And
    - base:ExactAdd
    - base:ExactEq
    - base:ExactLess
    - base:Index
    - base:Length
    - base:Not
    - base:Or
    - base:Push
    - base:Repeat
    - kernel:read_snapshot(effect)
    - seeds.listed
    - seeds.other_orbits
    - seeds.predecessors
    - seeds.row_of
    - seeds.seed_report
    - seeds.stage_order
  - Unmapped steps: none
- Reason:
  - Statement: technical-report@85b1fe6626f1276aac29bbe2d51d7a973eb63934:Triangular stage invariant
  - Idea: Solve an orbit before the orbits its seed disturbs. Each later seed, and every setup's version of it, then leaves the finished orbits as they are at the end of each macro, although their pieces may move and come back during one.
  - Terms:
    - seed
    - collateral
    - stage-order
    - orbit
- Failure:
  - Hypothesis: the rows' collateral forms no cycle
    - Outcome: weaker conclusion: rows on a cycle cannot be placed, and the answer lists them in `cycle`
- Not meant: A stage order is one order the collateral allows; it is not the only one and not a plan the program chooses for the solver. It keeps finished orbits in place at macro boundaries, not after every letter.
- Givens:
  - Name: collateral of orbit 26
    - Value:
      - 30
    - Leaf: assets/seed_atlas.json
  - Name: collateral of orbit 30
    - Value: none
    - Leaf: assets/seed_atlas.json
- Steps:
  - Check: Orbit 30 is in orbit 26's collateral, so 30 has one predecessor, 26.
    - Result: 1
  - Check: The first listed row with no unplaced predecessor is orbit 26.
    - Result: 26
  - Check: Placing 26 releases 30, which is placed next: the order is [26, 30].
    - Result:
      - 26
      - 30
  - Check: Every row is placed: no cycle.
    - Result: none
- Prerequisites:
  - Terms:
    - seed
    - collateral
    - stage-order
    - orbit
  - Records:
    - recipes
- Leaf specs:
  - Leaf: kernel:read_snapshot(effect)
    - Spec: KN2.4's effect row: the complete effect of a recipe at the head.
    - Test: rust/c600-tools/tests/effect_row.rs::a_library_entry_reads_a_recipes_effect

## Binding

- Source sha256: e75798896b7112ab6d4ee9201e66f2440bf179d6e6c019efbf049cd451483a1a
- Closure sha256: 7aae1a51205e9cd01bc2213388f82db2bc177afacb824547efc2c79e9cd103d4
- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Decomposition sha256: 9b1915495251e7dad6ddb98994aa7c143d932a863defef6777acaa3c523f6d44
- Statements:
  - Kahn's argument: in a finite list of rows, repeatedly placing the first listed row with no unplaced predecessor places each row before every row its collateral names, and leaves unplaced exactly the rows on a cycle or held behind one
  - stage_order places its rows in Kahn's order, first listed ready row first, and lists the rows it cannot place
  - technical-report@85b1fe6626f1276aac29bbe2d51d7a973eb63934:Triangular stage invariant

## Review

Reviewed by the mathematician on 23 November 2026 (EV5.1, LP4-11) at 1775302f: the derivation's steps, the reason, the failure example and what an answer does not mean. It found M7 (major: finished orbits are back in place at macro boundaries only, and the justification is a topological sort with the technical report's triangular stage invariant as a lemma), fixed in c152350f. The mathematician's scoped re-check of 23 November 2026 confirmed the M7 fix and found M27 (minor: Kahn's argument is the proof, the library's test a separate check), fixed in 0af6fa70; the scoped check of 25 November 2026 confirmed the M27 fix (the digest of seeds.rs matches and the argument is correct) and raised a nit, fixed the same day: the proof names the rows neither on a cycle nor held behind one, a set that holds all their predecessors and has no cycle. The leaf specifications and test paths are engineering bindings and were not part of the review.

## Entries

- seed_report
- stage_order

## Level

L2
