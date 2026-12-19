# 0021. Create the management account with "Sign up for AWS (advanced)"

- Status: Superseded by [0029](0029-demo-build-one-free-account.md)
- Date: 2026-12-18
- Deciders: agent, under the approved M0.4 milestone (owner performs it)
- Plan sections affected: none (implements [0008](0008-aws-account-structure.md))

## Context

AWS now offers two sign-up paths (AWS Account Management guide, "Compare sign-up options", read 2026-12-18):

- **Sign up for AWS (new)** creates an organisation and a first project automatically, opts in to IAM Identity Center, and "AWS manages the organization management policies including the resource control policies (RCPs) and the service control policies (SCPs). If you want to create your own, use Sign up for AWS (advanced)." It also offers no IAM Access Analyzer and cannot remove a member account from the organisation.
- **Sign up for AWS (advanced)** creates a standalone account with a root user; the owner then creates the organisation.

## Decision

Use **Sign up for AWS (advanced)**. The brief requires our own SCPs managed as code (§5, §7 Phase 0 step 5), IAM Access Analyzer (§5 Detection), and removable member accounts (plan §13: handoff of dedicated accounts by removing them from the organisation).

Choose the **Paid** account plan at sign-up: the Free plan closes after 6 months unless upgraded, and creating the organisation requires a paid account anyway. Both plans advertise up to USD 200 in credits; whether they survive creating an organisation is unconfirmed, so the accepted cost estimate does not rely on them.

The steps are in `docs/runbooks/aws-bootstrap.md`.
