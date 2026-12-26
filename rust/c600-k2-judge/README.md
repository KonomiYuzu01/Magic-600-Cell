# K2 proof A

Run from a checkout with its verified Full assets and the I_a menu fixture.

```text
c600-k2-judge replay FOLDER --expect EXPECT.json --out OUT.json
```

Supply a closed, immutable solve copy including `journal`, `objects` and `notes`. Choose a **new** output file in an existing directory outside the solve. The report contains literal steps and recorded origins. Keep it private. No error and no field of the report names a folder of the machine: a fault that the session reader finds is given by its code alone.

## Independent boundary

The caller must supply a trusted JSON object from the run boundary. Deriving the expected length and last digest from the copy under review would defeat the clean-cut test. The test producer in `tests/support/mod.rs` shows the shape.

| Field | Source |
| --- | --- |
| `session` | Expected session name |
| `identity` | Complete Full identity block in journal form |
| `kernel` | Expected `c600_kernel::build()` string |
| `genesis` | Lowercase SHA-256 of the first canonical frame payload, including the start object name, profile and protected orbits |
| `jumble` | Complete I_a identity block with menu set, order and contract revision, needed by every solve with a turn, a crossing or a Jumble word |
| `length` | Final durable action order, zero at genesis |
| `frames` | Total frames including genesis and every reopening, even an opening with no actions |
| `last` | Last state digest, labels with Jumble off or exact poses with Jumble on |

Always supply `jumble`. A single turn (`twist.apply`) keeps its exact rotation with the menu that it was chosen from, also with Jumble off, so a solve with one turn ends with 4 without the block. The block belongs to the program's build, not to the solve, so one value serves a whole run.

The binary and library return 0 for a complete matching chronology, 2 for malformed or contradictory evidence and 4 for insufficient evidence. A torn frame is malformed. A whole missing suffix is insufficient. Exits 1 and 3 remain reserved. A failed report may contain the verified prefix and a mismatching action. Only exit 0 authorizes using the whole chronology.

## Reading the chronology

`entries` includes genesis and epoch boundaries in physical frame order. Only actions take a `number`. `caller` is who gave the command, `shell` in every action: a script's own run may cause no durable action, so another caller is a contradiction. Random epochs are identifiers. `domain` and `after_domain` distinguish puzzle mode from the two independent history stacks. `moves` and `layout` give the next undo and redo targets. `head` names the active mechanical node. `head_entry` and `applied` locate a partial word inside its original entry. A rollback step gives its gesture, direction, landed step and planned count. An interrupted gesture can end before that count.

Full steps are signed primitive letters. Jumble steps carry the cap and exact matrix in execution order, including transposed inverses in reverse order. Effect size counts net changed labelled slots or pieces with changed poses, as named by `effect_unit`. A crossing changes representation and takes no literal turns. Each action gives computed and recorded digests and the first differing field. A structural failure identifies its frame in the report.

Origins come from payload-bound notes, read as the program reads them. A line counts for an action only if it is whole and fits the action's order and digest. A write that failed leaves a cut line or a blank line, and the last line may lack its end; none of these is a fault by itself. An action that no line fits, or two, has no known origin. `ignored_notes` in a complete report counts the lines within the read limit that are not blank and fit no action; it is null in a failed one. A missing or unknown origin, an unrecognised row or an auxiliary `command_workspace` recording or playback frame without action digests gives exit 4. A note is an attribution by the producer. It cannot prove the solver saw, selected or authored anything.

## What makes a chronology contradictory

Beyond a digest, a target or a history that differs, exit 2 also stands for each of these:

* A command ID that comes twice, a rollback gesture whose ID comes twice, or a reopening under an earlier epoch.
* An action whose caller is not the shell.
* `session.reset` that does not end at solved, which is the solved poses with Jumble on, or that lacks its confirmation.
* `session.new` or `session.practice` anywhere but as the first action.

## Witnesses and limits

* The product and judge share the session reader, frame checks, object and transaction decoders, JSON, SHA-256, H-08 table (`docs/progress/1.0/command-table.json`), model checks, recipe parsing and star expansion. The session reader depends on the command crate transitively. Only tests invoke the command layer.
* The H-08 table alone decides the class of an action (a commit, a workspace record or a view) and the history that it stands in, for the product and for the judge. An error in the table passes both, so the table needs a read of its own.
* Full uses the verified primitive arrays directly. The judge composes its own source-to-destination maps and serializes all 259,800 labels. It never calls the kernel's effect, derive or replay functions.
* Jumble shares exact model tables, menu and rotation decoding, cut classification, matrix arithmetic, label projection and the exit invariants. The judge advances piece poses itself, retaining hidden frames through Full turns, and independently groups and hashes them. It never calls the product pose update or state digest.
* The session reader sees genesis plus one frame at a time. A temporary index with 40 bytes for each action and for genesis lives beside the output. It holds offsets and links, never state copies. In memory stand the command and gesture IDs, the names of the records with the actions that wrote them, the places of the note lines, and for each exit the running hash of its word. Replay rereads earlier witnesses for inverses. A crossing reads its branch back to the last exit, and a record write only the entries of the other history that it cuts, so the work grows with the solve and not with its square.
* Each letter of a Jumble word builds the engine's state from the judge's own poses, because the product's pose update is not called. That is the largest part of the time of a solve with much Jumble, and it is the same for each letter however long the solve is.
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

`release_long` makes one long solve with macros, typed words, single turns, notes, both histories, reopenings and episodes of Jumble. `K2_STRETCHES` is its number of stretches of 17 actions, and an episode of 12 follows each `K2_EPISODES` of them.

```powershell
$env:K2_STRETCHES = 50; $env:K2_EPISODES = 1
cargo test --release -j 2 --offline --manifest-path rust/Cargo.toml --target-dir $target -p c600-k2-judge --test replay release_long -- --ignored
```

Measured on 25 December 2026, headless, on a machine that was busy with other builds, so the processor time says more than the time on the clock:

| Actions | Episodes of Jumble | Processor time | Peak memory | Index | Report |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 752 | 25 | 61 s | 315 MB | 30 kB | 0.7 MB |
| 1,502 | 50 | 130 s | 315 MB | 60 kB | 1.4 MB |
| 3,600 | 0 | 29 s | 206 MB | 144 kB | 3.0 MB |
| 5,579 | 15 | 88 s | 318 MB | 223 kB | 4.8 MB |

The first two rows were made by an earlier form of the workload with the same kinds of action, in which each stretch had its episode. The last solve was stopped after about 13 minutes and closed at its last whole action.
