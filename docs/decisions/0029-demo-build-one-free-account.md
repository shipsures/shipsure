# 0029. Build the demo in one AWS account on the Free plan, without an organisation of our own

- Status: Accepted (owner merged PR #32, 2026-12-19); amended by [0030](0030-account-limited-to-eu-north-1.md)
- Date: 2026-12-19
- Deciders: owner
- Supersedes for now: [0008](0008-aws-account-structure.md) (account structure), [0021](0021-aws-signup-advanced.md) (sign-up path), [0022](0022-four-member-accounts-for-now.md) (four member accounts), [0023](0023-aws-foundations-design.md) (foundations design). Amends [0013](0013-development-budget.md) (budget) and [0025](0025-thin-slice-cheap-environments.md) (environments)
- Departs from: brief §5 "Accounts and access" and "Detection", brief §7 Phase 0 step 5 and the Phase 0 gate line "Security Hub shows no unaddressed critical or high finding"
- Plan sections affected: `docs/plan/19-build-roadmap.md`, `docs/phases/phase-0-plan.md`, `docs/phases/phase-0-cost.md`

## Context

On 2026-12-19 the owner closed the AWS organisation's management account. Creating the organisation had cost the account its AWS Free Tier credits. The owner wants to build Shipsure as a demo on those credits, without an organisation.

AWS's rules, read 2026-12-19:

- **Credits.** A new account on the **Free account plan** gets USD 100 at sign-up, plus up to USD 100 more for completing activities. The plan "ends after six months or when your credits are fully used – whichever occurs first". After that, "your account closes automatically". AWS keeps the content for 90 days, and upgrading within that time restores access.
- **Upgrading.** If you upgrade to the Paid plan yourself, your remaining credits carry over to future bills until they expire. If you join an AWS Organization or set up a Control Tower landing zone, your credits expire immediately. That is what happened to the old account.
- **Services that are not available on the Free plan:** AWS Organizations (and so service control policies), IAM Identity Center, GuardDuty, Security Hub, and IAM Access Analyzer (policy validation stays free). Shield and Lambda@Edge are also excluded.
- **Services that are available**, all of which the thin slice uses: ECS, ECR, Elastic Load Balancing, CloudFront, WAF, RDS, S3, SQS, Secrets Manager, KMS, Cognito, VPC and PrivateLink, CloudWatch, CloudTrail, Config, Budgets, EventBridge, Route 53, ACM, Bedrock, Bedrock AgentCore and SES.
- **Not confirmed.** AWS Fargate is not listed by name (ECS is). The plan also says "Multi-Region or cross-Region features are not supported". The CloudFront WAF web ACL has to be created in `us-east-1`. Both are checked on the first apply (see "Open checks").

Sources: AWS Account Management guide, "Supported AWS services for Sign up for AWS (new)"; AWS Billing guide, "Free Tier plans"; AWS Free Tier FAQs.

## Decision

### One account, no organisation

- The owner signs up for a **new AWS account on the Free account plan** (done 2026-12-19, see below). Nobody creates or joins an organisation, sets up Control Tower, or upgrades the plan without the owner's decision.
- **dev** and **staging** both live in this one account. Each is a separate OpenTofu state, with resources named `shipsure-<env>-…` and tagged `environment = <env>`. Each environment has its own deploy role, which:
  - reads and writes only its own state;
  - creates roles only under `/shipsure-runtime/<env>/`, each carrying that environment's boundary;
  - reads only its own platform secrets;
  - is denied any change to a resource tagged for the other environment or as `shared`, wherever the AWS service supports tag conditions.

  Isolation between the two environments therefore comes from IAM and the network, not from separate accounts. Resources a service cannot tag-check stay reachable by both deploy roles. That is acceptable only because neither environment ever holds real customer data.
- The region stays `eu-north-1` (decision 0014). The exception is the CloudFront-scoped WAF web ACL, which AWS requires in `us-east-1`.

### People and CI

- **How the account was created (checked 2026-12-19).** The owner signed up through **"Sign up for AWS (new)"**, which uses an AWS Builder ID. That flow puts the account in an organisation that **AWS** runs, as a member. Shipsure cannot list that organisation's accounts or policies, cannot manage it, and adds no service control policies to it. The Free plan and the USD 100 credit are intact (183 days left at sign-up). Only creating or joining an organisation of our own costs the credits.
- **The owner signs in the way AWS built for this flow.** That is the Builder ID with MFA, then the role AWS created, `AccountFullAccessRole` (AdministratorAccess, under `/managed/`). On the command line the owner uses `aws login` (AWS CLI 2.32 or later), which issues credentials that last 15 minutes and refresh for up to 12 hours. **There are no IAM users and no access keys**, so the brief's rule holds as written.
  - Day-to-day reading uses `shipsure-readonly`, a role M0.5 creates that `AccountFullAccessRole` can assume.
  - The root user is not used. If AWS offers root sign-in for this account, it gets MFA and no access keys.
- **CI** is unchanged in principle. GitHub OIDC is trusted only for this repository and specific GitHub environments, through these roles:
  - `shipsure-ci-plan-readonly` for pull requests;
  - `shipsure-ci-bootstrap-apply` for the protected `aws-bootstrap` environment;
  - `shipsure-ci-deploy-<env>` per environment.
  
  The deploy roles no longer chain into another account.
- **Guardrails without service control policies:**
  - Every CI and deploy role gets a **permissions boundary**. The boundary denies the following: creating IAM users or access keys, leaving `eu-north-1` (except the named global services and the `us-east-1` WAF), stopping or deleting CloudTrail and Config, and changing the state and log buckets.
  - Only the bootstrap role may change the boundaries themselves.
  - A scheduled check of the IAM credential report fails if any IAM user or any access key exists.

### Detection without GuardDuty, Security Hub and Access Analyzer

| Brief asks for | Free-plan replacement |
| --- | --- |
| Organisation trail into a log archive account | One multi-Region trail in the account, with log file validation, into a KMS-encrypted, versioned, TLS-only bucket. Only `shipsure-admin` can delete from the bucket, and the permissions boundary denies deletes to every other role |
| GuardDuty | EventBridge rules on CloudTrail send an alert by email (SNS) when: the root user signs in; someone signs in to the console without MFA;  IAM users, keys, policies or roles change outside CI; CloudTrail or Config is stopped; a security group opens to 0.0.0.0/0; KMS key deletion is scheduled |
| Security Hub (CIS, FSBP) | Checkov's CIS and AWS checks block merge in CI (already in place, decision 0024). A small set of AWS Config managed rules runs: root MFA, no root access keys, S3 public access blocked, RDS encrypted, RDS not public, CloudTrail on, EBS encryption on, restricted SSH |
| IAM Access Analyzer | Access Analyzer **policy validation** (free on this plan) runs in CI against every IAM policy OpenTofu writes. Findings of type error or security warning block the merge |
| Budget action as an SCP | A budget action attaches a deny policy (`shipsure-budget-brake`) to the deploy roles at 100% of the monthly budget. The policy refuses creating ALBs, RDS instances, VPC endpoints, NAT gateways and ECS services |

### Budget

- The money is the Free plan credits: **USD 100 certain**, up to USD 200. They must last until the plan ends, six months after sign-up, so assume about **USD 15 a month**.
- The monthly AWS budget becomes **USD 15** of actual usage. Credits are not counted, so the alerts show what is really being spent. Alerts go to the owner at 50%, 80% and 100%, and the brake engages at 100%. This replaces the USD 60 in decision 0013 while the account is on the Free plan.
- **staging** is still created, tested and destroyed by the pipeline. Merges are coalesced, so at most one staging run is queued at a time. **dev** runs only on request. The reaper stays.
- The updated estimate is in [phase-0-cost.md](../phases/phase-0-cost.md), section "Free plan (decision 0029)".

### Checkpoints the owner must decide

1. **About five months after sign-up**, or when the credits drop below USD 25, whichever comes first, the owner chooses one of:
   - upgrade this account to the Paid plan (the remaining credits carry over);
   - let it close.

   The agent records the sign-up date in `private/aws-accounts.md` and raises this in `CURRENT_MILESTONE.md` a month ahead.
2. **Before anything real goes on AWS**, Shipsure moves back to the multi-account organisation in decision 0008. "Real" means any customer code, any real customer data, or a production environment. In plan terms that is before Phase 2's `wl-prod`, before spikes that run untrusted code outside a throwaway setup, and before Phase 4's `cp-prod`. That move is a stop point: it ends the Free plan's credits. A new decision note then supersedes this one.

### What does not change

The code still never names an account structure. The `Provider` trait, OpenTofu modules, the deploy pipeline, image signing (decision 0028), and two layers per environment (decision 0025) stay as they are. Only the account wiring changes, plus the controls that depended on Organizations. Every hard rule in `AGENTS.md` §3 still holds for the demo, except account-level tenant separation (rule 6). That rule has no tenants to separate until Phase 2, and checkpoint 2 restores it before then.

## Consequences

- **Weaker than the brief, on purpose and for now:**
  - No account boundary between the CI roles, the environments and the logs. A stolen admin session could erase the trail; the boundary policies and the alerts make that harder, not impossible.
  - No managed threat detection.
  
  The threat model records each of these: TM-019, TM-032, TM-034, TM-035 and TM-044 are updated in this change.
- **The Phase 0 gate changes:**
  - "Security Hub shows no unaddressed critical or high finding" becomes "Checkov passes on every pull request, Access Analyzer policy validation passes, and every AWS Config rule in the table above is compliant".
  - "No long-lived cloud key exists anywhere" stays, proven by the credential report.
- **The Phase 0 spikes adapt:**
  - S3 (worker apply and destroy of a per-app stack) runs in a throwaway VPC in this account and is destroyed after the spike. TM-005 is weakened for the spike only.
  - S2 checks AgentCore Runtime in `eu-north-1` in this account.
- **Code that must change:**
  - The `infra/bootstrap` stack: it now manages one account, not an organisation.
  - The `platform-base` and `platform-runtime` provider wiring: no cross-account role.
  - `deploy.yml`: no role chaining.
  - CI plan jobs: they run only once the new account is configured (the repository variable `AWS_ACCOUNT_READY`).
  
  This change edits only the CI condition. The infrastructure code is rewritten in its own pull request after this note is accepted (milestone M0.5 again).
- **Lost with the old account, to be redone:** the state bucket, the OIDC roles, the base layers, and the GitHub environment secrets that point at the old accounts. The pull requests and code are unaffected.

## Open checks (first apply in the new account)

- ~~Fargate tasks start on the Free plan~~ Confirmed 2026-12-19 (staging run 6).
- ~~A CloudFront-scoped WAF web ACL can be created in `us-east-1`~~ Refused; the web ACL moved to the ALB (decision 0030). CloudFront distributions and VPC origins work (confirmed 2026-12-19).
- **Found 2026-12-19:** the Free plan refuses a third RDS instance (`InstanceQuotaExceeded`), although the account quota shows 40. Dev and staging can run together; a restore-drill copy needs the other environment to be down.
- ~~`aws login` works~~ Confirmed 2026-12-19: `aws login` gives `AccountFullAccessRole` credentials.
- Whether AWS's own organisation applies policies that block anything Shipsure needs. This shows up as an explicit deny on the first apply.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| A new organisation on the Paid plan, as before | Costs the credits, which is what the owner wants to avoid |
| Free plan account with "advanced features" activated (adds Identity Center, GuardDuty, Security Hub) | It cannot be undone, and AWS's pages disagree on what happens to the credits when it is activated. Revisit if AWS confirms the credits survive |
| One IAM user with MFA (the first draft of this note) | Not possible: the "new" sign-up flow gives IAM users no console sign-in, so `aws login` cannot work for them. Not needed either: the AWS-managed role covers it |
| Root user for daily work | Breaks CIS and the brief |
| Separate free accounts for dev and staging | Each would need its own sign-up and payment details, and the free plan is for new customers only |
