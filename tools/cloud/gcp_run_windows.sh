#!/usr/bin/env bash
# Run ADR-D03's reduced solver-agent run, or its probe, on a GCP Windows Spot VM (owner, 6 December 2026).
#
#   bash gcp_run_windows.sh <commit-sha> <suite> [hours] [--dry]
#
# Suites:
#   probe       1 to 2 hours (default 2): build the product at the commit, then record the D3D12 adapter that Godot
#               and the core use, whether DirectComposition starts, and the wall time of d02_run.py's smoke script
#               on its public sample fixture. Writes a PROBE line to summary.txt. Uses no private input.
#   d03-run     1 to 12 hours (default 10): build, then play the batches that the run's agents push to the owner's
#               private repository, adr-d03/run/<run-id>/batch-<n>/, and push each batch's results back.
#   d03-rerun   1 to 12 hours (default 6): the acceptance re-run, the same loop under its own run id and its own
#               tree, adr-d03/rerun/<run-id>/batch-<n>/, which is also its ledger root.
# --dry, before or after hours, prints the VM, its worst case and the ledger's sum, and creates nothing.
#
# The run's agents stay in Claude Code cloud sessions; the VM only builds the product, plays their step scripts
# with drivers that call no model, and returns dumps and reports. No Claude or API credential goes to GCP. The one
# secret on GCP is the private repository's deploy key (tools/cloud/gcp_setup_deploy_key.sh), which only the d03
# suites read. A VM result is functional evidence only, never Windows/DirectX, input, long-session or performance
# evidence (AGENTS.md "Evidence and publishing").
#
# Machine: Windows Server 2025 with Desktop Experience (image family windows-2025 of windows-cloud), Spot,
# c2d-standard-16, no GPU; the product window renders with WARP in an auto-logged-on console session. The fallback,
# MACHINE=n1-standard-8 GPU=t4, attaches one NVIDIA T4 Virtual Workstation (the T4 with its RTX vWS licence) and
# installs the GRID driver that tools/cloud/windows/startup.ps1 pins (vGPU 20.2, Windows driver 596.86).
#
# The hard cost cap (tools/cloud/cost.sh), checked before the VM is created:
# - hours x the table's worst-case hourly price must be at most COST_CAP_USD (default 25);
# - the d03 ledger, gs://<project>-m600-runs/ledger/d03.json, plus this run's worst case must be at most USD 50, the
#   D03 budget across the probe, the run and the re-runs; the run adds its worst case to the ledger before the VM is
#   created, and a VM that then fails to start keeps its entry (the ledger only ever over-counts);
# - no VM named m600-* may exist.
#
# Run tools/cloud/gcp_setup.sh once and, for the d03 suites, tools/cloud/gcp_setup_deploy_key.sh once; then run this
# in Google Cloud Shell from a checkout of this repository. tools/cloud/README.md is the owner's page.
# Logs: gs://<project>-m600-runs/<run-id>/logs/, synced every ten minutes and at the end, with summary.txt. The VM
# deletes itself when the suite ends; --max-run-duration deletes it at the cap in any case, and a Spot preemption
# deletes it too.
# Overrides: ZONE (default europe-west2-c; europe-west2-b with GPU=t4), MACHINE (default c2d-standard-16; with GPU=t4
# it must be n1-standard-8), GPU (none or t4), COST_CAP_USD (default 25), and for the d03 suites PRIVATE_REPO
# (required: <owner>/<name> of the private repository on GitHub, which the public files never name), SEALED_PATH and
# SEALED_SHA256: the sealed defect list in the private repository (gzip -9n, then base64 on one line) and the SHA-256
# of its decoded content, which run.ps1 checks before any unit uses it (defaults for d03-run: list 2; d03-rerun is
# refused unless both name its list, list 3).
# The gcloud pages cited below were checked on 6 December 2026; cloud.google.com/... now redirects to
# docs.cloud.google.com/....
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_URL="https://github.com/KonomiYuzu01/Magic-600-Cell.git"
PRIVATE_REPO="${PRIVATE_REPO:-}"
SECRET=m600-private-deploy-key
# d03-rerun must name its list (list 3): the defaults below are list 2 as Fable bound it at CS (defects-2-bound-b), the
# run's, and only d03-run takes them.
SEALED_GIVEN=0; [[ -n "${SEALED_PATH:-}" && -n "${SEALED_SHA256:-}" ]] && SEALED_GIVEN=1
SEALED_PATH="${SEALED_PATH:-adr-d03/sealed/defects-2-bound-b.json.gz.b64}"
SEALED_SHA256="${SEALED_SHA256:-5244aac81afc7ff70fc6034ccf8bef5c1f62b4f9b6d03a48f03effd4a7c9b06f}"
BUDGET=d03
GPU="${GPU:-none}"
if [[ "$GPU" == t4 ]]; then
  MACHINE="${MACHINE:-n1-standard-8}"; ZONE="${ZONE:-europe-west2-b}"
else
  MACHINE="${MACHINE:-c2d-standard-16}"; ZONE="${ZONE:-europe-west2-c}"
fi
refuse() { echo "refused: $*" >&2; exit 2; }

(( $# >= 2 )) || refuse "usage: bash gcp_run_windows.sh <commit-sha> <probe|d03-run|d03-rerun> [hours] [--dry]"
SHA="$1"; SUITE="$2"; shift 2
HOURS=""; DRY=""
for arg in "$@"; do
  if [[ "$arg" == "--dry" ]]; then DRY=1
  elif [[ -z "$HOURS" ]]; then HOURS="$arg"; [[ -n "$HOURS" ]] || refuse "hours must not be empty"
  else refuse "unexpected argument $arg"; fi
done
[[ "$SHA" =~ ^[0-9a-f]{40}$ ]] || refuse "give the full 40-character commit sha"
case "$SUITE" in
  probe) HOURS="${HOURS:-2}"; [[ "$HOURS" =~ ^[12]$ ]] || refuse "hours must be 1 or 2 for the probe" ;;
  d03-run) HOURS="${HOURS:-10}" ;;
  d03-rerun) HOURS="${HOURS:-6}" ;;
  *) refuse "unknown suite $SUITE (probe, d03-run or d03-rerun)" ;;
esac
[[ "$HOURS" =~ ^([1-9]|1[0-2])$ ]] || refuse "hours must be 1 to 12, without leading zeros"
case "$GPU" in
  none) [[ "$MACHINE" == c2d-standard-16 || "$MACHINE" == n1-standard-8 ]] \
          || refuse "machine type $MACHINE is not one of the owner's two (c2d-standard-16, or n1-standard-8 with GPU=t4)" ;;
  t4) [[ "$MACHINE" == n1-standard-8 ]] || refuse "the T4 fallback runs on n1-standard-8, not $MACHINE" ;;
  *) refuse "GPU must be none or t4" ;;
esac
if [[ "$SUITE" == d03-* ]]; then
  [[ -n "$PRIVATE_REPO" ]] || refuse "set PRIVATE_REPO=<owner>/<name>, the private repository of the run's batches"
  [[ "$PRIVATE_REPO" =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]] || refuse "PRIVATE_REPO must be <owner>/<name>"
  PRIVATE_URL="git@github.com:$PRIVATE_REPO.git"
  [[ "$SUITE" != d03-rerun || "$SEALED_GIVEN" == 1 ]] \
    || refuse "d03-rerun names its sealed list: set both SEALED_PATH and SEALED_SHA256 (list 3); list 2 is the run's"
  [[ "$SEALED_PATH" =~ ^adr-d03/sealed/[A-Za-z0-9._-]+\.json\.gz\.b64$ ]] \
    || refuse "SEALED_PATH must name adr-d03/sealed/<name>.json.gz.b64 in the private repository"
  [[ "$SEALED_SHA256" =~ ^[0-9a-f]{64}$ ]] || refuse "SEALED_SHA256 must be 64 lowercase hex digits"
fi
for f in startup.ps1 run.ps1; do
  [[ -f "$HERE/windows/$f" ]] || refuse "tools/cloud/windows/$f is missing beside this script"
done
# The per-run cap: arithmetic only, before any gcloud call.
source "$HERE/cost.sh"
cost_rate windows "$MACHINE" "$GPU" "$ZONE"
cost_check_cap "$HOURS"

# https://docs.cloud.google.com/sdk/gcloud/reference/config/get
if ! PROJECT="$(gcloud config get project 2>/dev/null)"; then
  refuse "gcloud config get project failed; is gcloud installed and signed in?"
fi
[[ -n "$PROJECT" && "$PROJECT" != "(unset)" ]] || refuse "no gcloud project is set (gcloud config set project <id>)"
# The same project id check as gcp_run.sh: the id must be able to name the bucket gs://<id>-m600-runs.
[[ "$PROJECT" =~ ^[a-z][a-z0-9-]{4,28}[a-z0-9]$ && "$PROJECT" != goog* ]] \
  || refuse "project id '$PROJECT' cannot name the bucket gs://$PROJECT-m600-runs"
RUNNER="m600-runner@${PROJECT}.iam.gserviceaccount.com"
BUCKET="gs://${PROJECT}-m600-runs"
RUN_ID="$(date -u +%Y%m%dT%H%M%SZ)-${SUITE}-${SHA:0:8}"
NAME="m600-w-${SUITE}-$(date -u +%m%d%H%M)"
DEADLINE="$(date -u -d "+${HOURS} hours" +%FT%TZ)"
SUMMARY="$BUCKET/$RUN_ID/logs/summary.txt"

# https://docs.cloud.google.com/sdk/gcloud/reference/iam/service-accounts/describe
gcloud iam service-accounts describe "$RUNNER" --project="$PROJECT" >/dev/null 2>&1 \
  || refuse "the runner account $RUNNER does not exist; run tools/cloud/gcp_setup.sh once in Cloud Shell"
# https://docs.cloud.google.com/sdk/gcloud/reference/storage/buckets/describe
gcloud storage buckets describe "$BUCKET" >/dev/null 2>&1 \
  || refuse "the log bucket $BUCKET does not exist; run tools/cloud/gcp_setup.sh once in Cloud Shell"
if [[ "$SUITE" == d03-* ]]; then
  # https://docs.cloud.google.com/sdk/gcloud/reference/secrets/describe
  gcloud secrets describe "$SECRET" --project="$PROJECT" >/dev/null 2>&1 \
    || refuse "the secret $SECRET does not exist; run tools/cloud/gcp_setup_deploy_key.sh once in Cloud Shell"
  # https://docs.cloud.google.com/sdk/gcloud/reference/storage/ls
  gcloud storage ls "$BUCKET/inputs/j0-reach/" >/dev/null 2>&1 \
    || echo "warning: $BUCKET/inputs/j0-reach/ is empty; J0's reach units will fail (tools/cloud/README.md)" >&2
fi
# The zone must offer the machine type and, for the fallback, the T4 Virtual Workstation:
# https://docs.cloud.google.com/sdk/gcloud/reference/compute/machine-types/describe and
# https://docs.cloud.google.com/sdk/gcloud/reference/compute/accelerator-types/describe
gcloud compute machine-types describe "$MACHINE" --project="$PROJECT" --zone="$ZONE" >/dev/null 2>&1 \
  || refuse "zone $ZONE does not offer $MACHINE; set ZONE to another $COST_REGION zone"
if [[ "$GPU" == t4 ]]; then
  gcloud compute accelerator-types describe nvidia-tesla-t4-vws --project="$PROJECT" --zone="$ZONE" >/dev/null 2>&1 \
    || refuse "zone $ZONE does not offer nvidia-tesla-t4-vws; set ZONE to another $COST_REGION zone"
fi
cost_refuse_running "$PROJECT"
cost_ledger_read "$BUCKET" "$BUDGET"
cost_ledger_check "$BUDGET"
BUDGET_CAP="$(cost_budget_cap_cents "$BUDGET")"

echo "project $PROJECT, zone $ZONE, machine $MACHINE (Spot, Windows Server 2025), GPU $GPU, cap ${HOURS} h, suite $SUITE at $SHA"
echo "worst case $(cost_fmt "$COST_WORST_CENTS") ($(cost_fmt "$COST_RATE_CENTS") an hour, prices of $COST_TABLE_DATE), cap USD $COST_CAP_USD"
echo "budget $BUDGET: the ledger holds $(cost_fmt "$COST_LEDGER_SUM") of $(cost_fmt "$BUDGET_CAP"); after this run $(cost_fmt $(( COST_LEDGER_SUM + COST_WORST_CENTS )))"
echo "run id $RUN_ID, runner $RUNNER, logs $BUCKET/$RUN_ID/logs/"

METADATA="m600-sha=$SHA,m600-suite=$SUITE,m600-run-id=$RUN_ID,m600-dest=$BUCKET/$RUN_ID,m600-bucket=$BUCKET"
METADATA+=",m600-repo=$REPO_URL,m600-deadline=$DEADLINE,m600-gpu=$GPU"
if [[ "$SUITE" == d03-* ]]; then
  METADATA+=",m600-private-repo=$PRIVATE_URL,m600-secret=$SECRET,m600-sealed-path=$SEALED_PATH"
  METADATA+=",m600-sealed-sha256=$SEALED_SHA256"
fi
# https://docs.cloud.google.com/sdk/gcloud/reference/compute/instances/create, with
#   --provisioning-model=SPOT --instance-termination-action=DELETE:
#     https://docs.cloud.google.com/compute/docs/instances/create-use-spot
#   --max-run-duration=<hours>h: https://docs.cloud.google.com/compute/docs/instances/limit-vm-runtime
#   a user-managed account with --scopes=cloud-platform, so that IAM roles limit it:
#     https://docs.cloud.google.com/compute/docs/access/create-enable-service-accounts-for-instances
#   --image-family=windows-2025 --image-project=windows-cloud, Windows Server 2025 Datacenter with Desktop
#     Experience (windows-2025-core is the Server Core family): https://docs.cloud.google.com/compute/docs/images/os-details
#   --enable-display-device, the virtual display device: https://docs.cloud.google.com/compute/docs/instances/enable-instance-virtual-display
#   windows-startup-script-ps1, run by the guest agent as SYSTEM at every boot:
#     https://docs.cloud.google.com/compute/docs/instances/startup-scripts/windows
#   the T4 Virtual Workstation, --accelerator=type=nvidia-tesla-t4-vws,count=1 with --maintenance-policy=TERMINATE:
#     https://docs.cloud.google.com/compute/docs/gpus/create-vm-with-gpus
CREATE=(gcloud compute instances create "$NAME" --project="$PROJECT" --zone="$ZONE" --machine-type="$MACHINE"
  --provisioning-model=SPOT --instance-termination-action=DELETE --max-run-duration="${HOURS}h"
  --service-account="$RUNNER" --scopes=cloud-platform
  --image-family=windows-2025 --image-project=windows-cloud
  --boot-disk-size=150GB --boot-disk-type=pd-balanced --enable-display-device)
if [[ "$GPU" == t4 ]]; then
  CREATE+=(--accelerator=type=nvidia-tesla-t4-vws,count=1 --maintenance-policy=TERMINATE)
fi
CREATE+=(--metadata="$METADATA"
  --metadata-from-file="windows-startup-script-ps1=$HERE/windows/startup.ps1,m600-run-ps1=$HERE/windows/run.ps1")
# Self-delete for this VM only, as gcp_run.sh does: roles/compute.instanceAdmin.v1 bound on the one instance
# (https://docs.cloud.google.com/sdk/gcloud/reference/compute/instances/add-iam-policy-binding).
GRANT=(gcloud compute instances add-iam-policy-binding "$NAME" --project="$PROJECT" --zone="$ZONE"
  --member="serviceAccount:$RUNNER" --role=roles/compute.instanceAdmin.v1)
if [[ -n "$DRY" ]]; then
  printf '%q ' "${CREATE[@]}"; echo
  printf '%q ' "${GRANT[@]}"; echo
  echo "dry run, nothing created and nothing added to the ledger; a run would write its summary to $SUMMARY"
  exit 0
fi

cost_ledger_add "$BUDGET" "$RUN_ID" "$NAME" "$SUITE" "$MACHINE" "$GPU" "$HOURS"
echo "added $(cost_fmt "$COST_WORST_CENTS") to $COST_LEDGER_OBJECT"
"${CREATE[@]}"
STATUS=0
if ! "${GRANT[@]}" >/dev/null; then
  echo "warning: $NAME cannot delete itself; --max-run-duration deletes it after ${HOURS} h" >&2
  STATUS=1
fi
echo "started $NAME. Setup takes about an hour before the suite starts. Full logs: gcloud storage ls $BUCKET/$RUN_ID/logs/"
if [[ "$SUITE" == d03-* ]]; then
  TREE=run; [[ "$SUITE" == d03-rerun ]] && TREE=rerun
  echo "the run's sessions push batches to adr-d03/$TREE/$RUN_ID/batch-<n>/ of the private repository, and END when done"
fi
echo "summary, to read once the run ends: gcloud storage cat $SUMMARY"
exit "$STATUS"
