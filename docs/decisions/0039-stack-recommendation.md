# 0039. Stack recommendation at project creation (M1.4)

- Status: Proposed (accepted when the owner merges the pull request that adds this note)
- Date: 2026-12-21
- Deciders: owner
- Builds on: 0005 (the menu and the rubric), 0038 (the templates)

## Context

M1.4 turns decision 0005 into code. At project creation the customer answers a few plain-language questions and sees one recommendation, with a one-sentence reason, the monthly cost difference and the alternative. They accept it or pick the alternative. The choice, the answers, the rubric version and the template commit are recorded (TM-053).

## Decision

1. **`templates/stack-rubric.yaml`, version 1, asks two questions:**
   - Should people who are not signed in see pages in the app?
   - If yes, must those pages be found on Google, look good when shared and load fast?

   The answers are yes, no or "not sure". The recommendation is Next.js only for "yes" to both. Every other answer gives static React, which is the default when the answers don't settle it (decision 0005).
2. **Rules, not a prompt.**
   - `crates/domain/src/stack.rs` parses the rubric (with `serde-saphyr`, which is maintained, MIT or Apache-2.0) and checks its shape at start-up:
     - one to three questions;
     - `ask_if` refers only to earlier questions;
     - exactly two options;
     - rules refer only to known options and questions;
     - the last rule matches everything;
     - every listed case gives its expected recommendation.
   - A test tries every possible set of answers. Every complete set gives exactly one recommendation on the menu, and every incomplete or padded set is refused.
3. **The cost difference** is about USD 8 a month for Next.js. That is its own container: 0.25 vCPU and 0.5 GB on Fargate ARM in eu-north-1, 730 hours, at USD 0.0356 per vCPU-hour and USD 0.00392 per GB-hour (AWS Price List, 2026-12-21). It is shown in US dollars because customer prices and currency are the owner's to set. The rubric records the source, so the figure can be updated with a new rubric version.
4. **API:**
   - `GET /v1/stack/rubric` and `POST /v1/stack/recommendation`: any signed-in person.
   - `POST /v1/workspaces/{id}/projects`: editors and owners. The server recomputes the recommendation from the answers; the client sends only the answers and `recommended` or `alternative`.
   - `GET /v1/workspaces/{id}/projects`: every member, paginated.
5. **Idempotency.** A project's slug comes from its name and is unique in the workspace. A retried create gets 409 and never makes a second project, so no `Idempotency-Key` is needed (the same reasoning as decision 0036).
6. **Template commit.** The API image is built with `SHIPSURE_COMMIT` (the deploy passes `GITHUB_SHA`). New projects record it in the `project.created` audit event as the template version, together with:
   - the answers;
   - the recommended and chosen option;
   - `web_kind`;
   - the backend;
   - the rubric version.

   A local build records `unknown`.
7. **The web page** shows the questions on the workspace page for editors and owners: a follow-up question appears only when it applies. It then shows the recommendation, reason, cost difference, technical name (as a detail only) and the alternative. The Swedish browser test on staging creates a project this way.

## Consequences

- When the evaluation suite arrives (M1.9), it reuses the rubric's `cases`. A change to the rubric changes both.
- Creating the project's repository (M1.5) and its first build come later. M1.4 records the decision only.
