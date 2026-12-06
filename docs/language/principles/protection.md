# Principle record: `protection`

Generated from the record file (D0, EV5.3); edit the record, not this page.

- Record file: [`docs/progress/1.0/principle-records/protection.json`](../../../docs/progress/1.0/principle-records/protection.json) (`6053bb06fdb7bd50affbf2090ee49dee3946561ec355ced8119d2aa89e3c8584`)
- Module reference: [`protection`](../reference/protection.md)
- Tool: library
- Format: `c600-principle-record-draft` version 1
- Admission: current: complete, bound to this module and written against its current decomposition

A record supplies the means of understanding a tool's principle. It does not certify that anyone understands it (EV5.3, EV5.16), and a cited statement's word is that statement's word only.

## Specification

- Entry: position_lock
  - Function: a lock of the named slots with the labels they hold at the head
  - Inputs: slots: slot IDs
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: record {kind: position, labels, slots}
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L4
  - Domain: every list of slots
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the lock is one record; an empty slot list gives a lock that protects nothing
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope:
    - None: the definition covers every revision: a lock reads the labels at the head
- Entry: identity_lock
  - Function: a lock of the named pieces where they are now, with their own labels
  - Inputs: pieces: piece IDs
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: record {kind: identity, labels, slots}
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L4
  - Domain: every list of pieces
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the lock is one record; an empty piece list gives a lock that protects nothing
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope:
    - None: the definition covers every revision: a lock reads the labels at the head
- Entry: block_lock
  - Function: a lock of the named pieces at their home slots
  - Inputs: pieces: piece IDs
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: record {kind: block, labels, slots}
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L4
  - Domain: every list of pieces
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the lock is one record; an empty piece list gives a lock that protects nothing
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope:
    - None: the definition covers every revision: a lock reads the labels at the head
- Entry: net_check
  - Function: the Net verdict of a recipe against a lock: whether the end state keeps every locked label
  - Inputs: lock; recipe: a list of steps, each a word step or a star step
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: the protection report: verdict clear, fails or unknown, with conflicts
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L4
  - Domain: every lock and recipe at the head
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: an empty conflict list goes with verdict clear or unknown; unknown is never a safe verdict (LB2.3)
  - Negative scope: fails names the locked slots whose labels change; it concerns this recipe and lock only.
  - Outside scope:
    - None: the definitions cover every lock and recipe: the verdict is computed exactly by the protection row
- Entry: strict_check
  - Function: the Strict verdict: whether every prefix of the recipe's expansion keeps every locked label
  - Inputs: lock; recipe: a list of steps, each a word step or a star step
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: the protection report
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L4
  - Domain: every lock and recipe at the head
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: an empty conflict list goes with verdict clear or unknown; unknown is never a safe verdict
  - Negative scope: fails names the first refused prefix; it concerns this recipe and lock only.
  - Outside scope:
    - None: the definitions cover every lock and recipe: the verdict is computed exactly by the protection row
- Entry: strict_check_within
  - Function: the Strict verdict within a limit of checked prefixes
  - Inputs: lock; recipe: a list of steps, each a word step or a star step; limit
  - Parameters:
    - None: the limit is an input, not a parameter
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: the protection report
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L4
  - Domain: every lock, recipe and limit at the head
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: a check cut off by its limit answers unknown with `LB2:protection.incomplete_coverage`, never a completed empty answer (KN7.4)
  - Negative scope: fails names the first refused prefix within the limit.
  - Outside scope:
    - None: the definitions cover every lock and recipe: the verdict is computed exactly by the protection row

## Justification

- Kind: by_definition
  - Statement: a lock captures the labels at its slots, and a recipe whose effect is the identity changes no captured label
  - Text: A lock records the labels its slots hold at the head; Net compares them with the end state's labels, and a recipe whose net effect is the identity leaves every label where it was.
  - Evidence:
    - None: a definition: the verdicts are defined by comparing captured and end labels

## Worked instance

- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Level: L4
- Input:
  - Slots:
    - 0
    - 1
  - Recipe word:
    - 5
    - -5
  - Base: solved
- Expected:
  - Claim: lock_labels
    - Value:
      - 0
      - 1
    - From step: 1
  - Claim: net_conflicts
    - Value: 0
    - From step: 2
  - Claim: net_verdict
    - Value: clear
    - From step: 3
- Fixture: rust/c600-docs/tests/ct_lb6_01.rs::fixture_protection

## By hand

- Step map:
  - Map:
    - Node: protection.position_lock
      - Statement: a lock captures the labels at its slots, and a recipe whose effect is the identity changes no captured label
      - Step: step 1
    - Node: kernel:read_snapshot(labels)
      - Statement: a lock captures the labels at its slots, and a recipe whose effect is the identity changes no captured label
      - Step: step 1
    - Node: kernel:read_snapshot(protection)
      - Statement: a lock captures the labels at its slots, and a recipe whose effect is the identity changes no captured label
      - Step: step 2
    - Node: protection.report
      - Statement: a lock captures the labels at its slots, and a recipe whose effect is the identity changes no captured label
      - Step: step 3
  - Unmapped nodes:
    - base:Concat
    - base:ExactAdd
    - base:ExactEq
    - base:ExactLess
    - base:Index
    - base:Length
    - base:Not
    - kernel:read_snapshot(positions)
    - protection.block_lock
    - protection.homes_of
    - protection.identity_lock
    - protection.net_check
    - protection.slots_of
    - protection.strict_check
    - protection.strict_check_within
  - Unmapped steps: none
- Reason:
  - Statement: a lock captures the labels at its slots, and a recipe whose effect is the identity changes no captured label
  - Idea: A lock remembers which sticker sits in each locked slot; a word that undoes itself puts every sticker back, so nothing locked has changed at the end.
  - Terms:
    - protection
    - net-strict
    - label
- Failure:
  - Hypothesis: the recipe's net effect is the identity
    - Outcome: counterexample: generator 1 alone, [1], is not the identity and moves slot 1; at solved its end state holds label 5 at slot 1, not the captured 1, so Net reports a conflict (counted with core.py on the model)
- Not meant: clear under Net says nothing about the steps in between, and a verdict never chooses a recipe.
- Givens:
  - Name: labels at slots 0 and 1 at solved
    - Value:
      - 0
      - 1
    - Leaf: kernel:read_snapshot(labels)
  - Name: the recipe
    - Value:
      - 5
      - -5
    - Leaf: kernel:read_snapshot(protection)
- Steps:
  - Check: At solved slot s holds label s: the lock captures labels [0, 1].
    - Result:
      - 0
      - 1
  - Check: [5, -5] is generator 5 and its inverse: the end state is the start, so no locked label changes: 0 conflicts.
    - Result: 0
  - Check: No conflict and the one required end state checked: the verdict is clear.
    - Result: clear
- Prerequisites:
  - Terms:
    - protection
    - net-strict
    - label
    - block
  - Records:
    - completion
- Leaf specs:
  - Leaf: kernel:read_snapshot(labels)
    - Spec: The labels at the named slots, read at the head.
    - Test: rust/c600-tools/tests/labels_row.rs::a_library_entry_reads_the_labels_of_named_slots
  - Leaf: kernel:read_snapshot(positions)
    - Spec: Each named piece's home and current slots, read at the head.
    - Test: rust/c600-tools/tests/positions_row.rs::a_library_entry_reads_identities_slots_and_orientations
  - Leaf: kernel:read_snapshot(protection)
    - Spec: The protection row: the checked prefixes, conflicts and expansion of a recipe against a lock under Net or Strict; a read changes nothing.
    - Test: rust/c600-tools/tests/protection_row.rs::a_library_entry_reads_a_verdict

## Binding

- Source sha256: 57435acba3cf9bbc003e35272f118c29ede20268f386613289072991474a488f
- Closure sha256: fda1a0575cf49622d9161df3cc3d3f5de211ec1325a2000fdb8b6751740ca821
- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Decomposition sha256: 42ab3e0b1113af331a0dfb44309c100675c11409fe071161e76bd2e8a0b3c6d8
- Statements:
  - a lock captures the labels at its slots, and a recipe whose effect is the identity changes no captured label

## Review

Reviewed by the mathematician on 23 November 2026 (EV5.1, LP4-11) at 1775302f: the derivation's steps, the reason, the failure example and what an answer does not mean. It found M12 (minor: the failure example's hypothesis still held, since its net effect was the identity), fixed in c152350f: the failure example is now [1], whose net effect moves slot 1. The mathematician's scoped check of 25 November 2026 confirmed the fix: at solved, [1] leaves label 5 at slot 1, so a lock of [0, 1] reports a conflict, while [5, -5] is the identity. The leaf specifications and test paths are engineering bindings and were not part of the review.

## Entries

- position_lock
- identity_lock
- block_lock
- net_check
- strict_check
- strict_check_within

## Level

L4
