---
id: owner-decisions-2026-12-06-lp6-freeze
type: decision
status: verified
visibility: public
summary: Owner decisions of 6 December 2026 at LP6's exit and the language product freeze - the product inventory, policy table version 1 (overlay OV-5), the path B importer and the packaging freeze as the card's candidate (main at 8215ffa8) with the IR freeze's renames; the identity tower's fourteen kernel rows join the base tier; Lean's L1 to L3 are built in a cloud session; nine readings are taken, among them the filter departure and LP6-10b's departure from BND.53.
related: [owner-decisions-2026-11-26-release-order, owner-decisions-2026-11-30-sprint, owner-decisions-2026-11-26-lq2, owner-decisions-2026-12-06-ir-freeze]
supersedes: []
claims:
  - {id: language-product-frozen, evidence_kind: decision, checked_at: 2026-12-06}
  - {id: policy-table-v1, evidence_kind: decision, checked_at: 2026-12-06}
  - {id: tower-rows-in-base-tier, evidence_kind: decision, checked_at: 2026-12-06}
  - {id: lean-l1-l3, evidence_kind: decision, checked_at: 2026-12-06}
  - {id: lp6-readings, evidence_kind: decision, checked_at: 2026-12-06}
---

# Owner decisions, 6 December 2026: LP6's exit and the language product freeze

**How the decisions came about.** LP6 implemented LQ2's option set BS2, with policy table version 1 as overlay OV-5
([26 November 2026](owner-decisions-2026-11-26-lq2.md)), together with the path B importer and the packaging. One Codex
round on GPT-6.2 Astra reviewed the candidate at `ce1f4b03`. It found 23 items (4 blockers, 17 majors, 2 minors), all
adopted. Five fresh sessions and the LP6 line fixed them; each code fix had a regression test and a fresh Sonnet read,
and two integration reads followed. Pull request 467 merged as `b99856a2`, and the D0 documents as pull request 473
(`8215ffa8`). The integrator put one card to the owner, in Chinese, built from `docs/progress/1.0/language-lp6-exit-packet.md`. The
integrator then listed every open question in one message, LP6's first; the owner replied in Chinese (translated): "All
as recommended." The card said that a signature takes every recommended option.

## Decisions

- **The language product freezes** (language-product-frozen) as the card's candidate, main at `8215ffa8`, with the IR
  freeze's renames (pull request 471, `cb3d9918`):
  - the product inventory `tools/release/language-inventory.json` (schema 1): 34 crates, three product binaries
    (`c600-runtime`, `c600-import`, `c600-archive-import`), 27 record formats at version 1, and the four external
    crates RTE.70 pins. LP6 adds no model identity;
  - the path B importer `c600-import`. It copies the 0.4 database under the session lock, never changes the original
    directory and never opens the `-shm` file. It validates the complete input before it writes and publishes in one
    transaction. The frozen reference reader reads back every package it writes. A "recorded" outcome requires the raw
    copy, or nothing is published. Exit codes run from 0 to 4;
  - the packaging: build records and `check --record`. The fast tier runs the packaging checks, and the full tier runs
    the real release build.
- **Policy table version 1** (policy-table-v1), overlay OV-5. After the IR freeze's renames (pull request 471),
  `table-v1.json` has SHA-256 `f61457a29f54f4e23bacc70b1d2bc1bf915596ec1fa97b0d93331ef1ed1b8866` (the policy identity),
  and `base-tier-v1.json` has `80cafbe0b0c34c2522c04dce55d9353ff487bdcdde80fd7644fba8e78cba35ef`. The renames changed only the IR identifiers and line pointers in the base
  tier's entries; the candidate the card described had `1f79f6e5` and `1d468a23`.
  - The admitted classes are `own` and `forked_built_in`.
  - The base tier has 63 entries: 61 in, and 2 out (`linalg.solve_f2`, `linalg.solve_f5`).
  - A solver's own tools reach the base tier only. No path takes `imported`, `unknown` or research-class words to a
    solving preview.
  - A pick follows the class of the list's producer, and a fork of a research-tier module is refused.
  - The program never chooses or outputs a solving macro by itself.
- **The identity tower's kernel rows** (tower-rows-in-base-tier): all fourteen join the base tier, as built: `snapshot`,
  `project`, `digest`, `compare`, `derive`, `import`, `reachability`, the six `check` targets and `resolve`. The
  mathematician drafted a ruling for each: none searches, ranks or selects. Twelve depend on state and are read only in
  runs that prepare no preview; `import` and `resolve` do not depend on state. The row names are coarse: one name covers
  both puzzles and every tier, and only `check` carries a target index.
- **Lean's L1 to L3** (lean-l1-l3): elan and Lean v4.36.0 are installed in a cloud session only, L1 to L3 (the bound
  N_c >= |In_c - Out_c|, the repair list's properties and the base-tier entries that rest on proofs) are built there,
  and they land in their own pull request. elan is not on the allowlist; the owner approved it for this use. The freeze does not wait for them. The base tier's rulings rest
  on the mathematician's written grounds.
- **Readings** (lp6-readings), taken as recommended:
  1. FP.38's `PickRecord.list` is the SHA-256 of the FP.5 bytes of the producer object `{kind:program,module,entry}`.
  2. The 1.0 importer records command and twist keys item by item and guesses no word. A later format version converts
     them once it adds `c600-key-map` and `c600-binding`.
  3. Filters (a departure): 1.0 has no filter target that can carry 0.4's meaning. A non-default filter is recorded
     under PS3.6 and requires the raw copy; the built-in defaults convert implicitly.
  4. LP6-10b (a departure from BND.53): the use of admitted classes is derived in `AssistanceSummary` and not recorded
     separately. 1.0 carries version 1 only.
  5. With `--no-raw-copy`, a session that stored a camera is refused; by default the raw copy is kept.
  6. `setups_for` and the setups rows stay in. They list every path in table order without ranking, under the rule of
     2 October 2026 that setup search for a target the solver names is allowed.
  7. LP6-15: CT-PS3-12 stays in part. The entry that opens an import as a live session comes with K2's wiring.
  8. The checkpoint aid uses FP.17's generic import block.
  9. Windows evidence: the importer's Windows lock, write protection, directory watch and publishing calls ran on CI's
     GitHub Windows runners (CI's full mode on `ceb9d4de`: `test_language_rust.py`, including c600-migrate's directory-watch tests and its creation-time check, and `test_path_b_import.py`'s Windows matrix, with the real release build and `check --record` on Windows). This is source and build evidence, not Windows/DirectX evidence. The card's default, no run on the owner's machine, is taken.

## What stays open

These do not hold the freeze; the packet's section 4 lists them:
- K2's wiring, every part of which refuses on failure:
  - c600-tools' production Reader still runs the interim policy and must implement `pick_origin`;
  - no production code calls `keep_pick` yet, and `summary_under` has no production caller;
  - the artefact of a fixed list, lineage recorded at a fork (by source digest), and version 1 installed in the
    c600-tools and c600-lx2 hosts;
  - the entry from an import to a live session.
- The product gates and CT-ONE-27: stage 3.
- Filters, command keys and twist keys: converted by later format versions.
- LP6-13: the converter pin does not yet cover `c600-session`'s own path dependencies.
- FsDisk does not resync when a crash interrupts the first creation of a directory entry, and on Linux an fsync after
  an error may falsely succeed.
- The class review of BND.37, including CT-LG3-06 and 07.

## Reviews

- Astra reviewed `ce1f4b03`: 23 findings (4 blockers, 17 majors, 2 minors), all adopted and fixed with regression
  tests, each code fix read once by a fresh Sonnet subagent with no blocker or major left.
- Two integration reads by fresh Sonnet subagents: the first, of `39812a84`, found no blocker; the second, of `867bd89d`, found only minors, all fixed: the run-time kernel-row check now follows the static rule, with a test that fails on the old code and one more read; a test of the record commit; and the packet's text. CI on Windows then found two more, both fixed: `c600-import` reported a parent component in an output path differently on Windows (`9226efa2`, read once), and one wiki claim's digest went stale when code moved.
- Checks: on Linux, the LP6 line ran 13 crates on `745ff917` (1,737 passed, 0 failed); the integrator ran 28 crates on `867bd89d` (2,480 passed) and c600-run with its 14 dependents on `745ff917` (1,648 passed); the bridge passed 74 and every Python check passed; the real release build wrote 36 outputs and `check --record` accepted them; CI: every check on the final head `ceb9d4de`, since the pull request changed CI's scripts: five Windows shards (101 of 101, with the whole Rust workspace and the path B matrix on Windows), the Linux workspace, J1 and LookLab.

## The rule-file pins

The briefing is an input of the format packet, so its pin is refreshed under FP.1:
- `docs/development-guide/AGENT_BRIEFING.md`, SHA-256
  `1a7f8636e412828b8a86bfc98261eadbcbcba93206ae934908c26685c34b47ca` to
  `b86516040793fe1d95a5e211a0820198f7d59cf1fed1975735b8b1c1f6cbc30b`;
- `input_commit`, `027635ca06e8936ba1c32156423664504e6469b2` to `fb92210a43db60b5a9b4cbff9fed88b0a46a1e96`, the last commit that edits it.

The packet cites none of the edited lines. The candidate files, `candidate_sha256` and every other pin are unchanged.
