# Current milestone

- Phase: **1 — Walking skeleton** (plan: `docs/phases/phase-1-plan.md`, approved 2026-12-21; decision 0033). Phase 0 approved 2026-12-21.
- Milestone: **M1.0 — Carry-overs and checks**:
  - the alert-rule proofs (0032);
  - whether AgentCore and the Bedrock models are covered by the Free plan credits;
  - AgentCore `VPC` mode in a throwaway VPC.
- Last updated: 2026-12-21

## Where things stand

- **Phase 0:** done and approved. Report: `docs/phases/phase-0-report.md`. Root MFA was still off at approval.
- **Phase 1 plan** (M1.0–M1.10), decided in 0033:
  - **the agent is model-neutral:** models on Amazon Bedrock in `eu-north-1`, paid by the AWS credits, with a USD 5 a month hard cap to start, chosen by the evaluation suite in M1.9;
  - **sandboxes** run in the one account, for invited testers only;
  - **app repositories** live in a separate GitHub organisation (`shipsures-apps`, which the owner creates at M1.5).
- **Model access, tested 2026-12-21** (one call each):
  - answer: Qwen3 Coder 480B/30B, Devstral 2, DeepSeek V3.2, GLM-5, Kimi K2.5, MiniMax M2.5, gpt-oss-120b, Nova Pro, Nova 2 Lite;
  - refused: Claude, GPT-5.5, Grok 4.7, GLM-5.4.
- **Threat model v1:** TM-047 to TM-054 and boundary B13 added.
- `mise run verify-aws`: everything passes except root MFA. `verify-deploy-roles`: 64 of 64.

## Next

1. **M1.0:**
   - Billing: did spike S2 (AgentCore) and the model test calls come out of the credits? AWS lists AgentCore as "Paid plan exclusive"; if it is not usable, the fallback is Fargate sandboxes (decision note).
   - The agent proves the security-group and KMS alert rules alone; then a guided run with the owner for the rest.
   - AgentCore `VPC` mode: image pull, forced egress through a proxy, cost.
2. **M1.1** (data model under row-level security) and **M1.3** (templates) can start in parallel after M1.0.

## Owner items

- [ ] Root MFA (still off at Phase 0 approval).
- [ ] Create the `shipsures-apps` GitHub organisation and the platform GitHub App (runbook at M1.5).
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
