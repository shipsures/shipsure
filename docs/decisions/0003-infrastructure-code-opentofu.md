# 0003. Infrastructure code in OpenTofu, not Pulumi

- Status: Accepted
- Date: 2026-12-18
- Deciders: brief (§2)
- Plan sections affected: `04-technology-choices.md`, `06-cloud-provider-layer.md` (Infrastructure code), `21-open-decisions-and-risks.md` (private) (#4)

## Context

Plan: "Pulumi with TypeScript, run from the control plane" (Open), alternative AWS CDK plus Bicep. Brief: OpenTofu modules, state in S3 with locking and encryption, one state per environment and one per customer app.

## Decision

- All infrastructure is OpenTofu under `infra/` (`bootstrap/`, `platform/`, `modules/`).
- The per-app stack is a reusable module in `infra/modules/`. The worker runs `tofu plan`/`apply` for a customer app from inside `crates/providers/aws`, with short-lived credentials, against that app's own state.
- The plan stored at gate time is the plan applied at deploy time (plan §Infrastructure code); the saved plan file is the artifact compared.
- OpenTofu has an `azurerm` provider, so Phase 6 can reuse the same tool; this is confirmed when Phase 6 is planned.

## Consequences

- Running `tofu` from a Rust worker means shelling out to a pinned binary in the worker image. Spike 3 in Phase 0 tests exactly this.
- No Pulumi or CDK anywhere.

## Alternatives considered

Pulumi (plan's recommendation), AWS CDK + Bicep, CDKTF (archived Dec 2025 per the plan).
