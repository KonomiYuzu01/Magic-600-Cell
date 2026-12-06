# Module `recipes` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/recipes.6cs`](../../../rust/c600-library/src/recipes.6cs)
- Source: `03cfd571d1d6884482c0398f83b6bdf57b08c6980ed80e68d7614343b1da4fb8`
- Closure: `cb1ac2f68c9ad3a87f5849af4535c74a81489ab4ff3296d72acd12c47905f957`
- Edition `6cs-1`, IR `c600-ir-1`, contract `lp1-exec-1`
- Capabilities requested: []
- Supports: `{"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}`
- Principle record: [`docs/progress/1.0/principle-records/recipes.json`](../principles/recipes.md) (`5e61ed976dd6254f301cb969b8e4cbffeebf63165aec043ee01286e8a35e5df4`)

## `export fn word_step(letters: Word) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): in; no state facts
- Declaration: `03cfd571d1d6884482c0398f83b6bdf57b08c6980ed80e68d7614343b1da4fb8` line 4, column 1 (bytes 46..252)

## `export fn star_step(orbit: Nat, node: Nat, sign: Int) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): in; no state facts
- Declaration: `03cfd571d1d6884482c0398f83b6bdf57b08c6980ed80e68d7614343b1da4fb8` line 8, column 1 (bytes 254..488)

## `export fn star_word(setup: Word, relocation: Word, seed: Word) -> Word`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): in; no state facts
- Declaration: `03cfd571d1d6884482c0398f83b6bdf57b08c6980ed80e68d7614343b1da4fb8` line 12, column 1 (bytes 490..680)

## `export fn frame_image(recipe: List, frame: List) -> List`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("effect")]
- Reads state: true
- Base tier (policy table 1): in; state-independent facts
- Declaration: `03cfd571d1d6884482c0398f83b6bdf57b08c6980ed80e68d7614343b1da4fb8` line 16, column 1 (bytes 682..997)

## `export fn frame_maps(recipe: List, from: List, to: List) -> Bool`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("effect")]
- Reads state: true
- Base tier (policy table 1): in; state-independent facts
- Declaration: `03cfd571d1d6884482c0398f83b6bdf57b08c6980ed80e68d7614343b1da4fb8` line 21, column 1 (bytes 999..1335)

## `export fn effect_report(recipe: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("effect")]
- Reads state: true
- Base tier (policy table 1): in; state-independent facts
- Declaration: `03cfd571d1d6884482c0398f83b6bdf57b08c6980ed80e68d7614343b1da4fb8` line 26, column 1 (bytes 1337..1961)

## `export fn orbit_report(recipe: List, orbits: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("effect")]
- Reads state: true
- Base tier (policy table 1): in; state-independent facts
- Declaration: `03cfd571d1d6884482c0398f83b6bdf57b08c6980ed80e68d7614343b1da4fb8` line 30, column 1 (bytes 1963..2728)

## `fn images(source: List, destination: List, frame: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `03cfd571d1d6884482c0398f83b6bdf57b08c6980ed80e68d7614343b1da4fb8` line 35, column 1 (bytes 2730..3000)

## `fn image(source: List, destination: List, slot: Nat) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `03cfd571d1d6884482c0398f83b6bdf57b08c6980ed80e68d7614343b1da4fb8` line 41, column 1 (bytes 3002..3332)

## `fn below(source: List, slot: Nat) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `03cfd571d1d6884482c0398f83b6bdf57b08c6980ed80e68d7614343b1da4fb8` line 52, column 1 (bytes 3334..4052)

## `fn rows_in(rows: List, orbits: List, wanted: Bool) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `03cfd571d1d6884482c0398f83b6bdf57b08c6980ed80e68d7614343b1da4fb8` line 67, column 1 (bytes 4054..4798)

## `fn named(orbits: List, orbit: Int) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `03cfd571d1d6884482c0398f83b6bdf57b08c6980ed80e68d7614343b1da4fb8` line 78, column 1 (bytes 4800..5142)
