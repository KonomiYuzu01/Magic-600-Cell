# Language LP6 plan: product

Status: plan of 1 December 2026, written when ADR-D02 froze and LP6 started in parallel with the IR line's remainder
([owner, 28 November 2026](../../wiki/decisions/owner-decisions-2026-11-28.md), section 3). It records the
integrator's selections; section 12 will hold its exit record. It is no ADR, freezes nothing and edits no frozen text:
where a frozen clause and this plan meet awkwardly, section 9 records it.

Inputs: [partition](../../architecture/1.0/language/ecosystem-partition.md) row LP6 and section 13; chapter 12
section 8 (PHS.34 to PHS.37), section 14 (PHS.58) and section 15.7; chapter 05 section 10 (PS3.1 to PS3.9) and the
format packet's FP.24 to FP.29; chapter 07 (BND) with overlay [OV-5](language-overlays.md); chapter 03 LB5.1, LB5.18
and chapter 04 EV5.17; the [path B design](migration-exporter-proposal.md) with its
[probe results](migration-probe-results.md); the owner's decisions on [path B](../../wiki/decisions/owner-decisions-2026-10-02-migration.md),
[LQ2](../../wiki/decisions/owner-decisions-2026-11-26-lq2.md) and the [release order](../../wiki/decisions/owner-decisions-2026-11-26-release-order.md);
the [LP5 plan](language-lp5-plan.md), whose form this plan follows, and its section 8.

Evidence kinds: the importer, packaging and boundary-policy pieces produce source evidence, with Windows runs of the
actual lock, guard, watch and publication path where PHS.35 asks for them (the owner's machine, synthetic sessions
only). The product gates of PHS.35's second row are windows, performance and human evidence on the release
candidate. Nothing headless stands in for them.

## 1. What LP6 delivers

PHS.34's five products, with the clauses that define them, chapter 12 section 15.7's tests and the pieces of
section 5.

| Product | Clauses | Tests | Pieces |
| --- | --- | --- | --- |
| Path B importer: every PS3.3 target of a locked copy of a 0.4 session | PS3.1 to PS3.9; FP.24 to FP.29; BND.23; partition section 13 | CT-PS3-01 to CT-PS3-06, CT-PS3-11, CT-PS3-12 | I0 to I7 |
| Packaging: traceable product build, declared files and dependencies, recovery and edition compatibility | PHS.34, PHS.58; LB5.1; EV5.17; RTE.70 | CT-EV5-07, CT-LB5-12 | K0, K1 |
| Boundary policy as decided: policy table version 1 with the base tier | OV-5; BND.23, BND.27, BND.35, BND.53, BND.55, BND.57, BND.59, BND.61, BND.64, BND.67, BND.84, BND.85 | CT-BND-16, CT-BND-21; CT-BND-26 to CT-BND-28 change with it | B0 to B4 |
| Complete documentation: shipped modules, principle records, errors, glossary, supported data and migration outcomes | PHS.34; EV5; chapter 13's catalogue | none indexed; the docs checks of LP4 extend | D0 (milestone 2) |

Section 15.7 indexes 13 tests in LP6: 12 source and 1 human. Each counts as run only when its whole definition runs
(PHS.62). Beside them, the narrow Lean line starts with LP6 (owner, 26 November 2026), for the proofs the 1.0
product's correctness relies on. Its first item is external review finding P1-8, sort tracking and operator signatures
in the proof-obligation translator (piece L0). Its other items are the decision's three examples: the floor
N_c ≥ |In_c − Out_c| that LQ2's base tier uses (L1), the facts behind the repair list of 17 October 2026 (L2), and the
base-tier entries whose ruling rests on a proof (L3).

## 2. Acceptance (PHS.35)

LP6's acceptance is the owner's sign-off. These checks supply its inputs; none delegates it.

| Acceptance item | Pieces and tests | Check |
| --- | --- | --- |
| Import coverage and preservation ready for sign-off | I0 to I7; CT-PS3-01 to CT-PS3-06, CT-PS3-11, CT-PS3-12 | Synthetic 0.4 sessions made by the retained `session.py` run through the importer: recipe equality, every offered checkpoint path, protection, preferences, key conversions, source preservation and transactional recovery. Each package the importer writes is also read by the format packet's frozen reference reader (`path_b_read`). The fixture matrix runs headless with the platform double; the lock, guard, watch and publication path also run on Windows |
| Packaging traceable | K0, K1; CT-EV5-07, CT-LB5-12 | A build from a clean checkout with `--locked --offline` gives a build record whose declared files, digests, dependencies and editions a checker verifies; the inventory holds the research library and archive checkers and nothing from the theory book, proofs or stage research records |
| Boundary policy as decided | B0 to B4; CT-BND-16, CT-BND-21, CT-BND-26 to CT-BND-28 | Policy table version 1 is the shipped table and its digest is the policy identity; the base tier is an enumerated list, each entry with the mathematician's ruling; `own` and `forked_built_in` words reach a solving preview through the admitted-class declassifier, and `imported`, `unknown` and research words do not |
| Product gates ready for sign-off | Not an LP6 item (owner, 1 December 2026): the owner-machine gates and CT-ONE-27 run in stage 3's full acceptance on K2's release candidate | The unrelaxed renderer gate, charter E2 and the applicable E3, E4 and E7 and human checks on the matching release candidate; unrun or failed requirements stay visible |
| Owner accepts the product | All | The product inventory, the acceptance and evidence record, the joint policy and the open issues, after PHS.5's explanations; the owner's decision is recorded |

## 3. Starting point

- **Path B.** None of the importer exists in product code. What exists:
  - The 1.0 store's publication (FP.28) and migration record (FP.29) in `c600-session/src/persist/migrate.rs`, tested
    on the in-memory disk (`tests/persist_ps2.rs`); A/B certificate import (PS3.7) in `persist/legacy.rs`; the 0.4
    macro provenance block (BND.23) in `c600-run/src/provenance.rs`. `FsDisk::sync` makes directory entries durable
    on Unix only.
  - The Python probes P1 to P3 (`tools/migration_probes/`: read-only lock, write guard, directory watch, snapshot,
    locked byte copy, publication) with fixtures F4, F15, F18, F20 and F21, and the format packet's reference builder
    and reader (`path_b_package`, `path_b_read`) with fixtures F10 and F12. These are probes and references, not an
    importer.
  - No SQLite reader in Rust, and none may be added as a crate (RTE.70: every package is a workspace member or one of
    the four approved numeric crates).
  - The kernel (`c600-kernel`) replays 0.4 recipes, stars included, and passes O01 to O07 through its API (LP2).
- **The 0.4 database.** Three rowid tables: `meta` (`model`, `head`, `prefs`), `events` (the branch-preserving
  journal with recipe, `pre`, `post`, certificate and counts) and `snapshots` (named checkpoints: head, zlib-compressed
  int32 labels, hash, captured preferences). Macros, key bindings, filters, protection and the workspace sections live
  in the `prefs` JSON (`session.py`).
- **Packaging.** No 1.0 product package, inventory or build record exists. Library modules are compiled into the
  binaries (`c600-library`), and the workspace version is 0.0.0.
- **Boundary policy.** The interim reading is enforced (`c600-run/src/boundary.rs`, `c600-check` `Policy::interim`,
  `c600-view/src/provenance.rs`). There is no `PolicyTable`, `AssistanceSummary` or base tier, and the declassifier
  mechanism has only test placeholders. CT-BND-26 to CT-BND-28 assert today's refusals.
- **LQ2.** Settled on 26 November 2026, every recommended option; chapter 07's BND.74 records question 7 (the research
  profile, research library and archive checkers ship in 1.0) as answered on 6 November 2026. LP6 asks nothing more
  about it (section 9, reading B).

## 4. Integrator selections

1. **A new crate for path B, with no external crate.** `c600-migrate` holds the importer: the SQLite reader, the
   source stage, conversion, the package writer and reader, replay, publication and the report. It depends on
   `c600-digest`, `c600-kernel` (its DEFLATE reader and the engine), `c600-session` (records, the migration record,
   the publisher) and `c600-platform`. The kernel and the session store gain no edge upward, and nothing below the
   command layer depends on it. An edge outside this list goes to the integrator and follows PHS.52 before any code.
2. **The SQLite reader is written here and reads only the staged copy.** It reads the SQLite 3 file format and its
   WAL as SQLite's recovery would (valid frames up to the last commit frame, checksums and salts), for rowid tables
   only, which is all the 0.4 schema uses. It writes nothing, and anything outside that subset refuses by name. The
   source database is never opened as a database (PS3.1, FP.27): the source stage copies bytes, and the reader opens
   the copy.
3. **The source stage uses std where std suffices.** The read-only lock of `engine.lock` is `File::try_lock` on a
   handle opened for reading without create; the write guard opens `session.sqlite3` and `-wal` with read-only
   sharing for the copy; the snapshot reads metadata before the lock and digests under it. The directory watch is the
   one facility std lacks. It is a platform interface in `c600-platform` with a test double; its Windows
   implementation waits for the owner's answer (section 11). Real runs outside Windows refuse: 1.0 is Windows first,
   and PS3's Linux runs are source tests with the double.
4. **The package follows the frozen reference.** The writer and the reader follow `path_b_package` and `path_b_read`
   (FP.24 to FP.29). The Rust tests rebuild the golden packages byte for byte and give the mutation vectors' codes; the
   end-to-end driver reads every package the importer writes with the frozen Python reader as well.
5. **Replay never trusts stored labels.** Every offered path is replayed with `c600-kernel`, the oracle-matched engine
   (proposal section 7), and a package whose replay differs is refused.
6. **Publication and undo.** Publication goes through `c600-session`'s publisher (FP.28). The imported head is the
   1.0 session's root: no 0.4 event becomes a 1.0 undo step, and one 1.0 move undoes exactly to it, also after
   reopening (F19, CT-PS3-12).
7. **Synthetic sessions only.** The end-to-end driver (`tests/test_path_b_import.py`) makes 0.4 sessions with the
   retained `session.py` in fresh temporary folders in the engine environment, never in a personal session folder,
   and checks that the source folder's bytes and times are unchanged afterwards.
8. **Packaging is the language product's part.** LP6 builds the inventory, the build record and its checker for the
   language product (the Rust crates and the modules compiled into them). The shell, renderer, installer and release
   page are added by K2 and stage 4 to the same record form.
9. **Policy table version 1 is versioned data.** The table and the base-tier list are data files in `c600-check` whose
   digests are the policy identity. The interim table stays readable, so records that name it still read, but it is no
   longer the active policy once version 1 ships. The mathematician rules on every base-tier entry before the list is
   committed (BND.67).
10. **Reviews.** Every `rust/` change is on a critical path and gets one read by a fresh Claude subagent on a smaller
    model before its pull request merges, given the diff and the acceptance check. Codex reviews the line's finished
    candidate once, on `gpt-6.2-astra`, before the language-product freeze (milestone 2).
11. **One pull request per milestone**, kept apart as commits. Under the owner's split of 1 December 2026 the pieces
    are implemented by Codex Sol (`gpt-6.2-sol`) in implement runs from private clones of the line branch; Gemini
    takes reads and debugging; the line main plans, writes the packets, reviews and applies the patches, builds, runs
    the checks and integrates. A run's sandbox has no network and builds only outside its worktree, so the line main
    rebuilds every applied patch. The Lean items run in Claude Code as the 26 November decision says: an implement
    run has no prebuilt Mathlib, so it cannot check a proof.

## 5. Pieces

| Piece | What | Files | Tests |
| --- | --- | --- | --- |
| L0 | P1-8: sorts tracked through binders; `eq`, `le`, `lt` and every `sym` and `pred` argument and result checked against a signature set that states the prelude's declarations | `c600-evidence/src/obligation/mod.rs`, `obligation/signatures-draft-1.json` | `c600-evidence/tests/obligation.rs`; the format packet's vectors unchanged |
| L1 | Lean proof of the floor N_c ≥ \|In_c − Out_c\| as the base tier reads it | `research/lean/full600-theory/` | `lake build` with no `sorry` and standard axioms only |
| L2 | Lean proofs of the facts behind the repair list of 17 October 2026 | the same project | the same |
| L3 | Lean proofs for the base-tier entries whose ruling (B0) rests on a stated fact | the same project | the same |
| P2-10b | External review P2-10, part b (30 November 2026): `flatten` in the exact-completion module becomes linear | `c600-library/src/completion.6cs` | the completion tests; a cost test in `c600-tools/tests/exact_completion.rs` |
| I0 | SQLite and WAL reader over the staged copy | `c600-migrate/src/sqlite.rs`, small fixtures and their generator | reader tests, WAL-only commit, torn and bad-checksum frames, overflow pages |
| I1 | Source stage: discover, snapshot, read-only lock, guarded byte copy, verify; platform interface for the watch | `c600-migrate/src/source.rs`, `c600-platform` | CT-PS3-01 (F4, F15, F16, F18, F20, F21 with the double); Windows run of lock, guard and watch |
| I2 | Conversion of every PS3.3 target and the FP.29 migration record | `c600-migrate/src/convert/` | CT-PS3-04, CT-PS3-05, CT-PS3-06 |
| I3 | Package writer and reader (FP.24) | `c600-migrate/src/package.rs`, `zip.rs` | the `path_b_packages` vectors byte for byte and their refusal codes |
| I4 | Replay of the head and every offered checkpoint path | `c600-migrate/src/replay.rs` | CT-PS3-02, CT-PS3-03 (F10, F11) |
| I5 | Publication, recovery and the undo boundary | `c600-migrate/src/publish.rs`, `c600-session` | CT-PS3-11 (F17), CT-PS3-12 (F19) |
| I6 | Report and the importer's command-line front end | `c600-migrate/src/report.rs`, `src/bin/c600-import.rs` | report names every target's outcome |
| I7 | End-to-end driver on synthetic 0.4 sessions | `tests/test_path_b_import.py` | the whole matrix with the frozen reader |
| K0 | Language product inventory and build record | `tools/release/language_package.py`, its data | CT-EV5-07, CT-LB5-12 |
| K1 | Package checker: declared files, digests, dependencies, editions, exclusions | the same tool | its own tests, run in CI's fast tier |
| B0 | Base-tier list with the mathematician's rulings | `c600-check/policy/base-tier-v1.json` | every entry ruled; no research-tier entry (CT-BND-16) |
| B1 | `PolicyTable` version 1 and admission: the admitted-class declassifier, `display` for imported tools that read the state, static facts by kind | `c600-check`, `c600-run/src/boundary.rs`, `c600-view/src/provenance.rs` | CT-BND-26 to CT-BND-28 as changed |
| B2 | Classes: fork limits, a pick takes its list producer's class (BND.85) | `c600-run`, `c600-session/src/persist/pick.rs` | fork and pick cases |
| B3 | Labels and `AssistanceSummary` (BND.35) | `c600-command` | CT-BND-21 |
| B4 | The practice copy is a solving session; a completing preview is not excluded | `c600-command` | cases in CT-BND-26 to CT-BND-28 |
| D0 | Complete documentation | docs and `c600-docs` | milestone 2 |

## 6. The base tier

The base tier is what a solver's own tool may call in the solving profile (BS2). The integrator lists every shipped
function and read row an own tool can reach today, from `c600-library`'s exported entries and the host's read rows,
with what each reads and returns. Each candidate entry goes to the mathematician with BND.64's test: does it search,
minimise, rank or select over twists, words or caps? An entry that does is not in the base tier. An entry that reads a
state-dependent fact (N_c and its floor, a piece's domain or height) is in the tier but readable only by a run that
prepares no preview (OV-5's static facts). The ruling of each entry is stored with it, and the list's digest is part
of the policy identity. The owner sees the list at LP6's sign-off.

## 7. Order of work and milestones

```text
milestone 1:  plan -> L0
              I0 --> I2 --> I4 --> I5 --> I6 --> I7
              I1 ------------^       ^
              I3 --------------------|
              K0 -> K1
              B0 -> B1 -> B2 -> B3 -> B4
Lean:         L1, L2 after milestone 1's importer; L3 after B0's rulings (own pull request)
milestone 2:  IR freeze card -> D0 -> Astra review of the candidate -> language-product freeze -> LP6 exit
```

- **Milestone 1** (this pull request): the plan, L0, the importer, packaging and policy table version 1. The owner's
  order puts the importer, packaging and the OV-5 policy first (28 November 2026). I0, I1, I3 and K0 run first as
  parallel Codex Sol implement runs with disjoint files (selection 11), then I2, I4 to I6 and B1 to B4; the line main
  integrates. Runs start inside Codex's five-hour window; Codex credits are used only with the owner's yes.
- **Lean**: L1 and L2 follow milestone 1's importer, L3 follows B0's rulings, in a pull request of their own that
  lands by milestone 2; if it cannot, the top integrator hears so before milestone 2.
- **Milestone 2**: LP6's documents and the language-product freeze wait for the IR line's freeze card (owner,
  28 November 2026). The freeze then lets K2 wire the language product in (owner, 26 November 2026).
- **The line ends at milestone 2** (owner, 1 December 2026: "第3阶段不放在LP6，里程碑2之后语言线就结束"). LP6 and the
  language line exit at the language-product freeze, and section 12's exit record is written then. The product
  gates (the owner-machine gates and CT-ONE-27) run in stage 3's full acceptance on the release candidate that K2
  wires, outside LP6.

## 8. What stays open after milestone 1

- LP6's documents and the language-product freeze (milestone 2).
- CT-LG3-06 and CT-LG3-07, which wait for BND.37's class review (OV-5).
- Research conjectures, unsupported future editions and features outside the cut stay listed at exit, never passed
  (PHS.37).

## 9. Readings and contradictions for the integrator

No frozen text is edited.

- **Reading A (where LP6 exits).** PHS.35's product gates need the whole product, which K2 wires after LP6. This plan
  reads the language-product freeze (milestone 2) as LP6's delivery for K2's start (owner, 26 November 2026).
  Resolved by the owner on 1 December 2026: LP6 and the language line exit at milestone 2, and the product gates run
  in stage 3's full acceptance, outside LP6.
- **Reading B (LQ2's last sentence in PHS.58).** PHS.58 still calls the shipped exposure of the research profile an
  LQ2 question, while chapter 07's BND.74 records it as answered (owner, 6 November 2026: LQ1, LQ16, decision 9), and
  the owner's LQ2 decision of 26 November 2026 settled the rest. This plan reads the research profile as shipped and
  asks the owner nothing more on LQ2.
- **Contradiction candidate C1 (the watch and CT-RPI-01).** PS3.2 binds the importer to an uninterrupted, drained
  directory watch, which on Windows needs a system call std does not offer. CT-RPI-01's test requires every member to
  forbid unsafe code and no product source to declare `extern`, while CT-RPI-20 allows a Windows ABI in the platform
  layer only. The same conflict holds P1-7a (the runtime child's Job Object). Routed to the owner (section 11).
- **Reading C (the base tier's reviewer).** BND.67 asks for the mathematician's ruling on each entry; BND.63's entry
  reviews of built-in tools name no owner. The owner sees the list at sign-off, not entry by entry.

## 10. Estimates

Agent-days of model work, rough; owner hours apart. They bind nothing (PHS.1).

| Piece | Agent-days |
| --- | --- |
| L0 P1-8 | 0.3 |
| I0 SQLite and WAL reader | 1 |
| I1 source stage | 1 |
| I2 conversion | 2 |
| I3 package writer and reader | 1.5 |
| I4 to I6 replay, publication, report | 1.5 |
| I7 end-to-end driver | 1 |
| K0, K1 packaging | 1 |
| B0 to B4 policy table version 1 | 3 |
| D0 documents (milestone 2) | 2 |
| L1 to L3 narrow Lean line (L3 depends on B0's rulings) | 3 |
| Total | 17.3 |

With four pieces in parallel, milestone 1 is about five working days. Owner time: one answer in milestone 1
(section 11, a few minutes, answered); the language-product freeze at milestone 2.

## 11. Owner decisions

One question in milestone 1, put through the top integrator with the recommended option first:

- **The Windows directory watch for path B (contradiction candidate C1).** Recommended: `c600-platform`, the platform
  layer, may hold a small, listed set of Windows system calls behind a safe interface: the directory watch here, and
  P1-7a's Job Object if the integrator joins it; every other member keeps forbidding unsafe code, and CT-RPI-01's test
  exempts exactly those calls, as CT-RPI-20 already allows a Windows ABI there. Alternative: the Godot shell watches
  the folder with .NET's `FileSystemWatcher` and passes the result to the importer, which splits the importer across
  two languages and waits for K2's wiring.
- Answered by the owner on 1 December 2026 ("开例外"): the recommended option, with P1-7a joined. Only
  `c600-platform` may hold unsafe code and Windows calls, and only for the directory watch (handle open,
  `ReadDirectoryChangesW`, cancel, close) and the Job Object (create, set kill-on-close, assign the process, close);
  `tests/test_language_scans.py` enforces the exact call list with a planted control per kind.

## 12. Exit record

Written at LP6's exit.
