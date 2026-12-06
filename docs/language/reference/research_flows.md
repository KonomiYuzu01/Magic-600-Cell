# Module `research_flows` (active)

Generated from checked metadata (EV5.2); edit the source, not this page.

- Source file: [`rust/c600-library/src/research_flows.6cs`](../../../rust/c600-library/src/research_flows.6cs)
- Source: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48`
- Closure: none: no supported identity is recorded for this module, so no manifest is computed
- Edition `6cs-1`, IR `c600-ir-1`, contract `lp1-exec-1`
- Capabilities requested: []
- Principle record: none

## `export fn max_matching(left: Nat, right: Nat, edges: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 4, column 1 (bytes 53..1495)

## `export fn check_matching(left: Nat, right: Nat, edges: List, matching: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 20, column 1 (bytes 1497..1790)

## `export fn feasible_flow(nodes: Nat, edges: List, supply: List, demand: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 24, column 1 (bytes 1792..3440)

## `export fn check_flow(nodes: Nat, edges: List, supply: List, demand: List, flows: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Base tier (policy table 1): not listed
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 51, column 1 (bytes 3442..3805)

## `fn augment(adjacency: List, left: Nat, right: Nat, s: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 55, column 1 (bytes 3807..5016)

## `fn scan(nbrs: List, s: Record, b: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 70, column 1 (bytes 5018..6639)

## `fn flip(left: Nat, u: Nat, end: Nat, parent: List, s: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 85, column 1 (bytes 6641..7953)

## `fn push_flow(extended: List, size: Nat, source: Nat, sink: Nat, s: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 96, column 1 (bytes 7955..8450)

## `fn augmented(extended: List, size: Nat, source: Nat, sink: Nat, s: Record, search: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 104, column 1 (bytes 8452..10460)

## `fn residual_search(extended: List, size: Nat, source: Nat, flows: List) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 146, column 1 (bytes 10462..11247)

## `fn expand_node(extended: List, flows: List, b: Record) -> Record`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 155, column 1 (bytes 11249..13178)

## `fn extended_edges(nodes: Nat, edges: List, supply: List, demand: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 173, column 1 (bytes 13180..14190)

## `fn neighbours(left: Nat, edges: List) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 182, column 1 (bytes 14192..14887)

## `fn pairs_in_range(left: Nat, right: Nat, pairs: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 196, column 1 (bytes 14889..15344)

## `fn all_edges(edges: List, matching: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 203, column 1 (bytes 15346..16145)

## `fn distinct_ends(left: Nat, right: Nat, matching: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 214, column 1 (bytes 16147..16874)

## `fn network_in_range(nodes: Nat, edges: List, supply: List, demand: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 222, column 1 (bytes 16876..17467)

## `fn within_capacity(edges: List, flows: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 230, column 1 (bytes 17469..17943)

## `fn conserved(nodes: Nat, edges: List, supply: List, demand: List, flows: List) -> Bool`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 237, column 1 (bytes 17945..18960)

## `fn total(values: List) -> Nat`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 250, column 1 (bytes 18962..19263)

## `fn zeros(n: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 256, column 1 (bytes 19265..19416)

## `fn int_zeros(n: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 262, column 1 (bytes 19418..19573)

## `fn uniform(n: Nat, value: Bool) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 268, column 1 (bytes 19575..19749)

## `fn set_nat(values: List, at: Nat, value: Nat) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 274, column 1 (bytes 19751..20065)

## `fn set_int(values: List, at: Nat, value: Int) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 283, column 1 (bytes 20067..20381)

## `fn set_bool(values: List, at: Nat, value: Bool) -> List`

- Declared effects: []
- Inferred effects: []
- Capabilities: []
- Grant rows: []
- Reads state: false
- Declaration: `b706d8b165459dfdf824778d52e973558729ca92fac38c189da83acaff522e48` line 292, column 1 (bytes 20383..20704)
