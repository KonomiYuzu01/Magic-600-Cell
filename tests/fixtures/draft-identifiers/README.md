# Draft identifier fixtures

Original bytes written by the draft build (commit 0c99d137, before the syntax and IR freeze's rename commit), kept
unchanged. The freeze packet (`docs/progress/1.0/language-ir-freeze-packet.md`, section 1.4, FREEZE-18) gives the
refusal that the frozen build returns for each kind. The build itself does not read any draft identifier.

| File | Draft identifiers | Refusal | Test |
| --- | --- | --- | --- |
| `source.6cs` | edition `6cs-draft-1` | `LG1:syntax.edition_unsupported` | `rust/c600-syntax/tests/draft_identifiers.rs` |
| `manifest.json`, `lock.json` | edition `6cs-draft-1`, IR `c600-ir-draft-1`, contract `lp1-exec-draft-1` | `LG5:input.module_contract_mismatch`, before anything runs | `rust/c600-module/tests/draft_identifiers.rs` |
| `run-record.json` | seed algorithm `sha256-counter-draft-1` | `PS2:input.persistence_version` | `rust/c600-session/tests/draft_identifiers.rs` |

The lock resolves `manifest.json` and locates `source.6cs` at `src/root.6cs`. The run record was written by the
draft build's `ct_det_06` job, with a seed of 32 bytes of 7.
