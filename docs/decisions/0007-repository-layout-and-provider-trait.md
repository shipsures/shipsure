# 0007. Repository layout and the `Provider` trait

- Status: Accepted
- Date: 2026-12-18
- Deciders: brief (§3)
- Plan sections affected: `00-how-to-use-this-document.md` (rule 6), `06-cloud-provider-layer.md`, `19-build-roadmap.md` (Phase 0)

## Context

Plan Phase 0: `apps/web`, `apps/api`, `apps/worker`, `packages/providers`, `packages/gate`, `packages/manifest`, `packages/sdk-*`, `templates/`. Plan rule 6: provider code in `providers/aws`, `providers/azure`. Brief §3 gives a Rust-first layout.

## Decision

The brief's layout is authoritative:

```text
apps/      api/ worker/ web/ agent-runner/
crates/    domain/ db/ manifest/ gate/ providers/{aws,azure} audit/ telemetry/
packages/  api-client/ ui/ sdk-rust/
templates/ backend-rust-actix/ frontend-react-static/ frontend-nextjs/ stack-rubric.yaml
infra/     bootstrap/ platform/ modules/
docs/      plan/ decisions/ threat-model/ runbooks/ phases/
```

- The plan's `Provider` interface becomes a Rust trait in `crates/providers` with the same methods.
- All AWS calls live in `crates/providers/aws`. No other crate may import an AWS SDK; CI enforces this with a dependency check.
- `crates/domain` has no I/O.
- `crates/providers/azure` is created only in Phase 6.

## Consequences

The rule "no cloud SDK outside the provider folder" is checkable mechanically (`cargo tree`/`cargo deny` bans per crate).

## Alternatives considered

Plan's `packages/*` layout; it assumed a TypeScript control plane.
