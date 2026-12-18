## How to use this document

> **Rewritten 2026-12-18.** `docs/BRIEF.md` wins wherever it disagrees with this plan, and this plan has been rewritten to follow it. Each changed section carries a "Rewritten" or "Amended" line linking to its decision in `docs/decisions/`. The untouched original is in the owner's private copy (`private/archive/`, not in the repository).

This is the build specification for an AI app builder in which a human engineer signs off on every safety-critical change before it reaches production. It is written for a coding agent that builds the platform in small, verifiable steps, with Adrien as owner, developer and first reviewer. The platform is built for the Swedish market first ([0012](../decisions/0012-swedish-market-first.md)).

Each statement in this document carries one of three weights:

- **Decided**: the owner has stated it. Build it as written.
- **Recommended**: the default until the owner says otherwise. Build it, and name it in the milestone summary.
- **Open**: listed under “Open decisions and risks”. Stop and ask before building anything that depends on it.

### Rules for the building agent

The working rules are in `AGENTS.md` at the repository root, which condenses `docs/BRIEF.md` §2–9. In short:

1. Build in the order of the “Build roadmap” section. A phase starts only after the owner has approved its phase plan, and the next phase only after the owner writes "Phase N approved" in the phase report.
2. Start every session with `AGENTS.md`, `CURRENT_MILESTONE.md` and the plan sections the milestone names. End it by updating `CURRENT_MILESTONE.md`.
3. Treat “Principles and hard rules” as constraints. They override speed and convenience.
4. Stop and ask the owner before anything that spends beyond the development budget, touches production credentials, deletes data or resources, creates an AWS account, changes DNS, buys something, requests a quota or cannot be undone.
5. Never guess cloud prices, quotas, versions or API shapes. Check the provider’s current documentation at build time.
6. Keep all provider-specific code inside `crates/providers/aws` (later `crates/providers/azure`). No AWS or Azure call may appear anywhere else.
7. Rent before you build. Use managed AWS services wherever one fits.
8. A phase is done only when every gate statement is true and the definition of done in `AGENTS.md` holds.
9. Pull requests touching tenant separation, sign-in, billing, the deploy pipeline, the safety gate, IAM or network rules wait for the owner's review, enforced by `CODEOWNERS`. An outside engineer reviews the same areas before public launch.
10. Write no secrets into the repo, logs, prompts, CI output or this document.

### Terms

| Term | Meaning |
| --- | --- |
| Platform | The product described here: builder, gate, reviewer portal, deploy pipeline and hosting. |
| Control plane | The platform’s own services and database. It never runs customer code. |
| Customer | A business or person who builds apps on the platform. Also called a workspace. |
| App | One customer project: a frontend, a backend, a database and a manifest, in one Git repo. |
| Builder | The chat and live-preview interface where a customer describes changes. |
| Agent | The AI coding agent that edits an app’s code inside a build sandbox. |
| Build sandbox | A short-lived isolated machine where the agent writes and runs code. |
| Manifest | A file in each app repo that declares what the app needs from the cloud. |
| Capability | One entry in the manifest catalog, such as database, storage or email. |
| Provider | A cloud the platform can deploy to. AWS first, Azure second. |
| Gate | The automatic check that sorts every change into low risk or critical. |
| Reviewer | A vetted human engineer who approves or rejects critical changes. |
| Sign-off | A reviewer’s recorded approval of one specific change. |
