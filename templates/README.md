# templates

Starting points for customer apps (docs/plan/07-generated-app-template.md, decisions 0005 and 0038). Each is built and tested by the `templates` job in CI.

| Template | Stack | Status |
| --- | --- | --- |
| `backend-rust-actix/` | Rust, Actix Web, SQLx, with the pre-built `auth` module. Holds the app repository's root files (`platform.yaml`, `AGENTS.md`, `.platform/`, `Dockerfile`) and `backend/` | M1.3 |
| `frontend-react-static/` | React built to static files (`web.kind: static`) | M1.3, second pull request |
| `frontend-nextjs/` | Next.js with server rendering (`web.kind: server`) | M1.3, second pull request |
| `stack-rubric.yaml` | Versioned rules for recommending a stack | M1.4 |

An app repository is the backend template's files with one frontend template in `frontend/`.
