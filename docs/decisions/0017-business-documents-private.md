# 0017. Business documents stay out of the public repository

- Status: Accepted
- Date: 2026-12-18
- Deciders: owner
- Plan sections affected: `01`, `17`, `20`, `21`, `22` (moved), `BUILD_PLAN.md`

## Context

The platform repository is public ([0016](0016-public-repository.md)). Some plan sections are business strategy rather than engineering: positioning and competitors, tiers and pricing ideas, proposed additions, risks, warranty thinking and market sources.

## Decision

- These live in git-ignored `private/` in the owner's working copy, never in the repository:
  - `private/plan/01-product-summary-and-positioning.md`
  - `private/plan/17-tiers-billing-and-cost-control.md`
  - `private/plan/20-proposed-additions.md`
  - `private/plan/21-open-decisions-and-risks.md` (risks and commercial recommendations)
  - `private/plan/22-sources-and-references.md`
  - `private/archive/` (the original plan and brief)
- The live **status** of every owner decision moves to the public `docs/decisions/README.md`, without commercial details.
- Engineering facts that a public section needs from a private one are restated in the public section or in a decision note (for example, the in-scope additions in [0009](0009-proposed-additions-in-scope.md)).
- `scripts/check-docs.sh` fails if a public file links into `private/`.

## Consequences

- `private/` has no backup through git. The owner should keep a copy elsewhere (for example a private repository or cloud drive). A private repository in the free organisation is fine for documents, since they need no branch protection.
- Agents on another machine will not have these files and must ask the owner when a task needs them.
