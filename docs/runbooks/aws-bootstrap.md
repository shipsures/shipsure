# Runbook: AWS bootstrap (owner, by hand)

- Milestone: M0.4. Decisions: [0008](../decisions/0008-aws-account-structure.md) (accounts), [0013](../decisions/0013-development-budget.md) (budget), [0014](../decisions/0014-region-eu-north-1.md) (region), [0016](../decisions/0016-public-repository.md) (nothing personal in the repo)
- Who: **the owner only.** Creating accounts and entering payment details are owner actions (`AGENTS.md` §10).
- Time: about 1–2 hours, plus up to 24 hours for AWS to activate the account.
- Afterwards: everything else is OpenTofu (M0.5). **No console changes outside this runbook.**

These are the only steps done by hand. They exist because something must exist before code can manage the rest: the management account, the organisation, a way for people to sign in, and the member accounts. M0.5 imports what this runbook creates into OpenTofu, so it is managed as code from then on.

## Before you start

You need:

- A payment card and a phone that can receive a call or SMS.
- A password manager.
- **Two MFA devices** for the root user: ideally a hardware security key or passkey, plus an authenticator app as backup.
- The alert address, written below as `ALERT_EMAIL` (`name@example.com` form). Each AWS account needs a unique email. Use plus-addressing: `name+aws-management@example.com` arrives in the same inbox as `name@example.com`.
- A file **outside the repository** to record account ids: `private/aws-accounts.md` in your working copy (git-ignored, decision 0017). **Never commit account ids, emails or anything from this list.**

Placeholders used below: `<ALERT>` is the local part of `ALERT_EMAIL` (before `@`), `<DOMAIN>` is the part after it.

## Step 1. Create the management account

1. Open **https://signin.aws.amazon.com/signup?request_type=register** (the link AWS's "Sign up for AWS (advanced)" guide uses). It must end in `request_type=register` and ask for a **root user email address and account name**. If it asks you to sign in with Google, Apple, GitHub or an AWS Builder ID, you are in the "new" flow (`request_type=builderId`): go back.
   - **Do not** choose "Sign up for AWS (new)". AWS documents that the new option has AWS manage the organisation's service and resource control policies ("If you want to create your own, use Sign up for AWS (advanced)"), and it has no IAM Access Analyzer and cannot remove member accounts. The brief needs our own SCPs as code and Access Analyzer.
2. Root user email: `<ALERT>+aws-management@<DOMAIN>`. Account name: `shipsure-management`.
3. Account type: **Business**, with your details.
4. Support plan: **Basic** (free).
5. Account plan: choose **Paid**. The Free plan closes the account after 6 months unless upgraded, creating an organisation in Step 3 requires a paid account anyway, and AWS Activate needs a paid account. Both plans show "up to $200 in credits"; AWS's Free Tier terms say accounts that create or join an organisation can no longer use Free Tier credits, so whether these survive Step 3 is unconfirmed. The cost estimate does not count on them.
6. Wait for the activation email ("usually takes a few minutes but can sometimes take up to 24 hours").

**Done when:** you can sign in as the root user.

## Step 2. Lock down the root user

Signed in as root:

1. **Security credentials → Multi-factor authentication:** register **both** MFA devices.
2. Confirm **no access keys** exist for the root user. Never create any.
3. **Account → Alternate contacts:** set Billing, Operations and Security to `<ALERT>+aws-contacts@<DOMAIN>`.
4. **Account → IAM user and role access to Billing information:** turn **on** (so Identity Center users can see costs).
5. In the console's Region selector, choose **Europe (Stockholm) eu-north-1**.
6. Store the root password and recovery details in the password manager. **From now on, root is used only for tasks that require it.**

**Done when:** root has two MFA devices and no access keys.

## Step 3. Create the organisation

1. Open **AWS Organizations** → **Create an organization**. Keep **all features** enabled (the default).
2. Confirm the verification email AWS sends to the management account's address.

**Done when:** Organizations shows the root and the management account.

## Step 4. Remove root credentials from member accounts

Do this **before** creating member accounts, so new accounts are created without root credentials.

1. Open **IAM → Root access management** → **Enable**.
2. Turn on both **Root credentials management** and **Privileged root actions in member accounts**.
3. Leave the delegated administrator empty for now (M0.5 decides whether the security account gets it).

**Done when:** IAM shows root access management enabled.

## Step 5. Set a safety-net budget

Until M0.5 builds the budgets in code, one budget catches surprises. M0.5 imports it into OpenTofu.

1. **Billing and Cost Management → Budgets → Create budget → Use a template → Monthly cost budget.**
2. Name: `shipsure-org-monthly`. Amount: **USD 60**.
3. Email recipient: `ALERT_EMAIL`. Add alert thresholds at **50%, 80% and 100%** of actual cost, and 100% of forecasted.
4. **Cost Anomaly Detection:** open it once so AWS creates the default monitor; add `ALERT_EMAIL` as the alert subscriber.

**Done when:** the budget shows in the Budgets list with three alert thresholds.

*Acceptable interim:* AWS's **Zero-Spend Budget** template (alerts on any charge) also works as the safety net while nothing is built; M0.5 then creates `shipsure-org-monthly` in code and removes the zero-spend budget.

## Step 6. Set up IAM Identity Center

1. Open **IAM Identity Center** in **eu-north-1** → **Enable**. Under *Instance configuration* choose **Single-Region instance** (Europe (Stockholm)), then **Enable**.
   - Not *Multi-Region*: it replicates identity data (names, emails, assignments) to US West (Oregon), which breaks the EU-data rule (decision 0012), and it creates a customer-managed KMS key that costs money. Revisit by decision note only if more people need resilient sign-in.
   - Do this **after** Step 3, so it becomes an organisation instance.
2. Identity source: keep **Identity Center directory**.
3. **Settings → Authentication → Multi-factor authentication:**
   - Prompt users for MFA: **Every time they sign in**.
   - Users can authenticate with: **security keys and built-in authenticators**, and **authenticator apps**.
   - If a user has no registered MFA device: **Require them to register an MFA device at sign in**.
4. **Users → Add user:** your own user (for example `owner`), with `<ALERT>+aws-sso@<DOMAIN>`. Accept the invitation email, set a password, register MFA.
5. **Permission sets:**
   - `AdministratorAccess` (AWS managed policy), session duration **1 hour**.
   - `ReadOnlyAccess` (AWS managed policy), session duration **4 hours**.
6. Note the **AWS access portal URL** (Settings → Identity source, or the Dashboard). Newer instances use the form `https://ssoins-<id>.portal.<region>.app.aws`; older ones `https://d-<id>.awsapps.com/start`. It is not secret, but keep it in `private/aws-accounts.md`, not the repo. Bookmark it: this is where you sign in from now on.

**Done when:** you can sign in to the access portal as your Identity Center user with MFA.

## Step 7. Create organisational units and member accounts

In **AWS Organizations → AWS accounts**:

1. Create organisational units under Root:

   | OU | Holds |
   | --- | --- |
   | `Security` | `log-archive`, `security` |
   | `Platform` | `cp-dev`, `cp-staging` (later `cp-prod`, Phase 4) |
   | `Workloads` | `wl-dev` (later `wl-prod`, Phase 2; dedicated accounts get their own OU in Phase 5) |

2. **Add an AWS account → Create an AWS account**, five times, then move each into its OU:

   | Account name | Email | OU |
   | --- | --- | --- |
   | `shipsure-log-archive` | `<ALERT>+aws-log-archive@<DOMAIN>` | Security |
   | `shipsure-security` | `<ALERT>+aws-security@<DOMAIN>` | Security |
   | `shipsure-cp-dev` | `<ALERT>+aws-cp-dev@<DOMAIN>` | Platform |
   | `shipsure-cp-staging` | `<ALERT>+aws-cp-staging@<DOMAIN>` | Platform |
   | `shipsure-wl-dev` | `<ALERT>+aws-wl-dev@<DOMAIN>` | Workloads |

   Leave the IAM role name as AWS suggests (`OrganizationAccountAccessRole`). M0.5 reviews and restricts it.

   **Do not create `cp-prod` or `wl-prod` yet** (decision 0008: Phase 4 and Phase 2).

   **Account quota.** A new organisation may allow only **5 accounts in total** (management included). If creation fails with "You have exceeded the allowed number of AWS accounts", either request an increase (console Region **US East (N. Virginia)** → **Service Quotas → AWS Organizations → Maximum number of accounts → Request increase at account level**, value 10) or stop at four members and follow [decision 0022](../decisions/0022-four-member-accounts-for-now.md).

3. Record each account's **12-digit id** in `private/aws-accounts.md`. Not in the repository.

**Done when:** six accounts (management plus five) are listed, each in its OU.

## Step 8. Give yourself access to every account

In **IAM Identity Center → AWS accounts**: select all six accounts → **Assign users or groups** → your user → permission sets `AdministratorAccess` and `ReadOnlyAccess`.

M0.5 replaces this broad assignment with narrower permission sets managed in code.

## Step 9. Sign in from the terminal

In the repository folder (the AWS CLI is pinned in `mise.toml`):

```bash
mise install
aws configure sso
```

Answer: session name `shipsure`, start URL = your access portal URL, region `eu-north-1`, scope default. Pick the **management** account and **ReadOnlyAccess**, CLI region `eu-north-1`, output `json`, profile name `shipsure-mgmt-ro`.

Repeat `aws configure sso` for each account with ReadOnlyAccess, using profile names `shipsure-<account>-ro` (for example `shipsure-cp-dev-ro`). Then:

```bash
aws sso login --sso-session shipsure
aws sts get-caller-identity --profile shipsure-mgmt-ro
```

These profiles live in `~/.aws/config` on your machine; the sign-in uses short-lived credentials and never creates access keys.

**Done when:** `get-caller-identity` returns your Identity Center role in the management account.

## Step 10. Hand back to the agent

Tell the agent the runbook is done. The agent then runs these **read-only** checks with `shipsure-mgmt-ro` and records the results (without account ids) in the M0.4 notes:

| Check | Command | Expected |
| --- | --- | --- |
| Organisation exists, all features | `aws organizations describe-organization` | `FeatureSet: ALL` |
| Six accounts, active | `aws organizations list-accounts --query 'Accounts[].[Name,Status]'` | 6 × `ACTIVE` |
| OUs | `aws organizations list-organizational-units-for-parent --parent-id <root-id>` | `Security`, `Platform`, `Workloads` |
| Root credentials management on | `aws iam list-organizations-features` | `RootCredentialsManagement`, `RootSessions` |
| Management root has MFA, no keys | `aws iam get-account-summary` | `AccountMFAEnabled: 1`, `AccountAccessKeysPresent: 0` |
| No IAM users | `aws iam list-users` | empty |
| Identity Center instance | `aws sso-admin list-instances --region eu-north-1` | one instance |
| Safety-net budget | `aws budgets describe-budgets --account-id <mgmt-id>` | `shipsure-org-monthly`, 60 USD |

## What not to do

- Do not create IAM users or access keys anywhere, ever.
- Do not turn on GuardDuty, Security Hub, Config, CloudTrail or anything else by hand: M0.5 does it in code. (Exception: the budget in Step 5.)
- Do not run anything in the management account beyond Organizations, Identity Center and billing.
- Do not paste account ids, emails, the access portal URL or any credential into chat or the repository.

## If something goes wrong

- **Activation takes longer than 24 hours:** contact AWS Support from the sign-in page (Basic support covers account and billing issues).
- **Lost root MFA:** use the second registered device; if both are lost, follow AWS's root MFA recovery, which verifies the email and phone.
- **An account was created in the wrong OU:** move it in Organizations; nothing else depends on OUs yet.
- **A member account was created with the wrong email:** fix it in the account settings via the management account before M0.5.
