# Module `linalg` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/linalg.6cs`](../../../rust/c600-library/src/linalg.6cs)
- Source: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074`
- Closure: `1139d716560b3c3de6c36a074809f4aa3046835b16ee7db3fc72157ac71db7de`
- Edition `6cs-draft-1`, IR `c600-ir-draft-1`, contract `lp1-exec-draft-1`
- Capabilities requested: []
- Supports: `{"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}`
- Principle record: [`docs/progress/1.0/principle-records/linalg.json`](../principles/linalg.md) (`f2c7522d9e622d86ba630eaceb082ffe5ef810a516a09daea3c59af4183e56b7`)

## `export fn rank_f2(rows: List) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): in; no state facts
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 4, column 1 (bytes 51..174)

## `export fn solve_f2(rows: List, rhs: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): out; no state facts
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 8, column 1 (bytes 176..712)

## `export fn rank_f5(rows: List) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): in; no state facts
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 19, column 1 (bytes 714..837)

## `export fn solve_f5(rows: List, rhs: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): out; no state facts
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 23, column 1 (bytes 839..1375)

## `fn width(rows: List) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 34, column 1 (bytes 1377..1538)

## `fn augmented(rows: List, rhs: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 41, column 1 (bytes 1540..1825)

## `fn pivot_at(pivots: List, column: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 48, column 1 (bytes 1827..2382)

## `fn field_rows_f2(rows: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 59, column 1 (bytes 2384..2775)

## `fn pivot_row_f2(rows: List, column: Nat, from: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 68, column 1 (bytes 2777..3398)

## `fn swap_f2(rows: List, i: Nat, j: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 79, column 1 (bytes 3400..3866)

## `fn scaled_f2(row: List, factor: F2) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 93, column 1 (bytes 3868..4090)

## `fn minus_multiple_f2(row: List, factor: F2, pivot: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 99, column 1 (bytes 4092..4386)

## `fn eliminate_f2(rows: List, at: Nat, column: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 106, column 1 (bytes 4388..5042)

## `fn reduce_f2(rows: List, columns: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 121, column 1 (bytes 5044..5868)

## `fn consistent_f2(rows: List, rank: Nat, column: Nat) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 131, column 1 (bytes 5870..6321)

## `fn solution_f2(rows: List, pivots: List, unknowns: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 139, column 1 (bytes 6323..6723)

## `fn field_rows_f5(rows: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 150, column 1 (bytes 6725..7116)

## `fn pivot_row_f5(rows: List, column: Nat, from: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 159, column 1 (bytes 7118..7739)

## `fn swap_f5(rows: List, i: Nat, j: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 170, column 1 (bytes 7741..8207)

## `fn scaled_f5(row: List, factor: F5) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 184, column 1 (bytes 8209..8431)

## `fn minus_multiple_f5(row: List, factor: F5, pivot: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 190, column 1 (bytes 8433..8727)

## `fn eliminate_f5(rows: List, at: Nat, column: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 197, column 1 (bytes 8729..9383)

## `fn reduce_f5(rows: List, columns: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 212, column 1 (bytes 9385..10209)

## `fn consistent_f5(rows: List, rank: Nat, column: Nat) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 222, column 1 (bytes 10211..10662)

## `fn solution_f5(rows: List, pivots: List, unknowns: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `294b83d22dda79fef11774023dcbe5dae19866f4f56505b39d20531a9af2e074` line 230, column 1 (bytes 10664..11064)
