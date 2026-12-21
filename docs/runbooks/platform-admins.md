# Runbook: platform admins and tester invitations

Decision 0037. Only platform admins with an authenticator app can invite testers. An admin without an app is refused, even if they are in the `admins` group.

## Become a platform admin (owner, once per environment)

1. **Get an account.** Create your user in the pool if you have none:
   ```bash
   pool=$(mise exec -- env AWS_PROFILE=shipsure-demo aws cognito-idp list-user-pools --max-results 60 \
     --query "UserPools[?Name=='shipsure-staging'].Id | [0]" --output text)
   mise exec -- env AWS_PROFILE=shipsure-demo aws cognito-idp admin-create-user --user-pool-id "$pool" \
     --username <your email> --user-attributes Name=email,Value=<your email> Name=email_verified,Value=true
   ```
   Cognito emails you a temporary password.
2. **Set a permanent password.** Sign in once on the web sign-in page while staging is up:
   ```bash
   gh workflow run deploy -f environment=staging -f keep_hours=1
   ```
3. **Set up the authenticator app and join `admins`:**
   ```bash
   mise exec -- env AWS_PROFILE=shipsure-demo scripts/admin-mfa.sh staging <your email>
   ```
   The script asks for your password, shows a setup key for your authenticator app, checks one code, and adds you to the group. It uses the `admin-setup` app client, which cannot call the API, and signs that session out at the end.

   Every later sign-in asks for a code from the app.

## Invite a tester

Sign in, open **Administration** (`/admin`), enter the tester's email and choose **Invite**. Cognito sends them an email with a temporary password (from the default Cognito sender, at most 50 a day).

- Each invitation is recorded in `platform_audit_events`.
- An address that already has an account gets no email. The page says so.

## Remove an admin or a tester

- **Remove an admin:**
  ```bash
  aws cognito-idp admin-remove-user-from-group --user-pool-id "$pool" --username <email> --group-name admins
  ```
- **Remove a tester:**
  ```bash
  aws cognito-idp admin-delete-user --user-pool-id "$pool" --username <email>
  ```
  Their workspace memberships stay until an owner removes them. With no account, they cannot sign in.

## When it fails

| What you see | Why | What to do |
| --- | --- | --- |
| The admin page says the service is unavailable | The API cannot reach Cognito, or the permissions boundary is not applied yet | Check that the `bootstrap-apply` workflow ran after the change, then check the API logs for `admin status lookup failed` |
| The admin page refuses you | You are not in `admins`, or you have no authenticator app | Rerun `scripts/admin-mfa.sh` |
| The script says "asked for SOFTWARE_TOKEN_MFA" | An app is already set up | Nothing to do. To replace the app, run `aws cognito-idp admin-set-user-mfa-preference --software-token-mfa-settings Enabled=false …` and run the script again |
