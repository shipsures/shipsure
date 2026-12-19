#!/usr/bin/env bash
# Print the last log lines of a stopped one-off ECS task, so a failure can be
# read in the workflow log even after the environment (and its log groups) is
# destroyed. Service logs carry no secrets or personal data (AGENTS.md §7).
# Usage: scripts/task-log.sh <cluster> <task-arn> [lines]
set -uo pipefail
cluster="$1" task="$2" lines="${3:-40}"
td="$(aws ecs describe-tasks --cluster "$cluster" --tasks "$task" --query 'tasks[0].taskDefinitionArn' --output text)"
read -r group prefix name < <(aws ecs describe-task-definition --task-definition "$td" \
  --query 'taskDefinition.containerDefinitions[0].[logConfiguration.options."awslogs-group", logConfiguration.options."awslogs-stream-prefix", name]' --output text)
echo "--- last ${lines} log lines of ${name} task ${task##*/} ---"
aws logs get-log-events --log-group-name "$group" --log-stream-name "${prefix}/${name}/${task##*/}" \
  --limit "$lines" --query 'events[].message' --output text | tr '\t' '\n' | sed -E 's/[0-9]{12}/<id>/g'
