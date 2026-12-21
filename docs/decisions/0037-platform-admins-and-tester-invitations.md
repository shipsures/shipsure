# 0037. Platform admins with an authenticator app invite testers (M1.2)

- Status: Proposed (accepted when the owner merges the pull request that adds this note)
- Date: 2026-12-21
- Deciders: owner
- Amends: `docs/plan/16-platform-data-model-and-api.md` (a `platform_audit_events` table); the runtime boundary and the API task role (IAM)

## Context

M1.2 needs three things:
- the owner invites testers through an admin-only endpoint (TM-047);
- platform admins must use MFA;
- every platform admin action is audited (plan section 16, "Platform admin").

The user pool has MFA set to optional, so testers are not forced to use an authenticator app. Cognito cannot require MFA for one group only. Its managed login also offers no way to set up an app while MFA is optional.

## Decision

1. **Who is an admin.** Platform admins are members of a Cognito group `admins` in the platform-base layer. Only the owner adds members, with `scripts/admin-mfa.sh` (`docs/runbooks/platform-admins.md`). Code never adds members.
2. **`Permission::Admin`.** On each admin request, the API asks Cognito whether the caller is in `admins` and has an authenticator app (TOTP) set up. It serves the request only if both are true.
   - With MFA optional in the pool and an app set up, Cognito asks for the code at every sign-in. No remembered devices are configured. So "has an app" means "signed in with the code".
   - An admin without an app gets 403.
   - If Cognito cannot answer, the request gets 503 (fail closed).
   - Every route under `/v1/admin/` must use this permission, and no other route may (a test walks the route table).
3. **`POST /v1/admin/testers`** creates the tester's account with their address marked verified. Cognito emails them a temporary password.
   - An address that already has an account gets no email and the answer `already_exists`.
   - Each call is recorded in `platform_audit_events`.
4. **`platform_audit_events`** (migration 0006) holds admin actions, which belong to no workspace. The application role may only insert. Row-level security is on with an insert-only policy, so a later grant would still read nothing.
5. **Setting up the app.** A second app client, `admin-setup`, is used only by the owner's script.
   - It has no OAuth or hosted pages and five-minute tokens.
   - The script signs in with the admin's password, registers the app, checks one code, makes the app the preferred factor and adds the admin to `admins`.
   - The API accepts only the web client's tokens, so a token from `admin-setup` cannot call it.
6. **IAM.** The API task role gets `cognito-idp:AdminGetUser`, `AdminListGroupsForUser` and `AdminCreateUser` on its own environment's pool. The runtime boundary allows the same three actions only on pools tagged with the environment.
   - The boundary is in the bootstrap layer, which `bootstrap-apply` applies on merge.
   - Until it is applied, admin routes answer 503. Nothing else changes.
7. **Testing:**
   - The API tests use an in-memory directory. They cover: admin without an app, app without admin, anonymous, success, an existing account, audit rows, the app role unable to read the audit log, bad input and an outage.
   - The staging browser test creates its two testers with `scripts/e2e-user.sh`, as an admin would. It also checks that the pool allows no self sign-up.
   - The admin page itself is not driven in the browser, because that would need a TOTP secret in CI.

## Consequences

- An admin's Cognito status is checked on every admin request: two Cognito calls of about 50 ms each, at admin volume only.
- Testers can sign in without MFA. Phase 4 (private beta) revisits MFA for customers.
- Cognito's default sender allows about 50 invitation emails a day. That is enough for testers. SES replaces it before the private beta.
