#!/usr/bin/env bash
# Rollback drill (docs/BRIEF.md §9 hard rule 9; AGENTS.md §9 item 7): deploy
# an api revision that cannot start and prove the ECS circuit breaker returns
# the service to the previous, working revision by itself.
# Usage: scripts/runtime-rollback-drill.sh <tofu-outputs.json>
# Needs credentials for the environment account.
set -euo pipefail

outputs="${1:?usage: runtime-rollback-drill.sh <outputs.json>}"
cluster="$(jq -r .cluster.value "$outputs")"
good="$(aws ecs describe-services --cluster "$cluster" --services api --query 'services[0].taskDefinition' --output text)"

# Same image and settings, plus one invalid setting the API refuses at start.
aws ecs describe-task-definition --task-definition "$good" --query taskDefinition --output json \
  | jq '{family, taskRoleArn, executionRoleArn, networkMode, requiresCompatibilities, cpu, memory, runtimePlatform,
         containerDefinitions: [.containerDefinitions[] | .environment += [{name: "DB_MAX_CONNECTIONS", value: "not-a-number"}]
           | .environment |= (group_by(.name) | map(last))]}' > broken-task.json
bad="$(aws ecs register-task-definition --cli-input-json file://broken-task.json \
  --query 'taskDefinition.taskDefinitionArn' --output text)"
rm -f broken-task.json
cleanup() { aws ecs deregister-task-definition --task-definition "$bad" > /dev/null || true; }
trap cleanup EXIT
echo "deploying a broken api revision: ${bad##*/}"
aws ecs update-service --cluster "$cluster" --service api --task-definition "$bad" > /dev/null

# The circuit breaker needs a few failed tasks; allow 20 minutes.
for attempt in $(seq 1 80); do
  state="$(aws ecs describe-services --cluster "$cluster" --services api --output json \
    | jq -r --arg bad "$bad" '.services[0] as $s
        | ($s.deployments[] | select(.taskDefinition == $bad) | .rolloutState) // "GONE"')"
  primary="$(aws ecs describe-services --cluster "$cluster" --services api --output json \
    | jq -r '.services[0].deployments[] | select(.status == "PRIMARY") | .taskDefinition')"
  if [ "$primary" = "$good" ] && { [ "$state" = "FAILED" ] || [ "$state" = "GONE" ]; }; then
    echo "circuit breaker rolled back to ${good##*/} (broken rollout: ${state})"
    aws ecs wait services-stable --cluster "$cluster" --services api
    echo "api stable on the previous revision"
    exit 0
  fi
  sleep 15
done
echo "no automatic rollback within 20 minutes (broken rollout: ${state}, primary: ${primary##*/})" >&2
exit 1
