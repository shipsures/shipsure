# Runbooks

One runbook per alarm and per manual procedure. Every alarm links to its runbook. 
| Runbook | When |
| --- | --- |
| [`aws-bootstrap.md`](aws-bootstrap.md) | Once: the owner signs up for the Free plan account and signs in (M0.4, redone 2026-12-19 for decision 0029) |
| [`delete-default-vpcs.md`](delete-default-vpcs.md) | Once (done 2026-12-19 in the new account): remove the default VPC in eu-north-1 |
| [`temporary-environments.md`](temporary-environments.md) | Deploy, check and destroy dev or staging (decision 0025) |
| [`restore-drill.md`](restore-drill.md) | Restore a database backup to a point in time and check the copy (M0.8; at least once per phase) |
| [`sandboxes.md`](sandboxes.md) | A builder preview does not start, a sandbox cannot reach a registry, or every sandbox must stop (decision 0041) |
| [`alarms.md`](alarms.md) | A platform alarm fired (decision 0031); one section per alarm |
| [`model-proxy.md`](model-proxy.md) | The agent does not answer, AI work is paused, model spend or prices need a change (decisions 0044, 0045) |
| [`evaluation.md`](evaluation.md) | Run the evaluation suite or spike S1, read its results, add a case (decision 0047) |
