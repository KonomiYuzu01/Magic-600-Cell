# Principle record: `jumble_checker`

Generated from the record file (D0, EV5.3); edit the record, not this page.

- Record file: [`docs/progress/1.0/principle-records/jumble_checker.json`](../../../docs/progress/1.0/principle-records/jumble_checker.json) (`ad692dc04a08de0597ead714a1382867b8e729408418e1835dba5999c05b4c0d`)
- Module reference: [`jumble_checker`](../reference/jumble_checker.md)
- Tool: jumbling tool
- Format: `c600-principle-record-draft` version 1
- Admission: current: complete, bound to this module and written against its current decomposition

A record supplies the means of understanding a tool's principle. It does not certify that anyone understands it (EV5.3, EV5.16), and a cited statement's word is that statement's word only.

## Specification

- Entry: check_named_twist
  - Function: check_named_twist(t) proposes the named twist, a literal word of one menu letter [cap, item], to `operation.preview`; the preview checks that one letter at the base.
  - Inputs: t: a literal word of one letter of the pinned menu, [cap, item], as the solver named it
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: the fixed acknowledgement {base, id}; the solver sees the preview: the jumbling engine's whole-word check of the named letters at the base (admissibility, the letters applied, the cap, the heights and the lattice counts before and after)
  - Puzzle: the jumbled puzzle (Jumble on) under a pinned menu
  - Menu: the menu pinned for the session; the instance pins W-J fixture I_a's menu, 60 items
  - Level: L1
  - Domain: every one-letter word of the pinned menu at any revision of a jumbling session
  - Tie rule:
    - None: the entry chooses nothing: it proposes the one letter it was given
  - Empty answer:
    - None: a check is never empty: a word with no letter is not a twist and the layer refuses it, so the answer never says that no twist exists
  - Negative scope: An inadmissible answer concerns the named letter at the named cap and revision only: the twist is blocked there. It says nothing about other letters, other caps or later revisions.
  - Outside scope: The replayed journal covers I_a's recorded walk only. A menu other than I_a, or a revision the journal never reached, is outside it: there the check is the engine's answer with no recorded replay behind it.
- Entry: check_named_word
  - Function: check_named_word(w) proposes the named word of menu letters to `operation.preview`; the preview checks the whole word at the base (LB3.8).
  - Inputs: w: a literal word of letters of the pinned menu, [cap, item] pairs, as the solver named it
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: the fixed acknowledgement {base, id}; the solver sees the preview: the jumbling engine's whole-word check of the named letters at the base (admissibility, the letters applied, the cap, the heights and the lattice counts before and after)
  - Puzzle: the jumbled puzzle (Jumble on) under a pinned menu
  - Menu: the menu pinned for the session; the instance pins W-J fixture I_a's menu, 60 items
  - Level: L1
  - Domain: every literal word of the pinned menu at any revision of a jumbling session
  - Tie rule:
    - None: the entry chooses nothing: it proposes the one word it was given
  - Empty answer:
    - None: a check is never empty: the empty word's check answers with no cap named and never says that no word exists
  - Negative scope: An inadmissible answer concerns the named word at the named revision: its first blocked letter is named. It says nothing about other words.
  - Outside scope: The replayed journal covers I_a's recorded walk only. Other menus and revisions are outside it: there the check is the engine's answer with no recorded replay behind it.

## Justification

- Kind: by_definition
  - Statement: jumble_checker entries propose the named word unchanged
  - Text: Each entry's body is one proposal of its parameter to `operation.preview`: it computes no word and reads no state (LG3.13, BND.39), so what the preview checks is the word the solver named.
  - Evidence:
    - None: a definition: the entries' checked source is their own statement
- Kind: replay
  - Statement: the pinned I_a menu replays J1's journal with its recorded digests
  - Text: The pinned menu and the engine's twist application are those of J1's research journal under I_a: the journal's records replay with its recorded digests (W-J fixture I_a).
  - Evidence:
    - Path: research/jumbling/fixtures/wj-I_a.json
    - Sha256: 86c6c15de125c5073f7ec433e302e926e54f1839000f3cedf6a6804215bd7334
    - Basis: exact_computation
    - Check: producer
    - Label: J1 research engine journal, W-J fixture I_a
    - Imported: true
- Kind: lemma
  - Statement: a menu letter followed by its inverse at the same cap returns every piece to its pose
  - Text: The menu is closed under inverses: item 45 is the transpose, the inverse rotation, of item 12, so applying item 12 and then item 45 at the same cap returns every piece of the cap to its pose.
  - Evidence:
    - None: a definition: an inverse rotation undoes the rotation
- Kind: lemma
  - Statement: jumbling-theory-card-6@491663cb04a1065a0e94a8300fd225991c6cba95:After an admissible letter at a cap, every letter at the same cap is admissible
  - Text: Card 6's statement of the theory draft's Propositions 1.2, 2.2 and 2.4, at the commit that last changed the card: A twist at a cap c turns the pieces inside H_c⁺, the cap's side of its cut, as one rigid body that maps H_c⁺ onto itself, and leaves every other piece in place, so it creates no straddler of c's cut. After an admissible letter at c, every letter at c is therefore admissible. The argument holds at the same cap only: a piece that the first letter takes off the lattice can straddle another cap's cut (card 6: pieces of height 2 can block grips of other classes).
  - Evidence:
    - Path: research/jumbling/theory/cards/card-6-blocking-structure.md
    - Sha256: a69bbd2bde0f5811f764b5ee21212520ca2b9bde4f3ed3c40e055137630d73be
    - Basis: theorem
    - Check: producer
    - Label: Card 6, theory draft Propositions 1.2, 2.2 and 2.4

## Worked instance

- Model identity: {"contract_rev":"state-contract 2026-11-15 A1-A6","menu_id":"fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c","menu_order":"5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c","model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"jumbling"}
- Level: L1
- Input:
  - Word:
    - Item:
      - 0
      - 12
    - Item:
      - 0
      - 45
  - Twist:
    - Item:
      - 7
      - 12
  - Menu: W-J fixture I_a
  - Base: solved
- Expected:
  - Claim: word_letters
    - Value: 2
    - From step: 1
  - Claim: word_admissible
    - Value: true
    - From step: 2
  - Claim: word_off_after
    - Value: 0
    - From step: 3
  - Claim: twist_letters
    - Value: 1
    - From step: 4
  - Claim: twist_cap
    - Value: 7
    - From step: 5
- Fixture: rust/c600-docs/tests/ct_lb6_01.rs::fixture_jumble_checker

## By hand

- Step map:
  - Map:
    - Node: jumble_checker.check_named_word
      - Statement: jumble_checker entries propose the named word unchanged
      - Step: step 1
    - Node: jumble_checker.check_named_twist
      - Statement: jumble_checker entries propose the named word unchanged
      - Step: step 4
    - Node: kernel:propose(operation.preview)
      - Statement: a menu letter followed by its inverse at the same cap returns every piece to its pose
      - Step: step 3
    - Node: kernel:propose(operation.preview)
      - Statement: jumbling-theory-card-6@491663cb04a1065a0e94a8300fd225991c6cba95:After an admissible letter at a cap, every letter at the same cap is admissible
      - Step: step 2
  - Unmapped nodes:
    - kernel:receipt(Base)
    - kernel:receipt(Id)
  - Unmapped steps:
    - step 5
- Reason:
  - Statement: a menu letter followed by its inverse at the same cap returns every piece to its pose
  - Idea: Turning a cap and turning it straight back puts every piece back where it was, so the named word ends where it started, with no piece off the lattice.
  - Terms:
    - cap
    - twist-jumbling
    - piece
- Failure:
  - Hypothesis: the second letter is the first letter's inverse at the same cap
    - Outcome: without it the word does not return: the named twist [7, 12] alone is admissible at solved and its check's end digest differs from the start (CT-LB3-07's fixture)
- Not meant: A check answers for the named word only: it recommends no word, names no next cap and ranks nothing (CT-LB3-07). An admissible answer does not mean the word helps the solve.
- Givens:
  - Name: the inverse of item 12
    - Value: 45
    - Leaf: the pinned menu of research/jumbling/fixtures/wj-I_a.json
  - Name: pieces off the lattice at solved
    - Value: 0
    - Leaf: kernel:propose(operation.preview)
- Steps:
  - Check: The named word has two letters, [0, 12] and [0, 45].
    - Result: 2
  - Check: At solved no piece straddles cap 0's cut, so the first letter applies. Item 12 is a jumble (under I_a, items 0 to 11 are the retained rotations, item 0 the identity, and items 12 to 59 the jumbles), so after it cap 0's pieces are off the lattice, and the solved state no longer decides the second letter. A twist at a cap c moves only the pieces inside H_c⁺, rigidly within it, so it creates no straddler of c, and the second letter at the same cap 0 applies too: the word is admissible. The argument holds at the same cap only: card 6 shows that pieces of height 2 can block grips of other classes.
    - Result: true
  - Check: Item 45 is the inverse of item 12 at the same cap 0, so the second letter undoes the first: every piece is back on its pose, and 0 pieces are off the lattice after the word.
    - Result: 0
  - Check: The named twist has one letter.
    - Result: 1
  - Check: Its cap is the letter's first number, 7.
    - Result: 7
- Prerequisites:
  - Terms:
    - cap
    - twist-jumbling
    - piece
  - Records:
    - full_600_cell
- Leaf specs:
  - Leaf: kernel:propose(operation.preview)
    - Spec: The preview checks the proposed word as a whole at the base and changes nothing; the answer is for that word only.
    - Test: rust/c600-jumble-tool/tests/lb3.rs::ct_lb3_07_a_named_word_check_answers_only_its_named_word
  - Leaf: kernel:receipt(Base)
    - Spec: The receipt's base is the revision the run read.
    - Test: rust/c600-jumble-tool/tests/tool.rs::ct_lb6_03_the_declared_class_matches_each_exact_entry_definition
  - Leaf: kernel:receipt(Id)
    - Spec: The receipt's id is the run's proposal ID.
    - Test: rust/c600-jumble-tool/tests/tool.rs::ct_lb6_03_the_declared_class_matches_each_exact_entry_definition

## Binding

- Source sha256: b577d9abe539f2816b0b306d676e8b69674f1c532cebc4aa2f9d35bfed5c863e
- Closure sha256: 7a34f57e80f08ddf827c3241436c554addff0acdaad0e5be6b43b5cb226f7427
- Model identity: {"contract_rev":"state-contract 2026-11-15 A1-A6","menu_id":"fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c","menu_order":"5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c","model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"jumbling"}
- Decomposition sha256: e25cea272a1302ddec9b9f07dc9d72416ca039be8724a21f066de6650a73f51a
- Statements:
  - jumble_checker entries propose the named word unchanged
  - the pinned I_a menu replays J1's journal with its recorded digests
  - a menu letter followed by its inverse at the same cap returns every piece to its pose
  - jumbling-theory-card-6@491663cb04a1065a0e94a8300fd225991c6cba95:After an admissible letter at a cap, every letter at the same cap is admissible

## Review

Reviewed by the mathematician on 23 November 2026 (EV5.1, LP4-11) at 1775302f: the derivation's steps, the reason, the failure example and what an answer does not mean. It found M6 (major: the second letter applies because a twist at c moves only the pieces inside H_c⁺, rigidly, and creates no straddler of c, not because of the solved state), fixed in c152350f. The mathematician's scoped re-check of 23 November 2026 confirmed the fix against card 6 and Proposition 2.2. The leaf specifications and test paths are engineering bindings and were not part of the review. The owner's human test of 26 November 2026 (post-run check M25) found that step 2's same-cap argument stood in no justification statement and that the record did not say that item 12 is a jumble: the fourth statement, a lemma with card 6 as its evidence, and step 2's text now say both. Post-run check M26, that the first given's leaf field holds the pinned menu rather than a leaf, is kept as it is: the record format defines a given's leaf as the leaf call or certificate the given is read from. The mathematician's scoped check of 26 November 2026 found the new text true, the lemma as Proposition 2.2 of the theory draft and the menu numbering on the fixture's menu in exact arithmetic; its four minor points are applied: the binding lists the fourth statement, the step map maps step 2 to the preview leaf on the lemma, and two wordings. Rebound on 1 December 2026 to the source whose entries take pinned `MenuWord` arguments (IR line, P2-10 (a) Option A); the derivation, its steps and the statements are unchanged, and that rebinding had no new review.

## Entries

- check_named_twist
- check_named_word

## Level

L1
