#!/usr/bin/env bash
# Run the one-off migration task (apps/worker `migrate`) and fail unless it
# exits 0. Usage: scripts/runtime-migrate.sh <tofu-outputs.json>
# Needs credentials for the environment account.
set -euo pipefail

outputs="${1:?usage: runtime-migrate.sh <outputs.json>}"
cluster="$(jq -r .cluster.value "$outputs")"
task_definition="$(jq -r .migrate_task_definition.value "$outputs")"
network="$(jq -c '{awsvpcConfiguration: {subnets: .migrate_network.value.subnets, securityGroups: .migrate_network.value.security_groups, assignPublicIp: "DISABLED"}}' "$outputs")"

task="$(aws ecs run-task --cluster "$cluster" --task-definition "$task_definition" \
  --launch-type FARGATE --network-configuration "$network" \
  --started-by deploy-migrate --query 'tasks[0].taskArn' --output text)"
if [ -z "$task" ] || [ "$task" = "None" ]; then
  echo "the migration task did not start" >&2
  exit 1
fi
echo "migration task started: ${task##*/}"

# `wait tasks-stopped` gives up after 10 minutes; a migration should be far
# quicker, so a timeout is a failure.
aws ecs wait tasks-stopped --cluster "$cluster" --tasks "$task"
read -r code reason < <(aws ecs describe-tasks --cluster "$cluster" --tasks "$task" \
  --query 'tasks[0].[containers[0].exitCode, stoppedReason]' --output text)
if [ "$code" != "0" ]; then
  echo "migration failed: exit ${code} (${reason})" >&2
  bash "$(dirname "$0")/task-log.sh" "$cluster" "$task" >&2
  exit 1
fi
echo "migration complete"
