# Principle record: `representations`

Generated from the record file (D0, EV5.3); edit the record, not this page.

- Record file: [`docs/progress/1.0/principle-records/representations.json`](../../../docs/progress/1.0/principle-records/representations.json) (`68fd067b9825213bf51e4d782f2f7b9146945129dbf8206f43adb177336289b5`)
- Module reference: [`representations`](../reference/representations.md)
- Tool: representations tool
- Format: `c600-principle-record-draft` version 1
- Admission: current: complete, bound to this module and written against its current decomposition

A record supplies the means of understanding a tool's principle. It does not certify that anyone understands it (EV5.3, EV5.16), and a cited statement's word is that statement's word only.

## Specification

- Entry: filter_counts
  - Function: publishes the counts of pieces and slots in layer `layer` of cell `cell`, read from the `filter.preview` row
  - Inputs: predicate: record {cell, layer}, as the solver named it
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: a view: record {cell, layer, pieces, slots}
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L1
  - Domain: every cell 0 to 599 and every layer of that cell
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the view is one record of counts; a layer with no piece has the count 0, which is an answer, not an empty one
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope: outside the manifest's model: the rows refuse a cell or layer that is not the model's (KN2), and no view is published
- Entry: apply_filter
  - Function: keeps the named filter preview as the workspace record `filter.apply`
  - Inputs: preview: record {epoch, job}, the filter preview the solver applies
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: a workspace record `filter.apply`
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L1
  - Domain: every filter preview of the session
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the answer is one value, never an empty collection
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope: a preview that is stale or not the session's is refused by the layer; nothing is kept
- Entry: effect_scope
  - Function: publishes the named effect scope as a view
  - Inputs: scope: the scope text the solver chose
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: a view of the scope text
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L1
  - Domain: every scope text the shell offers
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the answer is one value, never an empty collection
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope: a scope the shell does not offer is the solver's text, shown as given; it filters nothing by itself
- Entry: save_set
  - Function: keeps the named set of pieces, slots or cells as the workspace record `set.save`
  - Inputs: kind, members, name: the set the solver named
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: a workspace record `set.save`
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L1
  - Domain: every named set of the model's objects
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the record is kept as named; an empty member list is kept as an empty set the solver named
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope: members outside the model are refused by the layer; nothing is kept
- Entry: compare_cells
  - Function: publishes the fewest face steps between two named cells, read from the `structure.compare` row
  - Inputs: first, second: two cells, 0 to 599, as the solver named them
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: a view: record {first, second, steps}
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L1
  - Domain: every pair of cells 0 to 599
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the answer is one value, never an empty collection
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope: outside the manifest's model: the rows refuse a cell or layer that is not the model's (KN2), and no view is published
- Entry: layer_predicate
  - Function: keeps the named layer predicate as the workspace record `structure.layer`
  - Inputs: cell, layer: the layer the solver named
  - Parameters:
    - None: the entry has no parameter beyond its inputs
  - Budget:
    - None: the entry sets no budget of its own: a run is bounded by the run limits of the job that runs it (KN7.7)
  - Output: a workspace record `structure.layer`
  - Puzzle: 600-cell-Full
  - Menu:
    - None: 600-cell-Full has no menu: its 1,200 generators are the model's
  - Level: L1
  - Domain: every cell 0 to 599 and every layer of that cell
  - Tie rule:
    - None: the answer is one value: the entry ranks nothing and chooses among nothing
  - Empty answer:
    - None: the answer is one value, never an empty collection
  - Negative scope:
    - None: the entry answers no yes-or-no question, so it has no negative answer
  - Outside scope: outside the manifest's model: the rows refuse a cell or layer that is not the model's (KN2), and no view is published

## Justification

- Kind: by_definition
  - Statement: representations entries publish or keep what the solver named and what the kernel rows answer
  - Text: Each entry publishes a view of what one kernel row answers for the solver's named objects, or of the solver's own named text, or keeps the solver's named value as a workspace record: it chooses no object and changes no puzzle state, and an entry that keeps a value writes only that workspace record.
  - Evidence:
    - None: a definition: the entries' checked source is their own statement
- Kind: by_definition
  - Statement: the face-step distance between cells is zero from a cell to itself
  - Text: A distance counts the steps of the shortest path between two cells through shared faces; the path from a cell to itself has no step.
  - Evidence:
    - None: a definition: the path from a cell to itself has no step

## Worked instance

- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Level: L1
- Input:
  - Cells:
    - 7
    - 7
  - Base: solved
- Expected:
  - Claim: first
    - Value: 7
    - From step: 1
  - Claim: second
    - Value: 7
    - From step: 1
  - Claim: steps
    - Value: 0
    - From step: 2
- Fixture: rust/c600-docs/tests/ct_lb6_01.rs::fixture_representations

## By hand

- Step map:
  - Map:
    - Node: representations.compare_cells
      - Statement: representations entries publish or keep what the solver named and what the kernel rows answer
      - Step: step 1
    - Node: kernel:read_snapshot(structure.compare)
      - Statement: the face-step distance between cells is zero from a cell to itself
      - Step: step 2
    - Node: kernel:publish_view
      - Statement: representations entries publish or keep what the solver named and what the kernel rows answer
      - Step: step 1
  - Unmapped nodes:
    - kernel:read_snapshot(filter.preview)
    - kernel:write_workspace(filter.apply)
    - kernel:write_workspace(set.save)
    - kernel:write_workspace(structure.layer)
    - representations.apply_filter
    - representations.effect_scope
    - representations.filter_counts
    - representations.layer_predicate
    - representations.save_set
  - Unmapped steps: none
- Reason:
  - Statement: the face-step distance between cells is zero from a cell to itself
  - Idea: To go from a cell to the same cell you take no step, so the distance is 0.
  - Terms:
    - cell
- Failure:
  - Hypothesis: the two named cells are the same
    - Outcome: weaker conclusion: for two different cells the distance is at least 1; the instance does not show its value
- Not meant: A view shows counts and distances of the objects the solver named. It does not choose a cell, a layer or a set for the solver, and it changes no state.
- Givens:
  - Name: first
    - Value: 7
    - Leaf: kernel:read_snapshot(structure.compare)
  - Name: second
    - Value: 7
    - Leaf: kernel:read_snapshot(structure.compare)
- Steps:
  - Check: The solver names cell 7 twice, and the view names the cells it compares.
    - Result: 7
  - Check: The shortest face-step path from a cell to itself has no step: 0.
    - Result: 0
- Prerequisites:
  - Terms:
    - cell
    - piece
    - sticker-slot
  - Records: none
- Leaf specs:
  - Leaf: kernel:publish_view
    - Spec: A view carries the run's value to the shell; it changes no state.
    - Test: rust/c600-repr/tests/served_rows.rs::each_served_row_runs_its_entry_and_completes_as_its_kind_says
  - Leaf: kernel:read_snapshot(filter.preview)
    - Spec: The piece and slot counts of a named layer of a named cell, read from the model.
    - Test: rust/c600-repr/tests/served_rows.rs::each_served_row_runs_its_entry_and_completes_as_its_kind_says
  - Leaf: kernel:read_snapshot(structure.compare)
    - Spec: The fewest face steps between two named cells, as 0.4's structure explorer counts them.
    - Test: rust/c600-repr/tests/served_rows.rs::each_served_row_runs_its_entry_and_completes_as_its_kind_says
  - Leaf: kernel:write_workspace(filter.apply)
    - Spec: Keeps the applied filter preview in the workspace.
    - Test: rust/c600-repr/tests/served_rows.rs::each_served_row_runs_its_entry_and_completes_as_its_kind_says
  - Leaf: kernel:write_workspace(set.save)
    - Spec: Keeps the named set in the workspace.
    - Test: rust/c600-repr/tests/served_rows.rs::each_served_row_runs_its_entry_and_completes_as_its_kind_says
  - Leaf: kernel:write_workspace(structure.layer)
    - Spec: Keeps the named layer predicate in the workspace.
    - Test: rust/c600-repr/tests/served_rows.rs::each_served_row_runs_its_entry_and_completes_as_its_kind_says

## Binding

- Source sha256: 47d00bb8260e59b32a95166a7484db84add570039c7e97b2bccf0cef02bfff9c
- Closure sha256: 3c088beecd04dc909198b886ae939c7d50d7b554fed3f6b8eff5c31c555b1d6f
- Model identity: {"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}
- Decomposition sha256: b9471e3149c1e9e0852ef951d010d9524d1d4fc9b9ca948d1063689a0dd54200
- Statements:
  - representations entries publish or keep what the solver named and what the kernel rows answer
  - the face-step distance between cells is zero from a cell to itself

## Review

Reviewed by the mathematician on 23 November 2026 (EV5.1, LP4-11) at 1775302f: the derivation's steps, the reason, the failure example and what an answer does not mean. It found M15 (minor: distance 0 from a cell to itself holds by definition, not by a certificate), fixed in c152350f. The mathematician's scoped check of 25 November 2026 confirmed the fix: the argument's kind is by definition, with no evidence. The leaf specifications and test paths are engineering bindings and were not part of the review. The owner's human test of 26 November 2026 (post-run check M30) found that the first statement's text said the entries change no state, while three of them write the workspace: it now says that they change no puzzle state and that an entry that keeps a value writes only that workspace record. The mathematician's scoped check of 26 November 2026 found the new clause true of all six entries, and corrected the text's first clause for effect_scope, which publishes the solver's own named text and reads no kernel row.

## Entries

- filter_counts
- apply_filter
- effect_scope
- save_set
- compare_cells
- layer_predicate

## Level

L1
