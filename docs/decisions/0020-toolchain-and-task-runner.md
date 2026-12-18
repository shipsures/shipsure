# 0020. Tool pinning, task runner and git hooks

- Status: Accepted (within the approved Phase 0 plan; owner may revisit)
- Date: 2026-12-18
- Deciders: agent, under the approved M0.2 milestone
- Plan sections affected: none

## Context

The brief asks for toolchain pins, formatters, linters, pre-commit hooks and a task runner with `dev`, `test` and `lint` commands, with one-command local setup, exact pins and committed lockfiles.

## Decision

| Need | Choice | Version (checked 2026-12-18 at the official source) |
| --- | --- | --- |
| Rust toolchain | `rust-toolchain.toml` (rustup) | 1.100.1 |
| Other tools and tasks | **mise** (`mise.toml`, `mise.lock` with per-platform checksums) | mise 2026.12.11 |
| Node | via mise | 26.15.1 (LTS "Lithium") |
| pnpm | via mise, and `packageManager` in `package.json` | 12.30.1 |
| OpenTofu | via mise | 1.13.12 |
| Git hooks | **lefthook** | 2.3.3 |
| Secret scanning | gitleaks (named in the brief) | 8.30.1 |
| Rust supply chain | cargo-deny, cargo-audit | 0.22.3, 0.23.0 |
| Formatting | rustfmt; Prettier for JSON/YAML/TS (Markdown excluded to avoid table churn) | Prettier 3.10.3 |

mise installs most tools as prebuilt release binaries through its aqua backend, verified against checksums recorded in `mise.lock`.

Extra checks added:
- `scripts/check-cloud-sdk.py`: fails if any crate other than `shipsure-providers-aws` (or, in Phase 6, `shipsure-providers-azure`) declares a cloud SDK dependency (decision 0007).
- `.gitleaks.toml`: the default rules plus an email-address rule (decision 0016).
- Workspace Clippy lints deny `unwrap`, `expect`, `panic`, `todo`, `unimplemented`, `dbg!` and printing outside tests; `unsafe_code` is forbidden.
- `deny.toml`: permissive licence allow list, wildcard versions denied, unknown registries and git sources denied.

## Consequences

- Setup on macOS: `brew install mise && mise run setup`.
- `apps/api`, `apps/worker`, `apps/web` and `apps/agent-runner` join the workspaces when they get real code (M0.8, Phase 1), so no stub is merged. The library crates exist now with only their boundary documented.

## Note (2026-12-18)

Scanners added in M0.7 are recorded in [0024](0024-ci-pipeline-design.md): osv-scanner and zizmor via mise; Semgrep and Checkov from digest-pinned images in CI.

## Watch: gitleaks maintenance

As of 2026-12-18 gitleaks' last release is v8.30.1 (2026-03-21); since then the repository shows only automated dependency updates and has about 600 open issues. The brief names gitleaks, so it stays. If it is still quiet when CI is built (M0.7), the owner decides whether to add or switch to another secret scanner, by a new decision note.
