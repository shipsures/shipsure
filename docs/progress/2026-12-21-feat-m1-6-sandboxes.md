# 2026-12-21 · feat/m1-6-sandboxes (M1.6)

## Done

- **Decision [0041](../decisions/0041-sandbox-egress-and-preview.md)** (proposed):
  - the sandbox VPC;
  - DNS Firewall;
  - the egress proxy and the preview proxy;
  - sessions, limits and idle stop;
  - clean-up of test repositories.
- **Bootstrap** (applied by `bootstrap-apply` after the owner's approval):
  - one sandbox VPC per environment (`10.110/16` dev, `10.120/16` staging), with no route to the platform VPC;
  - the runtime boundary allows the sandbox ECS actions;
  - the deploy role gets `route53resolver:*`;
  - **the CI boundary now allows `iam:SimulatePrincipalPolicy` on runtime roles.**

  Without that last change the M1.5 deploy check fails. The staging deploy of 2026-12-21 (run 50885779576) failed with "no permissions boundary allows the iam:SimulatePrincipalPolicy action". A read-only `scripts/verify-deploy-roles.sh staging` showed the same implicit deny, so the M1.5 check passes only after this PR's bootstrap apply.
- **Runtime:**
  - the sandbox cluster, task definition (no task role) and endpoints;
  - DNS Firewall;
  - the egress proxy behind an internal network load balancer;
  - the preview proxy behind its own load balancer and CloudFront distribution;
  - the preview key;
  - alarms and dashboard widgets.
- **Code:**
  - `apps/egress-proxy` and `apps/preview-proxy`;
  - `apps/sandbox` (the image's start and probe scripts);
  - `crates/domain` `preview` (tokens) and `net` (address checks);
  - the `Sandboxes` trait with an ECS implementation;
  - migration 0008 and `crates/db` `builder`;
  - four session routes;
  - the worker's start, stop and reaper, plus `github-cleanup`;
  - topics on repositories;
  - the web "Starta förhandsvisning" control.
- **Deploy:**
  - `scripts/runtime-sandbox-check.sh` runs after the services are stable;
  - `scripts/runtime-github-cleanup.sh` runs after the browser tests;
  - the browser test previews a static React project and a Next.js project.

## Checked locally

These passed:

- `cargo clippy --workspace --all-targets -D warnings` and `cargo fmt`;
- the Rust tests of every crate this PR touches (domain, providers, providers-aws, db `builder`, api, worker, github, both proxies), against PostgreSQL in Docker;
- the web typecheck, ESLint, Prettier and Vitest (33 tests);
- a DNS Firewall create and delete, by hand, to see that the Free plan allows it.

## Not run locally

- **The images and OpenTofu:** the disk is too small for the sandbox image and the AWS provider. CI builds and scans every image, and plans both layers.
- **The staging acceptance:** the sandbox probe and the preview browser test run on the first deploy after the owner merges and approves `bootstrap-apply`.

## Next

1. **After the merge:**
   1. the owner approves `bootstrap-apply`;
   2. run `gh workflow run deploy -f environment=staging`;
   3. record the sandbox probe lines, `sandbox_ready_seconds` for both kinds and the cost per sandbox hour (about USD 0.09, 0041) in the next progress note.
2. **M1.7:** the builder interface. It carries over:
   - the notice that the app's code is public (0040);
   - live reload over WebSockets in the preview proxy, which M1.8 needs.
