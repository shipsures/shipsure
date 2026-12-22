# 2026-12-22 · fix/github-check-no-db

## Done

- **The brake was lifted** by the owner, and AWS Config records daily ([0042](../decisions/0042-config-daily-recording.md); bootstrap-apply run 51020045486 succeeded; the recorder shows `DAILY`).
- The deploy after that (run 51028653152) applied the whole runtime, M1.6 included.
- **The GitHub check's IAM part passed:**
  - api, web and execution: `implicitDeny`;
  - worker: `allowed`.
- **The one-off task then stopped with `Db(InvalidConfig)`.** The worker built its database pool from the environment before it looked at the `github-check` and `github-cleanup` subcommands. Their task definition has no database settings, and they need none.
- **Fix:** both subcommands now run before the pool is set up. Run locally with no database variables, `github-check` gets past start-up and stops only at the missing App key, as expected.

## Next

The deploy after this merge runs the GitHub check against the organisation, the sandbox probe and the preview browser test.
