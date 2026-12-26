#!/usr/bin/env bash
# After the browser tests: every service's rollout completed and no task is
# unhealthy. `aws ecs wait services-stable` passes before a container health
# check has failed, and a failed first rollout has nothing to roll back to,
# so the circuit breaker only marks it FAILED (web on staging, 2026-12-26).
#   runtime-health-check.sh outputs.json
set -euo pipefail

outputs="${1:?outputs.json}"
cluster="$(jq -r .cluster.value "$outputs")"
# Service names and task ARNs hold no spaces.
read -r -a services <<< "$(jq -r '.services.value | join(" ")' "$outputs")"

failed=0
while read -r name state; do
  if [ "$state" != COMPLETED ]; then
    echo "FAIL $name: rollout ${state}"
    failed=1
  fi
done < <(aws ecs describe-services --cluster "$cluster" --services "${services[@]}" \
  --query 'services[].[serviceName, deployments[?status==`PRIMARY`] | [0].rolloutState]' --output text)

for service in "${services[@]}"; do
  read -r -a tasks <<< "$(aws ecs list-tasks --cluster "$cluster" --service-name "$service" \
    --desired-status RUNNING --query 'taskArns[]' --output text | sed 's/^None$//')"
  [ "${#tasks[@]}" -gt 0 ] || { echo "FAIL ${service}: no running task"; failed=1; continue; }
  while read -r container health; do
    if [ "$health" = UNHEALTHY ]; then
      echo "FAIL ${service}: container ${container} unhealthy"
      failed=1
    fi
  done < <(aws ecs describe-tasks --cluster "$cluster" --tasks "${tasks[@]}" \
    --query 'tasks[].containers[].[name, healthStatus]' --output text)
done

[ "$failed" = 0 ] || exit 1
echo "services healthy: ${services[*]}"
