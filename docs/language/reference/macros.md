# Module `macros` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/macros.6cs`](../../../rust/c600-library/src/macros.6cs)
- Source: `fe30c6f55a3ce8cc577a9d5fc2a07d7f0f36343c5b8efbb710d7fe831e703dd5`
- Closure: `bae69e6c8cbd06aae14952639da50a4af7006c94cc4a4a6bbc75518b650cecff`
- Edition `6cs-draft-1`, IR `c600-ir-draft-1`, contract `lp1-exec-draft-1`
- Capabilities requested: []
- Supports: `{"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}`
- Principle record: [`docs/progress/1.0/principle-records/macros.json`](../principles/macros.md) (`2bf0966a3ef2e20f97694c6cc9a7234d3d75c35dd0629877fa0dca931bf5c682`)

## `export fn macro_report(name: Text, recipe: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("effect"), Read("replay")]
- Reads state: true
- Base tier (policy table 1): in; state-dependent facts: readable only in a run that prepares no preview
- Declaration: `fe30c6f55a3ce8cc577a9d5fc2a07d7f0f36343c5b8efbb710d7fe831e703dd5` line 4, column 1 (bytes 51..1321)

## `export fn macro_comparison(first: Text, first_recipe: List, second: Text, second_recipe: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("effect")]
- Reads state: true
- Base tier (policy table 1): in; state-independent facts
- Declaration: `fe30c6f55a3ce8cc577a9d5fc2a07d7f0f36343c5b8efbb710d7fe831e703dd5` line 10, column 1 (bytes 1323..2528)

## `fn support_orbits(rows: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `fe30c6f55a3ce8cc577a9d5fc2a07d7f0f36343c5b8efbb710d7fe831e703dd5` line 18, column 1 (bytes 2530..2786)

## `fn orbits_in(orbits: List, among: List, wanted: Bool) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `fe30c6f55a3ce8cc577a9d5fc2a07d7f0f36343c5b8efbb710d7fe831e703dd5` line 24, column 1 (bytes 2788..3309)

## `fn listed(orbits: List, orbit: Int) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `fe30c6f55a3ce8cc577a9d5fc2a07d7f0f36343c5b8efbb710d7fe831e703dd5` line 35, column 1 (bytes 3311..3654)
