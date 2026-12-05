# Module `jumble_crossing` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-jumble-tool/src/jumble_crossing.6cs`](../../../rust/c600-jumble-tool/src/jumble_crossing.6cs)
- Source: `9f355f092a1279caa48c4814a72039ef99d930bccf244bc59a62683dc4499769`
- Closure: none: no supported identity is recorded for this module, so no manifest is computed
- Edition `6cs-draft-1`, IR `c600-ir-draft-1`, contract `lp1-exec-draft-1`
- Capabilities requested: []
- Principle record: none

## `export fn jumble_off_facts() -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("label_checkpoint"), Read("nu"), Read("units")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `9f355f092a1279caa48c4814a72039ef99d930bccf244bc59a62683dc4499769` line 4, column 1 (bytes 60..648)

## `export fn jumble_on_facts() -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("journal")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `9f355f092a1279caa48c4814a72039ef99d930bccf244bc59a62683dc4499769` line 11, column 1 (bytes 650..1784)

## `fn page(s: Record, read: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `9f355f092a1279caa48c4814a72039ef99d930bccf244bc59a62683dc4499769` line 22, column 1 (bytes 1786..2945)

## `fn advance(w: Record, e: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `9f355f092a1279caa48c4814a72039ef99d930bccf244bc59a62683dc4499769` line 29, column 1 (bytes 2947..3401)

## `fn visit(w: Record, e: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `9f355f092a1279caa48c4814a72039ef99d930bccf244bc59a62683dc4499769` line 36, column 1 (bytes 3403..4580)

## `fn witness(solved: Bool) -> Text`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `9f355f092a1279caa48c4814a72039ef99d930bccf244bc59a62683dc4499769` line 45, column 1 (bytes 4582..4713)

## `fn pieces(units: List) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `9f355f092a1279caa48c4814a72039ef99d930bccf244bc59a62683dc4499769` line 52, column 1 (bytes 4715..5056)

## `fn nonzero(values: List) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `9f355f092a1279caa48c4814a72039ef99d930bccf244bc59a62683dc4499769` line 58, column 1 (bytes 5058..5460)
