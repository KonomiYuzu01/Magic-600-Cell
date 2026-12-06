# Module `jumble_crossing` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-jumble-tool/src/jumble_crossing.6cs`](../../../rust/c600-jumble-tool/src/jumble_crossing.6cs)
- Source: `c2c31fa493ae6c677dfa24f598c7f5c7fb6818731c2cb07a7f40f0a26870c63b`
- Closure: none: no supported identity is recorded for this module, so no manifest is computed
- Edition `6cs-1`, IR `c600-ir-1`, contract `lp1-exec-1`
- Capabilities requested: []
- Principle record: none

## `export fn jumble_off_facts() -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("label_checkpoint"), Read("nu"), Read("units")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `c2c31fa493ae6c677dfa24f598c7f5c7fb6818731c2cb07a7f40f0a26870c63b` line 4, column 1 (bytes 54..642)

## `export fn jumble_on_facts() -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("journal")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `c2c31fa493ae6c677dfa24f598c7f5c7fb6818731c2cb07a7f40f0a26870c63b` line 11, column 1 (bytes 644..1778)

## `fn page(s: Record, read: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `c2c31fa493ae6c677dfa24f598c7f5c7fb6818731c2cb07a7f40f0a26870c63b` line 22, column 1 (bytes 1780..2939)

## `fn advance(w: Record, e: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `c2c31fa493ae6c677dfa24f598c7f5c7fb6818731c2cb07a7f40f0a26870c63b` line 29, column 1 (bytes 2941..3395)

## `fn visit(w: Record, e: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `c2c31fa493ae6c677dfa24f598c7f5c7fb6818731c2cb07a7f40f0a26870c63b` line 36, column 1 (bytes 3397..4574)

## `fn witness(solved: Bool) -> Text`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `c2c31fa493ae6c677dfa24f598c7f5c7fb6818731c2cb07a7f40f0a26870c63b` line 45, column 1 (bytes 4576..4707)

## `fn pieces(units: List) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `c2c31fa493ae6c677dfa24f598c7f5c7fb6818731c2cb07a7f40f0a26870c63b` line 52, column 1 (bytes 4709..5050)

## `fn nonzero(values: List) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `c2c31fa493ae6c677dfa24f598c7f5c7fb6818731c2cb07a7f40f0a26870c63b` line 58, column 1 (bytes 5052..5454)
