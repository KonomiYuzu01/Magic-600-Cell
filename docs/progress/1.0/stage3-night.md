# The owner's night command (S3-07): the design in detail

Status: a design of 31 December 2026. Nothing here is built. The package [S3-07](stage3-packages.md#s3-07-the-owners-night-command-design) holds the goal,
the switches, the six parts, the two questions, the exit codes and the acceptance, and it wins where the two differ. This page adds what must never happen,
how a night is written down and gone on with, the time limits, and what ends each kind of item.

The command plays one program at a time. What it leaves stays on the machine; only the summary, which holds no path, is read into the ledger.

## 1. What must never happen

| | Never | What holds it |
| --- | --- | --- |
| N1 | Something that was not played reads as passed | Every planned item ends as `passed`, `failed` or `not played` with a reason; the three counts add up to the plan; exit 0 only when all are `passed` |
| N2 | A power cut or a restart takes finished results with it | One line for each start and each end, appended to `items.jsonl` and flushed to the disk; a cut-off last line is dropped |
| N3 | A resume plays a finished item again, or leaves out an unfinished one | Section 3 |
| N4 | A fault of the machine is booked as a fault of the program | The items that led to an early stop are `not played`, and a resume plays them |
| N5 | A green second try hides a red first one | Every try stays in `items.jsonl` and in the summary; `failed` is never overwritten |
| N6 | Two windows at once | Before each item: no process of the build's engine and runtime runs, nor of the engine in a K2 program folder. `launch.product_running` looks only for the images that it is given, so it gets both |
| N7 | The command declares what nobody said | It asks at every start that measures, a resume too |
| N8 | A path in the summary | Every text goes through one filter, and the writer refuses a line that still holds a drive, network or home path |

## 2. Items

An item is one child process with its own new folder, its outer time limit and its pass line. `night_plan.json` holds the parts in order, each with its limit in
minutes and its items' commands. The scripts of part 3 and their states come from the runner's lane file
([stage3-runner.md](stage3-runner.md)), so that no second list of states exists.

In part 5 each task is an item of its own: `rehearse.py M1 --out <out>/<stamp>/plain/M1`, not `all`. `rehearse.py` refuses a folder that is not empty, so a play of
`all` that is cut off would begin again with the first task. `judge_runs.py <out>/<stamp>/plain` finds the reports one level deeper. It judges only the units
that it finds, so the command also counts its lines: 33 for the three plays.

```json
{"item": "window-scripts/two-views", "try": 1, "event": "start"}
{"item": "window-scripts/two-views", "try": 1, "event": "end", "result": "passed", "exit": 0, "seconds": 38.0, "mismatches": 0, "line": "M600_D02_RUN_PASS script=two-views steps=23 mismatches=0"}
```

The file's first line names the round, the commit, the build identity, the digest of the plan, the graphics card, the driver and the display. The summary holds
these, the answers to the two questions, and every try of every item, with the three numbers where they were measured.

## 3. Stopping and going on

`-Resume <stamp>` refuses with exit 2 when the commit, the build identity or the plan's digest is another one. A changed driver or display does not stop it; it
stands in the summary's first line, and each result names the start under which it was played. Then:

| The item's last line | What a resume does |
| --- | --- |
| `end`, `passed` or `failed` | Keeps it |
| `end`, `not played` | Plays it |
| `start` without an `end` | Renames its folder to `<name>.cut-<try>` and plays it as the next try |
| none | Plays it |

`-Hours` counts from the new start. Ctrl+C stops the running child's process tree, writes the summary and exits 3. A restart by Windows Update is a cut like any
other: the command cannot prevent it, and the owner goes on with `-Resume` the next evening.

## 4. Time limits

An outer limit has to be longer than the program's own. Otherwise the program is stopped before it can write why, and its record is lost.

| Program | Its own limit | Outer limit |
| --- | --- | --- |
| `d02_run.py`, `d02_layout.py` | 240 s, then it stops the shell and compares | 900 s, as in `sitting.py` |
| `gate_d02.py --row`, `--occlusion` | up to 970 s at `deep-2` | 3,600 s, as in `sitting.py` |
| `presentmon_run.py run --short-trace --runs 1` | the shell's, from the state | 900 s, as in `sitting.py` |
| `close_probe.py` | 900 s to open and 1,800 s to exit | 3,000 s |
| `track_j.py --reduced --only j1` | not measured | 3,600 s |
| `launch.py --cold-start` | none that is known | 300 s |
| `rehearse.py`, one task | the task's `limits.minutes` in `tasks.json`, 15 to 60 | those minutes and 15 more |

A part does not start when its limit would end after `-Hours`; a later, shorter part may still fit. Within a part the next item does not start when the part's
limit has passed: without this the 106 plays of part 3 could take the whole night. What is left is `not played: time`.

| Part | Limit | Where it comes from |
| --- | --- | --- |
| 1 | 35 min | The quiet wait of up to 30 minutes and a look of about two |
| 2 | 130 min | About 90: ten rows of 2 minutes, four of 11 at `deep-2`, four short looks of 2, and 17 for `--occlusion` (the sitting of 27 November 2026, [adr-d02-gate-results.md](adr-d02-gate-results.md)) |
| 3 | 120 min | 60 to 90, an estimate of S3-12 |
| 4 | 120 min | The two closes may take 45 minutes each; the rest is not measured |
| 5 | 120 min | Not measured |
| 6 | 90 min | Not measured; its program is not built |

Together 615 minutes, so eight hours may not hold them all. What does not fit goes on with `-Resume`.

## 5. What ends an item

Exit 0 without the pass line is `failed`, and so is the pass line with another exit.

| Item | `passed` when |
| --- | --- |
| The quick look and the four PresentMon rows | Exit 3, `runs=1/1` and `verdict=insufficient`, and the record `pm-row.json` gives no reason but `insufficient-runs`, `short-trace` and `state-overridden`. The three numbers go into the summary. `invalid` (exit 4) is played once more; `not-met` is `failed` |
| A gate row | Exit 0 and a `D02_GATE` line with `pass=true` |
| `--occlusion` | Exit 0 and a `D02_OCCLUSION` line for each of the two presets |
| A window script | Exit 0 and `M600_D02_RUN_PASS` |
| The two closes, the keys | `M600_CLOSE_PROBE_PASS`, `M600_D02_J1_PASS` |
| `glance.py --check` | Exit 0 |
| The cold start | Three launches with exit 0, then `met` from `cold_start.py` |
| A reference task | `playable: 1 of 1` |
| The judge | Exit 0 and a line for each of the 33 units |
| A damaged overlay | `playable: 1 of 1`, and `look` under `customisations` in `report.json` is `set aside` or `unreadable`; for the changed value it is `used` |
| The catalogue and the journeys | S3-05's result lines: one for each planned id, and none `not as stated`. The ids that are `not played` are counted apart |

A part whose program does not exist, today part 6, is `not played: no program`.

Lane A of the player writes `work/stage3/<round>/results.jsonl` whole at its end. So the night writes the lines of part 6 to a file of its own beside it, and S3-16
joins the two.

## 6. Early stops

| When | What becomes of the item |
| --- | --- |
| Three starts in a row in which the window did not open | All three are `not played` |
| A graphics driver event since the item began, or exit 6 of `presentmon_run.py` | `failed`: the event is a finding. Nothing more is played until its cause is known (S3-15) |
| Less than 20 GB free on the disk of the checkout or of `out`, looked at before each item | The next item is `not played` |
| A process of the program is still there after its item, for instance after a close that hangs | The item keeps its result; nothing is started over it (S3-13) |

`gate_conditions.gpu_events` is asked after every item that used the graphics card. It also returns the logs that it could not read; those are named in the
summary and are never taken as clean. The summary's first line gives the reason of a stop and the count of `failed`, since exit 3 wins over exit 1.

## 7. Before the start

All checks of the package run, and all that fail are printed together. In addition: `<out>` lies outside the checkout, as `rehearse.py` demands, its disk has the
space too, and the display has at least 2000 x 1200, which 36 of the scripts need.

**Without an administrator.** PresentMon needs an administrator PowerShell, and so do the quick look and four rows, nothing else. The package refuses to start
without one. Proposed: the refusal names a switch `-NoMeasure`, which leaves those five items out exactly as a "no" to a question does, says so in the first line
and ends with exit 3. The nights of the other parts then need no administrator, and the quick look can be played apart with `-Only`.

## 8. What is reused

- From `tools/perf/d03/sitting.py`: `stop_tree` and `utc` are functions. `run_logged`, `verify`, `wait_quiet` and `declarations` are methods of its class `Sitting` and
  read its arguments and answers. Move their bodies to functions that the class calls, and keep `tests/test_d03_sitting.py` green without a change to it.
  `declarations` gives back the recorded answer on a resume; the night asks again (N7).
- Two functions do not fit, and the night has its own in their place: `check_build` builds a product when there is none and looks at three folders only, and
  `owner_start` waits for Enter and plays a dry run first.
- `sitting.ps1` is the pattern for the wrapper. `rehearse.py` gets `--safe on|off` as S3-14 says.

## 9. The rehearsal

`-Rehearse` plays on a free runner, on the chrome lane, and is never evidence. It asks nothing and measures nothing.

| Part | Rehearsed with |
| --- | --- |
| 1 and 2 | `tools/cloud/windows/rehearse_gate.py`, which plays `presentmon_run.py` and `gate_d02.py` on the chrome lane with a stand-in for `nvidia-smi`: one short look and row `D11` with 20 seconds. The job installs PresentMon as `d03-sitting-rehearsal.yml` does. Without the core no row can pass there; the item is good when the shell started and ended, `d02-screen.jsonl` is not empty and the tool came to its score |
| 3 | `smoke` through `capture_play.py` |
| 4 | `glance.py --check` |
| 5 | Not on a runner: the unit starts the program with Direct3D 12. It is named as `not rehearsed` |
| 6 | One entry marked `runner`, once `play_window.py` exists |

After the third part the rehearsal cuts itself off and goes on with `-Resume`, which has to play nothing twice. Exit 0 means that all but the parts named as `not
rehearsed` were good.

## 10. Tests

`tests/test_stage3_night.py`, on fakes as `tests/test_d03_sitting.py`, added to `CHECKS` in `tools/ci/run_headless.py`. Beside the package's list:

- a cut after each line of `items.jsonl` and in the middle of one: the resume plays every item to an end exactly once and loses none;
- three starts that fail, then a resume: the three are played; a red item, then a resume: it stays red and is not played;
- the part's limit in the middle of part 3; a child that outlives its outer limit; exit 0 without the pass line;
- a "no" on the first evening and a "yes" on the second; `invalid` and then `insufficient`: both tries are in the summary;
- a judge that finds 32 of 33 units; an event log that cannot be read; a path in a child's last line.

## 11. Open

- `-NoMeasure` (section 7): the integrator decides, since it is a switch that the package does not have.
- Whether `rehearse.py` may be changed while run 2's driver is frozen; else the call goes into `tools/stage3/`.
- The limits of the parts 4 to 6, after the first night.
