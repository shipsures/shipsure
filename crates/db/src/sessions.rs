//! Sign-in attempts and sessions (decision 0027). Only hashes of session
//! ids and of OAuth `state` values are stored; no token is ever stored.
//! Timeouts use the database clock.

use sqlx::PgPool;

use crate::DbError;

/// A started sign-in, read back once at the callback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginAttempt {
    /// PKCE code verifier.
    pub code_verifier: String,
    /// The nonce the ID token must carry.
    pub nonce: String,
    /// Same-origin path to return to after sign-in.
    pub return_to: String,
}

/// Store a sign-in attempt that expires after `ttl_secs`, and remove
/// expired ones.
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn create_login_attempt(
    pool: &PgPool,
    state_hash: &[u8],
    attempt: &LoginAttempt,
    ttl_secs: i64,
) -> Result<(), DbError> {
    let mut tx = pool.begin().await.map_err(DbError::Database)?;
    sqlx::query!("DELETE FROM login_attempts WHERE expires_at < now()")
        .execute(&mut *tx)
        .await
        .map_err(DbError::Database)?;
    sqlx::query!(
        "INSERT INTO login_attempts (state_hash, code_verifier, nonce, return_to, expires_at)
         VALUES ($1, $2, $3, $4, now() + make_interval(secs => $5::float8))",
        state_hash,
        attempt.code_verifier,
        attempt.nonce,
        attempt.return_to,
        ttl_secs as f64
    )
    .execute(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)
}

/// Remove and return the live attempt for `state_hash`. Each attempt can be
/// used once; an unknown, used or expired state returns `None`.
///
/// # Errors
/// [`DbError::Database`] if the statement fails.
pub async fn take_login_attempt(
    pool: &PgPool,
    state_hash: &[u8],
) -> Result<Option<LoginAttempt>, DbError> {
    sqlx::query_as!(
        LoginAttempt,
        "DELETE FROM login_attempts WHERE state_hash = $1 AND expires_at > now()
         RETURNING code_verifier, nonce, return_to",
        state_hash
    )
    .fetch_optional(pool)
    .await
    .map_err(DbError::Database)
}

/// Create a session for `subject` that ends after `absolute_secs`, and
/// remove expired sessions.
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn create_session(
    pool: &PgPool,
    id_hash: &[u8],
    subject: &str,
    absolute_secs: i64,
) -> Result<(), DbError> {
    let mut tx = pool.begin().await.map_err(DbError::Database)?;
    sqlx::query!("DELETE FROM sessions WHERE expires_at < now()")
        .execute(&mut *tx)
        .await
        .map_err(DbError::Database)?;
    sqlx::query!(
        "INSERT INTO sessions (id_hash, subject, expires_at)
         VALUES ($1, $2, now() + make_interval(secs => $3::float8))",
        id_hash,
        subject,
        absolute_secs as f64
    )
    .execute(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)
}

/// The subject of a live session, recording the use. A session is live
/// until its absolute expiry and while it was used within `idle_secs`.
///
/// # Errors
/// [`DbError::Database`] if the statement fails.
pub async fn touch_session(
    pool: &PgPool,
    id_hash: &[u8],
    idle_secs: i64,
) -> Result<Option<String>, DbError> {
    sqlx::query_scalar!(
        "UPDATE sessions SET last_seen_at = now()
         WHERE id_hash = $1
           AND expires_at > now()
           AND last_seen_at > now() - make_interval(secs => $2::float8)
         RETURNING subject",
        id_hash,
        idle_secs as f64
    )
    .fetch_optional(pool)
    .await
    .map_err(DbError::Database)
}

/// End a session. Ending an unknown session is not an error.
///
/// # Errors
/// [`DbError::Database`] if the statement fails.
pub async fn delete_session(pool: &PgPool, id_hash: &[u8]) -> Result<(), DbError> {
    sqlx::query!("DELETE FROM sessions WHERE id_hash = $1", id_hash)
        .execute(pool)
        .await
        .map_err(DbError::Database)?;
    Ok(())
}
