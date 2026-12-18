# Shipsure

Shipsure lets people with no coding experience build and run real web applications. An AI agent writes the code, and a named human engineer signs off on every safety-critical change before it goes live.

The project is in **Phase 0 (Foundations)**. See [`docs/phases/ROADMAP.md`](docs/phases/ROADMAP.md) for status and [`docs/plan/BUILD_PLAN.md`](docs/plan/BUILD_PLAN.md) for the plan.

## Local setup

One command, on macOS with [Homebrew](https://brew.sh):

```bash
brew install mise && mise run setup
```

`mise run setup` installs every pinned tool (Node, pnpm, OpenTofu, lefthook, gitleaks, cargo-deny, cargo-audit), the pinned Rust toolchain from `rust-toolchain.toml`, the JavaScript dependencies, and the git hooks.

| Command | What it does |
| --- | --- |
| `mise run dev` | Build the workspace (starts local services once they exist) |
| `mise run test` | Run all tests |
| `mise run lint` | Every check a pull request must pass: formatting, Clippy, cloud-SDK boundary, docs links, cargo-deny, cargo-audit, gitleaks |
| `mise run fmt` | Format Rust and JSON/YAML/TypeScript |

## Repository layout

| Path | Contents |
| --- | --- |
| `apps/` | Deployable services: `api`, `worker`, `web`, `agent-runner` |
| `crates/` | Rust libraries: domain, db, manifest, gate, providers, audit, telemetry |
| `packages/` | Generated API client, shared UI, platform SDK |
| `templates/` | Starting templates for customer apps and the stack rubric |
| `infra/` | OpenTofu: bootstrap, platform, reusable modules |
| `docs/` | Brief, plan, decisions, phases, threat model, runbooks |

## Working on this repository

Read [`AGENTS.md`](AGENTS.md) first. All changes go through pull requests, and every pull request needs the owner's approval. Never commit secrets or personal data: this repository is public ([decision 0016](docs/decisions/0016-public-repository.md)).

Security issues: see [`SECURITY.md`](SECURITY.md).
