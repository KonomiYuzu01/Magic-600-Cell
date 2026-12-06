# Module `jumble_word_checks` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-jumble-tool/src/jumble_word_checks.6cs`](../../../rust/c600-jumble-tool/src/jumble_word_checks.6cs)
- Source: `52feff619ed89f9b4fbe55574a61f92ba25d7d39ef6c0ac92703b40c90ec46d4`
- Closure: none: no supported identity is recorded for this module, so no manifest is computed
- Edition `6cs-1`, IR `c600-ir-1`, contract `lp1-exec-1`
- Capabilities requested: []
- Principle record: none

## `export fn word_observations(w: MenuWord) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("replay")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `52feff619ed89f9b4fbe55574a61f92ba25d7d39ef6c0ac92703b40c90ec46d4` line 4, column 1 (bytes 57..1888)

## `export fn step_flag(w: MenuWord, unit: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("word_check")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `52feff619ed89f9b4fbe55574a61f92ba25d7d39ef6c0ac92703b40c90ec46d4` line 23, column 1 (bytes 1890..2797)

## `fn larger(a: Nat, b: Nat) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `52feff619ed89f9b4fbe55574a61f92ba25d7d39ef6c0ac92703b40c90ec46d4` line 33, column 1 (bytes 2799..2924)
