## Security, audit and operations

> **Amended 2026-12-18** ([0012](../decisions/0012-swedish-market-first.md)): GDPR applies, with IMY as the supervisory authority. Data-processing agreements with AWS, the model provider, Stripe and GitHub are needed before the beta. Security standards and verification follow `docs/BRIEF.md` §5, condensed in `AGENTS.md` §7.

The platform hosts other people’s code and data, so its own security is part of the product. An outside engineer reviews the areas below before public launch.

### Main threats and controls

| Threat | Control |
| --- | --- |
| A customer’s app attacks other customers or the platform | The isolation layers; outbound limits; separate accounts for the control plane and workloads |
| Malicious instructions reach the agent through repository content, uploads or web pages | The agent has no production access; its permissions cap the damage; everything it writes passes the gate |
| A poisoned dependency | Dependency audit in the gate; new dependencies are T2; images are scanned |
| A reviewer account is taken over | Sign-in with a second factor; read-only access; a second reviewer for gate-rule changes; alerts on unusual sign-offs |
| The control plane is breached | Short-lived credentials everywhere; narrow roles into customer clouds; unique external IDs; secrets only in the secret store |
| Secrets leak into prompts or logs | Redaction before model calls and before logging; no secrets mounted in sandboxes |
| The preview proxy is used to reach internal services | The proxy allows only the session’s sandbox address; sandboxes have no route to internal networks |
| One customer reads another’s platform data | A workspace on every row; row-level security; authorisation tests for every endpoint |
| Spam or fraud through hosted apps | Sending limits; sender reputation monitoring; registration before SMS |
| Compute abuse such as mining | Usage alerts; outbound limits; a payment method before hosting |

### Platform security checklist before public launch

- [ ] Control plane and workloads run in separate accounts or subscriptions
- [ ] No long-lived cloud keys anywhere; all access through short-lived roles
- [ ] Second factor required for platform admins and reviewers
- [ ] Row-level security on every workspace-scoped table, with tests
- [ ] Insert-only audit, gate and sign-off tables
- [ ] Webhook signatures verified
- [ ] Secrets redacted from model calls and logs
- [ ] Rate limits on every public endpoint
- [ ] Backups and a tested restore for the control-plane database
- [ ] Dependency and image scanning in the platform’s own pipeline
- [ ] The platform’s own critical code reviewed by the owner
- [ ] Outside review of tenant separation, sign-in, billing, the gate and the pipeline
- [ ] An incident runbook, rehearsed once

### Audit log

Each event records the workspace, the actor (a person, the agent or the system), the action, the subject, structured details and the time. Events cover sign-ins, builder requests, agent commits, gate decisions, review actions, sign-offs, deploys, rollbacks, target and domain changes, and every platform-admin action.

Customers can read their own workspace’s events. The log is the evidence behind the trust page and the warranty.

### Monitoring

| Watch | Alert when |
| --- | --- |
| App health | Health checks fail, or the error rate rises after a release |
| Deploys | A deploy fails or a rollback fires |
| Review queue | An item approaches its response target |
| Gate | Its error rate or run time rises |
| Sandboxes | Starts fail, or session counts look unusual |
| Spend | A workspace or the platform crosses a budget threshold |
| Senders | Bounce or complaint rates rise, or a sender is paused |
| Security | Admin or reviewer activity looks unusual |

### Incident handling

1. Stabilise: roll back or pause the affected app or sender.
2. Tell the affected customers in plain language what is known.
3. Investigate using the audit log and release history.
4. Fix through the normal gate, on the expedited queue.
5. Write a short review: what happened, why, and what changes.

### Data handling

- Customer app data stays in the customer’s region.
- Platform staff and reviewers have no standing access to customer app data.
- Builder conversations and code go to the model provider. Confirm before launch that its terms exclude training on that data.
- Regulated health data is out of scope until the platform has the needed agreements with its cloud and model providers.
