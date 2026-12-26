# 2026-12-26 — fix/model-proxy-waf-headers

## Done

- **Second cause of the M1.8 staging failure** (deploy run 51958716498, after #78):
  - with the database fixed, the model proxy reached the load balancer's internal listener, but the worker answered nothing: the model proxy logged "worker refused a git token" with status 403, twice;
  - the WAF on the load balancer blocked both: rule `AWSManagedRulesCommonRuleSet` / `NoUserAgent_HEADER` (WAF sampled requests, URI `/internal/git-token`, headers only `authorization`, `accept`, `host`). The proxy's HTTP client sent no User-Agent.
  - Behind it, the per-address rate rule keys on `X-Forwarded-For` with fallback `MATCH`, so a call without that header is treated as matching.
- **Fix, without changing the WAF:**
  - the model proxy's call to the worker sends `User-Agent: shipsure-model-proxy/<version>`;
  - it passes on the `X-Forwarded-For` chain the load balancer gave it (at most 1 KB), so the rate limit still counts the sandbox's own address;
  - the git-token test checks that the worker receives the credential, the User-Agent and the forwarded chain.

## Checked

- `cargo clippy -p shipsure-model-proxy --all-targets -D warnings` and `cargo fmt`.
- Not run locally: the model proxy's integration tests need PostgreSQL in Docker, which is broken on this machine; CI runs them.

## Next

- The staging deploy after the merge is the M1.8 acceptance run again.
