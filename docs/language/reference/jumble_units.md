# Module `jumble_units` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-jumble-tool/src/jumble_units.6cs`](../../../rust/c600-jumble-tool/src/jumble_units.6cs)
- Source: `3b8ec6df89b1452b5fe61a776b81348ee8b2a7807b1c2556c14b21a531825ef0`
- Closure: none: no supported identity is recorded for this module, so no manifest is computed
- Edition `6cs-1`, IR `c600-ir-1`, contract `lp1-exec-1`
- Capabilities requested: []
- Principle record: none

## `export fn off_units() -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("units")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `3b8ec6df89b1452b5fe61a776b81348ee8b2a7807b1c2556c14b21a531825ef0` line 4, column 1 (bytes 51..523)

## `export fn named_unit(pieces: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("units")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `3b8ec6df89b1452b5fe61a776b81348ee8b2a7807b1c2556c14b21a531825ef0` line 9, column 1 (bytes 525..891)

## `export fn clean_step(w: MenuWord, unit: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("word_check")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `3b8ec6df89b1452b5fe61a776b81348ee8b2a7807b1c2556c14b21a531825ef0` line 14, column 1 (bytes 893..2103)
