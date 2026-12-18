# 0012. Swedish market first

- Status: Accepted (direction); detailed items marked *verify* are checked in the phase that needs them
- Date: 2026-12-18
- Deciders: owner
- Plan sections affected: `01`, `08`, `13`, `14`, `17`, `18`, `19`

## Context

The owner decided the platform is built for the Swedish market first. The plan was written market-neutral, with US-specific SMS rules and USD prices.

## Decision

| Area | Rule |
| --- | --- |
| Region and data | All customer and control-plane data stays in the EU, in `eu-north-1` by default ([0014](0014-region-eu-north-1.md)) |
| Language | Customer-facing UI, emails, agent conversation and the stack recommendation are in **Swedish** first, with English as the second locale. All customer text goes through i18n from Phase 1; no hard-coded strings |
| Plain language | "Plain language" (hard rule 12) means plain Swedish |
| Privacy law | GDPR applies; the supervisory authority is IMY. The platform is a processor for customers' app data and a controller for its own account data. Records of processing, DPAs (with AWS, Anthropic, Stripe, GitHub) and a privacy policy are needed before the beta (owner tasks with a lawyer) |
| Model provider | Builder conversations and code go to Anthropic. Before beta, confirm data-processing terms, retention, no-training terms and where processing happens (*verify*; owner signs) |
| Currency and tax | Prices in **SEK**, Swedish VAT (moms) on invoices. Stripe Billing with SEK prices; tax handling (e.g. Stripe Tax) *verify* in Phase 4 |
| Accessibility | WCAG 2.2 AA (already required) also meets the expectation of the European Accessibility Act for customers' consumer-facing apps; *verify* legal scope in Phase 4 |
| SMS | The plan's SMS registration section describes **US** carrier rules. For Swedish numbers, the sender-ID and registration rules are different: *verify* AWS End User Messaging requirements for Sweden in Phase 5 before building the flow |
| Email | SES in `eu-north-1` (*verify* SES tenants availability there in Phase 4) |
| Customer segment | Swedish agencies and freelancers first ([0011](0011-owner-answers-phase-0.md)) |
| Payments in generated apps | The `payments` module uses Stripe. Whether Swedish customers' apps need Swish is a Phase 3 question for the owner; not in scope until accepted |

## Consequences

- Phase 1 adds i18n (sv-SE default, en) to the web app and the templates.
- Templates' `auth`, `email` and consent texts ship in Swedish.
- The agent evaluation suite includes Swedish-language requests.
