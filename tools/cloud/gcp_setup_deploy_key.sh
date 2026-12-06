#!/usr/bin/env bash
# The private repository's deploy key for ADR-D03's Windows run (owner, 6 December 2026). The owner runs it once in
# Google Cloud Shell, after tools/cloud/gcp_setup.sh:
#   PRIVATE_REPO=<owner>/<name> bash gcp_setup_deploy_key.sh             create the key and the secret; refused
#                                                                        when the secret exists
#   PRIVATE_REPO=<owner>/<name> bash gcp_setup_deploy_key.sh --rotate    a new key as a new version of the secret;
#                                                                        older versions are destroyed
#   PRIVATE_REPO=<owner>/<name> bash gcp_setup_deploy_key.sh --delete    delete the secret after the run
# PRIVATE_REPO, the private repository on GitHub, is required; the public files never name it.
#
# It enables the Secret Manager API, generates an ed25519 key in a private temporary folder, stores the private half
# as the secret m600-private-deploy-key, grants roles/secretmanager.secretAccessor on that one secret to
# m600-runner@<project>.iam.gserviceaccount.com and nothing else, prints the public half and the page where the
# owner adds it to the private repository (Settings, Deploy keys, Add deploy key, with write access),
# and shreds the local copy. The private half is never printed. This key is the one secret the owner allowed on
# GCP; it works only on that repository, only the runner account can read it, and it is deleted after the run.
# The gcloud pages cited below were checked on 6 December 2026.
set -euo pipefail

refuse() { echo "refused: $*" >&2; exit 2; }
SECRET=m600-private-deploy-key
SSH_KEYGEN="${SSH_KEYGEN:-ssh-keygen}"  # the key tool; tests/test_gcp_run.py points it at a stub
USAGE="usage: PRIVATE_REPO=<owner>/<name> bash gcp_setup_deploy_key.sh [--rotate | --delete]"

MODE=create
(( $# <= 1 )) || refuse "$USAGE"
case "${1-}" in
  "") ;;
  --rotate) MODE=rotate ;;
  --delete) MODE=delete ;;
  *) refuse "$USAGE" ;;
esac
PRIVATE_REPO="${PRIVATE_REPO:-}"
[[ -n "$PRIVATE_REPO" ]] || refuse "set PRIVATE_REPO=<owner>/<name>, the private repository of the run's batches; $USAGE"
[[ "$PRIVATE_REPO" =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]] || refuse "PRIVATE_REPO must be <owner>/<name>"
KEYS_PAGE="https://github.com/$PRIVATE_REPO/settings/keys"
if [[ "$MODE" != delete ]]; then
  command -v "$SSH_KEYGEN" >/dev/null || refuse "$SSH_KEYGEN is not installed (Cloud Shell has ssh-keygen)"
  command -v shred >/dev/null || refuse "shred is not installed (Cloud Shell has it)"
fi

# https://docs.cloud.google.com/sdk/gcloud/reference/config/get
if ! PROJECT="$(gcloud config get project 2>/dev/null)"; then
  refuse "gcloud config get project failed; is gcloud installed and signed in?"
fi
[[ -n "$PROJECT" && "$PROJECT" != "(unset)" ]] || refuse "no gcloud project is set (gcloud config set project <id>)"
[[ "$PROJECT" =~ ^[a-z][a-z0-9-]{4,28}[a-z0-9]$ && "$PROJECT" != goog* ]] \
  || refuse "project id '$PROJECT' is not the project of gcp_setup.sh"
RUNNER="m600-runner@$PROJECT.iam.gserviceaccount.com"

# https://docs.cloud.google.com/sdk/gcloud/reference/secrets/describe
EXISTS=""
if gcloud secrets describe "$SECRET" --project="$PROJECT" >/dev/null 2>&1; then EXISTS=1; fi

if [[ "$MODE" == delete ]]; then
  if [[ -n "$EXISTS" ]]; then
    # https://docs.cloud.google.com/sdk/gcloud/reference/secrets/delete: every version goes with the secret.
    gcloud secrets delete "$SECRET" --project="$PROJECT" --quiet
    echo "deleted the secret $SECRET"
  else
    echo "the secret $SECRET does not exist; nothing to delete"
  fi
  echo "now remove the deploy key on GitHub: $KEYS_PAGE (Deploy keys, the m600-runner key, Delete)"
  exit 0
fi
if [[ -n "$EXISTS" && "$MODE" != rotate ]]; then
  refuse "the secret $SECRET exists already; use --rotate for a new key or --delete to remove it"
fi
[[ -n "$EXISTS" || "$MODE" == create ]] || refuse "the secret $SECRET does not exist; run without --rotate to create it"
gcloud iam service-accounts describe "$RUNNER" --project="$PROJECT" >/dev/null 2>&1 \
  || refuse "the runner account $RUNNER does not exist; run tools/cloud/gcp_setup.sh first"

# https://docs.cloud.google.com/sdk/gcloud/reference/services/enable
gcloud services enable secretmanager.googleapis.com --project="$PROJECT"

TMP="$(mktemp -d)"
chmod 700 "$TMP"
cleanup() {
  [[ -f "$TMP/key" ]] && shred -u "$TMP/key"
  [[ -f "$TMP/key.pub" ]] && shred -u "$TMP/key.pub"
  rmdir "$TMP" 2>/dev/null || true
}
trap cleanup EXIT
# https://man.openbsd.org/ssh-keygen: -N "" for no passphrase, since the VM reads the key unattended.
"$SSH_KEYGEN" -q -t ed25519 -N "" -C "m600-runner deploy key $(date -u +%F)" -f "$TMP/key" </dev/null >/dev/null

if [[ -z "$EXISTS" ]]; then
  # https://docs.cloud.google.com/sdk/gcloud/reference/secrets/create
  gcloud secrets create "$SECRET" --project="$PROJECT" --replication-policy=automatic --data-file="$TMP/key" >/dev/null
  echo "created the secret $SECRET"
else
  # https://docs.cloud.google.com/sdk/gcloud/reference/secrets/versions/add, .../versions/list and .../versions/destroy
  NEW="$(gcloud secrets versions add "$SECRET" --project="$PROJECT" --data-file="$TMP/key" --format="value(name)")"
  NEW="${NEW##*/}"
  [[ "$NEW" =~ ^[0-9]+$ ]] || refuse "could not read the new version of $SECRET"
  for version in $(gcloud secrets versions list "$SECRET" --project="$PROJECT" --filter="state=ENABLED" --format="value(name)"); do
    version="${version##*/}"
    [[ "$version" == "$NEW" ]] && continue
    gcloud secrets versions destroy "$version" --secret="$SECRET" --project="$PROJECT" --quiet >/dev/null
    echo "destroyed version $version of $SECRET; remove its old deploy key on GitHub too"
  done
  echo "added version $NEW of the secret $SECRET"
fi

# The one grant, on this secret only: https://docs.cloud.google.com/sdk/gcloud/reference/secrets/add-iam-policy-binding
gcloud secrets add-iam-policy-binding "$SECRET" --project="$PROJECT" --member="serviceAccount:$RUNNER" \
  --role=roles/secretmanager.secretAccessor >/dev/null
echo "granted roles/secretmanager.secretAccessor on $SECRET to $RUNNER"

echo
echo "The public key (safe to share):"
cat "$TMP/key.pub"
echo
echo "Add it on GitHub: $KEYS_PAGE/new"
echo "  Title: m600-runner. Key: the line above. Tick 'Allow write access'. Then Add key."
echo "The local copy of the key is shredded now."
