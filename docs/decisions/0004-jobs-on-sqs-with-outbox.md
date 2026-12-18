# 0004. Jobs on SQS fed by a transactional outbox, not a Postgres queue

- Status: Accepted
- Date: 2026-12-18
- Deciders: brief (§2)
- Plan sections affected: `04-technology-choices.md`

## Context

Plan: "A Postgres-backed queue … No extra service until load demands one." Brief: SQS with dead-letter queues, fed by a transactional outbox table; EventBridge Scheduler for timed work.

## Decision

- Any state change that must trigger work writes an `outbox` row in the same transaction as the state change.
- A relay publishes outbox rows to SQS and marks them sent. Delivery is at-least-once; every consumer is idempotent, keyed on the message id.
- Each queue has a DLQ with an alarm.
- Timed work (domain checks, usage reporting, drift detection) is scheduled with EventBridge Scheduler, which sends to SQS.

## Consequences

- No job is lost if the API crashes between commit and enqueue.
- Local development needs an SQS-compatible endpoint; choose one in the scaffold milestone (decision note if it is a new tool).

## Alternatives considered

Postgres queue (plan). Rejected by the brief in favour of the managed service ("rent before you build").
