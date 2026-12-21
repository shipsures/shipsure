# 0036. Workspace access: route roles, invitations, limits and idempotency (M1.2)

- Status: Proposed (accepted when the owner merges the pull request that adds this note)
- Date: 2026-12-21
- Deciders: owner
- Amends: `docs/plan/16-platform-data-model-and-api.md` (two `workspaces` columns), `docs/phases/phase-1-plan.md` M1.2 (split into two pull requests)

## Context

M1.2 adds sign-in to a workspace: workspaces, members, invitations and roles, with per-route authorisation and rate limits (TM-009, TM-013, TM-047, TM-050). Several choices are not settled by the plan or earlier decisions.

## Decision

1. **Route permissions.** `Permission` gains `Workspace(role)`. A route with it must have a `{workspace_id}` path segment, and every route with that segment must have it (a test walks the route table). The gate looks up the caller's role in that workspace and passes the request only if the role includes the required one.
   - Anonymous callers get 401.
   - Signed-in callers who are not members, whose role is too low, or who name a workspace that does not exist all get the same 403. The answer does not reveal whether the workspace exists.
   - Roles: viewers read; owners invite, change roles and remove members. No M1.2 route needs editor; editor routes start with projects and sessions.
2. **Workspace rights need a user record, and a user record needs a verified address.** A user row is created at browser sign-in only when the ID token carries `email` with `email_verified: true`. This needs the `email` scope added to the sign-in request and the app client. Self sign-up is already off (`allow_admin_create_user_only`). A signed-in person without a user row gets 403 on every workspace route and cannot create workspaces (TM-047).
3. **Each person may create at most three workspaces.** `workspaces.created_by` records who created each one. Creates are serialised per person with an advisory lock, so the cap holds under concurrent requests.
4. **Invitations go to an email address and are bound to it.**
   - The token (256 random bits) is returned once to the inviting owner, who shares the link. Only its SHA-256 hash is stored.
   - Accepting requires the caller's verified address to match the invitation, so a forwarded link is useless to anyone else.
   - An invitation works for 7 days.
   - Inviting the same address again replaces the open invitation, which makes retries safe.
   - Email delivery (SES) is added later. Until then, testers share the link by hand.
5. **The last owner cannot be demoted or removed.** The check locks the workspace's owner rows, so two owners demoting each other at the same time cannot leave the workspace with none.
6. **Idempotency.** `POST /v1/workspaces` accepts an `Idempotency-Key` header: a repeat with the same key from the same person returns the first workspace with 200, not a second one with 201. The key is stored on the workspace row (`workspaces.creation_key`) rather than in a generic idempotency table, because this is the only M1.2 create without a natural key. The other mutating routes are idempotent by design:
   - `PUT` sets a role;
   - `DELETE` removes a member;
   - repeating an invitation replaces the open one;
   - accepting twice keeps the membership.

   A generic idempotency store waits until a route needs one.
7. **Per-route rate limits.** Every route in the table declares a limit, so a route cannot be registered without one.
   - Signed-in callers are counted per person and route, in one-minute windows.
   - Anonymous requests share one count per route, set above the WAF's per-address limit (decision 0030). One address therefore cannot exhaust a route for everyone.
   - Counts are kept in memory in each API task. With N tasks, a caller can make up to N times the limit. The WAF remains the global per-address limit.
   - A request over the limit gets a 429 problem.
8. **Lists paginate** with `after` (the last id seen) and `limit` (1 to 100, default 50). The response's `next` holds the cursor for the next page.
9. **M1.2 is delivered in two pull requests.**
   - The first holds the API, schema and tests (this note).
   - The second holds:
     - the admin-only endpoint for inviting testers (a Cognito admin call through `crates/providers/aws`);
     - MFA for platform admins;
     - the Swedish and English web pages;
     - the Playwright run against staging.

   The milestone is complete only when both have merged.

## Consequences

- `docs/plan/16-…`: `workspaces` gains `created_by` and `creation_key` (migration 0005, expand only). No new core table.
- Problem types gain 409 (Conflict) and 429 (Too Many Requests). Malformed JSON and query strings now return a 400 problem instead of plain text.
- A same-path route with another method now gets 405 before authentication rather than 401. This reveals only which methods a path supports.
- Per-task counting is weaker than a shared store. Revisit before the private beta (Phase 4), when traffic and task counts grow.
