# Module `jumble_heights` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-jumble-tool/src/jumble_heights.6cs`](../../../rust/c600-jumble-tool/src/jumble_heights.6cs)
- Source: `3279fc0487608917ef6580017f014fd02d8d09566505d28ba77bbe37551ad7e9`
- Closure: none: no supported identity is recorded for this module, so no manifest is computed
- Edition `6cs-1`, IR `c600-ir-1`, contract `lp1-exec-1`
- Capabilities requested: []
- Principle record: none

## `export fn height_facts() -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("height_counts"), Read("heights")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `3279fc0487608917ef6580017f014fd02d8d09566505d28ba77bbe37551ad7e9` line 4, column 1 (bytes 53..1799)

## `fn counted(holds: Bool, count: Nat) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `3279fc0487608917ef6580017f014fd02d8d09566505d28ba77bbe37551ad7e9` line 18, column 1 (bytes 1801..1929)

## `fn larger(a: Nat, b: Nat) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `3279fc0487608917ef6580017f014fd02d8d09566505d28ba77bbe37551ad7e9` line 25, column 1 (bytes 1931..2056)

## `fn above_two(height: Nat) -> Int`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `3279fc0487608917ef6580017f014fd02d8d09566505d28ba77bbe37551ad7e9` line 32, column 1 (bytes 2058..2223)
