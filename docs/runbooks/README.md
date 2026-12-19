# Runbooks

One runbook per alarm and per manual procedure. Every alarm links to its runbook. 
| Runbook | When |
| --- | --- |
| [`aws-bootstrap.md`](aws-bootstrap.md) | Once: the owner creates the AWS organisation, accounts and sign-in (M0.4) |
| [`delete-default-vpcs.md`](delete-default-vpcs.md) | Once (done 2026-12-18): remove the default VPCs in eu-north-1 |
| [`temporary-environments.md`](temporary-environments.md) | Deploy, check and destroy dev or staging (decision 0025) |
