#!/usr/bin/env bash
# Prove the queue path in a deployed environment: a one-off `shipsure-worker
# ping` task writes a ping to the outbox; the running worker relays it to SQS,
# consumes it, records it as processed and logs `ping handled` with its id.
# Usage: scripts/runtime-ping-check.sh <tofu-outputs.json>
# Needs credentials for the environment account.
set -euo pipefail

outputs="${1:?usage: runtime-ping-check.sh <outputs.json>}"
cluster="$(jq -r .cluster.value "$outputs")"
network="$(jq -c '{awsvpcConfiguration: {subnets: .migrate_network.value.subnets, securityGroups: .migrate_network.value.security_groups, assignPublicIp: "DISABLED"}}' "$outputs")"
task_definition="$(aws ecs describe-services --cluster "$cluster" --services worker \
  --query 'services[0].taskDefinition' --output text)"
log_group="$(aws ecs describe-task-definition --task-definition "$task_definition" \
  --query 'taskDefinition.containerDefinitions[0].logConfiguration.options."awslogs-group"' --output text)"

task="$(aws ecs run-task --cluster "$cluster" --task-definition "$task_definition" \
  --launch-type FARGATE --network-configuration "$network" --started-by deploy-ping \
  --overrides '{"containerOverrides":[{"name":"worker","command":["ping"]}]}' \
  --query 'tasks[0].taskArn' --output text)"
[ -n "$task" ] && [ "$task" != "None" ] || { echo "the ping task did not start" >&2; exit 1; }
aws ecs wait tasks-stopped --cluster "$cluster" --tasks "$task"
code="$(aws ecs describe-tasks --cluster "$cluster" --tasks "$task" --query 'tasks[0].containers[0].exitCode' --output text)"
if [ "$code" != "0" ]; then
  echo "the ping task failed: exit ${code}" >&2
  bash "$(dirname "$0")/task-log.sh" "$cluster" "$task" >&2
  exit 1
fi

id="$(aws logs get-log-events --log-group-name "$log_group" --log-stream-name "worker/worker/${task##*/}" \
  --query 'events[].message' --output text | grep -o '"message_id":"[0-9a-f-]\{36\}"' | head -1 | cut -d'"' -f4)"
[ -n "$id" ] || { echo "the ping task logged no message id" >&2; exit 1; }
echo "ping queued: ${id}"

since=$(( ($(date +%s) - 300) * 1000 ))
for attempt in $(seq 1 24); do
  if aws logs filter-log-events --log-group-name "$log_group" --start-time "$since" \
    --filter-pattern "\"${id}\"" --query 'events[].message' --output text | grep -q 'ping handled'; then
    echo "ping handled by the worker: outbox -> SQS -> consumer -> processed"
    exit 0
  fi
  sleep 5
done
echo "the worker did not handle ping ${id} within 2 minutes; recent worker log:" >&2
aws logs filter-log-events --log-group-name "$log_group" --start-time "$since" --max-items 40 \
  --query 'events[].message' --output text | tr '\t' '\n' | tail -40 | sed -E 's/[0-9]{12}/<id>/g' >&2
exit 1
