#!/usr/bin/env bash
# The deploy's GitHub check (M1.5 acceptance). Usage:
#   scripts/runtime-github-check.sh <tofu-outputs.json> <environment>
# 1. IAM's policy simulator: only the worker role may read the GitHub App
#    key; the API, web and execution roles may not (TM-048).
# 2. The one-off `github-check` task (worker image and role) against the
#    real apps organisation: a repository from the templates, protected;
#    a sandbox token pushes a work branch but is refused on main, on a
#    force-push and on another repository (TM-051). Its repositories are
#    deleted afterwards.
set -euo pipefail

outputs="${1:?usage: runtime-github-check.sh <outputs.json> <environment>}"
env_name="${2:?environment}"
prefix="shipsure-${env_name}"

secret="$(aws secretsmanager describe-secret --secret-id "${prefix}-github-app" --query ARN --output text)"
if ! aws secretsmanager describe-secret --secret-id "$secret" --query 'VersionIdsToStages' --output text | grep -q AWSCURRENT; then
  echo "the GitHub App key is not stored yet: see docs/runbooks/github-app.md" >&2
  exit 1
fi

# The account belongs to AWS's own organisation, whose service control
# policies allow only some regions; without the request's region the
# simulator applies them as an explicit deny to every role. Real calls
# always carry eu-north-1.
decision() {
  aws iam simulate-principal-policy --policy-source-arn "$1" \
    --action-names secretsmanager:GetSecretValue --resource-arns "$secret" \
    --context-entries "ContextKeyName=aws:RequestedRegion,ContextKeyValues=${AWS_REGION:-eu-north-1},ContextKeyType=string" \
    --query 'EvaluationResults[0].EvalDecision' --output text
}
for role in api web execution worker; do
  arn="$(aws iam get-role --role-name "${prefix}-${role}" --query Role.Arn --output text)"
  got="$(decision "$arn")"
  # Only the worker may read the key; for every other role any deny
  # (implicit or explicit) is a refusal.
  if [ "$role" = worker ]; then
    ok=$([ "$got" = allowed ] && echo yes || echo no)
    want="allowed"
  else
    ok=$([ "$got" = implicitDeny ] || [ "$got" = explicitDeny ] && echo yes || echo no)
    want="a deny"
  fi
  if [ "$ok" != yes ]; then
    echo "role ${role}: GetSecretValue on the App key is ${got}, expected ${want}" >&2
    exit 1
  fi
  echo "role ${role}: App key ${got}"
done

cluster="$(jq -r .cluster.value "$outputs")"
task_definition="$(jq -r .github_check_task_definition.value "$outputs")"
network="$(jq -c '{awsvpcConfiguration: {subnets: .migrate_network.value.subnets, securityGroups: .migrate_network.value.security_groups, assignPublicIp: "DISABLED"}}' "$outputs")"
task="$(aws ecs run-task --cluster "$cluster" --task-definition "$task_definition" \
  --launch-type FARGATE --network-configuration "$network" \
  --overrides "{\"containerOverrides\":[{\"name\":\"github-check\",\"environment\":[{\"name\":\"CHECK_RUN\",\"value\":\"${GITHUB_RUN_ID:-local}-${GITHUB_RUN_ATTEMPT:-1}\"}]}]}" \
  --started-by deploy-github-check --query 'tasks[0].taskArn' --output text)"
if [ -z "$task" ] || [ "$task" = "None" ]; then
  echo "the GitHub check task did not start" >&2
  exit 1
fi
aws ecs wait tasks-stopped --cluster "$cluster" --tasks "$task"
read -r code reason < <(aws ecs describe-tasks --cluster "$cluster" --tasks "$task" \
  --query 'tasks[0].[containers[0].exitCode, stoppedReason]' --output text)
if [ "$code" != "0" ]; then
  echo "GitHub check failed: exit ${code} (${reason})" >&2
  bash "$(dirname "$0")/task-log.sh" "$cluster" "$task" >&2
  exit 1
fi
echo "GitHub check passed: work branch push allowed; main push, force-push and another repository refused"
