#!/usr/bin/env bash
# Print a short-lived (max 1 hour) installation token for the shipsures-agent
# GitHub App, scoped to shipsures/shipsure. Decision 0019.
#
# The app's private key is read from the macOS Keychain
# (service "shipsure-agent-github-app-key"); the app id from
# ~/.config/shipsure/agent-app.json. Neither is in the repository.
#
# Usage: GH_TOKEN="$(scripts/agent-gh-token.sh)" gh pr create ...
set -euo pipefail

CFG="${HOME}/.config/shipsure/agent-app.json"
REPO="shipsures/shipsure"
[ -f "$CFG" ] || { echo "missing $CFG (create the app first)" >&2; exit 1; }
APP_ID="$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["app_id"])' "$CFG")"

b64url() { openssl base64 -A | tr '+/' '-_' | tr -d '='; }
# macOS returns Keychain values that contain newlines (like a PEM key) hex-encoded.
read_key() {
  local raw
  raw="$(security find-generic-password -a shipsures-agent -s shipsure-agent-github-app-key -w)"
  if [[ "$raw" =~ ^[0-9a-fA-F]+$ ]]; then printf '%s' "$raw" | xxd -r -p; else printf '%s\n' "$raw"; fi
}
now="$(date +%s)"
header="$(printf '{"alg":"RS256","typ":"JWT"}' | b64url)"
payload="$(printf '{"iat":%d,"exp":%d,"iss":"%s"}' "$((now - 60))" "$((now + 540))" "$APP_ID" | b64url)"
sig="$(printf '%s.%s' "$header" "$payload" \
  | openssl dgst -sha256 -sign <(read_key) \
  | b64url)"
jwt="${header}.${payload}.${sig}"

api() { curl -fsS -H "Authorization: Bearer $1" -H "Accept: application/vnd.github+json" -H "X-GitHub-Api-Version: 2022-11-28" "${@:2}"; }
inst_id="$(api "$jwt" "https://api.github.com/repos/${REPO}/installation" | python3 -I -c 'import json,sys; print(json.load(sys.stdin)["id"])')"
api "$jwt" -X POST "https://api.github.com/app/installations/${inst_id}/access_tokens" \
  -d "{\"repositories\":[\"${REPO#*/}\"]}" \
  | python3 -I -c 'import json,sys; print(json.load(sys.stdin)["token"])'
