# Principle record: `words`

Generated from the record file (D0, EV5.3); edit the record, not this page.

- Record file: [`docs/progress/1.0/principle-records/words.json`](../../../docs/progress/1.0/principle-records/words.json) (`556ab4bbf8696fc847d51af39d336d74ae21a9ea5fb3ee2f7434080d0b697233`)
- Module reference: [`words`](../reference/words.md)
- Tool: library
- Format: `c600-principle-record-draft` version 1
- Admission: current: complete, bound to this module and written against its current decomposition

A record supplies the means of understanding a tool's principle. It does not certify that anyone understands it (EV5.3, EV5.16), and a cited statement's word is that statement's word only.

## Specification

- Entry: power
  - Function: power(w, n) is w written n times one after another for n > 0, the empty word for n = 0, and the inverse of w written -n times for n < 0
  - Inputs: w: a literal word; n: an integer
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: a literal word of |n| times the length of w
  - Puzzle: any: the entry reads no puzzle state; the instance's values are 600-cell-Full's
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L1
  - Domain: every literal word and every integer n whose result fits the run's budget
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer: The result is empty exactly when n = 0 or w is empty.
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope: The test evidence covers its recorded words. A result too long for the run's budget is outside: the run stops with its budget code and returns no word.

## Justification

- Kind: by_definition
  - Statement: words.power(w, n) writes w n times, or the inverse of w -n times
  - Text: The entry recurses on n: n = 0 gives the empty word, n > 0 gives w followed by power(w, n - 1), and n < 0 gives the inverse of w followed by power(w, n + 1).
  - Evidence:
    - Path: rust/c600-library/tests/ct_lb1_03.rs
    - Sha256: b6da437fdcfa822947b317e83228b19f80bef42ff48a03009db1ff436cb0ae32
    - Basis: exact_computation
    - Check: producer
    - Label: LB1 words built letter by letter (LP2 test)

## Worked instance

- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Level: L1
- Input:
  - W:
    - 1
    - -2
  - N:
    - 2
    - -1
    - 0
- Expected:
  - Claim: power_2
    - Value:
      - 1
      - -2
      - 1
      - -2
    - From step: 1
  - Claim: power_minus_1
    - Value:
      - 2
      - -1
    - From step: 2
  - Claim: power_0
    - Value: none
    - From step: 3
- Fixture: rust/c600-docs/tests/ct_lb6_01.rs::fixture_words

## By hand

- Step map:
  - Map:
    - Node: words.power
      - Statement: words.power(w, n) writes w n times, or the inverse of w -n times
      - Step: step 1
    - Node: words.power
      - Statement: words.power(w, n) writes w n times, or the inverse of w -n times
      - Step: step 2
    - Node: words.power
      - Statement: words.power(w, n) writes w n times, or the inverse of w -n times
      - Step: step 3
  - Unmapped nodes:
    - base:Concat
    - base:ExactAdd
    - base:ExactEq
    - base:ExactLess
    - base:Inverse
  - Unmapped steps: none
- Reason:
  - Statement: words.power(w, n) writes w n times, or the inverse of w -n times
  - Idea: Doing a word n times is writing it n times; doing it a negative number of times is doing its inverse that many times.
  - Terms:
    - generator
    - twist-full
- Failure:
  - Hypothesis: n is an integer
    - Outcome: weaker conclusion: the type checker refuses a non-integer n before any run, so the entry says nothing about it
- Not meant: power builds a literal word and never reduces it: power(w, 2) followed by power(w, -2) is a word four times as long as w, not the empty word, though its effect is the identity.
- Givens:
  - Name: w
    - Value:
      - 1
      - -2
    - Leaf: input named by the caller
  - Name: n
    - Value: 2
    - Leaf: input named by the caller
- Steps:
  - Check: n = 2: w twice, [1, -2] then [1, -2].
    - Result:
      - 1
      - -2
      - 1
      - -2
  - Check: n = -1: the inverse of w once, its letters reversed and each negated: [2, -1].
    - Result:
      - 2
      - -1
  - Check: n = 0: the empty word.
    - Result: none
- Prerequisites:
  - Terms:
    - generator
    - twist-full
  - Records: none
- Leaf specs:
  - None: the decomposition reaches no kernel leaf: the module is pure (LG3.2), so every part of it is a base part of the IR

## Binding

- Source sha256: 326ea2d12b21f63fcc6c461da69046274f84e8183608a4bf9606d3232a4a09c8
- Closure sha256: 4f997330c53e72c4ba6d7c4b3205c4b84529632e8bc04b138750bc227e9c30cf
- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Decomposition sha256: 4c8111ea8e0ef62f23fb03fe70f66677ef47c9bce134907e390d218e80237ab0
- Statements:
  - words.power(w, n) writes w n times, or the inverse of w -n times

## Review

Reviewed by the mathematician on 23 November 2026 (EV5.1, LP4-11) at 1775302f: the derivation's steps, the reason, the failure example and what an answer does not mean; no finding. The leaf specifications and test paths are engineering bindings and were not part of the review.

## Entries

- power

## Level

L1
