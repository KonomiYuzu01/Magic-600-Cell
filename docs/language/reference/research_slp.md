# Module `research_slp` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/research_slp.6cs`](../../../rust/c600-library/src/research_slp.6cs)
- Source: `c6aa60d173eff7219986f9e892447a4e26912919ae63ba22a10e4791f390f131`
- Closure: none: no supported identity is recorded for this module, so no manifest is computed
- Edition `6cs-1`, IR `c600-ir-1`, contract `lp1-exec-1`
- Capabilities requested: []
- Principle record: none

## `export fn program_word(rules: List) -> CompressedWord`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `c6aa60d173eff7219986f9e892447a4e26912919ae63ba22a10e4791f390f131` line 4, column 1 (bytes 51..680)

## `export fn program_length(rules: List) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `c6aa60d173eff7219986f9e892447a4e26912919ae63ba22a10e4791f390f131` line 15, column 1 (bytes 682..842)

## `export fn program_cost(rules: List, per_letter: Nat) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `c6aa60d173eff7219986f9e892447a4e26912919ae63ba22a10e4791f390f131` line 19, column 1 (bytes 844..1042)

## `export fn streamed_length(rules: List, chunk: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `c6aa60d173eff7219986f9e892447a4e26912919ae63ba22a10e4791f390f131` line 23, column 1 (bytes 1044..1503)

## `export fn admitted_expansion(rules: List, limit: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `c6aa60d173eff7219986f9e892447a4e26912919ae63ba22a10e4791f390f131` line 30, column 1 (bytes 1505..2000)

## `fn joined(parts: List, rule: Record) -> CompressedWord`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `c6aa60d173eff7219986f9e892447a4e26912919ae63ba22a10e4791f390f131` line 38, column 1 (bytes 2002..2273)

## `fn walk(c: CompressedWord, chunk: Nat, at: Nat, chunks: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `c6aa60d173eff7219986f9e892447a4e26912919ae63ba22a10e4791f390f131` line 43, column 1 (bytes 2275..2600)

## `fn last_chunk(c: CompressedWord, at: Nat, chunks: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `c6aa60d173eff7219986f9e892447a4e26912919ae63ba22a10e4791f390f131` line 50, column 1 (bytes 2602..2910)

## `fn letters_from(c: CompressedWord, at: Nat) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `c6aa60d173eff7219986f9e892447a4e26912919ae63ba22a10e4791f390f131` line 57, column 1 (bytes 2912..3120)
