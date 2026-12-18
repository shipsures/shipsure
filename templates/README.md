# templates

Starting points for customer apps (docs/plan/07-generated-app-template.md, decision 0005). They arrive in Phase 1.

| Template | Stack |
| --- | --- |
| `backend-rust-actix/` | Rust, Actix Web, SQLx, with the pre-built `auth` module |
| `frontend-react-static/` | React built to static files (`web.kind: static`) |
| `frontend-nextjs/` | Next.js with server rendering (`web.kind: server`) |
| `stack-rubric.yaml` | Versioned rules the agent uses to recommend a stack |
