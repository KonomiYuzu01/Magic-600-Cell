# shellcheck shell=bash
# The hard cost cap shared by tools/cloud/gcp_run.sh and gcp_run_windows.sh. Sourced, never run. The sourcing
# script defines refuse() (print "refused: ..." and exit 2) before it sources this file.
#
# What it does, all in integer US cents:
# - a dated price table: the worst-case hourly price of a VM by machine type, operating system and GPU;
# - refusal of a machine type, GPU or zone that the table does not cover;
# - refusal when hours x price is above COST_CAP_USD (a whole number of dollars);
# - a ledger object per budget, gs://<project>-m600-runs/ledger/<budget>.json: a run adds its worst case before it
#   creates its VM, and a run is refused when the ledger's sum plus its worst case is above the budget's cap;
# - refusal while any VM named m600-* exists in the project.
#
# The price table: on-demand list prices of europe-west2 (London), read on 6 December 2026 from the regional tables
# that these pages embed (the pages show us-central1 until a region is chosen):
#   machine types: https://cloud.google.com/products/compute/pricing/compute-optimized (c2d-standard-16, USD 0.935808
#     an hour) and https://cloud.google.com/products/compute/pricing/general-purpose (n1-standard-8, USD 0.48958);
#   GPUs: https://cloud.google.com/products/compute/pricing/accelerator-optimized (NVIDIA T4, USD 0.41 an hour; the T4
#     Virtual Workstation, GPU and NVIDIA RTX vWS licence together, USD 0.61 an hour);
#   Windows Server images: https://cloud.google.com/compute/disks-image-pricing (USD 0.046 an hour per visible vCPU on
#     every machine type but f1-micro and g1-small, the same in every region; Spot does not reduce it);
#   Balanced persistent disk: the same page (europe-west2, USD 0.000164384 per GiB-hour; 150 GiB is USD 0.0247 an hour);
#   an external IPv4 address in use on a standard VM: https://cloud.google.com/vpc/network-pricing (USD 0.005 an hour).
# Each part is rounded up to a whole cent. A Spot VM is billed at Spot prices, which float and change as often as
# every day (https://docs.cloud.google.com/compute/docs/instances/spot#pricing) but stay below these on-demand list
# prices; the Windows licence, the vWS licence, the disk and the address get no Spot discount and are counted in
# full. The table is therefore a worst-case bound kept on the high side. Network egress (the clones, pushes and log
# uploads of one run, a few GB at most) is covered by COST_OTHER_CENTS. Refresh the table, with its date, before a
# new budget starts.
#
# gcloud pages cited below were checked on 6 December 2026.

COST_TABLE_DATE=2026-12-06
COST_REGION=europe-west2
COST_DISK_GB=150         # the disk the table prices; gcp_run.sh's 100 GB disk costs less
COST_DISK_CENTS=3        # 150 GiB pd-balanced, USD 0.0247 an hour, rounded up
COST_IP_CENTS=1          # one external IPv4 address, USD 0.005 an hour, rounded up
COST_OTHER_CENTS=2       # network egress of one run, kept on the high side

cost_machine_cents() {   # cost_machine_cents MACHINE: the machine type's on-demand price, or fail
  case "$1" in
    c2d-standard-16) echo 94 ;;   # USD 0.935808
    n1-standard-8) echo 49 ;;     # USD 0.48958
    *) return 1 ;;
  esac
}
cost_windows_cents() {   # cost_windows_cents MACHINE: the Windows Server licence, USD 0.046 per vCPU
  case "$1" in
    c2d-standard-16) echo 74 ;;   # 16 x 0.046 = USD 0.736
    n1-standard-8) echo 37 ;;     # 8 x 0.046 = USD 0.368
    *) return 1 ;;
  esac
}
cost_gpu_cents() {       # cost_gpu_cents GPU: the accelerator with its licence
  case "$1" in
    none) echo 0 ;;
    t4) echo 61 ;;                # the T4 Virtual Workstation: T4 USD 0.41 and vWS licence USD 0.20
    *) return 1 ;;
  esac
}

cost_fmt() {             # cost_fmt CENTS: "USD 12.34"
  printf 'USD %d.%02d' "$(( $1 / 100 ))" "$(( $1 % 100 ))"
}

# cost_rate OS MACHINE GPU ZONE: set COST_RATE_CENTS, the worst-case price of one hour, or refuse.
cost_rate() {
  local os="$1" machine="$2" gpu="$3" zone="$4" machine_c windows_c=0 gpu_c
  [[ "$zone" =~ ^${COST_REGION}-[a-z]$ ]] \
    || refuse "zone $zone is outside $COST_REGION, the only region in the price table of tools/cloud/cost.sh"
  machine_c="$(cost_machine_cents "$machine")" \
    || refuse "machine type $machine is not in the price table of tools/cloud/cost.sh ($COST_TABLE_DATE)"
  gpu_c="$(cost_gpu_cents "$gpu")" || refuse "GPU $gpu is not in the price table of tools/cloud/cost.sh"
  [[ "$gpu" == none || "$machine" == n1-* ]] || refuse "a T4 attaches only to an N1 machine type, not $machine"
  case "$os" in
    linux) ;;
    windows) windows_c="$(cost_windows_cents "$machine")" \
               || refuse "machine type $machine has no Windows licence price in tools/cloud/cost.sh" ;;
    *) refuse "operating system $os is not in the price table" ;;
  esac
  COST_RATE_CENTS=$(( machine_c + windows_c + gpu_c + COST_DISK_CENTS + COST_IP_CENTS + COST_OTHER_CENTS ))
}

# cost_check_cap HOURS: set COST_WORST_CENTS = HOURS x COST_RATE_CENTS, and refuse it above COST_CAP_USD.
cost_check_cap() {
  local hours="$1"
  COST_CAP_USD="${COST_CAP_USD:-25}"
  [[ "$COST_CAP_USD" =~ ^[1-9][0-9]{0,2}$ ]] || refuse "COST_CAP_USD must be a whole number of dollars, 1 to 999"
  [[ "$hours" =~ ^[1-9][0-9]?$ ]] || refuse "hours must be a whole number"
  COST_WORST_CENTS=$(( hours * COST_RATE_CENTS ))
  if (( COST_WORST_CENTS > COST_CAP_USD * 100 )); then
    refuse "the worst case, $hours h x $(cost_fmt "$COST_RATE_CENTS") an hour = $(cost_fmt "$COST_WORST_CENTS"), is above COST_CAP_USD=$COST_CAP_USD"
  fi
}

cost_budget_cap_cents() {  # cost_budget_cap_cents BUDGET: the budget's cap, set by the owner
  case "$1" in
    d03) echo 5000 ;;      # ADR-D03's probe, run and acceptance re-runs together (owner: USD 40 on 6 December
                           # 2026, raised to USD 50 on 9 December 2026 for list 5's re-run)
    *) return 1 ;;
  esac
}

# cost_refuse_running PROJECT: refuse while any VM named m600-* exists, or when the list cannot be read.
# https://docs.cloud.google.com/sdk/gcloud/reference/compute/instances/list (--filter "name ~ ^m600-" is a regular
# expression match: https://docs.cloud.google.com/sdk/gcloud/reference/topic/filters)
cost_refuse_running() {
  local names
  names="$(gcloud compute instances list --project="$1" --filter="name ~ ^m600-" --format="value(name)")" \
    || refuse "could not list the project's VMs, so a running m600 VM cannot be ruled out"
  [[ -z "$names" ]] || refuse "a VM named m600-* exists already ($(echo $names)); wait for it to end or delete it"
}

# The ledger, one JSON object that this file alone writes, one run per line:
#   {
#     "format": "m600-cost-ledger/1",
#     "budget": "d03",
#     "cap_cents": 5000,
#     "runs": [
#       {"run_id": "...", "vm": "...", "suite": "...", "machine": "...", "gpu": "none", "hours": 2, "rate_cents": 174, "worst_cents": 348, "created": "2026-12-06T10:00:00Z"},
#       ...
#     ]
#   }
# A run line that does not have exactly this shape makes the ledger unreadable, and an unreadable ledger refuses
# the run. Writes are conditional on the object's generation, so two runs started at once cannot both add to the
# same version (https://docs.cloud.google.com/sdk/gcloud/reference/storage/cp, --if-generation-match; 0 means the
# object must not exist yet: https://docs.cloud.google.com/storage/docs/request-preconditions).
COST_LEDGER_LINE='^    \{"run_id": "[A-Za-z0-9TZ:._-]+", "vm": "[a-z0-9-]+", "suite": "[a-z0-9-]+", "machine": "[a-z0-9-]+", "gpu": "[a-z0-9]+", "hours": [0-9]+, "rate_cents": [0-9]+, "worst_cents": ([0-9]+), "created": "[0-9TZ:-]+"\},?$'

# cost_ledger_read BUCKET BUDGET: set COST_LEDGER_OBJECT, COST_LEDGER_GEN (0 when absent), COST_LEDGER_RUNS (the
# run lines, without trailing commas) and COST_LEDGER_SUM (cents), or refuse.
# https://docs.cloud.google.com/sdk/gcloud/reference/storage/objects/describe and .../storage/cat
cost_ledger_read() {
  local bucket="$1" budget="$2" body line count=0 runs=0
  COST_LEDGER_OBJECT="$bucket/ledger/$budget.json"; COST_LEDGER_GEN=0; COST_LEDGER_RUNS=""; COST_LEDGER_SUM=0
  if ! COST_LEDGER_GEN="$(gcloud storage objects describe "$COST_LEDGER_OBJECT" --format="value(generation)" 2>/dev/null)"; then
    COST_LEDGER_GEN=0  # absent: a failed read that hides an existing object is caught by the write's precondition
    return 0
  fi
  [[ "$COST_LEDGER_GEN" =~ ^[1-9][0-9]*$ ]] || refuse "the ledger $COST_LEDGER_OBJECT has no readable generation"
  body="$(gcloud storage cat "$COST_LEDGER_OBJECT")" || refuse "could not read the ledger $COST_LEDGER_OBJECT"
  grep -qx '  "format": "m600-cost-ledger/1",' <<< "$body" && grep -qx "  \"budget\": \"$budget\"," <<< "$body" \
    || refuse "the ledger $COST_LEDGER_OBJECT is not a $budget ledger of format m600-cost-ledger/1"
  runs="$(grep -c '"run_id"' <<< "$body" || true)"
  while IFS= read -r line; do
    [[ "$line" =~ $COST_LEDGER_LINE ]] || continue
    COST_LEDGER_SUM=$(( COST_LEDGER_SUM + BASH_REMATCH[1] ))
    COST_LEDGER_RUNS+="${line%,}"$'\n'
    count=$(( count + 1 ))
  done <<< "$body"
  (( count == runs )) || refuse "the ledger $COST_LEDGER_OBJECT has a run line this script cannot read"
}

# cost_ledger_check BUDGET: refuse when the ledger's sum plus COST_WORST_CENTS is above the budget's cap.
cost_ledger_check() {
  local cap
  cap="$(cost_budget_cap_cents "$1")" || refuse "unknown budget $1"
  if (( COST_LEDGER_SUM + COST_WORST_CENTS > cap )); then
    refuse "budget $1: the ledger holds $(cost_fmt "$COST_LEDGER_SUM"), and this run's worst case $(cost_fmt "$COST_WORST_CENTS") would pass its cap of $(cost_fmt "$cap")"
  fi
}

# cost_ledger_add BUDGET RUN_ID VM SUITE MACHINE GPU HOURS: write the ledger with one more run line, conditional on
# the generation read, or refuse.
cost_ledger_add() {
  local budget="$1" file line cap
  cap="$(cost_budget_cap_cents "$budget")" || refuse "unknown budget $budget"
  line="    {\"run_id\": \"$2\", \"vm\": \"$3\", \"suite\": \"$4\", \"machine\": \"$5\", \"gpu\": \"$6\", \"hours\": $7, \"rate_cents\": $COST_RATE_CENTS, \"worst_cents\": $COST_WORST_CENTS, \"created\": \"$(date -u +%FT%TZ)\"}"
  [[ "$line" =~ $COST_LEDGER_LINE ]] || refuse "the new ledger line does not have the ledger's shape: $line"
  file="$(mktemp)"
  {
    echo "{"
    echo '  "format": "m600-cost-ledger/1",'
    echo "  \"budget\": \"$budget\","
    echo "  \"cap_cents\": $cap,"
    echo '  "runs": ['
    printf '%s%s' "$COST_LEDGER_RUNS" "$line" | sed '$!s/$/,/'
    echo
    echo "  ]"
    echo "}"
  } > "$file"
  if ! gcloud storage cp "$file" "$COST_LEDGER_OBJECT" --if-generation-match="$COST_LEDGER_GEN" --quiet >/dev/null; then
    rm -f "$file"
    refuse "could not write the ledger $COST_LEDGER_OBJECT (another run may have written it first); try again"
  fi
  rm -f "$file"
}
