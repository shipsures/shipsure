# Builder sandbox image

The `sandbox` target of the root `Dockerfile` (decision 0041): Node, pnpm,
the pinned Rust toolchain, PostgreSQL and git on Alpine, with the
templates' dependencies prebuilt so a session starts without downloading
them. One Fargate task per builder session, with no task role, in subnets
with no route out; it reaches GitHub and the package registries only
through the egress proxy.

- `start.sh`: clone the session's branch, start an empty database, build and
  start the backend, start the frontend's development server on the
  preview port (Vite 5173, Next.js 3000).
- `probe.sh`: the deploy's network check (`scripts/runtime-sandbox-check.sh`).

Runbook: `docs/runbooks/sandboxes.md`.
