## Git and GitHub integration

Every app is one GitHub repository from its first commit, and GitHub’s branch protection enforces the gate. Nobody can merge to the main branch without the platform’s checks: not the agent, and not the customer’s own developers.

### Where repositories live

> **Amended 2026-12-21** ([0033](../decisions/0033-phase-1-free-build.md)): the platform's organisation for app repositories is a separate GitHub organisation (working name `shipsures-apps`), not the one that holds the platform repository. The platform GitHub App is installed only there.
>
> **Amended 2026-12-21** ([0040](../decisions/0040-app-repositories-on-github.md)): while only invited testers build apps, the organisation is on GitHub's free plan and app repositories are **public**, because rulesets on private repositories need GitHub Team. They become private before the private beta.

| Tier | Repository location | Customer needs a GitHub account |
| --- | --- | --- |
| Lower tiers | A private repository in an organisation the platform owns | No |
| Higher tiers | A private repository in the customer’s own account or organisation | Yes |

Both use the same GitHub App. Upgrading a tier transfers the repository to the customer’s account. The platform keeps no second copy of the code, so there is nothing to keep in sync.

### Branches and change requests

- `main` is what runs in production.
- `work/<session-id>` branches hold the agent’s checkpoints.
- A change request is a pull request from a working branch into `main`.
- The platform merges with a squash commit whose message carries the change request ID.

### Branch protection on main

- No direct pushes.
- Required status check `platform/gate`, set by the gate.
- Required status check `platform/sign-off`, set when a reviewer signs off or when the gate marks the change low risk.
- The rules apply to administrators too.
- The agent’s token can push to working branches only.

### Commits from the customer’s developers

On higher tiers a developer can push a branch and open a pull request. It passes through the same gate and, if critical, the same human review. A business can therefore move from the builder to its own team without losing the safety checks.

### GitHub App permissions

| Permission | Use |
| --- | --- |
| Repository contents, read and write | Clone, push working branches, merge |
| Pull requests, read and write | Open and update change requests |
| Checks and commit statuses, write | Report gate and sign-off results |
| Administration, write | Create repositories and set branch protection |
| Webhooks | Receive push, pull request, installation and repository events |

Tokens are minted per repository and per job, and expire within the hour.

### Handoff

A customer who leaves keeps the repository, the open SDK and modules, and a `README.md` that explains how to run and deploy the app without the platform. Easy exit is a selling point, and the roadmap tests it.

### Customers who cannot use GitHub

A self-hosted Git service is the fallback. It is not planned before public launch.
