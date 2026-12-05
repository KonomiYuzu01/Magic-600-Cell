# LP6 exit: the packet for the owner's language-product freeze card

Status: **draft for the owner's sign-off; nothing here is frozen until the owner signs.** LP6 builds the language
product's last parts (PHS.34): the path B importer, packaging and policy table version 1 under OV-5. Its plan is
[language-lp6-plan.md](language-lp6-plan.md); acceptance is the owner's sign-off (plan section 2, PHS.35). The
candidate is the head of milestone 1's pull request (#467, branch `claude/lp6-m1`, at `6f37cc7f` when this draft was
written). The top integrator puts one card to the owner with the IR line's freeze card
([language-ir-freeze-packet.md](language-ir-freeze-packet.md)). Milestone 2 adds D0's documents before the freeze.

## 1. What the owner accepts

### 1.1 The product inventory

`tools/release/language-inventory.json` (schema 1) is derived from the workspace by
`tools/release/language_package.py inventory`; `inventory --check` refuses a stale copy.

| Part | As built |
| --- | --- |
| Workspace members | 34: 32 product crates, 2 tool crates (`c600-lx2`, `c600-lx4`, LX measurement harnesses) |
| Product binaries | `c600-runtime`, `c600-import` (path B), `c600-archive-import` |
| Tool binaries | 11, each with its reason (oracle adapters, LP3 replays, LX-2 and LX-4 harnesses, the shader stager, the runtime's fault hook, and `c600-jumble-contacts` for the Look Lab samples) |
| Compiled-in files | 176, among them the 0.4 `core.py` and `session.py` and the format packet's README (the converter pin), the policy table and base tier, and the command and alias tables |
| Runtime files | 17 |
| Research archive checkers | 23 (the research library and archive checkers ship; the theory book, proofs and stage research records do not) |
| External crates | 4, RTE.70's pinned set: `autocfg` 1.5.1, `num-bigint` 0.5.1, `num-integer` 0.1.47, `num-traits` 0.2.19 |
| Editions | 27 record formats at version 1, each with read or read/write access, `C600-MIGRATE` read-only |

Model identity: the product carries the retained 600-cell-Full model and the jumbling puzzle's own identity unchanged.
LP6 adds no model identity; the importer refuses a 0.4 session whose model differs (section 1.3).

### 1.2 Policy table version 1 (OV-5)

| Item | As built |
| --- | --- |
| Table | `rust/c600-check/policy/table-v1.json`, SHA-256 `81f51f5d602ae791466f7724f53a4b10e08d2b80182c176abe23f7c32a14ca06`; form `capability_separation` |
| Policy identity | The table's SHA-256 (`PolicyTable::identity`); the table records the base tier's digest, which the loader checks |
| Admitted classes | `own`, `forked_built_in` |
| Declassifiers | setup search for a named target, repair pair, the solver's pick, admitted class |
| Base tier | `rust/c600-check/policy/base-tier-v1.json`, SHA-256 `d66a1a7117f2b7da997fbc845de60ebc9bf0d7ddaf559e2fb89ed69699c2d053`: 49 shipped functions and kernel rows, each stored with its definition, facts kind (22 none, 15 state-independent, 12 state-dependent), ruling, clauses, reason and Lean statement; 47 `in`, 2 `out` (`linalg.solve_f2`, `linalg.solve_f5`) under BND.64's test |
| Interim table | Still readable, so records that name it read; no longer the active policy |

B1 to B4 apply it: `own` and `forked_built_in` words reach a solving preview through the admitted-class
declassifier; `imported`, `unknown` and research words do not; a pick takes its list producer's class (BND.85); a
fork of a research-tier module is refused; `AssistanceSummary` labels a preview (BND.35); the practice copy is a
solving session and a completing preview is not excluded (B4).

### 1.3 The path B importer

`c600-import` stages a locked copy of a 0.4 session (PS3.1, PS3.2), converts it (PS3.3), writes and re-reads a
`C600-MIGRATE` package (FP.24 to FP.29), replays the head and every offered checkpoint with the kernel (PS3.5, PS3.8)
and publishes through the session store (FP.28, PS3.9). The imported head is the 1.0 session's root: no 0.4 event is
an undo step (F19, CT-PS3-12).

| PS3.3 target | Outcome |
| --- | --- |
| Head and recipes | Converted, word and star steps with 0.4 pre/post hashes, replayed; a failed head refuses |
| Checkpoints | Converted when their own root path replays and the labels match; otherwise recorded, kept in the raw copy |
| Protection | Converted to a protection set; any failure, live position locks included, refuses even with the raw copy |
| Preferences | Typed values converted; `camera` recorded; other values recorded with the raw copy |
| Macro sets | `macro_library` and the experiment workspace's `personal_macros` converted to `c600-macro` records in one set; one invalid macro records its section; a recipe over a limit refuses |
| Twist keys | Recorded: a 0.4 twist key's word depends on the key set's captured slots and grip frames (DT-M1 K6) |
| Command keys | Recorded; a key alias table `en4-2026-11-05.3` would resolve says so; the alias table's identity is checked first |
| Filters and other workspace sections | Recorded with the raw copy (no 1.0 reader of the 0.4 filter language; FP.15) |
| Raw copy, logs | Carried as the options say |

Every recorded outcome needs the raw copy; without it the import publishes nothing (PS3.6). Refusal codes:
`PS1:input.persistence_format`, `PS1:input.digest_mismatch`, `PS1:input.noncanonical_value`,
`PS1:resource_limit.persistence_size`, `PS1:resource_limit.word_expansion`, `PS2:input.persistence_version`,
`PS3:input.checkpoint_replay`, `PS3:input.source_preservation_unverified` and `PS3:busy.legacy_session_locked`.
Exit statuses: 0 published, 1 not published, 2 usage, 3 unknown outcome, 4 published with a failed report write.

### 1.4 Packaging

`language_package.py build --target-dir --out` runs `cargo build --release --locked --offline` and writes a build
record that names the clean state of the checkout, the declared files, their digests, dependencies and editions;
`check --record` verifies the inventory and a record (K0, K1). The check runs in CI's fast tier.

## 2. The acceptance and evidence record

| Acceptance item (plan section 2) | Tests | Result on the candidate |
| --- | --- | --- |
| Import coverage and preservation | `c600-migrate` tests (sqlite, source, package, convert, publish, f19, cli, bin, lib); `tests/test_path_b_import.py` | 153 passed, 0 failed (`b6b0fd86`); the driver's matrix runs on Windows only, on Linux it checks the refusal |
| Packaging traceable | `tests/test_language_package.py`, `inventory --check`, `tests/test_language_scans.py` | 12 OK; OK; 12 OK |
| Boundary policy as decided | `c600-check`, `c600-run`, `c600-view`, `c600-command`, `c600-session` tests | With `c600-migrate`: 1141 passed, 0 failed on `6f37cc7f` |
| Product gates | Not LP6's (owner, 1 December 2026): stage 3 on K2's release candidate | Not run |
| Owner accepts the product | This packet | Pending |

The integrator's run on `42d44f2f` (10 crates): 1038 passed, 0 failed. CI's fast tier on the final head goes in the
pull request.

Evidence class: source and synthetic, headless Linux only. Still to run on Windows: path B's read-only lock, write
guard, directory watch (`ReadDirectoryChangesW`) and the real publication runs of `tests/test_path_b_import.py`; the
runtime child's Job Object (P1-7a); `tests/native/NativeHostRegression.cs`. No Windows/DirectX, input, long-session or
performance claim is made.

CT states from `python tools/language/ct_index.py --phase LP6`, after the PHS.62 markers were added (`e2598692`): "LP6: 13
IDs: 4 whole, of which 0 by union; 8 part; 0 named only; 1 missing". A part marker names what does not run.

| ID | State | Marked on | Not run |
| --- | --- | --- | --- |
| CT-PS3-01 | Part | `c600-migrate/tests/source.rs` | The Windows lock, write guard and watch on a real 0.4 session folder |
| CT-PS3-02 | Part | `c600-migrate/tests/convert.rs` | Oracle cases O01 to O07 through path B; the Windows end-to-end comparison |
| CT-PS3-03 | Part | `c600-migrate/tests/package.rs` | Restoring a published checkpoint into a live 1.0 session (Windows) |
| CT-PS3-04 | Whole | `c600-migrate/tests/convert.rs` | |
| CT-PS3-05 | Part | `c600-migrate/tests/convert.rs` | Twist-word replay and key-map conversion; milestone 1 records them (section 3) |
| CT-PS3-06 | Part | `c600-migrate/tests/convert.rs` | A 1.0 recheck of imported certificates (no path yet); the driver's case (Windows) |
| CT-PS3-11 | Part | `c600-migrate/tests/publish.rs` | The buffered-write-loss crash on a path B package (it runs on the same publisher with a migrated word in `c600-session/tests/persist_ps2.rs`) |
| CT-PS3-12 | Whole | `c600-migrate/tests/f19.rs` | |
| CT-ONE-27 | Missing | | Human gate, stage 3 on K2's release candidate |
| CT-BND-16 | Part | `c600-library/tests/base_tier.rs` | The host's shipped-manifest scan, after the host switch |
| CT-BND-21 | Whole | `c600-command/tests/assistance.rs` | |
| CT-EV5-07 | Part | `tests/test_language_package.py` | "Explanations without extending the theory book", a D0 check |
| CT-LB5-12 | Whole | `tests/test_language_package.py` | Reads "the 1.0 package" as the language product's inventory and build record; K2 and stage 4 add the shell and installer to the same record form |

CT-BND-26 to 28 are indexed under LP2: 27 whole by union, 28 whole, 26 indexed elsewhere (the store rows and the pick
routes). B1 to B4 added cases to them.

## 3. Readings and picks for the owner

Each has its recommended option first.

| Reading | Recommended | Other option |
| --- | --- | --- |
| FP.38's `PickRecord.list`: BND.54 says it names "the entry or program that built the list, by digest". B2 compares it with the digest of the producer's output block that BND.85 keeps in `parts`. BND.55 [O] leaves open how a pick relates to its list's producer | Keep BND.54's plain reading (list = the producer's digest) and treat B2's block comparison as an interim check until BND.55 closes; interim, every pick from a non-fixed list is refused anyway | Adopt B2's reading as FP.38's meaning by a versioned reading |
| Command keys: the frozen reference reader (`path_b_read`) has no key-map family, so a package with a `c600-key-map` is refused | Keep command keys recorded in 1.0's importer; a later format version adds the family | Amend the frozen format to add `c600-key-map` and `c600-binding` to the reference reader's family now |
| DT-M1 gives no routing rule for shared 0.4 keys | Route a converted key by its target command's single routing context, when keys convert | Ask the solver to rebind each key |
| Checkpoint assistance uses FP.17's generic imported block with dependencies `not_recorded` | Keep: the format defines no checkpoint-specific policy | Define one (a format change) |

## 4. Open issues

- Lean L1 to L3 (the floor N_c ≥ |In_c − Out_c|, the repair list's facts, the base-tier entries resting on a proof):
  drafted, unbuilt until the owner decides on the elan install. No L1 to L3 commit is on the candidate.
- D0's documentation (shipped modules, principle records, errors, glossary, supported data and migration outcomes):
  milestone 2.
- The product gates and CT-ONE-27: stage 3's full acceptance on K2's release candidate.
- From the IR freeze card: OV-5's implementation and CT-BND-26 to 28 (built here); BND.84's admission adapter; the
  checker pass's diagnostics and the generic literal-match test; `run_with`'s typed tie; `exact_eq` parity.
- CT-LG3-06 and CT-LG3-07 wait for BND.37's class review and LQ2's joint setting.
- Host switch: wiring `admit_fork_under`, `fixed_for`/`fixed_under` and `fixed_lists` from the shipped manifest.
- `AssistanceSummary`'s wire form is a draft until K2's solve record freezes.
- The session journal does not record the publication it came from; `imported_head` does not replay (a
  self-consistent forged store passes; `publish` replays).

## 5. The review record

Every `rust/` piece had one read by a fresh model given the diff and the acceptance check.

| Piece | Reader | Findings | Disposition |
| --- | --- | --- | --- |
| I0, I1, I3 (W1F) | Gemini | Several | Fixed in `d58f0441`; those that did not hold are recorded there |
| I2a | Independent read | 1 major, 6 minor | Fixed in `27fc8576` |
| I5, W1F, PX (W2F) | Independent reads | Minors | Fixed in `905e36fa` |
| W3F (`f3285428`) | Sonnet | 1 major: `..` after a missing output component passed the inside-source check | Fixed in `8bf887c8`; 3 minors deferred |
| F19 (`012a11c9`, `a9488adb`) | Sonnet | None | 3 minors deferred (above) |
| I7 (`d6d3d938`) | Sonnet | None | 3 minors deferred (target dir, scrubbing, cleanup order) |
| I2b (`ec5be2b5`) | Sonnet | 1 major: a limit refusal on a macro recipe was swallowed | Fixed in `b6b0fd86`; 1 minor fixed, 1 deferred |
| B1b (`4afd2325`) | Sonnet | None | Minors 1 and 2 fixed in `e348584f`; others deferred |
| B2 (`1c066340`) | Sonnet | None | Fork check takes the lineage (`6f987cbf`); FP.38 reading raised (section 3) |
| B3, B4 (`d16ef015`, `d605861b`) | Sonnet | 2 majors | Both fixed in `982a0ae7`; minors 3 to 9 fixed, 10 kept |

Implementation: I0 to I3, I5, I6, K0, K1, PX, B1a, B1b, W1F to W3F and F19 were Codex `gpt-6.2-sol` implement runs
integrated by the line main; I2b, B2 to B4 and the later read fixes were Claude. The candidate gets one `gpt-6.2-astra` review with this packet before the
freeze.
