# Principle record: `completion`

Generated from the record file (D0, EV5.3); edit the record, not this page.

- Record file: [`docs/progress/1.0/principle-records/completion.json`](../../../docs/progress/1.0/principle-records/completion.json) (`a4204a28188bacc0ef3529effd53306f2c51f2775bbaf2f097a5d5aac92bbe29`)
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
    - From step: 3
- Fixture: rust/c600-docs/tests/ct_lb6_01.rs::fixture_completion

## By hand

- Step map:
  - Map:
    - Node: kernel:read_snapshot(positions)
      - Statement: in the solved state every slot holds its own label
      - Step: step 1
    - Node: completion.homes_in_order
      - Statement: in the solved state every slot holds its own label
      - Step: step 1
    - Node: kernel:read_snapshot(labels)
      - Statement: in the solved state every slot holds its own label
      - Step: step 2
    - Node: completion.exact_completion
      - Statement: in the solved state every slot holds its own label
      - Step: step 3
  - Unmapped nodes:
    - base:And
    - base:ExactAdd
    - base:ExactEq
    - base:ExactLess
    - base:Index
    - base:Length
    - base:Not
    - base:Repeat
  - Unmapped steps: none
- Reason:
  - Statement: in the solved state every slot holds its own label
  - Idea: Taking the named pieces in order, a piece passes exactly when each of its stickers sits in its own home slot and its home slots are, in order, the next unused slots of the supplied list. All pieces pass and use the whole list exactly when the list is their home slots joined in the order named. The answer is true exactly when, in addition, at least one piece is named and each supplied slot holds its own label at the revision read. In the solved state every slot holds its own label, so there every nonempty list of pieces given with its home slots answers true.
  - Terms:
    - piece
    - home
    - label
    - sticker-slot
    - revision
- Failure:
  - Hypothesis: the state is solved
    - Outcome: weaker conclusion: in a scrambled state the answer depends on the named piece and can be false
- Not meant: true for the named pieces says nothing about the other pieces, and the entry never names a piece to work on.
- Givens:
  - Name: piece 0's home slots
    - Value:
      - 0
    - Leaf: kernel:read_snapshot(positions)
  - Name: piece 0's current slots
    - Value:
      - 0
    - Leaf: kernel:read_snapshot(positions)
  - Name: the label at slot 0
    - Value: 0
    - Leaf: kernel:read_snapshot(labels)
- Steps:
  - Check: Piece 0's one home slot fits the supplied list [0]. Its current slots [0] equal its home slots [0], and its home slot 0 matches the next supplied slot 0. This uses all the supplied slots.
    - Result: true
  - Check: At the head, slot 0 holds label 0, so the labels [0] equal the supplied slot list [0].
    - Result: true
  - Check: The piece list [0] is nonempty and both checks pass, so piece 0 is complete.
    - Result: true
- Prerequisites:
  - Terms:
    - piece
    - home
    - label
    - sticker-slot
    - revision
  - Records: none
- Leaf specs:
  - Leaf: kernel:read_snapshot(positions)
    - Spec: One row per named piece, in the order named and with repeats: its orbit, its home slots, the slots that hold its stickers listed in the order of its home slots, and its position, read at the head.
    - Test: rust/c600-tools/tests/positions_row.rs::a_library_entry_reads_identities_slots_and_orientations
  - Leaf: kernel:read_snapshot(labels)
    - Spec: The labels at the named slots, read at the head.
    - Test: rust/c600-tools/tests/labels_row.rs::a_library_entry_reads_the_labels_of_named_slots

## Binding

- Source sha256: 7b7f95bab0c5782f4469a9c6a0f5a864736bef6e79d1a7b9ed648312a174c7ea
- Closure sha256: 59b31f5953afaf0bd6165f07cfd0e7f074e2883f60c8ec5a91abb735493a07f8
- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Decomposition sha256: 7be88b082341c87848a1b88a7944105c210801f5c76dccd647cec4fdfa074cf0
- Statements:
  - in the solved state every slot holds its own label

## Review

Reviewed by the mathematician on 23 November 2026 (EV5.1, LP4-11) at 1775302f: the derivation's steps, the reason, the failure example and what an answer does not mean; no finding. The leaf specifications and test paths are engineering bindings and were not part of the review. On 1 December 2026 the hand-written parts were re-bound to the P2-10(b) rewrite and await the mathematician's re-review (EV5.1). Re-reviewed by the mathematician on 1 December 2026 (EV5.1) at 65063828: `homes_in_order` computes the same predicate as the former `flatten` comparison, order and the empty list included; the reason, its terms, the prerequisites and the positions leaf specification were corrected, and the step map, givens, steps, failure example and what an answer does not mean stand.

## Entries

- exact_completion

## Level

L4
