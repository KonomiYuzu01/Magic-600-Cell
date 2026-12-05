# Module `jumble_units` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-jumble-tool/src/jumble_units.6cs`](../../../rust/c600-jumble-tool/src/jumble_units.6cs)
- Source: `a2abfd63b8412ce402ecb99e57db1235e4c6cf3456ab96b2450e8cdd09f34a01`
- Closure: none: no supported identity is recorded for this module, so no manifest is computed
- Edition `6cs-draft-1`, IR `c600-ir-draft-1`, contract `lp1-exec-draft-1`
- Capabilities requested: []
- Principle record: none

## `export fn off_units() -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("units")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `a2abfd63b8412ce402ecb99e57db1235e4c6cf3456ab96b2450e8cdd09f34a01` line 4, column 1 (bytes 57..529)

## `export fn named_unit(pieces: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("units")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `a2abfd63b8412ce402ecb99e57db1235e4c6cf3456ab96b2450e8cdd09f34a01` line 9, column 1 (bytes 531..897)

## `export fn clean_step(w: MenuWord, unit: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("word_check")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `a2abfd63b8412ce402ecb99e57db1235e4c6cf3456ab96b2450e8cdd09f34a01` line 14, column 1 (bytes 899..2109)
