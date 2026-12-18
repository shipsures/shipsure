## Cloud provider layer

> **Rewritten 2026-12-18 to follow `docs/BRIEF.md` §3:** the interface is a Rust trait and infrastructure code is OpenTofu. Original wording in the owner's private copy (`private/archive/`, not in the repository).

AWS and Azure sit behind one provider interface, so the builder, gate, reviewer portal and pipeline are identical on both. AWS ships first. Azure follows once it passes the same conformance tests.

### The interface

Each provider implements the same operations as a Rust trait in `crates/providers` ([0007](../decisions/0007-repository-layout-and-provider-trait.md)). Names are indicative. Infrastructure programs are OpenTofu modules ([0003](../decisions/0003-infrastructure-code-opentofu.md)), run by the provider from the worker.

```rust
#[async_trait]
pub trait Provider: Send + Sync {
    fn id(&self) -> ProviderId; // Aws, later Azure

    // Targets
    async fn validate_target(&self, target: &Target) -> Result<Vec<Issue>, ProviderError>;
    async fn bootstrap_target(&self, target: &Target) -> Result<(), ProviderError>;

    // App infrastructure
    async fn plan_app(&self, app: &App, manifest: &Manifest, target: &Target)
        -> Result<Plan, ProviderError>;                       // resource diff and cost estimate
    async fn apply_app(&self, plan: &Plan) -> Result<Outputs, ProviderError>; // connection details
    async fn destroy_app(&self, app: &App) -> Result<(), ProviderError>;

    // Build and release
    async fn build_image(&self, app: &App, commit: &CommitSha) -> Result<ImageRef, ProviderError>;
    async fn snapshot_database(&self, app: &App) -> Result<SnapshotRef, ProviderError>;
    async fn run_migrations(&self, app: &App, image: &ImageRef) -> Result<(), ProviderError>;
    async fn release(&self, app: &App, image: &ImageRef) -> Result<Release, ProviderError>; // health-gated
    async fn rollback(&self, app: &App, release: &Release) -> Result<(), ProviderError>;

    // Build sandboxes
    async fn create_sandbox(&self, session: &Session) -> Result<SandboxHandle, ProviderError>;
    async fn destroy_sandbox(&self, handle: &SandboxHandle) -> Result<(), ProviderError>;

    // Domains and messaging
    async fn add_web_domain(&self, app: &App, domain: &Domain) -> Result<DnsRecords, ProviderError>;
    async fn add_email_domain(&self, app: &App, domain: &Domain) -> Result<DnsRecords, ProviderError>;
    async fn check_domain(&self, app: &App, domain: &Domain) -> Result<DomainStatus, ProviderError>;
    async fn register_sms_sender(&self, app: &App, details: &SmsSenderDetails)
        -> Result<SmsSenderStatus, ProviderError>;

    // Operations
    fn logs(&self, app: &App, query: &LogQuery) -> BoxStream<'_, Result<LogLine, ProviderError>>;
    async fn metrics(&self, app: &App, query: &MetricQuery) -> Result<Vec<Series>, ProviderError>;
}
```

Every outbound call inside an implementation has a timeout. Domain types (`App`, `Manifest`, `Plan`, …) live in `crates/domain` and carry no cloud names.

No code outside `crates/providers/aws` and `crates/providers/azure` may import a cloud SDK.

### Service mapping

| Need | AWS | Azure |
| --- | --- | --- |
| Customer boundary | Account, grouped by AWS Organizations | Subscription, grouped by management groups |
| App compute | ECS on Fargate, one service per app | Container Apps, one container app per app |
| Compute isolation | [Each Fargate task runs in its own virtualised environment](https://docs.aws.amazon.com/AmazonECS/latest/developerguide/security-fargate-ec2.html) | [One Container Apps environment per customer](https://learn.microsoft.com/azure/architecture/guide/multitenant/service/container-apps) |
| Build sandbox | [Bedrock AgentCore Runtime](https://aws.amazon.com/bedrock/agentcore/pricing/), one microVM per session | [Container Apps dynamic sessions](https://learn.microsoft.com/azure/container-apps/sessions) with a custom container, one Hyper-V sandbox per session |
| Image registry | ECR | Azure Container Registry |
| Health-gated release | Rolling update with the [deployment circuit breaker](https://docs.aws.amazon.com/AmazonECS/latest/developerguide/deployment-circuit-breaker.html) | [Revisions](https://learn.microsoft.com/azure/container-apps/revisions): traffic stays on the old revision if an update fails |
| Ingress | One shared Application Load Balancer, routed by host name | Built-in Container Apps ingress |
| Static frontend | S3 with CloudFront | Storage static website with Front Door |
| Database | RDS for PostgreSQL | Azure Database for PostgreSQL flexible server |
| File storage | S3 | Blob Storage |
| Queue | SQS | Service Bus queue |
| Scheduled job | EventBridge Scheduler | Container Apps job on a schedule |
| Email | SES | Azure Communication Services Email |
| SMS | AWS End User Messaging | Azure Communication Services SMS |
| Secrets | Secrets Manager | Key Vault |
| Runtime identity | IAM task role | Managed identity with role assignments |
| DNS | Route 53 | Azure DNS |
| Logs and metrics | CloudWatch | Azure Monitor |
| Access to a customer’s own cloud | Cross-account IAM role with an external ID | [Azure Lighthouse](https://learn.microsoft.com/azure/lighthouse/how-to/onboard-customer) delegation |

The linked rows were checked against provider documentation on the date under the title. Confirm the unlinked Azure rows against current documentation when the Azure provider is built.

### Where the two clouds differ

- **Isolation model.** On AWS, apps from different customers can share a cluster because each Fargate task is separately virtualised. Microsoft’s guidance reserves a shared Container Apps environment for trusted code and describes one environment per tenant for code that is not trusted. Azure therefore gets one environment per customer.
- **Environment quotas.** Azure sets low default limits on environments per subscription per region. Request increases early, and plan for several workload subscriptions.
- **Sandbox billing.** AgentCore Runtime bills per second for the CPU and memory a session uses. Custom-container dynamic sessions bill for the resources of the session pool, which includes pre-warmed sessions waiting for work.
- **Release mechanics.** ECS rolls a failed deployment back to the last completed one. Container Apps keeps traffic on the old revision when an update fails, and keeps up to 100 inactive revisions for an explicit rollback.
- **Customer-owned cloud.** AWS uses a role the customer creates in their account. Azure uses a delegation the customer deploys from a template, and that delegation cannot include the Owner role.

### Infrastructure code

- One infrastructure program per provider, each producing the same named outputs for the same manifest.
- One state store per deployment target, so a fault in one customer’s stack cannot block another’s.
- Deployments run from control-plane workers with short-lived credentials for the target.
- A plan is always produced and stored before an apply. The apply must match the plan that the gate and reviewer saw.

### Conformance tests

A provider is ready when the reference app deploys from the same repository and manifest and passes the same checks:

- [ ] Deploys into an empty target after one bootstrap
- [ ] Serves the frontend and API over HTTPS on a custom domain
- [ ] Reads and writes the database, storage and queue through the platform SDK
- [ ] Runs a scheduled job
- [ ] Sends an email from a verified domain
- [ ] Is refused access to a resource outside its manifest
- [ ] Cannot reach another customer’s app or data
- [ ] Rolls back automatically when a new version fails its health check
- [ ] Tears down cleanly, leaving no billable resources
