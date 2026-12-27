//! Builder chat, checkpoints and undo (Phase 1 M1.7, decision 0043). Every
//! query runs in the session's workspace scope under row-level security.
//! Messages and checkpoints are append-only for the application role; an
//! undo is queued for the worker, which adds a new commit (TM-051).

use shipsure_domain::ids::{BuilderSessionId, CheckpointId, MessageId, UserId, WorkspaceId};

use crate::{
    DbError,
    builder::{SessionView, worker_scope},
    outbox,
    tenancy::{Scope, begin, new_id, parse, record_audit},
};

/// Queued when someone undoes a checkpoint: the worker adds the commit.
pub const CHECKPOINT_UNDO_TOPIC: &str = "checkpoint.undo";

/// A chat message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageView {
    /// Its id.
    pub id: MessageId,
    /// `customer`, `agent` or `system`.
    pub author: String,
    /// The text.
    pub content: String,
    /// RFC 3339, UTC.
    pub created_at: String,
}

/// A checkpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointView {
    /// Its id.
    pub id: CheckpointId,
    /// `change` or `undo`.
    pub kind: String,
    /// What changed, in plain language (for an undo: what was undone).
    pub summary: String,
    /// For an undo, the checkpoint it undid.
    pub undoes: Option<CheckpointId>,
    /// RFC 3339, UTC.
    pub created_at: String,
}

/// The outcome of sending a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PostOutcome {
    /// Stored.
    Posted(MessageView),
    /// Stored before with the same client key.
    Replayed(MessageView),
    /// No such session in this workspace.
    NoSession,
    /// The session has ended.
    NotActive,
}

/// The outcome of an undo request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoOutcome {
    /// Queued for the worker.
    Queued,
    /// No such session in this workspace.
    NoSession,
    /// No such checkpoint in this session.
    NoCheckpoint,
    /// The session has ended.
    NotActive,
}

const ACTIVE: [&str; 2] = ["starting", "running"];

async fn session_state(
    tx: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    session: &BuilderSessionId,
) -> Result<Option<String>, DbError> {
    sqlx::query_scalar!(
        "SELECT state FROM builder_sessions WHERE id = $1",
        session.as_str()
    )
    .fetch_optional(&mut **tx)
    .await
    .map_err(DbError::Database)
}

/// Store a customer message in an active session and count it as
/// activity. A repeated `client_key` returns the first message. The text
/// must already have passed the key check (TM-006).
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn post_message(
    pool: &sqlx::PgPool,
    actor: &UserId,
    workspace: &WorkspaceId,
    session: &BuilderSessionId,
    content: &str,
    client_key: Option<&str>,
) -> Result<PostOutcome, DbError> {
    let mut tx = begin(pool, &Scope::member(actor, workspace)).await?;
    let Some(state) = session_state(&mut tx, session).await? else {
        return Ok(PostOutcome::NoSession);
    };
    if let Some(key) = client_key {
        let earlier = sqlx::query!(
            r#"SELECT id, author, content,
                      to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS "created_at!"
               FROM messages WHERE session_id = $1 AND client_key = $2"#,
            session.as_str(),
            key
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
    }
    if !ACTIVE.contains(&state.as_str()) {
        return Ok(PostOutcome::NotActive);
    }
    let id: MessageId = new_id();
    let created_at = sqlx::query_scalar!(
        r#"INSERT INTO messages (id, workspace_id, session_id, author, content, author_id, client_key)
           VALUES ($1, $2, $3, 'customer', $4, $5, $6)
           RETURNING to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS "created_at!""#,
        id.as_str(),
        workspace.as_str(),
        session.as_str(),
        content,
        actor.as_str(),
        client_key
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    sqlx::query!(
        "UPDATE builder_sessions SET last_seen_at = now() WHERE id = $1",
        session.as_str()
    )
    .execute(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    Ok(PostOutcome::Posted(MessageView {
        id,
        author: "customer".to_owned(),
        content: content.to_owned(),
        created_at,
    }))
}

/// Up to `limit` messages of `session` after `after` (oldest first), or
/// `None` if there is no such session in the scope's workspace.
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn list_messages(
    pool: &sqlx::PgPool,
    scope: &Scope,
    session: &BuilderSessionId,
    after: Option<&MessageId>,
    limit: i64,
) -> Result<Option<Vec<MessageView>>, DbError> {
    let mut tx = begin(pool, scope).await?;
    if session_state(&mut tx, session).await?.is_none() {
        return Ok(None);
    }
    let messages = messages_after(&mut tx, session, after, limit).await?;
    tx.commit().await.map_err(DbError::Database)?;
    Ok(Some(messages))
}

async fn messages_after(
    tx: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    session: &BuilderSessionId,
    after: Option<&MessageId>,
    limit: i64,
) -> Result<Vec<MessageView>, DbError> {
    let rows = sqlx::query!(
        r#"SELECT id, author, content,
                  to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS "created_at!"
           FROM messages WHERE session_id = $1 AND id > $2 ORDER BY id LIMIT $3"#,
        session.as_str(),
        after.map_or("", MessageId::as_str),
        limit
    )
    .fetch_all(&mut **tx)
    .await
    .map_err(DbError::Database)?;
    rows.into_iter()
        .map(|m| {
            Ok(MessageView {
                id: parse(&m.id)?,
                author: m.author,
                content: m.content,
                created_at: m.created_at,
            })
        })
        .collect()
}

async fn checkpoints_after(
    tx: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    session: &BuilderSessionId,
    after: Option<&CheckpointId>,
    limit: i64,
) -> Result<Vec<CheckpointView>, DbError> {
    let rows = sqlx::query!(
        r#"SELECT id, kind, summary, undoes,
                  to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS "created_at!"
           FROM checkpoints WHERE session_id = $1 AND id > $2 ORDER BY id LIMIT $3"#,
        session.as_str(),
        after.map_or("", CheckpointId::as_str),
        limit
    )
    .fetch_all(&mut **tx)
    .await
    .map_err(DbError::Database)?;
    rows.into_iter()
        .map(|c| {
            Ok(CheckpointView {
                id: parse(&c.id)?,
                kind: c.kind,
                summary: c.summary,
                undoes: c.undoes.as_deref().map(parse).transpose()?,
                created_at: c.created_at,
            })
        })
        .collect()
}

/// Up to `limit` checkpoints of `session` after `after` (oldest first), or
/// `None` if there is no such session in the scope's workspace.
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn list_checkpoints(
    pool: &sqlx::PgPool,
    scope: &Scope,
    session: &BuilderSessionId,
    after: Option<&CheckpointId>,
    limit: i64,
) -> Result<Option<Vec<CheckpointView>>, DbError> {
    let mut tx = begin(pool, scope).await?;
    if session_state(&mut tx, session).await?.is_none() {
        return Ok(None);
    }
    let checkpoints = checkpoints_after(&mut tx, session, after, limit).await?;
    tx.commit().await.map_err(DbError::Database)?;
    Ok(Some(checkpoints))
}

/// What the event stream sends: the session, and messages and checkpoints
/// newer than the ones already sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// The session.
    pub session: SessionView,
    /// New messages, oldest first.
    pub messages: Vec<MessageView>,
    /// New checkpoints, oldest first.
    pub checkpoints: Vec<CheckpointView>,
    /// What the agent is doing now, if it said (decision 0052).
    pub activity: Option<Activity>,
}

/// What the agent reported doing, and when (decision 0052).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activity {
    /// One of [`crate::model::ACTIVITY_KINDS`].
    pub kind: String,
    /// RFC 3339, UTC.
    pub since: String,
}

/// One poll of the event stream. With `touch`, an active session counts as
/// used now (an open builder keeps its sandbox from the idle stop).
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn snapshot(
    pool: &sqlx::PgPool,
    scope: &Scope,
    session: &BuilderSessionId,
    after_message: Option<&MessageId>,
    after_checkpoint: Option<&CheckpointId>,
    touch: bool,
) -> Result<Option<Snapshot>, DbError> {
    let mut tx = begin(pool, scope).await?;
    let row = sqlx::query!(
        r#"UPDATE builder_sessions
           SET last_seen_at = CASE WHEN $2 AND state IN ('starting', 'running') THEN now() ELSE last_seen_at END
           WHERE id = $1
           RETURNING id, project_id, state, working_branch, started_by, stop_reason, activity,
                     to_char(activity_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS activity_at,
                     to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS "created_at!""#,
        session.as_str(),
        touch
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    let Some(r) = row else {
        return Ok(None);
    };
    let view = SessionView {
        id: parse(&r.id)?,
        project: parse(&r.project_id)?,
        state: r.state,
        working_branch: r.working_branch,
        started_by: r.started_by.as_deref().map(parse).transpose()?,
        stop_reason: r.stop_reason,
        created_at: r.created_at,
    };
    let activity = match (r.activity, r.activity_at) {
        (Some(kind), Some(since)) => Some(Activity { kind, since }),
        _ => None,
    };
    let messages = messages_after(&mut tx, session, after_message, 100).await?;
    let checkpoints = checkpoints_after(&mut tx, session, after_checkpoint, 100).await?;
    tx.commit().await.map_err(DbError::Database)?;
    Ok(Some(Snapshot {
        session: view,
        messages,
        checkpoints,
        activity,
    }))
}

/// Ask for `checkpoint` to be undone: audits and queues
/// [`CHECKPOINT_UNDO_TOPIC`]. The session must be active.
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn request_undo(
    pool: &sqlx::PgPool,
    actor: &UserId,
    workspace: &WorkspaceId,
    session: &BuilderSessionId,
    checkpoint: &CheckpointId,
) -> Result<UndoOutcome, DbError> {
    let mut tx = begin(pool, &Scope::member(actor, workspace)).await?;
    let Some(state) = session_state(&mut tx, session).await? else {
        return Ok(UndoOutcome::NoSession);
    };
    let found = sqlx::query_scalar!(
        r#"SELECT 1 AS "one!" FROM checkpoints WHERE id = $1 AND session_id = $2"#,
        checkpoint.as_str(),
        session.as_str()
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    if found.is_none() {
        return Ok(UndoOutcome::NoCheckpoint);
    }
    if !ACTIVE.contains(&state.as_str()) {
        return Ok(UndoOutcome::NotActive);
    }
    record_audit(
        &mut tx,
        workspace,
        actor.as_str(),
        "checkpoint.undo_requested",
        checkpoint.as_str(),
        &serde_json::json!({ "session_id": session.as_str() }),
    )
    .await?;
    outbox::enqueue(
        &mut tx,
        CHECKPOINT_UNDO_TOPIC,
        &serde_json::json!({
            "workspace_id": workspace.as_str(),
            "session_id": session.as_str(),
            "checkpoint_id": checkpoint.as_str(),
        }),
    )
    .await?;
    sqlx::query!(
        "UPDATE builder_sessions SET last_seen_at = now() WHERE id = $1",
        session.as_str()
    )
    .execute(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    Ok(UndoOutcome::Queued)
}

/// What the worker needs to undo a checkpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoTarget {
    /// `<organisation>/<name>`.
    pub repository: String,
    /// `work/<session id>`.
    pub working_branch: String,
    /// The checkpoint's commit.
    pub commit_sha: String,
    /// Its summary.
    pub summary: String,
}

/// The checkpoint to undo, with its session's repository and branch (the
/// worker).
///
/// # Errors
/// [`DbError::Database`] if the query fails.
pub async fn undo_target(
    pool: &sqlx::PgPool,
    workspace: &WorkspaceId,
    session: &BuilderSessionId,
    checkpoint: &CheckpointId,
) -> Result<Option<UndoTarget>, DbError> {
    let mut tx = begin(pool, &worker_scope(workspace)).await?;
    let row = sqlx::query!(
        "SELECT p.repository, s.working_branch, c.commit_sha, c.summary
         FROM checkpoints c
         JOIN builder_sessions s ON s.workspace_id = c.workspace_id AND s.id = c.session_id
         JOIN projects p ON p.workspace_id = s.workspace_id AND p.id = s.project_id
         WHERE c.id = $1 AND c.session_id = $2",
        checkpoint.as_str(),
        session.as_str()
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    Ok(row.and_then(|r| {
        Some(UndoTarget {
            repository: r.repository?,
            working_branch: r.working_branch,
            commit_sha: r.commit_sha,
            summary: r.summary,
        })
    }))
}

/// A checkpoint to record.
#[derive(Debug, Clone, Copy)]
pub struct NewCheckpoint<'a> {
    /// The commit on the working branch.
    pub commit_sha: &'a str,
    /// What changed, in plain language.
    pub summary: &'a str,
    /// For an undo, the checkpoint it undid.
    pub undoes: Option<&'a CheckpointId>,
    /// For a reviewer, when the agent made the change (decision 0045).
    pub technical_summary: Option<&'a str>,
}

/// Record a checkpoint of `session` and audit it (the worker). Recording
/// the same commit again returns the first record.
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn record_checkpoint(
    pool: &sqlx::PgPool,
    workspace: &WorkspaceId,
    session: &BuilderSessionId,
    checkpoint: NewCheckpoint<'_>,
) -> Result<CheckpointId, DbError> {
    let mut tx = begin(pool, &worker_scope(workspace)).await?;
    let id: CheckpointId = new_id();
    let kind = if checkpoint.undoes.is_some() {
        "undo"
    } else {
        "change"
    };
    let inserted = sqlx::query_scalar!(
        "INSERT INTO checkpoints (id, workspace_id, session_id, commit_sha, kind, summary, undoes, technical_summary)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (session_id, commit_sha) DO NOTHING
         RETURNING id",
        id.as_str(),
        workspace.as_str(),
        session.as_str(),
        checkpoint.commit_sha,
        kind,
        checkpoint.summary,
        checkpoint.undoes.map(CheckpointId::as_str),
        checkpoint.technical_summary
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    let id = if let Some(new) = inserted {
        record_audit(
            &mut tx,
            workspace,
            "worker",
            if kind == "undo" {
                "checkpoint.undone"
            } else {
                "checkpoint.recorded"
            },
            &new,
            &serde_json::json!({
                "session_id": session.as_str(),
                "commit": checkpoint.commit_sha,
                "undoes": checkpoint.undoes.map(CheckpointId::as_str),
            }),
        )
        .await?;
        parse(&new)?
    } else {
        let existing = sqlx::query_scalar!(
            "SELECT id FROM checkpoints WHERE session_id = $1 AND commit_sha = $2",
            session.as_str(),
            checkpoint.commit_sha
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(DbError::Database)?;
        parse(&existing)?
    };
    tx.commit().await.map_err(DbError::Database)?;
    Ok(id)
}

/// The workspace of a session and its project's repository, for the
/// deploy's seeded checkpoint (the worker). Only repositories of the
/// browser tests (`e2e-…`) are returned.
///
/// # Errors
/// [`DbError::Database`] if the query fails.
pub async fn test_session(
    pool: &sqlx::PgPool,
    workspace: &WorkspaceId,
    session: &BuilderSessionId,
) -> Result<Option<(String, String)>, DbError> {
    let mut tx = begin(pool, &worker_scope(workspace)).await?;
    let row = sqlx::query!(
        "SELECT p.repository, s.working_branch
         FROM builder_sessions s JOIN projects p ON p.workspace_id = s.workspace_id AND p.id = s.project_id
         WHERE s.id = $1 AND s.state IN ('starting', 'running')",
        session.as_str()
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    Ok(row.and_then(|r| {
        let repository = r.repository?;
        let name = repository.rsplit('/').next()?;
        name.starts_with("e2e-")
            .then(|| (repository.clone(), r.working_branch))
    }))
}
