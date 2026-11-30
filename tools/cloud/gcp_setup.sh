#!/usr/bin/env bash
# One-time setup for tools/cloud/gcp_run.sh: the runner service account and the log bucket. The owner runs it
# once in Google Cloud Shell, which has gcloud and the owner's sign-in:
#   bash gcp_setup.sh
# Running it again creates nothing new; it applies the bucket settings and the bucket grant again.
#
# It creates m600-runner@<project>.iam.gserviceaccount.com and gs://<project>-m600-runs, with uniform
# bucket-level access and public access prevention, and gives the account only roles/storage.objectUser on that
# bucket: objects there can be created, read, updated and deleted, and nothing else in the project is granted.
# The runner VMs may delete themselves through a grant per VM instead of one here: gcp_run.sh binds
# roles/compute.instanceAdmin.v1 to the account on the one VM it creates (an instance-level binding). That is
# narrower than a project-level binding of the role with an IAM condition on instances named m600-*, which has
# to list every zone (https://docs.cloud.google.com/iam/docs/configuring-resource-based-access) and would let the
# VM of one run stop or delete the VM of another.
# Whoever runs gcp_run.sh needs to be able to attach this account to a VM (iam.serviceAccounts.actAs, for
# example roles/iam.serviceAccountUser on the account) and to set a VM's IAM policy
# (compute.instances.setIamPolicy): https://docs.cloud.google.com/compute/docs/access/create-enable-service-accounts-for-instances
# and https://docs.cloud.google.com/compute/docs/access/granting-access-to-resources.
# Override: LOCATION (default europe-west2, the region of gcp_run.sh's default zone europe-west2-c).
# It takes no arguments: the project is gcloud's active one. An argument (--dry, --help, a project id) and a
# LOCATION that is not shaped like a bucket location are refused before any gcloud call.
# The gcloud pages cited below were checked on 30 November 2026; cloud.google.com/... now redirects to
# docs.cloud.google.com/....
set -euo pipefail

refuse() { echo "refused: $*" >&2; exit 2; }
(( $# == 0 )) || refuse "usage: bash gcp_setup.sh (no arguments; LOCATION=<location> overrides europe-west2)"
LOCATION="${LOCATION:-europe-west2}"
# A region such as europe-west2, or a multi-region or predefined dual-region such as EU or EUR4
# (https://docs.cloud.google.com/storage/docs/locations). Only the shape is checked here; Cloud Storage itself
# refuses a well-shaped location that does not exist, at the bucket step.
[[ "$LOCATION" =~ ^[A-Za-z]+(-[A-Za-z]+[0-9]+|[0-9]?)$ ]] \
  || refuse "LOCATION '$LOCATION' is not shaped like a bucket location such as europe-west2, EU or EUR4"

# https://docs.cloud.google.com/sdk/gcloud/reference/config/get
if ! PROJECT="$(gcloud config get project 2>/dev/null)"; then
  refuse "gcloud config get project failed; is gcloud installed and signed in?"
fi
[[ -n "$PROJECT" && "$PROJECT" != "(unset)" ]] || refuse "no gcloud project is set (gcloud config set project <id>)"
# Project ids: https://docs.cloud.google.com/resource-manager/docs/creating-managing-projects; bucket names:
# https://docs.cloud.google.com/storage/docs/buckets (the same check as gcp_run.sh).
[[ "$PROJECT" =~ ^[a-z][a-z0-9-]{4,28}[a-z0-9]$ && "$PROJECT" != goog* ]] \
  || refuse "project id '$PROJECT' cannot name the bucket gs://$PROJECT-m600-runs"
ACCOUNT_ID=m600-runner  # 6 to 30 lowercase letters, digits and dashes: https://docs.cloud.google.com/iam/docs/service-accounts-create
RUNNER="$ACCOUNT_ID@$PROJECT.iam.gserviceaccount.com"
BUCKET="gs://$PROJECT-m600-runs"
echo "project $PROJECT: runner $RUNNER, log bucket $BUCKET in $LOCATION"

# https://docs.cloud.google.com/sdk/gcloud/reference/iam/service-accounts/describe
# https://docs.cloud.google.com/sdk/gcloud/reference/iam/service-accounts/create
if gcloud iam service-accounts describe "$RUNNER" --project="$PROJECT" >/dev/null 2>&1; then
  echo "service account present: $RUNNER"
else
  gcloud iam service-accounts create "$ACCOUNT_ID" --project="$PROJECT" --display-name="Magic 600 Cell runner" \
    --description="Spot VMs of tools/cloud/gcp_run.sh: write run logs to $BUCKET and delete their own VM"
fi

# https://docs.cloud.google.com/sdk/gcloud/reference/storage/buckets/describe
# https://docs.cloud.google.com/sdk/gcloud/reference/storage/buckets/create and .../storage/buckets/update
# (--location, --uniform-bucket-level-access, --public-access-prevention: the last two are boolean flags).
if gcloud storage buckets describe "$BUCKET" >/dev/null 2>&1; then
  echo "bucket present: $BUCKET; applying uniform bucket-level access and public access prevention"
  gcloud storage buckets update "$BUCKET" --uniform-bucket-level-access --public-access-prevention
else
  gcloud storage buckets create "$BUCKET" --project="$PROJECT" --location="$LOCATION" \
    --uniform-bucket-level-access --public-access-prevention
fi

# The account's one grant: https://docs.cloud.google.com/sdk/gcloud/reference/storage/buckets/add-iam-policy-binding
# with roles/storage.objectUser (https://docs.cloud.google.com/storage/docs/access-control/iam-roles). A new
# service account can take 60 seconds or more to become usable
# (https://docs.cloud.google.com/iam/docs/service-accounts-create), so the grant is retried for about three minutes.
for try in 1 2 3 4 5 6 7 8 9 10; do
  if gcloud storage buckets add-iam-policy-binding "$BUCKET" --member="serviceAccount:$RUNNER" \
      --role=roles/storage.objectUser >/dev/null; then
    break
  fi
  (( try < 10 )) || { echo "failed: could not grant roles/storage.objectUser on $BUCKET to $RUNNER" >&2; exit 1; }
  echo "the account is not usable yet; retrying in 20 s"
  sleep 20
done
echo "done: $RUNNER may use objects in $BUCKET only; gcp_run.sh grants each VM it creates the right to delete itself"
