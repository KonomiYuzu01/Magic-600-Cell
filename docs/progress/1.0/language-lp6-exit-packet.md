# LP6 exit: the packet for the owner's language-product freeze card

Status: **frozen.** The owner signed on 6 December 2026, taking every recommended option: all fourteen rows of the
identity tower join the base tier, Lean's L1 to L3 are built in a cloud session, and the Windows evidence is CI's
([decision](../../wiki/decisions/owner-decisions-2026-12-06-lp6-freeze.md)). Milestone 1 merged as pull request 467
(`b99856a2`). Its final code head is `ceb9d4de`, which differs from `745ff917` only by `c600-import`'s check for a
parent component in an output path, on Windows (`9226efa2`), and one wiki claim's digest. D0's documents merged as pull
request 473 (`8215ffa8`). After the IR freeze's renames (pull request 471, `cb3d9918`), policy table version 1's
identity is `f61457a29f54f4e23bacc70b1d2bc1bf915596ec1fa97b0d93331ef1ed1b8866` and the base tier's digest is
`80cafbe0b0c34c2522c04dce55d9353ff487bdcdde80fd7644fba8e78cba35ef`. The renames changed only the IR identifiers and
line pointers in the base tier's entries.

LP6 built the language product's last parts (PHS.34): the path B importer, packaging and policy table version 1 under
OV-5. Its plan is [language-lp6-plan.md](language-lp6-plan.md); acceptance is the owner's sign-off (plan section 2,
PHS.35). The candidate was the head of milestone 1's pull request (#467, branch `claude/lp6-m1`) at `745ff917` (the
code; the packet's own commit on top changes only this file), after the fixes for the candidate's review (section 6).
Every result in this packet is for that head unless a row names another revision. The integrator put the card to the
owner after the IR line's freeze card ([language-ir-freeze-packet.md](language-ir-freeze-packet.md)). D0's documents
merged before the card (section 4).

## 1. What the owner accepts

### 1.1 The product inventory

`tools/release/language-inventory.json` (schema 1) is derived from the workspace by
`tools/release/language_package.py inventory`; `inventory --check` refuses a stale copy. Counts on the final code head
`745ff917` (unchanged from `d20185e2`):

| Part | Count and unit |
| --- | --- |
| Workspace members | 34 crates: 32 product, 2 tool (`c600-lx2`, `c600-lx4`, LX measurement harnesses) |
| Product binaries | 3: `c600-runtime`, `c600-import` (path B), `c600-archive-import` |
| Tool binaries | 11, each with its reason (oracle adapters, LP3 replays, LX-2 and LX-4 harnesses, the shader stager, the runtime's fault hook, `c600-jumble-contacts` for the Look Lab samples) |
| Compiled-in files | 169 tagged entries covering 168 distinct paths (one path is compiled into two crates): the 0.4 `core.py` and `session.py`, the format packet's README, the command and alias tables, the policy table and base tier, and others |
| Runtime files | 17 |
| Research archive checkers | 23 (the research library and archive checkers ship; the theory book, proofs and stage records do not) |
| External crates | 4, RTE.70's pinned set: `autocfg` 1.5.1, `num-bigint` 0.5.1, `num-integer` 0.1.47, `num-traits` 0.2.19 |
| Editions | 27 record formats at version 1, each read/write; `C600-MIGRATE` is read/write because the shipped `c600-import` writes the package and reads it back (LP6-21) |

Model identity: the product carries the retained 600-cell-Full model and the jumbling puzzle's own identity unchanged.
LP6 adds no model identity; the importer refuses a 0.4 session whose model differs.

### 1.2 Policy table version 1 (OV-5)

| Item | As built |
| --- | --- |
| Table | `rust/c600-check/policy/table-v1.json`; its SHA-256 is the policy identity (`PolicyTable::identity`); `1f79f6e51f26c06212d17890a678808787fd0449614baeeccedad39ce887b823` |
| Base tier | `rust/c600-check/policy/base-tier-v1.json`, digest recorded in the table and checked by the loader; `1d468a23eb4541fe65b30c71cfb2182bd8b47ecada9f2998a578e86aaa42f022`: 63 entries, 38 functions and 25 engine rows; facts none 22, state-independent 17, state-dependent 24; rulings 61 `in`, 2 `out` (`linalg.solve_f2`, `linalg.solve_f5`) under BND.64's test. The 14 identity-tower rows (`snapshot`, `project`, `digest`, `compare`, `derive`, `import`, `reachability`, `check:<goal>` for the six goals, `resolve`) are ruled `in` under the owner's option (a), as built (Y5, `f349f34a`, `57d3899c`): 12 state-dependent, so they are read only in a run that prepares no preview (BND.39), and `import` and `resolve` state-independent while the pinned menu is fixed during a Jumble episode (the identity block, which carries the menu digests, cannot change with Jumble on). Section 3 asks the owner's pick |
| Admitted classes | `own`, `forked_built_in` |
| Declassifiers | `setup_search_named_target`, `repair_pair`, `solver_pick`, `admitted_class` |
| Interim table | Still readable, so records that name it read; not the active policy |

What admission does under version 1:

- **Static admission (c600-check).** Typed kernel operations are attributed to their rows (`Reachable::from_entry`
  records `Expr::Kernel` as the row the checker records), so the base tier and capability separation judge them as
  they judge keyed reads. A `Row::Read` or `Row::Resolve` the checker records but the walk does not attribute is
  refused fail-closed with `LG3:capability.not_granted` (LP6-03). A keyless `read_snapshot` of an engine row's name is
  judged by the base tier (`engine_row_names`); at run time `Boundary::engine_read` (`4ba50317`), called from
  `perform`'s store-miss branch, refuses a non-built-in author's keyless engine read in the solving profile under
  version 1 unless `BoundaryPolicy::admitted_rows` (the tier's `in` rows, the tower rows included) holds the row. Under
  version 1 a built-in entry must be a shipped module, vouched for by source digest (`c0ed1607`).
- **The module host (c600-module).** `Modules::new` defaults to `HostPolicy::v1()`: the shipped table, `c600-library`'s
  shipped manifest (source digests of the 21 shipped modules and the research tier), the lineages the host records per
  forked module, and fixed lists and fixed object sets (empty by default). Own and imported tools go through
  `admit_under`, forked tools through `admit_fork_under` with the recorded lineage; a module under a shipped name with
  other bytes is refused; the approval record names the policy identity and, for a fork, its lineage; the run installs
  `boundary.under(policy.boundary())` (LP6-04). `with_policy(None)` keeps the interim reading.
- **Picks (c600-run boundary).** A pick record's `list` names the program that built the list (BND.54): the boundary
  finds the producer's block among the picked word's kept parts and applies that producer's class. The list identity
  is `provenance::list_identity`, the SHA-256 of the FP.5 bytes of FP.17's producer object `{kind:program,module,entry}`
  (an LP6 reading, section 3). A shipped fixed entry is a program, so its block must be present, otherwise the pick is
  refused as missing origin (BND.85). Only a pick from a shipped fixed object set (`BoundaryPolicy::fixed_object_sets`)
  whose record says `fixed` has no producer to follow (LP6-09).
- **The preview label.** The shell receives `Preview::summary`, covered by its result digest; its `source` is the label
  of the producing program's block (module source digest and entry, author class, the parts' classes). A picked word's
  `source` is the label of its list producer's block (`pick_origin`); a pick from a fixed object set has no `source`,
  nor does a typed word, an imported 0.4 macro or an inline recipe (LP6-11; ADR-D01.8, OV-5 item 6).
- **AssistanceSummary** is the solve record's summary (BND.35), not a preview label. `summary_under` counts a committed
  word whose block or any part is an `own` or `forked_built_in` program output under the `admitted_class` declassifier,
  with the classes and the policy identity, recomputed from stored blocks (LP6-10). The FP.17 block does not record that
  use (LP6-10b, sections 3 and 4).
- The practice copy is a solving session and a completing preview is not excluded (B4).

### 1.3 The path B importer

`c600-import` stages a locked copy of a 0.4 session (PS3.1, PS3.2), converts it (PS3.3), writes and re-reads a
`C600-MIGRATE` package (FP.24 to FP.29), replays the head and every offered checkpoint with the kernel (PS3.5, PS3.8)
and publishes through the session store (FP.28, PS3.9). The imported head is the 1.0 session's root (F19).

Outcomes by stage (LP6-22):

| Stage | Exit | Codes |
| --- | --- | --- |
| Usage | 2 | `PS1:input.persistence_format` (no report); an output path through a link, `..`, or a destination whose store entries are, lead into or contain the source (LP6-02) |
| Assets | 1 | `KN1:input.unknown_model` |
| Watch | 1 | `PS3:input.source_preservation_unverified` |
| Source | 1 | `PS3:input.source_preservation_unverified`, `PS3:busy.legacy_session_locked`, `PS1:input.persistence_format` |
| Conversion and package | 1 | `PS1:input.persistence_format`, `PS1:input.digest_mismatch`, `PS1:input.noncanonical_value`, `PS1:resource_limit.persistence_size`, `PS1:resource_limit.word_expansion`, `PS2:input.persistence_version`, `PS3:input.checkpoint_replay` |
| Lock | 1 | `KN4:busy.session_locked` (destination held), `KN4:resource_limit.disk_full` (destination storage) |
| Publication | 1, 3 | Refusal: the validation and replay codes; not published: `KN4:resource_limit.disk_full` (exit 1); unknown: `PS3:unknown_outcome.import_publication` (exit 3) |
| Published | 0, 4 | 4: published, the report write failed |

A panic in the publication stage reports `PS3:unknown_outcome.import_publication` (exit 3); before it, a refusal with
no code (exit 1); in the report write, a failed report write (exit 4 after publication).

Publication: the unknown outcome is kept until a pointer barrier returns (`Publisher::settle`, LP6-01). Directory
entries are synced on every platform, including the parents of a fresh destination (`c600_platform::sync_directory`,
LP6-05); the Windows barrier is implemented, compiled and run only in CI's Windows jobs, with no power-cut evidence.

Source: the source `-shm` is never opened, not even for metadata. Its snapshot entry comes from the directory listing,
and it is never digested and absent from `source_files`. Residual: Windows directory metadata of an open file can lag;
the lock and the watch bound it (LP6-06).

| PS3.3 target | Outcome |
| --- | --- |
| Head and recipes | Converted with word and star steps and 0.4 pre/post hashes, replayed; a failed head refuses; a star expansion over the primitive ceiling is `PS1:resource_limit.persistence_size` under both raw-copy settings (LP6-12) |
| Checkpoints | Converted when their own root path replays and the labels match; otherwise recorded, kept in the raw copy. A checkpoint that fails on the `archive_replay` or `bundle_decoded` limit refuses the import even with the raw copy (`convert.rs`, the snapshot loop) |
| Protection | Converted to a protection set; any failure, live position locks included, refuses even with the raw copy |
| Preferences | Typed values converted. A saved `camera` and unknown workspace data, empty included (except the fields 0.4 itself creates empty), are recorded and need the raw copy; with `--no-raw-copy` such a session is refused, and the default keeps the raw copy (LP6-07) |
| Macro sets | `macro_library` and the experiment workspace's `personal_macros` become `c600-macro` records in one set. Each carries its own FP.17 block (author `own`, producer `import`, origin the digest of that macro's legacy recipe text; LP6-08). Its `effect_hash` and `support` rows are checked against the replayed effect; derivation and other claims stay unverified in metadata (LP6-14). One invalid macro records its section; a recipe over a limit refuses |
| Twist and command keys | Recorded, named per item, no guessed word; command keys check the alias table `en4-2026-11-05.3`'s identity first and a key it would resolve says so (section 3) |
| Filters | Recorded departure (section 3): every non-default filter (`rules`, `named_sets`, `filter_sequence`, `sequence_index`, the workspace's `saved_filters` and `filter`) is recorded under PS3.6 with the raw copy required; the built-in default rule converts as implicit. Test: `c600-migrate/tests/convert.rs` `lp6_14_non_default_filters_are_a_recorded_departure_that_needs_the_raw_copy`. |
| Raw copy, logs | Carried as the options say |

The converter pin (the producer identity) is derived from all converter sources and conversion inputs: `build.rs`,
`Cargo.toml`, every `.rs` under `c600-migrate/src`, the files they embed, and the source trees of `c600-kernel`,
`c600-session` and `c600-digest` (LP6-13; remaining inputs in section 4). The frozen reader `path_b_read` reads every
synthetic package headless on every platform (`HeadlessReaderTests`, LP6-16).

### 1.4 Packaging

`language_package.py build --target-dir --out` runs `cargo build --release --locked --offline` and writes a build
record. `check --record --target-dir` refuses a record unless it is complete (LP6-17): build identity (schema 1, a full
commit name, a clean checkout, rustc, cargo, the release profile, a target equal to the rustc host) and an output list
naming every product binary and product library and no output of any other crate, each present in the build directory with the
recorded size and SHA-256. The record's `commit` is informational: the inventory, lock, compiled-file and
member-source digests bind it to the checkout being checked (`d20185e2`). `tests/test_language_package.py` runs in CI's
fast tier (LP6-18); `tests/test_language_package_build.py`, the real release build and its `check --record`, runs in the
full tier (`0d9a2e93`; estimated 600 s on Windows, over the fast budget). On `6111fec8` the same build in the cloud
container (Linux, rustc 1.97.0, x86_64-unknown-linux-gnu) took 66 s from an empty target directory and wrote a record
of 35 output files that `check --record` accepted. On the final code head: `python -I tools/release/language_package.py build --target-dir <dir> --out <record>` then `check --record <record> --target-dir <dir>`, at `745ff917` (clean checkout, rustc 1.97.0, release, x86_64-unknown-linux-gnu): 2 min 03 s from an empty target directory, a record of 36 output files (3 product binaries and 33 product libraries: the 32 target builds plus a host build of `c600-digest` under `release/deps`, which `c600-migrate`'s build script links, added after `6111fec8`'s 35) with SHA-256 `08dcebd189f67bec66b720393b79b1491c3de7b0d6ff98ee673a4835171c26cb`, accepted (exit 0).

## 2. The acceptance and evidence record

| Acceptance item (plan section 2) | Tests | Result |
| --- | --- | --- |
| Import coverage and preservation | `c600-migrate` (sqlite, source, package, convert, publish, f19, cli, bin, lib), `c600-session`, `c600-platform`; `tests/test_path_b_import.py` (headless reader on every platform; the matrix on Windows) | 1737 passed, 0 failed on `745ff917` (below) |
| Packaging traceable | `tests/test_language_package.py`, `inventory --check`, `tests/test_language_scans.py`, the real build | On `745ff917`: `test_language_package` OK (1 skipped, the real build run separately), `inventory --check` OK, `test_language_scans` OK, `test_error_registry` OK, `test_ct_index` OK, `test_ci_headless` OK; the real build and `check --record` accepted (section 1.4) |
| Boundary policy as decided | `c600-check`, `c600-module`, `c600-run`, `c600-view`, `c600-command`, `c600-session`, `c600-library`, `c600-tools` | 1737 passed, 0 failed on `745ff917` (below) |
| Importer on Windows | `tests/test_path_b_import.py` matrix and the Windows-only Rust tests, in CI's windows-headless shards | Recorded in #467 with CI's result (below) |
| Product gates, CT-ONE-27 | Not LP6's (owner, 1 December 2026): stage 3 on K2's release candidate | Not run |
| D0 | Session E, `claude/lp6-d0` | Merges before the card (section 4) |
| Owner accepts the product | This packet | Pending |

Integration results before the final head (local, Linux): at `19f805ab`, 12 crates (check, module, library, tools,
runtime, run, command, migrate, session, platform, durable, view): 1661 passed, 0 failed; three doctest targets that
failed to build during a concurrent rebuild passed on rerun at `714f3b0f`; at `714f3b0f`, check, module and library:
331 passed, 0 failed. On the final code head `745ff917` (local, Linux; the Rust tree equals `5bbb7d2f`'s): 13 crates (check, module, run, runtime, session, tools, command, library, migrate, view, durable, platform, evidence): 1737 passed, 0 failed, doctests included; `test_path_b_import` read every emitted fixture package with the frozen reader. In `renderer/bridge` (its own lockfile, refreshed in `745ff917`): `c600-shell-editor` and `c600-shell-host` 74 passed, 0 failed, and `tests/test_render_ffi.py` (`cargo test --locked --offline --workspace` there) passed. CI's fast tier on the head that carries this packet is recorded in #467, not here, since the packet cannot cite a run of its own commit.

Evidence class: source and synthetic, headless. The Windows row: CI's windows-headless shards run on GitHub-hosted
Windows runners. They run `tests/test_language_rust.py` (`cargo test` over the workspace without the checker crate,
which includes c600-platform's `a_directory_barrier_flushes_an_existing_directory`, c600-session's
`a_fresh_nested_store_syncs_new_and_replaced_entries` and `c600-migrate/tests/cli.rs`'s watch tests) and the
`tests/test_path_b_import.py` matrix (the real Win32 lock, write guard, directory watch and publication calls on a CI
runner). This PR changes the CI script, so its runs select every check. They do not cover the owner's machine or power
loss, and they are not Windows/DirectX, input, long-session or performance evidence. Whether they ran and passed on the
final head: recorded in #467 with CI's result; if they did not, LP6-05 is compiled-only on Windows. Whether the owner wants a run on their
own machine is the owner's call on the card. `tests/native/NativeHostRegression.cs` is not LP6's and was not run.

CT states from `python tools/language/ct_index.py --phase LP6` (on `745ff917`: 13 IDs, 2 whole, 10 part,
1 missing):

| ID | State | Not run |
| --- | --- | --- |
| CT-PS3-01 | Part | The Windows lock, write guard and watch on a real 0.4 session folder |
| CT-PS3-02 | Part | Oracle cases O01 to O07 through path B; the Windows end-to-end comparison |
| CT-PS3-03 | Part | Restoring a published checkpoint into a live 1.0 session (Windows) |
| CT-PS3-04 | Whole | |
| CT-PS3-05 | Part | Twist-word replay and key-map conversion, recorded in milestone 1 (section 3) |
| CT-PS3-06 | Part | A 1.0 recheck of imported A or B states (no path yet); the driver's case (Windows) |
| CT-PS3-11 | Part | The buffered-write-loss crash on a path B package |
| CT-PS3-12 | Part | The product's import-to-live-session handoff, which K2 completes (LP6-15) |
| CT-ONE-27 | Missing | Human gate, stage 3 on K2's release candidate |
| CT-BND-16 | Part | The host's shipped-manifest scan in a solving session on K2's hosts |
| CT-BND-21 | Whole | |
| CT-EV5-07 | Part | Explanations without extending the theory book, a D0 check |
| CT-LB5-12 | Part | Inspection of the assembled package's contents, which needs K2's and stage 4's assembly (LP6-19) |

CT-BND-26 to 28 are indexed under LP2; B1 to B4 and LP6-09 added cases to them.

## 3. Readings and picks for the owner

Each has its recommended option first.

| Reading or pick | Recommended | Other options |
| --- | --- | --- |
| FP.38's `PickRecord.list`: BND.54 says it names "the entry or program that built the list, by digest"; FP.38 does not define the digest's subject and the frozen vector's `list` is an opaque fixture | Read it as `provenance::list_identity`: the SHA-256 of the FP.5 bytes of FP.17's producer object `{kind:program,module,entry}` | Leave the subject undefined until BND.55 closes; picks from non-fixed lists stay refused |
| The identity tower's 14 kernel rows in base tier version 1 (the mathematician's rulings; new policy identity). Row names are coarse: one name covers both puzzles and every level, and only `check` carries its index | (a) All 14, as built after Y5 | (b) all but `derive`; (c) none, so solving-profile programs that use typed kernel operations stay refused |
| Command and twist keys: a 0.4 twist key's word depends on the key set's captured slots and grip frames (DT-M1 K6); the frozen reference reader has no key-map family | Keep both recorded in 1.0's importer, named per item, no guessed word; a later format version adds `c600-key-map`/`c600-binding` and a later converter converts them | Amend the frozen format now |
| Filters (departure): 1.0 has no filter target that can hold 0.4's meaning (no textual filter language or evaluator; a 1.0 predicate is a FilterRef from a predicate-preparing row, only `structure.layer` so far, and the filter rows are marked redesign under DT-M1 C1) | Record every non-default filter under PS3.6 with the raw copy; the built-in default converts as implicit; PS3.3's versioned filter records come with a 1.0 filter-language contract or a FilterRef row that can express 0.4's atoms, and a later converter version converts the identical subset | Hold the freeze for a filter contract |
| LP6-10b: FP.17's block does not record an admitted-class use, because no frozen FP.4 record kind holds the class and policy identity BND.53 asks for | (c) Keep the use derived in `AssistanceSummary` (`summary_under`) and state the departure: the summary names the policy in force when it is computed; 1.0 ships only version 1 | (a) revise the format with a record kind for a declassifier use; (b) an LP6 reading inside FP.17 with the record unresolved |
| The camera under `--no-raw-copy`: 0.4 saves a camera whenever the solver moves or resets it, so most real sessions refuse without the raw copy | Keep (PS3.6); the default keeps the raw copy | Convert the camera as display data |
| `setups_for` and the `setups` row return words (setup paths for a target) and are readable by previewing tools; they list all paths in table order and rank none | Keep them `in`, under the owner's rule that setup search for a target the solver names is allowed (2 October 2026) | Make them static facts only |
| LP6-15: no product entry point opens a published import as a live session (journal, protection set restored) | (a) CT-PS3-12 stays part; K2's wiring lands the entry point with the F19 test through it | Build it in LP6 |
| Checkpoint assistance uses FP.17's generic imported block, citing the database image | Keep: the format defines no checkpoint-specific policy | Define one (a format change) |

## 4. Open issues

- **Lean L1 to L3** (the floor N_c ≥ |In_c − Out_c|, the repair list's facts, the base-tier entries resting on a
  proof): closed on 6 December 2026. The owner approved the install in session D, and L1 to L3 were built and proved
  there:
  - `lake build` succeeds with Lean 4.36.0 and Mathlib `fc4f59e5`;
  - there is no `sorry`, `admit`, `native_decide` or new axiom;
  - the 54 theorems rest only on `propext`, `Classical.choice` and `Quot.sound`.

  They merged in pull request 479. The four statement changes are form only and are listed in
  `research/lean/full600-theory/LP6/README.md`. Still open and not attempted:
  - the ranks 34 and 2 of the correction rows;
  - `stage_order`, `setups_for` and the setups row;
  - the trees entries;
  - `sign_q5`, `compare_q5` and `structure.compare`;
  - the link between the code's counts and the theory's rim sets.
- **D0** (shipped modules, principle records, errors, glossary, supported data and migration outcomes): session E,
  `claude/lp6-d0`, review-ready Sunday 22:00; it merges before the card and describes the final code.
- **Product gates and CT-ONE-27**: stage 3's full acceptance on K2's release candidate.
- **Host switch and K2 wiring.** c600-module's host approves and runs under version 1. Still to wire in K2:
  - the shipped fixed-list identities (no artifact yet, so a pick is admitted only through its producer block);
  - fork-lineage recording at fork time, and lineage keyed by source digest, not module name;
  - version 1 on the built-in tool hosts (c600-tools `process.rs` and `tool.rs`, c600-lx2 `session.rs`);
  - c600-tools' production `Reader` keeps no pick records and runs the interim policy (`Reader::admit_kept` calls
    `admit_preview`); K2 implements `pick_origin` there together with installing version 1;
  - nothing in production calls `Store::keep_pick`, and `summary_under` has only test callers; the summary's
    production caller and the journal round trip of an admitted preview are K2 work. All of these fail closed.
- **LP6-10b**: the admitted-class use is derived, not recorded (section 3).
- **LP6-15**: the import-to-live-session entry point (section 3).
- **LP6-13**: the converter pin does not yet cover `c600-session`'s own path dependencies or files the kernel and
  session crates embed (deferred minor).
- **Filters, command and twist keys**: converted by a later format and converter version (section 3).
- **Windows checks not run here**: `tests/native/NativeHostRegression.cs` (not LP6's); any run on the owner's machine,
  which is the owner's call on the card; and evidence for the directory barrier (LP6-05) and the source watch beyond
  CI's GitHub-hosted Windows shards, power loss included.
- **Minors kept open**: FsDisk does not re-sync folder entries if a crash interrupts their first creation; on Linux an
  fsync after an error can falsely succeed, so `settle` is not fully authoritative there; the K0/K1 catch-up read's
  seven packaging minors (section 5).
- **From the IR freeze card**: OV-5's implementation and CT-BND-26 to 28 (built here); BND.84's admission adapter; CT-LG3-06
  and CT-LG3-07, which wait for BND.37's class review and LQ2's joint setting. The IR read construct stays one node
  (no exact static rule exists), so the keyless-read refusals above stand.

## 5. The review record

Each Rust piece maps to the read of its revision. "No blocker or major" means the record states that and lists minors;
"no findings" means the record states none. Reads marked *5 Dec* were made on 5 December 2026 of the original
revision, checked against `a93cc455`, after the candidate's review found the gap (LP6-23); they are not reads made at
the time. Where a reader or revision is not recorded, the row says so.

| Piece | Revision read | Reader | Findings | Disposition |
| --- | --- | --- | --- | --- |
| L0 | `b4803ad7` | Sonnet, *5 Dec* | No blocker or major; 2 minors | Deferred |
| P2-10b | `65063828` | Sonnet, *5 Dec*; earlier only the mathematician's re-review of the principle record (`d56887d9`) | No blocker or major; 3 minors | Deferred; EV5.1 re-review pending |
| I0, I1, I3 | the pieces as committed; sha not recorded | Gemini | "Several"; severities not recorded | Fixed in `d58f0441` (W1F) |
| I2a | `895444d5` | Reader not named | 1 major, 6 minors | All fixed in `27fc8576` |
| I2b | `ec5be2b5` | Sonnet | 1 major, 2 minors | Major and 1 minor fixed in `b6b0fd86`; 1 deferred |
| I5, PX, W1F | `e214bd80`, `b441106c`, `d58f0441` | Reader not named, one read | Minors only, count not recorded | Fixed in `905e36fa` (W2F) |
| I6 | `18fa5d81` | Sonnet, *5 Dec* | No blocker or major; 3 minors | 2 fixed earlier (`f3285428`, `8bf887c8`); the panic exit fixed by Y1 (`5402b1a5`); 1 kept |
| I7 | `d6d3d938` | Sonnet | No blocker or major; 3 minors | Deferred |
| K0, K1 | `52a732de`, `799f5d33` | Sonnet, *5 Dec* | No blocker or major; 7 minors | 1 fixed by LP6-17 (clean record); 6 deferred |
| B0 | `dacc60c2` | Sonnet, *5 Dec* | No blocker or major; 1 boundary note | Section 3 (`setups_for`) |
| B1a | `2268996e` | Sonnet, *5 Dec* | 1 major (typed kernel reads escaped admission), 3 minors | Major = LP6-03, fixed by Y3 (`24882d23`); 2 minors fixed earlier; 1 kept with reason |
| B1b | `4afd2325` | Sonnet | No blocker or major; minors (4 listed in `4afd2325`, 6 in `e348584f`) | 2 fixed in `e348584f`, others deferred or noted |
| B2 | `1c066340` | Sonnet | No blocker or major; 4 minors | `6f987cbf`: 1 fixed in part, 1 no change, 1 sent to the line main (FP.38, section 3), 1 deferred |
| B3, B4 | `d16ef015`, `d605861b` | Sonnet, one read | 2 majors, 8 minors | Majors and minors 3 to 9 fixed in `982a0ae7`; 1 kept |
| W2F | `905e36fa` | Sonnet, *5 Dec* | No findings | — |
| W3F | `f3285428` | Sonnet | 1 major, 3 minors | Major fixed in `8bf887c8`; minors deferred |
| F19 | `012a11c9`, `a9488adb` | Sonnet | No blocker or major; 3 minors | Deferred |
| Merge of main (#465) | `673a828e` | Sonnet | No blocker or major; 1 minor | Deferred (doc wording) |
| Fix branches Y1 to Y4 | each branch | Sonnet, per branch | Y1: no blocker or major, then 2 majors in the panic follow-up (fixed `6e220b48`) and 1 in the `-shm` follow-up (fixed `4202b57e`); Y2: 2 majors (1 fixed `df4904ce`, the camera kept, section 3); Y3: none above minor; Y4: none above minor | Minors fixed or deferred in each branch |
| Integration | `39812a84` (with `6111fec8`, `0d9a2e93`, `19f805ab`, the remerges `9f64005c` and `0b60a2e6`) | Sonnet | No blocker; 1 major (Y3 step 2 not yet merged), 3 minors | The major closed by merging Y3's step 2 (`4ba50317`, in `7d38e032`); minor 2 fixed by Y3 (`c0ed1607`); minor 4 in `d20185e2`; the K2 minor in section 4 |
| Final integration read | `39812a84..7d38e032` (the merges of Y5 `c38f33e7` and Y3 round 2 `7d38e032`, with `d20185e2`) | Sonnet | No findings: the tower rows reach `admitted_rows`; no stale digest or count is pinned; Y3 and Y5 refuse the same rows; no hunk dropped | None needed |
| Final read of the candidate | `867bd89d` (code since `39812a84` and this packet) | Sonnet | No blocker or major; code minors A1 (run-time kernel rows ignored the state-independent set), A2 (the record-commit test), text minors B1 to B6, and the stale `renderer/bridge/Cargo.lock` found by the integrator's run | A1 and A2 fixed in `858944a8` (`a1_kernel_rows_honour_the_state_independent_rows_at_run_time`; `test_record_commit_is_informational_and_digests_bind`); B2 to B6 in `055afb57`; B1 here; the lock in `745ff917` |
| A1 | `858944a8` | Sonnet | No blocker or major; 1 minor (the test covers only the solving profile; no built-in `snapshot`/`digest` or interim `resolve` case) | Deferred |

Gaps that stay: the I0, I1 and I3 read names no revision and gives no severities; the I2a, I5, PX and W1F readers are
not named; the merges `ee08da77` and `6f37cc7f` have no recorded read; no whole-candidate read is recorded beyond the
candidate's review (section 6). Implementation: I0 to I3, I5, I6, K0, K1, PX, B1a, B1b, W1F to W3F and F19 were
Codex `gpt-6.2-sol` implement runs integrated by the line main; I2b, B2 to B4, the read fixes and the candidate
fixes were Claude.

## 6. The candidate's review

One review of the candidate at `ce1f4b03` with this packet's draft (gpt-6.2-astra, call `20261205T200452Z-91640158`,
read-only) reported 23 findings: 4 blockers, 17 majors, 2 minors. Fix branches Y1 (publish), Y2 (convert), Y3
(admission), Y4 (labels) and the line main fixed them on `claude/lp6-m1`.

| Finding | Severity | Disposition | Covered by |
| --- | --- | --- | --- |
| LP6-01 Unknown publication reported as success | Blocker | Fixed (`e7082568`; panic follow-up `5402b1a5`, `6e220b48`) | `publish.rs` `f17_a_readable_pointer_that_never_synced_stays_unknown_until_a_barrier_returns`; `cli.rs` `x1_a_panic_maps_to_unknown_during_publication_and_refused_before`, `x1_a_panic_before_publication_is_a_refusal_through_run`, `x3_a_panic_while_writing_the_report_removes_it` |
| LP6-02 Destination whose store entries overlap the source | Blocker | Fixed (`d8dfb88f`) | `cli.rs` `x2_a_destination_whose_store_entries_are_the_source_is_a_usage_error` |
| LP6-03 Version-1 admission drops typed kernel state reads | Blocker | Fixed (`24882d23`; keyless reads `29483ecf`, run-time `4ba50317`) | `c600-check/tests/policy.rs` `b1_typed_kernel_reads_are_judged_like_keyed_reads`, `b1_keyless_reads_of_engine_rows_are_judged_by_the_base_tier` |
| LP6-04 Production module host on interim admission | Blocker | Fixed (`ea8774ea`, `800692a9`); other hosts are K2 (section 4) | `c600-module/tests/ov5_host.rs`, 7 `lp6_04_*` tests |
| LP6-05 Windows parent-directory flush | Major | Fixed in code (`7656864d`); Windows run recorded in #467 | c600-platform `a_directory_barrier_flushes_an_existing_directory`; c600-session `a_fresh_nested_store_syncs_new_and_replaced_entries` (Windows) |
| LP6-06 Source `-shm` opened and hashed | Major | Fixed (`7d4e6169`, `5a0cd8bd`, `4202b57e`) | `source.rs` F4, `ct_ps3_01_a_changed_shm_refuses_without_being_opened`, `the_shm_name_matches_any_case_off_unix`; c600-platform `listed_metadata_matches_entry_metadata_for_a_closed_file` |
| LP6-07 No-raw imports drop recorded and unknown data | Major | Fixed (`5d97e6f7`) | `lp6_07_recorded_camera_and_unknown_empty_workspace_fields_need_the_raw_copy` |
| LP6-08 Per-macro author and recipe digest | Major | Fixed (`9aa54810`) | `lp6_08_path_b_macros_carry_their_own_author_class_and_recipe_origin` |
| LP6-09 Pick identity and origin | Major | Fixed (`69bb2a22`) | `conformance_bnd` `lp6_09_a_pick_resolves_its_list_through_the_producer_block`, `lp6_09_a_fixed_entry_needs_its_origin_and_a_fixed_object_set_does_not` |
| LP6-10 Admitted-class use in provenance and counts | Major | Summary side fixed (`30dd4255`); record side open as LP6-10b (sections 3, 4) | `assistance` `lp6_10_an_admitted_word_counts_the_admitted_class_declassifier` |
| LP6-11 Preview label in the shell result | Major | Fixed (`30dd4255`, picks `782d12ba`, `bbca0c86`) | `kn5_admission` `lp6_11_a_programs_preview_names_its_program_and_author_class` (4 cases) |
| LP6-12 Star expansion past the primitive ceiling | Major | Fixed (`9aa54810`) | `lp6_12_a_star_over_the_primitive_ceiling_refuses_the_import_under_both_raw_copy_settings` |
| LP6-13 Converter pin omits `convert/workspace.rs` | Major | Fixed (`de91800a`); remaining inputs a deferred minor (section 4) | bin `the_converter_pin_covers_every_converter_module_and_conversion_input` |
| LP6-14 Filters, twist keys, macro collateral vs PS3.3 | Major | Macro collateral fixed (`f7a193e8`); filters a recorded departure; twist keys recorded (section 3) | `lp6_14_a_false_collateral_claim_on_a_correct_recipe_is_not_converted`; `lp6_14_non_default_filters_are_a_recorded_departure_that_needs_the_raw_copy` |
| LP6-15 F19 builds the live session in test code | Major | Open, option (a): CT-PS3-12 part; K2 (`3a7a6355`) | CT index, section 2 |
| LP6-16 F3 expectation; headless frozen-reader run | Major | Fixed (`a93cc455`, `4c54e3b4`) | `tests/test_path_b_import.py` `HeadlessReaderTests` (16 packages) |
| LP6-17 Build-record checker accepts a record with no artifacts | Major | Fixed (`6111fec8`; commit informational, `d20185e2`) | `tests/test_language_package.py` refusal cases; `test_language_package_build.py` |
| LP6-18 Fast tier lacks the packaging check | Major | Fixed (`6111fec8`, `0d9a2e93`) | `tests/test_ci_headless.py`; the real build on `745ff917` (section 1.4) |
| LP6-19 CT-LB5-12 whole from an inventory-only test | Major | Fixed: marked part (`6111fec8`) | CT index |
| LP6-20 Milestone-1 evidence does not establish the freeze | Major | Text: results bound to `745ff917` (the code; the packet's own commit on top changes only this file); D0, Lean and the Windows row dispositioned (sections 2, 4) | This packet |
| LP6-21 Inventory count and migration access stale | Minor | Fixed (`6111fec8`) and text (section 1.1) | `inventory --check` |
| LP6-22 Outcome table omits user-visible codes | Minor | Fixed (`d8dfb88f`) and text (section 1.3) | `cli.rs` `x1_missing_assets_refuse_with_the_unknown_model_code` |
| LP6-23 Review record does not substantiate its claim | Major | Text and catch-up reads (section 5); one major found (= LP6-03) | Section 5 |
