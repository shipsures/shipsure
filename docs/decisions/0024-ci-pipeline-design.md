# 0024. CI pipeline design (M0.7)

- Status: Accepted (within the approved Phase 0 plan)
- Date: 2026-12-18
- Deciders: agent, under the approved M0.7 milestone; owner reviews the pull request
- Implements: brief §4 Delivery, §5 Supply chain and Verification; threats TM-003, TM-030, TM-031, TM-036, TM-044

## Decision

**Workflows** (`.github/workflows/`)

| Workflow | When | Jobs |
| --- | --- | --- |
| `ci` | Every pull request to main and every push to main | `rust` (fmt, Clippy `-D warnings`, tests, cloud-SDK boundary, cargo-deny, cargo-audit), `js` (Prettier, OSV scan of Cargo and npm lockfiles), `docs`, `secrets` (gitleaks over full history), `semgrep` (registry `p/default`, blocks on ERROR), `iac` (tofu fmt and validate, Checkov), `workflows` (zizmor), `bootstrap-plan` (read-only plan, summary comment) |
| `bootstrap-apply` | Push to main touching `infra/bootstrap` or `infra/modules`; manual | Plan and apply in the protected environment `aws-bootstrap` |
| `drift` | Daily 05:17 UTC; manual | Read-only plan with `-detailed-exitcode`; fails on drift |

**Supply chain**
- Every action is pinned to a full commit SHA (zizmor `unpinned-uses: hash-pin`; repository Actions policy requires SHA pins and allows only GitHub-owned actions, `jdx/mise-action` and `aws-actions/configure-aws-credentials`).
- Tool versions come from `mise.toml` and `mise.lock` (checksums). Semgrep and Checkov run from their official images **pinned by digest**.
- **Checkov, not Trivy, for infrastructure code.** Trivy's GitHub Action tags and releases were compromised in March 2026 (GHSA-69fq-xp46-6x23, CVE-2026-33634). The brief does not name an IaC scanner. Image scanning is decided with the first images (M0.8). Checkov skips are written next to the resource with a reason, so every accepted finding is reviewed.
- Checkov stopped publishing binaries after 3.4.5, so it runs from its image, not mise.
- Dependabot opens weekly grouped updates for Cargo, npm and GitHub Actions with a **7-day cooldown**. OpenTofu providers and the two image digests are bumped by hand.

**Secrets and the public repository** (decision 0016)
- AWS access only through OIDC roles from `infra/bootstrap` (TM-031). No AWS keys exist anywhere. The roles trust GitHub's **immutable subject** for this repository (`repo:shipsures@<owner-id>/shipsure@<repo-id>:…`), so a deleted and re-created repository with the same name cannot assume them. The first CI run failed until the trust used this format.
- Account ids, the alert email and role ARNs are not secret, but they must not appear in public logs. They are stored as **GitHub Actions secrets**, so GitHub masks them, and each job also masks every account id and email it reads. This does not conflict with "secrets only in Secrets Manager", which is about credentials; no credential is stored in GitHub.
- Plans are published only as a summary of resource addresses and actions (`scripts/plan-summary.py`), never values.
- Read-only plans (pull requests, drift) run with `-lock=false` and the plan role cannot write lock files; only the protected apply takes the state lock. Added after a cancelled run left a stale lock (2026-12-18).
- Jobs that touch AWS run only for same-repository pull requests (not forks, not Dependabot) and from main. The apply role is reachable only from the `aws-bootstrap` environment, limited to protected branches, with the owner as required reviewer.
- Fork pull requests need approval before any workflow runs. Workflow tokens are read-only by default, and Actions cannot approve pull requests.

**Merge gate**
- `protect-main` requires every `ci` job to pass. A skipped job (for example `bootstrap-plan` on a Dependabot pull request) counts as passing.

## Deferred, with the milestone that delivers it

| Item | Milestone |
| --- | --- |
| Coverage measurement and thresholds (≥80%, ≥90% critical areas) | M0.8, with the first real code |
| Container build, minimal non-root images, image scan, SBOM, signing, signature verification at deploy | M0.8, with the first images |
| OpenAPI breaking-change check | M0.8, with the first API |
| `verify-aws` in CI | After M0.8, when CI read roles cover it |
