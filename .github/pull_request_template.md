## What and why

<!-- One or two sentences. Link the milestone (CURRENT_MILESTONE.md) and any decision note. -->

## How it was verified

<!-- Commands you ran and their results. Say plainly if something could not be run, and why. -->

## Checklist (AGENTS.md §9 and §11)

- [ ] `mise run lint` and `mise run test` pass locally
- [ ] No placeholder, stub, mock of a real integration, disabled test or TODO
- [ ] No secret, personal data or AWS account id in the diff (public repo, decision 0016)
- [ ] Every new endpoint has authorisation tests, including a cross-tenant negative test
- [ ] Docs updated per the AGENTS.md §11 table (decision notes, plan copy, OpenAPI, runbooks)
- [ ] Threat model updated if this adds an exposure
- [ ] `CURRENT_MILESTONE.md` updated
- [ ] No check was weakened (thresholds, lint rules, IAM scope) without an owner-approved decision note

## Critical areas touched

<!-- Tick any that apply. These always wait for the owner's review. -->

- [ ] Tenant separation
- [ ] Sign-in or sessions
- [ ] Billing
- [ ] Deploy pipeline or CI
- [ ] Safety gate
- [ ] IAM or network rules
- [ ] App templates or the platform SDK
