## Human review, sign-off and warranty

A reviewer sees one screen with everything needed to judge a critical change, and their approval is recorded against the exact commit. The owner is the first reviewer. Contract engineers join when volume requires.

### What the reviewer sees

- The customer’s request in their own words.
- The agent’s technical summary and the gate’s reasons.
- The diff, with protected paths highlighted.
- Test, scanner and classifier results.
- The manifest diff with its cost estimate.
- A link to a running preview of this exact commit.
- A checklist for each category the gate flagged.

### Actions

| Action | Effect |
| --- | --- |
| Sign off | Records the approval and sets `platform/sign-off`; the change merges and deploys |
| Request changes | Structured comments go to the agent, which revises the change; the gate runs again |
| Reject | Closes the change with a plain-language explanation for the customer |
| Escalate | Sends the change to the owner |

### The sign-off record

| Field | Content |
| --- | --- |
| Reviewer | Identity of the person |
| Commit | The full hash of the commit reviewed |
| Gate decision | The decision record it answers |
| Checklist | Each item and its answer |
| Comment | Free text |
| Time | When it was signed |
| Signature | A signature over the fields above |

A sign-off is valid for one commit only. It is never edited, only superseded.

### Review checklists

| Category | The reviewer confirms |
| --- | --- |
| Login and permissions | Every new route checks identity and role on the server; no check relies on the frontend |
| Payments | Amounts and prices come from the server; webhooks verify signatures; failures are handled |
| Personal data | Only needed fields are stored; access is limited by role; nothing personal reaches logs |
| Migrations | The previous release still works on the new schema; no data is lost; a snapshot is scheduled |
| Messaging | Recipients opted in; unsubscribe and STOP work; sending is rate-limited |
| Infrastructure | The manifest change matches the request; cost is shown; access stays minimal |
| Dependencies | The package is maintained, acceptably licensed and needed |

### Reviewers

- Vetted engineers under a confidentiality agreement.
- Read-only access to the change under review. No production access and no customer data.
- Paid per review, with a higher rate for the expedited queue.
- A reviewer never reviews a change for a customer they have a relationship with.
- Changes to the platform’s own gate rules need a second reviewer.

### Service levels

Targets are Open until the private beta produces real numbers. The working proposal is a first response within eight business hours on the standard queue and within two hours on the expedited queue.

### What the customer experiences

The customer sees what is being checked, why, that a person is checking it, and how long it usually takes. After sign-off they see who approved it and when. After a request for changes they see a plain-language explanation and the agent’s fix.

### Trust page

Each app can publish a page that lists its sign-offs by date and category, with no code shown. Customers show it to their own clients, auditors and insurers.

### Warranty

The warranty is Open and needs a lawyer before any promise is made. The working design:

- It covers the platform’s own review work. If a change that a reviewer signed off causes a defined failure, the platform fixes it at no charge and pays out up to a cap.
- It applies only when every change reached production through the pipeline.
- The cap starts low, for example the fees paid in the previous twelve months.
- An insurer backs it once a claims history exists.

Paid guarantees can be regulated like insurance. The wording, exclusions and cap need legal review in each market.

### Measures

- Time from `needs_review` to first response
- Share of changes signed off first time
- Revision loops per change
- Defects found in production in signed-off changes
