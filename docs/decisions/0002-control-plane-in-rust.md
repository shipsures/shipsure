# 0002. Control plane in Rust with Actix Web, not TypeScript

- Status: Accepted
- Date: 2026-12-18
- Deciders: brief (§2, §3)
- Plan sections affected: `04-technology-choices.md`, `06-cloud-provider-layer.md`, `21-open-decisions-and-risks.md` (private) (#3)

## Context

Plan: "TypeScript on Node.js for web, API and workers" (Recommended); open decision #3 recommends TypeScript. Brief: "Rust with Actix Web for every backend service"; Next.js for the web app.

## Decision

- `apps/api` and `apps/worker` are Rust (Actix Web, Tokio, SQLx).
- `apps/web` is Next.js (TypeScript). It talks to the platform only through `apps/api` via the generated client in `packages/api-client`.
- `apps/agent-runner` is TypeScript because the Claude Agent SDK is TypeScript; it runs only inside sandboxes, never in the control plane.
- The plan's TypeScript `Provider` interface becomes a Rust trait with the same methods ([0007](0007-repository-layout-and-provider-trait.md)).

## Consequences

- Two languages in the repo (Rust, TypeScript). The OpenAPI document is the seam, and a breaking change fails CI.
- GitHub, Stripe and AWS SDK use from Rust must be checked for maintained crates before adoption (official AWS SDK for Rust; GitHub and Stripe crates to be evaluated in the milestone that first needs them, with a decision note if no maintained crate exists).

## Alternatives considered

TypeScript everywhere (plan). Rejected by the brief: the owner reviews Rust with most confidence and the compiler removes classes of bugs before review.
