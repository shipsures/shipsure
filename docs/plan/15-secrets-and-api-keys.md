## Secrets and API keys

A customer’s API key travels one way: from a dedicated field in the dashboard into the cloud secret store, and from there into their running app. The agent, the chat, the repository, the logs and the control-plane database never hold the value.

### How a customer adds a key

1. The agent needs a key, for example to call a payment provider. It adds the secret’s name to the manifest and writes code that reads it through the platform SDK. It never asks for the value.
2. The builder shows the customer a secure field for that name, outside the chat.
3. The customer pastes the value. The browser sends it over HTTPS to one API endpoint, which writes it straight to the secret store.
4. Afterwards the dashboard shows only the name, who set it and when. The value cannot be read back, only replaced or deleted.
5. The app receives the value as an environment variable when it next starts. Saving a new value triggers a rolling restart.

### Rules that keep it safe

| Rule | Detail |
| --- | --- |
| Write-only control plane | The platform’s deploy role may create, replace and delete secrets. It has no permission to read them. Only the app’s own runtime identity can read. |
| One app, its own secrets | Each secret is stored under the app’s path and is readable by that app alone. |
| Never in chat | The builder detects key-like text in a chat message, blocks it before it reaches the model, and points the customer to the secure field. A key that was pasted anywhere else is treated as exposed and should be replaced at its provider. |
| Never in the sandbox | Production secrets are not available to build sandboxes. The agent has a shell there and could read anything in the environment. |
| Preview keys are separate | A customer can set test keys for the preview. The field states plainly that the AI can see preview keys, so only test keys belong there. |
| Never in the frontend | Secrets are injected into backend services only. The frontend build receives only values marked public. |
| Never in logs or prompts | The write endpoint does not log request bodies. Redaction runs before logging and before every model call. |
| No copy in the database | The control plane stores a secret’s name and metadata, never its value. |
| A key per customer | On the Business and Enterprise tiers, each customer’s secrets are encrypted under that customer’s own key in the cloud key service. |
| Audited | Setting, replacing and deleting a secret each write an audit event with the name and the actor, never the value. |

### Per provider

|  | AWS | Azure |
| --- | --- | --- |
| Store | Secrets Manager | Key Vault |
| Injection | The task definition’s `secrets` field names the secret, and ECS injects it when the container starts | A Container Apps secret holds a Key Vault reference, exposed to the container as an environment variable |
| Reader | The task execution role, scoped to this app’s secret paths | The app’s managed identity, with the Key Vault Secrets User role |
| New value takes effect | After a forced new deployment | Within 30 minutes for an unpinned reference, or at once with a new revision or restart |

[ECS injects a secret only when the container starts](https://docs.aws.amazon.com/AmazonECS/latest/developerguide/secrets-envvar-secrets-manager.html), so the pipeline forces a new deployment after every change. The same page warns that anything running in the container, including logs and debugging tools, can read environment variables. That is why the conventions forbid logging them. Azure’s behaviour is described in [Manage secrets in Azure Container Apps](https://learn.microsoft.com/azure/container-apps/manage-secrets).

On the date under the title, the [Secrets Manager pricing examples](https://aws.amazon.com/secrets-manager/pricing/) used $0.40 per secret per month and $0.05 per 10,000 API calls. An app with ten secrets adds about $4 a month, which belongs in the manifest’s cost estimate.

### In the gate

- Adding a secret name changes the manifest, so the change is critical.
- Code that reads a secret is critical. The reviewer confirms the value stays on the server, is not logged, and is sent only to the service it belongs to.
- The secrets scanner blocks any change that contains a hard-coded key.
- A call to a new external host is critical, which limits where a stolen key could be sent.

### Lifecycle

- **Replace.** The new value is stored as a new version and the app restarts.
- **Delete.** Allowed only when no deployed release still names the secret. The store keeps a recovery window before final deletion.
- **Leave.** On the dedicated and own-cloud models, secrets stay in the account the customer takes with them. On the shared model the customer re-enters them at the new host, because the platform cannot export values it cannot read.

### The platform’s own secrets

The GitHub App key, the payment provider key and the model API key live in the control plane’s secret store, in a different account from customer workloads. They are rotated on a schedule and never enter a sandbox or a customer app.

### Later hardening

Encrypt the value in the browser with a public key whose private half exists only inside the workload account. The control plane then relays ciphertext it cannot read.

### Build order

Phase 1 adds key detection in the chat. Phase 2 builds the secure field, storage, injection and restart on AWS. Phase 3 adds the gate rules. Phase 6 adds Key Vault.
