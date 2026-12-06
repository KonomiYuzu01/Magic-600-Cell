# Principle record: `word_keys`

Generated from the record file (D0, EV5.3); edit the record, not this page.

- Record file: [`docs/progress/1.0/principle-records/word_keys.json`](../../../docs/progress/1.0/principle-records/word_keys.json) (`b601278ee51c4c731acf6cd377f6c4f4319f90484d9fc7ea18c0d3e12f524ecd`)
- Module reference: [`word_keys`](../reference/word_keys.md)
- Tool: library
- Format: `c600-principle-record-draft` version 1
- Admission: current: complete, bound to this module and written against its current decomposition

A record supplies the means of understanding a tool's principle. It does not certify that anyone understands it (EV5.3, EV5.16), and a cited statement's word is that statement's word only.

## Specification

- Entry: key
  - Function: LB1.8's trace equality key of w under the model's disjoint-support relation: two words get the same key exactly when one turns into the other by swapping neighbouring letters whose generators move disjoint sets of slots
  - Inputs: w: a literal word of 600-cell-Full's generators
  - Parameters:
    - None: the relation is not a parameter: the run pins the model's `full-disjoint-support/1` relation (LB1.10)
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: a TraceEqualityKey, never letters (LG2.13)
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L1
  - Domain: every literal word of the model's generators
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the answer is one value, never an empty collection
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope: The certificate covers the model's supports. A word of a jumbling menu is outside: under the Full relation the run stops with `LB1:input.incompatible_alphabet`.
- Entry: same_word
  - Function: whether the trace equality keys of x and y are equal
  - Inputs: x, y: literal words
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: Bool
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L1
  - Domain: every pair of literal words of the model's generators
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the answer is one value, never an empty collection
  - Negative scope: false means the two words are not trace-equal under the disjoint-support relation. They may still have the same effect: equal effects do not need one word to be a reordering of the other.
  - Outside scope: The certificate covers the model's supports; words of a jumbling menu are outside, and the run stops with `LB1:input.incompatible_alphabet`.

## Justification

- Kind: certificate
  - Statement: generators with disjoint supports commute, and a swap of neighbouring letters keeps the letters a word holds
  - Text: If g and h move disjoint sets of slots, g then h and h then g are the same permutation, so swapping them changes no effect; and a swap never changes which letters a word holds. The supports are the model's.
  - Evidence:
    - Path: assets/manifest.json
    - Sha256: b5db4469f3da9ba3cdbd93806a703f594153e61b08ce32d4fcce9de9c5cc60bc
    - Basis: certificate
    - Check: producer
    - Label: the model manifest, which pins the generators whose supports the relation reads

## Worked instance

- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Level: L1
- Input:
  - X:
    - 1
    - 45
  - Y:
    - 45
    - 1
  - Z:
    - 1
    - 2
- Expected:
  - Claim: same_x_y
    - Value: true
    - From step: 2
  - Claim: same_x_z
    - Value: false
    - From step: 3
- Fixture: rust/c600-docs/tests/ct_lb6_01.rs::fixture_word_keys

## By hand

- Step map:
  - Map:
    - Node: word_keys.same_word
      - Statement: generators with disjoint supports commute, and a swap of neighbouring letters keeps the letters a word holds
      - Step: step 2
    - Node: word_keys.same_word
      - Statement: generators with disjoint supports commute, and a swap of neighbouring letters keeps the letters a word holds
      - Step: step 3
  - Unmapped nodes:
    - base:ExactEq
    - base:TraceKey
    - word_keys.key
  - Unmapped steps:
    - step 1
- Reason:
  - Statement: generators with disjoint supports commute, and a swap of neighbouring letters keeps the letters a word holds
  - Idea: Two twists that touch no common sticker can be done in either order, so two words that differ only by such swaps are the same word for every purpose of the effect.
  - Terms:
    - twist-full
    - sticker-slot
- Failure:
  - Hypothesis: the swapped letters have disjoint supports
    - Outcome: counterexample: generators 1 and 2 share slots, and same_word([1, 2], [2, 1]) is false under the model's relation
- Not meant: Equal keys do not order or rank words, and different keys do not prove different effects.
- Givens:
  - Name: generators 1 and 45 move disjoint sets of slots
    - Value: true
    - Leaf: the model's supports (c600_tools::supports::full_relation)
- Steps:
  - Check: Generators 1 and 45 move disjoint sets of slots (given).
    - Result: true
  - Check: y = [45, 1] is x = [1, 45] with its two neighbouring letters swapped, and their supports are disjoint, so x and y are trace-equal: true.
    - Result: true
  - Check: x holds the letters 1 and 45 and z holds 1 and 2; a swap never changes which letters a word holds, so x and z are not trace-equal: false.
    - Result: false
- Prerequisites:
  - Terms:
    - generator
    - twist-full
    - sticker-slot
  - Records:
    - words
- Leaf specs:
  - None: the decomposition reaches no kernel leaf: the module is pure (LG3.2), so every part of it is a base part of the IR

## Binding

- Source sha256: e63674c3febd69c9e15e4da8a65e17cd6fbc2454c76098b9b0214f42847b8adb
- Closure sha256: 8fc2a32b85748dad1d8274afe879dd1d68de8793c509eda99873de01ba545bd2
- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Decomposition sha256: b71ca142791a1309ea70a8ea3d464f6b71ad518d453be3560682ac66c1ffd4e4
- Statements:
  - generators with disjoint supports commute, and a swap of neighbouring letters keeps the letters a word holds

## Review

Reviewed by the mathematician on 23 November 2026 (EV5.1, LP4-11) at 1775302f: the derivation's steps, the reason, the failure example and what an answer does not mean; no finding. The leaf specifications and test paths are engineering bindings and were not part of the review.

## Entries

- key
- same_word

## Level

L1
