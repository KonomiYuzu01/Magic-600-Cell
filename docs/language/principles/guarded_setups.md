# Principle record: `guarded_setups`

Generated from the record file (D0, EV5.3); edit the record, not this page.

- Record file: [`docs/progress/1.0/principle-records/guarded_setups.json`](../../../docs/progress/1.0/principle-records/guarded_setups.json) (`36ed4656aea4d76a7b8a40302b0e48d4581bb80984ed18a337e5bbbfb472e469`)
- Module reference: [`guarded_setups`](../reference/guarded_setups.md)
- Tool: library
- Format: `c600-principle-record-draft` version 1
- Admission: current: complete, bound to this module and written against its current decomposition

A record supplies the means of understanding a tool's principle. It does not certify that anyone understands it (EV5.3, EV5.16), and a cited statement's word is that statement's word only.

## Specification

- Entry: setups_for
  - Function: the certified guarded setups of the orbit's execution tree at the position the solver named, in the table's order, with the buffers and the table's digest
  - Inputs: goal: record {orbit, position}, the target the solver named
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: record {buffers, family, orbit, position, setups, table_sha256}
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L3
  - Domain: every orbit 0 to 34 and every position of that orbit
  - Tie rule:
    - None: the row ranks none and marks none best (BND.1): the setups come in the table's node order
  - Empty answer: An empty setup list means the named position is a buffer of the orbit's tree: the certified tables cover every oriented non-buffer state of every orbit (solving workflow, section 3.1), so at every other position of the orbit the list is not empty. The empty answer concerns the named position and the table's family only and never says that no solving step exists.
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope: The certificate covers the shipped tables. A position outside the orbit is refused (`KN2:input.named_object_invalid`); with Jumble on the row refuses (`KN5:input.retained_tool_needs_jumble_off`).

## Justification

- Kind: certificate
  - Statement: a buffer position of an orbit has no guarded setup
  - Text: The star cycles buffer A to buffer B to the target, so a buffer is never a target of its own tree: the table holds no setup for it. The tables cover every oriented non-buffer state of every orbit, so every other position of the orbit has a setup. The tables are the model's certified execution trees.
  - Evidence:
    - Path: assets/execution_trees.json.gz
    - Sha256: a820837c948eeff41df6f064d817312dcb9206ba4e2a73d0ced5ccf136ea3d20
    - Basis: certificate
    - Check: producer
    - Label: the model's certified execution trees and buffers

## Worked instance

- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Level: L3
- Input:
  - Orbit: 33
  - Position: 2712
  - Base: solved
- Expected:
  - Claim: position_is_buffer_a
    - Value: true
    - From step: 1
  - Claim: setups
    - Value: 0
    - From step: 2
- Fixture: rust/c600-docs/tests/ct_lb6_01.rs::fixture_guarded_setups

## By hand

- Step map:
  - Map:
    - Node: kernel:read_snapshot(setups)
      - Statement: a buffer position of an orbit has no guarded setup
      - Step: step 2
    - Node: guarded_setups.setups_for
      - Statement: a buffer position of an orbit has no guarded setup
      - Step: step 1
  - Unmapped nodes: none
  - Unmapped steps: none
- Reason:
  - Statement: a buffer position of an orbit has no guarded setup
  - Idea: A buffer is where pieces wait on their way; it is never the place a star fills, so no setup leads to it.
  - Terms:
    - buffer
    - setup
    - star
    - target
- Failure:
  - Hypothesis: the named position is a buffer
    - Outcome: weaker conclusion: at another position of the orbit the list holds at least one setup, in the table's order
- Not meant: An empty list does not say that the position cannot be solved; the program never picks a setup or a target.
- Givens:
  - Name: buffers of orbit 33
    - Value:
      - 2712
      - 175618
    - Leaf: kernel:read_snapshot(setups)
- Steps:
  - Check: Position 2712 is buffer A of orbit 33 (given).
    - Result: true
  - Check: A buffer position has no setup in the table: 0 setups.
    - Result: 0
- Prerequisites:
  - Terms:
    - buffer
    - setup
    - star
    - target
  - Records:
    - recipes
- Leaf specs:
  - Leaf: kernel:read_snapshot(setups)
    - Spec: The setups row: the certified guarded setups at a named position, the buffers and the table's digest; a read changes nothing.
    - Test: rust/c600-tools/tests/setups_row.rs::a_library_entry_reads_setups_in_its_declared_order

## Binding

- Source sha256: d9e0c3696071fb270a6e88f0c47fc5338e6f1fe2adf2f643e71b974150e8aad2
- Closure sha256: 6e573f9bee4fce8e16c92bf83c6f76a86298abc87bb2a9f51fb01973c3bd2c16
- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Decomposition sha256: 23fc9a11f28850e2b87b82365b153d7a34cb78578500c80d260ed2e5afc03fa5
- Statements:
  - a buffer position of an orbit has no guarded setup

## Review

Reviewed by the mathematician on 23 November 2026 (EV5.1, LP4-11) at 1775302f: the derivation's steps, the reason, the failure example and what an answer does not mean. It found M14 (minor: an empty list means a buffer, since the certified tables cover every non-buffer position), fixed in c152350f. The mathematician's scoped check of 25 November 2026 confirmed the fix on all 35 trees (every non-buffer position has a setup, and no buffer appears) and raised a nit, fixed the same day: at another position the list holds at least one setup. The leaf specifications and test paths are engineering bindings and were not part of the review.

## Entries

- setups_for

## Level

L3
