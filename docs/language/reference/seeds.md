# Module `seeds` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/seeds.6cs`](../../../rust/c600-library/src/seeds.6cs)
- Source: `e75798896b7112ab6d4ee9201e66f2440bf179d6e6c019efbf049cd451483a1a`
- Closure: `7aae1a51205e9cd01bc2213388f82db2bc177afacb824547efc2c79e9cd103d4`
- Edition `6cs-1`, IR `c600-ir-1`, contract `lp1-exec-1`
- Capabilities requested: []
- Supports: `{"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}`
- Principle record: [`docs/progress/1.0/principle-records/seeds.json`](../principles/seeds.md) (`b28ae476e67be581f56bfd7391a173b73bb26f86f75a85a8b4738b164a463395`)

## `export fn seed_report(orbit: Int, seed: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("effect")]
- Reads state: true
- Base tier (policy table 1): in; state-independent facts
- Declaration: `e75798896b7112ab6d4ee9201e66f2440bf179d6e6c019efbf049cd451483a1a` line 4, column 1 (bytes 44..1052)

## `export fn stage_order(seeds: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): in; no state facts
- Declaration: `e75798896b7112ab6d4ee9201e66f2440bf179d6e6c019efbf049cd451483a1a` line 10, column 1 (bytes 1054..1741)

## `fn row_of(rows: List, orbit: Int) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `e75798896b7112ab6d4ee9201e66f2440bf179d6e6c019efbf049cd451483a1a` line 21, column 1 (bytes 1743..2458)

## `fn other_orbits(rows: List, orbit: Int) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `e75798896b7112ab6d4ee9201e66f2440bf179d6e6c019efbf049cd451483a1a` line 32, column 1 (bytes 2460..2994)

## `fn in_degrees(seeds: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `e75798896b7112ab6d4ee9201e66f2440bf179d6e6c019efbf049cd451483a1a` line 43, column 1 (bytes 2996..3267)

## `fn predecessors(seeds: List, orbit: Int) -> Int`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `e75798896b7112ab6d4ee9201e66f2440bf179d6e6c019efbf049cd451483a1a` line 49, column 1 (bytes 3269..3759)

## `fn first_ready(degrees: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `e75798896b7112ab6d4ee9201e66f2440bf179d6e6c019efbf049cd451483a1a` line 59, column 1 (bytes 3761..4336)

## `fn released(seeds: List, degrees: List, at: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `e75798896b7112ab6d4ee9201e66f2440bf179d6e6c019efbf049cd451483a1a` line 71, column 1 (bytes 4338..4984)

## `fn unplaced(seeds: List, degrees: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `e75798896b7112ab6d4ee9201e66f2440bf179d6e6c019efbf049cd451483a1a` line 87, column 1 (bytes 4986..5509)

## `fn listed(orbits: List, orbit: Int) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `e75798896b7112ab6d4ee9201e66f2440bf179d6e6c019efbf049cd451483a1a` line 97, column 1 (bytes 5511..5854)
