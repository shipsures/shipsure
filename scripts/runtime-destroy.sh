#!/usr/bin/env bash
# Destroy an environment's runtime layer (decision 0025). The base layer
# (data, registry, user pool) stays. Run from infra/platform/runtime after
# scripts/runtime-settings.sh, with the management-account deploy role.
set -euo pipefail

tofu init -input=false -no-color -backend-config=backend.hcl > /dev/null
resources="$(bash "$(dirname "$0")/runtime-state-list.sh")" # fails closed if the state cannot be read
if [ -z "$resources" ]; then
  echo "nothing to destroy"
  exit 0
fi
if ! tofu destroy -auto-approve -input=false -no-color > destroy.log 2>&1; then
  grep -A6 '^Error' destroy.log | sed -E 's/[0-9]{12}/<id>/g' >&2
  exit 1
fi
grep -E '^Destroy complete' destroy.log
