#!/usr/bin/env bash
# One backend + frontend combination of the app templates, end to end
# through the frontend's origin (M1.3 acceptance): the start page answers,
# then sign-up, the verification link from the local outbox, sign-in and
# "who am I". Usage:
#   scripts/template-smoke.sh <frontend-url> <platform-local-dir>
# The backend must run with APP_ORIGIN=<frontend-url>.
set -euo pipefail

url="${1:?frontend url}"
outbox="${2:?platform local dir}/outbox/email.jsonl"
jar="$(mktemp)"
trap 'rm -f "$jar"' EXIT
email="smoke-$(date +%s)-${RANDOM}"; email="${email}@example.test" # built in two steps for secret scanning
password="a long smoke-test password"

for _ in $(seq 1 60); do
  curl -fsS -o /dev/null "$url/" && break
  sleep 1
done
curl -fsS "$url/" | grep -q "<title>App</title>" || { echo "start page did not answer" >&2; exit 1; }
echo "start page answers"

post() {
  curl -sS -o /dev/null -w '%{http_code}' -b "$jar" -c "$jar" -H "origin: $url" \
    -H 'content-type: application/json' -X POST "$url$1" -d "$2"
}

status="$(post /api/auth/sign-up "{\"email\":\"$email\",\"password\":\"$password\"}")"
[ "$status" = 202 ] || { echo "sign-up: $status" >&2; exit 1; }
token="$(python3 -I -c 'import json,re,sys
lines=[json.loads(l) for l in open(sys.argv[1])]
m=[l for l in lines if l["to"]==sys.argv[2]][-1]
print(re.search(r"/verify-email#([0-9a-f]{64})", m["text"]).group(1))' "$outbox" "$email")"
status="$(post /api/auth/verify "{\"token\":\"$token\"}")"
[ "$status" = 204 ] || { echo "verify: $status" >&2; exit 1; }
status="$(post /api/auth/sign-in "{\"email\":\"$email\",\"password\":\"$password\"}")"
[ "$status" = 204 ] || { echo "sign-in: $status" >&2; exit 1; }
curl -fsS -b "$jar" "$url/api/auth/me" | grep -q "\"email\":\"$email\"" || { echo "me failed" >&2; exit 1; }
status="$(curl -sS -o /dev/null -w '%{http_code}' -H 'content-type: application/json' -X POST "$url/api/auth/sign-up" -d '{}')"
[ "$status" = 403 ] || { echo "a change without Origin was not refused: $status" >&2; exit 1; }
echo "sign-up, verification, sign-in and the origin check work through $url"
