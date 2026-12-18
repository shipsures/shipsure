//! The transactional outbox (decision 0004) and the record of processed
//! messages. A state change and its outbox row commit together; the worker
//! relays unsent rows to the queue, and consumers record each message id
//! before handling it, so delivery is at-least-once and handling once.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::DbError;

/// An outbox row waiting to be sent.
#[derive(Debug, Clone, PartialEq)]
pub struct OutboxMessage {
    /// Message id; also the idempotency key at the consumer.
    pub id: Uuid,
    /// What the message is about, for example `ping`.
    pub topic: String,
    /// Message body.
    pub payload: serde_json::Value,
}

/// Add a message to the outbox in the caller's transaction.
///
/// # Errors
/// [`DbError::Database`] if the insert fails.
pub async fn enqueue(
    conn: &mut PgConnection,
    topic: &str,
    payload: &serde_json::Value,
) -> Result<Uuid, DbError> {
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO outbox (id, topic, payload) VALUES ($1, $2, $3)",
        id,
        topic,
        payload
    )
    .execute(conn)
    .await
    .map_err(DbError::Database)?;
    Ok(id)
}

/// Lock up to `limit` unsent rows, oldest first. Rows locked by another
/// worker are skipped, so parallel relays never send the same row at once.
///
/// # Errors
/// [`DbError::Database`] if the query fails.
pub async fn claim_unsent(
    conn: &mut PgConnection,
    limit: i64,
) -> Result<Vec<OutboxMessage>, DbError> {
    sqlx::query_as!(
        OutboxMessage,
        "SELECT id, topic, payload FROM outbox WHERE sent_at IS NULL ORDER BY created_at, id LIMIT $1 FOR UPDATE SKIP LOCKED",
        limit
    )
    .fetch_all(conn)
    .await
    .map_err(DbError::Database)
}

/// Mark rows as sent.
///
/// # Errors
/// [`DbError::Database`] if the update fails.
pub async fn mark_sent(conn: &mut PgConnection, ids: &[Uuid]) -> Result<(), DbError> {
    sqlx::query!("UPDATE outbox SET sent_at = now() WHERE id = ANY($1)", ids)
        .execute(conn)
        .await
        .map_err(DbError::Database)?;
    Ok(())
}

/// Record that a message is being handled. Returns `false` if it was handled
/// before (a redelivery), in which case the caller must not handle it again.
///
/// # Errors
/// [`DbError::Database`] if the insert fails.
pub async fn record_processed(
    conn: &mut PgConnection,
    message_id: Uuid,
    topic: &str,
) -> Result<bool, DbError> {
    let inserted = sqlx::query_scalar!(
        "INSERT INTO processed_messages (message_id, topic) VALUES ($1, $2) ON CONFLICT (message_id) DO NOTHING RETURNING message_id",
        message_id,
        topic
    )
    .fetch_optional(conn)
    .await
    .map_err(DbError::Database)?;
    Ok(inserted.is_some())
}
