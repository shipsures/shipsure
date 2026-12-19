# 0023. AWS foundations design (M0.5)

- Status: Superseded by [0029](0029-demo-build-one-free-account.md) (was Accepted: owner approved PR #6 and the first apply, 2026-12-18)
- Date: 2026-12-18
- Deciders: owner
- Implements: brief §7 Phase 0 step 5; decisions 0003, 0008, 0013, 0014, 0016, 0022

## Decision

All foundations are one OpenTofu stack, `infra/bootstrap`, run against the management account. Member accounts are reached by assuming `OrganizationAccountAccessRole` (applies) or `shipsure-ci-plan-readonly` (CI plans).

| Area | Choice |
| --- | --- |
| State | One S3 bucket in the management account (versioned, SSE-KMS with a dedicated key, TLS-only, Block Public Access, native S3 locking). One state file per stack (`bootstrap/…`, later `platform/<env>/…`). Customer apps get their own state in workload accounts in Phase 2 |
| Organisation | Imported and managed (trusted service access, SCP policy type) with `prevent_destroy` |
| Accounts and OUs | **Read only, never managed.** A mistaken destroy can never close an account. Accounts are created by the owner (runbook) |
| SCPs at Root | The existing `DenyLeaveAndCloseAccount` (imported unchanged); `shipsure-protect-security-baseline` (members cannot stop or remove CloudTrail, Config, GuardDuty, Security Hub, Access Analyzer, or change the log bucket, except via `OrganizationAccountAccessRole`); `shipsure-deny-long-lived-credentials` (no IAM users, passwords or access keys); `shipsure-region-guardrail` (deny regional services outside eu-north-1, global services allowed). Root is now at the 5-SCP limit |
| Root user restrictions | No deny-root SCP: member accounts have no root credentials (runbook Step 4), and AWS's task-scoped root sessions must keep working for recovery |
| Logging | Organisation trail (multi-Region, log file validation, KMS) and AWS Config from all five accounts into one KMS-encrypted bucket in log-archive; 400-day retention |
| Config | Recorder in every account; network interfaces not recorded in cp-dev and cp-staging (decision 0013). No aggregator yet: Security Hub aggregates findings |
| GuardDuty | Delegated admin = security; all accounts auto-enrolled; S3 and RDS login protection on; EKS, Lambda, malware scanning and runtime monitoring off (cost) |
| Security Hub | Delegated admin = security; central configuration; FSBP v1.0.0 and CIS v3.0.0 in every account; home Region only |
| Access Analyzer | Organisation analyzer (external access) in security. Unused-access analysis is not enabled (paid) |
| Alerts | GuardDuty severity ≥ 7, Security Hub CRITICAL/HIGH (new, active), and Access Analyzer active findings → SNS (KMS-encrypted) → owner's email |
| Budgets | `shipsure-org-monthly` USD 60 plus one per account; credits and refunds **not** counted, so alerts track real usage; budget action attaches `shipsure-budget-brake` to the Platform OU at 100%; the AWS-created anomaly monitor imported, alert threshold USD 5 |
| CI access | GitHub OIDC provider; `shipsure-ci-bootstrap-plan` (pull requests and main, read-only, member plan roles deny data and secret reads); `shipsure-ci-bootstrap-apply` (only the protected GitHub environment `aws-bootstrap`, AdministratorAccess because bootstrap manages the organisation and IAM; the owner's required review is the control). Environment deploy roles for dev and staging come with M0.8, when their permissions are known |
| Baselines | Every account: S3 account-level Block Public Access, EBS encryption by default, IMDSv2 required |
| Networks | One VPC each in cp-dev (10.10.0.0/16) and cp-staging (10.20.0.0/16): public subnets for the ALB only, private and data subnets with no internet route, S3 gateway endpoint, default security group emptied, no NAT gateway. Interface endpoints come with each temporary environment (M0.8) |
| Not in this stack | VPC flow logs (cost; GuardDuty analyses flow logs independently); default VPCs (removal needs the owner's approval: it deletes resources); drift detection (scheduled CI job, M0.7) |

## First apply

The brief says applies run only from the pipeline. The pipeline's OIDC roles are created by this stack, so the **first** apply runs once from the owner's machine with the admin SSO profile, after the owner reviews the plan. Every later change goes through CI. This exception is recorded in the Phase 0 report.

## Consequences

- Always-on cost stays within the accepted estimate: 3 KMS keys (about USD 3), Config items, Security Hub checks and GuardDuty events at Phase 0 volumes (GuardDuty and Security Hub start with 30-day free trials).
- Security Hub CIS v3.0 includes IAM.6 (hardware MFA for the root user, CRITICAL). If the management root uses an authenticator app or passkey, that finding stays open until a hardware key is registered or the owner records a decision.
