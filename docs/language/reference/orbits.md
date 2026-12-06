# Module `orbits` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/orbits.6cs`](../../../rust/c600-library/src/orbits.6cs)
- Source: `922a10eb20f33c229ae72533edeef7131992c1ae592e4004a685f495899d799a`
- Closure: `39b65f3c4efbc933c6de3796399987c9e5911a19ce5edc6de544f2a2e7b2bf32`
- Edition `6cs-1`, IR `c600-ir-1`, contract `lp1-exec-1`
- Capabilities requested: []
- Supports: `{"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}`
- Principle record: [`docs/progress/1.0/principle-records/orbits.json`](../principles/orbits.md) (`8b2c3d1795f8209dc7d96955b96011d33da87a97a070ddfc27077550812bde53`)

## `export fn orbit_catalogue(named: List) -> List`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("orbits")]
- Reads state: true
- Base tier (policy table 1): in; state-independent facts
- Declaration: `922a10eb20f33c229ae72533edeef7131992c1ae592e4004a685f495899d799a` line 4, column 1 (bytes 45..252)

## `export fn orbit_progress(orbit: Int, positions: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): in; no state facts
- Declaration: `922a10eb20f33c229ae72533edeef7131992c1ae592e4004a685f495899d799a` line 8, column 1 (bytes 254..2097)

## `export fn orbit_residuals(members: Record, buffer_a: Nat, buffer_b: Nat, positions: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): in; no state facts
- Declaration: `922a10eb20f33c229ae72533edeef7131992c1ae592e4004a685f495899d799a` line 25, column 1 (bytes 2099..4333)

## `fn at_home(s: Record, at: Record, complete: Bool, buffer_a: Nat, buffer_b: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `922a10eb20f33c229ae72533edeef7131992c1ae592e4004a685f495899d799a` line 43, column 1 (bytes 4335..5889)

## `fn away(s: Record, at: Record, complete: Bool, buffer_a: Nat, buffer_b: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `922a10eb20f33c229ae72533edeef7131992c1ae592e4004a685f495899d799a` line 58, column 1 (bytes 5891..7569)

## `fn oriented(misoriented: List, piece: Nat, home: Bool) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `922a10eb20f33c229ae72533edeef7131992c1ae592e4004a685f495899d799a` line 76, column 1 (bytes 7571..7757)
