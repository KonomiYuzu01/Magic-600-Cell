# Principle record: the built-in setup search

By hand; checked by `tools/language/docs.py --check`, which resolves every link and every cited test. It has the parts
that LB6.2 asks of a principle record. The [generated records](principles/README.md) are bound to language modules. This
one is not: it is about two rows of the program, `setup.search` and `setup.row.use`, which are kernel and command-layer
code. A solver's own tool reads the same table through [`guarded_setups`](principles/guarded_setups.md).

A record gives the means to understand a tool. It does not say that anyone understood it (EV5.3). The terms are those of
the [glossary](../progress/1.0/glossary/glossary.md); a way is a setup S of the table, and "a way undone" is S′.

## Boundary class

`setup_search_named_target` (BND.27): propose setups that keep the buffers fixed, for a place that the solver names. It
rests on BND.1. The class is declared here and grants nothing by itself. Its review (LB6.3, BM5) is **open**, and so is
the review of this page: nobody but its author has read it yet.

What the class asks, and where it is held:

| The program never | Held by |
| --- | --- |
| starts a search, or names a place or a buffer | `rust/c600-command/tests/setups.rs::only_the_solver_s_press_through_the_host_is_a_search` and `rust/c600-command/tests/setups.rs::no_way_without_a_named_place_and_the_two_buffers_that_the_table_keeps` |
| ranks, marks, shortens or leaves out a way | `rust/c600-command/tests/setups.rs::the_list_is_the_whole_table_in_its_own_order` |
| fills Core, or gives a macro | `rust/c600-command/tests/setups.rs::a_way_is_one_step_around_the_solver_s_core` |
| passes a way off as the solver's own word: the draft, the history and a macro of it name the table | `rust/c600-command/tests/setups.rs::an_operation_around_a_way_is_not_noted_as_typed` and `rust/c600-command/tests/setups.rs::a_macro_of_a_way_still_names_the_table` |
| turns the puzzle: the draft waits for the solver's preview and commit | the same test: no piece moves |

## Specification

- **Function.** `setup.search` lists the ways of one table to one position. `setup.row.use` writes one of them into the
  draft: Prepare is the way undone, Cleanup is the way. Both say that they are a way of the table, and which one.
- **Inputs.** The named place: the Target, or the position where the wanted piece is now. The two buffers that the solver
  assigned. The table: the execution tree of the place's orbit, part of the model.
- **Parameters and budget.** None. The table is finite, and a list is read whole: at most 60 ways.
- **Output.** For each way its letters and their number, in the table's own order; and what the list covers: the table's
  family and orbit, the longest way of the table (20 turns), the base and the two buffers.
- **Puzzle, menu, level.** 600-cell-Full with Jumble off; no menu, since its 1,200 generators are the model's; L3.
- **Domain.** Every position of the 35 moving orbits except the orbit's two certified buffers.
- **Tie rule.** None: no way is preferred.
- **Empty answer.** It does not occur in the domain: the table has at least one way to each position. Outside the domain
  the answer is a sentence that says which condition is missing, never an empty list.
- **Negative answer.** A refusal speaks of this table only. With other buffers than the table's it says that the table has
  no such ways, not that there are none.

## Justification

Three positions of one orbit take part: buffer A, buffer B and the **base**, the reference position of the model's stars,
which is the position of the tree's first node.

1. **A way keeps the buffers.** Each turn in the table moves neither buffer. *By computation over all 35 trees:*
   `rust/c600-command/tests/setups.rs::no_turn_of_the_table_moves_a_buffer`.
2. **A way leads from the base to its position.** *By computation at each use:* the layer takes the letters from the
   kernel, moves the pieces' slots with them, and refuses the way when the position does not come to the base or a buffer
   does not stay.
3. **Lemma.** Let S be a way from the base to the position X, and let the solver's macro M cycle A to B to the base (and
   the base to A). Then S′ M S cycles A to B to X. *Proof:* S′ leaves A and B and carries X to the base. So a piece at A
   is still there when M starts, goes to B, and stays. A piece at B goes to the base, and S carries it to X. A piece at X
   comes to the base, M carries it to A, and it stays.
4. **Everything else.** A piece that M does not move after S′ goes back to where it was, for S undoes S′. So the whole
   word moves exactly as many pieces of each orbit as M does. *Replay:*
   `rust/c600-command/tests/setups.rs::the_whole_word_moves_what_the_macro_moves_and_nothing_else`, in O33, O00 and O34,
   against the model's certified stars, letter for letter.

## Worked instance

O33, solved. Buffers 2712 and 175618, base 35778, Target 7914. The table has one way, node 100: the two turns 37, 256.

- **Givens**, read from the kernel: turn 37 carries 35778 to 54270; turn 256 carries 54270 to 7914; neither moves 2712
  or 175618.
- **Steps for a person, three.** Undo 256, then 37: 7914 goes to 54270 and on to 35778. A macro for 2712, 175618 and
  35778 cycles the three. Then 37 and 256: what came to 35778 goes to 54270 and on to 7914.
- **Expected.** Prepare is -256, -37 and Cleanup is 37, 256. The whole word cycles 2712, 175618 and 7914.
- **Fixture.** `rust/c600-command/tests/setups.rs::the_worked_instance_of_the_principle_record`.

## Decomposition

`setup.search`: the named place (`setup_place`: the Target's record, the buffers' records, the kernel's positions and
certified buffers), then the nodes of the table there (`setup_nodes`) and their letters (the path of the kernel's star).
`setup.row.use`: the same, then the net effect of the way, then one journal action with two records. Both are in
`rust/c600-command/src/layer/setups.rs`; `renderer/bridge/host/src/setups.rs` shows the list.

## By hand

- **Reason.** Bring the piece to where the macro works, let it work, and take everything back. This is conjugation: the
  same cycle, at another place. Steps 1 to 4 above are its parts, and each is used in the instance.
- **Failure, for each hypothesis.**
  - *Core cycles other positions than the two buffers and the base.* The word then does something else: where M has
    another position Y in the place of the base, the piece goes to where S carries Y, which is not X. The program does not
    check this when it writes the phases. The preview shows the effect.
  - *Other buffers than the table's.* A turn of the way may move them, so step 1 falls. The search refuses.
  - *Prepare and Cleanup changed over.* X does not come to the base. The replay above checks that the result differs.
  - *A turn between the search and the use.* The place may have another piece. The use refuses until the Target is named
    again.
- **Not meant.** That a listed way is the shortest: there are words that the table does not have, and some may be shorter.
  That a way is a good choice. That the macro in Core is right. That other orbits stay as they were: as many of their
  pieces move as M moves, at other places.
- **Prerequisites.** Position, orbit, buffer, target, setup, star, macro.
- **Leaf specifications.** The table's nodes at a position:
  `rust/c600-tools/tests/setups_row.rs::the_kernel_names_the_table_s_nodes_for_every_position`,
  against a second reader of the file.
