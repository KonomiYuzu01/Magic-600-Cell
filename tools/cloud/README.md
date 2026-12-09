# Cloud runs on GCP

These scripts run work on Google Cloud Spot VMs that delete themselves.

- `gcp_run.sh` runs the heavy headless suites on Linux.
- `gcp_run_windows.sh` runs ADR-D03's reduced solver-agent run, and its probe, on Windows.

Every VM has a hard cost cap in code (`cost.sh`). A cloud result is functional evidence only. It never counts as
Windows/DirectX, input, long-session or performance evidence.

You run each command below in **Google Cloud Shell** (the `>_` button at the top of the Cloud Console). Cloud Shell
already has `gcloud` and your sign-in. Run the commands in this order.

## 0. Every time: open the repository in Cloud Shell

```bash
git clone https://github.com/KonomiYuzu01/Magic-600-Cell.git   # first time only
cd Magic-600-Cell && git pull
gcloud config set project <your-project-id>
```

The run scripts come from this checkout. The VM builds the product from the commit you give it, which must be pushed
to GitHub.

## 1. Once: the runner account and the bucket

```bash
bash tools/cloud/gcp_setup.sh
```

This creates the service account `m600-runner` and the private bucket `gs://<project>-m600-runs`. The account can
use objects in that bucket and nothing else.

## 2. Once: the private repository's deploy key

`<owner>/<name>` stands for the private repository of the run's batches. The integrator gives you its real name in
chat; this page never names it. The d03 suites and the deploy-key script refuse to run without `PRIVATE_REPO`.

```bash
PRIVATE_REPO=<owner>/<name> bash tools/cloud/gcp_setup_deploy_key.sh
```

The script:

- creates a key and stores its private half as the secret `m600-private-deploy-key`;
- lets only `m600-runner` read that secret;
- prints the **public** half;
- shreds its local copy of the key.

Then add the public key on GitHub:

1. Open `https://github.com/<owner>/<name>/settings/keys/new`.
2. Title: `m600-runner`.
3. Key: paste the printed line.
4. Tick **Allow write access**, then click **Add key**.

The key works only on that repository. It is the one secret allowed on GCP.

## 3. Before the run: upload J0's reach inputs from your computer

Put the files of J0's out folder in `gs://<project>-m600-runs/inputs/j0-reach/`. The probe does not need them.

**Option A, with gcloud on your computer.** Install the Google Cloud CLI, sign in with `gcloud auth login`, and set
the project. Then run:

```bash
gcloud storage cp --recursive "<path to the J0 out folder>/*" gs://<project>-m600-runs/inputs/j0-reach/
gcloud storage ls --recursive gs://<project>-m600-runs/inputs/j0-reach/
```

The second command lists what arrived.

**Option B, in the browser.**

1. In the Cloud Console, open **Cloud Storage**, then **Buckets**, then `<project>-m600-runs`.
2. Click **Create folder** and name it `inputs`. Open it, and create the folder `j0-reach` inside.
3. Open `j0-reach`, then click **Upload** and choose **Upload files** (or **Upload folder**).
4. Choose the files of the J0 out folder.

Only J0's inputs go in that folder. Never upload `work/loop-memory/`, personal databases, Taste Lab images or any
key.

## 4. The probe (1 to 2 hours)

```bash
bash tools/cloud/gcp_run_windows.sh <commit-sha> probe --dry   # shows the VM, its worst case and the budget used
bash tools/cloud/gcp_run_windows.sh <commit-sha> probe
```

Setup takes about an hour. Then the probe runs the product window with WARP, the software renderer. When it ends,
read the result with the command that the script printed last:

```bash
gcloud storage cat gs://<project>-m600-runs/<run-id>/logs/summary.txt
```

The `PROBE` line in that file gives:

- the D3D12 adapter;
- whether DirectComposition started;
- pass or fail;
- the seconds per run.

A second line, `PROBE-HEADLESS`, records whether the shell started with Godot's `--headless` flag, whether it
opened only the chrome, and its exit code.

If WARP fails, the fallback is `GPU=t4 bash tools/cloud/gcp_run_windows.sh ...`: one T4 Virtual Workstation on
`n1-standard-8` in `europe-west2-b`. The VM installs the GRID driver that `windows/startup.ps1` pins (vGPU 20.2, Windows
driver 596.86) and restarts. The probe logs `nvidia-smi`'s licence and driver model: D3D12 needs the RTX vWS licence and
WDDM.

## 5. The run, and later the acceptance re-run

```bash
PRIVATE_REPO=<owner>/<name> bash tools/cloud/gcp_run_windows.sh <commit-sha> d03-run   # default cap 10 hours
PRIVATE_REPO=<owner>/<name> SEALED_PATH=adr-d03/sealed/defects-3.json.gz.b64 SEALED_SHA256=<hash of list 3> \
  bash tools/cloud/gcp_run_windows.sh <commit-sha> d03-rerun   # default cap 6 hours
```

The run uses sealed list 2 as Fable bound it, `adr-d03/sealed/defects-2-bound-b.json.gz.b64`, by default; the re-run
has no default and must name its list. The VM checks the list's SHA-256 after
decoding it, and refuses the unit on a mismatch. The acceptance re-run names list 3 and its hash, as shown above. The
integrator gives you that hash.

Give the printed **run id** to the integrator. The run's agents then push their batches to the private repository,
in `adr-d03/run/<run-id>/batch-<n>/`. The VM:

1. plays the public reference batch (`renderer/shell/d03_reference/`) before any batch, and pushes
   `adr-d03/run/<run-id>/REFERENCE`, one line per unit (E-F13). If a unit fails, the VM plays no batch and ends with
   exit code 40; REFERENCE says which unit failed and why. This is the only place the window lane is proved, as the
   free rehearsal runner has no GPU. Wait for REFERENCE before the agents start;
2. plays each batch;
3. pushes the results back to the private repository;
4. stops when `adr-d03/run/<run-id>/END` appears, or 30 minutes before the cap.

The batch format is in the header of `windows/run.ps1`.

### An answer after play (E-F1)

A batch may hold `answer` units beside `solve` units. An answer unit answers one attempt that has already been played,
from that attempt's own dumps, without playing again. Its `script` is an answer file, format
`magic600-d03-unit-answer/1`, with `unit` (`<profile>/<fixture>`), `attempt` (1 or 2), `answer` and an optional `note`.
The manifest gives the unit's `profile` and `fixture`, `sealed`, and, for a sealed unit, its `seed`, which names the
attempt's key. The VM runs `solve_test.py --answer` for it, with the suite's ledger, and decodes no list.

- The attempt must have been played, with its dumps kept, and its script must not have answered already.
- Each attempt takes one answer. A second answer to the same attempt is refused.
- An answer is not an attempt: the two-attempt cap is unchanged.
- A unit judged on its screen (`lv4-protect`, `lv7-macro`, `lv8-star`) takes an answer file too, for its findings and
  friction: any answer it carries is recorded and completes nothing, as the screen alone does.
- The answer's record, `answer.json`, gives the attempt's completion in the report. A wrong answer is recorded and does
  not complete.

### The judged report (E-F5)

After `END` the VM writes `report.json` and pushes it. Then it waits for the judge's verdicts on that report:
`adr-d03/<tree>/<run-id>/judged.json`, format `magic600-d03-judged/1`. It waits up to 90 minutes, and never past 30
minutes before the cap.

When the file arrives, the VM decodes the sealed list again and writes `report-judged.json`, with the catch rate and
false alarms. Then it pushes that file. Choose the run's hours so that the wait fits.

### J0's reach half (E-F6): what is ready and what waits

What the VM now has for a reach unit:

- **The fixture.** Setup writes the D02 session fixture of `wj-ia-300` (E-F4).
- **The build.** The reach half plays on the run's own build, the one setup builds at the run's commit. No frozen D02
  build is on the VM. `run.ps1` passes no `--build`, `track_j.py` takes the newest build, and J0's record keeps the
  build that each half used.
- **A guard on the desktop.** A reach unit is refused before it starts when the desktop cannot hold its names file's
  window.

What waits: **a desktop of at least 2000x1200.** The names file fixes the window at J1's 2000x1200, and J0's record
binds the file by its SHA-256. GCE's display, the Google Graphics Array, offers at most 1920x1200, with or without the
T4's GRID driver. The free GitHub runner offers less. So no reach unit can run on either, and the guard refuses it.
Three ways out, each beyond track E:

1. **A virtual display driver on the VM** (an IddCx indirect display) that adds a 2000x1200 or larger mode. Cost: a
   pinned, hash-checked driver and a setup step to install it, and a probe run to show that Godot's D3D12 window and
   DirectComposition use it. Installing a driver is an owner decision (AGENTS.md, "Ask the owner"), and the driver is
   not on the allowlist.
2. **A Remote Desktop session to the VM itself at 2000x1200**, with the GPU used for remote sessions. Cost: a new
   session model (the logon, the run task, the foreground rule, the warm-up and the probe), and a new rehearsal.
3. **A new J0 draw by the owner at a resolution the VM holds** (for example 1880x1080). This changes J0's protocol, so
   it needs Fable and the owner.

## The cost cap

Each run is refused, before anything is created:

- when its hours × the worst-case hourly price in `cost.sh` is above `COST_CAP_USD` (default 25);
- when the D03 budget would go over USD 50 in all, counted across the probe, the run and the re-runs (the budget's
  record is `gs://<project>-m600-runs/ledger/d03.json`; the owner set USD 40 on 6 December 2026 and raised it to
  USD 50 on 9 December 2026, as the ledger counts each run's worst case and the re-runs had used it up);
- while any VM named `m600-*` exists.

The worst cases at the defaults are:

| Run | Cap | Worst case |
| --- | --- | --- |
| Probe | 2 hours | USD 3.48 |
| Run | 10 hours | USD 17.40 |
| Re-run | 6 hours | USD 10.44 |

Together these come to USD 31.32 of the USD 50.

To see how much of the budget is used:

```bash
gcloud storage cat gs://<project>-m600-runs/ledger/d03.json
```

## After the run: remove the key

```bash
PRIVATE_REPO=<owner>/<name> bash tools/cloud/gcp_setup_deploy_key.sh --delete
gcloud storage rm --recursive gs://<project>-m600-runs/inputs/j0-reach/
```

Then delete the key on GitHub. Open `https://github.com/<owner>/<name>/settings/keys`, find the
`m600-runner` key, and click **Delete**.

## If a VM is left over

A VM normally deletes itself. If one cannot, `--max-run-duration` deletes it at its cap. A VM that powered itself off
(it could not read its own name or zone) must be deleted by hand. To find one:

```bash
gcloud compute instances list --filter="name ~ ^m600-"
```

Then delete it:

```bash
gcloud compute instances delete <name> --zone=<zone>
```

## Progress pictures from a free runner

The **Windows capture** workflow (`.github/workflows/windows-capture.yml`) costs nothing and uses no cloud project. It
runs only on request, on a GitHub-hosted `windows-2025` runner. It builds the product as the rehearsal does, plays a
tour of existing `d02` scripts on sample data with `tools/cloud/windows/capture.ps1`, and copies the desktop about five
times a second. The artifact `windows-capture` holds PNG files and `index.json` for one day.

```bash
gh workflow run windows-capture.yml --ref <branch>
gh workflow run windows-capture.yml --ref <branch> -f scenes=smoke,tuning
```

The runner has no GPU and a small desktop. The pictures show progress; they are never Windows/DirectX, input,
long-session or performance evidence. When `index.json` says `chrome_only`, the core drew no picture on the runner.
