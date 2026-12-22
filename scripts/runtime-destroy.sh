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
# Sandboxes are started by the worker, not by OpenTofu, so a test that
# stopped early can leave one running and the cluster cannot be deleted.
# Stop every task in this environment's sandbox cluster first.
cluster="shipsure-${ENVIRONMENT:?}-sandbox"
tasks="$(aws ecs list-tasks --cluster "$cluster" --query 'taskArns[]' --output text 2>/dev/null || true)"
if [ -n "$tasks" ] && [ "$tasks" != "None" ]; then
  for task in $tasks; do
    aws ecs stop-task --cluster "$cluster" --task "$task" --reason "environment destroyed" > /dev/null
    echo "stopped sandbox task ${task##*/}"
  done
  # shellcheck disable=SC2086 # one argument per task
  aws ecs wait tasks-stopped --cluster "$cluster" --tasks $tasks
fi

if ! tofu destroy -auto-approve -input=false -no-color > destroy.log 2>&1; then
  grep -A6 '^Error' destroy.log | sed -E 's/[0-9]{12}/<id>/g' >&2
  exit 1
fi
grep -E '^Destroy complete' destroy.log
