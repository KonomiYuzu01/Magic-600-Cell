# Syntax and IR freeze: the packet for the owner's card

Status: **draft for the owner's sign-off; nothing here is frozen until the owner signs.** The IR line built the
constructs that reading 14 (owner, [22 November 2026](../../wiki/decisions/owner-decisions-2026-11-22-lx-bars-freeze.md),
item 8) indexed with the IR's freeze. Its plan is [language-ir-freeze-plan.md](language-ir-freeze-plan.md); the
candidate is the head of the line's pull request. The top integrator puts one card to the owner, as for LP3's command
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
| Constructors | declared: `circle(3)`, `m.circle(3)` from an imported module; built-in, with their type as the one type argument: `unknown<Verdict<Full,labels>>("reason")`, `total<Partial<Nat>>(x)`, and the `open` and `promised` claims `import` takes. The evidence-bearing constructors `yes`, `no` and `witnessed` are the host's (Astra IR-07): a program forwards a host-made verdict or claim and never builds one, nor evidence, a certificate or a derivation (`yes<Verdict<Jumbling,labels>>(e)`, `yes<Evidence>()` and `derived<Derivation<Jumbling>>(s)` are `LG2:type.mismatch`) | `Expr::Construct` |
| Constructor matches | `match v { yes(e) => ...; no(e) => ...; unknown(r) => ...; }`, binders a name or `_`, an optional last `_` arm | `Expr::Case` |
| Rotation requests (T3) | the type `RotationRequest` (jumbling only, opaque and exact); the literal `rotation<menu_direct>(cap, "line")` or `rotation<menu_drag>(cap, "line")`, the cap a natural literal and the line a string literal; `resolve(r)`, a `MenuWord` of one letter | `Ty::RotationRequest`, `Expr::Kernel` with `KernelOp::Resolve` |

Drafts in the forms (T1b): the formatter writes type arguments joined by "," with no space; a literal pattern that
would read as a constructor pattern is parenthesized; only the five rows without an index are reserved names, while the
six indexed operations and the 13 built-in constructors stay contextual (a call with type arguments always names them;
a module's own function of that name is called without), because existing modules use `check` and `compare` as
names; lowering gives a kernel row the declared type `_`, which takes the type the checker computes, and the
interpreter holds the host's answer to that type; a match mixes literal and constructor arms never.

### 1.2 The IR: `c600-ir-draft-1` with the identity tower

As built in `c600-ir`, checked by `c600-check` and run by `c600-run` (the plan's section 2 gives each clause):

- **Indices and types.** `Puzzle`, `Level`, `Goal`, `CostUnit`, `ReachKind`; the `Ty` variants of section 1.1's
  table; `Holds(Puzzle, Goal)` (a certificate names its goal; its level is the goal's); a bare `WordEqualityKey` is
  600-cell-Full's key; sum types are neither portable nor keys; the function type carries the approximate-control bit
  (LG2.22).
- **Nodes.** `Expr::Construct`, `Expr::Case`, `Expr::Kernel { op, args, ty }` with one `KernelOp` per row
  (`Snapshot(P)`, `Project(L)`, `Digest`, `Compare(L)`, `Derive`, `Import`, `Reachability`, `Check(G)`), `Prim::Imply`,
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
  through direct helper calls; a computed word is `LG3:capability.not_granted` (IR-03, BND.57). The check follows
  each helper once per parameter it learns is not named, so its time is linear in the calls (critical-path read,
  shard 1).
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
- **Start and answers, the same in both executors.** Each start argument is checked against its entry's declared
  type, indices included, and against the value domain (a cost's count is never negative, a word's letters are 1
  to 1,200) and against the codec's canonical forms (G-2's predicates below), before the first step, with
  `PS1:input.noncanonical_value` (IR-10, IR-17; critical-path read, shard 3). A host answer, and a kernel request, a
  sink or an output a run sends, whose encoded size, header included, exceeds the 16 MiB frame stops the run at its
  row with `KN7:resource_limit.host_exhausted`, and one the codec cannot write with
  `PS1:input.noncanonical_value`, as the child's call frame does (IR-16; critical-path read, shard 3). A refused derivation carries the kernel's certificates as
  `Evidence` bound to the base, the word and the refused prefix (IR-14, KN2.11, ONE.20). A bound module's run uses
  one `MenuAlphabet` for its approval check and for its rotation literals (IR-12), in the debugger's stepped run as in
  the other bound runs (critical-path read, shards 2 and 5).
- **Hosts** (T2): every kernel row is served by `c600-jumble-tool`'s rows (jumbling) and `c600-tools`' bridge
  (600-cell-Full), each with a declared tariff (section 1.6). Derived and imported states live in
  `c600_command::values::ValueStore`, one per engine epoch, keyed by their derivation (the base by its own store key: a
  root by `RevisionRef` or digest with its claim, a derived or imported base by its key, never by handle; the literal
  word's digest; the protection policy and the digest of the protected set) or, for an import, by the digests of the
  table and the claim with the model and menu identity. A value may be evicted and recomputed with the same result
  and charge (KN2.15, DET.16): the store holds at most 64 values and evicts the least recently used one past that,
  keeping its recipe and digest (critical-path read, shard 5); a handle of an ended epoch is
  `KN2:stale.epoch_changed`. A root already in the store serves its derivations for the
  rest of its epoch, until it is evicted; a revision base absent from the store is recovered only while it is the
  layer's head, otherwise `KN2:stale.value_unavailable`.
- **Records and refusals.** A run record's `Ending::Fault` and `run::Fault` for a runtime fault with no summary; an
  empty completed enumeration reads complete; reading a record refuses a seed of another generator algorithm
  (`PS2:input.persistence_version`) and a randomness grant without a sealed seed (`LG4:input.generator_input`); the
  record names each seed by its digest, and reproduction fetches the bytes, refuses a seed other than 32 bytes
  (`LG4:input.generator_input`) and leaves a run whose seed is unavailable not run (`LG4:input.repro_input_missing`); a
  run checks the module approval's identity and pinned menu against the session's before it starts
  (`KN1:input.identity_mismatch`); the three rotation refusals carry ERR.8's typed fact.
- **Keys, epochs and claims on the hosts** (Astra IR-01, IR-04 to IR-06, IR-11, IR-13). A derivation is keyed by its
  base's own store key, which carries the base's identity, claim and lineage, so a cache hit never lends one base's
  claim to another; an import's key and recipe keep the model and the menu it was built under. The store binds the
  engine's epoch at creation, restart and reopen, so an ended epoch's handle is `KN2:stale.epoch_changed` even
  after its index is reused. Every head constructor takes the layer's protection settings. A Full snapshot is
  `witnessed` only from a verified genesis (solved, or a journal replayed from solved); a genesis admitted only as a
  label permutation stays `open`, with every derivation from it. A certificate names the certified state's stable
  subject (store key, model and menu, reachability premise) apart from the observed level digest.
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

`lp1-exec-draft-1` as built, with section 1.2's rows and prices and `DraftTariffs` (section 1.5).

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

### 1.5 The settle list

Each item freezes at its draft value as built unless the owner picks otherwise:

| Item | Draft value | Where it is written |
| --- | --- | --- |
| The read construct | One `ReadSnapshot` node serves snapshot reads and workspace records; proposed: split it into an engine read and a workspace read in the rename commit, with no change of behaviour | `rust/README.md`, M2's drafts |
| `trace-key/1` | LB1.10's trace key of a word under its relation | `c600-run` `trace`, `c600-library` `word_keys` |
| The word-key contract | LG2.18's Full free reduction (`word-key/1`); LG2.18's choice stays open (PHS.55) | `c600-run` `menu_key` |
| Precedence of a base type before exactness | A base-type mismatch is reported before an exactness violation | `c600-check` |
| Operation names, the stop locator and the frame layout | As `c600-run`'s interpreter table and `Stop` have them (parameters, captures, `let` and loop slots, operand temporaries; a body's own result has no slot) | `c600-run/src/interp.rs` header |
| A value's canonical byte length kept as metadata | One fused output row per unit | `c600-run` `value` |
| `DraftTariffs` | Test-only tariffs for the rows the frozen vectors do not price, `text_per_scalar` among them | `c600-run` `meter` |
| The LEB128 stand-in | The display path's byte form in place of H8's canonical output bytes | `rust/README.md`, C2 |
| The draft codes | Every chapter 13 code marked draft that the candidate emits | `tests/test_error_registry.py` |
| The value store's cap | 64 held values, least recently used evicted first; roots are not counted | `c600-command` `values::HELD_VALUES` |
| DET.65's amendment candidates | `generator-nested-same-name`; `text-comparison` (its rows charge memory 0, while an `exact_less` row reserves its `Bool`'s byte); `abstract-trace-charges` | `c600-run/tests/det65_programs.rs` |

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
- `puzzles` maps each puzzle the row serves (`Full`, `jumbling`) to the index values it admits: for `level`, levels
  the puzzle holds (KN1.7: Full `labels` and `position`, jumbling all eight); for `goal`, goals defined on the puzzle
  (LG2.10: Full `sticker_test` only); otherwise an empty list. A puzzle not listed refuses the row with
  `LG3:capability.not_granted`.
- `arguments` and `answer` are IR type templates over `P` (the puzzle), `L` (the level) and `G` (the goal);
  `arguments` may map each listed puzzle to its own list. A placeholder in `answer` is bound by the index (`L` for
  `level`; `G`, and `L` as `G`'s level, for `goal`) or by an argument's template. `extra_arguments` maps an index
  value to further arguments (`low_height` takes its `Nat` bound, LG2.20).
- `tariff` and `bound` give each listed puzzle's draft price and result bound in bytes; `codes` are chapter 13 codes
  the row emits besides the interpreter's own (section 1.2); `clauses` and `note` as in CM.18.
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
      "sticker_class",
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
  "codes": [
    "KN1:input.level_not_held"
  ],
  "clauses": [
    "KN1.9",
    "LG2.3",
    "LG2.9"
  ],
  "note": "off the lattice the answer is partial with the off count, never unknown"
}
```

All nine rows in this form are in appendix A; each satisfies the rules above, checked against the IR's level and goal
tables, chapter 13's codes and the stored table's IDs. In words:

| Row | Puzzle | Level | Argument | Answer | Tariff (draft) | Codes |
| --- | --- | --- | --- | --- | --- | --- |
| `snapshot` | both | the puzzle's | none | `State<P>` | 0 | `LG3:capability.not_granted` for the other puzzle; `KN5:input.retained_tool_needs_jumble_off` for Full with Jumble on |
| `project` | both | `L` | a state | `Partial<LevelValue<P,L>>` | Full 259,800; jumbling one pass of 177,120 | `KN1:input.level_not_held` |
| `digest` | both | `L` | a level value | `Digest<P,L>` | Full 259,800; jumbling one pass | |
| `compare` | both | `L` | two states | `Partial<Verdict<P,L>>` | Full 2 × 259,800; jumbling two passes | `KN1:input.identity_mismatch`, `KN1:input.level_not_held` |
| `derive` | both | the base's | a state and a literal `Word` (Full) or `MenuWord` (jumbling) | `Derivation<P>`: `derived(State<P>)` or `refused(prefix, outcome, code, certificates)` | Full the `replay` row's; jumbling one pass per letter | `KN2:stale.epoch_changed`, `KN2:stale.value_unavailable` |
| `import` | jumbling | `poses` | a `PoseTable` and an `open` or `promised` claim | `State<Jumbling>` | one pass | `KN5:input.argument_form`; Full: `LG3:capability.not_granted` |
| `reachability` | both | none | a state | `Reachability<P>` | 0 | |
| `check` | both | the goal's | a state, and a bound for `low_height` | `Verdict<P,L,G>` with `Holds<P,G>` as `yes`'s evidence | Full 259,800; jumbling one pass (label checkpoint two) | `KN1:input.identity_mismatch` for a goal not defined on the puzzle |
| `resolve` | jumbling | none | a `RotationRequest` | a `MenuWord` of one letter `[cap, index]`; the host records the kernel's `Resolution` for replay | one pass of 177,120 per item of the current state's pinned menu (at least one) | `KN2:input.rotation_request_malformed`, `KN2:input.menu_binding_mismatch`, `KN2:input.twist_off_menu`, `KN2:resource_limit.rotation_search_bound`; Full: `LG3:capability.not_granted` |

`derive` and `resolve` stay rows of their own, apart from the reads, so a profile can deny them (BND.57): `resolve` is
class row `Row::Resolve`, which no read row or exception covers, and the amendment adds it to chapter 07's grant table
beside `derive`. Result
bounds: Full 2 MiB, jumbling 16 MiB. LQ2's policy table (OV-5) is LP6's work.

## 2. Form 2 (LG2.21): proposed "not in 1.0"

Form 2 (`lp1-exec-region-draft-1`) is not built. Building it would add `ApproxBool` regions with entries and exits in
the IR, the checker's region and exit rules, a source form, an executor with DET.64's charges and DET.65's five region
traces: about 5 to 10 agent days. It would run CT-LG2-05's form-2 half and CT-DET-32, which reading 8 keeps out of LP2.
Recommended: form 2 is not in 1.0; LG2.5's form 1 stands alone, `lp1-exec-region-draft-1` is withdrawn, and the two
IDs stay `indexed elsewhere` with this decision as their record.

## 3. Readings for the card

The first three readings close the IDs that still wait (section 4); the fourth confirms how a built row is counted.
Each recommended option needs no code; the other option is the work it rules out.

| Reading | IDs | Recommended | The other option |
| --- | --- | --- | --- |
| DET.55's run-time `flow_check` belongs to the flow-label alternative, which LQ21 did not choose; LQ2's flow rule of 26 November 2026 is capability separation's static rule (BND.41), not this operation | CT-DET-28 | Not applicable while capability separation stands; the ID's other RT1 halves run | Build a run-time flow check on RT1 (the reference model in `c600-run/tests/traces.rs` prices one) |
| DET.60 admits no speculative or concurrent child work, so a child's completion order is its invocation order | CT-DET-12 | Not applicable while DET.60 stands; the other runs' scheduling, in process and in the runtime's own process, runs | Admit concurrent children and vary their completion order |
| A program has no execution binding: it cannot commit (LG3.4), and its one replay of a word is `derive`, which refuses a word equality key | CT-LG2-11 | Not applicable to programs; the derivation, protection and proposal bindings run | Name an execution binding a program can reach and test it |
| `resolve` reads state: the resolution depends on the state's pinned menu, so the boundary counts it as a state read. Under LG3.13 a solving program therefore cannot both resolve and propose, and LB3.5 refuses a built-in entry that returns the resolved letter; the solver's own rotations resolve through the command layer (KN3.8), and programs propose resolved rotations in tool authoring and research | CT-LG2-16 (runs whole as built) | Keep as built: the frozen clauses stand | A versioned reading of LG3.13 or LB3.5, or a boundary that counts `resolve` apart from snapshot reads |

Four records go with IDs that now run whole; they need no choice, and the card lists them so the owner sees what the
count rests on:

| Record | IDs |
| --- | --- |
| A program builds no evidence-bearing value: `yes`, `no`, `witnessed`, `Holds`, evidence and derivations are the host's; a program forwards them, builds `unknown`, and builds the `open` or `promised` claim `import` takes, which the host checks; sticker test ⇒ label checkpoint reads the state's own claim (Astra IR-07) | CT-LG2-07, CT-LG2-10 |
| 1.0 has no module signature: the frozen format carries none (FP.10), an optional manifest extension grants nothing and a required one is refused | CT-LG5-07 |
| LG5.5's and KN1.4's "refused or recorded": the candidate refuses, at verification and at the run, and keeps no recorded state | CT-LG5-04 |
| 1.0's host keeps no row-answer cache (owner, 20 November 2026, item 1); the session's derived-query cache and the value store are what CT-DET-08's caches mean | CT-LG4-04, CT-DET-08 |

## 4. The CT index on the candidate

Reading 14 indexed 19 IDs with the IR's freeze. On the candidate, `tools/language/ct_index.py` gives them these states
(the notes and their records are in [lp2-ct-index-notes.md](lp2-ct-index-notes.md)):

| State | IDs |
| --- | --- |
| Whole, by one test | CT-LG2-16, CT-LG5-04 |
| Whole by union of their parts | CT-LG2-01, CT-LG2-02, CT-LG2-03, CT-LG2-07, CT-LG2-09, CT-LG2-10, CT-LG4-04, CT-LG5-07, CT-ONE-21, CT-DET-08, CT-DET-13, CT-ERR-16 |
| Not applicable: the RT1 half runs whole by union, the RT2 and RT3 halves fall under reading 1 | CT-DET-06, CT-DET-29 |
| Waiting for a reading of section 3 | CT-LG2-11 (execution binding), CT-DET-12 (DET.60), CT-DET-28 (DET.55; its RT2 and RT3 halves under reading 1) |

With the signature, the three waiting IDs take their reading's state. None of these is a Windows, input, display or
timing claim; the evidence is source and synthetic.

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
- The critical-path read's minors (section 6), deferred with the reasons there.

## 6. The review round

One independent review of the candidate at `3a4518fb` (gpt-6.2-astra, call `20261201T014140Z-4b4e2e58`, read-only)
reported 20 findings, five of them blockers. Every one is fixed on the candidate:

| Findings | Disposition |
| --- | --- |
| IR-01, IR-04, IR-05, IR-06, IR-11, IR-13 (hosts, value store, claims) | Fixed, each with a regression test (implement run `20261201T015806Z-5210780a`, gpt-6.2-sol, reviewed and applied by the integrator) |
| IR-02, IR-03, IR-07 to IR-10, IR-12, IR-14 to IR-17 (checker, interpreter, executors, modules) | Fixed, each with a regression test (implement run `20261201T015803Z-61b9afe8`, gpt-6.2-sol, reviewed and applied by the integrator) |
| IR-18, IR-19, IR-20 (the card's text) | Fixed in this packet: section 1.6's row form and appendix A, section 1.2's revision-base lifetime and seed checks |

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
| Shard 5 (major): the value store never evicted, so repeated runs could grow host memory without bound within an epoch | Fixed: the store holds at most 64 values and evicts the least recently used (KN2.15; section 1.5); `the_store_evicts_the_least_recently_used_value_past_its_cap` in `c600-command/src/values.rs` |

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
| Shard 1: `by_theorem`, `promised`, `refuted` and `open` are constructible from any `Evidence` (also shard 3) | Which reachability constructors a program may build is chapter 06's reading, not settled by the line; it goes on the owner's card with the readings |
| Shard 1: a refused `derive` state argument still types the row; a duplicate `match` arm is not refused; `exact_mul` on a cost reports `LG2:type.mismatch`; `tower_misfit` keys on a type text's first letter | Diagnostics only, in programs already refused or with correct codes today; LP6's checker pass |
| Shard 2: the six new row names (`digest`, `derive`, `import`, `reachability`, `cost_value`, `resolve`) are reserved words | Listed on the freeze card with the renames: the owner picks reserved or not |
| Shard 2: `run_with` does not tie the admitted alphabet to the executor's by type | Every caller now builds both from `ModuleRun::options`; a typed tie is a refactor for LP6 |
| Shard 2: the editor's rename skips a constructor's `match` patterns; a run record's `Fault` is not checked as a shape | Editor and persistence polish outside the IR; the re-check catches the rename |
| Shard 3: `exact_eq` on costs of two puzzles or units answers `false` where `exact_add` and `exact_less` stop | The checker refuses the program first (`LG2:type.cost_unit_mix`); interpreter parity for LP6 |
| Shard 3: a jumbling `Word` with letter 0 has no form | Letter 0 is refused at the start in both executors (IR-17), and the jumbling checker's entries take `MenuWord` (section 1.2) |
| Shard 4: a child's `failed_fact` is not matched to the parent's answer; an `Id` index and a decoded type's or digest's well-formedness are not bounded at decode | The child is this build's own runtime on a private pipe, so these are defence in depth; bounding them at decode goes to K2's hardening |
| Shard 5: a recomputation after eviction is uncharged chain work | KN7.8 charges nothing for a recomputation; the run's limits and the wall-clock safety stop bound it. A tariff by chain depth goes to the card |
| Read of `d1ce60b7`, finding 2: a literal pattern on a scrutinee typed by a type variable skips the static mismatch check | The literal narrows no type, so no value changes type. A generic literal match on a tower verdict stops at run time (`LG2:type.verdict_required`, IR-09). A test of the generic case goes to LP6's checker pass |
| Read of `d1ce60b7`, finding 3: `built_in.rs`'s write at a type variable now uses a variable that no signature names | Intended: such a variable stays free (the checker's `RIGID`), and the test says so; the write at a body's own variable is `generics.rs`'s case |
| Read of `d1ce60b7`, finding 4: the bridge's editor and host jobs fix the session to Full and the menu to none | The job form carries neither field, so no caller's value is dropped; K2's wiring adds both with the job form |
| Cloud re-read: `ReadSnapshot`, `Declassified` and `FileRead` ask the host with no expected type, where the kernel rows check theirs | The answer still meets G-2's canonical-form check, the alphabet and the key contracts; the host is this build's own. A typed expectation for these reads goes to K2's hardening |
| Shard 5: the Full `yes` certificate's subject is the label digest; `KN5:consistency.state_hash_mismatch` reports host-internal faults; Full `project` leaves the level check to the interpreter; `of_job` takes the session identity from its caller; `check<label_checkpoint>`'s cost is unmeasured | Not unsound for the current goals and callers; host hardening for K2 |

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
      "LG3:capability.not_granted",
      "KN5:input.retained_tool_needs_jumble_off"
    ],
    "clauses": [
      "KN2.2",
      "LG2.8"
    ],
    "note": "the state at the run's revision; the mode is the puzzle's"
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
        "sticker_class",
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
    "codes": [
      "KN1:input.level_not_held"
    ],
    "clauses": [
      "KN1.9",
      "LG2.3",
      "LG2.9"
    ],
    "note": "off the lattice the answer is partial with the off count, never unknown"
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
        "sticker_class",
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
    "codes": [
      "KN1:input.identity_mismatch",
      "KN1:input.level_not_held"
    ],
    "clauses": [
      "ONE.25"
    ],
    "note": ""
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
      "KN2:stale.epoch_changed",
      "KN2:stale.value_unavailable"
    ],
    "clauses": [
      "KN2.11",
      "ONE.20",
      "ONE.21",
      "ONE.22"
    ],
    "note": "derived(State<P>) or refused with the first refused prefix, its outcome, code and certificates"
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
    "codes": [
      "KN5:input.argument_form"
    ],
    "clauses": [
      "KN2.14",
      "ONE.27"
    ],
    "note": "the claim is open or promised, which the host checks"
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
      "KN1:input.identity_mismatch"
    ],
    "clauses": [
      "LG2.10",
      "LG2.11",
      "LG2.20"
    ],
    "note": "L is G's level; yes carries Holds<P,G>"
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
      "KN2:input.twist_off_menu",
      "KN2:resource_limit.rotation_search_bound"
    ],
    "clauses": [
      "LG2.4",
      "KN3.7",
      "KN3.8",
      "KN3.9"
    ],
    "note": "one letter [cap, index]; the host records the kernel's resolution for replay"
  }
]
```
