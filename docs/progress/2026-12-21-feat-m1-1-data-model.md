# M1.1: control-plane data model under row-level security

## Done

- **Migration 0004** adds `users`, `workspaces`, `memberships`, `invitations`, `projects`, `builder_sessions`, `messages`, `usage_events` and `audit_events`:
  - row-level security on all of them, reading the transaction-local `app.workspace_id` and `app.user_id`; with neither set, nothing matches;
  - composite foreign keys, so a session or message cannot point into another workspace;
  - the app role has INSERT and SELECT only on `audit_events`, `usage_events` and `messages`;
  - the database checks the id format;
  - two narrow SECURITY DEFINER lookups: the user for a subject, and the workspace of a live invitation.
- **`crates/domain`:** `ids.rs` (prefixed UUIDv7 ids in Crockford base32) and `role.rs` (owner, editor, viewer).
- **`crates/db/src/tenancy.rs`:**
  - `begin(scope)` sets the scope for one transaction;
  - functions to ensure a user, create and list workspaces, read a membership role, create and list projects, and record audit events;
  - creating a workspace or project writes an audit event.
- **Tests,** against real PostgreSQL as the app role:
  - `tests/tenancy.rs` (8 tests): no rows without a scope; no cross-workspace reads or writes; append-only tables; `row_security = off` refused; no cross-workspace foreign keys; the lookups; id checks. **Mutation check:** with RLS disabled on `projects`, 5 of the 8 fail.
  - `tests/postgres.rs`: the lookups work when migrations run as an RDS-like non-superuser; migration 0004 over the previous schema with data keeps the thin slice working.
- **Coverage** (local, `cargo llvm-cov -p shipsure-db -p shipsure-domain`, line coverage): `tenancy.rs` 99.4%, `ids.rs` 92.0%, `role.rs` 100%. All three are added to the 90% critical list.
- **Decision 0035 (Proposed):** the id format, prefixes `msg_`/`inv_`/`use_`, the `invitations` table and the `builder_sessions` name. Also updated: `AGENTS.md` §11, plan section 16, the decisions index (0034 Accepted), TM-008 and TM-018.

## Moved to M1.2

The check that fails when a route has no cross-tenant test needs workspace-scoped route permissions. Those arrive with the first workspace endpoints in M1.2.

## Next

M1.2: invite-only sign-in, workspace endpoints and per-route role checks. M1.3 (templates) can run alongside.
