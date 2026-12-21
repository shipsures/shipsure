# templates

Starting points for customer apps (docs/plan/07-generated-app-template.md, decisions 0005 and 0038). Each is built and tested by the `templates` job in CI.

| Template | Stack | Status |
| --- | --- | --- |
| `backend-rust-actix/` | Rust, Actix Web, SQLx, with the pre-built `auth` module. Holds the app repository's root files (`platform.yaml`, `AGENTS.md`, `.platform/`, `Dockerfile`) and `backend/` | M1.3 |
| `frontend-react-static/` | React built to static files with Vite (`web.kind: static`) | M1.3 |
| `frontend-nextjs/` | Next.js with server rendering (`web.kind: server`), its own `Dockerfile` and the session module | M1.3 |
| `stack-rubric.yaml` | Versioned rules for recommending a stack (decision 0039) | M1.4 |

An app repository is the backend template's files with one frontend template in `frontend/`.
