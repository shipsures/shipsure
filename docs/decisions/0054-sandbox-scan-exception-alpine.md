# 0054. A 14-day scan exception for two unpatched findings in the sandbox image

- Status: Accepted (owner, 2026-12-30: chose the 14-day exception)
- Date: 2026-12-30
- Deciders: owner
- Expires: 2027-01-13 (after that date the exception no longer applies)

## Context

- **The image scan (grype, `--fail-on high`) refuses the sandbox image** since 2026-12-30, on findings published that week:
  - CVE-2026-157324 (High) in busybox 1.38.0-r13: `busybox`, `busybox-binsh`, `ssl_client`;
  - CVE-2026-120664 (High) in OpenSSL 3.5.10-r0: `libssl3`, `libcrypto3`.
- **No fix exists yet.** Alpine 3.25 and edge both still ship these versions, and the pinned `node:26.15.1-alpine3.25` digest is the newest.
- **The sandbox needs both:** `/bin/sh` for its start script, and OpenSSL for git, curl and PostgreSQL. The `web` image deletes busybox; the sandbox cannot.
- **Every pull request is blocked meanwhile,** including the evaluation fix (#93) and spike S1.

## Decision

1. **Ignore exactly these findings, in the sandbox image only,** through `.github/grype-sandbox.yaml`. Each rule names the CVE and the exact package name, version and type, so a newer package is scanned as usual.
2. **The exception ends on its own.** `scripts/scan-image.sh` applies it up to and including 2027-01-13; after that the sandbox is scanned with no exception. CI and the deploy pipeline both scan through that script.
3. **Every other image and every other finding** still fails the scan at high or critical.
4. **When Alpine ships fixed packages,** the image is rebuilt (`apk upgrade` already runs in the build) and this exception is removed in the same pull request.

## Why the risk is acceptable for 14 days

- The sandbox has no task role and no credentials (0034). Its only route out is the allow-list egress proxy (0041).
- It runs only one tester's own app, in its own Fargate task, and stops after 15 idle minutes.
- Only staging runs today. There are no customers and no production.

## Consequences

- A known High finding stays in the sandbox image for up to 14 days.
- If no fix ships by 2027-01-13, the scan fails again and the owner decides again.
