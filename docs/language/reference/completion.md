# Module `completion` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/completion.6cs`](../../../rust/c600-library/src/completion.6cs)
- Source: `7b7f95bab0c5782f4469a9c6a0f5a864736bef6e79d1a7b9ed648312a174c7ea`
- Closure: `59b31f5953afaf0bd6165f07cfd0e7f074e2883f60c8ec5a91abb735493a07f8`
- Edition `6cs-draft-1`, IR `c600-ir-draft-1`, contract `lp1-exec-draft-1`
- Capabilities requested: []
- Supports: `{"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}`
- Principle record: [`docs/progress/1.0/principle-records/completion.json`](../principles/completion.md) (`a4204a28188bacc0ef3529effd53306f2c51f2775bbaf2f097a5d5aac92bbe29`)

## `export fn exact_completion(pieces: List, home_slots: List) -> Bool`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("labels"), Read("positions")]
- Reads state: true
- Base tier (policy table 1): in; state-dependent facts: readable only in a run that prepares no preview
- Declaration: `7b7f95bab0c5782f4469a9c6a0f5a864736bef6e79d1a7b9ed648312a174c7ea` line 4, column 1 (bytes 55..551)

## `fn homes_in_order(rows: List, home_slots: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `7b7f95bab0c5782f4469a9c6a0f5a864736bef6e79d1a7b9ed648312a174c7ea` line 12, column 1 (bytes 553..1851)
