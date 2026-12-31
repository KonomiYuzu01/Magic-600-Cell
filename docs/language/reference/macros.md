# Module `macros` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/macros.6cs`](../../../rust/c600-library/src/macros.6cs)
- Source: `e0562779e056c85ddfab77c2a6cccd731e52a8b7f22620ff8b7bc426358f206c`
- Closure: `9b1b9a0e485cdbd1460b35714e92452eba62c0144ee2d87ef9e48cbc69f0ffc0`
- Edition `6cs-1`, IR `c600-ir-1`, contract `lp1-exec-1`
- Capabilities requested: []
- Supports: `{"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}`
- Principle record: [`docs/progress/1.0/principle-records/macros.json`](../principles/macros.md) (`3655c46c9f386eaf5fc066f832c12c156cf9c60890bea98acddf37a855b09add`)

## `export fn macro_report(name: Text, recipe: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("effect"), Read("replay")]
- Reads state: true
- Base tier (policy table 3): in; state-dependent facts: beside a preview only in a solver's own tool on Full
- Declaration: `e0562779e056c85ddfab77c2a6cccd731e52a8b7f22620ff8b7bc426358f206c` line 4, column 1 (bytes 45..1315)

## `export fn macro_comparison(first: Text, first_recipe: List, second: Text, second_recipe: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("effect")]
- Reads state: true
- Base tier (policy table 3): in; state-independent facts
- Declaration: `e0562779e056c85ddfab77c2a6cccd731e52a8b7f22620ff8b7bc426358f206c` line 10, column 1 (bytes 1317..2522)

## `fn support_orbits(rows: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `e0562779e056c85ddfab77c2a6cccd731e52a8b7f22620ff8b7bc426358f206c` line 18, column 1 (bytes 2524..2780)

## `fn orbits_in(orbits: List, among: List, wanted: Bool) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `e0562779e056c85ddfab77c2a6cccd731e52a8b7f22620ff8b7bc426358f206c` line 24, column 1 (bytes 2782..3303)

## `fn listed(orbits: List, orbit: Int) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `e0562779e056c85ddfab77c2a6cccd731e52a8b7f22620ff8b7bc426358f206c` line 35, column 1 (bytes 3305..3648)
