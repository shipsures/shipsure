# 0018. Organisation-wide two-factor requirement off for now

- Status: Accepted (temporary)
- Date: 2026-12-18
- Deciders: owner

## Context

The `shipsures` GitHub organisation does not require two-factor authentication for members. The brief requires MFA for people who sign in (§5) and treats the repository, branch protection and `CODEOWNERS` as part of the security boundary.

## Decision

The owner keeps the organisation-wide requirement off for now.

## Consequences

- The organisation has one member (the owner), so the exposure is the owner's own GitHub account. Turning on two-factor on that account directly is strongly recommended and does not need the organisation setting.
- **Must be on before** anyone else joins the organisation and before the Phase 0 report. The Phase 0 report lists it as open until then.
