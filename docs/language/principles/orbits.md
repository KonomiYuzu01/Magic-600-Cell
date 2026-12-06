# Principle record: `orbits`

Generated from the record file (D0, EV5.3); edit the record, not this page.

- Record file: [`docs/progress/1.0/principle-records/orbits.json`](../../../docs/progress/1.0/principle-records/orbits.json) (`8b2c3d1795f8209dc7d96955b96011d33da87a97a070ddfc27077550812bde53`)
- Module reference: [`orbits`](../reference/orbits.md)
- Tool: library
- Format: `c600-principle-record-draft` version 1
- Admission: current: complete, bound to this module and written against its current decomposition

A record supplies the means of understanding a tool's principle. It does not certify that anyone understands it (EV5.3, EV5.16), and a cited statement's word is that statement's word only.

## Specification

- Entry: orbit_catalogue
  - Function: each named orbit's pieces, from the kernel's orbit table
  - Inputs: named: orbit IDs
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: List<record {orbit, pieces}>
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L5
  - Domain: every list of orbit indices -1 to 34
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer: An empty answer goes with an empty list of named orbits.
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope: outside the model's orbit indices -1 to 34: the row refuses the orbit (KN2:input.named_object_invalid)
- Entry: orbit_progress
  - Function: per orbit, how many pieces are solved, away from home, wrongly oriented or other
  - Inputs: orbit; positions: rows {home, orbit, piece, position, slots} the caller read
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: the progress record
  - Puzzle: any: the entry reads no puzzle state; the instance's values are 600-cell-Full's
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L5
  - Domain: every orbit and positions list
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the record holds counts; zero counts are answers, not an empty one
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope: outside the model's orbit indices -1 to 34: the row refuses the orbit (KN2:input.named_object_invalid)
- Entry: orbit_residuals
  - Function: an orbit's residual: misplaced, misoriented and unknown pieces and the buffers' occupants
  - Inputs: members; buffer_a, buffer_b; positions: rows {home, orbit, piece, position, slots} the caller read
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: the residual record
  - Puzzle: any: the entry reads no puzzle state; the instance's values are 600-cell-Full's
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L5
  - Domain: every orbit, buffer pair and positions list
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer: Empty lists with complete = true mean the orbit's named pieces are all home and oriented.
  - Negative scope: solved = false names what is still wrong; it never names a next step.
  - Outside scope: outside the model's orbit indices -1 to 34: the row refuses the orbit (KN2:input.named_object_invalid)

## Justification

- Kind: certificate
  - Statement: -1 is the orbit table's index for the 600 fixed cell centres, which are 600 singleton position orbits, one per cell
  - Text: Each of the 600 cells has one centre piece that no twist moves, so each centre is a position orbit of its own (Theory, hypothesis R). The orbit table lists them together under the index -1.
  - Evidence:
    - Path: assets/manifest.json
    - Sha256: b5db4469f3da9ba3cdbd93806a703f594153e61b08ce32d4fcce9de9c5cc60bc
    - Basis: certificate
    - Check: producer
    - Label: the model manifest, which pins the orbit table

## Worked instance

- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Level: L5
- Input:
  - Named:
    - -1
  - Base: solved
- Expected:
  - Claim: rows
    - Value: 1
    - From step: 1
  - Claim: orbit
    - Value: -1
    - From step: 2
  - Claim: pieces
    - Value: 600
    - From step: 3
- Fixture: rust/c600-docs/tests/ct_lb6_01.rs::fixture_orbits

## By hand

- Step map:
  - Map:
    - Node: orbits.orbit_catalogue
      - Statement: -1 is the orbit table's index for the 600 fixed cell centres, which are 600 singleton position orbits, one per cell
      - Step: step 1
    - Node: kernel:read_snapshot(orbits)
      - Statement: -1 is the orbit table's index for the 600 fixed cell centres, which are 600 singleton position orbits, one per cell
      - Step: step 3
  - Unmapped nodes:
    - base:And
    - base:ExactAdd
    - base:ExactEq
    - base:ExactLess
    - base:Index
    - base:Length
    - base:Or
    - base:Push
    - base:Repeat
    - orbits.at_home
    - orbits.away
    - orbits.orbit_progress
    - orbits.orbit_residuals
    - orbits.oriented
  - Unmapped steps:
    - step 2
- Reason:
  - Statement: -1 is the orbit table's index for the 600 fixed cell centres, which are 600 singleton position orbits, one per cell
  - Idea: Every cell has a centre that never moves, so there are as many fixed centres as cells; the table keeps them under one index, -1, although each is an orbit of one position.
  - Terms:
    - cell
    - orbit
    - piece
- Failure:
  - Hypothesis: the named index is -1, the fixed cell centres
    - Outcome: weaker conclusion: another orbit's piece count is the orbit table's, which the instance does not show
- Not meant: A catalogue lists pieces; it does not say which piece to solve first.
- Givens:
  - Name: cells of the 600-cell
    - Value: 600
    - Leaf: kernel:read_snapshot(orbits)
- Steps:
  - Check: One orbit is named, so the answer has 1 row.
    - Result: 1
  - Check: The row is the named index's: -1.
    - Result: -1
  - Check: Index -1 lists one centre per cell, and there are 600 cells: 600 pieces, each its own singleton orbit.
    - Result: 600
- Prerequisites:
  - Terms:
    - orbit
    - residual
    - buffer
    - orientation
  - Records:
    - completion
- Leaf specs:
  - Leaf: kernel:read_snapshot(orbits)
    - Spec: The orbits row: each named orbit's pieces as the kernel's orbit table gives them; a read changes nothing.
    - Test: rust/c600-tools/tests/orbits_row.rs::the_row_answers_each_orbits_pieces_as_the_kernel_orbit_table_gives_them

## Binding

- Source sha256: 922a10eb20f33c229ae72533edeef7131992c1ae592e4004a685f495899d799a
- Closure sha256: 39b65f3c4efbc933c6de3796399987c9e5911a19ce5edc6de544f2a2e7b2bf32
- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Decomposition sha256: 9b7c03048c41e5714b0c907a90bee63e328ee25602eb3e7eee31e71948777dfc
- Statements:
  - -1 is the orbit table's index for the 600 fixed cell centres, which are 600 singleton position orbits, one per cell

## Review

Reviewed by the mathematician on 23 November 2026 (EV5.1, LP4-11) at 1775302f: the derivation's steps, the reason, the failure example and what an answer does not mean. It found M8 (major: -1 is the table's index for the 600 singleton position orbits of the fixed centres, not one orbit), fixed in c152350f. The mathematician's scoped re-check of 23 November 2026 confirmed the fix (Theory, hypothesis R). The leaf specifications and test paths are engineering bindings and were not part of the review.

## Entries

- orbit_catalogue
- orbit_progress
- orbit_residuals

## Level

L5
