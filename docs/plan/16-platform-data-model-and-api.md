## Platform data model and API

The control plane keeps its state in one PostgreSQL database. Every table carries the workspace it belongs to, and row-level security enforces that boundary.

### Core tables

> **Amended 2026-12-21** ([0035](../decisions/0035-control-plane-ids-and-tables.md)): `invitations` is a core table (workspace, email, role, inviter, token hash, expiry, acceptance), and builder sessions are stored as `builder_sessions`, because `sessions` holds sign-in sessions (decision 0027).
>
> **Amended 2026-12-21** ([0036](../decisions/0036-workspace-access-api.md)): `workspaces` records who created it and the create request's idempotency key (`created_by`, `creation_key`), for the cap of three workspaces per person and safe retries.
>
> **Amended 2026-12-21** ([0037](../decisions/0037-platform-admins-and-tester-invitations.md)): `platform_audit_events` records platform admin actions (actor, action, subject, details), which belong to no workspace. The application may only insert.
>
> **Amended 2026-12-22** ([0043](../decisions/0043-builder-chat-checkpoints-and-undo.md)): `checkpoints` is a core table (session, commit, kind `change` or `undo`, plain-language summary, the checkpoint an undo undid), append-only for the application. `messages` records its author and a client idempotency key.

| Table | Holds | Key fields |
| --- | --- | --- |
| `workspaces` | A customer | name, tier, billing customer, status |
| `users` | A person | email, identity-provider subject |
| `memberships` | A user’s role in a workspace | workspace, user, role |
| `targets` | Where apps deploy | workspace, provider, account or subscription, region, hosting model, bootstrap status |
| `projects` | An app | workspace, target, slug, stack, repository, status |
| `sessions` | A builder session | project, sandbox handle, working branch, state, token usage |
| `messages` | Builder chat turns | session, author, content, cost |
| `change_requests` | A proposed change | project, pull request number, head commit, state, customer summary, technical summary |
| `gate_decisions` | A gate result | change request, commit, tier, reasons, scanner results, rules version, classifier version |
| `reviews` | A reviewer’s work on a change | change request, reviewer, state, comments |
| `signoffs` | An approval | review, commit, checklist, signature, time |
| `releases` | A deploy | project, commit, image, plan, state, start, finish, previous release |
| `resources` | What the provider created | project, capability, name, provider identifier, outputs |
| `domains` | Web and email domains | project, name, purpose, DNS records, status |
| `sms_senders` | SMS registrations | project, route, registration status, number |
| `reviewers` | Vetted engineers | user, skills, status, rate |
| `usage_events` | Metered usage | workspace, kind, quantity, cost, time |
| `audit_events` | The append-only record | workspace, actor, action, subject, details, time |

### Data rules

- Primary keys are prefixed, sortable identifiers, such as `chg_` and `rel_`.
- `audit_events`, `gate_decisions` and `signoffs` are insert-only. The application’s database role cannot update or delete them.
- Secrets and tokens are never stored in these tables. They live in the secret store and are referenced by name.
- Deleting a workspace is staged: disable, export, retain for a set period, then erase.

### Roles

| Role | Can |
| --- | --- |
| Owner (customer) | Do everything in the workspace, including billing and deleting projects |
| Editor (customer) | Build and publish changes |
| Viewer (customer) | See projects and history |
| Reviewer | See assigned changes and sign off |
| Platform admin | Operate the platform; every action is audited |

### API surface

| Area | Operations |
| --- | --- |
| Workspaces | create, read, update, list members, invite, remove |
| Targets | create, validate, bootstrap, read status |
| Projects | create from template, read, list, archive |
| Sessions | start, resume, send message, stream events, stop |
| Change requests | create from session, read, list, read gate decision, cancel |
| Reviews | list queue, claim, comment, request changes, sign off, reject, escalate |
| Releases | list, read, roll back |
| Domains | add, read records, check status, remove |
| Messaging | start SMS registration, read status |
| Billing | read usage, read invoices, change plan |
| Audit | query events for a workspace |

### Inbound webhooks

| From | Events | Handling |
| --- | --- | --- |
| GitHub | push, pull request, installation, repository | Verify the signature; start gate runs; keep repository records current |
| Stripe | subscription and invoice events | Verify the signature; update tier and status |
| Provider | deployment state, alarm, email bounce and complaint, sender reputation | Update releases; trigger rollback; update suppression lists; pause a sender |

Every webhook handler is idempotent, keyed on the event identifier.
