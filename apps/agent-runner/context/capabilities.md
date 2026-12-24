# What an app may ask the cloud for (the capability catalog)

An app says what it needs in `platform.yaml` (a protected file: a reviewer
approves every change to it). It never names a cloud. The catalog, from
the platform's plan (section 5):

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

Use only what the catalog holds. Reach storage, queues, email, SMS and
secrets through the platform SDK (`crate::platform` in the backend), never
a cloud SDK. If a request needs something the catalog does not hold, or a
change to `platform.yaml`, tell the customer in plain words instead of
working around it.
