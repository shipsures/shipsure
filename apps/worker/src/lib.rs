//! The worker: relays the transactional outbox to the queue, and consumes
//! messages exactly once per message id (decision 0004). Delivery is
//! at-least-once; handling is once, because a message id is recorded in the
//! same transaction as its effects.
#![forbid(unsafe_code)]

pub mod checkpoints;
pub mod git_tokens;
pub mod repositories;
pub mod sessions;
pub mod templates;

use std::{future::Future, time::Duration};

use serde::{Deserialize, Serialize};
use shipsure_db::{DbError, PgPool, outbox};
use shipsure_providers::{Queue, QueueError};
use uuid::Uuid;

/// Rows relayed per transaction.
pub const RELAY_BATCH: i64 = 10;
/// Messages received per poll (the SQS maximum).
pub const RECEIVE_BATCH: i32 = 10;

/// What travels on the queue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    /// Message id (idempotency key).
    pub id: Uuid,
    /// Topic, for example `ping`.
    pub topic: String,
    /// Body.
    pub payload: serde_json::Value,
}

/// Worker errors. None of them contain connection strings or credentials.
#[derive(Debug, thiserror::Error)]
pub enum WorkerError {
    /// Database failure.
    #[error(transparent)]
    Db(#[from] DbError),
    /// Queue failure.
    #[error(transparent)]
    Queue(#[from] QueueError),
    /// A handler failed; the message will be retried and, after the queue's
    /// receive limit, moved to the dead-letter queue.
    #[error("handler failed: {0}")]
    Handler(String),
}

fn db(e: shipsure_db::sqlx::Error) -> WorkerError {
    WorkerError::Db(DbError::Database(e))
}

/// Send up to [`RELAY_BATCH`] unsent outbox rows. Rows are marked sent only
/// if every send succeeds; otherwise the transaction rolls back and they are
/// sent again later (consumers deduplicate).
///
/// # Errors
/// On database or queue failure.
pub async fn relay_once(pool: &PgPool, queue: &impl Queue) -> Result<usize, WorkerError> {
    let mut tx = pool.begin().await.map_err(db)?;
    let rows = outbox::claim_unsent(&mut tx, RELAY_BATCH).await?;
    for row in &rows {
        let body = serde_json::to_string(&Envelope {
            id: row.id,
            topic: row.topic.clone(),
            payload: row.payload.clone(),
        })
        .map_err(|e| WorkerError::Handler(e.to_string()))?;
        queue.send(&body).await?;
    }
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    outbox::mark_sent(&mut tx, &ids).await?;
    tx.commit().await.map_err(db)?;
    Ok(rows.len())
}

/// Queue one `ping` through the outbox, as the deploy check does
/// (`shipsure-worker ping`): the relay sends it, the consumer handles it and
/// logs `ping handled` with the returned id.
///
/// # Errors
/// If the outbox insert or the commit fails.
pub async fn queue_ping(pool: &PgPool) -> Result<Uuid, WorkerError> {
    let mut tx = pool.begin().await.map_err(db)?;
    let id = outbox::enqueue(
        &mut tx,
        "ping",
        &serde_json::json!({ "source": "deploy-check" }),
    )
    .await?;
    tx.commit().await.map_err(db)?;
    Ok(id)
}

/// Handles one message. Runs before the message id is committed as
/// processed: an error leaves the message for a retry, so a handler's
/// effects must be safe to repeat.
pub trait Handler: Send + Sync {
    /// Handle `envelope`. Return an error to retry later.
    fn handle(&self, envelope: &Envelope) -> impl Future<Output = Result<(), WorkerError>> + Send;
}

/// The thin slice's handler: logs `ping` messages; other topics are errors
/// (and end in the dead-letter queue), so nothing is silently dropped.
#[derive(Debug, Default)]
pub struct ThinSliceHandler;

impl Handler for ThinSliceHandler {
    async fn handle(&self, envelope: &Envelope) -> Result<(), WorkerError> {
        ping(envelope)
    }
}

fn ping(envelope: &Envelope) -> Result<(), WorkerError> {
    match envelope.topic.as_str() {
        "ping" => {
            tracing::info!(message_id = %envelope.id, "ping handled");
            Ok(())
        }
        other => Err(WorkerError::Handler(format!("unknown topic {other}"))),
    }
}

/// The platform's handler: pings, creating project repositories (M1.5)
/// starting and stopping builder sandboxes (M1.6) and undoing checkpoints
/// (M1.7).
#[derive(Debug, Clone)]
pub struct PlatformHandler {
    /// Database pool.
    pub pool: PgPool,
    /// Repository creation.
    pub repositories: repositories::Repositories,
    /// Builder sandboxes; `None` where no sandbox runtime is configured
    /// (session jobs then fail and wait).
    pub sessions: Option<sessions::Sessions>,
}

impl PlatformHandler {
    fn sessions(&self) -> Result<&sessions::Sessions, WorkerError> {
        self.sessions
            .as_ref()
            .ok_or_else(|| WorkerError::Handler("no sandbox runtime configured".to_owned()))
    }
}

impl Handler for PlatformHandler {
    async fn handle(&self, envelope: &Envelope) -> Result<(), WorkerError> {
        match envelope.topic.as_str() {
            shipsure_db::tenancy::REPOSITORY_TOPIC => {
                self.repositories
                    .handle(&self.pool, &envelope.payload)
                    .await
            }
            shipsure_db::builder::SESSION_START_TOPIC => {
                self.sessions()?.start(&self.pool, &envelope.payload).await
            }
            shipsure_db::builder::SESSION_STOP_TOPIC => {
                self.sessions()?.stop(&self.pool, &envelope.payload).await
            }
            shipsure_db::chat::CHECKPOINT_UNDO_TOPIC => {
                let github = self.repositories.github().ok_or_else(|| {
                    WorkerError::Handler("the GitHub App key is not stored yet".to_owned())
                })?;
                checkpoints::undo(&self.pool, &github, &envelope.payload).await
            }
            shipsure_db::model::CHECKPOINT_RECORD_TOPIC => {
                let github = self.repositories.github().ok_or_else(|| {
                    WorkerError::Handler("the GitHub App key is not stored yet".to_owned())
                })?;
                checkpoints::record(&self.pool, &github, &envelope.payload).await
            }
            _ => ping(envelope),
        }
    }
}

/// Outcome counts of one poll.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Consumed {
    /// Handled for the first time.
    pub handled: usize,
    /// Redeliveries of messages already handled (deleted, not handled again).
    pub duplicates: usize,
    /// Left on the queue for retry or the dead-letter queue.
    pub failed: usize,
}

/// Receive and handle up to [`RECEIVE_BATCH`] messages.
///
/// # Errors
/// If the queue cannot be read. Per-message failures are counted, not returned.
pub async fn consume_once(
    pool: &PgPool,
    queue: &impl Queue,
    handler: &impl Handler,
    wait: Duration,
) -> Result<Consumed, WorkerError> {
    let mut out = Consumed::default();
    for message in queue.receive(RECEIVE_BATCH, wait).await? {
        let Ok(envelope) = serde_json::from_str::<Envelope>(&message.body) else {
            tracing::warn!("malformed message left for the dead-letter queue");
            out.failed += 1;
            continue;
        };
        match process(pool, handler, &envelope).await {
            Ok(first_time) => {
                queue.delete(&message.receipt).await?;
                if first_time {
                    out.handled += 1;
                } else {
                    out.duplicates += 1;
                }
            }
            Err(error) => {
                tracing::warn!(message_id = %envelope.id, %error, "message failed; will retry");
                out.failed += 1;
            }
        }
    }
    Ok(out)
}

async fn process(
    pool: &PgPool,
    handler: &impl Handler,
    envelope: &Envelope,
) -> Result<bool, WorkerError> {
    let mut tx = pool.begin().await.map_err(db)?;
    if !outbox::record_processed(&mut tx, envelope.id, &envelope.topic).await? {
        return Ok(false);
    }
    handler.handle(envelope).await?;
    tx.commit().await.map_err(db)?;
    Ok(true)
}
