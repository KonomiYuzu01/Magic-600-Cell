//! The representations tool, headless half (LP3, C6): LB6.5's row "Representation, work-set and filter tools", class
//! `view_aid`, over LB4's layouts and atlases, map property checks and linked selection.
//!
//! - [`layout`]: sheets and atlases as display plans with their source maps, the layout filter that leaves the
//!   analysed set alone, and linked selection with its computation counter (LB4.4, EV3.10).
//! - [`chart`]: a survey of a chart over camera poses, exact verdicts at exact poses and display data everywhere
//!   (LB4.2), and the admission of a user chart as far as `c600-display` reaches it (LB4.3).
//! - [`tool`]: the tool's 600 Cell Script source, its manifest, the review of its class against the exact entry
//!   definitions and the row set, and the form of a review record (BND.37).
//! - [`rows`]: what each of the tool's six rows needs from the command layer, what the layer meets of it and what
//!   remains. A host serves all six rows with the tool's entries.
//! - [`applied`]: the applied filter's display: durable `filter-1` definitions (live or frozen, resolved on the
//!   present state) and legacy `{epoch, job}` references while their preview and reads stand, with distinct
//!   [`applied::Unavailable`] status and unrestricted mechanical analysis (LB4.4).
//!
//! The crate draws nothing and owns no device, renderer, clock or session. It builds on the public APIs of
//! `c600-display`, `c600-tools`, `c600-check` and `c600-command` and repeats none of their logic: picks are resolved
//! by `c600-display`'s host through the installed source map, exact chart checks are `c600-display`'s, and each
//! entry's admission is `c600_check::admit_built_in` with the class rows of [`tool::class_rows`]. Every result of its
//! tests is source or synthetic evidence; none is Windows, DirectX, input, long-session or performance evidence.
//!
//! # Drafts
//!
//! Each choice below is this crate's own and settles nothing in the chapters it names.
//!
//! - LB6.5, BND.27: the tool's manifest is Rust data in [`tool::manifest`], because the IR draft and the syntax carry
//!   no manifest yet (LG5.2, PS1.15). It declares the one class `view_aid`.
//! - LB6.5: one module, `representations`, with six entries, one for each row. `filter_counts` is a view; the other
//!   five are commands, because the solver invokes their rows with arguments. `set.save`'s entry takes the members as
//!   `List<Nat>`, the list type the IR draft gained in LP2 (pull request 176).
//! - LG2.2, KN1.5: an entry takes a natural where its row takes a cell or a layer, a record of two naturals, `epoch`
//!   and `job`, where its row takes a filter-preview reference (the layer's `FilterPreviewRef` form), a list of
//!   naturals where its row takes canonical object references, and text where its row takes one of two named values,
//!   because the IR draft has no identity or reference type. The snapshot queries and workspace records the
//!   entries name (`filter.preview`, `structure.compare`, `filter.apply`, `set.save`, `structure.layer`) are the rows'
//!   own IDs. A served row's records reach the command layer as its job's output; C5's host bridge answers the two
//!   snapshot queries from LP2's structure rows (pull request 262) with the tariffs H-08's `reads` hold since the
//!   freeze (CM.18).
//! - BND.37, BND.63: the class review in [`tool::review_class`] reads `view_aid` as: no entry prepares a preview or
//!   calls what the checker cannot resolve; no entry requests a capability or has a file, randomness or budget effect;
//!   a workspace change sits in a command that serves a workspace row and reads no state-derived data, so that what
//!   it stores is what the solver named; every row is a query, view or workspace row of the stored command table
//!   that takes no user-action token and needs no commit preview. The review follows no value through an entry's
//!   body: "reads no state" is the checker's summary of the whole entry.
//! - BND.57: BND.57's rows by class do not exist as data, so the class lists the grant-table rows the shipped entries
//!   use ([`tool::class_rows`]): the snapshot reads `filter.preview` and `structure.compare`, a published view, and the
//!   workspace records `filter.apply`, `set.save` and `structure.layer`. The built-in column refuses an entry that
//!   uses another row, and it refuses a store of a word the solver did not name at the write (LP2's column, pull
//!   request 170).
//! - BND.37, KN5: the row test in [`tool::row_within_view_aid`] reads a row's kind, token and preview rule and
//!   nothing else. The stored table has no field that says a query row prepares a commit preview, so
//!   `operation.preview` passes the row test, and an entry that proposes to it is found by the entry review instead.
//! - LP3 plan, C6: [`rows::NEEDS`] writes the completion kind, receipt and undo entry each of the six rows needs, what
//!   the command layer meets of them and what remains. They are requirements read from H-08's row fields and EV4.15,
//!   not a contract: the command layer decides them as it builds the rows. Its serving of the rows is LP2's draft
//!   (pull requests 200, 202, 203 and 256).
//! - LP3 plan, C6 and C5's item 1: the host that serves the six rows is a test host (`tests/served_rows.rs`), because a
//!   host in this crate would make `c600-run` a dependency of the library; the tests take it as a dev-dependency. It
//!   runs an entry in process through `c600-run`'s boundary, maps a job's arguments to the entry's parameters by name
//!   (a `FilterRef` to the predicate record its job wrote), answers the two snapshot reads on the session's command
//!   layer with the kernel rows C5's host bridge serves them with (`c600_tools::kernel_rows`), and gives the run the
//!   job's provenance blocks as its inputs (BND.22). A shell job carries none, so its run takes the manual record of a
//!   word the solver named (`c600_tools::tool::named_word_block`); a running program's job without blocks fails. The
//!   source route runs the same entry in process on the same arguments at the same revision without the layer (not
//!   C5's runner `c600-lp3-source` or the runtime's own process), and the two routes give the same value, views and
//!   records.
//! - BND.37, CT-BND-15: an entry digest is the SHA-256 of a line naming this draft, the module, the entry and the
//!   SHA-256 of the module's source bytes ([`tool::entry_digest`]). A review record ([`tool::ReviewRecord`]) names the
//!   tool, the reviewer, the class, the source digest, every entry digest and the row set. BM5's review has not
//!   happened: the crate ships the record's form and its check, and no record.
//! - BND.37, CT-LB6-03: the class review covers every exported function of the tool's module, so an export the
//!   manifest does not list is a finding; [`tool::review_source`] reviews source bytes only under the manifest that
//!   names their SHA-256, and finds bytes that do not lower. A blank reviewer name is no reviewer.
//! - LB4.4: a representation is one display plan whose primitive 0 is its sheet or atlas and whose primitive 1 is a
//!   set overlay holding the mechanically analysed set with its exact-set digest. A layout filter rebuilds primitive
//!   0, the instance list and the source map's entries only. Filters of trees, complexes and graphs, and of layouts
//!   with edges or triangles, are not built.
//! - LP3 plan, C6 and K2 P5, the applied filter's display ([`applied`]): `filter.apply` holds the applied definition
//!   itself, so the display resolves it on the present state, after a twist, an undo and a reopen too. A live query
//!   follows the state and the sets it names, a position filter keeps its positions, and an identity filter follows
//!   its pieces. `fresh_filter_preview` gates the apply (LI.41), not the display. A definition that nothing can check
//!   yet, whose named sets were written again, or that belongs to another format or model leaves the layout
//!   unfiltered, with the reason ([`applied::Unavailable`]), and makes no piece eligible for work. The reference that
//!   sessions applied before is shown while the layer keeps the preview it names and the preview's predicate stands.
//!   A slot is a place: it is kept when its position is selected. A sticker and a piece are identities: they are kept
//!   when the piece is in a selected position now, wherever its home is, and a certificate point by its witness piece.
//!   The members name no cell, grip, cap or orbit, so no occurrence of one is kept while a filter applies.
//! - LB4, linked selection: a representation with no occurrence of the selected object answers
//!   [`layout::Linked::NoImage`], a case of its own beside the images. An unknown relation (EV3.9) is not modelled
//!   here; `c600_jumble_tool::relation` has one at pose level, a slot's current occupant, with "none: off the
//!   lattice" and `unknown` as two values (C8).
//! - EV3.10: a linked selection is computed for its inputs (the selected object, the target plan, its subject and
//!   base state, and the map's entries) and kept; [`layout::LinkedSelection::frame`] reads it and computes nothing.
//! - LB4.2: between exact poses a survey takes the display decision for each vertex as a caller-supplied function,
//!   whose default is the CPU reference's own exclusion neighbourhood. The repertoire is `c600-display`'s draft
//!   (RPI.34 [O]): stereographic and projective charts over unions of cells with exact vertices in Q(√5), with the
//!   properties domain, injectivity, embedding, isometry, homomorphism and section membership. A survey checks the
//!   stereographic chart only, the chart the CPU reference evaluates.
//! - LB4.3: a user chart is bound to its stage when one of the chart's stages names the stage description's digest as
//!   its definition ([`chart::admit_user_chart`]), and the stage must be a vertex stage, since a chart maps positions.
//!   The description stands for what the stage checker would read from a checked stage module; that checker, HLSL
//!   compilation and every device step are not built in `c600-display`.
//! - EV3.10, CT-EV3-06: the relations counted in this crate's tests are the linked selection above and the
//!   relationship strip's record, each with, in `c600-view`, a view's recomputation counters. Of the strip's typed
//!   relations, only a slot's current occupant at pose level is built, in `c600_jumble_tool::relation` (C8); the tests
//!   carry it in the strip's data contract, `c600_display::strip`, and compute it in a view's run at named revisions.
//!
//! # Not built
//!
//! What the rows still need, with the API a host would use. C6 changed nothing in `c600-command` or the kernel. Of the
//! items below, LP2 has built the command layer's part of a running program's job and of the two snapshot reads, and
//! LP3 the host's part of the two reads. LP2 has also built the `CanonicalObjectRefs` form (pull request 269), so the
//! layer refuses a member that is no piece or position at admission, and `set.save`'s saved sets (pull request 337):
//! the layer writes each saved set's own record `set/<name>` and gives its exact-set digest as the result reference
//! (`c600_command::sets`), so `set.save` needs nothing more. [`rows::NEEDS`] gives the same per row.
//!
//! - `filter.apply`: built through both routes. The layer serves the row (LP2's pull request 256: the gate
//!   `fresh_filter_preview`, the `filter` preview rule, the `FilterRef` and `FilterPreviewRef` forms and a workspace
//!   inverse), and the legacy entry `apply_filter` retains its pinned contract while the layer publishes the complete
//!   versioned `filter-1` definition to `filter.apply`. [`applied`] displays durable `filter-1` layer filters across
//!   predicate overwrites, newer previews, undo/redo and reopen, while preserving strict legacy `{epoch, job}`
//!   unavailable diagnostics when reading older journals.
//! - A running program's job: LP2's `CommandLayer::invoke_with_inputs` (pull request 264) takes the provenance blocks
//!   of an invocation's arguments, and `ProgramJob::inputs` holds them. The test host builds a running program's block
//!   from the run's context (`Boundary::block`), and the job's run takes it as its input. The test host stands in for
//!   the runtime's adapter, which invokes the rows with `Caller::Runtime`: no program operation reaches a served row.
//!   LG3.1's effects have none, the solver invokes a command, and a program reaches a row only by a proposal (KN5.9),
//!   whose arguments the host builds from the word (`c600_tools::bridge`). An operation that did would change the
//!   boundary between the runtime and the host (PHS.52), so none is planned.
//! - The two snapshot reads: built through both routes. The entries pass their arguments with
//!   `read_snapshot<T>(query, x)` (pull request 199): `compare_cells` the two cells, `filter_counts` the layer
//!   predicate. C5's host bridge answers `structure.compare` and `filter.preview` from LP2's structure rows (pull
//!   request 262: `CommandLayer::compare_cells` and `layer_counts`, which read no state and refuse with Jumble on)
//!   with `c600_tools::kernel_rows`. What is not built: a reference type in the IR, so `filter_counts` takes the
//!   predicate as a record of its cell and layer, which the host reads from the record the predicate's job wrote.
//!   H-08's `reads` hold the two reads and their tariffs since the command table's freeze (CM.18).
//! - `view.effect.scope`: a display that applies the published scope.

#![forbid(unsafe_code)]

pub mod applied;
pub mod chart;
pub mod layout;
pub mod rows;
pub mod tool;
