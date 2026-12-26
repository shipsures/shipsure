# Current milestone

- Phase: **1 — Walking skeleton** (plan: `docs/phases/phase-1-plan.md`, approved 2026-12-21; decision 0033). Phase 0 approved 2026-12-21.
- Milestone: **M1.9 — Spike S1 and the evaluation suite: choosing the model.** M1.8 was accepted on staging on 2026-12-26.
- Last updated: 2026-12-26

## Where things stand

- **Done in Phase 1:**
  - **M1.0:**
    - four of seven alert proofs;
    - AgentCore is refused on the Free plan, so sandboxes run on Fargate (0034);
    - findings: `docs/phases/phase-1-spikes.md`.
  - **M1.1:** control-plane tables under row-level security (PR #57, 0035).
  - **M1.2:** workspaces, members, invitations, route roles and rate limits (PR #58, 0036); admin-only tester invitations with an authenticator app (PR #59, 0037).
  - **M1.3 and M1.4:** three templates, the `local` SDK and the stack recommendation (PR #61).
  - **M1.5:** a GitHub repository per project in `shipsures-apps` (PR #62, 0040).
  - **M1.6:** sandboxes, egress allow-list and authenticated previews (PR #63, 0041; fixes #64 to #71).
  - **M1.7:** the builder with chat, the preview frame, checkpoints and undo (PR #72, 0043). Accepted on staging 2026-12-24 (run 51591586765).
  - **M1.8:** the model proxy and the agent in the sandbox (PR #76, 0044, 0045; fixes #77, #78, #80, #81 and decision 0046).
- **M1.8 staging acceptance passed** (run 51981000707, 2026-12-26):
  - the model proxy check passed: the IAM simulator, `/readyz` (its database), refusals without or with a forged credential, a 20 KB body that reaches the proxy, and the same body blocked by the WAF on the main address;
  - the sandbox probe passed;
  - all four browser tests passed, including "a tester builds in Swedish": the agent changed the page title through chat, and the preview showed it;
  - the rollback drill passed, and destroy removed 203 resources.
- **The staging runs found three bugs that local tests could not:**
  - the model-proxy image did not set `DB_ROOT_CERT` (#78);
  - the WAF refused the proxy's calls without a User-Agent (#80);
  - the WAF's body rules refused every model call over 8 KB. The owner approved scoping them off the model host (#81, 0046).
- **The first measured agent task** (Qwen3 Coder 480B):
  - the title change took 4 model calls: 12,633 input and 515 output tokens;
  - cost USD 0.0066, 55 seconds of agent time;
  - the whole builder test took 5.9 minutes, most of it the sandbox start.
- **Sandboxes:** both preview kinds were ready within the 7.5-minute preview test. Cost is about USD 0.09 per sandbox hour (0041).

## Next

1. **M1.9:**
   - **The decision note comes first,** with the evaluation design and its cost from the measured task:
     - about USD 0.01 in tokens per simple task;
     - a sandbox start of 2 to 4 minutes at about USD 0.09 an hour;
     - every run needs a staging environment.
   - **Ask the owner** about the budget and approach before building it.
   - **The recommendation cases are deterministic:** the rubric in `crates/domain/src/stack.rs` reads `templates/stack-rubric.yaml` `cases` and needs no model.
2. **Carry-overs:** two alert proofs need the owner (root sign-in, sign-in without MFA).

## Owner items

- [ ] Root MFA (still off at Phase 0 approval).
- [ ] Become a platform admin: `docs/runbooks/platform-admins.md`.
- [ ] Trademark check and buying `shipsure.se`.
- [ ] Record the Free plan sign-up date (2026-12-19) and credit balance in `private/aws-accounts.md`. Upgrade-or-close checkpoint around **2027-05-19** (decision 0029).
- [ ] Build machine Docker:
  - containerd reports I/O errors again, so the database tests cannot run locally (CI runs them);
  - `colima delete -f --data && colima start` fixes it but deletes all local Docker data, including other projects' data. The owner decides when.

## Notes for the next session

- **Sign in:** `mise exec -- aws login --profile shipsure-demo --region eu-north-1`. Inside the repository mise sets `AWS_PROFILE=shipsure-readonly` (1-hour sessions). Writes need `mise exec -- env AWS_PROFILE=shipsure-demo …`.
- Account ids live in `private/aws-accounts.md` and the git-ignored `*.tfvars`/`backend*.hcl` files, never in the repository. The other project's AWS profiles (`default`, `sven`, `montego-new`) are not ours.
- **Pull requests:**
  - opened as `shipsures-agent[bot]` (`AGENTS.md` §10);
  - the owner lets the agent approve and merge once every check passes, except changes that narrow a security control, which need the owner's approval first (as for 0046);
  - the App cannot read or set Actions secrets and variables, or start workflows: those use the owner's `gh` login.
- Commit with `mise exec -- git …` (the pre-commit hook needs mise's gitleaks). gitleaks also flags email-like and key-like strings in tests and scripts: build them from parts.
- **Workflows:** every job-level `defaults.run` must repeat `shell: bash` (pipefail; #47).
- **Deploys:**
  - start one with `gh workflow run deploy -f environment=staging -f keep_hours=N`;
  - a merge to `main` starts a staging deploy;
  - the environment's logs go with it. After failed browser tests the deploy prints the sandbox, proxy and worker logs (only time, level, message, session id). For more, read the log groups before destroy runs.
- **When staging logs are gone:**
  - CloudWatch metrics outlive the environment: load balancer counts per target group, Application Signals latency per route, WAF block counts;
  - WAF sampled requests and the log groups last only while the environment is up.
- **New IAM policies:** run `tofu show -json <plan> | python3 -I scripts/validate-iam-policies.py`.
- **Local Rust builds:** always use `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`. Mixing settings duplicates `target/` and has filled the disk.
- `bootstrap-apply` waits for the owner's approval in the `aws-bootstrap` environment (Review deployments).
