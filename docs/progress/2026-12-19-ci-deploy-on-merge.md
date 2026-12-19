# M0.8: a merge to main reaches staging with no manual step

**Done**
- `deploy.yml` also runs on pushes to `main` that change what is deployed: apps, crates, packages, the Cargo and pnpm manifests and lockfiles, the Dockerfile, the runtime layer and its module, the deploy scripts and the workflow itself. Docs-only merges and base-layer changes do not deploy (the base layer has its own workflow, `platform-base`).
- On a merge the environment is `staging` and `keep_hours` is `0`: create, check, destroy.
- Coalescing (decision 0029): runs for one environment share the concurrency group `runtime-<env>`, so at most one runs and one waits, and a newer waiting run replaces the older one.
- Merge runs are skipped while `AWS_ACCOUNT_READY` is not `true`, like the other AWS jobs.
- `docs/runbooks/temporary-environments.md` describes both ways a deploy starts.

**Known behaviour**
- A merge run that follows a kept staging environment (`keep_hours` > 0) updates it and then destroys it.

**Verified**
- zizmor: no findings. The YAML parses with both triggers.
- The proof is the merge of this pull request itself: it changes `deploy.yml`, so it should start a staging run with no manual step. The result goes into the next progress note.

**Next**
- M0.8: the RDS restore drill in dev (runbook, then one run).
