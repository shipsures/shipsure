## Deploy pipeline, rollback and databases

A merge to the main branch is the only trigger for a production deploy. The pipeline builds once, releases behind health checks, and can always return to the previous image.

### Steps

1. **Lock.** One deploy runs per app at a time. Later merges queue.
2. **Build.** The provider’s build service builds the container image from the merged commit, isolated from the control plane. The image tag is the commit hash.
3. **Scan.** The registry scans the image.
4. **Plan.** The provider adapter plans infrastructure changes from the manifest. The plan must equal the one stored at gate time; a mismatch stops the deploy.
5. **Snapshot.** If the release includes a migration, the database is snapshotted first.
6. **Apply.** Infrastructure changes are applied and their outputs recorded.
7. **Migrate.** Migrations run as a one-off task using the new image.
8. **Release.** The new version starts beside the old one. Traffic moves only after health checks pass.
9. **Watch.** For a set window after release, error rate and restarts are compared with the previous version.
10. **Record.** The release, its image, its plan and its outcome go to the audit log, and the customer is told in plain language.

### Health-gated release per provider

|  | AWS | Azure |
| --- | --- | --- |
| Mechanism | ECS rolling update with the deployment circuit breaker and rollback enabled | Container Apps revisions |
| Failure signal | Tasks that never start, then failed load balancer or container health checks | The new revision fails to become ready |
| On failure | ECS returns to the last completed deployment | Traffic stays on the old revision |
| Later rollback | Redeploy the previous task definition | Reactivate the previous revision and move traffic to it |
| Alarm-driven rollback | A CloudWatch alarm on error rate | An Azure Monitor alert that calls the rollback |

### Rollback

- Rollback means pointing production at the previous image. It takes seconds and needs no rebuild.
- After a rollback, the pipeline opens a change request that reverts the commit, so the repository matches production.
- Rollback never needs review.
- Rollback restores code only. It does not undo database changes.

### Database rule: expand, then contract

Because rollback restores only code, the previous release must always work on the current schema.

| Allowed in any release | Needs a later, separate release |
| --- | --- |
| Add a table | Drop a table |
| Add a column that is optional or has a default | Drop or rename a column |
| Add an index | Make an optional column required |
| Backfill data in batches | Change a column’s type in place |

A removal ships only after the release that stopped using it has been live for a waiting period. The migration linter in the gate enforces the split.

### Database safety net

- A snapshot before every migration.
- Point-in-time recovery enabled on every production database.
- Restoring a database is a manual action. It needs the owner’s approval and the customer’s consent, because it discards data written since the snapshot.
- A restore drill runs before public launch and on a schedule after it.

### Environments

| Environment | Where | Data |
| --- | --- | --- |
| Preview | Build sandbox | Seed data |
| Production | Workload account or subscription | Customer data |
| Staging | An optional copy of production on higher tiers | Seed or masked data |
