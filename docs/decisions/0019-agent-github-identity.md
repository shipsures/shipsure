# 0019. A separate GitHub identity for the agent's pull requests

- Status: **Proposed: needs the owner's choice**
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

Pending the owner. When A or B is in place: set `required_approving_review_count` to 1, turn on `require_code_owner_review`, and add the CI status checks (M0.7) to the ruleset.
