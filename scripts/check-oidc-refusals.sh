#!/usr/bin/env bash
# Negative test for TM-031 (OIDC role assumed from another context): a pull
# request's GitHub OIDC token must not get the deploy or bootstrap-apply
# roles, which trust only their GitHub environments
# (repo:shipsures/shipsure:environment:<env>). Positive control: the same
# token gets the read-only plan role. Prints role names only, never ARNs.
# Runs in a pull_request job with `id-token: write`.
# Usage: PLAN_ROLE_ARN=... scripts/check-oidc-refusals.sh
set -euo pipefail

: "${PLAN_ROLE_ARN:?}" "${ACTIONS_ID_TOKEN_REQUEST_URL:?}" "${ACTIONS_ID_TOKEN_REQUEST_TOKEN:?}"
token="$(curl -fsS -H "Authorization: bearer ${ACTIONS_ID_TOKEN_REQUEST_TOKEN}" \
  "${ACTIONS_ID_TOKEN_REQUEST_URL}&audience=sts.amazonaws.com" | jq -r .value)"
echo "::add-mask::${token}"
prefix="${PLAN_ROLE_ARN%/*}"
failed=0

try() { # try <role-name> <expect: allowed|refused>
  local role="$1" want="$2" got out
  if out="$(aws sts assume-role-with-web-identity --role-arn "${prefix}/${role}" \
    --role-session-name "oidc-negative-test" --web-identity-token "$token" \
    --duration-seconds 900 --query 'Credentials.Expiration' --output text 2>&1)"; then
    got=allowed
  elif grep -q "AccessDenied" <<< "$out"; then
    got=refused
  else
    got="error"
  fi
  if [ "$got" = "$want" ]; then
    printf 'ok    %-32s %s\n' "$role" "$got"
  else
    printf 'FAIL  %-32s %s (expected %s)\n' "$role" "$got" "$want"
    failed=1
  fi
}

try shipsure-ci-plan-readonly allowed
try shipsure-ci-deploy-dev refused
try shipsure-ci-deploy-staging refused
try shipsure-ci-bootstrap-apply refused
exit "$failed"
