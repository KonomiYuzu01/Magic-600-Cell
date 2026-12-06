# Module `jumble_nu` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-jumble-tool/src/jumble_nu.6cs`](../../../rust/c600-jumble-tool/src/jumble_nu.6cs)
- Source: `37d5df7ef73c586fb73ddc33b421d28536cf5fbb3947eb564e870218b0ca69db`
- Closure: none: no supported identity is recorded for this module, so no manifest is computed
- Edition `6cs-1`, IR `c600-ir-1`, contract `lp1-exec-1`
- Capabilities requested: []
- Principle record: none

## `export fn nu_facts() -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("nu")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `37d5df7ef73c586fb73ddc33b421d28536cf5fbb3947eb564e870218b0ca69db` line 4, column 1 (bytes 48..415)

## `export fn drafted_check(drafted: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("correction_set_check"), Read("nu")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `37d5df7ef73c586fb73ddc33b421d28536cf5fbb3947eb564e870218b0ca69db` line 10, column 1 (bytes 417..1184)

## `fn defined(values: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `37d5df7ef73c586fb73ddc33b421d28536cf5fbb3947eb564e870218b0ca69db` line 22, column 1 (bytes 1186..1279)

## `fn lifted(values: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `37d5df7ef73c586fb73ddc33b421d28536cf5fbb3947eb564e870218b0ca69db` line 26, column 1 (bytes 1281..1863)

## `fn difference(a: Record, b: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `37d5df7ef73c586fb73ddc33b421d28536cf5fbb3947eb564e870218b0ca69db` line 44, column 1 (bytes 1865..2450)

## `fn residues(v: Record) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `37d5df7ef73c586fb73ddc33b421d28536cf5fbb3947eb564e870218b0ca69db` line 56, column 1 (bytes 2452..2961)

## `fn nonzero(v: Record) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `37d5df7ef73c586fb73ddc33b421d28536cf5fbb3947eb564e870218b0ca69db` line 65, column 1 (bytes 2963..3423)
