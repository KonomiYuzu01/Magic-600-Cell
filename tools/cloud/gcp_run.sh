#!/usr/bin/env bash
# Run one heavy headless suite of the public repository on a GCP Spot VM, keep its logs in a bucket,
# and delete the VM when the suite ends.
#
# Sprint rules (AGENTS.md, owner 30 November 2026): local work first; every instance is Spot with
# --max-run-duration; the VM clones only the public repository at a given commit; nothing private and
# no key is uploaded; no self-hosted runner; a cloud result is headless source and fixture evidence,
# never Windows/DirectX, input, long-session or performance evidence.
#
# Run it in Google Cloud Shell, which has gcloud and the owner's sign-in:
#   bash gcp_run.sh <commit-sha> <suite> [hours]        create the VM and start the suite
#   bash gcp_run.sh <commit-sha> <suite> [hours] --dry  print what would be created, create nothing
# Suites (the same commands as CI's full tier and .github/workflows/lp2-full.yml):
#   full-replay      JUMBLING_FULL_REPLAY=1 rust_candidate, rust_corrections and command_route
#   jumble-on-layer  the whole-fixture oracle equality of c600-jumble-tool, release build, --ignored
#   rust-full        cargo test on the whole Rust workspace
# Hours: the hard cap on the VM's life (default 8, at most 12). The VM deletes itself when the suite
# ends; --max-run-duration deletes it at the cap in any case, and a Spot preemption deletes it too.
# Logs: gs://<project>-m600-runs/<run-id>/, uploaded every ten minutes and at the end.
# Overrides: ZONE (default europe-west2-c), MACHINE (default c2d-standard-16).
set -euo pipefail

REPO_URL="https://github.com/KonomiYuzu01/Magic-600-Cell.git"
SHA="${1:?commit sha}"; SUITE="${2:?suite}"; HOURS="${3:-8}"; DRY="${4:-}"
ZONE="${ZONE:-europe-west2-c}"; MACHINE="${MACHINE:-c2d-standard-16}"

[[ "$SHA" =~ ^[0-9a-f]{40}$ ]] || { echo "refused: give the full 40-character commit sha" >&2; exit 2; }
case "$SUITE" in full-replay|jumble-on-layer|rust-full) ;; *) echo "refused: unknown suite $SUITE" >&2; exit 2;; esac
[[ "$HOURS" =~ ^[0-9]+$ ]] && (( HOURS >= 1 && HOURS <= 12 )) || { echo "refused: hours must be 1 to 12" >&2; exit 2; }

PROJECT="$(gcloud config get-value project 2>/dev/null)"
[[ -n "$PROJECT" ]] || { echo "refused: no gcloud project is set" >&2; exit 2; }
REGION="${ZONE%-*}"
BUCKET="gs://${PROJECT}-m600-runs"
RUN_ID="$(date -u +%Y%m%dT%H%M%SZ)-${SUITE}-${SHA:0:8}"
NAME="m600-${SUITE}-$(date -u +%m%d%H%M)"

STARTUP="$(mktemp)"; trap 'rm -f "$STARTUP"' EXIT
cat > "$STARTUP" <<'VM'
#!/usr/bin/env bash
# Runs once as root at boot. Reads its parameters from the instance metadata.
set -uo pipefail
md() { curl -fsS -H 'Metadata-Flavor: Google' "http://metadata.google.internal/computeMetadata/v1/instance/$1"; }
SHA="$(md attributes/m600-sha)"; SUITE="$(md attributes/m600-suite)"; DEST="$(md attributes/m600-dest)"
REPO="$(md attributes/m600-repo)"; NAME="$(md name)"; ZONE="$(md zone)"; ZONE="${ZONE##*/}"
LOGS=/var/m600/logs; mkdir -p "$LOGS"; cd /var/m600
exec > >(tee -a "$LOGS/run.log") 2>&1
upload() { gcloud storage cp -r "$LOGS" "$DEST/" --quiet >/dev/null 2>&1 || true; }
( while sleep 600; do upload; done ) &
finish() { echo "exit=$1 at $(date -u +%FT%TZ)"; echo "$1" > "$LOGS/exit_code"; upload;
           gcloud compute instances delete "$NAME" --zone "$ZONE" --quiet; }

echo "run $SUITE at $SHA, start $(date -u +%FT%TZ)"
export DEBIAN_FRONTEND=noninteractive HOME=/root PYTHONDONTWRITEBYTECODE=1 PYTHONUTF8=1
apt-get update -q && apt-get install -yq build-essential pkg-config git curl || { finish 10; exit; }
curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal || { finish 11; exit; }
curl -LsSf https://astral.sh/uv/0.12.20/install.sh | sh || { finish 12; exit; }
export PATH="/root/.cargo/bin:/root/.local/bin:$PATH"
git clone -q "$REPO" repo && cd repo && git checkout -q "$SHA" || { finish 13; exit; }
uv python install 3.14.7 && uv venv -q --python 3.14.7 .venv || { finish 14; exit; }
uv pip install -q --python .venv/bin/python --no-deps --only-binary=:all: --require-hashes -r tools/python/engine.txt || { finish 15; exit; }
export PATH="$PWD/.venv/bin:$PATH"
{ uname -srm; python -VV; rustc --version --verbose; cargo --version; git rev-parse HEAD; } > "$LOGS/identity.txt"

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
    (cd rust && cargo test --locked --offline --workspace) > "$LOGS/rust_full.log" 2>&1
    code=$? ;;
esac
finish "$code"
VM

echo "project $PROJECT, zone $ZONE, machine $MACHINE (Spot), cap ${HOURS} h, suite $SUITE at $SHA"
echo "logs: $BUCKET/$RUN_ID/"
CREATE=(gcloud compute instances create "$NAME" --zone "$ZONE" --machine-type "$MACHINE"
  --provisioning-model=SPOT --instance-termination-action=DELETE --max-run-duration="${HOURS}h"
  --image-family=ubuntu-2404-lts-amd64 --image-project=ubuntu-os-cloud
  --boot-disk-size=100GB --boot-disk-type=pd-balanced --scopes=storage-rw,compute-rw
  --metadata="m600-sha=$SHA,m600-suite=$SUITE,m600-dest=$BUCKET/$RUN_ID,m600-repo=$REPO_URL"
  --metadata-from-file="startup-script=$STARTUP")
if [[ "$DRY" == "--dry" ]]; then printf '%q ' "${CREATE[@]}"; echo; exit 0; fi

gcloud storage buckets describe "$BUCKET" >/dev/null 2>&1 \
  || gcloud storage buckets create "$BUCKET" --location="$REGION" --uniform-bucket-level-access
"${CREATE[@]}"
echo "started $NAME. Follow: gcloud storage cat $BUCKET/$RUN_ID/logs/run.log"
