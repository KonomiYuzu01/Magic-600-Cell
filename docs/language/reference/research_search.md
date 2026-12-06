# Module `research_search` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/research_search.6cs`](../../../rust/c600-library/src/research_search.6cs)
- Source: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42`
- Closure: none: no supported identity is recorded for this module, so no manifest is computed
- Edition `6cs-1`, IR `c600-ir-1`, contract `lp1-exec-1`
- Capabilities requested: []
- Principle record: none

## `export fn search(declaration: Record) -> Record`

- Declared effects: [Budgets]
- Inferred effects: [Budgets]
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 4, column 1 (bytes 54..2448)

## `export fn transport_negative(result: Record, lemma: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 16, column 1 (bytes 2450..4068)

## `export fn membership(domain: Record, input: Nat) -> Record`

- Declared effects: [Budgets]
- Inferred effects: [Budgets]
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 30, column 1 (bytes 4070..5221)

## `fn run_search(d: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 43, column 1 (bytes 5223..6537)

## `fn searched(d: Record, s: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 52, column 1 (bytes 6539..8645)

## `fn unfinished(d: Record, outcome: Text, stop: Text) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 80, column 1 (bytes 8647..9864)

## `fn checked(d: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 84, column 1 (bytes 9866..10699)

## `fn well_formed(action: List, start: Nat, goals: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 89, column 1 (bytes 10701..10984)

## `fn rows_fit(action: List, points: Nat, start: Nat) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 96, column 1 (bytes 10986..11427)

## `fn images_fit(row: List, points: Nat) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 103, column 1 (bytes 11429..11765)

## `fn membership_answer(scope: Record, s: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 109, column 1 (bytes 11767..12643)

## `fn enumeration(domain: Record, input: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 124, column 1 (bytes 12645..13589)

## `fn levels(d: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 128, column 1 (bytes 13591..14856)

## `fn level_step(d: Record, s: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 138, column 1 (bytes 14858..15809)

## `fn test_level(goals: List, limit: Nat, s: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 147, column 1 (bytes 15811..17498)

## `fn next_level(d: Record, s: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 170, column 1 (bytes 17500..18991)

## `fn extend(d: Record, entry: Record, done: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 181, column 1 (bytes 18993..20166)

## `fn truncated(frontier: List, width: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 192, column 1 (bytes 20168..21044)

## `fn independent(pairs: List, x: Int, y: Nat) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 202, column 1 (bytes 21046..21540)

## `fn listed_in(values: List, v: Nat) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `8cc674ce02d1d32d9c52048d05c1a6ac045ef329f7b13fb449f1b2f3503d1d42` line 210, column 1 (bytes 21542..21880)
