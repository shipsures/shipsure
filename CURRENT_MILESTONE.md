# Current milestone

- Phase: **1 — Walking skeleton** (plan: `docs/phases/phase-1-plan.md`, approved 2026-12-21; decision 0033). Phase 0 approved 2026-12-21.
- Milestone: **M1.7 — Builder interface (Swedish first) with checkpoints and undo**; M1.8 (model proxy and the agent in the sandbox) follows.
- Last updated: 2026-12-22

## Where things stand

- **Done in Phase 1:**
  - **M1.0:**
    - four of seven alert proofs;
    - AgentCore is refused on the Free plan, so sandboxes run on Fargate (0034);
    - findings: `docs/phases/phase-1-spikes.md`.
  - **M1.1:** control-plane tables under row-level security (PR #57, decision 0035).
  - **M1.2:** workspaces, members, invitations, route roles and rate limits (PR #58, 0036); admin-only tester invitations with an authenticator app and pages in Swedish and English (PR #59, 0037).
  - **M1.3 and M1.4:** three templates, the `local` SDK and the stack recommendation (PR #61).
  - **M1.5:** a GitHub repository per project in `shipsures-apps`, protected by rulesets (PR #62, 0040).
  - **M1.6:** sandboxes, egress allow-list and authenticated previews (PR #63, 0041), then fixes #64 to #71 from staging runs.
- **M1.6 staging acceptance passed** (run 51144770124, 2026-12-22):
  - the GitHub check passed;
  - the sandbox probe passed 13 of 13: platform VPC, metadata, RFC 1918 and hosts off the list unreachable; the list reachable through the proxy;
  - the browser tests passed, including both preview kinds, the builder cookie, an altered link and a browser without the preview cookie;
  - destroy removed 168 resources.
- **Start time and cost:**
  - the whole preview test, two sandboxes started and stopped, took 5.0 minutes. So each sandbox was ready in well under 2.5 minutes.
    - The exact `sandbox_ready_seconds` was lost: the worker's log group is destroyed with the environment.
    - M1.7 makes the deploy print it.
  - Cost per sandbox hour is about USD 0.09 (Fargate ARM64, 2 vCPU, 4 GB; 0041).
- **Spend:**
  - December before credits is about USD 19 to 2026-12-22, mostly AWS Config (2026-12-20: USD 5.66).
  - Since Config records daily (0042, PR #66), its cost fell to USD 0.91 on 2026-12-22. That day's figures were still incomplete when this was written.
  - The owner lifted the budget brake on 2026-12-22.
- **Model access, tested 2026-12-21:**
  - answer: Qwen3 Coder, Devstral 2, DeepSeek V3.2, GLM-5, Kimi K2.5, MiniMax M2.5, gpt-oss-120b and Nova;
  - refused: Claude, GPT-5.5, Grok 4.7 and GLM-5.4.
- `mise run verify-aws`: everything passes except root MFA.

## Next

1. **M1.7:**
   - the builder: chat and preview panels, a status strip, server-sent events per session, Swedish first;
   - checkpoints, with undo as a new commit;
   - the key detector in chat;
   - message limits.
   It carries over:
   - the notice that the app's code is public (0040);
   - live reload over WebSockets in the preview proxy, which M1.8 needs (the preview proxy answers 501 today);
   - printing `sandbox_ready_seconds` in the deploy.
2. **M1.8:** two decision notes first (agent framework, model proxy). Re-check Bedrock billing before it.
3. **Carry-overs:** two alert proofs need the owner (root sign-in, sign-in without MFA).

## Owner items

- [ ] Root MFA (still off at Phase 0 approval).
- [ ] Become a platform admin: `docs/runbooks/platform-admins.md`.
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
- **Local Rust builds:** always use `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`. Mixing settings duplicates `target/` and has filled the disk.
- **Deploy and sandboxes:** a merge to `main` starts a staging deploy. Destroy stops leftover sandbox tasks first (#71). The worker's logs go with the environment, so read them before destroy, or deploy with `keep_hours`.
- Local Docker broke once when the disk filled up. CI builds every image, so local Docker is optional.
- `bootstrap-apply` waits for the owner's approval in the `aws-bootstrap` environment (Review deployments). Until the runtime boundary is applied, the admin routes answer 503.
