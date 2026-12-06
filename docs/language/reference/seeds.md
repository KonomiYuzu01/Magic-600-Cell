# Module `seeds` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/seeds.6cs`](../../../rust/c600-library/src/seeds.6cs)
- Source: `c7cc7fd2ebb07fe63c517be838688fcbd827bf72385b2743dab627025d09341d`
- Closure: `99cde9efa5f80cf79f1119ed60b8772648934cda615c25e0408771d78f1083e4`
- Edition `6cs-draft-1`, IR `c600-ir-draft-1`, contract `lp1-exec-draft-1`
- Capabilities requested: []
- Supports: `{"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}`
- Principle record: [`docs/progress/1.0/principle-records/seeds.json`](../principles/seeds.md) (`5a1a18df4f65c357ffa72dcb7f163f4d93b950f86f70012f42e6a2bf58807d71`)

## `export fn seed_report(orbit: Int, seed: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("effect")]
- Reads state: true
- Base tier (policy table 1): in; state-independent facts
- Declaration: `c7cc7fd2ebb07fe63c517be838688fcbd827bf72385b2743dab627025d09341d` line 4, column 1 (bytes 50..1058)

## `export fn stage_order(seeds: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): in; no state facts
- Declaration: `c7cc7fd2ebb07fe63c517be838688fcbd827bf72385b2743dab627025d09341d` line 10, column 1 (bytes 1060..1747)

## `fn row_of(rows: List, orbit: Int) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `c7cc7fd2ebb07fe63c517be838688fcbd827bf72385b2743dab627025d09341d` line 21, column 1 (bytes 1749..2464)

## `fn other_orbits(rows: List, orbit: Int) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `c7cc7fd2ebb07fe63c517be838688fcbd827bf72385b2743dab627025d09341d` line 32, column 1 (bytes 2466..3000)

## `fn in_degrees(seeds: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `c7cc7fd2ebb07fe63c517be838688fcbd827bf72385b2743dab627025d09341d` line 43, column 1 (bytes 3002..3273)

## `fn predecessors(seeds: List, orbit: Int) -> Int`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `c7cc7fd2ebb07fe63c517be838688fcbd827bf72385b2743dab627025d09341d` line 49, column 1 (bytes 3275..3765)

## `fn first_ready(degrees: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `c7cc7fd2ebb07fe63c517be838688fcbd827bf72385b2743dab627025d09341d` line 59, column 1 (bytes 3767..4342)

## `fn released(seeds: List, degrees: List, at: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `c7cc7fd2ebb07fe63c517be838688fcbd827bf72385b2743dab627025d09341d` line 71, column 1 (bytes 4344..4990)

## `fn unplaced(seeds: List, degrees: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `c7cc7fd2ebb07fe63c517be838688fcbd827bf72385b2743dab627025d09341d` line 87, column 1 (bytes 4992..5515)

## `fn listed(orbits: List, orbit: Int) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `c7cc7fd2ebb07fe63c517be838688fcbd827bf72385b2743dab627025d09341d` line 97, column 1 (bytes 5517..5860)
