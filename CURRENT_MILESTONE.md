# Current milestone

- Phase: **0 — Foundations** (plan: `docs/phases/phase-0-plan.md`, status: draft, awaiting owner approval)
- Milestone: **M0.7 — CI**: done. Next build milestone **M0.8 — CD to dev and staging + thin slice**
- Last updated: 2026-12-18

## Acceptance criteria (M0.1)

- [x] Every difference between brief and plan has an Accepted decision note (0001–0010)
- [x] Plan rewritten to follow the brief; original kept privately in `private/archive/` (0017)
- [x] `docs/BRIEF.md`, `AGENTS.md`, `CLAUDE.md`, `docs/phases/phase-0-plan.md` written
- [x] Owner answers recorded (0011–0014)
- [x] Product name chosen: Shipsure (0015)
- [ ] Owner checks trademarks and buys `shipsure.se` (and an English address if wanted)
- [x] GitHub organisation: `shipsures`, repository `shipsure`
- [x] Phase 0 plan approved by the owner (2026-12-18)
- [x] Budget option chosen: ephemeral environments (0013)
- [ ] Token budget for spikes and eval suite (Q10): **deferred by owner**; needed before spike S1 (M0.6)
- [x] Phase 0 cost estimate written from the official AWS price lists (`docs/phases/phase-0-cost.md`): about USD 34–53/month + 7–12 one-time for spikes
- [x] Owner accepted the cost estimate (2026-12-18)
- [x] Repository made public for branch protection on the free plan (0016)

## Product name

**Shipsure** ([0015](docs/decisions/0015-product-name-shipsure.md)). Domain `shipsure.se`, free at the registry on 2026-12-18; `shipsure.com` is taken. Alternatives for an English address that were free: `getshipsure.com`, `useshipsure.com`, `shipsure.nu`. Owner checks the PRV and EUIPO trademark registers (V.Group uses "ShipSure" for marine software), then buys.

## Plan sections for this milestone

`docs/plan/00`, `02`, `04`, `19`, `21`.

## Done

- 2026-12-18: M0.8 step 4: container images (root `Dockerfile`, targets `api` and `worker`). Static musl binaries built with cargo-auditable on distroless `static` (non-root 65532, no shell, read-only root filesystem works); 26 MB and 39 MB. A glibc base carried 10 unfixed high CVEs, so it was dropped rather than ignored. `<binary> healthcheck` probes `/healthz` for the container health check. CI job `images` (arm64): build, SBOM (syft), scan (grype, fails on high). Checkov scans the Dockerfile (50 pass). Dependabot updates base images. CI also retries the RustSec database fetch (#17).
- 2026-12-18: M0.8 step 2 (API side): browser sign-in held by the API (decision 0027, owner's choice). `/v1/auth/login`, `/callback`, `/logout`; Cognito code flow with PKCE, single-use state, nonce-checked ID token; `__Host-` session cookie, hash-only session storage, no tokens stored, 1 h idle / 12 h absolute; CSRF origin check for cookie requests; no open redirects. 9 end-to-end tests against PostgreSQL and a PKCE-enforcing stand-in token endpoint; mutation check: removing the CSRF or nonce check fails the tests. Next: the Next.js web app on top of it.
- 2026-12-18: Disk filled up twice during builds (228 GB disk, ~13 GB free after `cargo clean` and Docker prune). If builds fail with "No space left on device": `cargo clean`, `docker image prune -f`, `docker volume prune -af`.

- 2026-12-18: M0.8 steps 1 and 3 in code: API with Cognito token validation (#14, merged); worker with outbox relay, idempotent SQS consumer, SQS on ElasticMQ in tests, compile-time-checked SQL with a committed query cache (`mise run sqlx-prepare`).

- 2026-12-18: Decision 0025 accepted (cheap temporary environments, ~USD 0.21/h while running). Owner chose to wait on buying `shipsure.se` (USD 32/year in Route 53, available 2026-12-18).
- 2026-12-18: **M0.7 CI merged (#10) and proven.**
  - All 8 `ci` jobs pass on main; `bootstrap-plan` runs in CI with read-only roles: no changes.
  - First CI runs failed and were fixed: GitHub's immutable OIDC subject (trust updated, applied with the owner's OK), and the local `AWS_PROFILE` leaking into CI through mise shims (`mise.ci.toml`).
  - `bootstrap-apply` after the merge waited for the owner's approval in `aws-bootstrap`, then: "Apply complete! Resources: 0 added, 0 changed, 0 destroyed."
  - `protect-main` now requires all 8 checks (not "up to date with main", which would make the owner the last pusher). No bypass actors.
  - **Gate proof (#11):** a deliberately broken docs link failed the required `docs` check; merge refused with "the base branch policy prohibits the merge". PR closed unmerged.
  - Public CI logs checked: no account ids or emails.
- 2026-12-18: `verify-aws`: 15 pass, 2 wait. Access Analyzer active. Security Hub: all members except the **management account**; GuardDuty: 0 of 4 members so far.

- 2026-12-18: M0.7 pipeline opened as a pull request: `ci`, `bootstrap-apply`, `drift` workflows; Dependabot; zizmor; Checkov fixes (3 in-place infra updates: state key policy, budget brake role, CI plan role) and 25 reasoned skips. Decision 0024. Repository settings: Actions SHA-pinning policy, read-only tokens, fork approval, `aws-bootstrap` environment, Actions secrets.

- 2026-12-18: Owner approved deleting the default VPCs; deleted in eu-north-1 in all five accounts (`docs/runbooks/delete-default-vpcs.md`). Owner keeps the AWS Zero-Spend Budget.

- 2026-12-18: **M0.5 applied in full.** Remaining 5 resources applied after #7 (Access Analyzer needed a retry while AWS registered its service-linked role). Final `tofu plan`: no changes. `mise run verify-aws`: 13 pass, 3 wait (AWS converging: GuardDuty member enrolment up to 24 h, Security Hub 3 of 4 members, Access Analyzer creating), 0 fail. Region guardrail proven: a call to eu-west-1 from cp-dev is denied by SCP. Owner confirmed the alert email. Management root MFA is a passkey (FIDO), expected to satisfy Security Hub IAM.6; confirm when findings arrive.

- 2026-12-18: **First bootstrap apply (owner-approved)**: 165 of 169 operations succeeded (organisation, SCPs, state bucket, log archive, organisation trail, Config in 5 accounts, GuardDuty, Security Hub admin, budgets and brake, CI OIDC roles, alerts topic, account baselines, dev and staging VPCs). State migrated to the encrypted S3 bucket (`bootstrap/terraform.tfstate`, SSE-KMS). Remaining: Security Hub central configuration (AWS: organisation data "still syncing, retry later") and the Access Analyzer organisation analyzer (needed its service-linked role in the management account; fixed in code).

- 2026-12-18: M0.5 code written (`infra/bootstrap`, modules `account-baseline` and `network`); `tofu validate` passes; read-only plan: 5 imports, 160 to add, 4 in-place changes, 0 destroy. Decision 0023 proposed. **Waiting for the owner to approve the first apply.**

- 2026-12-18: PRs #4 (M0.3) and #5 (M0.4) were merged into PR #3's branch because they were stacked; PR #3 now carries M0.2–M0.4. New rule in AGENTS.md §10: no stacked pull requests.

- 2026-12-18: **M0.4 AWS bootstrap performed by the owner and verified** (read-only checks, `shipsure-mgmt-ro`): organisation with all features and SCPs enabled; 5 active accounts (management, log-archive, security, cp-dev, cp-staging); OUs Security/Platform/Workloads; root credentials management and root sessions on; management root has MFA and no access keys; no IAM users; one single-Region Identity Center instance in eu-north-1 with MFA; owner has AdministratorAccess and ReadOnlyAccess in all 5 accounts; SSO CLI profiles `shipsure-<account>-<ro|admin>` work. Deviations: account quota is 5 so `wl-dev` is deferred (decision 0022); safety-net budget is AWS's Zero-Spend Budget, the USD 60 budget moves into code in M0.5.

- 2026-12-18: M0.4 runbook `docs/runbooks/aws-bootstrap.md` opened as a pull request (decision 0021: sign up with the advanced option). AWS CLI 2.44.3 pinned in mise.

- 2026-12-18: M0.3 threat model v0 opened as a pull request: 44 threats (STRIDE, 12 trust boundaries, 11 assets) each with control, test, phase and status; all 69 brief §5 requirements mapped to phases. Covers every row of plan §18, plan §8 guardrails and the Phase 0 threats table.

- 2026-12-18: M0.2 scaffold opened as a pull request: Cargo workspace (8 library crates, workspace lints), Rust 1.100.1, mise + lockfile, lefthook, pnpm workspace, Prettier, cargo-deny, gitleaks with email rule, cloud-SDK boundary check, README, SECURITY.md, PR template, CODEOWNERS critical paths (0020).

- 2026-12-18: GitHub App `shipsures-agent` created and installed on `shipsure` only; key in the macOS Keychain; `protect-main` now requires 1 approval and code-owner review (0019). `.github/CODEOWNERS` added.

- 2026-12-18: First commit pushed to `shipsures/shipsure` (docs only; business sections kept in git-ignored `private/`, 0017). Ruleset `protect-main` active; a direct push to main was tested and refused. Two-factor org requirement kept off by the owner (0018).

- 2026-12-18: Documentation structure, decision notes 0001–0010, plan split.
- 2026-12-18: Cost estimate accepted; repository made public (0016); alert email removed from committed docs (lives in `ALERT_EMAIL`).
- 2026-12-18: Phase 0 plan approved; GitHub `shipsures/shipsure`; cost estimate drafted.
- 2026-12-18: Name Shipsure chosen (0015); budget option A accepted (0013).
- 2026-12-18: Plan rewritten to follow the brief (sections 00, 04, 06, 19, 21 rewritten; 01, 05, 07, 08, 13, 14, 17, 18 amended). Owner answers recorded in 0011; Swedish market 0012; budget 0013 (proposed); region 0014. Name shortlist checked against the `.se` and `.com` registries.

## Next

1. Owner checks trademarks and buys `shipsure.se`.
2. Owner sets the token budget (Q10).
3. Owner approves and merges PR #3 (now M0.2 + M0.3 + M0.4).
4. On 2026-12-19: re-run `mise run verify-aws`. If GuardDuty members are still 0, enrol accounts explicitly in code; enrol the management account in Security Hub explicitly (it is not added by central configuration).
7. Next: M0.8 (thin slice on ECS, ALB, CloudFront+WAF, RDS, S3, SQS, Secrets Manager, Cognito; temporary staging). M0.6 spikes wait for the owner's `wl-dev` and token-budget decisions.
5. Before M0.6: owner decides on `wl-dev` (decision 0022).
5. M0.3 threat model v0 can start in parallel.

## Blocked

- Everything in AWS: waits for the AWS organisation, the cost estimate and plan approval. **Create nothing in AWS until then.**
- Pushing workflow files needs the `workflow` scope on the `gh` token (refresh started 2026-12-18; confirm with `gh auth status`).
- Pull requests are opened as `shipsures-agent[bot]` (see AGENTS.md §10); `protect-main` requires the owner's approval and code-owner review.

## Notes for the next session

- The owner's machine has old AWS profiles for **another project** (`default`, `sven`, `montego-new`, us-west-1). Leave them alone. `mise.toml` sets `AWS_PROFILE=shipsure-mgmt-ro` inside this repo; always pass an explicit Shipsure profile for writes.
- Sign in: `aws sso login --sso-session shipsure`. Account ids are in `private/aws-accounts.md`, never in the repo.

- gitleaks maintenance is on watch (0020); revisit when building CI (M0.7).
- M0.2 acceptance "a fresh clone sets up with one command" was run on this machine only; CI (M0.7) proves it on a clean runner.

- The folder is not yet a git repository. M0.2 initialises it.
- AgentCore Runtime in `eu-north-1`: price list has consumption-based Runtime prices there (strong evidence); confirm with the live API in wl-dev (0014).
- `scripts/aws-price-lookup.py` refreshes any price from the official AWS Price List.
- Run `scripts/check-docs.sh` before ending a session.
