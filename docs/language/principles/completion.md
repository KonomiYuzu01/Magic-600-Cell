# Principle record: `completion`

Generated from the record file (D0, EV5.3); edit the record, not this page.

- Record file: [`docs/progress/1.0/principle-records/completion.json`](../../../docs/progress/1.0/principle-records/completion.json) (`64f49f6e91f59c5a78020934b050630971b9b0765dd325b77e7278565ca33e68`)
- Module reference: [`completion`](../reference/completion.md)
- Tool: library
- Format: `c600-principle-record-draft` version 1
- Admission: current: complete, bound to this module and written against its current decomposition

A record supplies the means of understanding a tool's principle. It does not certify that anyone understands it (EV5.3, EV5.16), and a cited statement's word is that statement's word only.

## Specification

- Entry: exact_completion
  - Function: whether every named piece sits in its home position with each sticker in its own home slot (identity, slot and orientation)
  - Inputs: pieces: piece IDs; home_slots: their home slots, model data the host names with the pieces
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: Bool
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L4
  - Domain: every nonempty list of pieces at any revision
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the answer is a Bool; an empty list of pieces answers false, so empty candidates never pass (CT-LB2-04)
  - Negative scope: false means at least one named piece is away from home or wrongly oriented, or the home slots named are not the pieces'; it says nothing about pieces not named.
  - Outside scope:
    - None: the definition of solved covers every revision: the entry compares positions and labels exactly

## Justification

- Kind: by_definition
  - Statement: in the solved state every slot holds its own label
  - Text: A piece is complete when its positions row puts each of its stickers in its home slot and the labels at its home slots are its own; in the solved state every slot holds its own label.
  - Evidence:
    - None: a definition: the solved state is the identity labelling

## Worked instance

- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Level: L4
- Input:
  - Pieces:
    - 0
  - Home slots:
    - 0
  - Base: solved
- Expected:
  - Claim: complete
    - Value: true
    - From step: 2
- Fixture: rust/c600-docs/tests/ct_lb6_01.rs::fixture_completion

## By hand

- Step map:
  - Map:
    - Node: kernel:read_snapshot(positions)
      - Statement: in the solved state every slot holds its own label
      - Step: step 1
    - Node: kernel:read_snapshot(labels)
      - Statement: in the solved state every slot holds its own label
      - Step: step 2
    - Node: completion.exact_completion
      - Statement: in the solved state every slot holds its own label
      - Step: step 2
  - Unmapped nodes:
    - base:And
    - base:Concat
    - base:ExactAdd
    - base:ExactEq
    - base:ExactLess
    - base:Index
    - base:Length
    - base:Push
    - base:Repeat
    - completion.flatten
  - Unmapped steps: none
- Reason:
  - Statement: in the solved state every slot holds its own label
  - Idea: A piece is done when each of its stickers sits in its own home slot; in the solved puzzle that holds for every piece.
  - Terms:
    - piece
    - home
    - label
- Failure:
  - Hypothesis: the state is solved
    - Outcome: weaker conclusion: in a scrambled state the answer depends on the named piece and can be false
- Not meant: true for the named pieces says nothing about the other pieces, and the entry never names a piece to work on.
- Givens:
  - Name: piece 0's home slots
    - Value:
      - 0
    - Leaf: kernel:read_snapshot(positions)
  - Name: the label at slot 0
    - Value: 0
    - Leaf: kernel:read_snapshot(labels)
- Steps:
  - Check: At solved, piece 0's one sticker sits in its home slot 0.
    - Result: true
  - Check: Slot 0 holds label 0, piece 0's own, so piece 0 is complete: true.
    - Result: true
- Prerequisites:
  - Terms:
    - piece
    - home
    - label
  - Records: none
- Leaf specs:
  - Leaf: kernel:read_snapshot(positions)
    - Spec: Each named piece's orbit, home slots, current slots and position, read at the head.
    - Test: rust/c600-tools/tests/positions_row.rs::a_library_entry_reads_identities_slots_and_orientations
  - Leaf: kernel:read_snapshot(labels)
    - Spec: The labels at the named slots, read at the head.
    - Test: rust/c600-tools/tests/labels_row.rs::a_library_entry_reads_the_labels_of_named_slots

## Binding

- Source sha256: 5cb30cd6d27207f32019df503311af3d24440bf909e6f5f6002190f2f808e8de
- Closure sha256: 3ca8d110883490fbf48423b2c1d4857e8f962bb72adb6c90023e6ca85b4052d3
- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Decomposition sha256: e84b312d958ffd49dacd162103ff5a91ef39d8d2ea48037b034e5dadce44f82d
- Statements:
  - in the solved state every slot holds its own label

## Review

Reviewed by the mathematician on 23 November 2026 (EV5.1, LP4-11) at 1775302f: the derivation's steps, the reason, the failure example and what an answer does not mean; no finding. The leaf specifications and test paths are engineering bindings and were not part of the review.

## Entries

- exact_completion

## Level

L4
