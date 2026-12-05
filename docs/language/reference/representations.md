# Module `representations` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-repr/src/representations.6cs`](../../../rust/c600-repr/src/representations.6cs)
- Source: `7332a75475c8971fa0688462d62736d1ec1b63c5d437d5bd07f890817479cc06`
- Closure: `e000501570570e7229aa882592e372357eba967a58df2feea0d98cd860c922f9`
- Edition `6cs-draft-1`, IR `c600-ir-draft-1`, contract `lp1-exec-draft-1`
- Capabilities requested: []
- Supports: `{"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}`
- Principle record: [`docs/progress/1.0/principle-records/representations.json`](../principles/representations.md) (`c0cdd5beeb864c6b0b5e8ec7cb248fb1118b487497b40890c83c470893177db5`)

## `export view filter_counts(predicate: Record) -> Unit`

- Declared effects: [ChangeView, ReadSnapshot]
- Inferred effects: [ChangeView, ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("filter.preview"), View]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `7332a75475c8971fa0688462d62736d1ec1b63c5d437d5bd07f890817479cc06` line 4, column 1 (bytes 60..295)

## `export command apply_filter(preview: Record) -> Unit`

- Declared effects: [ChangeWorkspace]
- Inferred effects: [ChangeWorkspace]
- Capabilities: []
- Grant rows: [Workspace("filter.apply")]
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `7332a75475c8971fa0688462d62736d1ec1b63c5d437d5bd07f890817479cc06` line 8, column 1 (bytes 297..484)

## `export command effect_scope(scope: Text) -> Unit`

- Declared effects: [ChangeView]
- Inferred effects: [ChangeView]
- Capabilities: []
- Grant rows: [View]
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `7332a75475c8971fa0688462d62736d1ec1b63c5d437d5bd07f890817479cc06` line 12, column 1 (bytes 486..585)

## `export command save_set(kind: Text, members: List, name: Text) -> Unit`

- Declared effects: [ChangeWorkspace]
- Inferred effects: [ChangeWorkspace]
- Capabilities: []
- Grant rows: [Workspace("set.save")]
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `7332a75475c8971fa0688462d62736d1ec1b63c5d437d5bd07f890817479cc06` line 16, column 1 (bytes 587..860)

## `export command compare_cells(first: Nat, second: Nat) -> Unit`

- Declared effects: [ChangeView, ReadSnapshot]
- Inferred effects: [ChangeView, ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("structure.compare"), View]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `7332a75475c8971fa0688462d62736d1ec1b63c5d437d5bd07f890817479cc06` line 21, column 1 (bytes 862..1104)

## `export command layer_predicate(cell: Nat, layer: Nat) -> Unit`

- Declared effects: [ChangeWorkspace]
- Inferred effects: [ChangeWorkspace]
- Capabilities: []
- Grant rows: [Workspace("structure.layer")]
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `7332a75475c8971fa0688462d62736d1ec1b63c5d437d5bd07f890817479cc06` line 25, column 1 (bytes 1106..1311)
