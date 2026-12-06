# Module `research_slp` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/research_slp.6cs`](../../../rust/c600-library/src/research_slp.6cs)
- Source: `818a75a3aec0a0f686737a96c491d7924c0bc4e4733aff6451d6a280bd2cf2b9`
- Closure: none: no supported identity is recorded for this module, so no manifest is computed
- Edition `6cs-draft-1`, IR `c600-ir-draft-1`, contract `lp1-exec-draft-1`
- Capabilities requested: []
- Principle record: none

## `export fn program_word(rules: List) -> CompressedWord`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `818a75a3aec0a0f686737a96c491d7924c0bc4e4733aff6451d6a280bd2cf2b9` line 4, column 1 (bytes 57..686)

## `export fn program_length(rules: List) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `818a75a3aec0a0f686737a96c491d7924c0bc4e4733aff6451d6a280bd2cf2b9` line 15, column 1 (bytes 688..848)

## `export fn program_cost(rules: List, per_letter: Nat) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `818a75a3aec0a0f686737a96c491d7924c0bc4e4733aff6451d6a280bd2cf2b9` line 19, column 1 (bytes 850..1048)

## `export fn streamed_length(rules: List, chunk: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `818a75a3aec0a0f686737a96c491d7924c0bc4e4733aff6451d6a280bd2cf2b9` line 23, column 1 (bytes 1050..1509)

## `export fn admitted_expansion(rules: List, limit: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `818a75a3aec0a0f686737a96c491d7924c0bc4e4733aff6451d6a280bd2cf2b9` line 30, column 1 (bytes 1511..2006)

## `fn joined(parts: List, rule: Record) -> CompressedWord`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `818a75a3aec0a0f686737a96c491d7924c0bc4e4733aff6451d6a280bd2cf2b9` line 38, column 1 (bytes 2008..2279)

## `fn walk(c: CompressedWord, chunk: Nat, at: Nat, chunks: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `818a75a3aec0a0f686737a96c491d7924c0bc4e4733aff6451d6a280bd2cf2b9` line 43, column 1 (bytes 2281..2606)

## `fn last_chunk(c: CompressedWord, at: Nat, chunks: Nat) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `818a75a3aec0a0f686737a96c491d7924c0bc4e4733aff6451d6a280bd2cf2b9` line 50, column 1 (bytes 2608..2916)

## `fn letters_from(c: CompressedWord, at: Nat) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `818a75a3aec0a0f686737a96c491d7924c0bc4e4733aff6451d6a280bd2cf2b9` line 57, column 1 (bytes 2918..3126)
