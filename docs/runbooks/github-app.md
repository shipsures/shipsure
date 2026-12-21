# Runbook: the platform GitHub App

The App `shipsure-platform` (decision 0040) creates a repository per project in the `shipsures-apps` organisation, from the templates. The owner created the organisation and the App on 2026-12-21, with these settings:
- repository permissions: Administration, Contents, Pull requests, Checks and Commit statuses set to read and write; Metadata read-only;
- installed on all repositories;
- webhook inactive.

The App id and installation id are not secret. The private key is. It lives only in Secrets Manager, and only the worker's task role can read it. The deploy proves that with IAM's policy simulator.

## Store the App key (once per environment, after the M1.5 merge)

The `platform-base` workflow creates two empty secrets: `shipsure-<env>-github-app` and `shipsure-<env>-github-webhook`.

1. **Store the key.** Use the `.pem` file GitHub gave you, with your own AWS sign-in:
   ```bash
   cd ~/Downloads   # wherever the .pem is
   python3 -c 'import json,sys; print(json.dumps({"app_id": 6330462, "installation_id": 195713174, "private_key": open(sys.argv[1]).read()}))' shipsure-platform.*.pem > /tmp/github-app.json
   mise exec -- env AWS_PROFILE=shipsure-demo aws secretsmanager put-secret-value \
     --secret-id shipsure-staging-github-app --secret-string file:///tmp/github-app.json
   rm /tmp/github-app.json
   ```
2. **Keep or delete the `.pem` file.** Secrets Manager holds the copy the platform uses. If you keep the file, keep it in your password manager, never in a repository.
3. **Check it.** Run a deploy:
   ```bash
   gh workflow run deploy -f environment=staging
   ```
   The step "GitHub App check (M1.5)" must pass. It creates a throwaway repository named `platform-check-…` and deletes it again.

## Turn on webhooks (later)

Staging gets a new address on every deploy, so the App's webhook stays inactive until the platform has a fixed address. When it does:
1. Generate a secret: `openssl rand -hex 32`.
2. Store it in `shipsure-<env>-github-webhook`.
3. In the App's settings, set:
   - the webhook URL to `https://<address>/v1/webhooks/github`;
   - the same secret;
   - **Active**.

Until a secret is stored, the API refuses every delivery.

## Rotate the key

In the App's settings, generate a new private key and store it as above. Redeploy so the worker reads the new one, then delete the old key in GitHub.

## When it fails

| What you see | Why | What to do |
| --- | --- | --- |
| The deploy says "the GitHub App key is not stored yet" | The secret has no value | Do "Store the App key" above, then run the deploy again |
| "role api: … allowed, expected implicitDeny" | A policy gives another role the App key | Stop. Find the policy that grants it (IAM, `shipsure-<env>-api`) and remove it |
| "GitHub check failed" with `main_push_refused: false` | The rulesets did not apply | Check the organisation's plan (rulesets need public repositories on the free plan, decision 0040) and the App's Administration permission |
| A project stays "pending" | The worker cannot reach GitHub or has no key | Look in the worker log (`/shipsure/<env>/worker`) for `repository` lines |
| A `platform-check-…` repository is left in the organisation | A check run stopped half way | Delete it in GitHub. It holds only template files |
