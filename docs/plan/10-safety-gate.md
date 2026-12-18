## Safety gate

The gate sorts every change into one of three tiers and records why. Rules decide first, scanners second, an AI classifier third. A later layer can raise a tier but never lower it.

### Tiers

| Tier | Meaning | What happens |
| --- | --- | --- |
| T0 | Cosmetic: text, styles, images, documentation | Ships after tests and scanners pass |
| T1 | Ordinary feature code outside protected areas | Ships after tests, scanners and an AI review pass |
| T2 | Critical | Waits for a human sign-off |

### Layer 1: rules

A change is T2 when any of these is true:

- It touches a protected path: modules, migrations, the manifest, the Dockerfile, `.platform/` or `AGENTS.md`.
- It changes who can sign in, what a role may do, or how a session works.
- It touches payment flows, prices or webhook handling.
- It adds, removes or changes a field marked as personal data.
- It sends email or SMS to more than one recipient, or changes consent handling.
- It reads, writes or logs a secret.
- It adds a dependency or raises one by a major version.
- It calls a new external host.
- It uses raw SQL, deserialises untrusted input, or changes cross-origin or security headers.
- It adds or changes an admin route.
- It deletes or disables tests.

Rules are data, versioned in the platform repository. Each decision records the rules version that produced it.

### Layer 2: scanners

| Check | Tool | Raises to T2 when |
| --- | --- | --- |
| Secrets in code | gitleaks | Any finding |
| Code patterns | Semgrep | A finding of medium severity or above |
| Dependencies | OSV-based audit | A known vulnerability of high severity or above |
| Migration safety | Platform linter | A dropped or renamed column or table, a new required column without a default, or a rewrite of a large table |
| Image | Registry scanning | A critical finding |

A failing test blocks the change outright, at any tier.

### Layer 3: AI classifier

The classifier reads the diff, the surrounding code and both summaries. It returns a tier, its reasons, the data the change touches and questions for the reviewer.

- It can raise T0 or T1 to T2. It cannot lower a tier set by rules or scanners.
- Low confidence raises the tier.
- Its prompt, model and version are recorded with each decision.
- On T1 changes it also checks correctness, and flags any mismatch between the customer’s request and the code.

### The decision record

```json
{
  "change_id": "chg_123",
  "commit": "9f2c1e7",
  "tier": "T2",
  "reasons": ["protected_path:backend/migrations", "pii_field_added:customers.phone"],
  "scanners": { "gitleaks": "pass", "semgrep": "pass", "deps": "pass", "migrations": "warn" },
  "rules_version": "r-12",
  "classifier_version": "c-14"
}
```

A new commit on the change request discards the record, and the gate runs again.

### Failure behaviour

- Any error or timeout in the gate makes the change T2.
- A rollback to the previous release never needs review.
- A forward fix for a live incident still needs review, on an expedited queue.

### Tuning

- Reviewers mark each T2 item as correctly or needlessly escalated.
- Each week a person audits a sample of T0 and T1 changes to find misses.
- Rules change through a change request to the platform repository, reviewed by the owner.
- The working target is fewer than one change in five reaching T2. It is a hypothesis for the private beta to test.
