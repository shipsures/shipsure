#!/usr/bin/env bash
# The browser test's seeded checkpoint (M1.7 acceptance). Usage:
#   scripts/e2e-checkpoint-seed.sh <tofu-outputs.json> <workspace-id> <session-id>
# Runs the one-off `shipsure-worker checkpoint-seed` task (worker image and
# role): it changes the page title of a browser-test project ("E2E …") on
# the session's working branch and records the checkpoint. The worker
# refuses any other repository. Needs credentials for the environment.
set -euo pipefail

outputs="${1:?usage: e2e-checkpoint-seed.sh <outputs.json> <workspace> <session>}"
workspace="${2:?workspace id}"
session="${3:?session id}"
[[ "$workspace" =~ ^ws_[0-9a-z]{26}$ ]] || { echo "not a workspace id" >&2; exit 64; }
[[ "$session" =~ ^ses_[0-9a-z]{26}$ ]] || { echo "not a session id" >&2; exit 64; }

cluster="$(jq -r .cluster.value "$outputs")"
network="$(jq -c '{awsvpcConfiguration: {subnets: .migrate_network.value.subnets, securityGroups: .migrate_network.value.security_groups, assignPublicIp: "DISABLED"}}' "$outputs")"
task_definition="$(aws ecs describe-services --cluster "$cluster" --services worker \
  --query 'services[0].taskDefinition' --output text)"
overrides="$(jq -cn --arg w "$workspace" --arg s "$session" \
  '{containerOverrides: [{name: "worker", command: ["checkpoint-seed", $w, $s]}]}')"
task="$(aws ecs run-task --cluster "$cluster" --task-definition "$task_definition" \
  --launch-type FARGATE --network-configuration "$network" --started-by e2e-checkpoint-seed \
  --overrides "$overrides" --query 'tasks[0].taskArn' --output text)"
[ -n "$task" ] && [ "$task" != "None" ] || { echo "the seed task did not start" >&2; exit 1; }
aws ecs wait tasks-stopped --cluster "$cluster" --tasks "$task"
code="$(aws ecs describe-tasks --cluster "$cluster" --tasks "$task" --query 'tasks[0].containers[0].exitCode' --output text)"
if [ "$code" != "0" ]; then
  echo "the seed task failed: exit ${code}" >&2
  bash "$(dirname "$0")/task-log.sh" "$cluster" "$task" >&2
  exit 1
fi
echo "checkpoint seeded on ${session}"
