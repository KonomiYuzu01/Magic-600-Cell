# Module `protection` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/protection.6cs`](../../../rust/c600-library/src/protection.6cs)
- Source: `57435acba3cf9bbc003e35272f118c29ede20268f386613289072991474a488f`
- Closure: `fda1a0575cf49622d9161df3cc3d3f5de211ec1325a2000fdb8b6751740ca821`
- Edition `6cs-1`, IR `c600-ir-1`, contract `lp1-exec-1`
- Capabilities requested: []
- Supports: `{"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}`
- Principle record: [`docs/progress/1.0/principle-records/protection.json`](../principles/protection.md) (`6053bb06fdb7bd50affbf2090ee49dee3946561ec355ced8119d2aa89e3c8584`)

## `export fn position_lock(slots: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("labels")]
- Reads state: true
- Base tier (policy table 3): in; state-dependent facts: beside a preview only in a solver's own tool on Full
- Declaration: `57435acba3cf9bbc003e35272f118c29ede20268f386613289072991474a488f` line 4, column 1 (bytes 49..283)

## `export fn identity_lock(pieces: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("positions")]
- Reads state: true
- Base tier (policy table 3): in; state-dependent facts: beside a preview only in a solver's own tool on Full
- Declaration: `57435acba3cf9bbc003e35272f118c29ede20268f386613289072991474a488f` line 8, column 1 (bytes 285..650)

## `export fn block_lock(pieces: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("positions")]
- Reads state: true
- Base tier (policy table 3): in; state-independent facts
- Declaration: `57435acba3cf9bbc003e35272f118c29ede20268f386613289072991474a488f` line 13, column 1 (bytes 652..1019)

## `export fn net_check(lock: Record, recipe: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("protection")]
- Reads state: true
- Base tier (policy table 3): in; state-dependent facts: beside a preview only in a solver's own tool on Full
- Declaration: `57435acba3cf9bbc003e35272f118c29ede20268f386613289072991474a488f` line 19, column 1 (bytes 1021..1735)

## `export fn strict_check(lock: Record, recipe: List) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("protection")]
- Reads state: true
- Base tier (policy table 3): in; state-dependent facts: beside a preview only in a solver's own tool on Full
- Declaration: `57435acba3cf9bbc003e35272f118c29ede20268f386613289072991474a488f` line 24, column 1 (bytes 1737..2492)

## `export fn strict_check_within(lock: Record, recipe: List, limit: Nat) -> Record`

- Declared effects: [ReadSnapshot]
- Inferred effects: [ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("protection")]
- Reads state: true
- Base tier (policy table 3): in; state-dependent facts: beside a preview only in a solver's own tool on Full
- Declaration: `57435acba3cf9bbc003e35272f118c29ede20268f386613289072991474a488f` line 29, column 1 (bytes 2494..3283)

## `fn report(lock: Record, mode: Text, required: Nat, row: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `57435acba3cf9bbc003e35272f118c29ede20268f386613289072991474a488f` line 34, column 1 (bytes 3285..4563)

## `fn homes_of(rows: List, from: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `57435acba3cf9bbc003e35272f118c29ede20268f386613289072991474a488f` line 54, column 1 (bytes 4565..4879)

## `fn slots_of(rows: List, from: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `57435acba3cf9bbc003e35272f118c29ede20268f386613289072991474a488f` line 61, column 1 (bytes 4881..5196)
