# 0027. Sign-in sessions are held by the API

- Status: Accepted (owner, 2026-12-18)
- Date: 2026-12-18
- Deciders: owner
- Amends: `docs/plan/04-technology-choices.md` ("Sessions are held server-side by the web app"); decision 0001 (Cognito OIDC code flow + PKCE, server-side sessions) is unchanged

## Context

The plan says sessions are held server-side by the web app. It also says a Next.js frontend calls only its own backend API and never reaches the database or a secret directly. A server-side session store in the web app would need one of those. Sign-in is held to ASVS Level 3 (`docs/BRIEF.md` §5).

Options the owner considered: sessions in the API (PostgreSQL); sessions in the web app (own table and database role); sessions in a DynamoDB table used by the web app.

## Decision

The **API** runs the sign-in and holds the sessions:

- `GET /v1/auth/login` starts the Cognito authorization code flow with PKCE (S256), a random `state` and `nonce`. The PKCE verifier, nonce and return path are stored server-side (table `login_attempts`, single use, 10 minutes); only a hash of `state` is stored.
- `GET /v1/auth/callback` consumes the attempt, exchanges the code at Cognito's token endpoint (app client secret from Secrets Manager, 5 s timeout), and validates the ID token: RS256 signature from the user pool's JWKS, issuer, audience, expiry, `token_use = id`, and the nonce.
- It then creates a session: 256 random bits, sent to the browser only as the cookie `__Host-shipsure_session` (`Secure`, `HttpOnly`, `SameSite=Lax`, `Path=/`). The database stores only the SHA-256 of the id, the user's `sub` and timestamps. **No Cognito token is stored**; the API does not need them after sign-in.
- Sessions end after 1 hour idle or 12 hours in total, or on `POST /v1/auth/logout` (row deleted, cookie cleared, Cognito session ended). A new id is issued at every sign-in (no session fixation).
- Requests authenticate with either the session cookie or a bearer access token (for non-browser clients). A cookie-authenticated request with an unsafe method must carry an `Origin` equal to the platform's public origin, or it is treated as anonymous (CSRF protection).
- Next.js renders pages and calls the API server-side, passing on only the session cookie. It holds no tokens, secrets or database access. The browser reaches `/v1/*` on the same origin (CloudFront routes it to the API).
- Calls to Cognito are plain OIDC over HTTPS (JWKS and token endpoint), not the AWS SDK, so the rule that only `crates/providers/aws` imports an AWS SDK still holds.

## Consequences

- All sign-in code is Rust in one service, under the API's tests and coverage threshold, and inside the `CODEOWNERS` critical paths.
- One database lookup per cookie-authenticated request (an indexed primary-key update). Acceptable at this scale; revisit with load tests.
- Expired rows are removed when new attempts and sessions are created; a scheduled purge comes with the worker's scheduled jobs.
- Threat model: TM-010 controls updated; CSRF and open-redirect checks added under TM-012.
