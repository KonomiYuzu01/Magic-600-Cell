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
- The host file has `version: 2`, `journal_sha256`, `written` and `events`. Each
  event has `n` and `kind`. `written` gives, for every kind, how many events the
  host wrote: a lost event is then seen, and the time is **not provable**. The
  shell writes `key`, `button`, `drag` and `scroll` events from input dispatch,
  including repeated key presses. The document service writes `edit` with
  `inserted` and `removed` character counts for each accepted edit, including
  paste, replacement and edit undo. Equal-length replacements and reverted edits
  still cost their full insertions and removals.
- The host writes `preview` for each built preview, including replacements, with a
  unique `id`, `script` (the job ID of the script that prepared it, or null) and
  `recipe_sha256` over the exact prepared recipe.
- `job_start` and `job_end` each add an `id` and a timestamp `ns` from the same
  monotonic run clock. Start at host admission and end on any terminal outcome,
  including failure or cancellation. Use run-unique positive integer job IDs.
  A `script_start` between those events uses the same job `id`, the number `n` of
  the input event that started it as `input`, and a `source_sha256` over the exact
  script text bytes. Use a job ID per script invocation. The judge prices one
  `script_check` per such start and one `script_design` per distinct digest. Each
  job's entire duration counts, even if it overlaps another job or a thinking
  charge.
- The host writes `commit` for each durable move commit, in the journal's order:
  its number `commit` from 1, the number of its `input` event and the `id` of the
  `preview` it applied, or null for a direct twist. One input starts one script or
  makes one commit. An input or a preview that a commit needs and that is null or
  not there makes the time **not provable**; one that names something else is
  refused.
- The replay file has `version: 2`, the retained `model` ID, `journal_sha256`,
  the exact `solved` boolean and `commits`. Each durable move commit has `n`,
  `origin` (one of `script`, `forked`, `hand`, `unknown`), booleans `undone` and
  `discarded`, `recipe_sha256` over the exact committed recipe, which has to be
  that of its preview, and its ordered `steps`. Include given-up branches and partial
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
  boundary, including the start. The orbit has to be the piece's own in the retained
  model, which the judge reads itself. A step that moves nothing has neither a factor
  nor a homecoming. Compute these against the whole chronology, including non-commit
  undo and redo transitions. Use empty lists where appropriate.
  Mark an origin unknown unless the replay has independent evidence for the entire
  recipe's origin.

Run the judge with three positional files, host, replay and stretch, then supply
`--host-sha256`, `--replay-sha256`, `--approved-sha256` and `--output`. The default
table is beside the module. Use `--charges` for the approved copy. No charge has a
default: one that is unset and needed makes the time **not provable**.
`--range decision=60:300` also shows the hours with both ends of that range, for a
thinking class only and once for each; no verdict reads it.

The report is labelled "played by an agent, timed by a model of a person". It gives
the three thresholds of the standard expert unit with their exact numbers: at least
95 percent of the factors prepared by the solver's own scripts, at most 900 commits
and at most 100 hours. Shown numbers are cut towards failing: a share is rounded down
and hours are rounded up. Every unit owes its part on how the
program feels to somebody who has just opened it
([first feel](../../../docs/progress/1.0/k2-first-feel.md)): `--feel` takes it, one
object with `version: 1`, `journal_sha256` and the form's members. It completes the
report and changes no verdict. The command ends with 0 when all three thresholds hold
and that part is whole, with 3 when only that part is missing, with 1 when a threshold
does not hold, and with 2 when the evidence is refused. A scored ES pass also
needs the full replay, provenance and product evidence required by the expert-unit
rules.
