#!/usr/bin/env bash
# Smoke test a deployed environment through its public address (CloudFront).
# Usage: scripts/smoke-test.sh https://<id>.cloudfront.net
# Each check names what it proves; the first failure stops the run.
set -euo pipefail

base="${1:?usage: smoke-test.sh <public-url>}"
base="${base%/}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
failures=0

fetch() { # fetch <path> [curl args...] -> writes headers/body, prints status
  local path="$1"
  shift
  curl -sS --max-time 15 -o "$work/body" -D "$work/headers" -w '%{http_code}' "$@" "${base}${path}"
}

header() { # header <name> -> value (case-insensitive), empty if missing
  grep -i "^$1:" "$work/headers" | head -1 | cut -d: -f2- | tr -d '\r' | sed 's/^ *//'
}

check() { # check <description> <condition...>
  local description="$1"
  shift
  if "$@"; then
    echo "ok   ${description}"
  else
    echo "FAIL ${description}"
    failures=$((failures + 1))
  fi
}

# CloudFront and the services can take a few minutes to answer after a
# deploy; wait for the web app before judging anything.
for attempt in $(seq 1 40); do
  status="$(fetch /healthz || true)"
  [ "$status" = "200" ] && break
  echo "waiting for ${base}/healthz (attempt ${attempt}: ${status:-no answer})"
  sleep 15
done

status="$(fetch /healthz)"
check "web answers /healthz through CloudFront and the ALB" test "$status" = 200

status="$(fetch /)"
check "home page renders (200, HTML)" test "$status" = 200
check "home page is HTML" grep -qi '^content-type: text/html' "$work/headers"
check "HSTS header is set" test -n "$(header strict-transport-security)"
check "CSP header with a nonce is set" grep -qi "^content-security-policy:.*nonce-" "$work/headers"
check "page is not framable" grep -qiE "^(x-frame-options: deny|content-security-policy:.*frame-ancestors 'none')" "$work/headers"

status="$(fetch /v1/openapi.json)"
check "API answers /v1/openapi.json" test "$status" = 200

status="$(fetch /v1/me)"
check "anonymous /v1/me is refused with 401" test "$status" = 401
check "refusal is RFC 9457 problem JSON" grep -qi '^content-type: application/problem+json' "$work/headers"

status="$(fetch /v1/me -H 'Cookie: __Host-shipsure_session=not-a-real-session')"
check "unknown session cookie is refused with 401" test "$status" = 401

# Starting a sign-in stores a single-use login attempt in PostgreSQL before
# redirecting, so a 302 to Cognito proves API -> database (TLS, app role,
# migrations) and the Cognito client settings.
status="$(fetch /v1/auth/login)"
location="$(header location)"
check "sign-in start redirects (302)" test "$status" = 302
check "redirect goes to the Cognito hosted sign-in with PKCE" \
  bash -c '[[ "$1" == https://*.auth.*.amazoncognito.com/oauth2/authorize?* && "$1" == *code_challenge_method=S256* ]]' _ "$location"
check "sign-in start sets no session cookie" bash -c '! grep -qi "^set-cookie: __Host-shipsure_session=" "$1"' _ "$work/headers"

if [[ "$location" == https://*.amazoncognito.com/* ]]; then
  login_status="$(curl -sS --max-time 15 -o /dev/null -w '%{http_code}' -L "$location")"
  check "Cognito sign-in page loads" test "$login_status" = 200
fi

status="$(fetch /v1/auth/logout -X POST -H 'Origin: https://evil.example')"
check "cross-origin sign-out is refused" test "$status" -ge 400 -a "$status" -lt 500

if [ "$failures" -gt 0 ]; then
  echo "${failures} smoke check(s) failed"
  exit 1
fi
echo "all smoke checks passed"
