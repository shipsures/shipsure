#!/usr/bin/env bash
# Delete the repositories this environment's browser tests created
# (decision 0041 §6): the one-off `github-cleanup` task, worker image and
# role, removes repositories tagged shipsure-<environment> whose names start
# with "e2e-". Usage: scripts/runtime-github-cleanup.sh <outputs.json>
set -euo pipefail

outputs="${1:?usage: runtime-github-cleanup.sh <outputs.json>}"
cluster="$(jq -r .cluster.value "$outputs")"
task_definition="$(jq -r .github_check_task_definition.value "$outputs")"
network="$(jq -c '{awsvpcConfiguration: {subnets: .migrate_network.value.subnets, securityGroups: .migrate_network.value.security_groups, assignPublicIp: "DISABLED"}}' "$outputs")"
task="$(aws ecs run-task --cluster "$cluster" --task-definition "$task_definition" \
  --launch-type FARGATE --network-configuration "$network" \
  --overrides '{"containerOverrides":[{"name":"github-check","command":["github-cleanup"]}]}' \
  --started-by deploy-github-cleanup --query 'tasks[0].taskArn' --output text)"
[ -n "$task" ] && [ "$task" != "None" ] || { echo "the clean-up task did not start" >&2; exit 1; }
aws ecs wait tasks-stopped --cluster "$cluster" --tasks "$task"
code="$(aws ecs describe-tasks --cluster "$cluster" --tasks "$task" --query 'tasks[0].containers[0].exitCode' --output text)"
if [ "$code" != "0" ]; then
  echo "clean-up failed: exit ${code}" >&2
  bash "$(dirname "$0")/task-log.sh" "$cluster" "$task" >&2
  exit 1
fi
echo "test repositories deleted"
