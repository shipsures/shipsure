# 0019. A separate GitHub identity for the agent's pull requests

- Status: Accepted: option A (owner, 2026-12-18)
- Date: 2026-12-18
- Deciders: owner

## Context

The brief says the agent never pushes to main, opens pull requests, and that pull requests touching critical areas wait for the owner's review, enforced by `CODEOWNERS`. Today the agent works through the owner's own GitHub login. GitHub does not let a pull request's author approve it, so a rule requiring the owner's approval would block every pull request the agent opens.

The `protect-main` ruleset (created 2026-12-18) therefore requires pull requests, linear history and squash merges, blocks force pushes and deletion, and has no bypass, but requires **0 approvals** and no code-owner review for now. A direct push to main was tested and refused.

## Options

**A. A GitHub App for the agent (recommended).** A small app installed only on `shipsures/shipsure` with contents and pull-request write access. The agent opens pull requests as the app; the owner approves them. Short-lived tokens, no extra seat, and the same mechanism the product's own GitHub App uses later.

**B. A machine user.** A second GitHub account that is an organisation member. Simpler to set up, but it is a full account with a long-lived token, which the brief's security rules discourage, and it is a seat on paid plans.

**C. Keep 0 approvals until Phase 3.** Cheapest now, but the brief's "waits for the owner's review, enforced by `CODEOWNERS`" is not enforced until then. The owner reviews by convention only.

## Decision

**Option A: the `shipsures-agent` GitHub App** (app id 6284326), created 2026-12-18 through the manifest flow and installed on `shipsures/shipsure` only.

- Permissions: contents write, pull requests write, workflows write, checks read, metadata read. No webhook, no events.
- The agent opens every pull request as `shipsures-agent[bot]`, using `scripts/agent-gh-token.sh`, which mints an installation token that lasts at most one hour and reaches this one repository.
- Commits the agent makes are authored as `shipsures-agent[bot] <370733489+shipsures-agent[bot]@users.noreply.github.com>`.
- The app's private key is in the **macOS Keychain** on the owner's machine (service `shipsure-agent-github-app-key`), never in a file, the repository, a log or a prompt. The non-secret app id is in `~/.config/shipsure/agent-app.json`. This is a developer-machine credential; if the agent later runs in CI or the cloud, the key moves to Secrets Manager under a new note. The brief's "secrets only in Secrets Manager" applies to the platform's own secrets, which do not exist yet.
- Ruleset `protect-main` now requires **1 approval**, **code-owner review**, approval of the latest push, resolved review threads, linear history and squash merges; no bypass. `.github/CODEOWNERS` names the owner for every path.
- The owner's GitHub login is never used to open or approve the agent's pull requests.

## Consequences

- The owner cannot merge a pull request they open themselves without a second approver. Owner changes go through the agent, or the owner asks for a decision note if that becomes a problem.
- Rotating the key: generate a new key in the app settings, store it in the Keychain under the same service name, delete the old key in GitHub.
