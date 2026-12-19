# Runbook: AWS bootstrap (owner, by hand)

- Milestone: M0.4 (redone 2026-12-19). Decisions:
  - [0029](../decisions/0029-demo-build-one-free-account.md): one standalone account on the Free plan, no organisation;
  - [0014](../decisions/0014-region-eu-north-1.md): region;
  - [0016](../decisions/0016-public-repository.md): nothing personal in the repository.
- Who: **the owner only.** Creating the account and entering payment details are owner actions (`AGENTS.md` §10).
- Time: about 1 hour, plus up to 24 hours for AWS to activate the account.
- Afterwards: everything else is OpenTofu (M0.5). **No console changes outside this runbook.**

> The earlier version of this runbook built an AWS organisation with member accounts and IAM Identity Center. It was carried out on 2026-12-18. The owner closed that organisation on 2026-12-19, because creating it cancelled the Free Tier credits. That version is in the git history.

## Before you start

You need:

- A payment card and a phone that can receive a call or SMS. AWS asks for a card even on the Free plan.
- A password manager.
- **Two MFA devices**, ideally a passkey or hardware key plus an authenticator app as a backup.
- The alert address, written below as `ALERT_EMAIL`. It must be an address that **has never been used for an AWS account**. Plus-addressing works: `name+aws-shipsure@example.com`.
- The git-ignored file `private/aws-accounts.md` (decision 0017), where you record the account id and the sign-up date. **Never commit them.**

The Free plan and its credits are for new AWS customers only. If AWS refuses them, stop and tell the agent; do not choose the Paid plan instead.

## Step 1. Sign up on the Free plan

1. Open **https://signin.aws.amazon.com/signup?request_type=register**. It must ask for a **root user email address and an account name**.
2. Root user email: `ALERT_EMAIL`. Account name: `shipsure`.
3. Account type: **Personal** or **Business**, as fits you.
4. Account plan: **Free**. Do not choose Paid.
5. Support plan: **Basic** (free).
6. Wait for the activation email.

**Done when:** you can sign in as the root user and **Billing and Cost Management → Credits** shows the sign-up credit.

**Never do these** (each one ends the credits or cannot be undone; decision 0029):
- create or join an AWS Organization;
- set up Control Tower;
- choose "Upgrade plan";
- activate "advanced features".

## Step 2. Lock down the root user

Signed in as root:

1. **Security credentials → Multi-factor authentication:** register **both** MFA devices.
2. Check that **no access keys** exist for the root user. Never create any.
3. **Account → Alternate contacts:** set Billing, Operations and Security to `ALERT_EMAIL`.
4. **Account → IAM user and role access to Billing information:** turn it **on**, so that the administrator role can read budgets and credits.

From now on, use root only for billing and account settings.

## Step 3. Create the administrator user and the bootstrap role

This is the one IAM user decision 0029 allows. Still signed in as root, open **IAM**.

1. **Policies → Create policy → JSON**, name `shipsure-owner-self-service`:
   ```json
   {
     "Version": "2012-10-17",
     "Statement": [
       { "Sid": "OwnMfaAndPassword", "Effect": "Allow",
         "Action": ["iam:CreateVirtualMFADevice", "iam:EnableMFADevice", "iam:ResyncMFADevice",
                    "iam:ListMFADevices", "iam:GetMFADevice", "iam:DeactivateMFADevice",
                    "iam:DeleteVirtualMFADevice", "iam:ChangePassword", "iam:GetUser",
                    "iam:GetLoginProfile", "iam:GetAccountPasswordPolicy"],
         "Resource": ["arn:aws:iam::*:user/${aws:username}", "arn:aws:iam::*:mfa/*"] },
       { "Sid": "SeeMfaDeviceList", "Effect": "Allow",
         "Action": ["iam:ListVirtualMFADevices", "iam:GetAccountPasswordPolicy"], "Resource": "*" },
       { "Sid": "AssumeShipsureRolesWithMfa", "Effect": "Allow",
         "Action": "sts:AssumeRole", "Resource": "arn:aws:iam::*:role/shipsure-*",
         "Condition": { "Bool": { "aws:MultiFactorAuthPresent": "true" } } }
     ]
   }
   ```
2. **Users → Create user** `shipsure-owner`:
   - console access with a generated password;
   - attach only `shipsure-owner-self-service` and the AWS managed policy `SignInLocalDevelopmentAccess`, which lets `aws login` work (AWS CLI guide, "Login for AWS local development using console credentials");
   - **do not create access keys**, now or later.
3. Register **both** MFA devices for `shipsure-owner`:
   - Find the sign-in address: **IAM → Dashboard → "Sign-in URL for IAM users in this account"**. It looks like `https://<ACCOUNT_ID>.signin.aws.amazon.com/console`. Alternatively, on the normal sign-in page, choose **IAM user** and enter the account id.
   - Sign out of root, or use a private browser window, and sign in there as `shipsure-owner` with the generated password. Set a new password if asked.
   - Top right: **shipsure-owner → Security credentials → Multi-factor authentication (MFA) → Assign MFA device**. Add the passkey or security key, then repeat for the authenticator app.
   - Sign out and back in to check that it asks for MFA.
4. Back as root, **Roles → Create role** `shipsure-bootstrap`:
   - Trusted entity: **AWS account → This account**, with **Require MFA** ticked.
   - Permissions: `AdministratorAccess`.
   - Maximum session duration: 1 hour.
   
   The role is used for the first apply only. M0.5 replaces it with `shipsure-admin` and `shipsure-readonly` and deletes it.

**Done when:** you can sign in to the console as `shipsure-owner` with MFA and switch to the role `shipsure-bootstrap`.

## Step 4. Sign in from the terminal

```bash
aws login --profile shipsure-owner          # opens the browser; sign in as shipsure-owner with MFA
aws sts get-caller-identity --profile shipsure-owner
```

Add the bootstrap profile to `~/.aws/config` (your own machine only, never the repository). Replace `<ACCOUNT_ID>` and `<MFA_DEVICE>`:

```ini
[profile shipsure-bootstrap]
role_arn = arn:aws:iam::<ACCOUNT_ID>:role/shipsure-bootstrap
source_profile = shipsure-owner
mfa_serial = arn:aws:iam::<ACCOUNT_ID>:mfa/<MFA_DEVICE>
region = eu-north-1
```

```bash
aws sts get-caller-identity --profile shipsure-bootstrap   # asks for an MFA code
```

The old `shipsure-*-ro` and `shipsure-*-admin` SSO profiles in `~/.aws/config` point at closed accounts and can be removed. Leave the other project's profiles alone.

## Step 5. Record and hand back

In `private/aws-accounts.md`, write down:
- the account id;
- the **sign-up date**. The Free plan ends six months later, and the owner must decide on an upgrade about a month before;
- the credit balance shown under Credits.

Then tell the agent. The agent checks the following with read-only commands (profile `shipsure-bootstrap`) and then starts M0.5:

| Check | Command | Expect |
| --- | --- | --- |
| Not in an organisation | `aws organizations describe-organization` | `AWSOrganizationsNotInUseException` |
| Root has MFA, no keys | `aws iam get-account-summary` | `AccountMFAEnabled: 1`, `AccountAccessKeysPresent: 0` |
| Exactly one IAM user, no keys | `aws iam list-users`, `aws iam list-access-keys --user-name shipsure-owner` | `shipsure-owner` only; no keys |
| The user has MFA | `aws iam list-mfa-devices --user-name shipsure-owner` | 2 devices |
| Bootstrap role requires MFA | `aws iam get-role --role-name shipsure-bootstrap` | trust condition `aws:MultiFactorAuthPresent` |
| Region works | `aws ec2 describe-availability-zones --region eu-north-1` | 3 zones |

## If something goes wrong

- **AWS offers only the Paid plan, or no credits:** stop. Tell the agent before choosing anything.
- **`aws login` is not recognised:** the AWS CLI is older than 2.32. Run `mise install` in the repository; it pins a newer CLI.
- **Assuming `shipsure-bootstrap` is denied:** check that the profile has `mfa_serial` and that the role's trust requires MFA. Do not remove the MFA condition.
- **You lose both MFA devices for `shipsure-owner`:** sign in as root, remove the user's MFA devices, and register new ones.
