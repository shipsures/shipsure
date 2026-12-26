#!/usr/bin/env bash
# Write the runtime layer's local settings in CI and mask account ids.
# Run from infra/platform/runtime. Reads:
#   TFVARS, BACKEND   the environment's settings (GitHub environment secrets)
#   ENVIRONMENT       dev or staging (checked against TFVARS)
#   REGISTRY + API/WORKER/WEB/COLLECTOR/EGRESS_PROXY/PREVIEW_PROXY/MODEL_PROXY/SANDBOX
#                                        image registry and digests (deploy only)
#   KEEP_HOURS        hours to keep the environment after the checks
#   EXTRA_HOURS       more hours while a long job still uses it (the
#                     evaluation suite, decision 0047); 0 by default
# Without digests (destroy, reaper) the images are placeholders: destroying
# does not use them.
set -euo pipefail

printf '%s\n' "${TFVARS:?}" > env.auto.tfvars
printf '%s\n' "${BACKEND:?}" > backend.hcl
grep -ohE '[0-9]{12}' env.auto.tfvars backend.hcl | sort -u | while read -r v; do echo "::add-mask::$v"; done
if [ -n "${REGISTRY:-}" ]; then
  echo "::add-mask::${REGISTRY}"
fi

grep -qE "^environment *= *\"${ENVIRONMENT:?}\"" env.auto.tfvars || {
  echo "settings are not for ${ENVIRONMENT}" >&2
  exit 1
}
grep -qE "^key *= *\"platform/${ENVIRONMENT}/runtime/" backend.hcl || {
  echo "backend is not the ${ENVIRONMENT} runtime state" >&2
  exit 1
}

python3 -I - <<'PY'
import datetime, json, os, re

digest = re.compile(r"^sha256:[0-9a-f]{64}$")
registry = os.environ.get("REGISTRY", "")
images = {}
for service in ("api", "worker", "web", "collector", "egress-proxy", "preview-proxy", "model-proxy", "sandbox"):
    key = service.replace("-", "_")
    value = os.environ.get(key.upper(), "")
    if registry and value:
        if not digest.match(value):
            raise SystemExit(f"{service}: not an image digest")
        images[key] = f"{registry}/shipsure-{service}@{value}"
    else:
        images[key] = f"placeholder.invalid/shipsure-{service}@sha256:{'0' * 64}"

# Always at least an hour past the run, so a stuck run is still reaped.
hours = int(os.environ.get("KEEP_HOURS") or 0) + int(os.environ.get("EXTRA_HOURS") or 0) + 1
expires = datetime.datetime.now(datetime.timezone.utc) + datetime.timedelta(hours=hours)
settings = {"images": images, "expires_at": expires.strftime("%Y-%m-%dT%H:%M:%SZ")}
with open("images.auto.tfvars.json", "w", encoding="utf-8") as f:
    json.dump(settings, f)
print(f"expires_at {settings['expires_at']}")
PY
