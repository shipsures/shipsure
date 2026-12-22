# 2026-12-22 · fix/dns-firewall-cname

## Done

- **Run 51110298085 ran the sandbox probe on staging for the first time**: 11 of 13 checks passed. From inside a sandbox:
  - **unreachable, as intended:**
    - the platform VPC (the API task's address);
    - `169.254.169.254`;
    - `10.0.0.1`, `172.16.0.1` and `192.168.0.1`;
    - `registry.npmjs.org` without the proxy;
  - task metadata served no credentials;
  - the proxy refused `example.com`, `169.254.169.254` and a private address;
  - DNS for `example.com` failed.
- **Two checks failed:** DNS for `index.crates.io`, and reaching it through the proxy.
  - `index.crates.io` is a CNAME to `fastly-index.crates.io` (and `static.crates.io` to `fastly-static.crates.io`).
  - DNS Firewall inspects every name in an alias chain by default, and the alias targets are not on the exact-name list, so the lookup was blocked. The proxy, in the same VPC, was blocked too.
- **Fix:** the allow rule trusts an allowed name's alias chain (`TRUST_REDIRECTION_DOMAIN`). Names asked for directly must still be on the list. Decision 0041 notes it.

## Next

The deploy after this merge: the probe again, then the browser tests with both previews.
