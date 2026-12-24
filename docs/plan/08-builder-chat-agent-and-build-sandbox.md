## Builder: chat, agent and build sandbox

> **Amended 2026-12-24** ([0044](../decisions/0044-agent-framework-ai-sdk.md), [0045](../decisions/0045-model-proxy.md), proposed): the runner uses the AI SDK. "The platform proxy, which adds the API key" is the model proxy, which calls Bedrock with its own role (there is no key): a separate service behind its own CloudFront address, reached through the egress proxy with a per-session credential. It redacts keys, caps output, meters usage and enforces budgets per session, per workspace and for the platform. GitHub tokens reach the sandbox through it, from the worker.

> **Amended 2026-12-21** ([0033](../decisions/0033-phase-1-free-build.md)): the agent runner is model-neutral. The model proxy calls models on Amazon Bedrock with its own IAM role (no API key), in `eu-north-1` only; the evaluation suite chooses the model. Model spend has a monthly hard cap within the AWS budget.

> **Amended 2026-12-21** ([0034](../decisions/0034-sandboxes-on-fargate.md)): AgentCore Runtime is refused on the Free plan account, so build sandboxes run as one Fargate task per session in a separate VPC, with no task role, until the account leaves the Free plan.

> **Amended 2026-12-18** ([0012](../decisions/0012-swedish-market-first.md), [0014](../decisions/0014-region-eu-north-1.md)): the builder and the agent's conversation are in Swedish first. Sandboxes run in `eu-north-1` if AgentCore Runtime is confirmed there, otherwise in the nearest EU region that has it. The agent runner is TypeScript and runs only inside sandboxes. Prices below are in USD as checked on the plan date; re-check them.

The builder is a chat beside a live preview. Behind it, an agent works inside an isolated sandbox that holds the app’s repository and nothing else of value.

### What the customer sees

- A chat panel for requests, and a preview panel that shows the running app.
- A status strip: building, ready to publish, checking, with a reviewer, live.
- A history of changes in plain language, each with an undo.
- A notice before any change that adds cost.
- A clear message when a person is reviewing, with the expected wait.

The customer never sees code unless they choose to open it.

### Session lifecycle

1. The customer opens a project. The orchestrator asks the provider for a sandbox built from the stack’s image.
2. The sandbox clones the repository with a short-lived, repository-scoped token and checks out a working branch.
3. Dependencies install from a warm cache. The backend, frontend and a local database start.
4. The preview is served through an authenticated proxy on a per-session address.
5. The agent handles requests. After each successful step it commits a checkpoint to the working branch.
6. The session pauses after a period without activity and resumes with its workspace intact.
7. When the customer publishes, the working branch becomes a change request.

### The agent

- It runs inside the sandbox with file, shell and test tools scoped to the workspace.
- It reaches the model only through the platform proxy, which adds the API key and meters usage.
- It starts every session with `AGENTS.md`, the manifest catalog and the module documentation.
- For larger requests it first proposes a plan in plain language and waits for approval.
- It writes two summaries for every change: one for the customer, one for the reviewer.

### Guardrails

| Risk | Control |
| --- | --- |
| Runaway cost | A token budget per request and per billing period, with a hard stop |
| Loops | Detection of repeated failing steps, then a stop and a question to the customer |
| Breaking working features | Tests run before every checkpoint; a failing checkpoint is not offered for publishing |
| Reaching production | No production credentials exist in the sandbox |
| Data leaks | The preview database holds seed data only, never production data |
| Network abuse | Outbound traffic limited to package registries and the platform proxy |
| Tampering with the gate | The agent cannot merge, approve or edit branch protection |
| Instructions hidden in repository content or uploads | The agent’s permissions cap the damage, and all its output still passes the gate |

### Sandbox per provider

|  | AWS | Azure |
| --- | --- | --- |
| Service | Bedrock AgentCore Runtime | Container Apps dynamic sessions, custom container |
| Isolation | One microVM per session | One Hyper-V sandbox per session |
| Fast start | Persistent workspace per session | Pre-warmed session pool |
| Billing | Per second, for CPU and memory in use | Resources of the session pool |

On the date under the title, [AgentCore Runtime](https://aws.amazon.com/bedrock/agentcore/pricing/) on Arm listed $0.1276 per vCPU-hour and $0.0169 per GB-hour, with no CPU charge while a session waits on the model. A build hour then costs roughly $0.10 to $0.35. That range is an estimate to confirm against real sessions.

Model tokens cost several times more than the sandbox. Token spend is the number to design budgets and pricing around.
