# K2 proof A

Run from a checkout with its verified Full assets and the I_a menu fixture.

```text
c600-k2-judge replay FOLDER --expect EXPECT.json --out OUT.json
```

Supply a closed, immutable solve copy including `journal`, `objects` and `notes`. Choose a **new** output file in an existing directory outside the solve. The report contains literal steps and recorded origins. Keep it private.

## Independent boundary

The caller must supply a trusted JSON object from the run boundary. Deriving the expected length and last digest from the copy under review would defeat the clean-cut test. The test producer in `tests/support/mod.rs` shows the shape.

| Field | Source |
| --- | --- |
| `session` | Expected session name |
| `identity` | Complete Full identity block in journal form |
| `kernel` | Expected `c600_kernel::build()` string |
| `genesis` | Lowercase SHA-256 of the first canonical frame payload, including the start object name, profile and protected orbits |
| `jumble` | Complete I_a identity block with menu set, order and contract revision, required for rotations and crossings |
| `length` | Final durable action order, zero at genesis |
| `frames` | Total frames including genesis and every reopening, even an opening with no actions |
| `last` | Last state digest, labels with Jumble off or exact poses with Jumble on |

The binary and library return 0 for a complete matching chronology, 2 for malformed or contradictory evidence and 4 for insufficient evidence. A torn frame is malformed. A whole missing suffix is insufficient. Exits 1 and 3 remain reserved. A failed report may contain the verified prefix and a mismatching action. Only exit 0 authorizes using the whole chronology.

## Reading the chronology

`entries` includes genesis and epoch boundaries in physical frame order. Only actions take a `number`. Random epochs are identifiers. `domain` and `after_domain` distinguish puzzle mode from the two independent history stacks. `moves` and `layout` give the next undo and redo targets. `head` names the active mechanical node. `head_entry` and `applied` locate a partial word inside its original entry. A rollback step gives its gesture, direction, landed step and planned count. An interrupted gesture can end before that count.

Full steps are signed primitive letters. Jumble steps carry the cap and exact matrix in execution order, including transposed inverses in reverse order. Effect size counts net changed labelled slots or pieces with changed poses, as named by `effect_unit`. A crossing changes representation and takes no literal turns. Each action gives computed and recorded digests and the first differing field. A structural failure identifies its frame in the report.

Origins come from ordered, payload-bound notes. A missing or unknown origin, an unrecognised row or an auxiliary `command_workspace` recording or playback frame without action digests gives exit 4. A note is an attribution by the producer. It cannot prove the solver saw, selected or authored anything.

## Witnesses and limits

* The product and judge share the session reader, frame checks, object and transaction decoders, JSON, SHA-256, H-08 table, model checks, recipe parsing and star expansion. The session reader depends on the command crate transitively. Only tests invoke the command layer.
* Full uses the verified primitive arrays directly. The judge composes its own source-to-destination maps and serializes all 259,800 labels. It never calls the kernel's effect, derive or replay functions.
* Jumble shares exact model tables, menu and rotation decoding, cut classification, matrix arithmetic, label projection and the exit invariants. The judge advances piece poses itself, retaining hidden frames through Full turns, and independently groups and hashes them. It never calls the product pose update or state digest.
* The session reader sees genesis plus one frame at a time. A temporary 48-byte index record per action and one for genesis live beside the output. The index holds offsets and links, never state copies. Replay rereads earlier witnesses for inverses, record cuts and crossings. These extra reads trade time for bounded memory.
* This checks mechanical consistency and evidence completeness within the supplied boundaries. Product admission, causal links to a driver decision or a displayed preview, task rules and expert scores remain separate.

## Reproducing the workloads

From the repository root in PowerShell, choose a fresh directory for `K2_MEASURE_DIR`. The ignored test creates real sessions separately from the measured replay processes.

```powershell
$target = Join-Path ([System.IO.Path]::GetTempPath()) 'astra-judge-a'
$env:K2_MEASURE_DIR = Join-Path $target 'measure'
cargo build --release -j 2 --offline --manifest-path rust/Cargo.toml --target-dir $target -p c600-k2-judge
cargo test --release -j 2 --offline --manifest-path rust/Cargo.toml --target-dir $target -p c600-k2-judge --test replay release_inputs -- --ignored
foreach ($name in 'turns','words','literal') {
    $copy = Join-Path $env:K2_MEASURE_DIR $name
    & "$target/release/c600-k2-judge.exe" replay $copy --expect "$copy.json" --out "$copy-out.json"
}
```

The cases are 1,000 direct turns, 900 separate 500-letter words and a single 100,000-letter word at the literal word limit. Measure process start through exit, peak working set and report bytes independently for each.
