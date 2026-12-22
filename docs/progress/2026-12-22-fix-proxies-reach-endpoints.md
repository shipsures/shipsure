# 2026-12-22 · fix/proxies-reach-endpoints

## Done

- **Run 51077682146:** the runtime applied, the database migrated, and **the M1.5 GitHub check passed on staging for the first time**:
  - IAM simulation: api, web and execution `implicitDeny`, worker `allowed`;
  - against `shipsures-apps`: the work-branch push was allowed; the push to `main`, the force-push and the other repository were refused.
- **Then "Wait for stable services" timed out**, and the log did not say which service. The environment was destroyed with it.
- **The likely cause:** the sandbox VPC's interface endpoints (`ecr.api`, `ecr.dkr`, `logs`) have private DNS, which applies to the whole VPC. So the egress proxy and the preview proxy in the public subnets also resolve ECR and CloudWatch Logs to those endpoints, and the endpoints' security group admitted only sandbox tasks. The proxies could not pull their images.
- **Fix:**
  - the endpoints accept HTTPS from the two proxies' security groups as well;
  - the wait step now prints, on failure, each unsettled service's counts and its last five events, so the cause is in the log before the environment is destroyed.

## Next

The deploy after this merge: stable services, the sandbox probe, and the preview browser test.
