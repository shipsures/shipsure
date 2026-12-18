# 0006. Platform sign-in on Amazon Cognito

- Status: Accepted
- Date: 2026-12-18
- Deciders: brief (§2, §5)
- Plan sections affected: `04-technology-choices.md`, `21-open-decisions-and-risks.md` (private) (#5)

## Context

Plan: "A managed identity service" (Open). Brief: Cognito, OIDC authorization code flow with PKCE, sessions held server-side by the web app.

## Decision

- Cognito user pool per control-plane environment.
- The Next.js server performs the code flow with PKCE and keeps tokens server-side. The browser holds only a Secure, HttpOnly, SameSite session cookie.
- The API validates signature, issuer, audience, expiry and token use on every request.
- MFA is mandatory for platform admins and reviewers.

## Consequences

- No platform password handling is written by us.
- This is sign-in for the platform. Generated apps use their own `auth` module (plan §Generated app template); that is a separate system.

## Alternatives considered

Self-built (rejected by the plan); other managed providers (the brief chooses the AWS-native one).
