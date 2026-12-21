# 0040. App repositories in a free GitHub organisation, public for now (M1.5)

- Status: Proposed (accepted when the owner merges the pull request that adds this note)
- Date: 2026-12-21
- Deciders: owner (the plan choice, 2026-12-21)
- Amends: `docs/plan/09-git-and-github-integration.md` (repositories are public during the tester phase); `docs/phases/phase-1-plan.md` M1.5

## Context

M1.5 needs GitHub itself to refuse direct pushes to `main` and force-pushes to `work/*` in every app repository (TM-051).

GitHub offers rulesets and branch protection on private repositories only with GitHub Team or higher, about USD 4 per member a month. On the free plan they work only on public repositories ([About rulesets](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/about-rulesets)).

The owner wants the build to stay free (0033) and chose a free organisation with public repositories for now.

## Decision

1. **Public repositories.**
   - `shipsures-apps` is on the free plan, and its repositories are **public** while only invited testers build apps.
   - Testers are told before they build anything that their app's code is public (M1.7 adds the notice to the builder).
   - Nothing secret ever goes into a repository. The templates hold no secrets, and app secrets live in the secret store (hard rule 15).
   - Before the private beta (Phase 4), the organisation moves to GitHub Team and repositories become private. That is a decision note with the owner.
2. **The App** `shipsure-platform` is installed on all repositories of `shipsures-apps`, with:
   - Administration, Contents, Pull requests, Checks and Commit statuses set to read and write;
   - Metadata read-only;
   - the webhook inactive until the platform has a fixed address.

   The private key is in Secrets Manager (`shipsure-<env>-github-app`), and only the worker's task role reads it, at run time. It is never in a container's environment, so the task execution role never sees it.
3. **Repositories.** When a project is created, the API queues a `project.repository` job in the same transaction. The worker then:
   1. creates `<slug>-<last 8 characters of the project id>`;
   2. commits the composed templates in one commit: the backend template at the root and the chosen frontend in `frontend/`; the manifest gets the slug and `web.kind`; the SDK is pinned to the platform commit;
   3. applies two rulesets with no bypass actors:
      - on `main`: no deletion, no force-push, and changes only through a pull request;
      - on `work/**`: no deletion, no force-push;
   4. marks the project `ready`.

   Every step is safe to repeat.
4. **Tokens.** Every call uses an installation token limited to what it needs:
   - creating a repository needs `administration` on the installation;
   - setting one up needs `administration` and `contents` on that repository;
   - the sandbox gets `contents` on its own repository and nothing else (TM-048).

   Tokens expire within the hour.
5. **Webhooks.** `POST /v1/webhooks/github` checks the HMAC-SHA256 signature over the raw body and records each delivery id once. A replay is acknowledged but not processed again (TM-014). Without a stored secret it refuses everything. The gate acts on deliveries from Phase 3.
6. **The deploy proves it against the real organisation** (`scripts/runtime-github-check.sh`):
   - IAM's policy simulator shows that only the worker role may read the App key. The deploy role gets `iam:SimulatePrincipalPolicy` on this environment's runtime roles.
   - Then a one-off task with the worker's role creates and protects a throwaway repository, and with a sandbox token:
     - pushes a work branch (allowed);
     - pushes to `main` (refused);
     - force-pushes the work branch (refused);
     - touches a second repository (refused).

     Both repositories are deleted afterwards.

## Consequences

- Tester apps' code is public until the move to GitHub Team. A tester who needs privacy waits for it.
- Until the owner stores the App key, repository jobs wait in the queue and the deploy's GitHub step fails with a clear message.
- The GitHub client is its own crate (`crates/github`), separate from the cloud provider crates. No AWS SDK is used outside `crates/providers/aws`.
