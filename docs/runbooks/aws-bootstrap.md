# Runbook: AWS bootstrap (owner, by hand)

- Milestone: M0.4 (redone 2026-12-19). Decisions:
  - [0029](../decisions/0029-demo-build-one-free-account.md): one standalone account on the Free plan, no organisation;
  - [0014](../decisions/0014-region-eu-north-1.md): region;
  - [0016](../decisions/0016-public-repository.md): nothing personal in the repository.
- Who: **the owner only.** Creating the account and entering payment details are owner actions (`AGENTS.md` §10).
- Time: about 30 minutes.
- Afterwards: everything else is OpenTofu (M0.5). **No console changes outside this runbook.**

> The earlier version of this runbook built an AWS organisation with member accounts and IAM Identity Center. It was carried out on 2026-12-18. The owner closed that organisation on 2026-12-19, because creating it cancelled the Free Tier credits. That version is in the git history.

## Before you start

You need:

- A payment card and a phone that can receive a call or SMS. AWS asks for a card even on the Free plan.
- **Two MFA devices**, ideally a passkey or hardware key plus an authenticator app as a backup.
- The alert address, written below as `ALERT_EMAIL`. It must be an address that **has never been used for an AWS account**.
- The git-ignored file `private/aws-accounts.md` (decision 0017), where you record the account id and the sign-up date. **Never commit them.**

The Free plan and its credits are for new AWS customers only. If AWS refuses them, stop and tell the agent; do not choose the Paid plan instead.

## Step 1. Sign up on the Free plan

Done on 2026-12-19 through **"Sign up for AWS (new)"**, which uses an AWS Builder ID. A repeat would go the same way:

1. Sign up with a Builder ID, using `ALERT_EMAIL`.
2. Account plan: **Free**.
3. Wait for the activation email.

**Done when:** the console's account menu shows **Free plan status** with the credit and the days remaining.

This flow makes the account a member of an organisation that **AWS** runs. That does not cost the credits. Creating or joining an organisation of **our own** does.

**Never do these** (each one ends the credits or cannot be undone; decision 0029):
- create or join an AWS Organization of our own;
- set up Control Tower;
- choose "Upgrade plan";
- activate "advanced features".

## Step 2. Turn on MFA

1. Turn on MFA for the **Builder ID** you sign in with. Open your AWS Builder ID profile (`https://profile.aws.amazon.com`) → **Security** → **Multi-factor authentication**, and add a passkey or security key plus an authenticator app.
2. If the account menu or **IAM → Root access management** offers root sign-in for this account, register MFA for root too and check that it has no access keys.
3. **Account → Alternate contacts:** set Billing, Operations and Security to `ALERT_EMAIL`.

Do **not** create IAM users. The "new" flow gives IAM users no console sign-in, so they could only work through access keys, which the brief forbids.

## Step 3. Sign in from the terminal

Use the AWS CLI pinned in the repository (2.32 or later is needed; an older copy in `/usr/local/bin` does not know `aws login`):

```bash
mise exec -- aws login --profile shipsure-demo --region eu-north-1        # opens the browser; sign in with the Builder ID
mise exec -- aws sts get-caller-identity --profile shipsure-demo
```

Expect `assumed-role/AccountFullAccessRole/…`. The credentials last 15 minutes and refresh for up to 12 hours; run `aws login` again after that. The first OpenTofu apply (M0.5) runs with this profile, after the owner has reviewed the plan.

The old `shipsure-*-ro` and `shipsure-*-admin` SSO profiles in `~/.aws/config` point at closed accounts and can be removed. Leave the other project's profiles alone.

## Step 4. Record and hand back

In `private/aws-accounts.md`, write down:
- the account id;
- the **sign-up date**. The Free plan ends six months later, and the owner must decide on an upgrade about a month before;
- the credit balance shown under **Free plan status**.

Then tell the agent. The agent checks the following with read-only commands (profile `shipsure-demo`) and then starts M0.5:

| Check | Command | Expect |
| --- | --- | --- |
| Signed in through the managed role | `aws sts get-caller-identity` | `AccountFullAccessRole` |
| Member of AWS's organisation, not our own | `aws organizations describe-organization` | management account is another account |
| No IAM users, no keys | `aws iam list-users`, `aws iam get-account-summary` | empty; `AccountAccessKeysPresent: 0` |
| Region works | `aws ec2 describe-availability-zones --region eu-north-1` | 3 zones |

## If something goes wrong

- **`aws login` says "invalid choice":** the CLI is older than 2.32. Use `mise exec -- aws …` in the repository.
- **AWS asks you to upgrade, or the credits disappear:** stop and tell the agent before you click anything.
- **A first apply fails with an explicit deny from an organisation policy:** that policy belongs to AWS's organisation, not ours. Stop; the agent records it and finds another way, or asks.
