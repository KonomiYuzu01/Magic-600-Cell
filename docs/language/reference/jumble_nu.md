# Module `jumble_nu` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-jumble-tool/src/jumble_nu.6cs`](../../../rust/c600-jumble-tool/src/jumble_nu.6cs)
- Source: `45dc0f93d80eafea0d7eba3466cea9789e61ba3198dec35016ee1ba7953ebf84`
- Closure: none: no supported identity is recorded for this module, so no manifest is computed
- Edition `6cs-draft-1`, IR `c600-ir-draft-1`, contract `lp1-exec-draft-1`
- Capabilities requested: []
- Principle record: none

## `export fn nu_facts() -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("nu")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `45dc0f93d80eafea0d7eba3466cea9789e61ba3198dec35016ee1ba7953ebf84` line 4, column 1 (bytes 54..421)

## `export fn drafted_check(drafted: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("correction_set_check"), Read("nu")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `45dc0f93d80eafea0d7eba3466cea9789e61ba3198dec35016ee1ba7953ebf84` line 10, column 1 (bytes 423..1190)

## `fn defined(values: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `45dc0f93d80eafea0d7eba3466cea9789e61ba3198dec35016ee1ba7953ebf84` line 22, column 1 (bytes 1192..1285)

## `fn lifted(values: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `45dc0f93d80eafea0d7eba3466cea9789e61ba3198dec35016ee1ba7953ebf84` line 26, column 1 (bytes 1287..1869)

## `fn difference(a: Record, b: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `45dc0f93d80eafea0d7eba3466cea9789e61ba3198dec35016ee1ba7953ebf84` line 44, column 1 (bytes 1871..2456)

## `fn residues(v: Record) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `45dc0f93d80eafea0d7eba3466cea9789e61ba3198dec35016ee1ba7953ebf84` line 56, column 1 (bytes 2458..2967)

## `fn nonzero(v: Record) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `45dc0f93d80eafea0d7eba3466cea9789e61ba3198dec35016ee1ba7953ebf84` line 65, column 1 (bytes 2969..3429)
