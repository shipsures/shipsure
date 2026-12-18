## Email, SMS and domains

> **Amended 2026-12-18** ([0012](../decisions/0012-swedish-market-first.md)): the SMS registration rules below are **United States** carrier rules. The launch market is Sweden, whose sender rules differ; check the current AWS End User Messaging requirements for Sweden before building the SMS flow in Phase 5. Email templates ship in Swedish.

Email works on the first day from a sending domain the platform owns, and each customer can connect their own domain with one guided DNS step. SMS needs a carrier registration for every customer business, which takes weeks, so registration starts as soon as a customer asks.

### Email set-up flow

1. Until a customer connects a domain, their app sends from a subdomain the platform owns, with low limits.
2. The customer enters their domain in the dashboard.
3. The provider adapter creates the sending identity and returns the DNS records to add.
4. The customer adds the records at their DNS host. If the platform hosts the domain’s DNS, the records are added automatically.
5. The platform checks until the provider reports the domain verified, then switches the app’s sender address.

The same screen connects the app’s web address, so the customer visits their DNS settings once.

### DNS records per provider

| Purpose | AWS (SES) | Azure (Communication Services Email) |
| --- | --- | --- |
| Prove ownership | Covered by the DKIM records | One TXT record |
| DKIM signing | Three CNAME records | Two CNAME records, DKIM and DKIM2 |
| SPF | An MX and a TXT record on a bounce subdomain | One TXT record ending in `-all` |
| DMARC | One TXT record, recommended | One TXT record, recommended |

Show the customer the exact values the provider returns. Never build them from a template. Azure’s guide is [Add custom verified email domains](https://learn.microsoft.com/azure/communication-services/quickstarts/email/add-custom-verified-domains).

### Protecting sender reputation

| Control | AWS | Azure |
| --- | --- | --- |
| Per-customer isolation | One [SES tenant](https://docs.aws.amazon.com/ses/latest/dg/tenants.html) per customer, with its own identities, configuration set and reputation | Separate domains and sender records per customer |
| Automatic pause | The tenant’s reputation policy pauses that tenant alone when findings cross its threshold | Platform-side monitoring pauses the customer |
| Bounces and complaints | Events feed the app’s suppression list | Events feed the app’s suppression list |
| Starting limits | A new SES account is restricted until AWS approves a production-access request | Sending limits rise on request |

Request SES production access early in Phase 4. The request must describe how bounces, complaints and unsubscribes are handled.

On the date under the title, [SES](https://aws.amazon.com/ses/pricing/) listed $0.16 per 1,000 emails on its Essentials plan, with 1,000 tenants per account per region included.

### SMS registration

United States carriers require the business that sends messages to be registered. The platform collects each customer’s details in an onboarding form and submits the registration for them.

| Route | Use when | AWS | Azure |
| --- | --- | --- | --- |
| Toll-free number | Low volume: reminders and sign-in codes | $2 a month, plus toll-free verification | A monthly lease, plus [toll-free verification](https://learn.microsoft.com/azure/communication-services/quickstarts/sms/apply-for-toll-free-verification) that typically takes five to six weeks |
| 10DLC local number | Higher volume, or a local caller ID | $1 a month per number, plus company and campaign registration | Brand and campaign registration |

On the date under the title, [AWS End User Messaging](https://aws.amazon.com/end-user-messaging/pricing/) listed 10DLC company registration at $4.50 once, and campaigns at $2 a month for low volume or $10 a month for regular volume. Per-message prices vary by country and carrier.

Rules:

- A customer cannot send SMS until their registration is approved. The dashboard shows the status and the expected wait.
- The registration is for the business that sends, not for the platform.
- Registration starts when the customer first asks for SMS.
- A verification application needs a description of the messages, the opt-in method with screenshots, monthly volume and sample messages. The onboarding form collects all four.

### Consent and compliance, enforced in the modules

- Marketing email always carries an unsubscribe link, and unsubscribed addresses are never mailed again.
- SMS goes only to numbers with a recorded opt-in. STOP and HELP replies are handled automatically.
- Transactional and marketing messages are kept apart, so a marketing complaint cannot block a password reset.
- Per-app sending limits apply until the customer has a clean sending history.
- Any code that messages a list of people is critical in the gate.

### Web domains

- Every app gets a platform subdomain with HTTPS when it is created.
- A custom domain needs one or two DNS records, and its certificate is issued automatically.
- Domain status is checked on a schedule. An expired or misdirected domain alerts the customer.
