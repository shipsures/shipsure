# 0005. Generated-app stack menu and recommendation rubric

- Status: Accepted
- Date: 2026-12-18
- Deciders: brief (§2 "Stack choice for generated apps", §7)
- Plan sections affected: `04-technology-choices.md`, `05-app-manifest.md`, `07-generated-app-template.md`, `19-build-roadmap.md`, `21-open-decisions-and-risks.md` (private) (#2)

## Context

Plan: launch backend Open between Rust and TypeScript; frontend "React with Vite, built to static files" only; template has one `frontend/` React app and one `Dockerfile`. Brief: customers choose a stack per app from a menu, with an agent recommendation.

## Decision

Menu:

| Layer | Launch | Later |
| --- | --- | --- |
| Backend | Rust + Actix Web | TypeScript on Node.js (Phase 5), Python + FastAPI (after launch) |
| Frontend | Static React (`web.kind: static`) and Next.js with server rendering (`web.kind: server`) | — |
| Database | PostgreSQL | — |

- The recommendation follows the versioned rubric in `templates/stack-rubric.yaml`. Next.js when public pages must be found by search engines, shared as links or loaded fast by anonymous visitors. Static React for apps behind a login. Static React when undecided.
- At most three plain-language questions; one recommendation with a one-sentence reason, monthly cost difference and the alternative. Technical names are details, never the question.
- While the menu has one backend, the agent says so instead of offering a choice.
- The choice, reasons and rubric version go to the audit log; the manifest records `services.<name>.runtime` and `web.kind`.
- Changing stack on an existing app is a migration and always T2.
- An option joins the menu only when its template passes template, conformance, isolation and evaluation tests and has a reviewer checklist, with its own decision note.

Next.js frontend rules:

- Calls only the app's own backend API; never the database, a secret or a cloud service.
- Session handling comes from a pre-built, reviewed module.
- `middleware.*`, route handlers, server actions and `next.config.*` are protected paths (always T2).
- Runs as its own container; its higher cost is shown before the customer commits.

## Consequences

- Phase 1 builds three templates: `backend-rust-actix`, `frontend-react-static`, `frontend-nextjs`.
- Phase 2 deploys both frontend kinds (S3 + CloudFront; container on Fargate).
- Phase 3 gate suite seeds critical changes in Next.js server code.
- The template layout gains a second Dockerfile for `web.kind: server`, and the protected-path list grows.

## Alternatives considered

Single static frontend (plan). Rejected by the brief: storefronts and content sites need server rendering.
