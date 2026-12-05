# Module `protection` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/protection.6cs`](../../../rust/c600-library/src/protection.6cs)
- Source: `d1f0c9262131d4da022c08f59a791745f364144ffd0a2624cf76ee17ad4b4582`
- Closure: `efa6e4fa72f9ba9a531e34c699461f6778b2e8fb5b9fd5c87c18614fefa669d2`
- Edition `6cs-draft-1`, IR `c600-ir-draft-1`, contract `lp1-exec-draft-1`
- Capabilities requested: []
- Supports: `{"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}`
- Principle record: [`docs/progress/1.0/principle-records/protection.json`](../principles/protection.md) (`d379698f594803413f59d9fb0694ce0b0a67e0f7db3cb0284553b5096afc5e2d`)

## `export fn position_lock(slots: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("labels")]
- Reads state: true
- Base tier (policy table 1): in; state-dependent facts: readable only in a run that prepares no preview
- Declaration: `d1f0c9262131d4da022c08f59a791745f364144ffd0a2624cf76ee17ad4b4582` line 4, column 1 (bytes 55..289)

## `export fn identity_lock(pieces: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("positions")]
- Reads state: true
- Base tier (policy table 1): in; state-dependent facts: readable only in a run that prepares no preview
- Declaration: `d1f0c9262131d4da022c08f59a791745f364144ffd0a2624cf76ee17ad4b4582` line 8, column 1 (bytes 291..656)

## `export fn block_lock(pieces: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("positions")]
- Reads state: true
- Base tier (policy table 1): in; state-independent facts
- Declaration: `d1f0c9262131d4da022c08f59a791745f364144ffd0a2624cf76ee17ad4b4582` line 13, column 1 (bytes 658..1025)

## `export fn net_check(lock: Record, recipe: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("protection")]
- Reads state: true
- Base tier (policy table 1): in; state-dependent facts: readable only in a run that prepares no preview
- Declaration: `d1f0c9262131d4da022c08f59a791745f364144ffd0a2624cf76ee17ad4b4582` line 19, column 1 (bytes 1027..1741)

## `export fn strict_check(lock: Record, recipe: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("protection")]
- Reads state: true
- Base tier (policy table 1): in; state-dependent facts: readable only in a run that prepares no preview
- Declaration: `d1f0c9262131d4da022c08f59a791745f364144ffd0a2624cf76ee17ad4b4582` line 24, column 1 (bytes 1743..2498)

## `export fn strict_check_within(lock: Record, recipe: List, limit: Nat) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("protection")]
- Reads state: true
- Base tier (policy table 1): in; state-dependent facts: readable only in a run that prepares no preview
- Declaration: `d1f0c9262131d4da022c08f59a791745f364144ffd0a2624cf76ee17ad4b4582` line 29, column 1 (bytes 2500..3289)

## `fn report(lock: Record, mode: Text, required: Nat, row: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `d1f0c9262131d4da022c08f59a791745f364144ffd0a2624cf76ee17ad4b4582` line 34, column 1 (bytes 3291..4569)

## `fn homes_of(rows: List, from: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `d1f0c9262131d4da022c08f59a791745f364144ffd0a2624cf76ee17ad4b4582` line 54, column 1 (bytes 4571..4885)

## `fn slots_of(rows: List, from: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `d1f0c9262131d4da022c08f59a791745f364144ffd0a2624cf76ee17ad4b4582` line 61, column 1 (bytes 4887..5202)
