#!/usr/bin/env bash
# Create or update the pull request comment that starts with a marker line,
# so each CI job keeps exactly one comment of its own.
# Usage: scripts/pr-comment.sh <pr-number> <marker> <body-file>
# Needs GH_TOKEN and GITHUB_REPOSITORY.
set -euo pipefail
pr="$1" marker="$2" body="$3"
id="$(gh api "repos/${GITHUB_REPOSITORY}/issues/${pr}/comments" --paginate \
  --jq ".[] | select(.user.login == \"github-actions[bot]\" and (.body | startswith(\"${marker}\"))) | .id" | tail -1)"
if [ -n "$id" ]; then
  gh api -X PATCH "repos/${GITHUB_REPOSITORY}/issues/comments/${id}" -F "body=@${body}" > /dev/null
else
  gh api -X POST "repos/${GITHUB_REPOSITORY}/issues/${pr}/comments" -F "body=@${body}" > /dev/null
fi
