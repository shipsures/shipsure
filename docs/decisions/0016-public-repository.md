# 0016. The platform repository is public

- Status: Accepted
- Date: 2026-12-18
- Deciders: owner
- Plan sections affected: none (brief §4 Delivery, §9 How you work)

## Context

`shipsures/shipsure` was created private in an organisation on GitHub's free plan. On that plan, protected branches and rulesets work only for public repositories; the API refused rulesets with "Upgrade to GitHub Pro or make this repository public". The brief needs both: a failing check must block the merge (Phase 0 gate), and `CODEOWNERS` must enforce the owner's review.

## Decision

- The repository is **public** "for now" (owner, 2026-12-18). Made public the same day while still empty; rulesets confirmed available afterwards.
- Revisit before the private beta (Phase 4): staying public, or moving to a paid plan, is a new decision note.

## Consequences

- **Nothing personal or secret is ever committed.** No email addresses, phone numbers, account ids, customer names, internal hostnames or credentials. Values like these live outside the repository:
  - `ALERT_EMAIL` and per-account root addresses: a GitHub Actions *variable* for CI, and a git-ignored `*.auto.tfvars` (or `.env.local`) for local OpenTofu runs.
  - AWS account ids: GitHub Actions variables and the git-ignored tfvars.
  - Credentials: Secrets Manager only (unchanged).
- gitleaks runs in pre-commit and CI from M0.2, with a custom rule for email addresses.
- Security does not rely on the code being hidden. The threat model treats the source, infra layout and gate rules as known to attackers.
- Public repositories get free GitHub Actions minutes on standard runners (*verify* current terms when CI is built).
- Fork pull requests must never get AWS access: OIDC trust policies name `shipsures/shipsure` and specific refs/environments only, and workflows triggered from forks get no secrets.
