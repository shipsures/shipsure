#!/usr/bin/env bash
# Spike S2 (throwaway, owner-approved 2026-12-20): AgentCore Runtime in
# eu-north-1 — create a tiny runtime, time cold and warm invocations, then
# delete everything. Needs the owner's admin sign-in (AWS_PROFILE=shipsure-demo)
# and crane (mise exec crane@0.22.1).
#   run.sh up       create the repo, image, role and runtime; wait until READY
#   run.sh measure  invoke: new sessions (cold) and repeated calls (warm)
#   run.sh down     delete the runtime, role, repo and log groups
set -euo pipefail
cd "$(dirname "$0")"
export AWS_REGION=eu-north-1
NAME=shipsure_spike_s2
REPO=shipsure-spike-agentcore
ROLE=shipsure-spike-agentcore
ACCOUNT="$(aws sts get-caller-identity --query Account --output text)"
REGISTRY="${ACCOUNT}.dkr.ecr.${AWS_REGION}.amazonaws.com"
mask() { sed -E 's/[0-9]{12}/<id>/g'; }
runtime_id() {
  aws bedrock-agentcore-control list-agent-runtimes \
    --query "agentRuntimes[?agentRuntimeName=='${NAME}'].agentRuntimeId | [0]" --output text
}

up() {
  aws ecr create-repository --repository-name "$REPO" --image-tag-mutability IMMUTABLE \
    --tags Key=environment,Value=spike Key=owner,Value=shipsure-platform > /dev/null
  aws ecr get-login-password | crane auth login "$REGISTRY" -u AWS --password-stdin > /dev/null
  crane copy --platform linux/arm64 public.ecr.aws/docker/library/python:3.13-slim "${REGISTRY}/${REPO}:base"
  mkdir -p layer/app && cp app.py layer/app/app.py
  tar -C layer -cf layer.tar app
  crane append -b "${REGISTRY}/${REPO}:base" -f layer.tar -t "${REGISTRY}/${REPO}:app" > /dev/null
  digest="$(crane mutate "${REGISTRY}/${REPO}:app" --entrypoint python3,/app/app.py \
    --exposed-ports 8080 -t "${REGISTRY}/${REPO}:v1" | sed 's/.*@//')"
  rm -rf layer layer.tar
  echo "image pushed: ${REPO}@${digest}"

  aws iam create-role --role-name "$ROLE" --assume-role-policy-document "$(cat <<JSON
{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Principal":{"Service":"bedrock-agentcore.amazonaws.com"},
"Action":"sts:AssumeRole","Condition":{"StringEquals":{"aws:SourceAccount":"${ACCOUNT}"}}}]}
JSON
)" --tags Key=environment,Value=spike > /dev/null
  aws iam put-role-policy --role-name "$ROLE" --policy-name pull-and-log --policy-document "$(cat <<JSON
{"Version":"2012-10-17","Statement":[
 {"Effect":"Allow","Action":"ecr:GetAuthorizationToken","Resource":"*"},
 {"Effect":"Allow","Action":["ecr:BatchGetImage","ecr:GetDownloadUrlForLayer"],"Resource":"arn:aws:ecr:${AWS_REGION}:${ACCOUNT}:repository/${REPO}"},
 {"Effect":"Allow","Action":["logs:CreateLogGroup","logs:CreateLogStream","logs:PutLogEvents","logs:DescribeLogStreams"],
  "Resource":"arn:aws:logs:${AWS_REGION}:${ACCOUNT}:log-group:/aws/bedrock-agentcore/runtimes/*"}]}
JSON
)"
  sleep 10 # IAM propagation
  started="$(date +%s)"
  aws bedrock-agentcore-control create-agent-runtime --agent-runtime-name "$NAME" \
    --agent-runtime-artifact "{\"containerConfiguration\":{\"containerUri\":\"${REGISTRY}/${REPO}@${digest}\"}}" \
    --role-arn "arn:aws:iam::${ACCOUNT}:role/${ROLE}" \
    --network-configuration '{"networkMode":"PUBLIC"}' \
    --tags environment=spike,owner=shipsure-platform > /dev/null
  id="$(runtime_id)"
  for _ in $(seq 1 60); do
    status="$(aws bedrock-agentcore-control get-agent-runtime --agent-runtime-id "$id" --query status --output text)"
    [ "$status" = READY ] && break
    case "$status" in *FAILED*) echo "runtime ${status}"; aws bedrock-agentcore-control get-agent-runtime --agent-runtime-id "$id" --query failureReason --output text | mask; exit 1 ;; esac
    sleep 5
  done
  echo "runtime ${status} after $(( $(date +%s) - started )) s"
}

invoke() { # invoke <session-id> -> prints "<ms> <body>"
  local arn="$1" session="$2" t0 t1
  t0="$(python3 -c 'import time;print(time.time())')"
  aws bedrock-agentcore invoke-agent-runtime --agent-runtime-arn "$arn" \
    --runtime-session-id "$session" --content-type application/json \
    --payload "$(printf '{"prompt":"ping"}' | base64)" out.json > /dev/null
  t1="$(python3 -c 'import time;print(time.time())')"
  printf '%6.0f ms  %s\n' "$(python3 -c "print(($t1-$t0)*1000)")" "$(cat out.json)"
  rm -f out.json
}

measure() {
  id="$(runtime_id)"
  arn="$(aws bedrock-agentcore-control get-agent-runtime --agent-runtime-id "$id" --query agentRuntimeArn --output text)"
  for round in 1 2 3; do
    session="spike-s2-session-$(python3 -c 'import uuid;print(uuid.uuid4().hex)')"
    echo "new session ${round} (cold):"
    invoke "$arn" "$session"
    echo "same session, warm:"
    for _ in 1 2 3; do invoke "$arn" "$session"; done
  done
}

down() {
  id="$(runtime_id)"
  if [ -n "$id" ] && [ "$id" != None ]; then
    aws bedrock-agentcore-control delete-agent-runtime --agent-runtime-id "$id" > /dev/null
    for _ in $(seq 1 60); do
      [ "$(runtime_id)" = None ] && break
      sleep 5
    done
    echo "runtime deleted"
  fi
  aws iam delete-role-policy --role-name "$ROLE" --policy-name pull-and-log 2> /dev/null || true
  aws iam delete-role --role-name "$ROLE" 2> /dev/null && echo "role deleted" || true
  aws ecr delete-repository --repository-name "$REPO" --force > /dev/null 2>&1 && echo "repository deleted" || true
  for g in $(aws logs describe-log-groups --log-group-name-prefix /aws/bedrock-agentcore/runtimes/ \
    --query "logGroups[?contains(logGroupName, '${NAME}')].logGroupName" --output text); do
    aws logs delete-log-group --log-group-name "$g" && echo "log group deleted"
  done
}

"${1:?up|measure|down}" 2>&1 | mask
