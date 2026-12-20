#!/usr/bin/env bash
# Alarm drill (M0.9 acceptance: "a forced error fires an alarm that reaches
# the owner's address; its runbook link resolves"; decision 0031).
#
#   1. run `shipsure-worker alarm-check` with the worker's task definition,
#      so its one ERROR line lands in the worker's log group
#   2. wait until shipsure-<env>-worker-errors is in ALARM (it then emails
#      shipsure-ops-alerts; alarms do not email when they clear)
#   3. check that the alarm's runbook link resolves
#   4. wait until the alarm is back to OK
#
# The owner confirms that the ALARM email arrived; the workflow cannot read mail.
# Usage: scripts/runtime-alarm-drill.sh <tofu-outputs.json> <environment>
set -euo pipefail

outputs="${1:?usage: runtime-alarm-drill.sh <outputs.json> <environment>}"
environment="${2:?environment}"
alarm="shipsure-${environment}-worker-errors"
cluster="$(jq -r .cluster.value "$outputs")"
network="$(jq -c '{awsvpcConfiguration: {subnets: .migrate_network.value.subnets, securityGroups: .migrate_network.value.security_groups, assignPublicIp: "DISABLED"}}' "$outputs")"
task_definition="shipsure-${environment}-worker"

state() {
  aws cloudwatch describe-alarms --alarm-names "$alarm" --query 'MetricAlarms[0].StateValue' --output text
}

wait_for() { # wait_for <state> <minutes>
  local want="$1" minutes="$2" got=""
  for _ in $(seq 1 $((minutes * 4))); do
    got="$(state)"
    if [ "$got" = "$want" ]; then
      echo "${alarm}: ${got}"
      return 0
    fi
    sleep 15
  done
  echo "${alarm} did not reach ${want} within ${minutes} minutes (now ${got})" >&2
  return 1
}

if [ "$(state)" = "None" ]; then
  echo "${alarm} does not exist; is the runtime layer running?" >&2
  exit 1
fi
wait_for OK 10

overrides='{"containerOverrides": [{"name": "worker", "command": ["alarm-check"]}]}'
task="$(aws ecs run-task --cluster "$cluster" --task-definition "$task_definition" \
  --launch-type FARGATE --network-configuration "$network" --overrides "$overrides" \
  --started-by alarm-drill --query 'tasks[0].taskArn' --output text)"
if [ -z "$task" ] || [ "$task" = "None" ]; then
  echo "the alarm-check task did not start" >&2
  exit 1
fi
aws ecs wait tasks-stopped --cluster "$cluster" --tasks "$task"
code="$(aws ecs describe-tasks --cluster "$cluster" --tasks "$task" \
  --query "tasks[0].containers[?name=='worker'].exitCode | [0]" --output text)"
if [ "$code" != "0" ]; then
  echo "alarm-check failed: exit ${code}" >&2
  exit 1
fi
echo "deliberate ERROR line logged by task ${task##*/}"

started="$(date -u +%s)"
wait_for ALARM 10
echo "alarm fired after $((($(date -u +%s) - started) / 60)) minutes; shipsure-ops-alerts emails the owner"

runbook="$(aws cloudwatch describe-alarms --alarm-names "$alarm" --query 'MetricAlarms[0].AlarmDescription' --output text | grep -oE 'https://[^ ]+')"
anchor="${runbook##*#}"
page="${runbook%%#*}"
status="$(curl -s -o /dev/null -w '%{http_code}' "$page")"
if [ "$status" != "200" ]; then
  echo "runbook link does not resolve: ${page} (${status})" >&2
  exit 1
fi
raw="$(echo "$page" | sed -e 's|https://github.com/|https://raw.githubusercontent.com/|' -e 's|/blob/|/|')"
if ! curl -s "$raw" | grep -qx "## ${anchor}"; then
  echo "runbook ${page} has no section '${anchor}'" >&2
  exit 1
fi
echo "runbook link resolves: ${runbook}"

wait_for OK 10
echo "alarm drill passed: ERROR line -> metric filter -> ${alarm} ALARM -> OK. Owner: confirm the ALARM email arrived."
