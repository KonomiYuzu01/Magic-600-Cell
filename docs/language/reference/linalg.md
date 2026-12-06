# Module `linalg` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/linalg.6cs`](../../../rust/c600-library/src/linalg.6cs)
- Source: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107`
- Closure: `925f2cd0875f66fa09250659f357177d2f5186972b0b24b85386d51c0ec4e0ed`
- Edition `6cs-1`, IR `c600-ir-1`, contract `lp1-exec-1`
- Capabilities requested: []
- Supports: `{"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}`
- Principle record: [`docs/progress/1.0/principle-records/linalg.json`](../principles/linalg.md) (`df4ae5b8b4e13f743ae45bda1483259f006f1a5c0c483600ffec4ada24ab71f8`)

## `export fn rank_f2(rows: List) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): in; no state facts
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 4, column 1 (bytes 45..168)

## `export fn solve_f2(rows: List, rhs: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): out; no state facts
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 8, column 1 (bytes 170..706)

## `export fn rank_f5(rows: List) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): in; no state facts
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 19, column 1 (bytes 708..831)

## `export fn solve_f5(rows: List, rhs: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): out; no state facts
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 23, column 1 (bytes 833..1369)

## `fn width(rows: List) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 34, column 1 (bytes 1371..1532)

## `fn augmented(rows: List, rhs: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 41, column 1 (bytes 1534..1819)

## `fn pivot_at(pivots: List, column: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 48, column 1 (bytes 1821..2376)

## `fn field_rows_f2(rows: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 59, column 1 (bytes 2378..2769)

## `fn pivot_row_f2(rows: List, column: Nat, from: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 68, column 1 (bytes 2771..3392)

## `fn swap_f2(rows: List, i: Nat, j: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 79, column 1 (bytes 3394..3860)

## `fn scaled_f2(row: List, factor: F2) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 93, column 1 (bytes 3862..4084)

## `fn minus_multiple_f2(row: List, factor: F2, pivot: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 99, column 1 (bytes 4086..4380)

## `fn eliminate_f2(rows: List, at: Nat, column: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 106, column 1 (bytes 4382..5036)

## `fn reduce_f2(rows: List, columns: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 121, column 1 (bytes 5038..5862)

## `fn consistent_f2(rows: List, rank: Nat, column: Nat) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 131, column 1 (bytes 5864..6315)

## `fn solution_f2(rows: List, pivots: List, unknowns: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 139, column 1 (bytes 6317..6717)

## `fn field_rows_f5(rows: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 150, column 1 (bytes 6719..7110)

## `fn pivot_row_f5(rows: List, column: Nat, from: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 159, column 1 (bytes 7112..7733)

## `fn swap_f5(rows: List, i: Nat, j: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 170, column 1 (bytes 7735..8201)

## `fn scaled_f5(row: List, factor: F5) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 184, column 1 (bytes 8203..8425)

## `fn minus_multiple_f5(row: List, factor: F5, pivot: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 190, column 1 (bytes 8427..8721)

## `fn eliminate_f5(rows: List, at: Nat, column: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 197, column 1 (bytes 8723..9377)

## `fn reduce_f5(rows: List, columns: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 212, column 1 (bytes 9379..10203)

## `fn consistent_f5(rows: List, rank: Nat, column: Nat) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 222, column 1 (bytes 10205..10656)

## `fn solution_f5(rows: List, pivots: List, unknowns: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `479773601035684459c8ab4e06c0dbf6fa7ab7b18275e7ee513abc5b64a8d107` line 230, column 1 (bytes 10658..11058)
