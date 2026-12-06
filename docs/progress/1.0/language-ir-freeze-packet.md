# Syntax and IR freeze: the packet for the owner's card

Status: **frozen.** The owner signed on 6 December 2026, taking every recommended option
([decision](../../wiki/decisions/owner-decisions-2026-12-06-ir-freeze.md)). The renames of section 1.4 merged as pull
request 471 (`cb3d9918`) and H-08's kernel rows as pull request 472 (`33256968`); the read construct was not split
(section 1.5). Below, the names are the drafts the packet was signed on, and section 1.4 gives each one's frozen name.

The IR line built the constructs that reading 14 (owner, [22 November 2026](../../wiki/decisions/owner-decisions-2026-11-22-lx-bars-freeze.md),
item 8) indexed with the IR's freeze. Its plan is [language-ir-freeze-plan.md](language-ir-freeze-plan.md); the
candidate is main after the line's pull request (#465) and the fixes for the freeze review (#470, section 6). The top
integrator puts one card to the owner, as for LP3's command
table ([command-table.md](command-table.md)): one PHS.52 amendment (chapter 12) that freezes section 1, takes
section 2's disposition of form 2 and records section 3's readings. After the signature, and not before, the renames of
section 1.4 and the split of section 1.5 land in one commit, with the format packet's FP.1 pin refresh.

Every name below is the draft the line built (PHS.49). "As built" means as the candidate's code and its tests have it;
the crate documentation and `rust/README.md` hold the detail.

## 1. What freezes

### 1.1 The syntax: `6cs-draft-1`, candidate A as built

Candidate A (LQ13, owner, [16 November 2026](../../wiki/decisions/owner-decisions-2026-11-16-lq13.md)) with the forms
the line added. Each parses, lowers, checks and formats canonically and idempotently (CT-LG1-03; `c600-syntax`).

| Form | Source | Lowers to |
| --- | --- | --- |
| Tower types | `Piece<P>`, `Sticker<P>`, `Slot<P>`, `Pose`, `PoseTableIndex`, `Digest<P,L>`, `LevelValue<P,L>`, `State<P>`, `PoseTable`, `Reachability<P>`, `Evidence`, `Verdict<P,L>`, `Verdict<P,L,G>`, `Partial<T>`, `Holds<P,G>`, `Cost<P,U>`, `Derivation<P>`, `WordEqualityKey<Jumbling>` | The IR types of section 1.2 |
| Indices | `P` is `Full` or `Jumbling`; `L` a level (`poses`, `sticker_class`, `labels`, `region_class`, `position`, `coset`, `tree_data`, `shape`); `G` a goal (`exact_pose`, `sticker_test`, `lattice_placement`, `low_height`, `retained_checkpoint`, `label_checkpoint`); `U` `generator`, `menu_letter` or `ui_action` | The IR's index enums, by their `name()` |
| Kernel rows with a static index | `snapshot<P>()`, `project<L>(s)`, `compare<L>(a, b)`, `check<G>(s)`, `check<low_height>(s, bound)` | `Expr::Kernel` |
| Kernel rows without one | `digest(v)`, `derive(s, w)`, `import(t, r)`, `reachability(s)` | `Expr::Kernel` |
| Certificates and costs | `imply<G>(h)`, `imply<low_height>(h, bound)`, `to_cost<P,U>(n)`, `cost_value(c)` | `Prim::Imply`, `Prim::ToCost`, `Prim::CostValue` |
| Sum type declarations | `type Shape {`, then one constructor per line (`circle(Nat);`, `empty();`), then `}`, at column 1; `export type` | `TypeDecl` |
| Constructors | declared: `circle(3)`, `m.circle(3)` from an imported module; built-in, with their type as the one type argument: `unknown<Verdict<Full,labels>>("reason")`, `total<Partial<Nat>>(x)`, and the `open` and `promised` claims `import` takes. The evidence-bearing constructors `yes`, `no`, `witnessed`, `by_theorem` and `refuted` are the host's (Astra IR-07, FREEZE-05): a program forwards a host-made verdict or claim and never builds one, nor evidence, a certificate or a derivation (`yes<Verdict<Jumbling,labels>>(e)`, `yes<Evidence>()`, `by_theorem<Reachability<Full>>(e)` and `derived<Derivation<Jumbling>>(s)` are `LG2:type.mismatch`, and the loader refuses such IR). Of the five reachability constructors, a program builds `open` and `promised` and matches all five | `Expr::Construct` |
| Constructor matches | `match v { yes(e) => ...; no(e) => ...; unknown(r) => ...; }`, binders a name or `_`, an optional last `_` arm | `Expr::Case` |
| Rotation requests (T3) | the type `RotationRequest` (jumbling only, opaque and exact); the literal `rotation<menu_direct>(cap, "line")` or `rotation<menu_drag>(cap, "line")`, the cap a natural literal and the line a string literal; `resolve(r)`, a `MenuWord` of one letter | `Ty::RotationRequest`, `Expr::Kernel` with `KernelOp::Resolve` |

Drafts in the forms (T1b): the formatter writes type arguments joined by "," with no space; a literal pattern that
would read as a constructor pattern is parenthesized; six kernel-row names are reserved (`digest`, `derive`, `import`,
`reachability`, `cost_value` and `resolve`), while the seven indexed operations (`snapshot`, `project`, `compare`,
`check`, `imply`, `to_cost` and `rotation`) and the 13 built-in constructors (`yes`, `no`, `unknown`, `total`,
`partial`, `undefined`, `witnessed`, `by_theorem`, `promised`, `refuted`, `open`, `derived` and `refused`) stay
contextual (a call with type arguments always names them; a module's own function of that name is called without),
because existing modules use `check` and `compare` as names (FREEZE-20; whether the six stay reserved is the owner's
pick in section 1.4); lowering gives a kernel row the declared type `_`, which takes the type the checker computes, and the
interpreter holds the host's answer to that type; a match mixes literal and constructor arms never.

### 1.2 The IR: `c600-ir-draft-1` with the identity tower

As built in `c600-ir`, checked by `c600-check` and run by `c600-run` (the plan's section 2 gives each clause):

- **Indices and types.** `Puzzle`, `Level`, `Goal`, `CostUnit`, `ReachKind`; the `Ty` variants of section 1.1's
  table; `Holds(Puzzle, Goal)` (a certificate names its goal; its level is the goal's); a bare `WordEqualityKey` is
  600-cell-Full's key; sum types are neither portable nor keys; the function type carries the approximate-control bit
  (LG2.22).
- **Nodes.** `Expr::Construct`, `Expr::Case`, `Expr::Kernel { op, args, ty }` with one `KernelOp` per row
  (`Snapshot(P)`, `Project(L)`, `Digest`, `Compare(L)`, `Derive`, `Import`, `Reachability`, `Check(G)`,
  `Resolve`), `Prim::Imply`,
  `Prim::ToCost`, `Prim::CostValue`; `exact_less` on `Text` by scalar value (T4).
- **Checker codes**, all registered in chapter 13: `LG2:type.identity_mismatch`, `level_mismatch` (a `Partial` used as
  a total value included), `cost_unit_mix` (a bare count where a cost is expected included), `reachability_missing`,
  `mode_mismatch`, `verdict_required`, `word_key_not_executable`, `mismatch`; `imply` follows LG2.11's edges only, and
  sticker test ⇒ label checkpoint goes through `check<label_checkpoint>`, which reads the state's own claim. A
  goal-indexed type is checked wherever it is written: `Verdict<P,L,G>` needs `L` to be `G`'s level and `G` defined
  on `P` (IR-08). A callable keeps its effects through `Partial` and sum payloads and through generic substitution
  (IR-02). A generic call binds each type variable once and consistently, through parameters, record fields,
  payloads and a callable's parameters and result: a callable's parameter takes what the variable is bound to
  elsewhere only if it accepts it exactly, with no approximate-to-exact or qualifier widening, and a returned
  callable's signature takes the call's bindings, so no generic route hands an approximate number to `Holds`, a Full
  state to a jumbling one or a partial value to its payload (`LG2:type.mismatch`; critical-path read G-1). Inside a
  generic body its signature's type variables are fixed: the body supplies a `T` only from a value of type `T`, so
  `fn launder<T>(x: T) -> T { true }` is `LG2:type.mismatch` (critical-path read, shard 1). A literal
  `match` on a verdict that lets `unknown` read as `no` is `LG2:type.verdict_required`, statically
  and, for a generic scrutinee, at run time (IR-09). A built-in tool derives only a word the solver named, passed
  through direct helper calls; a computed word is `LG3:capability.not_granted` (IR-03, BND.57). The check walks a
  helper's body again only when the set of its parameters known to be named shrinks, so each helper is walked at most
  once more per parameter: its time is bounded by the calls times one plus the helpers' parameters, not by the subsets
  of parameters (critical-path read, shard 1; FREEZE-24; `c600-check/tests/tower.rs`,
  `the_named_word_check_stays_linear_across_many_subsets`).
- **Values** (T1c, `c600-run/src/tower.rs`): canonical IDs (4 bytes), digests (hex length / 2), costs (the count's
  integer size), sum values (a 4-byte tag, 8 per variable payload, the payloads), certificates, and host handles whose
  logical size the host declares. Canonical forms exist for IDs, digests, costs and `Partial`; none for a pose-table
  index, other sums, certificates or handles. Handles are never published, stored, keyed or compared by id; only a
  pose handle compares, by its exact key.
- **Rows and prices.** Construction is `value` then `visit` or `alias` per payload; a case is `branch`; `imply`,
  `to_cost` and `cost_value` charge no kernel units and reserve their result; a kernel row is one step named
  `kernel` with the host's tariff as kernel cost and its result bound as memory. `KN1:input.level_not_held` and
  `KN1:input.identity_mismatch` stop after a zero-charged step without asking the host; an answer of another type is
  `LG4:input.ir_rejected`, one over its bound `host_exhausted`. `exact_less` on text costs one step plus
  `text_per_scalar` on both scalar lengths and reserves its 1-byte `Bool`.
- **Wire** (`c600-runtime/src/codec.rs`, appended, nothing renumbered): value tags 28 to 34 (ID, pose-table index,
  digest, cost, sum, certificate, handle), type tags 32 to 48, request tag 7 (kernel rows), and the earlier 30 and 31
  for the jumbling word key and the control-bit function type; for rotation requests (T3), value tag 35, type tag 49,
  kernel operation 8 and class row 9. The child's protocol byte is 2: its answers gain `RefusedWithFact` (tag 4), and
  a stop may carry ERR.8's typed fact (IR-15).
- **Start and answers, the same in both executors.** Before the first step, each start argument is checked against
  its entry's declared type, indices included; against the value domain (a cost's count is never negative, a word's
  letters are 1 to 1,200, an object ID's index lies inside its model: 177,120 pieces and 259,800 sticker slots on both
  puzzles); and against the codec's canonical forms (G-2's predicates below). A generic entry's arguments must also
  bind each type variable to one type: numbers count as one type across `Int`, `Rat` and `Q5`, as exact equality
  does, and callables are not compared. Each failure refuses the start with `PS1:input.noncanonical_value` (IR-10,
  IR-17, FREEZE-04, FREEZE-07; critical-path read, shard 3). An object ID's range is also checked where a host answer
  enters and in the codec's encode and decode (FREEZE-07). The 16 MiB frame bounds every frame alike in both
  executors (FREEZE-08):
  - a job whose RUN frame exceeds it is refused at the start with `KN7:resource_limit.host_exhausted`;
  - a host answer, and a kernel request, a sink or an output a run sends, whose encoded size, header included, exceeds
    it stops the run at its row with `KN7:resource_limit.host_exhausted`, and one the codec cannot write stops it with
    `PS1:input.noncanonical_value`, as the child's call frame does (IR-16; critical-path read, shard 3);
  - a result whose DONE frame would exceed it ends as an error with `KN7:resource_limit.host_exhausted`, stopped at
    `entry#done`, with no value or output; its counters stay, and its rows and child records stay if they fit. The
    frozen chapters leave this outcome open; the candidate treats the way back to the host as part of the host, as
    for calls and answers.

  A refused derivation carries the kernel's certificates as
  `Evidence` bound to the base, the word and the refused prefix (IR-14, KN2.11, ONE.20). A bound module's run uses
  one `MenuAlphabet` for its approval check and for its rotation literals (IR-12), in the debugger's stepped run as in
  the other bound runs (critical-path read, shards 2 and 5).
- **Hosts** (T2): every kernel row is served by `c600-jumble-tool`'s rows (jumbling) and `c600-tools`' bridge
  (600-cell-Full), each with a declared tariff (section 1.6). Derived and imported states live in
  `c600_command::values::ValueStore`, one per engine epoch, keyed by their derivation (the base by its own store key: a
  root by `RevisionRef` or digest with its claim, a derived or imported base by its key, never by handle; the literal
  word's digest; the protection policy and the digest of the protected set) or, for an import, by the digests of the
  table and the claim with the model and menu identity. A value may be evicted and recomputed with the same result
  and charge (KN2.15, DET.16): the store keeps at most 64 derived or imported bodies resident and evicts the least
  recently used one past that, keeping its recipe and digest (critical-path read, shard 5). The cap bounds resident
  bodies only: roots are not evicted and live until their epoch ends, every recipe stays, and each handle the store
  issues adds an entry, so reading snapshots at 65 revisions keeps 65 roots (FREEZE-11). A handle of an ended epoch is
  `KN2:stale.epoch_changed`. A root already in the store serves its derivations for the
  rest of its epoch, until it is evicted; a revision base absent from the store is recovered only while it is the
  layer's head, otherwise `KN2:stale.value_unavailable`.
- **Records and refusals.** A run record has the forms `Ending::Fault` and `run::Fault` for a runtime fault with no
  summary. Reading a record checks the result's shape before it derives coverage (FREEZE-03). A completed result has
  no code and no stop, and carries its counters, a well-formed child ledger and a value digest. Any other ending with
  a summary carries a code, its stop boundary and its counters, and no value. Only a cut-off with
  `KN7:resource_limit.safety_stop` and an error with `KN7:resource_limit.runtime_lost` may lack the summary, and then
  carry no stop, counters, value or children. A record of another shape is refused with
  `PS1:input.persistence_format`, and its bytes stay as they are; an empty completed enumeration still reads complete.
  A stop's boundary keeps ERR.8's typed fact in the record (FREEZE-15). The record types are built and tested on
  constructed faults, but no product code writes a run record yet: the product job owner runs the interpreter in
  process, so a real process fault reaches no record until K2 wires the runtime into the job owner (FREEZE-21,
  section 5). Reading a record refuses a seed of another generator algorithm
  (`PS2:input.persistence_version`) and a randomness grant without a sealed seed (`LG4:input.generator_input`); the
  record names each seed by its digest, and reproduction fetches the bytes, refuses a seed other than 32 bytes
  (`LG4:input.generator_input`) and leaves a run whose seed is unavailable not run (`LG4:input.repro_input_missing`); a
  run checks the module approval's identity and pinned menu against the identity and menu its caller passes, before it
  starts (`KN1:input.identity_mismatch`). The editor bridge serves 600-cell-Full with Jumble off only: the host's job
  now carries the admitting session's identity and mode, and the editor refuses a job from any other session with
  that code before its entry binds (FREEZE-02); forwarding another session's identity and menu is K2's wiring. The
  three rotation refusals carry ERR.8's typed fact, and so does a rotation literal in a run with no pinned menu, which
  stops before its step with `KN2:input.menu_binding_mismatch` (FREEZE-15).
- **Keys, epochs and claims on the hosts** (Astra IR-01, IR-04 to IR-06, IR-11, IR-13). A derivation is keyed by its
  base's own store key, which carries the base's identity, claim and lineage, so a cache hit never lends one base's
  claim to another; an import's key and recipe keep the model and the menu it was built under. The store binds the
  engine's epoch at creation, restart and reopen, so an ended epoch's handle is `KN2:stale.epoch_changed` even
  after its index is reused. Every head constructor takes the layer's protection settings. A Full snapshot is
  `witnessed` only from a verified genesis (solved, or a journal replayed from solved); a genesis admitted only as a
  label permutation stays `open`, with every derivation from it. On the jumbling host a certificate names the certified
  state's stable subject (store key, model and menu, reachability premise) apart from the observed level digest. The
  Full host's certificate binds the label digest only: two Full revisions with the same labels get the same
  `sticker_test` subject, whatever their store keys (FREEZE-06). That is what Full's one goal reads (LG2.10), and the
  IR-13 claim and its regression tests are the jumbling host's; bringing the Full certificate under the same subject
  is K2's host hardening (section 5).
- **Boundary.** A kernel row is a state read for capability separation, statically and at run time; `derive` is a row
  of its own, so a profile can deny it apart from the reads (BND.57; LQ2's policy is LP6's).
- **Rotation requests** (T3, `c600-run/src/rotation.rs`, the host in `c600-jumble-tool/src/rows.rs`): a value holds
  one KN3.7 binding (the request line's bytes, the cap, the operation and the menu pin). A program gets one from its
  host as an opaque exact value or writes the literal; no operation converts `Approx`, `Text`, `Bytes`, a number or a
  record into one, through a helper or a generic either. The literal binds the run's pinned menu when it is
  evaluated; a run with no pinned menu stops before the step with `KN2:input.menu_binding_mismatch`. Its canonical form
  is KN3.7's binding object, so a workspace may store it; it is not portable, and no goal or evidence holds it.
  `resolve` calls KN3.8's resolver under the pinned menu and refuses with the kernel's code with nothing chosen. The
  jumbling host keeps each `Resolution` record in `Rows::resolutions()`, which replay reads; a program cannot commit
  (LG3.4), so no command-layer journal entry is written for a program's resolution (KN3.9's entry is the shell
  producer's).
- **One set of transfer limits for both executors** (external review P2-10 (a); `c600-run/src/transfer.rs`, which
  the codec uses): `load` refuses a host-row type nested deeper than 64 with `LG4:input.ir_rejected`; a host answer
  that holds a letter outside 1 to 1,200 or whose compressed words exceed the frame's length bits stops the run at
  that row with `PS1:input.noncanonical_value`, as the runtime's own process does. The same holds for every other
  form the codec cannot write: the in-process check and the codec share one set of canonical-form predicates
  (rationals, Q(√5) and approximations in lowest form, freely reduced word keys, field residues inside their field, no
  negative cost, no repeated record field, sets and maps in key order, a sum's constructor from its type, a menu word
  whose identity names an alphabet, menu indices below 600, trace-key headers with no empty field and of the kind the
  key's letters need), and the check counts exactly the bytes the codec writes (critical-path read G-2). The
  compressed bound counts per
  answer; words a run builds never cross and are not bounded. Tests: `c600-runtime/tests/transfer_bounds.rs` runs
  each limit in process and in the child. The jumbling checker's entries take pinned `MenuWord` arguments, so no
  entry needs a letter 0 (P2-10 (a), Option A).

### 1.3 The executor contract

`lp1-exec-draft-1` as built, with section 1.2's rows and prices, its start, frame and answer rules, which the in-process
and the out-of-process executors share (FREEZE-08), and `DraftTariffs` (section 1.5).

### 1.4 The renames

| Draft identifier | What it names | Proposed frozen name |
| --- | --- | --- |
| `c600-ir-draft-1` | IR version (`c600_ir::IR_VERSION`) | `c600-ir-1` |
| `6cs-draft-1` | source edition | `6cs-1` |
| `lp1-exec-draft-1` | executor contract (`c600_ir::EXEC_CONTRACT`) | `lp1-exec-1` |
| `lp1-exec-region-draft-1` | form 2's executor, not built | withdrawn with section 2 |
| `sha256-counter-draft-1` | DET.61's generator algorithm | `sha256-counter-1` |

`c600-log-draft` is not tied to this freeze. The rename commit refreshes every pin that names these strings (the
format packet's FP.1 pins, stored records' fixtures and `tests/fixtures/`), with no other change.

**What happens to draft bytes** (FREEZE-18). No 1.0 build has shipped, so the draft identifiers exist only in the
repository's own sources and fixtures and in development sessions. The rename commit treats each kind of artifact as
follows:

| Artifact | Checked by | After the rename |
| --- | --- | --- |
| A source file's edition `6cs-draft-1` | `c600-syntax` parse | Refused with `LG1:syntax.edition_unsupported`; the file is not rewritten |
| A module lock naming `c600-ir-draft-1` or `lp1-exec-draft-1` | `c600-module` closure | Refused with `LG5:input.module_contract_mismatch` before anything runs; the lock is not rewritten |
| A run record whose seed names `sha256-counter-draft-1` | `c600-session` record read | Refused with `PS2:input.persistence_version`; the stored bytes stay as they are |

There is no reading of draft identifiers in the frozen build and no recorded migration, because no user data carries
them. The commit rewrites the repository's own sources, locks and pins to the frozen names, and keeps one original
fixture of each kind, with its draft bytes, whose test asserts the refusal above.

**The six reserved row names** (the owner's pick, FREEZE-20). As built, `digest`, `derive`, `import`, `reachability`,
`cost_value` and `resolve` are reserved, so no module may bind them. The other option is to make them contextual like
the seven indexed operations. The lowering tells those apart only by their type arguments, and these six take none, so
that option needs a new rule. Recommended: reserved, as built. No shipped module binds any of the six.

### 1.5 The settle list

Each item freezes at its draft value as built unless the owner picks otherwise:

| Item | Draft value | Where it is written |
| --- | --- | --- |
| The read construct | One `ReadSnapshot` node serves snapshot reads and workspace records. A read looks in the run's workspace store first and asks the engine only on a miss. A store hit returns the stored value, adds the record's block to the run's parts (BND.24, BND.32), asks no engine and does not by itself mark the run as reading state; an engine read marks it. The store keeps each workspace write's declared type by place, and every route (a direct run, a module run, the child, the debugger's hosts) checks a read against it before the read is performed (LG2.19's storage rule; FREEZE-01): a reader of another base type stops with `LG2:type.mismatch`, and so does any slot but an approximate one of the same precision for a stored approximation; a reader that drops a display qualifier the writer declared stops with `LG2:type.exactness_violation`, and a reader typed by a type variable takes an exact value but fails closed on a qualified one. A declared sum type is not stored: its value has no canonical form, so its write stops with `PS1:input.noncanonical_value`; the checker refuses a workspace write or snapshot read whose type holds one (`LG2:type.mismatch`), since a reader checked apart may declare the same name differently; and a stored type holding one never fits at the read. An engine read is checked against the type the engine declares, none for state data. A refused read performs nothing, adds no block and marks nothing. Not split: no static rule decides the path. Programs admitted apart share one store, which is FREEZE-01's premise (`c600-run/tests/stored_reads.rs`); hosts preload records (`c600-run/tests/snapshot_arg.rs`, `c600-durable/tests/ct_rte_08_persisted_word.rs`); stores carry across runs (`c600-module/tests/ct_rte_07_full.rs`, MR04, MR07 and MR08); and a name the program writes can still miss. The construct freezes as one keyless node, store first and the engine on a miss, and `read_snapshot<T>("q", x)` is always an engine read | `rust/README.md`, M2's drafts; `c600-run` `boundary`, `stored` |
| `trace-key/1` | LB1.10's trace key of a word under its relation | `c600-run` `trace`, `c600-library` `word_keys` |
| The word-key contract | LG2.18's Full free reduction (`word-key/1`); LG2.18's choice stays open (PHS.55) | `c600-run` `menu_key` |
| Precedence of a base type before exactness | A base-type mismatch is reported before an exactness violation | `c600-check` |
| Operation names, the stop locator and the frame layout | As `c600-run`'s interpreter table and `Stop` have them (parameters, captures, `let` and loop slots, operand temporaries; a body's own result has no slot) | `c600-run/src/interp.rs` header |
| A value's canonical byte length kept as metadata | One fused output row per unit, for accounting. The interpreter still encodes a unit into a buffer to learn its length before it charges encoding, memory and output (`Machine::unit`), which DET.59 forbids as an unpriced length-discovery pass; DET.59's order stays open (section 5, FREEZE-09) | `c600-run` `value`, `interp` |
| The tariff sets | `Tariffs::TEST`, whose 13 fields (`text_per_scalar` among them) the frozen vectors price, test-only and unmeasured; `DraftTariffs::TEST` (`compare_per_unit`, `field_per_unit_pair` and `convert_per_unit_pair`, each 1), which prices M2's drafts and no vector prices. Both freeze as test values only: no production price exists, and LG4.8's production tariffs stay open (section 5, FREEZE-19) | `c600-run` `meter` |
| The draft codes | Every chapter 13 code marked draft that the candidate emits | `tests/test_error_registry.py` |
| The value store's cap | 64 resident derived or imported bodies, least recently used evicted first. Roots live until their epoch ends, and recipes and handle entries are not capped (FREEZE-11) | `c600-command` `values::HELD_VALUES` |
| DET.65's three vectors outside CT-RTE-04 | No vector's bytes change, and each stays checked by the reference checker alone (`c600-run/tests/traces.rs`). `generator-nested-same-name` stays reference-only: the IR binds with `let`, which takes a slot (DET.57). `abstract-trace-charges` stays reference-only: its `flow_check` is the unselected flow-label alternative's (reading 1 below). `text-comparison` is now expressible (T4), and the executor's behaviour is the one this freeze selects: an `exact_less` row reserves its `Bool`'s byte where the vector charges memory 0, so under a memory limit of 0 the executor stops at that row and the vector does not. `ct_det_28_text_order_runs_as_a_program` pins the order, steps and kernel costs to the vector's and the one-byte reserve to the executor's (FREEZE-19) | `c600-run/tests/det65_programs.rs`, `traces.rs` |
| The editor's `@editable` directive | `# @editable parameter\|layout\|default [field.path ...]` on the lines above a declaration, as `c600-editor` parses it (`declared_parts`): it freezes with the syntax as a directive comment, and no syntax clause replaces it (FREEZE-20) | `rust/README.md`, `c600-editor` |

### 1.6 H-08's amendment: the kernel rows (beside CM.18's `reads`)

H-08's `reads` froze at LP3 without the tower's rows. CM.18's row form does not fit them: a read is
`read_snapshot<T>("<id>")` with a record answer, `fields: all` or `subset`, and one level per puzzle under KN2.4,
while a kernel row is a typed call whose index is a level or a goal and whose answer is a tower type. The amendment
therefore adds a second top-level list, `kernel_rows`, beside `reads`, with its own row form, written into
`command-table.json` by `build_command_table.py` after the signature (the frozen H-08 files are not edited before it).

**Row form.** Each row has exactly `id`, `grant`, `index`, `puzzles`, `arguments`, `answer`, `tariff`, `bound`,
`codes`, `clauses` and `note`, and optionally `extra_arguments`:

- `grant` is `read`, `derive` or `resolve`: the class row a profile grants (`derive` and `resolve` only for their own
  rows, BND.57).
- `index` is `puzzle`, `level`, `goal` or `none`: what the call's type arguments name beyond the puzzle.
- `puzzles` maps each puzzle the row serves (`Full`, `jumbling`) to the index values its host executes: for
  `level`, levels the host serves; for `goal`, goals defined on the puzzle (LG2.10: Full `sticker_test` only);
  otherwise an empty list. These can be fewer than the type indices the checker admits: a level type is admitted for
  every level the puzzle holds (KN1.7: Full `labels` and `position`, jumbling all eight), and a level the host does
  not serve stops at the row with `KN1:input.level_not_held` (jumbling's `project` and `compare` serve seven, all but
  `sticker_class`, FREEZE-12). A goal not defined on the puzzle is `KN1:input.identity_mismatch`, statically and at
  run time. A puzzle not listed refuses the row with `LG3:capability.not_granted`.
- `arguments` and `answer` are IR type templates over `P` (the puzzle), `L` (the level) and `G` (the goal);
  `arguments` may map each listed puzzle to its own list. A placeholder in `answer` is bound by the index (`L` for
  `level`; `G`, and `L` as `G`'s level, for `goal`) or by an argument's template. `extra_arguments` maps an index
  value to further arguments (`low_height` takes its `Nat` bound, LG2.20). For `goal`, `L` is `G`'s level
  (`Goal::level`).
- `grant` names the class row; the class key a profile grants is the row's ID, except `check`, whose key names its
  goal: `check:<goal>` (`KernelOp::row`), so `Read("check:sticker_test")` grants that check and `Read("check")`
  grants none (FREEZE-14).
- `tariff` and `bound` give each listed puzzle's draft price and result bound in bytes; `clauses` and `note` as in
  CM.18. `codes` lists the chapter 13 codes the row can return beyond the shared refusals below, for the puzzles
  that row serves (FREEZE-13).
- **Shared refusals**, which every row can return and no row lists:
  - from the interpreter, before the host is asked: `KN1:input.level_not_held`, `KN1:input.identity_mismatch` and
    `LG4:input.pointwise_failed` (a negative bound);
  - from the interpreter, on the answer: `LG4:input.ir_rejected` (an answer of another type) and
    `KN7:resource_limit.host_exhausted` (an answer over its bound);
  - from the host: `LG3:capability.not_granted` (a puzzle, row or position it does not serve), `KN5:input.argument_form`
    (an argument of the wrong form), and, for a row with a state or level-value argument, `KN2:stale.epoch_changed` (a
    handle of an ended epoch) and `KN2:stale.value_unavailable` (a base that no longer resolves);
  - from the jumbling host, for every row: `KN5:input.menu_word_needs_jumble_on` with Jumble off and
    `KN1:input.identity_mismatch` for a head of another identity.

  `KN5:consistency.state_hash_mismatch` reports a host-internal fault, not a program's input.
- IDs are unique and collide with no command, service or read.

A complete example, `project`:

```json
{
  "id": "project",
  "grant": "read",
  "index": "level",
  "puzzles": {
    "Full": [
      "labels",
      "position"
    ],
    "jumbling": [
      "poses",
      "labels",
      "region_class",
      "position",
      "coset",
      "tree_data",
      "shape"
    ]
  },
  "arguments": [
    "State<P>"
  ],
  "answer": "Partial<LevelValue<P,L>>",
  "tariff": {
    "Full": "259800",
    "jumbling": "177120 per pass, one pass"
  },
  "bound": {
    "Full": 2097152,
    "jumbling": 16777216
  },
  "codes": [],
  "clauses": [
    "KN1.9",
    "LG2.3",
    "LG2.9"
  ],
  "note": "off the lattice, labels and position answer partial with the off count, never unknown; poses, region_class, coset, tree_data and shape answer total (shape reports its off poses in its value); sticker_class is a type index the host does not serve"
}
```

All nine rows in this form are in appendix A; each satisfies the rules above, checked against the IR's level and goal
tables, chapter 13's codes and the stored table's IDs. In words:

| Row | Puzzle | Level | Argument | Answer | Tariff (draft) | Codes beyond the shared refusals |
| --- | --- | --- | --- | --- | --- | --- |
| `snapshot` | both | the puzzle's | none | `State<P>` | 0 | Full: `KN5:input.retained_tool_needs_jumble_off` with Jumble on; jumbling: `LG3:capability.not_granted` away from the base state |
| `project` | both | `L`: Full `labels`, `position`; jumbling all but `sticker_class` | a state | `Partial<LevelValue<P,L>>`; off the lattice `labels` and `position` are partial with the off count, the others total | Full 259,800; jumbling one pass of 177,120 | none |
| `digest` | both | `L` of its value, as for `project` | a level value | `Digest<P,L>` | Full 259,800; jumbling one pass | none |
| `compare` | both | `L`, as for `project` | two states | `Partial<Verdict<P,L>>`, partial where its level's projection is | Full 2 × 259,800; jumbling two passes | none (two states of different identities are `KN1:input.identity_mismatch`, a shared refusal) |
| `derive` | both | the base's | a state and a literal `Word` (Full) or `MenuWord` (jumbling) | `Derivation<P>`: `derived(State<P>)` or `refused(prefix, outcome, code, certificates)`, whose code is the kernel's (`KN2:protection.piece_would_move`, `KN2:input.word_blocked_prefix`, `KN2:input.named_object_invalid`) | Full the `replay` row's; jumbling one pass per letter | jumbling: `LB1:input.incompatible_alphabet` |
| `import` | jumbling | `poses` | a `PoseTable` and an `open` or `promised` claim | `State<Jumbling>` | one pass | none (another claim, or a table that does not validate, is `KN5:input.argument_form` at the tariff) |
| `reachability` | both | none | a state | `Reachability<P>` | 0 | none |
| `check` | both; class key `check:<goal>` | the goal's | a state, and a bound for `low_height` | `Verdict<P,L,G>` with `Holds<P,G>` as `yes`'s evidence; `low_height` holds when `max_left_height ≤ bound` | Full 259,800; jumbling one pass (label checkpoint two) | jumbling `label_checkpoint`: `KN2:consistency.fixed_nu_nonzero` from ν |
| `resolve` | jumbling | none | a `RotationRequest` | a `MenuWord` of one letter `[cap, index]`; the host records the kernel's `Resolution` for replay | one pass of 177,120 per item of the current state's pinned menu (at least one) | `KN2:input.rotation_request_malformed`, `KN2:input.menu_binding_mismatch`, `KN2:input.twist_off_menu` |

`low_height`'s predicate is inclusive: the goal holds when the state's `max_left_height`, the entry of JI.6's heights
map (`c600_jumble::observe::heights`), is at most the bound; `no` carries the fact `height_above_bound` with
`max_left_height` and `bound`, and a bound past the 64-bit range is above every height (FREEZE-14). `resolve` takes
only `menu_direct` and `menu_drag` requests, so KN3.8's search bound, which only the free operation has, is not one
of its codes (FREEZE-13). `retained_checkpoint` and `label_checkpoint` answer `unknown` when the state has no
witnessed or retained claim.

`derive` and `resolve` stay rows of their own, apart from the reads, so a profile can deny them (BND.57): `resolve` is
class row `Row::Resolve`, which no read row or exception covers, and the amendment adds it to chapter 07's grant table
beside `derive`. Result
bounds: Full 2 MiB, jumbling 16 MiB. LQ2's policy table (OV-5) is LP6's work.

## 2. Form 2 (LG2.21): proposed "not in 1.0"

Form 2 (`lp1-exec-region-draft-1`) is not built. Building it would add `ApproxBool` regions with entries and exits in
the IR, the checker's region and exit rules, a source form, an executor with DET.64's charges and DET.65's five region
traces: about 5 to 10 agent days. It would run CT-LG2-05's form-2 half and CT-DET-32, which reading 8 keeps out of LP2.
Recommended: form 2 is not in 1.0; LG2.5's form 1 stands alone and `lp1-exec-region-draft-1` is withdrawn.

With the signature, the form-2 halves have no work in 1.0 that will run them, so they cannot stay `indexed elsewhere`,
which names the work that will (FREEZE-17). They become `not applicable` in 1.0, with this decision as their record:
CT-LG2-05's form-2 half and CT-DET-32, and the five display form-2 vectors that chapter 09's LP3 amendment holds for
form 2's executor (`form2-equal-limit`, `form2-one-short`, `form2-untaken-branch`, `form2-publication-equality` and
`form2-publication-output-cutoff`), which stay checked by the reference checker alone. CT-LG2-05's form-1 half keeps
its checks and its state. A later edition that builds form 2 names its own work and reopens these halves.

## 3. Readings for the card

The first three readings close the IDs that still wait (section 4); the fourth confirms how a built row is counted.
Each recommended option needs no code; the other option is the work it rules out.

| Reading | IDs | Recommended | The other option |
| --- | --- | --- | --- |
| DET.55's run-time `flow_check` belongs to the flow-label alternative, which LQ21 did not choose; LQ2's flow rule of 26 November 2026 is capability separation's static rule (BND.41), not this operation | CT-DET-28 | Not applicable while capability separation stands; the ID's other RT1 halves run | Build a run-time flow check on RT1 (the reference model in `c600-run/tests/traces.rs` prices one) |
| DET.60 admits no speculative or concurrent child work, so a child's completion order is its invocation order | CT-DET-12 | Not applicable while DET.60 stands; the other runs' scheduling, in process and in the runtime's own process, runs | Admit concurrent children and vary their completion order |
| A program has no execution binding: it cannot commit (LG3.4). Every program-callable path that consumes a word reads state or prepares a preview: `derive` (both puzzles); the Full rows `effect` (the net map only), `protection` (the strict check replays the literal expansion prefix by prefix) and `replay`; the jumbling row `replay` (prefix observations of a menu word); and `propose`, whose preview the solver commits. Each takes a literal word and refuses a word equality key: `derive` with `LG2:type.word_key_not_executable`, the read rows with `LG2:type.mismatch` at check and `PS1:input.noncanonical_value` at encoding (FREEZE-16; `c600-tools/tests/replay_row.rs`, `the_replay_read_refuses_a_word_equality_key`) | CT-LG2-11 | Not applicable to programs; the derivation, replay, protection and proposal bindings run | Name an execution binding a program can reach and test it |
| `resolve` reads state: the resolution depends on the state's pinned menu, so the boundary counts it as a state read. Under LG3.13 a solving program therefore cannot both resolve and propose, and LB3.5 refuses a built-in entry that returns the resolved letter; the solver's own rotations resolve through the command layer (KN3.8), and programs propose resolved rotations in tool authoring and research | CT-LG2-16 (runs whole as built) | Keep as built: the frozen clauses stand | A versioned reading of LG3.13 or LB3.5, or a boundary that counts `resolve` apart from snapshot reads |

Four records go with IDs that now run whole; they need no choice, and the card lists them so the owner sees what the
count rests on:

| Record | IDs |
| --- | --- |
| A program builds no evidence-bearing value: `yes`, `no`, `Holds`, evidence, derivations and the reachability claims `witnessed`, `by_theorem` and `refuted` are the host's; a program forwards them, builds `unknown`, and builds the `open` or `promised` claim `import` takes, which the host checks. The checker and the loader refuse a program that constructs a host-only claim (FREEZE-05; `c600-check/tests/tower.rs`, `c600-jumble-tool/tests/tower_rows.rs`), and a program may still match on all five. Sticker test ⇒ label checkpoint reads the state's own claim (Astra IR-07) | CT-LG2-07, CT-LG2-10 |
| 1.0 has no module signature: the frozen format carries none (FP.10), an optional manifest extension grants nothing and a required one is refused | CT-LG5-07 |
| LG5.5's and KN1.4's "refused or recorded": the candidate refuses, at verification and at the run, and keeps no recorded state | CT-LG5-04 |
| 1.0's host keeps no row-answer cache (owner, 20 November 2026, item 1); the session's derived-query cache and the value store are what CT-DET-08's caches mean | CT-LG4-04, CT-DET-08 |

## 4. The CT index on the candidate

Reading 14 indexed 19 IDs with the IR's freeze. On the candidate, `tools/language/ct_index.py` gives them these states
(the notes and their records are in [lp2-ct-index-notes.md](lp2-ct-index-notes.md)):

| State | IDs |
| --- | --- |
| Whole marker, one marked test | CT-LG5-04 |
| Whole marker, crediting several tests | CT-LG2-16: the marked test (`c600-jumble-tool/tests/rotation_rows.rs`) runs literal resolution and record replay, and its header credits the kernel, command, checker, syntax, runtime and host tests that refuse approximate-to-request conversions (FREEZE-22) |
| Whole by union of their parts | CT-LG2-01, CT-LG2-02, CT-LG2-03, CT-LG2-07, CT-LG2-09, CT-LG2-10, CT-LG4-04, CT-LG5-07, CT-ONE-21, CT-DET-08, CT-DET-13, CT-ERR-16 |
| Not applicable: the RT1 half runs whole by union, the RT2 and RT3 halves fall under reading 1 | CT-DET-06, CT-DET-29 |
| Waiting for a reading of section 3 | CT-LG2-11 (execution binding), CT-DET-12 (DET.60), CT-DET-28 (DET.55; its RT2 and RT3 halves under reading 1) |

With the signature, the three waiting IDs take their reading's state. CT-DET-13's union runs on constructed faults:
`c600-runtime/tests/fault_records.rs` maps each runtime fault to its record and `c600-session/tests/persist_run.rs`
reads the records back; no product code writes such a record yet (section 5, FREEZE-21). None of these is a Windows,
input, display or timing claim; the evidence is source and synthetic.

The tool's line on the candidate: `LP2: 248 IDs: 143 whole, of which 46 by union; 0 part; 0 named only; 0 missing; 9
not applicable; 11 waiting; 85 indexed elsewhere` (on main at `5c3f1ed8`: 129 whole, 34 by
union; 7 not applicable; 8 waiting; 104 indexed elsewhere). The other 85 `indexed elsewhere` IDs belong to other lines (LP3's host and renderer,
the store work, the post-freeze on-screen line, LP6) and are not this freeze's.

## 5. What stays open

- LQ2's policy implementation (OV-5), BND.84's admission adapter and CT-BND-26 to 28: LP6.
- Form 2, if the owner does not take section 2's recommendation.
- The post-freeze on-screen line's owner-machine halves (the exit sign-off's reading (a)).
- RT2 and RT3: not applicable while RT1 is the only admitted route (reading 1).
- LG2.18's word-key contract (PHS.55).
- DET.59's order: the interpreter encodes an output unit into a buffer to learn its length before it charges
  (`Machine::unit`); the fix computes the exact length first (FREEZE-09).
- The display path's output length: `c600-view`'s publication charges the length of its own versioned binary form,
  a stand-in for the pinned data-core profile's length that DET.59 and LI.16 name; it stays provisional until a
  publication is priced under that profile (FREEZE-10).
- LG4.8's production tariffs (only test values exist), and the unmetered revalidation of host-returned trace keys,
  which does `trace_key`'s work on an answer's keys within the row's result bound (`rust/README.md`; FREEZE-19).
- K2's host hardening: the Full certificate's subject (FREEZE-06), and the items section 6 defers to K2.
- The stored-type declaration of engines (FREEZE-01). The workspace store declares the type of each value it holds; an
  engine declares none, which is right for the exact state rows every production engine serves today. An engine that
  serves stored records must declare their types, and a record a host preloads into the store without its type is
  not checked (draft).
- A product producer of run records (FREEZE-21). The record types, the fault-to-record mapping and the reader are
  built and tested on constructed faults (`c600-runtime/tests/fault_records.rs`, `c600-session/tests/persist_run.rs`).
  No product code builds a run's key from a job, writes a run record or stores one in the session, and the product
  job owner (`c600-session` `jobs.rs`) runs the interpreter in process, where a caught panic becomes a
  `KN7:resource_limit.runtime_lost` receipt rather than a record. K2 wires the runtime's parent into the job owner and
  writes the record.
- The critical-path read's minors (section 6), deferred with the reasons there.

## 6. The review round

One independent review of the candidate at `3a4518fb` (gpt-6.2-astra, call `20261201T014140Z-4b4e2e58`, read-only)
reported 20 findings, five of them blockers. Every one is fixed on the candidate:

The fixes came from two implement runs (`20261201T015806Z-5210780a` for the hosts, value store and claims, and
`20261201T015803Z-61b9afe8` for the checker, interpreter, executors and modules; gpt-6.2-sol), reviewed and applied by
the integrator. Each fixed finding has a regression test that fails without the fix; the test that pins it, with the
host or executor it covers (FREEZE-23):

| Finding | Test (under `rust/`) | Covers |
| --- | --- | --- |
| IR-01 | `c600-jumble-tool/tests/tower_rows.rs`, `ir_01_equal_poses_with_different_lineage_keep_their_own_claim` | jumbling host and store |
| IR-02 | `c600-check/tests/effects.rs`, `partial_payload_keeps_its_callable_effects` | checker |
| IR-03 | `c600-check/tests/tower.rs`, `built_in_derives_only_the_solver_named_word` | checker |
| IR-04 | `c600-jumble-tool/tests/tower_rows.rs`, `ir_04_both_head_constructors_use_strict_protection` | jumbling host |
| IR-05 | `c600-tools/tests/tower_rows.rs`, `ir_05_full_reachability_follows_the_verified_genesis` | Full host |
| IR-06 | `c600-jumble-tool/tests/tower_rows.rs`, `ir_06_imports_keep_their_menu_across_repins_and_eviction` | jumbling host and store |
| IR-07 | `c600-jumble-tool/tests/tower_rows.rs`, `ct_lg2_07_raw_poses_enter_by_import_and_derived_states_keep_their_identity`; the checker's cases in `c600-check/tests/tower.rs` and `c600-syntax/tests/conformance_lg2.rs` | checker, syntax, jumbling host |
| IR-08 | `c600-check/tests/tower.rs`, `a_kernel_row_cannot_declare_a_verdict_at_the_wrong_level`; `c600-syntax/tests/conformance_lg2.rs`, `written_goal_types_keep_their_puzzle_and_level` | checker, syntax |
| IR-09 | `c600-run/tests/tower.rs`, `a_generic_literal_match_cannot_discard_unknown` | interpreter |
| IR-10 | `c600-tools/tests/ev1_host.rs`, `bound_entry_validates_argument_indices_at_start` | bound runs |
| IR-11 | `c600-tools/tests/tower_rows.rs`, `ir_11_a_reopened_layer_refuses_the_ended_epochs_handle` | Full host and store |
| IR-12 | `c600-tools/tests/ev1_host.rs`, `bound_entry_uses_the_same_menu_for_admission_and_rotation_literals` | both bound executors and the debugger |
| IR-13 | `c600-jumble-tool/tests/tower_rows.rs`, `ir_13_goal_certificates_keep_the_state_subject_through_implication` | jumbling host (the Full certificate: FREEZE-06) |
| IR-14 | `c600-runtime/tests/tower_wire.rs`, `derivation_refusals_transfer_their_evidence`; `c600-tools/tests/tower_rows.rs`, `a_strict_full_refusal_keeps_the_kernel_certificates` | transfer, both puzzles; Full host |
| IR-15 | `c600-runtime/tests/transfer_bounds.rs`, `source_resolve_keeps_the_failed_fact_in_both_executors` | both executors, a live stop |
| IR-16 | `c600-runtime/tests/transfer_bounds.rs`, `a_host_answer_past_the_frame_bound_stops_both_runs_at_its_row` | both executors |
| IR-17 | `c600-runtime/tests/transfer_bounds.rs`, `both_executors_refuse_noncanonical_arguments_at_start`; `c600-run/tests/interp.rs`, `a_word_argument_with_a_letter_of_magnitude_above_1200_is_refused` | both executors |
| IR-18, IR-19, IR-20 | Document corrections, no test: section 1.6's row form and appendix A, section 1.2's revision-base lifetime and seed checks | the card's text |

The critical-path read of the fixed candidate (sprint rules) ran as five fresh Claude Sonnet subagents, one per
crate group of the non-test diff (checker and IR; syntax, modules and tools; the interpreter; the runtime's codec;
the command layer and the hosts), each given its shard and the acceptance check only. With the two findings of the
earlier, cut-off Gemini read (G-1, G-2) it found no further blocker. Every blocker and major is fixed by the
integrator with a regression test that fails without the fix:

| Finding | Disposition |
| --- | --- |
| G-1 (blocker): a generic higher-order call bound a type variable from a callable's result only, so a callable's parameter could take a value of another type (an approximate number as `Holds`, defeating IR-07). It predates the line | Fixed in `c600-check` (section 1.2's checker codes); tests `c600-check/tests/generics.rs` |
| G-2 (major): the in-process answer check accepted forms the runtime's codec refuses, so the two executors differed | Fixed: one set of canonical-form predicates in `c600-run/src/transfer.rs`, which the codec uses (section 1.2); test `check_answer_refuses_what_the_codec_refuses` in `c600-runtime/tests/transfer_bounds.rs` |
| Shard 1 (major): a generic body could return any value as its `T` (`fn launder<T>(x: T) -> T { true }` typed a `Bool` as `Holds` at the call) | Fixed: a signature's type variables are fixed in its body and a callee's are renamed apart at the call; test `a_generic_body_never_supplies_a_concrete_value_as_its_type_variable` in `c600-check/tests/generics.rs` |
| Shard 1 (major): the built-in named-word check walked a helper once per set of named parameters, exponential in a program's parameters | Fixed: one named set per helper, narrowed to a fixed point; test `the_named_word_check_stays_linear_across_many_subsets` in `c600-check/tests/tower.rs` (the old check does not finish in 300 s) |
| Shards 2 and 5 (major): the debugger admitted a bound run under its pinned menu but stepped it with none (IR-12) | Fixed: `ModuleRun::options` builds every bound run's options, the debugger's included; the IR-12 test in `c600-tools/tests/ev1_host.rs` gains the debugger's leg |
| Shard 3 (major): a start argument was not checked for the codec's canonical forms (`Rat{2,4}` ran in process and was refused by the child) | Fixed: the start check uses G-2's predicates; `both_executors_refuse_noncanonical_arguments_at_start` in `c600-runtime/tests/transfer_bounds.rs` |
| Shard 3 (major): a kernel request, sink or output over the 16 MiB frame ran in process and stopped in the child | Fixed: `transfer::check_request` and `check_sink` count the call's bytes as the codec writes them; `check_request_counts_the_call_as_the_codec_writes_it` in the same file |
| Shard 5 (major): the value store never evicted, so repeated runs could grow host memory without bound within an epoch | Fixed: the store keeps at most 64 resident derived or imported bodies and evicts the least recently used (KN2.15; section 1.5, whose scope FREEZE-11 states); `the_store_evicts_the_least_recently_used_value_past_its_cap` in `c600-command/src/values.rs` |

A second read followed on 5 December. A fresh Claude Sonnet subagent read the fixes above (commit `d1ce60b7`: G-1, G-2
and the bridge's job fields), given the diff and the acceptance check only. An earlier Sonnet re-read of the line in the
cloud session had found the editor's fault. Both are fixed with regression tests that fail without the fix:

| Finding | Disposition |
| --- | --- |
| Read of `d1ce60b7`, finding 1 (blocker): a value typed by the calling body's own type variable bound nothing at a generic higher-order call, so `cast<U>(a: U) -> Nat { return app(id_nat, a); }` typed a `U` as `Nat`, and `back<U>(f: fn(U) -> Nat) -> Nat { return app(f, 3); }` passed `f` a number. G-1's fix had left this route open | Fixed in `c600-check`: a body's own type variable is one fixed type, and it binds a callee's variable like any other type (`polar`, `has_free_var`); tests `a_bodys_own_type_variable_binds_a_callees_variable` (also through a list, and with the caller's variable named like the callee's) and `a_bodys_own_type_variable_still_checks_where_consistent` in `c600-check/tests/generics.rs` |
| Cloud re-read (major): the editor's index skipped the alias of `alias.Name` in a type, so renaming an import alias left those positions unchanged and the renamed draft failed to lower; a declared sum type's name resolved to nothing | Fixed in `c600-editor`: the alias resolves among the import aliases, as lowering does, and the name as the alias module's member; a declared sum type is a binding that type names resolve to, for hover, definition and rename; tests in `c600-editor/tests/sum_type_names.rs` |

The minors are deferred, each for the reason given; none changes a frozen clause:

| Minor | Reason it waits |
| --- | --- |
| Shard 1: `by_theorem`, `promised`, `refuted` and `open` are constructible from any `Evidence` (also shard 3) | No longer deferred: FREEZE-05 (below) makes `by_theorem` and `refuted` the host's; `open` and `promised` are the claims `import` takes, which the host checks |
| Shard 1: a refused `derive` state argument still types the row; a duplicate `match` arm is not refused; `exact_mul` on a cost reports `LG2:type.mismatch`; `tower_misfit` keys on a type text's first letter | Diagnostics only, in programs already refused or with correct codes today; LP6's checker pass |
| Shard 2: the six new row names (`digest`, `derive`, `import`, `reachability`, `cost_value`, `resolve`) are reserved words | Section 1.4 puts the pick to the owner, with the actual name lists of section 1.1 (FREEZE-20) |
| Shard 2: `run_with` does not tie the admitted alphabet to the executor's by type | Every caller now builds both from `ModuleRun::options`; a typed tie is a refactor for LP6 |
| Shard 2: the editor's rename skips a constructor's `match` patterns | Editor polish outside the IR; the re-check catches the rename. (The shard's other half, a run record's unchecked shape, is FREEZE-03, fixed below) |
| Shard 3: `exact_eq` on costs of two puzzles or units answers `false` where `exact_add` and `exact_less` stop | The checker refuses the program first (`LG2:type.cost_unit_mix`); interpreter parity for LP6 |
| Shard 3: a jumbling `Word` with letter 0 has no form | Letter 0 is refused at the start in both executors (IR-17), and the jumbling checker's entries take `MenuWord` (section 1.2) |
| Shard 4: a child's `failed_fact` is not matched to the parent's answer; an `Id` index and a decoded type's or digest's well-formedness are not bounded at decode | The `Id` index is no longer deferred: FREEZE-07 (below) bounds it at the start, at a host answer and in the codec. The rest stays: the child is this build's own runtime on a private pipe, so these are defence in depth, and bounding them at decode goes to K2's hardening |
| Shard 5: a recomputation after eviction is uncharged chain work | KN7.8 charges nothing for a recomputation, and the run's limits bound it. The wall-clock deadline does not interrupt it: the parent waits for a host call synchronously, so a call that crosses its deadline reports that when it returns (FREEZE-11). A tariff by chain depth goes to the card, and any such tariff must keep KN7.8's identical logical charge on the cold and the warm path |
| Read of `d1ce60b7`, finding 2: a literal pattern on a scrutinee typed by a type variable skips the static mismatch check | The literal narrows no type, so no value changes type. A generic literal match on a tower verdict stops at run time with `LG2:type.verdict_required`, which `c600-run/tests/tower.rs`, `a_generic_literal_match_cannot_discard_unknown` pins (IR-09). What remains is a static checker case for the generic scrutinee, which goes to LP6's checker pass |
| Read of `d1ce60b7`, finding 3: `built_in.rs`'s write at a type variable now uses a variable that no signature names | Intended: such a variable stays free (the checker's `RIGID`), and the test says so; the write at a body's own variable is `generics.rs`'s case |
| Read of `d1ce60b7`, finding 4: the bridge's editor and host jobs fix the session to Full and the menu to none | No longer deferred: FREEZE-02 (below). The host's job carries the admitting session's identity and mode, and the editor refuses a job from a session it does not serve before the entry binds |
| Cloud re-read: `ReadSnapshot`, `Declassified` and `FileRead` ask the host with no expected type, where the kernel rows check theirs | `ReadSnapshot` is no longer deferred: FREEZE-01 (below) checks a workspace read against its writer's declared type and an engine read against the engine's declaration. `Declassified` and `FileRead` still ask with none: the answer meets G-2's canonical-form check, the alphabet and the key contracts, and the host is this build's own. A file holds no qualified value, since a file write is an exact-use site that refuses a display or approximate value at any depth; a file read of another base type than the one written is not stopped at the read. A typed expectation for these two goes to K2's hardening |
| Shard 5: the Full `yes` certificate's subject is the label digest (now stated in section 1.2 and section 5, FREEZE-06); `KN5:consistency.state_hash_mismatch` reports host-internal faults; Full `project` leaves the level check to the interpreter; `of_job` takes the session identity from its caller; `check<label_checkpoint>`'s cost is unmeasured | Not unsound for the current goals and callers; host hardening for K2 |

### The freeze packet's review

One gpt-6.2-astra review of this packet against `a2e61ea1` (call `20261205T190315Z-ac5fc33e`, read-only, given a
seven-part packet whose acceptance is the five points of this card) held the signature: 24 findings, three blockers,
18 majors and three minors. It reproduced the CT tool's totals and all 19 ID states that section 4 lists. Most findings
said the packet claimed more than the code did; those are corrected in the text above. Ten concerned the code. Four
fresh Claude sessions took them on their own branches, and the integrator integrated them: eight are fixed, each with
a regression test that fails without the fix; FREEZE-16 needed a test only; FREEZE-21 stays open for K2:

| Finding | Disposition |
| --- | --- |
| FREEZE-01 (blocker): a workspace read could return a value without its declared type and qualifier, so a reader checked apart from the writer could use a display-selected number in an exact match | Fixed in `c600-run` (`stored`, `Boundary::perform`) and `c600-check`: the store keeps each workspace write's declared type, and every route checks a snapshot read against it before the read is performed; a declared sum type is refused in storage (section 1.5's read construct). Tests: `c600-run/tests/stored_reads.rs` (seven `freeze_01_` cases, among them `freeze_01_a_separate_exact_reader_of_a_stored_display_value_stops_at_the_read`, `freeze_01_a_stored_declared_type_is_refused_at_the_read` and `freeze_01_a_stored_approximation_is_no_display_number`), `freeze_01_a_module_reader_cannot_erase_a_stored_display_qualifier` in `c600-module/tests/stored_reads.rs`, and the three cases of `c600-check/tests/stored_declared.rs`. An engine declares no stored type, and a record a host preloads is not checked: section 5 |
| FREEZE-02 (blocker): the editor bridge ran a job under Full and no menu, whatever session admitted it | Fixed in the bridge: the host's job (`renderer/bridge/host/src/lib.rs`, `job_json`) carries the admitting session's identity and mode, and the editor (`renderer/bridge/editor/src/lib.rs`, `run`) refuses a job from any session other than 600-cell-Full with Jumble off with `KN1:input.identity_mismatch` before its entry binds; a job missing either field is invalid (section 1.2). Test `a_job_from_a_jumble_on_session_is_refused_before_its_entry_runs` in `renderer/bridge/editor/tests/flow.rs` |
| FREEZE-03 (blocker): a persisted result with null counters read back as complete, so it could support a negative claim | Fixed in `c600-session` (`persist/run.rs`): reading a record checks the result's shape before it derives coverage (section 1.2); tests `freeze_03_a_completed_result_without_its_summary_is_refused` and `freeze_03_a_summary_with_children_and_a_source_range_round_trips` in `c600-session/tests/persist_run.rs` |
| FREEZE-04 (major): a generic entry accepted different types for one type variable | Fixed in `c600-run` (`tower::consistent`, called before the first step in both executors): a generic entry's arguments bind each type variable to one type, else the start is refused with `PS1:input.noncanonical_value` (section 1.2). Test `a_generic_entry_binds_each_type_variable_once_in_both_executors` in `c600-runtime/tests/transfer_bounds.rs` |
| FREEZE-05 (major): a program could build `by_theorem` and `refuted` reachability claims | Fixed in `c600-ir` (`Ty::host_only_ctor`): `witnessed`, `by_theorem` and `refuted` are the host's, and the checker and the loader refuse a program that constructs one (sections 1.1 and 3). Tests: the IR-07 block of `c600-check/tests/tower.rs`; `c600-jumble-tool/tests/tower_rows.rs`, refused at load |
| FREEZE-06 (major): the Full sticker-test certificate binds only the label digest | Text: section 1.2 states the subject; binding the whole state is K2's host hardening (section 5) |
| FREEZE-07 (major): start admission did not check an object ID's index against the model's range | Fixed: an object ID's index is checked against its model (177,120 pieces, 259,800 sticker slots) at the start, where a host answer enters, and in the codec's encode and decode (section 1.2). Tests `both_executors_hold_entry_ids_to_their_model` and `a_host_answer_with_an_id_outside_the_model_stops_both_runs_at_its_row` in `c600-runtime/tests/transfer_bounds.rs`, `object_ids_cross_only_inside_their_model` in `c600-runtime/tests/tower_wire.rs`, and the counts pinned to the kernel's and the jumbling model's in `c600-jumble/tests/id_counts.rs` |
| FREEZE-08 (major): the 16 MiB rule did not cover whole jobs and terminal results | Fixed in `c600-runtime` (`program::job_frame` and `program::fit_done`, shared by both executors): an oversized RUN frame is refused at the start, and an oversized DONE frame ends the run as an error at `entry#done`, both with `KN7:resource_limit.host_exhausted` (sections 1.2 and 1.3). Test `the_frame_bound_holds_jobs_and_results_alike_in_both_executors` in `c600-runtime/tests/transfer_bounds.rs` |
| FREEZE-09 (major): the interpreter learns a unit's length by encoding it before it charges | Text: section 1.5 states it as built; DET.59's order stays open (section 5) |
| FREEZE-10 (major): the display publication's byte count stands in for the frozen output unit | Text: section 5 keeps it provisional |
| FREEZE-11 (major): the value store's cap and the wall-clock stop had a narrower scope than the packet said | Text: sections 1.2 and 1.5 give the scope |
| FREEZE-12 (major): H-08 promised projections the jumbling host does not serve | Text: section 1.6 and appendix A give each host's rows |
| FREEZE-13 (major): H-08's refusal list omitted some codes and added others | Text: section 1.6's shared refusals and each row's codes, as built |
| FREEZE-14 (major): the check row's grant and its low-height predicate were ambiguous | Text: section 1.6 |
| FREEZE-15 (major): the typed rotation fact was lost without a pinned menu and in the session record | Fixed in `c600-run` (`rotation`): a rotation literal in a run that pins no menu stops before the step with `KN2:input.menu_binding_mismatch` and its typed fact, `ct_lg2_16_a_literal_in_free_mode_stops_before_the_step` in `c600-run/tests/rotation.rs`; the record keeps a stop's typed fact, `freeze_15_a_stops_typed_fact_round_trips_through_the_run_record` in `c600-session/tests/persist_run.rs` |
| FREEZE-16 (major): a program has a literal replay through `read_snapshot<T>("replay", word)` | No code change: the read rows already refuse a word equality key, and `the_replay_read_refuses_a_word_equality_key` in `c600-tools/tests/replay_row.rs` pins it. Reading 3 (section 3) lists every program-callable path that consumes a word |
| FREEZE-17 (major): withdrawing form 2 left its "indexed elsewhere" IDs with no destination | Text: section 2 |
| FREEZE-18 (major): the rename gave no disposition for existing modules and run records | Text: section 1.4 |
| FREEZE-19 (major): the settle list omitted an open charge and misnamed a tariff | Text: sections 1.5 and 5 |
| FREEZE-20 (major): the syntax card omitted `@editable` and miscounted the contextual names | Text: sections 1.1, 1.4 and 1.5 |
| FREEZE-21 (major): no product code writes a run record for a real process fault | Open for K2: sections 1.2, 4 and 5 state the fixture evidence and the missing product producer |
| FREEZE-22 (minor): CT-LG2-16 was marked whole on the strength of several tests | Text: section 4 |
| FREEZE-23 (minor): section 6 gave run identifiers where it promised regression tests | Text: the table of IR findings above names each test |
| FREEZE-24 (minor): the named-word analysis has a per-parameter bound | Text: section 1.2 |

Five of the minors deferred above are no longer deferred: FREEZE-01 (the cloud re-read's untyped snapshot reads;
`Declassified` and `FileRead` stay with K2), FREEZE-02 (finding 4 of the read of `d1ce60b7`), FREEZE-03 (shard 2's
unchecked `Fault`), FREEZE-05 (shard 1's reachability constructors) and FREEZE-07 (shard 4's unbounded `Id` index) are
fixed as above.

Each fix branch had one read by a fresh Claude Sonnet subagent, given its diff and the acceptance check only; X2's
branch had one per round, three in all, and X3's two follow-up commits one more. Their blockers and majors are fixed on
the branches: host wrappers that did not forward the stored type, so routes through them skipped the check (blocker, X2;
the check moved into the boundary), a declared sum type that passed the check (major, X2's second round) and a run
record's saturating count read (major, X3). One major stays open: no production engine declares the type of a value it
stores (section 5). The minors, none of which changes a frozen clause:

| Read | Minor | Disposition |
| --- | --- | --- |
| X1 | The instantiation check does not walk a declared sum type's payloads | Documented in `tower::consistent`: no declared type takes a type argument today |
| X1 | Index-free forms (words, keys, compressed words, tags, receipts) compare by form only | Documented |
| X1 | `fit_done` encodes every in-process result once more | Deferred: a cost, not a correctness issue |
| X1 | Built-in sum payloads and other ID kinds at the answer path, and `fit_done`'s last fallback, are not pinned by a test | Deferred test gaps |
| X2 | A record a host puts into the store directly does not update its place's declared type | With section 5's open item: a record a host preloads is not checked |
| X2 | The stored-type check has no rule for functions, rigid type variables or generators | None of them can be stored |
| X2 | An exact reader of a stored approximation now gets `LG2:type.mismatch`, where the first round gave `LG2:type.exactness_violation` | Intended: an approximation enters only an approximate slot of its precision |
| X2 | The checker does not see a type variable that a call later binds to a declared sum type | The read stops at run time, and no declared value can be written |
| X2 | A declared-type write whose value also does not fit reports `LG2:type.mismatch` twice | Cosmetic: the program is refused either way |
| X2 | The checker's cases for a variable slot, a function and a map key, and an end-to-end `ApproxBool` read, are not pinned | Deferred test gaps; the unit tests in `stored.rs` cover the logic |
| X3 | A malformed count in a run record reports `PS1:input.noncanonical_value`, not `PS1:input.persistence_format` | Kept: the record is refused either way |
| X3 | An error outcome with a budget code, or a phase that does not match its outcome, is accepted | Coverage keys off the code, and neither reads as complete |
| X3 | A child's memory counts were read with saturation | Fixed at integration (`nat128`), with cases at `u128::MAX` and past it in `freeze_03_a_summary_with_children_and_a_source_range_round_trips` |
| X4 | The editor's copy of the Jumble-off mode duplicates `c600_command::layer::MODE` | Kept, to add no dependency: the editor's Jumble-off case fails if the two drift |
| X4 | `sum_ctor`'s doc still said a program constructs reachability claims | Fixed at integration |
| X4 | `tower_rows.rs` no longer reaches `import`'s tariff refusal of `by_theorem` and `refuted` | Accepted: a program cannot build either, and the host's guard stays |
| X4 | The trace-keyed run-time stop depends on the fixture pinning no item matrices | Accepted and commented; the checker's half is the binding refusal |

A fresh Claude Sonnet subagent then read the integration: the tree with the four branches merged and the integration
commit, given the diff and the acceptance check only. It found no blocker and no major, every fix intact and no route
around another branch's check: a workspace store hit still meets the answer checks of FREEZE-07, both executors share
the start, answer, stored-type and frame checks, and the DONE fallback's position reads back. Its minors:

| Read | Minor | Disposition |
| --- | --- | --- |
| Integration | `holds_declared` is written twice, in `c600-run` (`stored`) and in `c600-check` | Deferred: the copies agree today, and the boundary fails closed if they drift; one shared copy in `c600-ir` is LP6's checker pass |
| Integration | A stop's position now carries `failed_fact`, so a run record written before FREEZE-15 no longer reads, and a stopped record's payload digest changes | Accepted: the run record is a draft format that no product code writes yet (FREEZE-21); CT-DET-02's pinned payload digest moved with it |
| Integration | A file read's store hit is not checked against a stored type | No qualifier reaches a file, and the base type is the deferred `FileRead` row above (K2's hardening) |

## Appendix A. The kernel rows in the amendment's form

```json
[
  {
    "id": "snapshot",
    "grant": "read",
    "index": "puzzle",
    "puzzles": {
      "Full": [],
      "jumbling": []
    },
    "arguments": [],
    "answer": "State<P>",
    "tariff": {
      "Full": "0",
      "jumbling": "0"
    },
    "bound": {
      "Full": 2097152,
      "jumbling": 16777216
    },
    "codes": [
      "KN5:input.retained_tool_needs_jumble_off"
    ],
    "clauses": [
      "KN2.2",
      "LG2.8"
    ],
    "note": "the state at the run's revision; the mode is the puzzle's; Full with Jumble on is KN5:input.retained_tool_needs_jumble_off, and the jumbling host serves only its base state"
  },
  {
    "id": "project",
    "grant": "read",
    "index": "level",
    "puzzles": {
      "Full": [
        "labels",
        "position"
      ],
      "jumbling": [
        "poses",
        "labels",
        "region_class",
        "position",
        "coset",
        "tree_data",
        "shape"
      ]
    },
    "arguments": [
      "State<P>"
    ],
    "answer": "Partial<LevelValue<P,L>>",
    "tariff": {
      "Full": "259800",
      "jumbling": "177120 per pass, one pass"
    },
    "bound": {
      "Full": 2097152,
      "jumbling": 16777216
    },
    "codes": [],
    "clauses": [
      "KN1.9",
      "LG2.3",
      "LG2.9"
    ],
    "note": "off the lattice, labels and position answer partial with the off count, never unknown; poses, region_class, coset, tree_data and shape answer total (shape reports its off poses in its value); sticker_class is a type index the host does not serve"
  },
  {
    "id": "digest",
    "grant": "read",
    "index": "none",
    "puzzles": {
      "Full": [],
      "jumbling": []
    },
    "arguments": [
      "LevelValue<P,L>"
    ],
    "answer": "Digest<P,L>",
    "tariff": {
      "Full": "259800",
      "jumbling": "177120 per pass, one pass"
    },
    "bound": {
      "Full": 2097152,
      "jumbling": 16777216
    },
    "codes": [],
    "clauses": [
      "KN1.8"
    ],
    "note": "L is the argument's level"
  },
  {
    "id": "compare",
    "grant": "read",
    "index": "level",
    "puzzles": {
      "Full": [
        "labels",
        "position"
      ],
      "jumbling": [
        "poses",
        "labels",
        "region_class",
        "position",
        "coset",
        "tree_data",
        "shape"
      ]
    },
    "arguments": [
      "State<P>",
      "State<P>"
    ],
    "answer": "Partial<Verdict<P,L>>",
    "tariff": {
      "Full": "519600",
      "jumbling": "177120 per pass, two passes"
    },
    "bound": {
      "Full": 2097152,
      "jumbling": 16777216
    },
    "codes": [],
    "clauses": [
      "ONE.25"
    ],
    "note": "partial where its level's projection is; two states of different identities are KN1:input.identity_mismatch"
  },
  {
    "id": "derive",
    "grant": "derive",
    "index": "none",
    "puzzles": {
      "Full": [],
      "jumbling": []
    },
    "arguments": {
      "Full": [
        "State<P>",
        "Word"
      ],
      "jumbling": [
        "State<P>",
        "MenuWord"
      ]
    },
    "answer": "Derivation<P>",
    "tariff": {
      "Full": "the replay read's tariff",
      "jumbling": "177120 per pass, one pass per letter"
    },
    "bound": {
      "Full": 2097152,
      "jumbling": 16777216
    },
    "codes": [
      "LB1:input.incompatible_alphabet"
    ],
    "clauses": [
      "KN2.11",
      "ONE.20",
      "ONE.21",
      "ONE.22"
    ],
    "note": "derived(State<P>) or refused with the first refused prefix, its outcome, the kernel's code (KN2:protection.piece_would_move, KN2:input.word_blocked_prefix or KN2:input.named_object_invalid) and certificates; LB1:input.incompatible_alphabet is the jumbling host's"
  },
  {
    "id": "import",
    "grant": "read",
    "index": "none",
    "puzzles": {
      "jumbling": []
    },
    "arguments": [
      "PoseTable",
      "Reachability<P>"
    ],
    "answer": "State<P>",
    "tariff": {
      "jumbling": "177120 per pass, one pass"
    },
    "bound": {
      "jumbling": 16777216
    },
    "codes": [],
    "clauses": [
      "KN2.14",
      "ONE.27"
    ],
    "note": "the claim is open or promised, which the host checks at the tariff; another claim, or a table that does not validate, is KN5:input.argument_form"
  },
  {
    "id": "reachability",
    "grant": "read",
    "index": "none",
    "puzzles": {
      "Full": [],
      "jumbling": []
    },
    "arguments": [
      "State<P>"
    ],
    "answer": "Reachability<P>",
    "tariff": {
      "Full": "0",
      "jumbling": "0"
    },
    "bound": {
      "Full": 2097152,
      "jumbling": 16777216
    },
    "codes": [],
    "clauses": [
      "KN2.13",
      "ONE.28"
    ],
    "note": ""
  },
  {
    "id": "check",
    "grant": "read",
    "index": "goal",
    "puzzles": {
      "Full": [
        "sticker_test"
      ],
      "jumbling": [
        "exact_pose",
        "sticker_test",
        "lattice_placement",
        "low_height",
        "retained_checkpoint",
        "label_checkpoint"
      ]
    },
    "arguments": [
      "State<P>"
    ],
    "extra_arguments": {
      "low_height": [
        "Nat"
      ]
    },
    "answer": "Verdict<P,L,G>",
    "tariff": {
      "Full": "259800",
      "jumbling": "177120 per pass, one pass (label_checkpoint two)"
    },
    "bound": {
      "Full": 2097152,
      "jumbling": 16777216
    },
    "codes": [
      "KN2:consistency.fixed_nu_nonzero"
    ],
    "clauses": [
      "LG2.10",
      "LG2.11",
      "LG2.20"
    ],
    "note": "L is G's level; yes carries Holds<P,G>; the class key is check:<goal>; low_height holds when max_left_height, from JI.6's heights map, is at most the bound, and no carries height_above_bound; KN2:consistency.fixed_nu_nonzero is the jumbling label_checkpoint's, from nu"
  },
  {
    "id": "resolve",
    "grant": "resolve",
    "index": "none",
    "puzzles": {
      "jumbling": []
    },
    "arguments": [
      "RotationRequest"
    ],
    "answer": "MenuWord",
    "tariff": {
      "jumbling": "177120 per pass, one pass per item of the current state's pinned menu (at least one)"
    },
    "bound": {
      "jumbling": 16777216
    },
    "codes": [
      "KN2:input.rotation_request_malformed",
      "KN2:input.menu_binding_mismatch",
      "KN2:input.twist_off_menu"
    ],
    "clauses": [
      "LG2.4",
      "KN3.7",
      "KN3.8",
      "KN3.9"
    ],
    "note": "one letter [cap, index]; the host records the kernel's resolution for replay; only menu_direct and menu_drag requests, so the free operation's search bound does not apply"
  }
]
```
