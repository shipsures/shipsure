# Plan change: the demo build moves to one AWS account on the Free plan

**What happened**
- On 2026-12-19 the owner closed the AWS organisation's management account, because creating the organisation had cancelled the account's Free Tier credits.
- The third staging run (50509111807) was applying when the credentials stopped working: "InvalidClientTokenId" while it waited for RDS and the CloudFront VPC origin. Its destroy job reported success, but against closed accounts nothing can be verified.
- The scheduled `reaper` run failed with "No state file was found", because the state bucket went with the management account.

**Done in this pull request**
- Decision [0029](../decisions/0029-demo-build-one-free-account.md) (Proposed; Accepted on merge):
  - one account on the Free plan, no organisation of our own;
  - dev and staging separated by IAM and network, not by accounts;
  - people sign in with a Builder ID with MFA to the AWS-managed `AccountFullAccessRole`, and use `aws login` on the command line; no IAM users;
  - permissions boundaries instead of SCPs;
  - CloudTrail alerts, AWS Config rules, Checkov and Access Analyzer policy validation instead of GuardDuty, Security Hub and Access Analyzer;
  - a budget of USD 15 a month;
  - two owner checkpoints: upgrade or close around month 5, and back to an organisation before Phase 2.
- The facts on the Free plan come from AWS's own pages, read 2026-12-19 (listed in the note).
- Notes 0021, 0022 and 0023 are marked superseded and 0008 suspended. 0013 and 0025 are marked amended. The index and the owner-decision table have been updated (rows 22–24 added).
- Updated: the `AGENTS.md` facts and security rules; the Phase 0 plan (M0.4 and M0.5 rewritten, M0.6 S3, M0.8, the gate, threats, stop points); the roadmap (Phase 0 and the Phase 2 precondition); a Free plan section in `phase-0-cost.md` (about USD 13–15 a month); threat rows TM-005, 019, 032, 034, 035 and 044; requirement rows S4, AA1–3, D1 and D2.
- `docs/runbooks/aws-bootstrap.md` rewritten for one Free plan account.
- CI: `bootstrap-plan` and `platform-plan` (in `ci`), `drift` and `reaper` run only when the repository variable `AWS_ACCOUNT_READY` is `true`. Until then they are skipped, which counts as passing for required checks. Without this change, no pull request could merge while there is no account.
- `reaper` and `drift` were also disabled in GitHub (`gh workflow disable`) to stop the failures straight away. Re-enable both once the new account is bootstrapped.

**Verified**
- zizmor: no findings. `scripts/check-docs.sh` and `mise run lint`: see the pull request checks.

**New account (2026-12-19)**
- The owner signed up through "Sign up for AWS (new)" with a Builder ID. The Free plan is active: USD 100 in credits, 183 days.
- Checked read-only through `aws login` (profile `shipsure-demo`):
  - the account is a member of an organisation that AWS runs (we cannot list its accounts or policies);
  - the caller is `AccountFullAccessRole` (AdministratorAccess);
  - root MFA shows 0;
  - IAM users: `shipsure-owner` (no keys, no console sign-in possible in this flow), left over from the first runbook draft;
  - roles: `shipsure-bootstrap` (AdministratorAccess, MFA required), also left over.
- Decision 0029 and the runbook were changed to use the AWS-managed sign-in instead of an IAM user.

**Not done (next)**
1. Owner: confirm the old member accounts (`log-archive`, `security`, `cp-dev`, `cp-staging`) are closed too. If `cp-staging` is still open, the half-built staging from run 3 may still be running: RDS, ALB, CloudFront and VPC endpoints, about USD 5 a day.
2. Owner: ~~sign up~~ (done); turn on MFA for the Builder ID; record the sign-up date in `private/aws-accounts.md`. With the owner's OK, delete the leftover `shipsure-owner` user, its policy and the `shipsure-bootstrap` role.
3. M0.5 again, in its own pull request:
   - `infra/bootstrap` for one account;
   - the provider wiring in `platform/base` and `platform/runtime` without cross-account roles;
   - `deploy.yml` without role chaining;
   - `mise.toml` `AWS_PROFILE`;
   - new GitHub environment secrets (the old ones point at closed accounts);
   - `docs/runbooks/temporary-environments.md` and the `infra` READMEs, which still name cp-dev;
   - then set `AWS_ACCOUNT_READY=true` and re-enable `reaper` and `drift`.
4. Then the staging run again. The migration fix (#31) has not yet run on RDS, so the smoke tests, queue round trip, Playwright check and rollback drill are still unproven.
5. Refresh `CURRENT_MILESTONE.md` in its own pull request once this one is merged.
