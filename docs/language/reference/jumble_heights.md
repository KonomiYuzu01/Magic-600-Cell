# Module `jumble_heights` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-jumble-tool/src/jumble_heights.6cs`](../../../rust/c600-jumble-tool/src/jumble_heights.6cs)
- Source: `132ee9c098036192d19e4ea0d2e6ae5d63d108d8d28eb496257cd5681b359809`
- Closure: none: no supported identity is recorded for this module, so no manifest is computed
- Edition `6cs-draft-1`, IR `c600-ir-draft-1`, contract `lp1-exec-draft-1`
- Capabilities requested: []
- Principle record: none

## `export fn height_facts() -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("height_counts"), Read("heights")]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `132ee9c098036192d19e4ea0d2e6ae5d63d108d8d28eb496257cd5681b359809` line 4, column 1 (bytes 59..1805)

## `fn counted(holds: Bool, count: Nat) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `132ee9c098036192d19e4ea0d2e6ae5d63d108d8d28eb496257cd5681b359809` line 18, column 1 (bytes 1807..1935)

## `fn larger(a: Nat, b: Nat) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `132ee9c098036192d19e4ea0d2e6ae5d63d108d8d28eb496257cd5681b359809` line 25, column 1 (bytes 1937..2062)

## `fn above_two(height: Nat) -> Int`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `132ee9c098036192d19e4ea0d2e6ae5d63d108d8d28eb496257cd5681b359809` line 32, column 1 (bytes 2064..2229)
