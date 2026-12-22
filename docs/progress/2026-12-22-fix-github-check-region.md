# 2026-12-22 · fix/github-check-region

## Done

- The deploy after #64 (run 50932938737) got through the runtime apply. The IAM simulation in the GitHub check now runs, thanks to the CI boundary from #63. It stopped at: "role api: GetSecretValue on the App key is explicitDeny, expected implicitDeny".
- **Cause:** the account belongs to AWS's own organisation, whose service control policies allow only some regions. Without the request's region, the simulator applies that restriction as an explicit deny to every role. A read-only simulation for the deploy role on the App key showed:
  - `explicitDeny` and `AllowedByOrganizations: false` without the region;
  - `allowed` with `aws:RequestedRegion=eu-north-1`.
- **Fix** in `scripts/runtime-github-check.sh`:
  - the simulation passes `aws:RequestedRegion`;
  - for the roles that must not read the key, any deny counts as a refusal;
  - the worker must still be `allowed`.

## Next

The deploy after this merge runs the rest of the GitHub check, the sandbox probe and the preview browser test.
