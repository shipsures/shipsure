# 2026-12-21 · feat/m1-2-workspace-api (M1.2, first of two pull requests)

## Done

- **Route gate:**
  - `Permission::Workspace(role)` alongside `Public` and `Authenticated`;
  - every route also declares a rate limit;
  - same-path routes share one resource;
  - the gate looks up the caller's role for routes with `{workspace_id}`.

  Results: 401 for anonymous callers; one 403 for non-members, unknown workspaces and roles that are too low; 429 over the limit.
- **Endpoints** (OpenAPI updated):
  - `GET/POST /v1/workspaces`;
  - `GET /v1/workspaces/{id}`;
  - `GET …/members`;
  - `POST …/invitations`;
  - `PUT/DELETE …/members/{user_id}`;
  - `POST /v1/invitations/accept`.
- **Migration 0005** (expand only):
  - `workspaces.created_by` and `creation_key`;
  - one open invitation per address;
  - `app_created_workspaces()`.
- **Sign-in:**
  - the `email` scope is requested (app client updated in `identity.tf`);
  - a user row is created only for a verified address.
- **Decision 0036** (Proposed) covers:
  - route roles;
  - invitations bound to their address;
  - a cap of 3 workspaces;
  - per-task rate limits;
  - idempotent create;
  - M1.2 delivered in two pull requests.
- Decision 0035 marked Accepted (PR #57).
- **Threat statuses:** TM-008, 009, 013, 047 and 050 updated.

## Tests

- **`apps/api/tests/workspaces.rs`** (9 tests), with the API connected as the application role:
  - a cross-tenant check over every workspace route in the route table;
  - a role check over every workspace route;
  - invitations bound to their address and expiring;
  - the last owner stays;
  - the cap and idempotency;
  - pagination;
  - 400 problems for bad input;
  - rate limits.
- **`only_a_verified_address_creates_a_user`** in `signin.rs`.
- **Mutation checks, both caught:**
  - letting any signed-in caller through fails the role test;
  - treating every caller as owner fails both the cross-tenant and the role tests.

## Next (second M1.2 pull request)

- Admin-only tester invitations: a Cognito admin call through `crates/providers/aws`, with an IAM scope for the API task role.
- MFA for platform admins.
- Swedish and English web pages.
- Playwright run against staging.

## Notes

- The local Docker disk filled up again mid-run (containerd I/O errors), so the full workspace test run was repeated after `colima delete -f && colima start`.
- Test databases from a failed run stay up. Remove them with `docker ps -q --filter ancestor=<postgres image> | xargs docker rm -f`.
