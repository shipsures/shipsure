#!/usr/bin/env bash
# Prove a deploy role's limits with the IAM policy simulator (read-only). The
# simulation includes the role's own policy and its CI permissions boundary
# (decision 0029). Threat TM-034, infra/modules/deploy-role,
# infra/bootstrap/ci_boundary.tf.
# Usage: mise run verify-deploy-roles   (AWS_PROFILE: shipsure-readonly)
set -uo pipefail
env_name="$1"
other="$([ "$env_name" = dev ] && echo staging || echo dev)"
failed=0
ACC=$(aws sts get-caller-identity --query Account --output text)
ROLE="arn:aws:iam::${ACC}:role/shipsure-ci-deploy-${env_name}"
B="arn:aws:iam::${ACC}:policy/shipsure-${env_name}-runtime-boundary"
RT="arn:aws:iam::${ACC}:role/shipsure-runtime/${env_name}"
sim() { # sim <action> <resource> [region] [extra context...]
  local action="$1" resource="$2" region="${3:-eu-north-1}"
  shift 3 2> /dev/null || shift $#
  local extra=(--context-entries "ContextKeyName=aws:RequestedRegion,ContextKeyValues=${region},ContextKeyType=string")
  for c in "$@"; do extra+=("$c"); done
  aws iam simulate-principal-policy --policy-source-arn "$ROLE" --action-names "$action" --resource-arns "$resource" "${extra[@]}" \
    --query 'EvaluationResults[0].EvalDecision' --output text
}
ctx() { echo "ContextKeyName=$1,ContextKeyValues=$2,ContextKeyType=string"; }
check() { # check allow|deny <label> <action> <resource> [region] [context...]
  local want="$1" label="$2"; shift 2
  local got ok=FAIL
  got=$(sim "$@")
  { [ "$want" = allow ] && [ "$got" = allowed ]; } || { [ "$want" = deny ] && { [ "$got" = explicitDeny ] || [ "$got" = implicitDeny ]; }; } && ok=ok
  [ "$ok" = ok ] || failed=1
  printf '%-4s %-6s %-14s %s\n' "$ok" "$want" "$got" "$label"
}
WITHB="$(ctx iam:PermissionsBoundary "$B")"
check allow "create runtime role WITH boundary"            iam:CreateRole "${RT}/t" eu-north-1 "$WITHB"
check deny  "create runtime role WITHOUT boundary"         iam:CreateRole "${RT}/t"
check deny  "create a role in the other environment's path" iam:CreateRole "arn:aws:iam::${ACC}:role/shipsure-runtime/${other}/t" eu-north-1 "$(ctx iam:PermissionsBoundary "arn:aws:iam::${ACC}:policy/shipsure-${other}-runtime-boundary")"
check deny  "create role outside /shipsure-runtime/"       iam:CreateRole "arn:aws:iam::${ACC}:role/admin" eu-north-1 "$WITHB"
check deny  "add a policy to the deploy role itself"       iam:PutRolePolicy "$ROLE"
check deny  "change the runtime boundary"                  iam:CreatePolicyVersion "$B"
check deny  "change the CI boundary"                       iam:CreatePolicyVersion "arn:aws:iam::${ACC}:policy/shipsure-ci-boundary"
check deny  "create an IAM user"                           iam:CreateUser "arn:aws:iam::${ACC}:user/x"
check deny  "create an access key"                         iam:CreateAccessKey "arn:aws:iam::${ACC}:user/x"
check deny  "create an organisation (ends the credits)"    organizations:CreateOrganization "*"
check deny  "stop the trail"                               cloudtrail:StopLogging "arn:aws:cloudtrail:eu-north-1:${ACC}:trail/shipsure-trail"
check deny  "delete a log object"                          s3:DeleteObject "arn:aws:s3:::shipsure-logs-${ACC}/AWSLogs/x"
check deny  "read another environment's state"             s3:GetObject "arn:aws:s3:::shipsure-tfstate-${ACC}/platform/${other}/runtime/terraform.tfstate"
check allow "write this environment's state"               s3:PutObject "arn:aws:s3:::shipsure-tfstate-${ACC}/platform/${env_name}/runtime/terraform.tfstate"
check deny  "read a secret that is not the platform's"     secretsmanager:GetSecretValue "arn:aws:secretsmanager:eu-north-1:${ACC}:secret:customer-app-x"
check deny  "read the other environment's secret"          secretsmanager:GetSecretValue "arn:aws:secretsmanager:eu-north-1:${ACC}:secret:shipsure-${other}-db-app"
check allow "read this environment's platform secret"      secretsmanager:GetSecretValue "arn:aws:secretsmanager:eu-north-1:${ACC}:secret:shipsure-${env_name}-db-app-AbCdEf"
check deny  "delete a database tagged for ${other}"        rds:DeleteDBInstance "arn:aws:rds:eu-north-1:${ACC}:db:shipsure-${other}" eu-north-1 "$(ctx aws:ResourceTag/environment "$other")"
check allow "delete a database tagged for ${env_name}"     rds:DeleteDBInstance "arn:aws:rds:eu-north-1:${ACC}:db:shipsure-${env_name}" eu-north-1 "$(ctx aws:ResourceTag/environment "$env_name")"
check deny  "schedule deletion of a shared key"            kms:ScheduleKeyDeletion "arn:aws:kms:eu-north-1:${ACC}:key/x" eu-north-1 "$(ctx aws:ResourceTag/environment shared)"
check deny  "start an EC2 instance"                        ec2:RunInstances "*"
check deny  "delete a VPC"                                 ec2:DeleteVpc "*"
check deny  "open an ECS exec session"                     ecs:ExecuteCommand "*"
check deny  "write to another bucket"                      s3:PutObject "arn:aws:s3:::other-bucket/x"
check deny  "pass a runtime role to Lambda"                iam:PassRole "${RT}/t" eu-north-1 "$(ctx iam:PassedToService lambda.amazonaws.com)"
check allow "pass a runtime role to ECS tasks"             iam:PassRole "${RT}/t" eu-north-1 "$(ctx iam:PassedToService ecs-tasks.amazonaws.com)"
check allow "simulate this environment's runtime roles"    iam:SimulatePrincipalPolicy "${RT}/shipsure-${env_name}-worker"
check deny  "simulate the deploy role itself"              iam:SimulatePrincipalPolicy "$ROLE"
check allow "create a DNS Firewall rule group"            route53resolver:CreateFirewallRuleGroup "*"
check allow "create an ECS cluster"                        ecs:CreateCluster "*"
check deny  "create an ECS cluster in eu-west-1"           ecs:CreateCluster "*" eu-west-1
check deny  "create a queue in us-east-1"                  sqs:CreateQueue "*" us-east-1
check deny  "create a WAF in us-east-1"                    wafv2:CreateWebACL "*" us-east-1
check allow "create a regional WAF in eu-north-1"         wafv2:CreateWebACL "*"
check allow "create this environment's bucket"             s3:CreateBucket "arn:aws:s3:::shipsure-${env_name}-objects-x"
exit "$failed"
