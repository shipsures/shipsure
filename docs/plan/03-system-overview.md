## System overview

A change travels one path: request, sandbox, change request, gate, optional human review, pipeline, production. Eleven components carry it.

*Diagram: Critical changes pass a human reviewer; the rest ship after automatic checks (change flow · 7 steps, 1 decision)*

Low-risk changes go straight from the gate to the pipeline. Critical changes wait for a sign-off bound to their commit.

### Components

| Component | Job | Runs in |
| --- | --- | --- |
| Web app | Builder, customer dashboard and reviewer portal | Control plane |
| API service | Sign-in, projects, change requests, billing | Control plane |
| Orchestrator | Runs jobs: agent sessions, gate runs, deploys, domain checks | Control plane |
| Agent runtime | The coding agent and the app’s development servers | Build sandbox |
| Git host | Repositories, branches, pull requests, branch protection | GitHub |
| Gate | Rules, scanners and the risk classifier | Control-plane workers; scanners run in a sandbox |
| Reviewer portal | Queue, review view, sign-off | Control plane |
| Deploy pipeline | Image build, infrastructure apply, migrations, release, rollback | Control-plane workers and the provider’s build service |
| Provider adapters | The AWS and Azure implementations of one interface | Library inside the control plane |
| App runtime | Customer apps in production | Workload account or subscription |
| Control-plane database and audit log | Platform state and the append-only record | Control plane |

### Life of a change

1. The customer writes a request in the builder.
2. The orchestrator starts or resumes a build sandbox with the app’s repository on a working branch.
3. The agent edits code and, where needed, the manifest. It runs tests and serves a live preview from the sandbox.
4. The customer accepts the result. The work is committed and opened as a change request against the main branch.
5. The gate runs rules, scanners and the classifier, and records a risk tier with its reasons.
6. A low-risk change is approved automatically. A critical change joins the reviewer queue, and the customer sees a plain-language status.
7. The reviewer signs off or requests changes. Requested changes go back to the agent and through the gate again.
8. The approved change merges. The pipeline builds an image tagged with the commit, applies the manifest through the provider adapter and runs migrations.
9. The release is health-gated. If checks fail, traffic stays on the previous version, and the customer and owner are notified.
10. Every step writes to the audit log.

### Change request states

`draft` → `proposed` → `checking` → `auto_approved` or `needs_review` → `in_review` → `approved` or `changes_requested` → `deploying` → `live`, `failed` or `rolled_back`.

A change in `changes_requested` returns to `draft`. A rejected change is closed and never deploys.
