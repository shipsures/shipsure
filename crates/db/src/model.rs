//! What the model proxy reads and writes (Phase 1 M1.8, decision 0045):
//! the session behind a credential, model spend against the budgets, usage
//! per call, and the runner's side of the chat. Every query runs in the
//! session's workspace scope under row-level security; the platform-wide
//! spend comes from one `SECURITY DEFINER` function that returns a number.
//! Amounts are whole micro-dollars (USD 1 = 1,000,000).

use shipsure_domain::ids::{BuilderSessionId, MessageId, UsageId, WorkspaceId};

use crate::{
    DbError,
    builder::worker_scope,
    chat::{MessageView, PostOutcome},
    outbox,
    tenancy::{begin, new_id, parse},
};

/// Queued when the runner reports a pushed commit: the worker checks that
/// it is the branch head, then records the checkpoint.
pub const CHECKPOINT_RECORD_TOPIC: &str = "checkpoint.record";

const ACTIVE: [&str; 2] = ["starting", "running"];

/// What the agent may say it is doing (decision 0052); the table's check
/// constraint holds the same list.
pub const ACTIVITY_KINDS: [&str; 5] = ["thinking", "reading", "changing", "checking", "saving"];

/// The session behind a model-proxy credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSession {
    /// `starting`, `running`, `paused`, `stopped` or `failed`.
    pub state: String,
    /// The app's repository, `<organisation>/<name>`, once it exists.
    pub repository: Option<String>,
    /// `work/<session id>`.
    pub working_branch: String,
}

impl ModelSession {
    /// Whether the session still runs, so its credential may be used.
    #[must_use]
    pub fn active(&self) -> bool {
        ACTIVE.contains(&self.state.as_str())
    }
}

/// The session, if it exists in `workspace`. Row-level security already
/// hides other workspaces' sessions; the explicit filter keeps that true
/// even for a role that bypasses it.
///
/// # Errors
/// [`DbError::Database`] if the query fails.
pub async fn session(
    pool: &sqlx::PgPool,
    workspace: &WorkspaceId,
    session: &BuilderSessionId,
) -> Result<Option<ModelSession>, DbError> {
    let mut tx = begin(pool, &worker_scope(workspace)).await?;
    let row = sqlx::query!(
        "SELECT s.state, s.working_branch, p.repository
         FROM builder_sessions s JOIN projects p ON p.id = s.project_id
         WHERE s.id = $1 AND s.workspace_id = $2",
        session.as_str(),
        workspace.as_str()
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    Ok(row.map(|r| ModelSession {
        state: r.state,
        repository: r.repository,
        working_branch: r.working_branch,
    }))
}

/// Model spend so far, in micro-dollars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spend {
    /// This session, all time.
    pub session: i64,
    /// This workspace, since the start of the period.
    pub workspace: i64,
    /// The whole platform, since the start of the period.
    pub platform: i64,
}

/// Model spend of `session`, its workspace and the platform since `since`
/// (RFC 3339, the start of the calendar month).
///
/// # Errors
/// [`DbError::Database`] if the query fails.
pub async fn spend(
    pool: &sqlx::PgPool,
    workspace: &WorkspaceId,
    session: &BuilderSessionId,
    since: &str,
) -> Result<Spend, DbError> {
    let mut tx = begin(pool, &worker_scope(workspace)).await?;
    let row = sqlx::query!(
        r#"SELECT
             (SELECT coalesce(sum(cost_usd), 0) * 1000000 FROM usage_events
               WHERE session_id = $1 AND kind LIKE 'model.%')::bigint AS "session!",
             (SELECT coalesce(sum(cost_usd), 0) * 1000000 FROM usage_events
               WHERE workspace_id = $2 AND kind LIKE 'model.%' AND created_at >= $3::text::timestamptz)::bigint AS "workspace!",
             (app_platform_model_spend($3::text::timestamptz) * 1000000)::bigint AS "platform!""#,
        session.as_str(),
        workspace.as_str(),
        since
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    Ok(Spend {
        session: row.session,
        workspace: row.workspace,
        platform: row.platform,
    })
}

/// One model call's usage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelUsage {
    /// Input tokens.
    pub input_tokens: i64,
    /// Output tokens.
    pub output_tokens: i64,
    /// What the input cost, micro-dollars.
    pub input_cost: i64,
    /// What the output cost, micro-dollars.
    pub output_cost: i64,
}

/// Record a model call's usage for `session`: two `usage_events` rows and
/// the session's token counts.
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn record_usage(
    pool: &sqlx::PgPool,
    workspace: &WorkspaceId,
    session: &BuilderSessionId,
    usage: ModelUsage,
) -> Result<(), DbError> {
    let mut tx = begin(pool, &worker_scope(workspace)).await?;
    for (kind, quantity, cost) in [
        ("model.input_tokens", usage.input_tokens, usage.input_cost),
        (
            "model.output_tokens",
            usage.output_tokens,
            usage.output_cost,
        ),
    ] {
        let id: UsageId = new_id();
        sqlx::query!(
            "INSERT INTO usage_events (id, workspace_id, session_id, kind, quantity, cost_usd)
             VALUES ($1, $2, $3, $4, $5, $6::bigint / 1000000.0)",
            id.as_str(),
            workspace.as_str(),
            session.as_str(),
            kind,
            quantity.max(0),
            cost.max(0)
        )
        .execute(&mut *tx)
        .await
        .map_err(DbError::Database)?;
    }
    sqlx::query!(
        "UPDATE builder_sessions
         SET input_tokens = input_tokens + $2, output_tokens = output_tokens + $3,
             last_seen_at = now(), updated_at = now()
         WHERE id = $1",
        session.as_str(),
        usage.input_tokens.max(0),
        usage.output_tokens.max(0)
    )
    .execute(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    Ok(())
}

/// Up to `limit` messages of `session` after `after`, oldest first, for
/// the runner. `None` if there is no such session.
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn messages(
    pool: &sqlx::PgPool,
    workspace: &WorkspaceId,
    session: &BuilderSessionId,
    after: Option<&MessageId>,
    limit: i64,
) -> Result<Option<Vec<MessageView>>, DbError> {
    crate::chat::list_messages(pool, &worker_scope(workspace), session, after, limit).await
}

/// Store the agent's reply in an active session. A repeated `client_key`
/// returns the first message. The text must already have passed the key
/// check (TM-006).
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn post_agent_message(
    pool: &sqlx::PgPool,
    workspace: &WorkspaceId,
    session: &BuilderSessionId,
    content: &str,
    client_key: &str,
) -> Result<PostOutcome, DbError> {
    let mut tx = begin(pool, &worker_scope(workspace)).await?;
    let state = sqlx::query_scalar!(
        "SELECT state FROM builder_sessions WHERE id = $1",
        session.as_str()
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    let Some(state) = state else {
        return Ok(PostOutcome::NoSession);
    };
    let earlier = sqlx::query!(
        r#"SELECT id, author, content,
                  to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS "created_at!"
           FROM messages WHERE session_id = $1 AND client_key = $2"#,
        session.as_str(),
        client_key
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    if let Some(m) = earlier {
        return Ok(PostOutcome::Replayed(MessageView {
            id: parse(&m.id)?,
            author: m.author,
            content: m.content,
            created_at: m.created_at,
        }));
    }
    if !ACTIVE.contains(&state.as_str()) {
        return Ok(PostOutcome::NotActive);
    }
    let id: MessageId = new_id();
    // The reply ends the request: the builder stops showing progress.
    sqlx::query!(
        "UPDATE builder_sessions SET activity = NULL, activity_at = NULL WHERE id = $1",
        session.as_str()
    )
    .execute(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    let created_at = sqlx::query_scalar!(
        r#"INSERT INTO messages (id, workspace_id, session_id, author, content, client_key)
           VALUES ($1, $2, $3, 'agent', $4, $5)
           RETURNING to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS "created_at!""#,
        id.as_str(),
        workspace.as_str(),
        session.as_str(),
        content,
        client_key
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    Ok(PostOutcome::Posted(MessageView {
        id,
        author: "agent".to_owned(),
        content: content.to_owned(),
        created_at,
    }))
}

/// Record what the agent is doing now in an active session. Returns
/// `false` if the session does not exist or has ended; `kind` must be one
/// of [`ACTIVITY_KINDS`].
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn report_activity(
    pool: &sqlx::PgPool,
    workspace: &WorkspaceId,
    session: &BuilderSessionId,
    kind: &str,
) -> Result<bool, DbError> {
    let mut tx = begin(pool, &worker_scope(workspace)).await?;
    let updated = sqlx::query_scalar!(
        "UPDATE builder_sessions SET activity = $2, activity_at = now()
         WHERE id = $1 AND state IN ('starting', 'running')
         RETURNING id",
        session.as_str(),
        kind
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    Ok(updated.is_some())
}

/// A pushed commit the runner reports.
#[derive(Debug, Clone, Copy)]
pub struct ReportedCheckpoint<'a> {
    /// The commit, 40 hexadecimal characters.
    pub commit_sha: &'a str,
    /// For the customer, in plain language.
    pub summary: &'a str,
    /// For a reviewer.
    pub technical_summary: &'a str,
}

/// Queue [`CHECKPOINT_RECORD_TOPIC`] for an active session. Returns
/// `false` if the session does not exist or has ended.
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn report_checkpoint(
    pool: &sqlx::PgPool,
    workspace: &WorkspaceId,
    session: &BuilderSessionId,
    checkpoint: ReportedCheckpoint<'_>,
) -> Result<bool, DbError> {
    let mut tx = begin(pool, &worker_scope(workspace)).await?;
    let state = sqlx::query_scalar!(
        "SELECT state FROM builder_sessions WHERE id = $1",
        session.as_str()
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    if !state.is_some_and(|s| ACTIVE.contains(&s.as_str())) {
        return Ok(false);
    }
    outbox::enqueue(
        &mut tx,
        CHECKPOINT_RECORD_TOPIC,
        &serde_json::json!({
            "workspace_id": workspace.as_str(),
            "session_id": session.as_str(),
            "commit": checkpoint.commit_sha,
            "summary": checkpoint.summary,
            "technical_summary": checkpoint.technical_summary,
        }),
    )
    .await?;
    tx.commit().await.map_err(DbError::Database)?;
    Ok(true)
}
