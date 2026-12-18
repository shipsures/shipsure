## App manifest

Each app repository holds one file, `platform.yaml`, that declares what the app needs from the cloud. The pipeline reads it and creates matching resources on whichever provider the project targets.

The manifest says what the app needs. It never says where the app runs. Provider, account or subscription, region and hosting model form the project’s deployment target, which lives in the control plane. The same repository can therefore deploy to AWS or Azure unchanged.

### Example

```yaml
version: 1
app: bookings

services:
  api:
    runtime: rust        # rust | node | python
    path: backend
    port: 8080
    size: small          # small | medium | large
    health: /healthz
    min_instances: 1

web:
  path: frontend
  kind: static           # static | server

database:
  engine: postgres
  size: small
  migrations: backend/migrations

storage:
  - name: uploads
    public: false

queues:
  - name: reminders

schedules:
  - name: nightly-report
    cron: "0 3 * * *"
    service: api
    path: /jobs/nightly-report

email:
  enabled: true
  from: hello@example.com

sms:
  enabled: false

secrets:
  - STRIPE_SECRET_KEY

env:
  LOG_LEVEL: info
```

### Who writes it

The agent edits the manifest in the same change as the code that needs it. A request for file uploads adds a `storage` entry and the upload code together. The customer never edits the file by hand.

### What the pipeline does with it

1. **Validates** it against the schema, the tier’s limits, and what the target provider and region support.
2. **Plans** the resource changes and estimates the change in monthly cost.
3. **Creates or updates** the resources through the provider adapter.
4. **Grants** the app’s runtime identity access to exactly those resources.
5. **Injects** connection details as environment variables.

### Injected environment variables

| Variable | Source |
| --- | --- |
| `PLATFORM_PROVIDER` | `aws`, `azure` or `local` |
| `PLATFORM_REGION` | The target’s region |
| `PLATFORM_ENV` | `preview` or `production` |
| `DATABASE_URL` | The `database` entry |
| `STORAGE_<NAME>` | Each `storage` entry |
| `QUEUE_<NAME>` | Each `queues` entry |
| `EMAIL_FROM` | The `email` entry |
| Each name under `secrets` | The secret store |

App code reads these through the platform SDK and never calls a cloud SDK directly.

### Capability catalog

| Capability | Manifest key | First available |
| --- | --- | --- |
| Backend service | `services` | Phase 2 |
| Frontend: static (`web.kind: static`) or Next.js server (`web.kind: server`) | `web` | Phase 2 |
| PostgreSQL database | `database` | Phase 2 |
| File storage | `storage` | Phase 2 |
| Secrets and settings | `secrets`, `env` | Phase 2 |
| Email | `email` | Phase 4 |
| Queues and background jobs | `queues` | Phase 5 |
| Scheduled jobs | `schedules` | Phase 5 |
| SMS | `sms` | Phase 5 |
| Cache | `cache` | After launch |
| AI model access | `ai` | After launch |
| Custom infrastructure | `custom` | After launch, top tier only |

The catalog is deliberately smaller than either cloud. Each entry needs an AWS implementation, an Azure implementation, SDK support in every stack, gate rules and a cost estimate. New entries are added when paying customers ask for them.

`custom` is the escape hatch: a path to infrastructure code in the repository, for needs the catalog does not cover. Every change under it goes to a human reviewer.

### Rules

- Names are lowercase slugs, unique within their list.
- `version` changes only with a published migration guide.
- Every manifest change is critical in the gate, because it changes infrastructure, cost or access.
- A capability that the target provider or region lacks fails validation with a plain-language message.
- Removing a `database` or `storage` entry never deletes data in the same release. Deletion is a separate, owner-approved action after a retention period.
