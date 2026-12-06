# Module `research_search` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/research_search.6cs`](../../../rust/c600-library/src/research_search.6cs)
- Source: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4`
- Closure: none: no supported identity is recorded for this module, so no manifest is computed
- Edition `6cs-draft-1`, IR `c600-ir-draft-1`, contract `lp1-exec-draft-1`
- Capabilities requested: []
- Principle record: none

## `export fn search(declaration: Record) -> Record`

- Declared effects: [Budgets]
- Inferred effects: [Budgets]
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 4, column 1 (bytes 60..2454)

## `export fn transport_negative(result: Record, lemma: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 16, column 1 (bytes 2456..4074)

## `export fn membership(domain: Record, input: Nat) -> Record`

- Declared effects: [Budgets]
- Inferred effects: [Budgets]
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 30, column 1 (bytes 4076..5227)

## `fn run_search(d: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 43, column 1 (bytes 5229..6543)

## `fn searched(d: Record, s: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 52, column 1 (bytes 6545..8651)

## `fn unfinished(d: Record, outcome: Text, stop: Text) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 80, column 1 (bytes 8653..9870)

## `fn checked(d: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 84, column 1 (bytes 9872..10705)

## `fn well_formed(action: List, start: Nat, goals: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 89, column 1 (bytes 10707..10990)

## `fn rows_fit(action: List, points: Nat, start: Nat) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 96, column 1 (bytes 10992..11433)

## `fn images_fit(row: List, points: Nat) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 103, column 1 (bytes 11435..11771)

## `fn membership_answer(scope: Record, s: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 109, column 1 (bytes 11773..12649)

## `fn enumeration(domain: Record, input: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 124, column 1 (bytes 12651..13595)

## `fn levels(d: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 128, column 1 (bytes 13597..14862)

## `fn level_step(d: Record, s: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 138, column 1 (bytes 14864..15815)

## `fn test_level(goals: List, limit: Nat, s: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 147, column 1 (bytes 15817..17504)

## `fn next_level(d: Record, s: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 170, column 1 (bytes 17506..18997)

## `fn extend(d: Record, entry: Record, done: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 181, column 1 (bytes 18999..20172)

## `fn truncated(frontier: List, width: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 192, column 1 (bytes 20174..21050)

## `fn independent(pairs: List, x: Int, y: Nat) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 202, column 1 (bytes 21052..21546)

## `fn listed_in(values: List, v: Nat) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `351ebfc34b5d7c4654c3b78f4ed997c6e0d9f94f42645c3fd115a6c6e89ba4c4` line 210, column 1 (bytes 21548..21886)
