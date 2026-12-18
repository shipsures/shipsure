## Generated app template

> **Amended 2026-12-18** per [0005](../decisions/0005-generated-app-stack-menu.md): the frontend is static React or Next.js (`web.kind`), a Next.js frontend adds its own image and protected server paths, and the launch backend is Rust with Actix Web.

Every app starts from one template per stack, with the same folders, the same pre-built modules and the same rules for the agent. A reviewer who knows one app knows them all.

### Repository layout

```text
platform.yaml            manifest
AGENTS.md                rules for the coding agent
README.md                how to run and deploy without the platform
Dockerfile               backend image
frontend/                static React app, or Next.js app (web.kind: server)
  Dockerfile             Next.js image, only when web.kind is server, protected
backend/
  src/
    modules/             pre-built, protected
      auth/
      payments/
      email/
      sms/
      uploads/
      audit/
    features/            code the agent writes
    platform/            platform SDK glue
  migrations/            database migrations, protected
  tests/
.platform/               protected-path list and gate hints, protected
```

### Protected paths

Changes under these paths are always critical in the gate: `backend/src/modules/`, `backend/migrations/`, `platform.yaml`, `Dockerfile`, `.platform/` and `AGENTS.md`.

When `web.kind` is `server` (Next.js), these are also always critical: `frontend/Dockerfile`, `frontend/next.config.*`, `frontend/middleware.*`, every route handler (`route.*`), every server action, and the pre-built session module. A Next.js frontend calls only the app's own backend API and never reaches the database, a secret or a cloud service directly.

The agent may propose changes there. It cannot ship them without a human sign-off.

### Pre-built modules

| Module | What it provides | Why it is pre-built |
| --- | --- | --- |
| `auth` | Sign-up with verified email, sign-in, sessions, password reset, roles and permission checks | A login bug exposes every user |
| `payments` | Stripe Checkout, subscription status, webhook handling with signature checks | Money and fraud |
| `email` | Templated sending, unsubscribe links, bounce and complaint handling | Spam law and sender reputation |
| `sms` | Opt-in records, sending, STOP and HELP handling | Consent law and carrier rules |
| `uploads` | Signed upload and download links, size and type limits | Malicious files and data leaks |
| `audit` | An in-app record of who changed what | Customers need their own trail |

The platform versions and releases the modules. An app takes a module upgrade through a normal change request.

### Platform SDK

A small library per stack gives app code one cloud-neutral interface:

| Interface | Operations |
| --- | --- |
| `storage(name)` | put, get, delete, signed URL |
| `queue(name)` | send, receive, acknowledge |
| `email` | send from a template |
| `sms` | send to an opted-in number |
| `secrets` | read a named secret |

Each interface has three back ends: `aws`, `azure` and `local`. The `local` back end uses the file system and an in-memory queue, so an app runs in a build sandbox or on a laptop with no cloud account.

The SDK and modules are published as open packages. A customer who leaves keeps a working app.

### Conventions every stack follows

- A `/healthz` endpoint that succeeds only when the service can reach its database.
- Structured JSON logs to standard output, with a request ID on every line.
- All configuration from environment variables.
- Schema changes through migrations only. Migrations move forward and stay compatible with the previous release.
- Every feature under `features/` ships with tests.
- No cloud SDK imports outside the platform SDK.
- No secrets, keys or personal data in logs.

### AGENTS.md

The file tells the coding agent, in this order:

1. Where it may write freely, and which paths are protected.
2. To use the pre-built modules for login, payments, email, SMS and uploads, and never to re-implement them.
3. To change the manifest when a feature needs a new capability.
4. To write a migration for every schema change, following the compatibility rule.
5. To run the tests before proposing a change.
6. To write a plain-language summary for the customer and a technical summary for the reviewer.

### Stack variants

| Stack | Web framework | Database access | Status |
| --- | --- | --- | --- |
| Rust | Actix Web | SQLx | Launch |
| TypeScript | Fastify (confirm by decision note in Phase 5) | A typed query builder | Phase 5 |
| Python | FastAPI | SQLAlchemy | Later |
