# Module `completion` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/completion.6cs`](../../../rust/c600-library/src/completion.6cs)
- Source: `db6a05bd5fd427b29b2a419232069796a8c96f20929a3035698ad09286867812`
- Closure: `feaa168350cf54e6d32da48f2055f98303a307b1237993a48bf655917fa888d1`
- Edition `6cs-1`, IR `c600-ir-1`, contract `lp1-exec-1`
- Capabilities requested: []
- Supports: `{"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}`
- Principle record: [`docs/progress/1.0/principle-records/completion.json`](../principles/completion.md) (`9b12d239ed62d605e32cec49df3ca758592f43e99b85e9f1dff0ae8688343556`)

## `export fn exact_completion(pieces: List, home_slots: List) -> Bool`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("labels"), Read("positions")]
- Reads state: true
- Base tier (policy table 3): in; state-dependent facts: beside a preview only in a solver's own tool on Full
- Declaration: `db6a05bd5fd427b29b2a419232069796a8c96f20929a3035698ad09286867812` line 4, column 1 (bytes 49..545)

## `fn homes_in_order(rows: List, home_slots: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `db6a05bd5fd427b29b2a419232069796a8c96f20929a3035698ad09286867812` line 12, column 1 (bytes 547..1845)
