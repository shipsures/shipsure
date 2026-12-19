#!/usr/bin/env bash
# Print the runtime layer's resources (one per line; nothing when it is not
# running). An environment that has never been deployed has no state file at
# all: that also counts as not running. Any other error (access denied, a
# broken backend) fails, so callers fail closed.
# Run from infra/platform/runtime after `tofu init`.
set -uo pipefail
err="$(mktemp)"
trap 'rm -f "$err"' EXIT
if resources="$(tofu state list 2> "$err")"; then
  printf '%s' "$resources"
  exit 0
fi
if grep -q "No state file was found" "$err"; then
  exit 0
fi
sed -E 's/[0-9]{12}/<id>/g' "$err" >&2
exit 1
