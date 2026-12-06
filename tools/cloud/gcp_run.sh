#!/usr/bin/env bash
# Run one heavy headless suite of the public repository on a GCP Spot VM, keep its logs in a bucket,
# and delete the VM when the suite ends.
#
# Sprint rules (AGENTS.md, owner 30 November 2026): local work first; every instance is Spot with
# --max-run-duration; the VM clones only the public repository at a given commit; nothing private and
# no key is uploaded; no self-hosted runner; a cloud result is headless source and fixture evidence,
# never Windows/DirectX, input, long-session or performance evidence.
#
# Run tools/cloud/gcp_setup.sh once first. Then run this in Google Cloud Shell, which has gcloud and the
# owner's sign-in:
#   bash gcp_run.sh <commit-sha> <suite> [hours] [--dry]
# --dry, before or after hours, prints what would be created and creates nothing.
# Suites (the same commands as CI's full tier and .github/workflows/lp2-full.yml):
#   full-replay      JUMBLING_FULL_REPLAY=1 rust_candidate, rust_corrections and command_route
#   jumble-on-layer  the whole-fixture oracle equality of c600-jumble-tool, release build, --ignored
#   rust-full        cargo test --no-fail-fast on the whole Rust workspace
# Hours: the hard cap on the VM's life, 1 to 12 (default 8). The VM deletes itself when the suite ends;
# --max-run-duration deletes it at the cap in any case, and a Spot preemption deletes it too.
# Identity: the VM runs as m600-runner@<project>.iam.gserviceaccount.com with the cloud-platform scope, so
# IAM alone limits what code at that commit can do with the VM's token. gcp_setup.sh gives the account
# roles/storage.objectUser on the log bucket and nothing else; this script grants it
# roles/compute.instanceAdmin.v1 on the one VM it creates, so that the VM can delete itself.
# Logs: gs://<project>-m600-runs/<run-id>/logs/, synced every ten minutes and at the end. summary.txt there
# is the short result to read once: suite, sha, exit code, start and end, up to 20 failing tests and the
# sha256 of each log. The last line this script prints is the command that reads it.
# A VM that cannot read its own metadata uploads what it has and powers itself off. Stopping a VM clears
# its termination time, so --max-run-duration does not delete it then; find and delete such a VM by hand:
#   gcloud compute instances list --filter="name ~ ^m600-"
# Overrides: ZONE (default europe-west2-c), MACHINE (default c2d-standard-16), COST_CAP_USD (default 25): the run
# is refused, before any gcloud call, when hours x the worst-case hourly price of tools/cloud/cost.sh is above it,
# or when the machine type or zone is not in that price table.
# The gcloud pages cited below were checked on 30 November 2026; cloud.google.com/... now redirects to
# docs.cloud.google.com/....
set -euo pipefail

REPO_URL="https://github.com/KonomiYuzu01/Magic-600-Cell.git"
ZONE="${ZONE:-europe-west2-c}"; MACHINE="${MACHINE:-c2d-standard-16}"
refuse() { echo "refused: $*" >&2; exit 2; }

(( $# >= 2 )) || refuse "usage: bash gcp_run.sh <commit-sha> <suite> [hours] [--dry]"
SHA="$1"; SUITE="$2"; shift 2
HOURS=8; HOURS_GIVEN=""; DRY=""
for arg in "$@"; do
  if [[ "$arg" == "--dry" ]]; then DRY=1
  elif [[ -z "$HOURS_GIVEN" ]]; then HOURS="$arg"; HOURS_GIVEN=1
  else refuse "unexpected argument $arg"; fi
done
[[ "$SHA" =~ ^[0-9a-f]{40}$ ]] || refuse "give the full 40-character commit sha"
case "$SUITE" in full-replay|jumble-on-layer|rust-full) ;; *) refuse "unknown suite $SUITE";; esac
[[ "$HOURS" =~ ^([1-9]|1[0-2])$ ]] || refuse "hours must be 1 to 12, without leading zeros"
# The hard cost cap: hours x the table's worst-case hourly price, at most COST_CAP_USD (default 25).
source "$(dirname "${BASH_SOURCE[0]}")/cost.sh"
cost_rate linux "$MACHINE" none "$ZONE"
cost_check_cap "$HOURS"

# https://docs.cloud.google.com/sdk/gcloud/reference/config/get
if ! PROJECT="$(gcloud config get project 2>/dev/null)"; then
  refuse "gcloud config get project failed; is gcloud installed and signed in?"
fi
[[ -n "$PROJECT" && "$PROJECT" != "(unset)" ]] || refuse "no gcloud project is set (gcloud config set project <id>)"
# A project id has 6 to 30 lowercase letters, digits and hyphens, starts with a letter and does not end with a
# hyphen (https://docs.cloud.google.com/resource-manager/docs/creating-managing-projects); <id>-m600-runs is then
# a valid bucket name unless it begins with "goog" (https://docs.cloud.google.com/storage/docs/buckets, Bucket
# names). A legacy domain-scoped id such as example.com:name, with '.' and ':', cannot name a bucket.
[[ "$PROJECT" =~ ^[a-z][a-z0-9-]{4,28}[a-z0-9]$ && "$PROJECT" != goog* ]] \
  || refuse "project id '$PROJECT' cannot name the bucket gs://$PROJECT-m600-runs"
RUNNER="m600-runner@${PROJECT}.iam.gserviceaccount.com"
BUCKET="gs://${PROJECT}-m600-runs"
RUN_ID="$(date -u +%Y%m%dT%H%M%SZ)-${SUITE}-${SHA:0:8}"
NAME="m600-${SUITE}-$(date -u +%m%d%H%M)"
SUMMARY="$BUCKET/$RUN_ID/logs/summary.txt"

# https://docs.cloud.google.com/sdk/gcloud/reference/iam/service-accounts/describe
gcloud iam service-accounts describe "$RUNNER" --project="$PROJECT" >/dev/null 2>&1 \
  || refuse "the runner account $RUNNER does not exist; run tools/cloud/gcp_setup.sh once in Cloud Shell"
# https://docs.cloud.google.com/sdk/gcloud/reference/storage/buckets/describe
gcloud storage buckets describe "$BUCKET" >/dev/null 2>&1 \
  || refuse "the log bucket $BUCKET does not exist; run tools/cloud/gcp_setup.sh once in Cloud Shell"

STARTUP="$(mktemp)"; trap 'rm -f "$STARTUP"' EXIT
cat > "$STARTUP" <<'VM'
#!/usr/bin/env bash
# Runs as root at boot (https://docs.cloud.google.com/compute/docs/instances/startup-scripts/linux). It reads
# its parameters from the instance metadata, runs one suite, writes logs/summary.txt, syncs the logs to the
# bucket and deletes its own VM.
set -uo pipefail
export PATH="$PATH:/snap/bin" DEBIAN_FRONTEND=noninteractive HOME=/root PYTHONDONTWRITEBYTECODE=1 PYTHONUTF8=1
# rustup-init 1.29.3 and its published sha256 (download pattern and .sha256 files:
# https://rust-lang.github.io/rustup/installation/other.html; the value is the content of
# https://static.rust-lang.org/rustup/archive/1.29.3/x86_64-unknown-linux-gnu/rustup-init.sha256).
RUSTUP_VERSION=1.29.3
RUSTUP_SHA256=b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55
# The Rust that CI uses: linux-rust.yml takes the runner image's preinstalled Rust and pins none; its full
# run 46328369186 on main (30 November 2026, image ubuntu24/20261122.23) printed rustc 1.100.0 (0ef1bc386 2026-11-09).
RUST_TOOLCHAIN=1.100.0
# uv 0.12.20 as the release tarball and its published sha256 (the content of
# https://github.com/astral-sh/uv/releases/download/0.12.20/uv-x86_64-unknown-linux-gnu.tar.gz.sha256, the same
# digest GitHub lists for the asset); the tarball holds one folder with uv and uvx (uv-installer.sh of that
# release unpacks it with --strip-components 1).
UV_VERSION=0.12.20
UV_SHA256=6590717592ace991ff83a63fef799e3ad9d33ecc8f96c5d6bdd732496e79337f

WORK=/var/m600; LOGS=/var/m600/logs; START="$(date -u +%FT%TZ)"
DEST=""; SHA=""; SUITE=""; REPO=""; NAME=""; ZONE=""; UPLOADER=""; TEE=""
mkdir -p "$LOGS" && cd "$WORK" || { echo "cannot create $LOGS; powering off"; systemctl poweroff; exit 1; }
exec 3>&1 4>&2
exec > >(tee -a "$LOGS/run.log") 2>&1
TEE=$!

# The metadata server, with the retries its page recommends:
# https://docs.cloud.google.com/compute/docs/metadata/querying-metadata (name and zone:
# https://docs.cloud.google.com/compute/docs/metadata/predefined-metadata-keys).
md() {
  curl -fsS --retry 5 --retry-connrefused --max-time 10 -H 'Metadata-Flavor: Google' \
    "http://metadata.google.internal/computeMetadata/v1/instance/$1"
}
read_md() {  # read_md VAR KEY: set VAR, or fail when the read fails or the value is empty
  local value
  value="$(md "$2")" && [[ -n "$value" ]] || { echo "metadata: could not read instance/$2"; return 1; }
  printf -v "$1" '%s' "$value"
}

# rsync puts the folder's contents under DEST/logs and needs only object permissions there
# (https://docs.cloud.google.com/sdk/gcloud/reference/storage/rsync,
# https://docs.cloud.google.com/storage/docs/access-control/iam-gcloud); flock keeps uploads one at a time.
upload() {
  [[ -n "$DEST" ]] && command -v gcloud >/dev/null || return 1
  flock "$WORK/upload.lock" gcloud storage rsync "$LOGS" "$DEST/logs" --recursive --quiet >/dev/null 2>&1
}
upload_final() {
  local try
  [[ -n "$DEST" ]] || { echo "no log destination: nothing uploaded"; return 1; }
  for try in 1 2 3; do upload && return 0; sleep 30; done
  echo "the final upload failed"; return 1
}
stop_logging() {  # no more periodic uploads, and run.log complete before its hash goes into the summary
  local i
  [[ -z "$UPLOADER" ]] || kill "$UPLOADER" 2>/dev/null
  exec 1>&3 2>&4
  for i in $(seq 50); do
    [[ -n "$TEE" ]] && kill -0 "$TEE" 2>/dev/null || break
    sleep 0.1
  done
}

# --- summary: begin (tests/test_gcp_run.py runs this block on sample logs) ---
failing_tests() {  # the failing tests named in the suite logs, each once, in log order
  local log
  for log in "$LOGS"/*.log; do
    [[ -f "$log" && "${log##*/}" != run.log ]] || continue
    # cargo: "test NAME ... FAILED", "error: test failed, to rerun pass `-p ...`" and the "`-p ...`" lines
    # under "error: N targets failed:"; the Python checks (unittest): "FAIL: NAME" and "ERROR: NAME".
    sed -nE -e 's/^test (.+) \.\.\. FAILED$/\1/p;t' \
      -e 's/^error: test failed, to rerun pass `([^`]+)`.*$/target \1/p;t' \
      -e 's/^[[:space:]]+`(-p [^`]+)`$/target \1/p;t' \
      -e 's/^(FAIL|ERROR): (.+)$/\2/p' "$log"
  done | awk '!seen[$0]++'
}
write_summary() {  # write_summary EXIT: logs/summary.txt, the short result a session reads once (30 lines at most)
  local names count=0 log
  names="$(failing_tests)"
  [[ -z "$names" ]] || count="$(printf '%s\n' "$names" | grep -c .)"
  {
    echo "suite ${SUITE:-unknown} at ${SHA:-unknown}"
    echo "exit code $1"
    echo "start $START, end $(date -u +%FT%TZ) (UTC)"
    if (( count == 0 )); then
      echo "failing tests: none named in the logs"
    elif (( count > 20 )); then
      echo "failing tests: $count, the first 20:"
    else
      echo "failing tests: $count"
    fi
    [[ -z "$names" ]] || printf '%s\n' "$names" | head -n 20 | sed 's/^/  /'
    echo "sha256 of the logs:"
    for log in "$LOGS"/*.log "$LOGS"/identity.txt; do  # identity.txt is missing when the VM halts early
      if [[ -f "$log" ]]; then printf '  %s  %s\n' "$(sha256sum < "$log" | cut -d' ' -f1)" "${log##*/}"; fi
    done
  } > "$LOGS/summary.txt"
}
# --- summary: end ---

halt_vm() {  # a metadata read failed: never go on with an empty value; upload what exists and power off
  echo "stopping at $(date -u +%FT%TZ): $1"
  echo 20 > "$LOGS/exit_code"
  stop_logging
  write_summary "20 ($1)"
  upload_final
  echo "powering off: --max-run-duration does not delete a stopped VM, so delete this one by hand"
  systemctl poweroff
  exit 1
}
finish() {  # finish EXIT: summary, final upload, then the VM deletes itself
  local try
  echo "exit=$1 at $(date -u +%FT%TZ)"
  echo "$1" > "$LOGS/exit_code"
  stop_logging
  write_summary "$1"
  upload_final
  # https://docs.cloud.google.com/sdk/gcloud/reference/compute/instances/delete. The VM's own role binding is
  # made just after the VM starts and can take minutes to apply
  # (https://docs.cloud.google.com/iam/docs/access-change-propagation), so retry for ten minutes.
  for try in $(seq 10); do
    gcloud compute instances delete "$NAME" --zone="$ZONE" --quiet && exit 0
    sleep 60
  done
  echo "the VM could not delete itself; --max-run-duration deletes it at the cap"
  exit 1
}

read_md DEST attributes/m600-dest || halt_vm "metadata m600-dest unreadable"
read_md SHA attributes/m600-sha || halt_vm "metadata m600-sha unreadable"
read_md SUITE attributes/m600-suite || halt_vm "metadata m600-suite unreadable"
read_md REPO attributes/m600-repo || halt_vm "metadata m600-repo unreadable"
read_md NAME name || halt_vm "metadata name unreadable"
read_md ZONE zone || halt_vm "metadata zone unreadable"
ZONE="${ZONE##*/}"  # projects/PROJECT_NUM/zones/ZONE
[[ "$SHA" =~ ^[0-9a-f]{40}$ ]] || halt_vm "metadata m600-sha is not a commit sha"
command -v gcloud >/dev/null || halt_vm "gcloud is not on this image"

echo "run $SUITE at $SHA on $NAME in $ZONE, start $START"
( while sleep 600; do upload; done ) >/dev/null 2>&1 &
UPLOADER=$!
apt-get update -q && apt-get install -yq build-essential pkg-config git curl || finish 10
curl --proto '=https' --tlsv1.2 -fsSL -o "$WORK/rustup-init" \
    "https://static.rust-lang.org/rustup/archive/$RUSTUP_VERSION/x86_64-unknown-linux-gnu/rustup-init" \
  && echo "$RUSTUP_SHA256  $WORK/rustup-init" | sha256sum --check --strict - \
  && chmod +x "$WORK/rustup-init" \
  && "$WORK/rustup-init" -y --no-modify-path --profile minimal --default-toolchain "$RUST_TOOLCHAIN" \
  || finish 11
curl --proto '=https' --tlsv1.2 -fsSL -o "$WORK/uv.tar.gz" \
    "https://github.com/astral-sh/uv/releases/download/$UV_VERSION/uv-x86_64-unknown-linux-gnu.tar.gz" \
  && echo "$UV_SHA256  $WORK/uv.tar.gz" | sha256sum --check --strict - \
  && mkdir -p /opt/uv && tar -xzf "$WORK/uv.tar.gz" --no-same-owner --strip-components=1 -C /opt/uv \
  && [[ -x /opt/uv/uv ]] \
  || finish 12
export PATH="/root/.cargo/bin:/opt/uv:$PATH"
git clone -q "$REPO" repo && cd repo && git checkout -q "$SHA" || finish 13
uv python install 3.14.7 && uv venv -q --python 3.14.7 .venv || finish 14
uv pip install -q --python .venv/bin/python --no-deps --only-binary=:all: --require-hashes -r tools/python/engine.txt \
  || finish 15
export PATH="$PWD/.venv/bin:$PATH"
{ uname -srm; python -VV; rustup --version; rustc --version --verbose; cargo --version; uv --version; git rev-parse HEAD; } \
  > "$LOGS/identity.txt" 2>&1

code=0
case "$SUITE" in
  full-replay)
    for check in rust_candidate rust_corrections command_route; do
      JUMBLING_FULL_REPLAY=1 python "tests/test_jumbling_${check}.py" > "$LOGS/${check}.log" 2>&1
      c=$?; echo "$check exit=$c"; (( c == 0 )) || code=$c
    done ;;
  jumble-on-layer)
    (cd rust && cargo test --release --locked --offline -p c600-jumble-tool --test jumble_on_layer -- --ignored) > "$LOGS/jumble_on_layer.log" 2>&1
    code=$? ;;
  rust-full)
    # --no-fail-fast as in .github/workflows/linux-rust.yml: every test target runs after a failure.
    (cd rust && cargo test --locked --offline --no-fail-fast --workspace) > "$LOGS/rust_full.log" 2>&1
    code=$? ;;
  *)
    echo "unknown suite $SUITE"; code=2 ;;
esac
finish "$code"
VM

echo "project $PROJECT, zone $ZONE, machine $MACHINE (Spot), cap ${HOURS} h, suite $SUITE at $SHA"
echo "worst case $(cost_fmt "$COST_WORST_CENTS") ($(cost_fmt "$COST_RATE_CENTS") an hour, prices of $COST_TABLE_DATE), cap USD $COST_CAP_USD"
echo "runner $RUNNER, logs $BUCKET/$RUN_ID/logs/"
# https://docs.cloud.google.com/sdk/gcloud/reference/compute/instances/create, with
#   --provisioning-model=SPOT --instance-termination-action=DELETE:
#     https://docs.cloud.google.com/compute/docs/instances/create-use-spot
#   --max-run-duration=<hours>h (30s to 120d; time limits work with Spot VMs):
#     https://docs.cloud.google.com/compute/docs/instances/limit-vm-runtime
#   a user-managed account with --scopes=cloud-platform, so that IAM roles limit it:
#     https://docs.cloud.google.com/compute/docs/access/create-enable-service-accounts-for-instances
#   --metadata-from-file=startup-script=FILE:
#     https://docs.cloud.google.com/compute/docs/instances/startup-scripts/linux
#   --project and --quiet are gcloud-wide flags: https://docs.cloud.google.com/sdk/gcloud/reference
CREATE=(gcloud compute instances create "$NAME" --project="$PROJECT" --zone="$ZONE" --machine-type="$MACHINE"
  --provisioning-model=SPOT --instance-termination-action=DELETE --max-run-duration="${HOURS}h"
  --service-account="$RUNNER" --scopes=cloud-platform
  --image-family=ubuntu-2404-lts-amd64 --image-project=ubuntu-os-cloud
  --boot-disk-size=100GB --boot-disk-type=pd-balanced
  --metadata="m600-sha=$SHA,m600-suite=$SUITE,m600-dest=$BUCKET/$RUN_ID,m600-repo=$REPO_URL"
  --metadata-from-file="startup-script=$STARTUP")
# Self-delete for this VM only: roles/compute.instanceAdmin.v1 bound on the one instance
# (https://docs.cloud.google.com/sdk/gcloud/reference/compute/instances/add-iam-policy-binding; the role can be
# granted on a single instance, and a principal with it only there cannot create instances:
# https://docs.cloud.google.com/compute/docs/access/iam). That is narrower than a project-level binding with an
# IAM condition on the name prefix m600-, which would let one run's VM stop or delete another run's VM.
GRANT=(gcloud compute instances add-iam-policy-binding "$NAME" --project="$PROJECT" --zone="$ZONE"
  --member="serviceAccount:$RUNNER" --role=roles/compute.instanceAdmin.v1)
if [[ -n "$DRY" ]]; then
  printf '%q ' "${CREATE[@]}"; echo
  printf '%q ' "${GRANT[@]}"; echo
  echo "dry run, nothing created; a run would write its summary to $SUMMARY"
  exit 0
fi

"${CREATE[@]}"
STATUS=0
if ! "${GRANT[@]}" >/dev/null; then
  echo "warning: $NAME cannot delete itself; --max-run-duration deletes it after ${HOURS} h" >&2
  STATUS=1
fi
echo "started $NAME. Full logs: gcloud storage ls $BUCKET/$RUN_ID/logs/"
echo "summary, to read once the run ends: gcloud storage cat $SUMMARY"
exit "$STATUS"
