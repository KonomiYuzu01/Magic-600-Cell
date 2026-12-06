# Principle record: `full_600_cell`

Generated from the record file (D0, EV5.3); edit the record, not this page.

- Record file: [`docs/progress/1.0/principle-records/full_600_cell.json`](../../../docs/progress/1.0/principle-records/full_600_cell.json) (`eee7f0d155a4c34090e3cfabcd940dd61f4c3f43ff9d1aa959b4f1d577fe1c65`)
- Module reference: [`full_600_cell`](../reference/full_600_cell.md)
- Tool: 600-cell-Full tool
- Format: `c600-principle-record-draft` version 1
- Admission: current: complete, bound to this module and written against its current decomposition

A record supplies the means of understanding a tool's principle. It does not certify that anyone understands it (EV5.3, EV5.16), and a cited statement's word is that statement's word only.

## Specification

- Entry: preview_word
  - Function: preview_word(w) proposes the word w, as the solver named it, to the command layer's `operation.preview` row and returns the fixed acknowledgement {base, id}. The solver sees the layer's preview of w: the kernel's complete effect of w at the base revision.
  - Inputs: w: a literal word of the generators 1 to 1200, each letter signed (a negative letter is the inverse), as the solver named it
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: record {base, id}: the revision the run read and the proposal's ID. The preview's outcome is withheld from the program (BND.11) and shown to the solver by the shell.
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L1
  - Domain: every literal word of the 1,200 generators at any revision of a 600-cell-Full session
  - Tie rule:
    - None: the entry chooses nothing: it proposes the one word it was given
  - Empty answer:
    - None: the acknowledgement is never empty; the empty word is refused by the layer (KN2's recipe shape), the program still receives the fixed acknowledgement, and the shell shows the refusal: an empty answer never says that a word does nothing
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope: The certificate covers the model's 1,200 generators and their inverses. A word whose preview the layer refuses (the empty word, a word under a protected orbit it would move) is outside it: the program's answer is still the fixed acknowledgement, and the meaning is the layer's refusal, which the shell shows.

## Justification

- Kind: by_definition
  - Statement: full_600_cell.preview_word proposes the named word unchanged
  - Text: The entry's body is one proposal of its parameter w to `operation.preview` and the return of the receipt's base and id: it computes no word, chooses no target and reads no state (LG3.13), so the previewed word is the solver's word.
  - Evidence:
    - None: a definition: the entry's checked source is its own statement, and its decomposition is generated from it
- Kind: certificate
  - Statement: a generator followed by its inverse is the identity permutation of the 259,800 sticker slots
  - Text: Each generator is a permutation of the 259,800 sticker slots, and the negative letter names the inverse permutation (the generator convention of the model manifest), so the composite of a generator and its inverse moves no sticker.
  - Evidence:
    - Path: assets/manifest.json
    - Sha256: b5db4469f3da9ba3cdbd93806a703f594153e61b08ce32d4fcce9de9c5cc60bc
    - Basis: certificate
    - Check: producer
    - Label: the model manifest, which pins the 1,200 generators and every asset's digest

## Worked instance

- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Level: L1
- Input:
  - Word:
    - 1
    - -1
  - Base: solved
- Expected:
  - Claim: primitive_count
    - Value: 2
    - From step: 2
  - Claim: moved_pieces
    - Value: 0
    - From step: 3
  - Claim: support_rows
    - Value: 0
    - From step: 4
  - Claim: end_is_base
    - Value: true
    - From step: 5
- Fixture: rust/c600-docs/tests/ct_lb6_01.rs::fixture_full_600_cell

## By hand

- Step map:
  - Map:
    - Node: full_600_cell.preview_word
      - Statement: full_600_cell.preview_word proposes the named word unchanged
      - Step: step 1
    - Node: kernel:propose(operation.preview)
      - Statement: a generator followed by its inverse is the identity permutation of the 259,800 sticker slots
      - Step: step 3
    - Node: kernel:propose(operation.preview)
      - Statement: a generator followed by its inverse is the identity permutation of the 259,800 sticker slots
      - Step: step 5
  - Unmapped nodes:
    - kernel:receipt(Base)
    - kernel:receipt(Id)
  - Unmapped steps:
    - step 2
    - step 4
- Reason:
  - Statement: a generator followed by its inverse is the identity permutation of the 259,800 sticker slots
  - Idea: A twist followed by the same twist undone leaves every piece where it was, so the preview of a generator and then its inverse shows no change: no piece moves, no orbit is touched and the end state is the base.
  - Terms:
    - twist-full
    - generator
    - piece
- Failure:
  - Hypothesis: the second letter is the inverse of the first
    - Outcome: without it the end state is in general not the base: generator 1 alone moves 3,094 pieces in the kernel's effect row (read from the effect of the word [1])
- Not meant: The preview shows the effect of the one word the solver named. It does not say that the word is useful, short or part of a solution, and the tool never proposes a word of its own.
- Givens:
  - Name: w
    - Value:
      - 1
      - -1
    - Leaf: kernel:propose(operation.preview)
  - Name: base
    - Value: solved
    - Leaf: kernel:receipt(Base)
- Steps:
  - Check: The entry proposes w = [1, -1] as given: its body is one proposal of its parameter.
    - Result:
      - 1
      - -1
  - Check: The word has two letters and each letter is one generator, so its expansion has 2 primitive moves.
    - Result: 2
  - Check: -1 names the inverse of generator 1, so the word applies generator 1 and then undoes it: the composite is the identity, and 0 pieces move.
    - Result: 0
  - Check: An orbit gets a support row only when a piece of it moves; no piece moves, so there are 0 rows.
    - Result: 0
  - Check: The end state is the base state under the identity: the base state itself.
    - Result: true
- Prerequisites:
  - Terms:
    - generator
    - twist-full
    - piece
    - sticker-slot
  - Records: none
- Leaf specs:
  - Leaf: kernel:propose(operation.preview)
    - Spec: The layer previews the proposed literal word at the base revision: the kernel's complete effect of the word, withheld from the program and shown to the solver.
    - Test: rust/c600-tools/tests/bridge.rs::each_proposal_is_one_runtime_preview_and_the_program_gets_the_fixed_acknowledgement
  - Leaf: kernel:receipt(Base)
    - Spec: The receipt's base is the revision the run read.
    - Test: rust/c600-tools/tests/bridge.rs::each_proposal_is_one_runtime_preview_and_the_program_gets_the_fixed_acknowledgement
  - Leaf: kernel:receipt(Id)
    - Spec: The receipt's id is the run's proposal ID `<run>/1`.
    - Test: rust/c600-tools/tests/bridge.rs::each_proposal_is_one_runtime_preview_and_the_program_gets_the_fixed_acknowledgement

## Binding

- Source sha256: f81077ffb143f2e667886bd113fb44ba50ab7f00627666234c49d889a9fdcc8a
- Closure sha256: fdd6f3d419907f681e347138734ff31d5b59333c33feb3ba9e6a0d06e4c3d8e9
- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Decomposition sha256: 475d78d1d846ca0ce7294467345ff61e7db2c5b5e3dd596b6d046e43695ed209
- Statements:
  - full_600_cell.preview_word proposes the named word unchanged
  - a generator followed by its inverse is the identity permutation of the 259,800 sticker slots

## Review

Reviewed by the mathematician on 23 November 2026 (EV5.1, LP4-11) at 1775302f: the derivation's steps, the reason, the failure example and what an answer does not mean; no finding. The pass left two counts unchecked, that generator 1 moves 3,094 pieces and that generators 1 and 45 move disjoint slots; the integrator counted both with core.py on the model (c152350f), and The mathematician's scoped re-check of 23 November 2026 confirmed both, recounted on the shipped assets. The mathematician's check of the human-test sheet on 25 November 2026 found that step 5, the end state is the base, rests on the certificate statement through the preview leaf, not on kernel:receipt(Base), which is the revision the run read; the step map now says so. The leaf specifications and test paths are engineering bindings and were not part of the review.

## Entries

- preview_word

## Level

L1
