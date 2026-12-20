# Phase 0 threat tests that had no evidence (phase plan "Threats this phase adds")

**Done**, each a repeatable check rather than a one-off:
- **OIDC role from another context (TM-031):** `scripts/check-oidc-refusals.sh` runs in `ci`'s `bootstrap-plan` job on every pull request. With the pull request's own GitHub OIDC token it expects:
  - `shipsure-ci-plan-readonly` allowed (positive control);
  - `shipsure-ci-deploy-dev`, `shipsure-ci-deploy-staging` and `shipsure-ci-bootstrap-apply` **refused** with AccessDenied. They trust only their GitHub environments.

  It prints role names, never ARNs.
- **State and log buckets refuse plain HTTP (TM-030, TM-039):** two new `verify-aws` checks. The same list request is allowed over HTTPS and refused over HTTP "with an explicit deny in a resource-based policy".
- **Seeded secret blocked:** `scripts/check-gitleaks-catches.sh` runs in `ci`'s `secrets` job. It generates a fake AWS access key and a personal-style email address at run time (nothing key-like is committed), commits each into a throwaway repository, and expects gitleaks, with this repository's `.gitleaks.toml`, to refuse both.
- **Origin reached around CloudFront (TM-038):** `scripts/check-alb-internal.sh` runs in every deploy, after the smoke test. It checks three things:
  - the load balancer's scheme is `internal`;
  - its name resolves only to private addresses;
  - a request to it from the runner (the internet) does not connect.
- Stale Checkov skips on the load balancer:
  - CKV_AWS_91 now points to Phase 4 (decision 0031);
  - CKV2_AWS_28 (WAF on the ALB) is removed, because the web ACL is on the load balancer since decision 0030.

**Verified**
- Locally, with the read-only role: both TLS checks pass. `verify-aws`: 16 pass, 1 fail (root MFA), 1 wait.
- Locally: the gitleaks self-test catches both seeded values. The first version hung: with SIGPIPE ignored, `tr < /dev/urandom | head` never ends, so `tr` now reads a finite input.
- The OIDC refusal test and the gitleaks self-test run in this pull request's CI. The load-balancer check runs in the staging run after the merge.
- `bash -n`, zizmor.

**Not testable as planned**
- **Budget alert test notification.** AWS sends budget alerts only when actual or forecast spend crosses a threshold; there is no test send. Evidence instead: `verify-aws` checks the budget, that credits are excluded and that the brake action exists. The alert email address is the confirmed `shipsure-security-alerts` owner address.
