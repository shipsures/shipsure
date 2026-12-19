#!/usr/bin/env bash
# Prove the deploy role's limits with the IAM policy simulator (read-only;
# includes the organisation's SCPs). Threat TM-034, infra/modules/deploy-role.
# Usage: mise run verify-deploy-roles   (needs the admin SSO profiles)
set -uo pipefail
env_name="$1"
export AWS_PROFILE="shipsure-cp-${env_name}-admin"
failed=0
ACC=$(aws sts get-caller-identity --query Account --output text)
ROLE="arn:aws:iam::${ACC}:role/shipsure-ci-deploy"
B="arn:aws:iam::${ACC}:policy/shipsure-runtime-boundary"
sim() {
  # Real calls carry their region; the organisation's region guardrail
  # denies requests without one, so the simulation must say eu-north-1.
  local extra=(--context-entries "ContextKeyName=aws:RequestedRegion,ContextKeyValues=eu-north-1,ContextKeyType=string")
  [ -n "${3:-}" ] && extra+=("$3")
  aws iam simulate-principal-policy --policy-source-arn "$ROLE" --action-names "$1" --resource-arns "$2" ${extra[@]+"${extra[@]}"} \
    --query 'EvaluationResults[0].EvalDecision' --output text
}
WITHB="ContextKeyName=iam:PermissionsBoundary,ContextKeyValues=${B},ContextKeyType=string"
check() { local want="$1" label="$2"; shift 2; local got; got=$(sim "$@"); local ok=FAIL; { [ "$want" = allow ] && [ "$got" = allowed ]; } || { [ "$want" = deny ] && { [ "$got" = explicitDeny ] || [ "$got" = implicitDeny ]; }; } && ok=ok; [ "$ok" = ok ] || failed=1; printf '%-4s %-6s %-14s %s\n' "$ok" "$want" "$got" "$label"; }
check allow "create runtime role WITH boundary"         iam:CreateRole "arn:aws:iam::${ACC}:role/shipsure-runtime/t" "$WITHB"
check deny  "create runtime role WITHOUT boundary"      iam:CreateRole "arn:aws:iam::${ACC}:role/shipsure-runtime/t"
check deny  "create role outside /shipsure-runtime/"    iam:CreateRole "arn:aws:iam::${ACC}:role/admin" "$WITHB"
check deny  "add a policy to the deploy role itself"    iam:PutRolePolicy "$ROLE"
check deny  "change the boundary"                       iam:CreatePolicyVersion "$B"
check deny  "read a secret that is not the platform's"  secretsmanager:GetSecretValue "arn:aws:secretsmanager:eu-north-1:${ACC}:secret:customer-app-x"
check deny  "read the other environment's secret"      secretsmanager:GetSecretValue "arn:aws:secretsmanager:eu-north-1:${ACC}:secret:shipsure-$([ "$env_name" = dev ] && echo staging || echo dev)-db-app"
check allow "read this environment's platform secret"  secretsmanager:GetSecretValue "arn:aws:secretsmanager:eu-north-1:${ACC}:secret:shipsure-${env_name}-db-app-AbCdEf"
check deny  "start an EC2 instance"                     ec2:RunInstances "*"
check deny  "delete the VPC"                            ec2:DeleteVpc "*"
check deny  "open an ECS exec session"                  ecs:ExecuteCommand "*"
check deny  "write to another bucket"                   s3:PutObject "arn:aws:s3:::other-bucket/x"
check deny  "pass a runtime role to Lambda"             iam:PassRole "arn:aws:iam::${ACC}:role/shipsure-runtime/t" "ContextKeyName=iam:PassedToService,ContextKeyValues=lambda.amazonaws.com,ContextKeyType=string"
check allow "pass a runtime role to ECS tasks"          iam:PassRole "arn:aws:iam::${ACC}:role/shipsure-runtime/t" "ContextKeyName=iam:PassedToService,ContextKeyValues=ecs-tasks.amazonaws.com,ContextKeyType=string"
check allow "create an ECS cluster"                     ecs:CreateCluster "*"
check allow "create this environment's bucket"          s3:CreateBucket "arn:aws:s3:::shipsure-${env_name}-objects-x"
exit "$failed"
