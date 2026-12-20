#!/usr/bin/env bash
# Spike S3 (throwaway, owner-approved 2026-12-20): can the worker apply and
# destroy a per-app stack? Owner's admin sign-in (AWS_PROFILE=shipsure-demo)
# applies the shared base; per-app stacks are applied and destroyed as the
# worker role, one tagged session per app, each with its own state.
#   run.sh up        base, then apps 1..3 (timed), reachability through the ALB
#   run.sh scope     as app 1's worker session: touch app 2 and the shared ALB
#   run.sh down      destroy apps 3..1 (timed), then the base; leftover check
set -euo pipefail
cd "$(dirname "$0")"
export AWS_REGION=eu-north-1
APPS="spike-app-1 spike-app-2 spike-app-3"
mask() { sed -E 's/[0-9]{12}/<id>/g'; }
now() { python3 -c 'import time;print(time.time())'; }
secs() { python3 -c "print(round($2-$1,1))"; }

base_vars() { (cd base && tofu output -json) | python3 -c '
import json,sys
o=json.load(sys.stdin); keys=["vpc_id","subnets","alb_sg","listener_arn","cluster","bucket","execution_role_arn","worker_role_arn","log_group"]
print(json.dumps({"base":{k:o[k]["value"] for k in keys}}))' > app/base.auto.tfvars.json; }

app_apply() { # app_apply <app> <priority>
  (cd app && { tofu workspace select "$1" 2> /dev/null || tofu workspace new "$1"; } > /dev/null &&
    tofu apply -auto-approve -input=false -no-color -var "app_id=$1" -var "priority=$2" > "../apply-$1.log" 2>&1)
}

up() {
  (cd base && tofu init -input=false -no-color > /dev/null && tofu apply -auto-approve -input=false -no-color > ../base.log 2>&1) || { grep -A5 Error base.log | mask; exit 1; }
  echo "base: $(grep -E '^Apply complete' base.log)"
  base_vars
  (cd app && tofu init -input=false -no-color > /dev/null)
  # IAM is eventually consistent: a new role and policy take a while to work.
  role="$(cd base && tofu output -raw worker_role_arn)"
  for _ in $(seq 1 24); do
    if creds="$(aws sts assume-role --role-arn "$role" --role-session-name ready --tags Key=spike-app,Value=spike-app-1 --query Credentials --output json 2> /dev/null)" &&
      AWS_ACCESS_KEY_ID="$(jq -r .AccessKeyId <<< "$creds")" AWS_SECRET_ACCESS_KEY="$(jq -r .SecretAccessKey <<< "$creds")" \
        AWS_SESSION_TOKEN="$(jq -r .SessionToken <<< "$creds")" AWS_PROFILE='' \
        aws elbv2 describe-target-groups --max-items 1 > /dev/null 2>&1; then
      break
    fi
    sleep 5
  done
  alb="$(cd base && tofu output -raw alb_dns)"
  p=10
  for a in $APPS; do
    t0="$(now)"
    if ! app_apply "$a" "$p"; then grep -B2 -A8 Error "apply-$a.log" | mask; exit 1; fi
    echo "${a}: applied as the worker in $(secs "$t0" "$(now)") s ($(grep -E '^Apply complete' "apply-$a.log"))"
    p=$((p + 10))
  done
  for a in $APPS; do
    code="$(curl -s -o /dev/null -w '%{http_code} %header{server}' "http://${alb}/${a}/")"
    echo "${a}: through the load balancer: ${code}"
  done
}

scope() {
  role="$(cd base && tofu output -raw worker_role_arn)"
  creds="$(aws sts assume-role --role-arn "$role" --role-session-name scope-test --tags Key=spike-app,Value=spike-app-1 \
    --query Credentials --output json)"
  export AWS_ACCESS_KEY_ID AWS_SECRET_ACCESS_KEY AWS_SESSION_TOKEN
  AWS_ACCESS_KEY_ID="$(jq -r .AccessKeyId <<< "$creds")"
  AWS_SECRET_ACCESS_KEY="$(jq -r .SecretAccessKey <<< "$creds")"
  AWS_SESSION_TOKEN="$(jq -r .SessionToken <<< "$creds")"
  unset AWS_PROFILE
  sg2="$(aws ec2 describe-security-groups --filters Name=group-name,Values=spike-app-2 --query 'SecurityGroups[0].GroupId' --output text)"
  sg1="$(aws ec2 describe-security-groups --filters Name=group-name,Values=spike-app-1 --query 'SecurityGroups[0].GroupId' --output text)"
  alb_arn="$(aws elbv2 describe-load-balancers --names shipsure-spike-s3 --query 'LoadBalancers[0].LoadBalancerArn' --output text)"
  try() { # try <expect allowed|refused> <label> <command...>
    local want="$1" label="$2" got; shift 2
    if out="$("$@" 2>&1)"; then got=allowed; elif grep -qE 'AccessDenied|UnauthorizedOperation|not authorized' <<< "$out"; then got=refused; else got="error: $(tail -1 <<< "$out" | mask)"; fi
    if [ "$got" = "$want" ]; then echo "ok    ${label}: ${got}"; else echo "FAIL  ${label}: ${got} (expected ${want})"; fi
  }
  try allowed "app 1 session changes app 1's security group (dry run)" \
    aws ec2 authorize-security-group-ingress --group-id "$sg1" --protocol tcp --port 81 --source-group "$sg1" --dry-run
  try refused "app 1 session changes app 2's security group" \
    aws ec2 authorize-security-group-ingress --group-id "$sg2" --protocol tcp --port 81 --source-group "$sg2" --dry-run
  try refused "app 1 session deletes app 2's service" \
    aws ecs delete-service --cluster shipsure-spike-s3 --service spike-app-2 --force
  try refused "app 1 session reads app 2's secret" \
    aws secretsmanager get-secret-value --secret-id spike-apps/spike-app-2/config
  try refused "app 1 session deletes the shared load balancer" \
    aws elbv2 delete-load-balancer --load-balancer-arn "$alb_arn"
  try refused "app 1 session creates a role outside its path" \
    aws iam create-role --role-name spike-escape --assume-role-policy-document '{"Version":"2012-10-17","Statement":[]}'
}

down() {
  for a in spike-app-3 spike-app-2 spike-app-1; do
    t0="$(now)"
    (cd app && tofu workspace select "$a" > /dev/null &&
      tofu destroy -auto-approve -input=false -no-color -var "app_id=$a" -var "priority=10" > "../destroy-$a.log" 2>&1) ||
      { grep -B2 -A8 Error "destroy-$a.log" | mask; exit 1; }
    echo "${a}: destroyed as the worker in $(secs "$t0" "$(now)") s ($(grep -E '^Destroy complete' "destroy-$a.log"))"
  done
  t0="$(now)"
  (cd base && tofu destroy -auto-approve -input=false -no-color > ../base-destroy.log 2>&1) || { grep -A6 Error base-destroy.log | mask; exit 1; }
  echo "base: destroyed in $(secs "$t0" "$(now)") s ($(grep -E '^Destroy complete' base-destroy.log))"
  echo "--- leftovers (billable or named for the spike):"
  aws elbv2 describe-load-balancers --query "LoadBalancers[?starts_with(LoadBalancerName, 'shipsure-spike')].LoadBalancerName" --output text
  aws elbv2 describe-target-groups --query "TargetGroups[?starts_with(TargetGroupName, 'spike-app')].TargetGroupName" --output text
  aws ec2 describe-vpcs --filters Name=tag:spike,Values=s3 --query 'Vpcs[].VpcId' --output text
  aws ecs list-clusters --query "clusterArns[?contains(@, 'spike')]" --output text
  aws secretsmanager list-secrets --filters Key=name,Values=spike-apps --query 'SecretList[].Name' --output text
  aws iam list-roles --path-prefix /spike-apps/ --query 'Roles[].RoleName' --output text
  aws ec2 describe-addresses --filters Name=tag:spike,Values=s3 --query 'Addresses[].PublicIp' --output text
  echo "(empty lines above mean nothing is left)"
}

"${1:?up|scope|down}" 2>&1 | mask
