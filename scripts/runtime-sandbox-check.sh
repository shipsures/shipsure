#!/usr/bin/env bash
# The deploy's sandbox network check (decision 0041 §7; TM-005, TM-054).
# Usage: scripts/runtime-sandbox-check.sh <tofu-outputs.json>
# Runs the sandbox image with `probe` in a sandbox subnet, with the sandbox
# security group and no task role, and gives it the API task's address in
# the platform VPC to try. Passes only if every probe line is ok: the
# platform VPC, metadata, private ranges and hosts off the list are
# unreachable, DNS answers only for the list, and an allow-listed registry
# answers through the egress proxy.
set -euo pipefail

outputs="${1:?usage: runtime-sandbox-check.sh <outputs.json>}"
cluster="$(jq -r .cluster.value "$outputs")"
api_task="$(aws ecs list-tasks --cluster "$cluster" --service-name api --desired-status RUNNING --query 'taskArns[0]' --output text)"
api_ip="$(aws ecs describe-tasks --cluster "$cluster" --tasks "$api_task" \
  --query "tasks[0].attachments[0].details[?name=='privateIPv4Address'].value | [0]" --output text)"
[[ "$api_ip" =~ ^[0-9.]+$ ]] || { echo "no API task address to probe" >&2; exit 1; }

jq -e '.sandbox_check.value.subnets | length > 0' "$outputs" > /dev/null \
  || { echo "the runtime outputs have no sandbox_check (infra/platform/runtime/outputs.tf)" >&2; exit 1; }
sandbox_cluster="$(jq -r .sandbox_check.value.cluster "$outputs")"
task_definition="$(jq -r .sandbox_check.value.task_definition "$outputs")"
network="$(jq -c '{awsvpcConfiguration: {subnets: .sandbox_check.value.subnets, securityGroups: .sandbox_check.value.security_groups, assignPublicIp: "DISABLED"}}' "$outputs")"
task="$(aws ecs run-task --cluster "$sandbox_cluster" --task-definition "$task_definition" \
  --launch-type FARGATE --network-configuration "$network" \
  --overrides "{\"containerOverrides\":[{\"name\":\"probe\",\"environment\":[{\"name\":\"PLATFORM_PROBE_URL\",\"value\":\"http://${api_ip}:8080/healthz\"}]}]}" \
  --started-by deploy-sandbox-check --query 'tasks[0].taskArn' --output text)"
if [ -z "$task" ] || [ "$task" = "None" ]; then
  echo "the sandbox check task did not start" >&2
  exit 1
fi
aws ecs wait tasks-stopped --cluster "$sandbox_cluster" --tasks "$task"
code="$(aws ecs describe-tasks --cluster "$sandbox_cluster" --tasks "$task" --query 'tasks[0].containers[0].exitCode' --output text)"
lines="$(bash "$(dirname "$0")/task-log.sh" "$sandbox_cluster" "$task" | grep '^PROBE' || true)"
printf '%s\n' "$lines" | sed 's/^PROBE /- /'
if [ "$code" != "0" ] || ! grep -q '^PROBE RESULT ok' <<< "$lines"; then
  echo "sandbox check failed: exit ${code}" >&2
  exit 1
fi
echo "sandbox check passed: platform VPC, metadata, private ranges and hosts off the list unreachable; the list reachable through the proxy"
