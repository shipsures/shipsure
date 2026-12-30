#!/usr/bin/env bash
# Scan one image's SBOM with grype, failing on high or critical findings.
# Usage: scripts/scan-image.sh <service> <sbom.spdx.json>
#
# The sandbox image has a time-limited exception for two unpatched Alpine
# findings (decision 0054, .github/grype-sandbox.yaml). It applies only up
# to and including SANDBOX_EXCEPTION_UNTIL; after that the sandbox is
# scanned like every other image.
set -euo pipefail

SANDBOX_EXCEPTION_UNTIL=2027-01-13

service="$1"
sbom="$2"
args=(--fail-on high -o table)
if [[ "$service" == sandbox ]]; then
  today="$(date -u +%F)"
  if [[ ! "$today" > "$SANDBOX_EXCEPTION_UNTIL" ]]; then
    echo "sandbox: scan exception of decision 0054 applies until ${SANDBOX_EXCEPTION_UNTIL}"
    args+=(--config "$(dirname "$0")/../.github/grype-sandbox.yaml")
  fi
fi
grype "sbom:${sbom}" "${args[@]}"
