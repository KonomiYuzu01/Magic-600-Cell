# K2 owner stretch

You have **at most 30 minutes, including setup**. Play at your normal pace, even
if you are tired. You can stop at any time. A helper prepares a disposable
session, operates the recorder and shows you the results. You only use the
program window. The recorder still needs wiring and a rehearsal.

| Time | What to do |
| --- | --- |
| 0-2 min | The helper opens the disposable session, prepares a tiny scratch script with a planted error and starts recording. |
| 2-9 min | Type notes in separate bursts. Type and edit the script, including deletions and replacements. Use key presses, buttons, scroll and drag. |
| 9-23 min | Plan a small correction and a script idea. Run the script, wait for its output and fix the error. Switch to a new orbit, compare geometry, consider the end of its buffers, read the previews and commit once. |
| 23-30 min | Repeat the short actions as needed at your normal pace. The helper stops recording by minute 30 and closes the disposable session. |

Aim for five separately measured rows for every input, edit or preview class the run
may need, and one complete episode for each thinking class. The helper shows you
the longest measured rows, including slow ones. Fill in the needed charges in
[time_charges.json](time_charges.json) with positive seconds per unit. Preserve the
stretch as captured. Before the agent plays, approve one SHA-256 over the two binary
SHA-256 digests concatenated in order, table first and stretch second. A run using a
class with an unset charge, too few stretch rows, or a row exceeding its charge is
**not provable**. Waits are measured by the host during play.

## Evidence for the judge

Each file is a single UTF-8 JSON object. Field sets are closed. Numbered lists start
at 1 and continue without gaps. The host and the independent replay tool seal their
complete files and publish their SHA-256 digests to the verifier through a trusted
channel. Both files carry the same digest of the complete, immutable journal used
for replay. The verifier holds the owner's approval digest from before the run.
Keep private text, key identities, names and paths out of the files and report.

- The stretch has `version: 1` and `rows`. Each row has `n`, `kind`, `units` and
  measured `seconds`. The name in `kind` is a charge-table key. An `edit` unit is
  one inserted or removed Unicode code point. Measure edits in natural bursts.
  Every other row represents one episode and has one unit.
- The host file has `version: 1`, `journal_sha256` and `events`. Each event has
  `n` and `kind`. The shell writes `key`, `button`, `drag` and `scroll` events
  from input dispatch, including repeated key presses. The document service writes
  `edit` with `inserted` and `removed` character counts for each accepted edit,
  including paste, replacement and edit undo. Equal-length replacements and reverted
  edits still cost their full insertions and removals. The host writes `preview` with
  a unique `id` for each built preview, including replacements.
- `job_start` and `job_end` each add an `id` and a timestamp `ns` from the same
  monotonic run clock. Start at host admission and end on any terminal outcome,
  including failure or cancellation. Use run-unique positive integer job IDs.
  A `script_start` between those events uses the same job `id` and a
  `source_sha256` over the exact script text bytes. Use a job ID per script
  invocation. The judge prices one `script_check` per such start and one
  `script_design` per distinct digest. Each job's entire duration counts, even
  if it overlaps another job or a thinking charge.
- The replay file has `version: 1`, the retained `model` ID, `journal_sha256`,
  the exact `solved` boolean and `commits`. Each durable move commit has `n`,
  `origin` (one of `script`, `forked`, `hand`, `unknown`), booleans `undone` and
  `discarded`, and its ordered `steps`. Include given-up branches and partial
  undo commits. Mark a commit undone if any of it was taken back during play, even
  if later redone. Undo and redo actions affect the replay and fate flags. The judge derives
  `decision` from all commits, `diagnosis` from the union of undone and discarded
  commits, one `solve_plan` and 35 `orbit_plan` charges.
- Each replay step has `turns`, `effect_sha256`, `factors` and `home`. The digest
  covers the complete sparse net, as little-endian unsigned 32-bit source and
  destination slot pairs sorted by source, omitting fixed slots. List each qualifying
  orbit once as `[orbit, kind]`. The kinds are `cycle`, `frame_pair`, `frame_triple`
  and `buffer_end`. List permanent homecomings as `[piece, orbit, home_before]`
  with model IDs and a boolean for whether the piece was home at any earlier step
  boundary, including the start. Compute these against the whole chronology,
  including non-commit undo and redo transitions. Use empty lists where appropriate.
  Mark an origin unknown unless the replay has independent evidence for the entire
  recipe's origin.

Run the judge with three positional files, host, replay and stretch, then supply
`--host-sha256`, `--replay-sha256`, `--approved-sha256` and `--output`. The default
table is beside the module. Use `--charges` for the approved copy. The report gives
exact hours, labelled "played by an agent, timed by a model of a person", and the
independent share and commit results. A scored ES pass also needs the full replay,
provenance and product evidence required by the expert-unit rules.
