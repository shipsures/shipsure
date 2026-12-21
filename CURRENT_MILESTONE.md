# Current milestone

- Phase: **1 — Walking skeleton** (plan: `docs/phases/phase-1-plan.md`, approved 2026-12-21; decision 0033). Phase 0 approved 2026-12-21.
- Milestone: **M1.3 — Three templates and the `local` SDK**; M1.4 (stack recommendation) follows.
- Last updated: 2026-12-21

## Where things stand

- **Done in Phase 1:**
  - **M1.0:**
    - four of seven alert proofs;
    - AgentCore is refused on the Free plan, so sandboxes run on Fargate (0034);
    - findings: `docs/phases/phase-1-spikes.md`.
  - **M1.1:** control-plane tables under row-level security (PR #57, decision 0035); migration 0004 ran on staging.
  - **M1.2:** workspaces, members, invitations, route roles and rate limits (PR #58, 0036); admin-only tester invitations with an authenticator app, web pages in Swedish and English, and the Swedish browser test (PR #59, 0037).
- **Model access, tested 2026-12-21:**
  - answer: Qwen3 Coder, Devstral 2, DeepSeek V3.2, GLM-5, Kimi K2.5, MiniMax M2.5, gpt-oss-120b and Nova;
  - refused: Claude, GPT-5.5, Grok 4.7 and GLM-5.4.
- `mise run verify-aws`: everything passes except root MFA.

## Next

1. **M1.3:** `templates/backend-rust-actix` (with the pre-built `auth` module), `templates/frontend-react-static`, `templates/frontend-nextjs`, `packages/sdk-rust` with the `local` back end, and template CI. `CODEOWNERS` must cover `templates/`.
2. **M1.4:** `templates/stack-rubric.yaml` and project creation with one recommendation.
3. **M1.5:** needs the owner's `shipsures-apps` organisation and platform GitHub App first.
4. **Carry-overs:**
   - two alert proofs need the owner (root sign-in, sign-in without MFA);
   - re-check Bedrock billing before M1.8;
   - the M1.2 browser test's first staging run.

## Owner items

- [ ] Root MFA (still off at Phase 0 approval).
- [ ] Become a platform admin: `docs/runbooks/platform-admins.md`.
- [ ] Create the `shipsures-apps` GitHub organisation and the platform GitHub App (runbook at M1.5).
- [ ] Trademark check and buying `shipsure.se`.
- [ ] Record the Free plan sign-up date (2026-12-19) and credit balance in `private/aws-accounts.md`. Upgrade-or-close checkpoint around **2027-05-19** (decision 0029).
- [ ] Build machine disk: when Docker fails with I/O errors, run `colima delete -f --data && colima start` (without `--data` the broken storage stays).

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
- `bootstrap-apply` waits for the owner's approval in the `aws-bootstrap` environment (Review deployments). Until the runtime boundary is applied, the admin routes answer 503.
