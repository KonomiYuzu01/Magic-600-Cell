---
id: owner-decisions-2026-12-06-ir-freeze
type: decision
status: verified
visibility: public
summary: Owner decisions of 6 December 2026 at the syntax and IR freeze - the syntax 6cs-1 (candidate A with the IR line's forms), the IR c600-ir-1 with the identity tower, the executor contract lp1-exec-1 and the counter sha256-counter-1 freeze as built under one PHS.52 amendment, and draft bytes are refused; H-08's amendment adds kernel_rows beside CM.18's reads; the read construct stays one node; the settle list freezes at its draft values; form 2 (LG2.21) is not in 1.0; four readings and four records are taken; the six new kernel row names are reserved words and recomputation after eviction is not charged by depth.
related: [owner-decisions-2026-11-26-release-order, owner-decisions-2026-11-30-sprint, owner-decisions-2026-11-22-lx-bars-freeze]
supersedes: []
claims:
  - {id: syntax-and-ir-frozen, evidence_kind: decision, checked_at: 2026-12-06}
  - {id: draft-identifiers-refused, evidence_kind: decision, checked_at: 2026-12-06}
  - {id: h08-kernel-rows, evidence_kind: decision, checked_at: 2026-12-06}
  - {id: read-construct-unsplit, evidence_kind: decision, checked_at: 2026-12-06}
  - {id: settle-list-as-built, evidence_kind: decision, checked_at: 2026-12-06}
  - {id: form-2-not-in-1-0, evidence_kind: decision, checked_at: 2026-12-06}
  - {id: readings-and-records, evidence_kind: decision, checked_at: 2026-12-06}
  - {id: reserved-row-names-and-no-depth-charge, evidence_kind: decision, checked_at: 2026-12-06}
---

# Owner decisions, 6 December 2026: the syntax and IR freeze

**How the decisions came about.** The IR line (pull request 465) built the constructs that reading 14 indexed with the
IR's freeze ([22 November 2026](owner-decisions-2026-11-22-lx-bars-freeze.md), item 8). One Codex round on GPT-6.2
Astra reviewed the freeze packet; its fixes merged as pull request 470 (`4208b26a`). The integrator put one card to the
owner, in Chinese, built from `docs/progress/1.0/language-ir-freeze-packet.md`. The owner replied in Chinese (translated): "I sign the IR freeze now." The card said that a signature takes every recommended option.

## Decisions

- **The syntax and the IR freeze** (syntax-and-ir-frozen), as one PHS.52 amendment to chapter 12:
  - the syntax `6cs-1`, which is candidate A (braces) with the line's forms: tower types, kernel rows, certificates and
    costs, sum type declarations, constructors and `match`, and rotation requests;
  - the IR `c600-ir-1` with the identity tower;
  - the executor contract `lp1-exec-1` and the counter seed `sha256-counter-1`.
  The renames landed in one commit after the signature (pull request 471, `cb3d9918`). They touch no file that the
  format packet pins, so FP.1's pins change only for the briefing's edit (below).
  `lp1-exec-region-draft-1` is withdrawn with form 2.
- **Draft bytes are refused** (draft-identifiers-refused):
  - a source with edition `6cs-draft-1` gets `LG1:syntax.edition_unsupported`;
  - a module lock naming `c600-ir-draft-1` or `lp1-exec-draft-1` gets `LG5:input.module_contract_mismatch` before
    anything runs;
  - a run record whose seed names `sha256-counter-draft-1` gets `PS2:input.persistence_version`.
  One kept fixture of each kind tests this. LP1's frozen texts keep the draft names as history; one documented
  constant ties the LP1 vectors' `lp1-exec-draft-1` to `lp1-exec-1`. No user data carries a draft name.
- **H-08's amendment** (h08-kernel-rows): `command-table.json` gains a second table, `kernel_rows`, beside CM.18's
  `reads`. It has the packet's section 1.6 row form and appendix A's nine rows and is written by
  `build_command_table.py` (pull request 472, `33256968`).
- **The read construct stays one node** (read-construct-unsplit). The packet proposed a split into an engine read and
  a workspace read, with no behaviour change, if a static rule could decide the path exactly. None does:
  - programs admitted apart share one store (FREEZE-01);
  - hosts preload records, and stores carry across runs (MR04, MR07, MR08);
  - a name the program writes can still miss.
  So a keyless `read_snapshot<T>("q")` looks in the run's workspace store first and asks the engine on a miss, and
  `read_snapshot<T>("q", x)` is always an engine read, as the card's fallback said.
- **The settle list freezes at its draft values** (settle-list-as-built): the packet's section 1.5 items, among them
  `trace-key/1` and `word-key/1` (LG2.18's choice stays open), a base-type mismatch reported before an exactness
  violation, the value store's cap of 64, the test-only tariff sets, the draft error codes and the editor's
  `@editable` directive.
- **Form 2 (LG2.21) is not in 1.0** (form-2-not-in-1-0): building it would take about 5 to 10 agent days. LG2.5's form
  1 stands alone, and the two CT IDs that depend on form 2 are decided by this record.
- **Readings and records** (readings-and-records):
  - CT-DET-28 does not apply while capability separation holds, since a run-time `flow_check` belongs to the
    alternative that LQ21 did not select;
  - CT-DET-12 does not apply, since DET.60 allows no concurrent child task;
  - CT-LG2-11 does not apply to programs, which have no execution binding;
  - under CT-LG2-16, `resolve` counts as a state read, as built.
  Recorded without a choice:
  - programs build no evidence-bearing value (`by_theorem` and `refuted` are built only by the host; programs build
    only `open` and `promised`);
  - 1.0 has no module signatures;
  - "refuse or record" is implemented as refuse;
  - the host caches no row answers.
  The three waiting CT IDs (CT-LG2-11, CT-DET-12, CT-DET-28) take their readings' states.
- **Picks** (reserved-row-names-and-no-depth-charge):
  - the six new kernel row names (`digest`, `derive`, `import`, `reachability`, `cost_value`, `resolve`) are reserved
    words, which no existing module uses;
  - recomputing a value after eviction is not charged by chain depth: KN7.8 stands, and the run limits and the safe
    stop bound it.

## What stays open

These do not hold the freeze; the packet's section 5 lists them:
- LP6's policy table OV-5;
- the screen tests on the owner's machine;
- RT2 and RT3;
- LG2.18's word-key contract;
- product code writing run records, and real process faults recorded in the session (K2's wiring, FREEZE-21);
- typed declarations for any future engine-provided store record (FREEZE-01);
- file reads and declassified reads checked against the declared type (K2 hardening);
- the review's deferred minors.

## Reviews

- Astra reviewed the line at `3a4518fb`: 20 findings, all fixed with regression tests. Three rounds of critical-path
  reads (Gemini, sharded Sonnet, two fresh Sonnet reads) left no blocker or major.
- Astra reviewed the freeze packet: 24 findings (3 blockers, 18 majors, 3 minors). Most were text that said more than
  the code; 10 concerned code, of which 8 were fixed with regression tests, FREEZE-16 gained a test only and FREEZE-21
  went to K2. An integration read of #470 found no blocker or major.
- The rename (pull request 471) had two fresh Claude Sonnet reads. The first read the rename; the second read its four
  later commits and checked the refreshed digests against the files they pin. Neither found a blocker or a major. One
  minor is deferred: three crate descriptions and one inventory reason still say "typed IR draft". H-08 (pull request
  472) had one fresh Sonnet read with no blocker or major. CI's fast tier passed on `3b9a8278` for the rename and on
  `3d78c355` for H-08.

## The rule-file pins

The briefing is an input of the format packet, so its pin is refreshed under FP.1:
- `docs/development-guide/AGENT_BRIEFING.md`, SHA-256
  `ef9d43307025d410b59ca636870b0e75a27fcbcc729f14acb8099ebb4d213c48` to
  `1a7f8636e412828b8a86bfc98261eadbcbcba93206ae934908c26685c34b47ca`;
- `input_commit`, `c397b964365221b1c7c17f19b8ff69036f861b6a` to `027635ca06e8936ba1c32156423664504e6469b2`, the last commit that edits it.

The packet cites none of the edited lines. The candidate files, `candidate_sha256` and every other pin are unchanged.
