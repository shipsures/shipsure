#!/usr/bin/env bash
# After failed browser tests, print what the sandboxes, the proxies (preview,
# model, egress) and the worker logged in the last two hours, before destroy
# removes the logs.
# Only the time, level, message, session id and the sandbox's seconds are
# printed: never request paths (an entry link carries a token) or other
# fields. The repository is public, and so is this output.
# Usage: scripts/runtime-failure-logs.sh <environment>
set -euo pipefail

environment="${1:?usage: runtime-failure-logs.sh <environment>}"
since=$(( ($(date +%s) - 7200) * 1000 ))

for group in sandbox preview-proxy model-proxy egress-proxy worker; do
  echo "== ${group} =="
  aws logs filter-log-events --log-group-name "/shipsure/${environment}/${group}" \
    --start-time "$since" --output json \
    | jq -r '.events[] | .message | (try fromjson catch null) | select(type == "object")
        | [.timestamp, .level, .message, .session_id, .seconds]
        | map((. // "") | tostring) | join(" ")' \
    | tail -n 200 || echo "(could not read ${group})"
done
