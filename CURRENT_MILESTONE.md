# Current milestone

- Phase: **0 — Foundations** (plan: `docs/phases/phase-0-plan.md`, approved 2026-12-18; amended by decisions 0029 and 0030)
- Milestone: **M0.8 — CD to dev and staging + thin slice**: first complete staging run passed; two acceptance items open (below)
- Last updated: 2026-12-19

## Where things stand

- **AWS:** one account on the Free plan, no organisation of our own ([0029](docs/decisions/0029-demo-build-one-free-account.md)). The account may create resources in `eu-north-1` only, because AWS's own organisation forbids anything else ([0030](docs/decisions/0030-account-limited-to-eu-north-1.md)). The old organisation was closed on 2026-12-19, because creating it had cancelled the credits.
- **M0.5 redone and applied (2026-12-19):** state in S3 (KMS, lock file), account trail into the log bucket, 9 AWS Config rules, alarms on the trail's log group, a USD 15 budget with a brake, CI roles with the CI boundary, `shipsure-readonly`, and the dev and staging VPCs. `tofu plan`: no changes. Details: `docs/progress/2026-12-19-infra-one-account.md`.
- **CI and secrets:** GitHub secrets point at the new account. `AWS_ACCOUNT_READY=true`. `drift` and `reaper` are re-enabled. `bootstrap-apply` and `platform-base` apply from CI after merges.
- **Staging run 6 (50539319460) passed every step:**
  - signatures verified, apply (CloudFront works on the Free plan), migration, stable services;
  - smoke test, queue round trip;
  - Playwright sign-in and sign-out with no token readable by page scripts;
  - rollback drill with a smoke test afterwards.

  Runs 4 and 5 failed at sign-out (fixed in #34 and #35).
- `mise run verify-aws`: 13 pass. Open: root MFA (FAIL), the alert subscription (WAIT; confirmation email re-sent 2026-12-19), and Config rules not yet evaluated (the RDS rules evaluate only while a database exists).
- `mise run verify-deploy-roles`: 64 of 64 cases as expected.

## Next

1. **M0.8, open acceptance items:**
   - "A merge to main reaches staging with no manual step": `deploy.yml` is started by hand today. Add a trigger on merges to `main`, coalesced so that at most one staging run waits (decision 0029).
   - "A restore from an RDS backup has been run once in dev": not done yet. Write a runbook and run it in dev.
2. **M0.9:** observability baseline (traces, metrics, JSON logs, alarms with runbooks, a dashboard; a forced error reaches the owner).
3. **M0.6 spikes:** S1 waits for the owner's token budget (Q10). S2 (AgentCore in `eu-north-1`) and S3 (worker apply/destroy in a throwaway VPC) can run in this account.
4. **M0.10:** Phase 0 report, then wait for "Phase 0 approved".

## Owner items

- [ ] Turn on root MFA (sign in as root → Security credentials → Assign MFA device). AWS still reports `AccountMFAEnabled: 0`, so MFA on the Builder ID alone does not count.
- [ ] Confirm the alert subscription email (re-sent 2026-12-19; check spam).
- [ ] Record the Free plan sign-up date (2026-12-19) and credit balance in `private/aws-accounts.md`. Checkpoint: upgrade or close around **2027-05-19** (decision 0029).
- [ ] Token budget for spikes and the eval suite (Q10), needed before S1.
- [ ] Trademark check and buying `shipsure.se`.

## Notes for the next session

- **Sign in:** `mise exec -- aws login --profile shipsure-demo --region eu-north-1` (the CLI in `/usr/local/bin` is too old). Inside the repository mise sets `AWS_PROFILE=shipsure-readonly` (sessions last 1 hour, because of role chaining). Writes need `mise exec -- env AWS_PROFILE=shipsure-demo …`.
- Account ids live in `private/aws-accounts.md` and the git-ignored `*.tfvars` and `backend*.hcl` files, never in the repository.
- The owner's machine has AWS profiles for **another project** (`default`, `sven`, `montego-new`). Leave them alone. The old `shipsure-*-ro`/`-admin` SSO profiles point at closed accounts.
- **Deploys:** `gh workflow run deploy -f environment=staging -f keep_hours=N`. About 25 minutes to a result, and about 13 more to tear down. `keep_hours` keeps a healthy environment (about USD 0.21 an hour) until the reaper removes it.
- **Pull requests** are opened as `shipsures-agent[bot]` (`AGENTS.md` §10). The App cannot read or set Actions secrets and variables, or start workflows; those use the owner's `gh` login. Approving and merging is the owner's step.
- Commit with `mise exec -- git …`, so the pre-commit hook finds gitleaks. gitleaks' email rule matches `user:pw@host`-style strings in tests.
- Disk: if builds fail with "No space left on device", run `cargo clean`, `docker image prune -f` and `docker volume prune -af`.
- `scripts/aws-price-lookup.py` refreshes any price from the official AWS Price List. Run `scripts/check-docs.sh` before ending a session.

## Earlier (Phase 0 history, short)

- M0.1–M0.3 (2026-12-18): decisions 0001–0017, the plan, the scaffold, threat model v0.
- M0.4 and M0.5 (2026-12-18): first done as an organisation with 5 accounts; closed 2026-12-19 and redone in one account (0029, 0030).
- M0.7 (2026-12-18): CI with 8 required checks, Checkov, zizmor, Dependabot; gate proof (#11).
- M0.8 code (2026-12-18/19): API with Cognito sign-in held by the API (0027), worker with outbox and SQS, web app, images (distroless, SBOM, grype, cosign signing, 0028), base and runtime layers (0025), deploy pipeline with checks and rollback drill.
