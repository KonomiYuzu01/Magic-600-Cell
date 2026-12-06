# Module `orbits` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/orbits.6cs`](../../../rust/c600-library/src/orbits.6cs)
- Source: `57cf50c1127d096c70897272f88c0f16ac3f1b63d29922f202643383ba5bfcb9`
- Closure: `b8d3ab5327d23ae436c0576101a6abdd0e814b390984a4a8255b4851bc7e0bb7`
- Edition `6cs-draft-1`, IR `c600-ir-draft-1`, contract `lp1-exec-draft-1`
- Capabilities requested: []
- Supports: `{"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}`
- Principle record: [`docs/progress/1.0/principle-records/orbits.json`](../principles/orbits.md) (`b7600869ae939ae17a0a2aa8e42484bd92f3daece3bb0a110cff19e88a4f06da`)

## `export fn orbit_catalogue(named: List) -> List`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("orbits")]
- Reads state: true
- Base tier (policy table 1): in; state-independent facts
- Declaration: `57cf50c1127d096c70897272f88c0f16ac3f1b63d29922f202643383ba5bfcb9` line 4, column 1 (bytes 51..258)

## `export fn orbit_progress(orbit: Int, positions: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): in; no state facts
- Declaration: `57cf50c1127d096c70897272f88c0f16ac3f1b63d29922f202643383ba5bfcb9` line 8, column 1 (bytes 260..2103)

## `export fn orbit_residuals(members: Record, buffer_a: Nat, buffer_b: Nat, positions: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): in; no state facts
- Declaration: `57cf50c1127d096c70897272f88c0f16ac3f1b63d29922f202643383ba5bfcb9` line 25, column 1 (bytes 2105..4339)

## `fn at_home(s: Record, at: Record, complete: Bool, buffer_a: Nat, buffer_b: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `57cf50c1127d096c70897272f88c0f16ac3f1b63d29922f202643383ba5bfcb9` line 43, column 1 (bytes 4341..5895)

## `fn away(s: Record, at: Record, complete: Bool, buffer_a: Nat, buffer_b: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `57cf50c1127d096c70897272f88c0f16ac3f1b63d29922f202643383ba5bfcb9` line 58, column 1 (bytes 5897..7575)

## `fn oriented(misoriented: List, piece: Nat, home: Bool) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `57cf50c1127d096c70897272f88c0f16ac3f1b63d29922f202643383ba5bfcb9` line 76, column 1 (bytes 7577..7763)
