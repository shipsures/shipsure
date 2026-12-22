//! Builder sessions and their sandboxes (Phase 1 M1.6, decision 0041).
//! Every query runs in a workspace scope under row-level security, except
//! the two narrow `SECURITY DEFINER` lookups of migration 0008: the current
//! user's active-session count (the cap) and the reaper's list of active
//! sessions.

use shipsure_domain::ids::{BuilderSessionId, ProjectId, UserId, WorkspaceId};

use crate::{
    DbError, outbox,
    tenancy::{Scope, begin, new_id, parse, record_audit},
};

/// Queued when a session starts: the worker starts its sandbox.
pub const SESSION_START_TOPIC: &str = "session.start";
/// Queued when someone stops a session: the worker stops its sandbox.
pub const SESSION_STOP_TOPIC: &str = "session.stop";

/// A session as the API shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionView {
    /// Its id.
    pub id: BuilderSessionId,
    /// Its project.
    pub project: ProjectId,
    /// `starting`, `running`, `paused`, `stopped` or `failed`.
    pub state: String,
    /// `work/<session id>`.
    pub working_branch: String,
    /// Who started it, if recorded.
    pub started_by: Option<UserId>,
    /// Why it stopped, if it did.
    pub stop_reason: Option<String>,
    /// RFC 3339, UTC.
    pub created_at: String,
}

/// The outcome of a start request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartOutcome {
    /// Started (queued for the worker).
    Started(SessionView),
    /// The project does not exist in this workspace.
    NoProject,
    /// The project's repository is not ready yet.
    RepositoryNotReady,
    /// The user already has `limit` active sessions.
    Limit,
}

/// Start a session on `project` for `actor`, unless the actor already has
/// `limit` active sessions in any workspace (TM-052). Queues
/// [`SESSION_START_TOPIC`] in the same transaction, and audits it.
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn start_session(
    pool: &sqlx::PgPool,
    actor: &UserId,
    workspace: &WorkspaceId,
    project: &ProjectId,
    limit: i64,
) -> Result<StartOutcome, DbError> {
    let mut tx = begin(pool, &Scope::member(actor, workspace)).await?;
    // One start at a time per user, so two requests cannot both pass the cap.
    sqlx::query!(
        r#"SELECT 1 AS "one!" FROM pg_advisory_xact_lock(hashtext('builder-start:' || $1))"#,
        actor.as_str()
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    let Some(p) = sqlx::query!(
        "SELECT repository_status, repository FROM projects WHERE id = $1 AND status = 'active'",
        project.as_str()
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::Database)?
    else {
        return Ok(StartOutcome::NoProject);
    };
    if p.repository_status != "ready" || p.repository.is_none() {
        return Ok(StartOutcome::RepositoryNotReady);
    }
    let active = sqlx::query_scalar!(r#"SELECT app_active_sessions_for_user() AS "n!""#)
        .fetch_one(&mut *tx)
        .await
        .map_err(DbError::Database)?;
    if active >= limit {
        return Ok(StartOutcome::Limit);
    }
    let id: BuilderSessionId = new_id();
    let branch = format!("work/{}", id.as_str());
    let created_at = sqlx::query_scalar!(
        r#"INSERT INTO builder_sessions (id, workspace_id, project_id, working_branch, started_by)
           VALUES ($1, $2, $3, $4, $5)
           RETURNING to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS "created_at!""#,
        id.as_str(),
        workspace.as_str(),
        project.as_str(),
        branch,
        actor.as_str()
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    record_audit(
        &mut tx,
        workspace,
        actor.as_str(),
        "session.started",
        id.as_str(),
        &serde_json::json!({ "project_id": project.as_str() }),
    )
    .await?;
    outbox::enqueue(
        &mut tx,
        SESSION_START_TOPIC,
        &serde_json::json!({ "workspace_id": workspace.as_str(), "session_id": id.as_str() }),
    )
    .await?;
    tx.commit().await.map_err(DbError::Database)?;
    Ok(StartOutcome::Started(SessionView {
        id,
        project: project.clone(),
        state: "starting".to_owned(),
        working_branch: branch,
        started_by: Some(actor.clone()),
        stop_reason: None,
        created_at,
    }))
}

/// The session `session` in the scope's workspace, marking it as used now
/// (a read is activity: the idle stop counts from the last one).
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn touch_session(
    pool: &sqlx::PgPool,
    scope: &Scope,
    session: &BuilderSessionId,
) -> Result<Option<SessionView>, DbError> {
    let mut tx = begin(pool, scope).await?;
    let row = sqlx::query!(
        r#"UPDATE builder_sessions
           SET last_seen_at = CASE WHEN state IN ('starting', 'running') THEN now() ELSE last_seen_at END
           WHERE id = $1
           RETURNING id, project_id, state, working_branch, started_by, stop_reason,
                     to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS "created_at!""#,
        session.as_str()
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    row.map(|r| {
        Ok(SessionView {
            id: parse(&r.id)?,
            project: parse(&r.project_id)?,
            state: r.state,
            working_branch: r.working_branch,
            started_by: r.started_by.as_deref().map(parse).transpose()?,
            stop_reason: r.stop_reason,
            created_at: r.created_at,
        })
    })
    .transpose()
}

/// Ask for `session` to stop: audits and queues [`SESSION_STOP_TOPIC`].
/// `false` if there is no such session in the workspace.
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn request_stop(
    pool: &sqlx::PgPool,
    actor: &UserId,
    workspace: &WorkspaceId,
    session: &BuilderSessionId,
) -> Result<bool, DbError> {
    let mut tx = begin(pool, &Scope::member(actor, workspace)).await?;
    let found = sqlx::query_scalar!(
        "SELECT state FROM builder_sessions WHERE id = $1",
        session.as_str()
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    let Some(state) = found else {
        return Ok(false);
    };
    if state == "starting" || state == "running" {
        record_audit(
            &mut tx,
            workspace,
            actor.as_str(),
            "session.stop_requested",
            session.as_str(),
            &serde_json::json!({}),
        )
        .await?;
        outbox::enqueue(
            &mut tx,
            SESSION_STOP_TOPIC,
            &serde_json::json!({ "workspace_id": workspace.as_str(), "session_id": session.as_str(), "reason": "stopped-by-user" }),
        )
        .await?;
    }
    tx.commit().await.map_err(DbError::Database)?;
    Ok(true)
}

/// What the worker needs to start a session's sandbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionStart {
    /// `<organisation>/<name>`.
    pub repository: String,
    /// `static` or `server`.
    pub web_kind: String,
    /// `work/<session id>`.
    pub working_branch: String,
    /// The session's state.
    pub state: String,
    /// The sandbox reference, if one was started.
    pub sandbox: Option<String>,
}

pub(crate) fn worker_scope(workspace: &WorkspaceId) -> Scope {
    Scope {
        user: None,
        workspace: Some(workspace.clone()),
    }
}

/// The session's repository, web kind, state and sandbox (the worker).
///
/// # Errors
/// [`DbError::Database`] if the query fails.
pub async fn session_for_start(
    pool: &sqlx::PgPool,
    workspace: &WorkspaceId,
    session: &BuilderSessionId,
) -> Result<Option<SessionStart>, DbError> {
    let mut tx = begin(pool, &worker_scope(workspace)).await?;
    let row = sqlx::query!(
        "SELECT p.repository, p.web_kind, s.working_branch, s.state, s.sandbox
         FROM builder_sessions s JOIN projects p ON p.workspace_id = s.workspace_id AND p.id = s.project_id
         WHERE s.id = $1",
        session.as_str()
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    Ok(row.and_then(|r| {
        Some(SessionStart {
            repository: r.repository?,
            web_kind: r.web_kind,
            working_branch: r.working_branch,
            state: r.state,
            sandbox: r.sandbox,
        })
    }))
}

/// Record the session's sandbox and state, if the session is still active
/// (a stopped session never comes back). `false` if nothing changed.
///
/// # Errors
/// [`DbError::Database`] if the update fails.
pub async fn set_sandbox(
    pool: &sqlx::PgPool,
    workspace: &WorkspaceId,
    session: &BuilderSessionId,
    sandbox: &str,
    state: &str,
) -> Result<bool, DbError> {
    let mut tx = begin(pool, &worker_scope(workspace)).await?;
    let n = sqlx::query!(
        "UPDATE builder_sessions SET sandbox = $2, state = $3, updated_at = now()
         WHERE id = $1 AND state IN ('starting', 'running')",
        session.as_str(),
        sandbox,
        state
    )
    .execute(&mut *tx)
    .await
    .map_err(DbError::Database)?
    .rows_affected();
    tx.commit().await.map_err(DbError::Database)?;
    Ok(n == 1)
}

/// End an active session as `stopped` or `failed`, with a reason, and
/// audit it. `false` if it had already ended.
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn end_session(
    pool: &sqlx::PgPool,
    workspace: &WorkspaceId,
    session: &BuilderSessionId,
    state: &str,
    reason: &str,
) -> Result<bool, DbError> {
    let mut tx = begin(pool, &worker_scope(workspace)).await?;
    let n = sqlx::query!(
        "UPDATE builder_sessions SET state = $2, stop_reason = $3, updated_at = now()
         WHERE id = $1 AND state IN ('starting', 'running')",
        session.as_str(),
        state,
        reason
    )
    .execute(&mut *tx)
    .await
    .map_err(DbError::Database)?
    .rows_affected();
    if n == 1 {
        record_audit(
            &mut tx,
            workspace,
            "worker",
            if state == "failed" {
                "session.failed"
            } else {
                "session.stopped"
            },
            session.as_str(),
            &serde_json::json!({ "reason": reason }),
        )
        .await?;
    }
    tx.commit().await.map_err(DbError::Database)?;
    Ok(n == 1)
}

/// An active session, for the reaper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveSession {
    /// Its id.
    pub id: BuilderSessionId,
    /// Its workspace.
    pub workspace: WorkspaceId,
    /// `starting` or `running`.
    pub state: String,
    /// The sandbox reference, once started.
    pub sandbox: Option<String>,
    /// Seconds since it was created.
    pub age_seconds: i64,
    /// Seconds since it was last used.
    pub idle_seconds: i64,
}

/// Every active session in every workspace (the worker's reaper).
///
/// # Errors
/// [`DbError::Database`] if the query fails.
pub async fn active_sessions(pool: &sqlx::PgPool) -> Result<Vec<ActiveSession>, DbError> {
    let rows = sqlx::query!(
        r#"SELECT id AS "id!", workspace_id AS "workspace_id!", state AS "state!", sandbox,
                  extract(epoch FROM now() - created_at)::bigint AS "age!",
                  extract(epoch FROM now() - last_seen_at)::bigint AS "idle!"
           FROM app_active_builder_sessions()"#
    )
    .fetch_all(pool)
    .await
    .map_err(DbError::Database)?;
    rows.into_iter()
        .map(|r| {
            Ok(ActiveSession {
                id: parse(&r.id)?,
                workspace: parse(&r.workspace_id)?,
                state: r.state,
                sandbox: r.sandbox,
                age_seconds: r.age,
                idle_seconds: r.idle,
            })
        })
        .collect()
}
