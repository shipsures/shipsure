#!/usr/bin/env bash
# The deploy's model-proxy check (M1.8, decision 0045). Usage:
#   scripts/runtime-model-check.sh <tofu-outputs.json> <environment>
# 1. The price table matches the AWS Price List (check-model-prices.py).
# 2. IAM's policy simulator: the model proxy's role may call the agent's
#    model in this region; another model, another region, and every other
#    role are refused (TM-015, TM-025).
# 3. The model proxy answers on its own address and refuses a request
#    without a session credential; the main address does not reach it.
set -euo pipefail

outputs="${1:?usage: runtime-model-check.sh <outputs.json> <environment>}"
env_name="${2:?environment}"
prefix="shipsure-${env_name}"
region="${AWS_REGION:-eu-north-1}"
here="$(cd "$(dirname "$0")" && pwd)"

python3 -I "$here/check-model-prices.py" "$outputs"

read -r model model_url public_url < <(python3 -I -c '
import json, sys
o = json.load(open(sys.argv[1]))
print(o["models"]["value"]["agent"], o["model_url"]["value"], o["public_url"]["value"])' "$outputs")
arn() { echo "arn:aws:bedrock:$1::foundation-model/$2"; }

# The account sits in AWS's own organisation, whose policies allow only some
# regions; the simulator needs the request's region to apply them.
decision() { # role action resource region
  aws iam simulate-principal-policy --policy-source-arn "$1" \
    --action-names "$2" --resource-arns "$3" \
    --context-entries "ContextKeyName=aws:RequestedRegion,ContextKeyValues=$4,ContextKeyType=string" \
    --query 'EvaluationResults[0].EvalDecision' --output text
}
failed=0
expect() { # want description role action resource region
  local got
  got="$(decision "$3" "$4" "$5" "$6")"
  case "$1:$got" in
    allow:allowed | deny:implicitDeny | deny:explicitDeny) echo "ok   $2" ;;
    *) echo "FAIL $2: $got"; failed=1 ;;
  esac
}
role_arn() { aws iam get-role --role-name "${prefix}-$1" --query Role.Arn --output text; }

proxy_role="$(role_arn model-proxy)"
for action in bedrock:InvokeModel bedrock:InvokeModelWithResponseStream; do
  expect allow "model proxy: $action on the agent's model" "$proxy_role" "$action" "$(arn "$region" "$model")" "$region"
done
expect deny "model proxy: a model off the list" "$proxy_role" bedrock:InvokeModel "$(arn "$region" anthropic.claude-sonnet-4-5-20250929-v1:0)" "$region"
expect deny "model proxy: the agent's model in another region" "$proxy_role" bedrock:InvokeModel "$(arn eu-west-1 "$model")" eu-west-1
expect deny "model proxy: Bedrock's other actions" "$proxy_role" bedrock:CreateModelCustomizationJob "$(arn "$region" "$model")" "$region"
for role in api worker web execution; do
  expect deny "$role: the agent's model" "$(role_arn "$role")" bedrock:InvokeModel "$(arn "$region" "$model")" "$region"
done

# The proxy's own address: health, and a refusal without a credential.
status() { curl -s -o /dev/null -w '%{http_code}' --max-time 20 "$@"; }
for _ in $(seq 1 30); do
  [ "$(status "${model_url}/healthz")" = 200 ] && break
  sleep 10
done
check_status() { # want description args...
  local want="$1" what="$2" got
  shift 2
  got="$(status "$@")"
  if [ "$got" = "$want" ]; then echo "ok   $what ($got)"; else echo "FAIL $what: $got, want $want"; failed=1; fi
}
check_status 200 "model proxy health on its address" "${model_url}/healthz"
# Ready means it reaches its database (TLS verified): every credential check
# reads the session there, so without it every sandbox is refused.
check_status 200 "model proxy reaches its database (ready)" "${model_url}/readyz"
check_status 401 "model call without a credential is refused" -X POST -H 'content-type: application/json' --data '{"messages":[]}' "${model_url}/v1/bedrock/model/agent/converse"
check_status 401 "session messages without a credential are refused" "${model_url}/v1/session/messages"
# A model call is larger than the WAF inspects (8 KB): it must reach the
# proxy, which refuses it for want of a credential (decision 0046).
big="$(head -c 20000 /dev/zero | tr '\0' 'a')"
check_status 401 "a large model call reaches the proxy (not the WAF)" -X POST -H 'content-type: application/json' --data "{\"messages\":[{\"role\":\"user\",\"content\":[{\"text\":\"${big}\"}]}]}" "${model_url}/v1/bedrock/model/agent/converse"
# Every other host keeps the body rules: the same body is blocked there.
check_status 403 "a large body to the main address is blocked by the WAF" -X POST -H 'content-type: application/json' --data "{\"messages\":[{\"role\":\"user\",\"content\":[{\"text\":\"${big}\"}]}]}" "${public_url}/v1/bedrock/model/agent/converse"
# Except a builder session's chat (decision 0050): a long message there
# reaches the API, which refuses it without a session.
check_status 401 "a long chat message reaches the API (not the WAF)" -X POST -H 'content-type: application/json' --data "{\"content\":\"${big}\"}" "${public_url}/v1/workspaces/ws_00000000000000000000000000/sessions/ses_00000000000000000000000000/messages"
check_status 401 "a forged credential is refused" -H "Authorization: Bearer v1.model.ses_00000000000000000000000000.ws_00000000000000000000000000.9999999999.AAAA" "${model_url}/v1/session/messages"
# The main address never reaches the model proxy (the API answers instead).
got="$(curl -s --max-time 20 -X POST -H 'content-type: application/json' --data '{}' "${public_url}/v1/bedrock/model/agent/converse" | head -c 300)"
if printf '%s' "$got" | grep -q 'credential'; then
  echo "FAIL the main address reached the model proxy"; failed=1
else
  echo "ok   the main address does not reach the model proxy"
fi

[ "$failed" = 0 ] || { echo "model proxy check failed" >&2; exit 1; }
echo "model proxy check passed: prices, model permissions and its address"
