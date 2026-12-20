# Current milestone

- Phase: **0 — Foundations** (plan: `docs/phases/phase-0-plan.md`, approved 2026-12-18; amended by decisions 0029–0032)
- Milestone: **M0.10 — Phase report**: drafted ([phase-0-report.md](docs/phases/phase-0-report.md)). **One item open: root MFA (owner).** Then the owner reviews and, if satisfied, writes "Phase 0 approved" in the report.
- Last updated: 2026-12-20

## Where things stand

- **M0.1–M0.9 done.** M0.6: S2 and S3 run (`docs/phases/phase-0-spikes.md`); S1 deferred until the owner sets a token budget (decision 0032).
- **Gate (report "Gate statements"):**
  - PRs blocked on failure, merge → staging without a manual step, automatic rollback, no long-lived keys, spike findings, decisions: **proven**.
  - Security checks: everything passes **except root MFA**.
- **Account:** one Free plan account, `eu-north-1` only (decisions 0029, 0030).
  - `mise run verify-aws`: 16 pass; 1 fail (root MFA); 1 wait (the root-MFA Config rule).
  - `mise run verify-deploy-roles`: 64 of 64.
- **Pipeline:** every merge that changes what runs deploys staging (coalesced). The run:
  - builds, scans and signs images (the OpenTelemetry collector too);
  - validates every IAM policy with Access Analyzer;
  - migrates; smoke-tests; runs the queue round trip, Playwright sign-in and sign-out, the load-balancer check and the rollback drill;
  - destroys.
- **CI:** coverage enforced (Rust 85.5% overall, 93.8% critical; web 98.7%); a pull request's OIDC token is refused by the deploy and apply roles; gitleaks self-test; Checkov, Semgrep, OSV, cargo-deny, cargo-audit, zizmor, grype.
- **Observability (decision 0031):** traces and metrics from `api`, `worker` and `web` through our own collector; 13 alarms per environment with runbooks, emailing `shipsure-ops-alerts`; dashboards. Alarm drill and restore drill both proven.

## Next

1. **Owner:** turn on root MFA (sign in as root → Security credentials → Assign MFA device). Then `mise run verify-aws` shows no FAIL, and the Config rule turns compliant within a day.
2. **Owner:** review `docs/phases/phase-0-report.md`; write "Phase 0 approved" there if satisfied (the agent never writes it).
3. **Phase 1** (after approval). Before code:
   - update the threat model;
   - write `docs/phases/phase-1-plan.md`, which the owner approves;
   - first items: S1 once Q10 is answered, the alert-rule proofs (decision 0032), AgentCore in `VPC` mode for sandboxes (spike S2).

## Owner items

- [ ] Root MFA.
- [ ] Token budget for S1 and the eval suite (Q10).
- [ ] Trademark check and buying `shipsure.se`.
- [ ] Record the Free plan sign-up date (2026-12-19) and credit balance in `private/aws-accounts.md`. Upgrade-or-close checkpoint around **2027-05-19** (decision 0029).
- [ ] Build machine disk: nearly full at times. `colima delete -f && colima start` frees Docker's disk.

## Notes for the next session

- **Sign in:** `mise exec -- aws login --profile shipsure-demo --region eu-north-1`. Inside the repository mise sets `AWS_PROFILE=shipsure-readonly` (1-hour sessions). Writes need `mise exec -- env AWS_PROFILE=shipsure-demo …`.
- Account ids live in `private/aws-accounts.md` and the git-ignored `*.tfvars`/`backend*.hcl` files, never in the repository. The other project's AWS profiles (`default`, `sven`, `montego-new`) are not ours.
- **Pull requests:**
  - opened as `shipsures-agent[bot]` (`AGENTS.md` §10);
  - the App cannot read or set Actions secrets and variables, or start workflows: those use the owner's `gh` login;
  - approving and merging is the owner's step. Repository auto-merge is off.
- Commit with `mise exec -- git …` (the pre-commit hook needs mise's gitleaks). gitleaks also flags email-like and key-like strings in tests and scripts: build them from parts.
- **Workflows:** every job-level `defaults.run` must repeat `shell: bash` (pipefail; #47). Without it, `script | tee` hides failures.
- **Deploys:** `gh workflow run deploy -f environment=staging -f keep_hours=N`; drills: `restore-drill`, `alarm-drill` (dev, `keep_hours` ≥ 1 first). The Free plan allows two RDS instances, so the restore drill needs the other environment down.
- **New IAM policies:** run `tofu show -json <plan> | python3 -I scripts/validate-iam-policies.py`. Tag-isolation action lists come from `scripts/tag-checkable-actions.py`, not by hand.
- Local Docker broke once when the disk filled up. CI builds every image, so local Docker is optional.
