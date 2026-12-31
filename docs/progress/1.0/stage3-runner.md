# The sharded runner workflow (S3-06): the design in detail

Status: a design of 31 December 2026. Nothing here is built. The package [S3-06](stage3-packages.md#s3-06-the-sharded-runner-workflow-design) holds the
goal, the files, the inputs, the caps and the acceptance, and it wins where the two differ. This page adds the forms of the files, the rules by which no
result gets lost, the changes to the two capture scripts, and what past runs have measured.

A run here is functional evidence of the window without the puzzle. It is never evidence of Windows with DirectX, input, long sessions or speed, and the
report says so in its first line.

## 1. What must never happen

| | Never | What holds it |
| --- | --- | --- |
| R1 | A planned script that was not played reads as passed | The report compares the plan's names with the names in the shards' `index.json`, one by one |
| R2 | A shard that died, was cancelled or ran out of time goes unseen | The report runs always, and fails unless the jobs `plan` and `play` both ended with `success` and each shard's index is there |
| R3 | A script without its fixture is played as if it had one | It is not started; its exit reads `fixture failed`, which is red for `judged` and no pass for `picture only` |
| R4 | A second, green run hides a red one | Nothing is tried twice in the workflow. The report names the attempt; a pass counts towards `judged` only in the first attempt |
| R5 | A dying shard takes its finished results with it | `index.json` is written anew after every scene, not only at the end as today |
| R6 | A private thing leaves | Hosted runners, sample data and no secret; the driver's logs stay on the runner; the report fails on a path in any text it joins |

A red script goes into the ledger before anybody uses GitHub's "Re-run failed jobs". Red once and green once is `unconfirmed`, as S3-12 says.

## 2. The lane file

`tools/stage3/runner_lane.json`, one entry for each file of `renderer/shell/d02_scripts/`:

```json
{
 "format": "magic600-stage3-runner-lane/1",
 "scripts": {
  "smoke": {"lane": "picture only", "state": null, "seconds": 16, "passes": [], "reason": "not yet passed three times"},
  "two-views": {"lane": "picture only", "state": "wj-ia-300", "seconds": 33, "passes": [], "reason": "reads the core, which a runner lacks"},
  "gate-g1": {"lane": "not here", "state": null, "seconds": 0, "passes": [], "reason": "reads drawn frames"}
 }
}
```

- `state` is the state that the script is played with, from the groups of S3-12: `wj-ia-300` for C and D, `ia-40` for E1, `nu-c0` for E2, else `null`. With
  `null`, `d02_run.py` takes the state that the script itself names, and none for a script of the base puzzle. The night command reads the states here too, so
  that they stand in one place.
- `passes` holds the run ids of the last passes in a row, each from a first attempt. `judged` needs three; the plan refuses it with fewer. One failure empties
  the list and takes the script back to `picture only`. The integrator writes the file; the report prints the lines to change.
- `gate-*`, `motion` and `sweep` are `not here`.

## 3. The plan

`runner_plan.py` reads the lane file and the asked names and writes `plan.json`, the artifact that each shard reads:

```json
{
 "format": "magic600-stage3-runner-plan/1", "commit": "<40 hex>", "set": "scripts",
 "shards": [{"id": 1, "fixtures": ["wj-ia-300"], "scenes": [{"name": "two-views", "lane": "picture only", "state": "wj-ia-300"}]}],
 "not_here": [{"name": "gate-g1", "reason": "reads drawn frames"}]
}
```

- Scripts go to the shards longest first, each to the lightest, as `tools/ci/run_headless.py` does with its checks. A script without a time counts as 30 seconds.
- `fixtures` holds the states that the shard's scripts really use, those that a script names itself included. Twelve scripts name `wj-ia-300` themselves:
  group E3, group J, and `d03-c-click-rule`, `d03-c-fit-1280`, `d03-c-fit-2000` and `d03-c-status` of group G.
- It refuses with exit 2: a script of the folder that the lane file does not name, a name in the lane file without a script, an unknown asked name, a number of
  shards outside 1 to 8, and an empty selection.
- `catalogue`, `journeys` and `all` are refused until `tools/stage3/play_window.py` (S3-05) exists.

## 4. Changes to the capture scripts

`capture.ps1` without the new arguments does what it does today, since `windows-capture.yml` uses it.

- `-Plan <file> -Shard <number>` in place of `-Scenes`. The scenes, their states and the fixtures come from the plan.
- It writes each fixture of the shard, with today's limit of 20 minutes for each, and records each exit in `index.json`. The scenes of a fixture that failed are
  not started (R3). The check is needed here, because `d02_run.py` refuses a missing fixture only for the scripts in its table `ON_FIXTURE` and plays the others
  without one.
- `index.json` is written after every scene, to a temporary name first and then moved.
- A scene's folder keeps its number, and every character of its name outside `a-z`, `0-9` and `-` becomes `-`. Catalogue ids hold `/`, `#`, `.` and `_`.
- `capture_play.py` takes `none` as a state, and calls `d02_layout.register()`, without which `layout-1280` and `layout-1280-repair` have no expectation. For an
  entry of the catalogue or a journey it calls S3-05's player.

## 5. The report

`runner_report.py` runs with `if: always()` and prints one table: script, lane, shard, exit, seconds. The same goes into `report.json`, one entry for each
script by name, with the commit, the run id, the attempt, the set and the scripts that are `not here` with their reasons. It exits 1 when

- `plan` or `play` did not end with `success`;
- a shard's index is missing, does not parse, or names another commit;
- a planned script is missing, or stands there twice;
- a `judged` script has any exit but `0`;
- no picture was taken in the whole run;
- a text holds a drive, network or home path.

A `picture only` script that failed is named and does not fail the report. One that passed is named as a candidate.

The report joins the texts only. The pictures stay in the shards' artifacts, one day each; `gh run download` puts them side by side, and the screening script
reads them there ([stage3-screening.md](stage3-screening.md)). A second artifact with all pictures would only copy them.

**The sets of the player.** A shard then also uploads the player's result lines (`id`, `lane`, `build`, `result`, `reason`), without which S3-16 has no results
from the runners. The report asks for one line for each planned id and counts each `result`. `not played` and `not shown` are never a pass.

**The set `night`.** One job without shards runs `tools/stage3/night.ps1 -Rehearse` in the checkout that setup makes. The report then judges that job alone.

## 6. What has been measured

| What | Time | Run |
| --- | --- | --- |
| Setup with the product build | 12 min 1 s, 11 min 42 s, 19 min 42 s | `windows-capture.yml` of 8 and 9 December 2026 (48099373112, 48259438539); `d03-sitting-rehearsal.yml` of 28 December (52205899536), the same two phases |
| The fixture `wj-ia-300` | 33 s | both capture runs |
| A scene | 25 s on average, about 57 s for a glance script | 40 scenes in 16.5 minutes on 9 December |

- The 103 scripts that can play need about 45 minutes in all, by that average. So one shard is done in about an hour, and five in about half an hour. The
  shards are for the catalogue; the stop rule of 90 minutes of setup is far away, and a shared build is not needed.
- On the chrome lane 30 of 30 scripts passed on 8 December and 30 of 39 on 9 December. The window was maximized in all of them, scripts that ask for 1280x720 or
  2000x1200 included, so maximizing alone does not fail a script. At least five of the nine failures read what only the core gives. `layout-1280` and
  `layout-1280-repair` have not been played there.
- K2 has changed the window since. These runs are no passes for `judged`.

## 7. Tests

`tests/test_stage3_runner.py`, on made files, added to `CHECKS` in `tools/ci/run_headless.py`:

- the plan: each refusal of section 3; the lane file against the folder; the fixtures of a script that names its own state; `judged` with two passes refused;
- the report goes red for: a missing shard, a cut-off index, another commit, a script that is missing, a script that is there twice, `fixture failed` and
  `timeout` on a `judged` script, a job that was cancelled, a path in a reason;
- the report stays green for a red `picture only` script, and names it; a shard with a single scene reads as a list.

Then the dispatch of the package: two scripts, one of them wrongly `judged`, red for that one only.

## 8. Order of work

1. The lane file, the plan and their tests. 2. The report and its tests. 3. The two capture scripts. 4. The workflow file, merged first, since GitHub
dispatches only what the default branch holds; then the two-script dispatch and `set=scripts`. 5. After S3-05 and S3-07: the other sets.

## 9. Open

- How many windows the catalogue needs: one start for each entry of lane B would take 25 seconds each. S3-05 decides how many entries share a start.
- Whether `scripts` runs with one shard for a start.
