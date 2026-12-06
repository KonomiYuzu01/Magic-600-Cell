# Principle record: `macros`

Generated from the record file (D0, EV5.3); edit the record, not this page.

- Record file: [`docs/progress/1.0/principle-records/macros.json`](../../../docs/progress/1.0/principle-records/macros.json) (`3655c46c9f386eaf5fc066f832c12c156cf9c60890bea98acddf37a855b09add`)
- Module reference: [`macros`](../reference/macros.md)
- Tool: library
- Format: `c600-principle-record-draft` version 1
- Admission: current: complete, bound to this module and written against its current decomposition

A record supplies the means of understanding a tool's principle. It does not certify that anyone understands it (EV5.3, EV5.16), and a cited statement's word is that statement's word only.

## Specification

- Entry: macro_report
  - Function: a named macro's whole effect and its replay under the session's protection
  - Inputs: name; recipe: a list of steps, each a word step or a star step
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: the macro report record
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L4
  - Domain: every named recipe at the head
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the report is one record; an empty support means the macro moves nothing
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope:
    - None: the definitions cover every recipe: the effect and replay rows answer exactly
- Entry: macro_comparison
  - Function: the shared and one-sided support of two named macros, and whether their net maps and expansions are equal
  - Inputs: first, first_recipe, second, second_recipe
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: the comparison record
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L4
  - Domain: every two named recipes at the head
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the comparison is one record; empty lists mean neither macro moves an orbit the other does not
  - Negative scope: same_net = false means the two net maps differ; it ranks neither macro.
  - Outside scope:
    - None: the definitions cover every recipe: the effect and replay rows answer exactly

## Justification

- Kind: lemma
  - Statement: two recipes with the identity effect have the same net map, and different literal words have different expansions
  - Text: The net map is the permutation the recipe performs, so two identities have the same net map; the expansion is the literal word, so different words have different expansion digests.
  - Evidence:
    - None: a definition: net map and expansion are defined from the recipe

## Worked instance

- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Level: L4
- Input:
  - First:
    - 5
    - -5
  - Second:
    - 7
    - -7
  - Base: solved
- Expected:
  - Claim: same_net
    - Value: true
    - From step: 1
  - Claim: same_expansion
    - Value: false
    - From step: 2
  - Claim: both
    - Value: none
    - From step: 3
  - Claim: only_first
    - Value: none
    - From step: 3
  - Claim: only_second
    - Value: none
    - From step: 3
- Fixture: rust/c600-docs/tests/ct_lb6_01.rs::fixture_macros

## By hand

- Step map:
  - Map:
    - Node: kernel:read_snapshot(effect)
      - Statement: two recipes with the identity effect have the same net map, and different literal words have different expansions
      - Step: step 1
    - Node: macros.macro_comparison
      - Statement: two recipes with the identity effect have the same net map, and different literal words have different expansions
      - Step: step 2
    - Node: macros.orbits_in
      - Statement: two recipes with the identity effect have the same net map, and different literal words have different expansions
      - Step: step 3
  - Unmapped nodes:
    - base:ExactAdd
    - base:ExactEq
    - base:Index
    - base:Length
    - base:Or
    - base:Push
    - base:Repeat
    - kernel:read_snapshot(replay)
    - macros.listed
    - macros.macro_report
    - macros.support_orbits
  - Unmapped steps: none
- Reason:
  - Statement: two recipes with the identity effect have the same net map, and different literal words have different expansions
  - Idea: Two words that each undo themselves do the same thing, nothing, though they are different words.
  - Terms:
    - complete-effect
    - orbit
- Failure:
  - Hypothesis: both recipes are identities
    - Outcome: weaker conclusion: for other recipes the net maps can differ, and the support lists then name the orbits each moves
- Not meant: A comparison ranks neither macro and recommends neither.
- Givens:
  - Name: first
    - Value:
      - 5
      - -5
    - Leaf: kernel:read_snapshot(effect)
  - Name: second
    - Value:
      - 7
      - -7
    - Leaf: kernel:read_snapshot(effect)
- Steps:
  - Check: Both words are a generator and its inverse: both net maps are the identity, so they are equal.
    - Result: true
  - Check: The literal words [5, -5] and [7, -7] differ, so their expansions differ.
    - Result: false
  - Check: Neither moves an orbit, so the shared and one-sided supports are empty.
    - Result: none
- Prerequisites:
  - Terms:
    - complete-effect
    - protection
    - orbit
  - Records:
    - recipes
    - protection
- Leaf specs:
  - Leaf: kernel:read_snapshot(effect)
    - Spec: KN2.4's effect row: the complete effect of a recipe at the head.
    - Test: rust/c600-tools/tests/effect_row.rs::a_library_entry_reads_a_recipes_effect
  - Leaf: kernel:read_snapshot(replay)
    - Spec: The replay row: a recipe replayed under the session's protected orbits, with conflicts and the refused prefix.
    - Test: rust/c600-tools/tests/replay_row.rs::a_library_entry_replays_a_recipe_under_the_sessions_protected_orbits

## Binding

- Source sha256: e0562779e056c85ddfab77c2a6cccd731e52a8b7f22620ff8b7bc426358f206c
- Closure sha256: 9b1b9a0e485cdbd1460b35714e92452eba62c0144ee2d87ef9e48cbc69f0ffc0
- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Decomposition sha256: 9cd04277a16bca88771137cb3645fdd57ea10781bdf6b60ab24cafab79107180
- Statements:
  - two recipes with the identity effect have the same net map, and different literal words have different expansions

## Review

Reviewed by the mathematician on 23 November 2026 (EV5.1, LP4-11) at 1775302f: the derivation's steps, the reason, the failure example and what an answer does not mean; no finding. The leaf specifications and test paths are engineering bindings and were not part of the review.

## Entries

- macro_report
- macro_comparison

## Level

L4
