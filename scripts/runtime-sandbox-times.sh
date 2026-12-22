#!/usr/bin/env bash
# Print how long each builder sandbox of the last two hours took to start
# (the worker logs `sandbox running` with `sandbox_ready_seconds`). The
# deploy runs this after the browser tests, before the environment and its
# logs are destroyed (M1.6 acceptance: start time recorded).
# Usage: scripts/runtime-sandbox-times.sh <tofu-outputs.json>
set -euo pipefail

outputs="${1:?usage: runtime-sandbox-times.sh <outputs.json>}"
cluster="$(jq -r .cluster.value "$outputs")"
task_definition="$(aws ecs describe-services --cluster "$cluster" --services worker \
  --query 'services[0].taskDefinition' --output text)"
log_group="$(aws ecs describe-task-definition --task-definition "$task_definition" \
  --query 'taskDefinition.containerDefinitions[0].logConfiguration.options."awslogs-group"' --output text)"
since=$(( ($(date +%s) - 7200) * 1000 ))
times="$(aws logs filter-log-events --log-group-name "$log_group" --start-time "$since" \
  --filter-pattern '"sandbox running"' --query 'events[].message' --output text \
  | grep -o '"sandbox_ready_seconds":[0-9]*' | cut -d: -f2 || true)"
if [ -z "$times" ]; then
  echo "no sandbox started in the last two hours"
  exit 0
fi
echo "sandbox start times (seconds from start request to running):"
echo "$times" | sed 's/^/- /'
