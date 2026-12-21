//! Workspace-scoped access (docs/BRIEF.md §5 Tenancy, threat TM-008).
//!
//! Every query on a workspace-scoped table runs inside a transaction opened
//! by [`begin`], which sets `app.workspace_id` and `app.user_id` as
//! transaction-local settings. The row-level security policies in migration
//! 0004 read them, so a query that forgets a `WHERE workspace_id = …` still
//! cannot see or change another workspace's rows.

use serde_json::Value;
use shipsure_domain::{
    Role,
    ids::{AuditEventId, Id, IdKind, ProjectId, UserId, WorkspaceId},
};
use sqlx::{PgPool, Postgres, Transaction};

use crate::DbError;

/// A new id of kind `K`, from a UUIDv7 (time-ordered).
#[must_use]
pub fn new_id<K: IdKind>() -> Id<K> {
    Id::from_u128(uuid::Uuid::now_v7().as_u128())
}

/// Who a transaction acts for. Either part may be absent: sign-in knows no
/// workspace yet, and a scope with neither part sees nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scope {
    /// The signed-in user.
    pub user: Option<UserId>,
    /// The workspace the request acts in.
    pub workspace: Option<WorkspaceId>,
}

impl Scope {
    /// A user acting in a workspace.
    #[must_use]
    pub fn member(user: &UserId, workspace: &WorkspaceId) -> Self {
        Self {
            user: Some(user.clone()),
            workspace: Some(workspace.clone()),
        }
    }

    /// A user with no workspace chosen.
    #[must_use]
    pub fn user(user: &UserId) -> Self {
        Self {
            user: Some(user.clone()),
            workspace: None,
        }
    }
}

/// Open a transaction for `scope`. The settings end with the transaction.
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn begin(
    pool: &PgPool,
    scope: &Scope,
) -> Result<Transaction<'static, Postgres>, DbError> {
    let mut tx = pool.begin().await.map_err(DbError::Database)?;
    sqlx::query!(
        "SELECT set_config('app.workspace_id', $1, true) AS workspace, set_config('app.user_id', $2, true) AS user_id",
        scope.workspace.as_ref().map_or("", Id::as_str),
        scope.user.as_ref().map_or("", Id::as_str),
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    Ok(tx)
}

pub(crate) fn parse<K: IdKind>(text: &str) -> Result<Id<K>, DbError> {
    Id::parse(text).map_err(|_| DbError::InvalidConfig)
}

/// The user for a sign-in `subject`, created on first sign-in. `subject`
/// must come from a validated token.
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn ensure_user(pool: &PgPool, subject: &str, email: &str) -> Result<UserId, DbError> {
    let mut tx = begin(pool, &Scope::default()).await?;
    let existing = sqlx::query_scalar!("SELECT app_user_id_for_subject($1)", subject)
        .fetch_one(&mut *tx)
        .await
        .map_err(DbError::Database)?;
    if let Some(id) = existing {
        tx.commit().await.map_err(DbError::Database)?;
        return parse(&id);
    }
    tx.commit().await.map_err(DbError::Database)?;
    let id: UserId = new_id();
    let mut tx = begin(pool, &Scope::user(&id)).await?;
    sqlx::query!(
        "INSERT INTO users (id, subject, email) VALUES ($1, $2, $3)",
        id.as_str(),
        subject,
        email
    )
    .execute(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    Ok(id)
}

/// Append an audit event in the transaction's workspace. `actor` and
/// `subject` are ids; `details` holds ids and codes only, never personal
/// data or secrets.
///
/// # Errors
/// [`DbError::Database`] if the insert fails (including when the event's
/// workspace is not the transaction's).
pub async fn record_audit(
    tx: &mut Transaction<'static, Postgres>,
    workspace: &WorkspaceId,
    actor: &str,
    action: &str,
    subject: &str,
    details: &Value,
) -> Result<AuditEventId, DbError> {
    let id: AuditEventId = new_id();
    sqlx::query!(
        "INSERT INTO audit_events (id, workspace_id, actor, action, subject, details)
         VALUES ($1, $2, $3, $4, $5, $6)",
        id.as_str(),
        workspace.as_str(),
        actor,
        action,
        subject,
        details
    )
    .execute(&mut **tx)
    .await
    .map_err(DbError::Database)?;
    Ok(id)
}

/// Create a workspace with `owner` as its first owner, and audit it.
///
/// # Errors
/// [`DbError::Database`] if a statement fails.
pub async fn create_workspace(
    pool: &PgPool,
    owner: &UserId,
    name: &str,
) -> Result<WorkspaceId, DbError> {
    let workspace: WorkspaceId = new_id();
    let mut tx = begin(pool, &Scope::member(owner, &workspace)).await?;
    insert_workspace(&mut tx, owner, &workspace, name, None).await?;
    tx.commit().await.map_err(DbError::Database)?;
    Ok(workspace)
}

/// Insert `workspace` with `owner` as its first owner and audit it, in a
/// transaction scoped to that workspace.
pub(crate) async fn insert_workspace(
    tx: &mut Transaction<'static, Postgres>,
    owner: &UserId,
    workspace: &WorkspaceId,
    name: &str,
    creation_key: Option<&str>,
) -> Result<(), DbError> {
    sqlx::query!(
        "INSERT INTO workspaces (id, name, created_by, creation_key) VALUES ($1, $2, $3, $4)",
        workspace.as_str(),
        name,
        owner.as_str(),
        creation_key
    )
    .execute(&mut **tx)
    .await
    .map_err(DbError::Database)?;
    sqlx::query!(
        "INSERT INTO memberships (workspace_id, user_id, role) VALUES ($1, $2, $3)",
        workspace.as_str(),
        owner.as_str(),
        Role::Owner.as_str()
    )
    .execute(&mut **tx)
    .await
    .map_err(DbError::Database)?;
    record_audit(
        tx,
        workspace,
        owner.as_str(),
        "workspace.created",
        workspace.as_str(),
        &serde_json::json!({}),
    )
    .await?;
    Ok(())
}

/// A workspace the user belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceSummary {
    /// Its id.
    pub id: WorkspaceId,
    /// Its name.
    pub name: String,
    /// The user's role in it.
    pub role: Role,
}

/// The workspaces `user` belongs to, oldest first.
///
/// # Errors
/// [`DbError::Database`] if the query fails.
pub async fn list_workspaces(
    pool: &PgPool,
    user: &UserId,
) -> Result<Vec<WorkspaceSummary>, DbError> {
    let mut tx = begin(pool, &Scope::user(user)).await?;
    let rows = sqlx::query!(
        "SELECT w.id, w.name, m.role FROM workspaces w
         JOIN memberships m ON m.workspace_id = w.id AND m.user_id = $1
         ORDER BY w.id",
        user.as_str()
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    rows.into_iter()
        .map(|r| {
            Ok(WorkspaceSummary {
                id: parse(&r.id)?,
                name: r.name,
                role: r.role.parse().map_err(|_| DbError::InvalidConfig)?,
            })
        })
        .collect()
}

/// The role of `user` in `workspace`, if they are a member.
///
/// # Errors
/// [`DbError::Database`] if the query fails.
pub async fn membership_role(
    pool: &PgPool,
    user: &UserId,
    workspace: &WorkspaceId,
) -> Result<Option<Role>, DbError> {
    let mut tx = begin(pool, &Scope::member(user, workspace)).await?;
    let role = sqlx::query_scalar!(
        "SELECT role FROM memberships WHERE workspace_id = $1 AND user_id = $2",
        workspace.as_str(),
        user.as_str()
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    role.map(|r| r.parse().map_err(|_| DbError::InvalidConfig))
        .transpose()
}

/// The outbox topic that asks the worker to create a project's repository.
pub const REPOSITORY_TOPIC: &str = "project.repository";

/// What a new project is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewProject {
    /// Display name.
    pub name: String,
    /// Unique within the workspace; lowercase letters, digits and hyphens.
    pub slug: String,
    /// Backend stack, for example `rust-actix`.
    pub backend: String,
    /// `static` or `server` (decision 0005).
    pub web_kind: String,
}

/// Create a project in the scope's workspace, and audit it.
///
/// # Errors
/// [`DbError::Database`] if a statement fails, including a duplicate slug.
pub async fn create_project(
    pool: &PgPool,
    actor: &UserId,
    workspace: &WorkspaceId,
    project: &NewProject,
) -> Result<ProjectId, DbError> {
    create_project_with(pool, actor, workspace, project, &serde_json::json!({})).await
}

/// As [`create_project`], adding `extra` (ids and codes only) to the audit
/// event's details, for example the stack recommendation (M1.4).
///
/// # Errors
/// [`DbError::Database`] if a statement fails, including a duplicate slug.
pub async fn create_project_with(
    pool: &PgPool,
    actor: &UserId,
    workspace: &WorkspaceId,
    project: &NewProject,
    extra: &Value,
) -> Result<ProjectId, DbError> {
    let id: ProjectId = new_id();
    let mut tx = begin(pool, &Scope::member(actor, workspace)).await?;
    sqlx::query!(
        "INSERT INTO projects (id, workspace_id, name, slug, backend, web_kind)
         VALUES ($1, $2, $3, $4, $5, $6)",
        id.as_str(),
        workspace.as_str(),
        project.name,
        project.slug,
        project.backend,
        project.web_kind
    )
    .execute(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    record_audit(
        &mut tx,
        workspace,
        actor.as_str(),
        "project.created",
        id.as_str(),
        &{
            let mut details =
                serde_json::json!({ "backend": project.backend, "web_kind": project.web_kind });
            if let (Some(map), Some(more)) = (details.as_object_mut(), extra.as_object()) {
                for (k, v) in more {
                    map.entry(k.clone()).or_insert_with(|| v.clone());
                }
            }
            details
        },
    )
    .await?;
    // The worker creates the project's repository from the templates
    // (M1.5); queued in the same transaction, so a project never exists
    // without its job.
    crate::outbox::enqueue(
        &mut tx,
        REPOSITORY_TOPIC,
        &serde_json::json!({
            "workspace_id": workspace.as_str(),
            "project_id": id.as_str(),
            "name": project.name,
            "slug": project.slug,
            "web_kind": project.web_kind,
            "template_commit": extra.get("template_commit").and_then(Value::as_str).unwrap_or("unknown"),
        }),
    )
    .await?;
    tx.commit().await.map_err(DbError::Database)?;
    Ok(id)
}

/// A project as listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectSummary {
    /// Its id.
    pub id: ProjectId,
    /// Display name.
    pub name: String,
    /// Slug.
    pub slug: String,
}

/// The scope's workspace's active projects, oldest first. The query has no
/// workspace filter of its own: row-level security supplies it.
///
/// # Errors
/// [`DbError::Database`] if the query fails.
pub async fn list_projects(pool: &PgPool, scope: &Scope) -> Result<Vec<ProjectSummary>, DbError> {
    let mut tx = begin(pool, scope).await?;
    let rows =
        sqlx::query!("SELECT id, name, slug FROM projects WHERE status = 'active' ORDER BY id")
            .fetch_all(&mut *tx)
            .await
            .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    rows.into_iter()
        .map(|r| {
            Ok(ProjectSummary {
                id: parse(&r.id)?,
                name: r.name,
                slug: r.slug,
            })
        })
        .collect()
}

/// Append a platform admin action to the platform audit log. `actor` is
/// the admin's sign-in subject, `subject` the account or item acted on;
/// `details` holds ids and codes only.
///
/// # Errors
/// [`DbError::Database`] if the insert fails.
pub async fn record_platform_audit(
    pool: &PgPool,
    actor: &str,
    action: &str,
    subject: &str,
    details: &Value,
) -> Result<AuditEventId, DbError> {
    let id: AuditEventId = new_id();
    sqlx::query!(
        "INSERT INTO platform_audit_events (id, actor, action, subject, details)
         VALUES ($1, $2, $3, $4, $5)",
        id.as_str(),
        actor,
        action,
        subject,
        details
    )
    .execute(pool)
    .await
    .map_err(DbError::Database)?;
    Ok(id)
}

/// Record a project's repository and whether it is ready, in the project's
/// workspace (the worker, M1.5).
///
/// # Errors
/// [`DbError::Database`] if the update fails or the project is not in
/// `workspace`.
pub async fn set_repository(
    pool: &PgPool,
    workspace: &WorkspaceId,
    project: &ProjectId,
    repository: Option<&str>,
    status: &str,
) -> Result<(), DbError> {
    let scope = Scope {
        user: None,
        workspace: Some(workspace.clone()),
    };
    let mut tx = begin(pool, &scope).await?;
    let updated = sqlx::query!(
        "UPDATE projects SET repository = coalesce($2, repository), repository_status = $3 WHERE id = $1",
        project.as_str(),
        repository,
        status
    )
    .execute(&mut *tx)
    .await
    .map_err(DbError::Database)?
    .rows_affected();
    if updated != 1 {
        return Err(DbError::InvalidConfig);
    }
    tx.commit().await.map_err(DbError::Database)?;
    Ok(())
}

/// Record a verified webhook delivery. `false` if it was seen before (a
/// replay), in which case it must not be processed again.
///
/// # Errors
/// [`DbError::Database`] if the insert fails.
pub async fn record_github_delivery(
    pool: &PgPool,
    delivery: uuid::Uuid,
    event: &str,
    action: Option<&str>,
) -> Result<bool, DbError> {
    let inserted = sqlx::query!(
        "INSERT INTO github_deliveries (delivery_id, event, action) VALUES ($1, $2, $3)
         ON CONFLICT (delivery_id) DO NOTHING",
        delivery,
        event,
        action
    )
    .execute(pool)
    .await
    .map_err(DbError::Database)?
    .rows_affected();
    Ok(inserted == 1)
}
