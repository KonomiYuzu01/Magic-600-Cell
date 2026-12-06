# Module `recipes` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/recipes.6cs`](../../../rust/c600-library/src/recipes.6cs)
- Source: `0d40695d5ac113896a28347ffc77a86b91ffcd2459d213060e7f177eee448582`
- Closure: `929c8ff62cdee9977f381bc6531cf6d1d4dd9f48226df11e3fcb76f1b3de30f8`
- Edition `6cs-draft-1`, IR `c600-ir-draft-1`, contract `lp1-exec-draft-1`
- Capabilities requested: []
- Supports: `{"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}`
- Principle record: [`docs/progress/1.0/principle-records/recipes.json`](../principles/recipes.md) (`6807ad313e10126be304e720ee6c72761be78e6a8bffa284a2182f81975b8477`)

## `export fn word_step(letters: Word) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): in; no state facts
- Declaration: `0d40695d5ac113896a28347ffc77a86b91ffcd2459d213060e7f177eee448582` line 4, column 1 (bytes 52..258)

## `export fn star_step(orbit: Nat, node: Nat, sign: Int) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): in; no state facts
- Declaration: `0d40695d5ac113896a28347ffc77a86b91ffcd2459d213060e7f177eee448582` line 8, column 1 (bytes 260..494)

## `export fn star_word(setup: Word, relocation: Word, seed: Word) -> Word`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): in; no state facts
- Declaration: `0d40695d5ac113896a28347ffc77a86b91ffcd2459d213060e7f177eee448582` line 12, column 1 (bytes 496..686)

## `export fn frame_image(recipe: List, frame: List) -> List`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("effect")]
- Reads state: true
- Base tier (policy table 1): in; state-independent facts
- Declaration: `0d40695d5ac113896a28347ffc77a86b91ffcd2459d213060e7f177eee448582` line 16, column 1 (bytes 688..1003)

## `export fn frame_maps(recipe: List, from: List, to: List) -> Bool`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("effect")]
- Reads state: true
- Base tier (policy table 1): in; state-independent facts
- Declaration: `0d40695d5ac113896a28347ffc77a86b91ffcd2459d213060e7f177eee448582` line 21, column 1 (bytes 1005..1341)

## `export fn effect_report(recipe: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("effect")]
- Reads state: true
- Base tier (policy table 1): in; state-independent facts
- Declaration: `0d40695d5ac113896a28347ffc77a86b91ffcd2459d213060e7f177eee448582` line 26, column 1 (bytes 1343..1967)

## `export fn orbit_report(recipe: List, orbits: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("effect")]
- Reads state: true
- Base tier (policy table 1): in; state-independent facts
- Declaration: `0d40695d5ac113896a28347ffc77a86b91ffcd2459d213060e7f177eee448582` line 30, column 1 (bytes 1969..2734)

## `fn images(source: List, destination: List, frame: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `0d40695d5ac113896a28347ffc77a86b91ffcd2459d213060e7f177eee448582` line 35, column 1 (bytes 2736..3006)

## `fn image(source: List, destination: List, slot: Nat) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `0d40695d5ac113896a28347ffc77a86b91ffcd2459d213060e7f177eee448582` line 41, column 1 (bytes 3008..3338)

## `fn below(source: List, slot: Nat) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `0d40695d5ac113896a28347ffc77a86b91ffcd2459d213060e7f177eee448582` line 52, column 1 (bytes 3340..4058)

## `fn rows_in(rows: List, orbits: List, wanted: Bool) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `0d40695d5ac113896a28347ffc77a86b91ffcd2459d213060e7f177eee448582` line 67, column 1 (bytes 4060..4804)

## `fn named(orbits: List, orbit: Int) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `0d40695d5ac113896a28347ffc77a86b91ffcd2459d213060e7f177eee448582` line 78, column 1 (bytes 4806..5148)
