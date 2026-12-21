//! The auth module's queries. Parameterised only.

use sqlx::PgPool;
use uuid::Uuid;

use super::{CurrentUser, IDLE_SECS, Role};
use crate::error::AppError;

/// A stored account.
pub struct Account {
    pub id: Uuid,
    pub password_hash: String,
    pub verified: bool,
}

pub async fn account_by_email(db: &PgPool, email: &str) -> Result<Option<Account>, AppError> {
    let row: Option<(Uuid, String, bool)> = sqlx::query_as(
        "SELECT id, password_hash, email_verified_at IS NOT NULL FROM users WHERE lower(email) = lower($1)",
    )
    .bind(email)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|(id, password_hash, verified)| Account {
        id,
        password_hash,
        verified,
    }))
}

/// Create an unverified account; `None` if the address is taken.
pub async fn create_account(
    db: &PgPool,
    email: &str,
    password_hash: &str,
) -> Result<Option<Uuid>, AppError> {
    let id = Uuid::now_v7();
    let inserted = sqlx::query(
        "INSERT INTO users (id, email, password_hash) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
    )
    .bind(id)
    .bind(email)
    .bind(password_hash)
    .execute(db)
    .await?
    .rows_affected();
    Ok((inserted == 1).then_some(id))
}

pub async fn create_token(
    db: &PgPool,
    user: Uuid,
    purpose: &str,
    hash: &[u8],
    ttl_secs: i64,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO email_tokens (token_hash, user_id, purpose, expires_at)
         VALUES ($1, $2, $3, now() + make_interval(secs => $4))",
    )
    .bind(hash)
    .bind(user)
    .bind(purpose)
    .bind(ttl_secs as f64)
    .execute(db)
    .await?;
    Ok(())
}

/// Use an unused, unexpired token once; the user it belongs to.
pub async fn use_token(db: &PgPool, purpose: &str, hash: &[u8]) -> Result<Option<Uuid>, AppError> {
    let user: Option<Uuid> = sqlx::query_scalar(
        "UPDATE email_tokens SET used_at = now()
         WHERE token_hash = $1 AND purpose = $2 AND used_at IS NULL AND expires_at > now()
         RETURNING user_id",
    )
    .bind(hash)
    .bind(purpose)
    .fetch_optional(db)
    .await?;
    Ok(user)
}

pub async fn mark_verified(db: &PgPool, user: Uuid) -> Result<(), AppError> {
    sqlx::query(
        "UPDATE users SET email_verified_at = coalesce(email_verified_at, now()) WHERE id = $1",
    )
    .bind(user)
    .execute(db)
    .await?;
    Ok(())
}

/// Set a new password, end every session and void other reset links, in
/// one transaction.
pub async fn reset_password(db: &PgPool, user: Uuid, password_hash: &str) -> Result<(), AppError> {
    let mut tx = db.begin().await?;
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(user)
        .bind(password_hash)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(user)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE email_tokens SET used_at = now() WHERE user_id = $1 AND purpose = 'reset' AND used_at IS NULL")
        .bind(user)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn create_session(
    db: &PgPool,
    user: Uuid,
    id_hash: &[u8],
    ttl_secs: i64,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO sessions (id_hash, user_id, expires_at) VALUES ($1, $2, now() + make_interval(secs => $3))",
    )
    .bind(id_hash)
    .bind(user)
    .bind(ttl_secs as f64)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn delete_session(db: &PgPool, id_hash: &[u8]) -> Result<(), AppError> {
    sqlx::query("DELETE FROM sessions WHERE id_hash = $1")
        .bind(id_hash)
        .execute(db)
        .await?;
    Ok(())
}

/// The user of a live session, marking it used. A session past its end or
/// idle for too long is deleted and gives `None`.
pub async fn session_user(db: &PgPool, id_hash: &[u8]) -> Result<Option<CurrentUser>, AppError> {
    let row: Option<(Uuid, String, String)> = sqlx::query_as(
        "UPDATE sessions s SET last_seen_at = now()
         FROM users u
         WHERE s.id_hash = $1 AND u.id = s.user_id
           AND s.expires_at > now()
           AND s.last_seen_at > now() - make_interval(secs => $2)
         RETURNING u.id, u.email, u.role",
    )
    .bind(id_hash)
    .bind(IDLE_SECS as f64)
    .fetch_optional(db)
    .await?;
    let Some((id, email, role)) = row else {
        delete_session(db, id_hash).await?;
        return Ok(None);
    };
    let role = Role::parse(&role).ok_or_else(|| AppError::internal("unknown role"))?;
    Ok(Some(CurrentUser { id, email, role }))
}

/// Set a user's role; `false` if there is no such user.
pub async fn set_role(db: &PgPool, user: Uuid, role: Role) -> Result<bool, AppError> {
    let changed = sqlx::query("UPDATE users SET role = $2 WHERE id = $1")
        .bind(user)
        .bind(role.as_str())
        .execute(db)
        .await?
        .rows_affected();
    Ok(changed == 1)
}
