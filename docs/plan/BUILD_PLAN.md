# Shipsure: AI app builder with human sign-off: build plan

Dec 18, 2026 · @Adrien

This is the index of the product plan. Each section lives in its own file so a session loads only what its milestone needs. The plan follows `docs/BRIEF.md`, which wins wherever the two disagree. Sections the brief or the owner changed carry a **Rewritten** or **Amended** line linking to a decision note; the rest is the original wording. 

| # | Section | Read it when you work on |
| --- | --- | --- |
| 00 | [How to use this document](00-how-to-use-this-document.md) | Weights (Decided / Recommended / Open), terms |
| 01 | Product summary and positioning | *Private* (decision 0017): kept by the owner; ask if a task needs it |
| 02 | [Principles and hard rules](02-principles-and-hard-rules.md) | **Always**: the 15 hard rules |
| 03 | [System overview](03-system-overview.md) | Components, life of a change, change-request states |
| 04 | [Technology choices](04-technology-choices.md) | Stack (amended) |
| 05 | [App manifest](05-app-manifest.md) | `crates/manifest`, `platform.yaml`, capability catalog |
| 06 | [Cloud provider layer](06-cloud-provider-layer.md) | `crates/providers`, conformance tests, OpenTofu per-app module |
| 07 | [Generated app template](07-generated-app-template.md) | `templates/`, protected paths, pre-built modules, platform SDK |
| 08 | [Builder: chat, agent and build sandbox](08-builder-chat-agent-and-build-sandbox.md) | `apps/web` builder, `apps/agent-runner`, sandboxes, model proxy |
| 09 | [Git and GitHub integration](09-git-and-github-integration.md) | GitHub App, branch protection, status checks |
| 10 | [Safety gate](10-safety-gate.md) | `crates/gate`: tiers, rules, scanners, classifier, decision record |
| 11 | [Human review, sign-off and warranty](11-human-review-sign-off-and-warranty.md) | Reviewer portal, sign-off record, checklists |
| 12 | [Deploy pipeline, rollback and databases](12-deploy-pipeline-rollback-and-databases.md) | Worker deploy jobs, expand-then-contract, snapshots |
| 13 | [Hosting models, isolation and regions](13-hosting-models-isolation-and-regions.md) | Isolation layers, isolation tests, dedicated/own-cloud |
| 14 | [Email, SMS and domains](14-email-sms-and-domains.md) | SES tenants, SMS registration, custom domains |
| 15 | [Secrets and API keys](15-secrets-and-api-keys.md) | Secure field, write-only control plane, injection |
| 16 | [Platform data model and API](16-platform-data-model-and-api.md) | `crates/db` schema, RLS, API surface, webhooks |
| 17 | Tiers, billing and cost control | *Private* (decision 0017): kept by the owner; ask if a task needs it |
| 18 | [Security, audit and operations](18-security-audit-and-operations.md) | Threat table, launch security checklist, audit log, monitoring |
| 19 | [Build roadmap](19-build-roadmap.md) | **Scope and gate of every phase** (status in `docs/phases/ROADMAP.md`) |
| 20 | Proposed additions | *Private* (decision 0017): kept by the owner; ask if a task needs it |
| 21 | Open decisions and risks | *Private* (decision 0017): kept by the owner; ask if a task needs it |
| 22 | Sources and references | *Private* (decision 0017): kept by the owner; ask if a task needs it |

## Rules for this folder

- Change the plan only to apply an Accepted decision note, and mark the change with an `> **Amended YYYY-MM-DD**` (or **Rewritten**) line linking to the note.
- Never edit `private/archive/`, and never commit anything under `private/` (decision 0017).
