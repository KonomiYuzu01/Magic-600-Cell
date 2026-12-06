# Module `research_flows` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/research_flows.6cs`](../../../rust/c600-library/src/research_flows.6cs)
- Source: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b`
- Closure: none: no supported identity is recorded for this module, so no manifest is computed
- Edition `6cs-draft-1`, IR `c600-ir-draft-1`, contract `lp1-exec-draft-1`
- Capabilities requested: []
- Principle record: none

## `export fn max_matching(left: Nat, right: Nat, edges: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 4, column 1 (bytes 59..1501)

## `export fn check_matching(left: Nat, right: Nat, edges: List, matching: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 20, column 1 (bytes 1503..1796)

## `export fn feasible_flow(nodes: Nat, edges: List, supply: List, demand: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 24, column 1 (bytes 1798..3446)

## `export fn check_flow(nodes: Nat, edges: List, supply: List, demand: List, flows: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 51, column 1 (bytes 3448..3811)

## `fn augment(adjacency: List, left: Nat, right: Nat, s: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 55, column 1 (bytes 3813..5022)

## `fn scan(nbrs: List, s: Record, b: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 70, column 1 (bytes 5024..6645)

## `fn flip(left: Nat, u: Nat, end: Nat, parent: List, s: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 85, column 1 (bytes 6647..7959)

## `fn push_flow(extended: List, size: Nat, source: Nat, sink: Nat, s: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 96, column 1 (bytes 7961..8456)

## `fn augmented(extended: List, size: Nat, source: Nat, sink: Nat, s: Record, search: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 104, column 1 (bytes 8458..10466)

## `fn residual_search(extended: List, size: Nat, source: Nat, flows: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 146, column 1 (bytes 10468..11253)

## `fn expand_node(extended: List, flows: List, b: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 155, column 1 (bytes 11255..13184)

## `fn extended_edges(nodes: Nat, edges: List, supply: List, demand: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 173, column 1 (bytes 13186..14196)

## `fn neighbours(left: Nat, edges: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 182, column 1 (bytes 14198..14893)

## `fn pairs_in_range(left: Nat, right: Nat, pairs: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 196, column 1 (bytes 14895..15350)

## `fn all_edges(edges: List, matching: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 203, column 1 (bytes 15352..16151)

## `fn distinct_ends(left: Nat, right: Nat, matching: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 214, column 1 (bytes 16153..16880)

## `fn network_in_range(nodes: Nat, edges: List, supply: List, demand: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 222, column 1 (bytes 16882..17473)

## `fn within_capacity(edges: List, flows: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 230, column 1 (bytes 17475..17949)

## `fn conserved(nodes: Nat, edges: List, supply: List, demand: List, flows: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 237, column 1 (bytes 17951..18966)

## `fn total(values: List) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 250, column 1 (bytes 18968..19269)

## `fn zeros(n: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 256, column 1 (bytes 19271..19422)

## `fn int_zeros(n: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 262, column 1 (bytes 19424..19579)

## `fn uniform(n: Nat, value: Bool) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 268, column 1 (bytes 19581..19755)

## `fn set_nat(values: List, at: Nat, value: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 274, column 1 (bytes 19757..20071)

## `fn set_int(values: List, at: Nat, value: Int) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 283, column 1 (bytes 20073..20387)

## `fn set_bool(values: List, at: Nat, value: Bool) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `95bc91462abfa52077f266b44a2b3bb39971cfa4dfc0e52808949da068f0de8b` line 292, column 1 (bytes 20389..20710)
