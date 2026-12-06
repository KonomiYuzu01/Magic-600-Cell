# Module `representations` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-repr/src/representations.6cs`](../../../rust/c600-repr/src/representations.6cs)
- Source: `47d00bb8260e59b32a95166a7484db84add570039c7e97b2bccf0cef02bfff9c`
- Closure: `3c088beecd04dc909198b886ae939c7d50d7b554fed3f6b8eff5c31c555b1d6f`
- Edition `6cs-1`, IR `c600-ir-1`, contract `lp1-exec-1`
- Capabilities requested: []
- Supports: `{"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","puzzle":"full"}`
- Principle record: [`docs/progress/1.0/principle-records/representations.json`](../principles/representations.md) (`68fd067b9825213bf51e4d782f2f7b9146945129dbf8206f43adb177336289b5`)

## `export view filter_counts(predicate: Record) -> Unit`

- Declared effects: [ChangeView, ReadSnapshot]
- Inferred effects: [ChangeView, ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("filter.preview"), View]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `47d00bb8260e59b32a95166a7484db84add570039c7e97b2bccf0cef02bfff9c` line 4, column 1 (bytes 54..289)

## `export command apply_filter(preview: Record) -> Unit`

- Declared effects: [ChangeWorkspace]
- Inferred effects: [ChangeWorkspace]
- Capabilities: []
- Grant rows: [Workspace("filter.apply")]
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `47d00bb8260e59b32a95166a7484db84add570039c7e97b2bccf0cef02bfff9c` line 8, column 1 (bytes 291..478)

## `export command effect_scope(scope: Text) -> Unit`

- Declared effects: [ChangeView]
- Inferred effects: [ChangeView]
- Capabilities: []
- Grant rows: [View]
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `47d00bb8260e59b32a95166a7484db84add570039c7e97b2bccf0cef02bfff9c` line 12, column 1 (bytes 480..579)

## `export command save_set(kind: Text, members: List, name: Text) -> Unit`

- Declared effects: [ChangeWorkspace]
- Inferred effects: [ChangeWorkspace]
- Capabilities: []
- Grant rows: [Workspace("set.save")]
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `47d00bb8260e59b32a95166a7484db84add570039c7e97b2bccf0cef02bfff9c` line 16, column 1 (bytes 581..854)

## `export command compare_cells(first: Nat, second: Nat) -> Unit`

- Declared effects: [ChangeView, ReadSnapshot]
- Inferred effects: [ChangeView, ReadSnapshot]
- Capabilities: []
- Grant rows: [Read("structure.compare"), View]
- Reads state: true
- Base tier (policy table 1): not listed
- Declaration: `47d00bb8260e59b32a95166a7484db84add570039c7e97b2bccf0cef02bfff9c` line 21, column 1 (bytes 856..1098)

## `export command layer_predicate(cell: Nat, layer: Nat) -> Unit`

- Declared effects: [ChangeWorkspace]
- Inferred effects: [ChangeWorkspace]
- Capabilities: []
- Grant rows: [Workspace("structure.layer")]
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `47d00bb8260e59b32a95166a7484db84add570039c7e97b2bccf0cef02bfff9c` line 25, column 1 (bytes 1100..1305)
