# Module `jumble_word_checks` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-jumble-tool/src/jumble_word_checks.6cs`](../../../rust/c600-jumble-tool/src/jumble_word_checks.6cs)
- Source: `7d1ef631520372b348054f891db6d41834cb0c668ef4bfc9fbccdb8a5d769d8b`
- Closure: none: no supported identity is recorded for this module, so no manifest is computed
- Edition `6cs-draft-1`, IR `c600-ir-draft-1`, contract `lp1-exec-draft-1`
- Capabilities requested: []
- Principle record: none

## `export fn word_observations(w: MenuWord) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("replay")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `7d1ef631520372b348054f891db6d41834cb0c668ef4bfc9fbccdb8a5d769d8b` line 4, column 1 (bytes 63..1894)

## `export fn step_flag(w: MenuWord, unit: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("word_check")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `7d1ef631520372b348054f891db6d41834cb0c668ef4bfc9fbccdb8a5d769d8b` line 23, column 1 (bytes 1896..2803)

## `fn larger(a: Nat, b: Nat) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `7d1ef631520372b348054f891db6d41834cb0c668ef4bfc9fbccdb8a5d769d8b` line 33, column 1 (bytes 2805..2930)
