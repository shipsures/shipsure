//! Workspaces, members and invitations (Phase 1 M1.2, decision 0036).
//!
//! Every function runs in a transaction from [`tenancy::begin`], so
//! row-level security confines it to one workspace. The API's route gate
//! has already checked the caller's role before a function that changes a
//! workspace is called; the functions still refuse what the database rules
//! forbid (the last owner, an invitation for another address).

use shipsure_domain::{
    Role,
    ids::{InvitationId, UserId, WorkspaceId},
};
use sqlx::PgPool;

use crate::{
    DbError,
    tenancy::{self, Scope, WorkspaceSummary, begin, new_id, parse},
};

/// Why a workspace operation was refused.
#[derive(Debug, thiserror::Error)]
pub enum AccessError {
    /// The database failed.
    #[error(transparent)]
    Db(#[from] DbError),
    /// The caller already created as many workspaces as allowed.
    #[error("workspace limit reached")]
    Limit,
    /// The change would leave the workspace without an owner.
    #[error("the last owner cannot be removed")]
    LastOwner,
    /// No such member, or no open invitation for that token.
    #[error("not found")]
    NotFound,
    /// The invitation is for another email address.
    #[error("invitation is for another address")]
    WrongAccount,
}

fn db(error: sqlx::Error) -> AccessError {
    AccessError::Db(DbError::Database(error))
}

/// The user for a sign-in `subject`, if they have signed in in a browser
/// before (that is when the user row is created).
///
/// # Errors
/// [`DbError::Database`] if the query fails.
pub async fn user_for_subject(pool: &PgPool, subject: &str) -> Result<Option<UserId>, DbError> {
    let mut tx = begin(pool, &Scope::default()).await?;
    let id = sqlx::query_scalar!("SELECT app_user_id_for_subject($1)", subject)
        .fetch_one(&mut *tx)
        .await
        .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    id.as_deref().map(parse).transpose()
}

/// A created (or, for a repeated idempotency key, earlier created) workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Created {
    /// Its id.
    pub id: WorkspaceId,
    /// Whether this answer replays an earlier request with the same key.
    pub replayed: bool,
}

/// Create a workspace owned by `owner`. A repeated `creation_key` from the
/// same user returns the first workspace instead of a second one. Refused
/// with [`AccessError::Limit`] once `owner` has created `cap` workspaces.
///
/// # Errors
/// [`AccessError::Limit`], or [`AccessError::Db`] if a statement fails.
pub async fn create(
    pool: &PgPool,
    owner: &UserId,
    name: &str,
    creation_key: Option<&str>,
    cap: i64,
) -> Result<Created, AccessError> {
    let workspace: WorkspaceId = new_id();
    let mut tx = begin(pool, &Scope::member(owner, &workspace)).await?;
    // One create at a time per user, so the cap and the key hold under
    // concurrent requests.
    sqlx::query!(
        "SELECT pg_advisory_xact_lock(hashtextextended($1, 0)) AS locked",
        owner.as_str()
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    let created = sqlx::query!(r#"SELECT id AS "id!", creation_key FROM app_created_workspaces()"#)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
    if let Some(key) = creation_key
        && let Some(earlier) = created
            .iter()
            .find(|w| w.creation_key.as_deref() == Some(key))
    {
        tx.commit().await.map_err(db)?;
        return Ok(Created {
            id: parse(&earlier.id)?,
            replayed: true,
        });
    }
    if i64::try_from(created.len()).unwrap_or(i64::MAX) >= cap {
        return Err(AccessError::Limit);
    }
    tenancy::insert_workspace(&mut tx, owner, &workspace, name, creation_key).await?;
    tx.commit().await.map_err(db)?;
    Ok(Created {
        id: workspace,
        replayed: false,
    })
}

/// The workspace as `user` sees it, if they are a member.
///
/// # Errors
/// [`DbError::Database`] if the query fails.
pub async fn get(
    pool: &PgPool,
    user: &UserId,
    workspace: &WorkspaceId,
) -> Result<Option<WorkspaceSummary>, DbError> {
    let mut tx = begin(pool, &Scope::member(user, workspace)).await?;
    let row = sqlx::query!(
        "SELECT w.id, w.name, m.role FROM workspaces w
         JOIN memberships m ON m.workspace_id = w.id AND m.user_id = $2
         WHERE w.id = $1",
        workspace.as_str(),
        user.as_str()
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    row.map(|r| summary(&r.id, r.name, &r.role)).transpose()
}

fn summary(id: &str, name: String, role: &str) -> Result<WorkspaceSummary, DbError> {
    Ok(WorkspaceSummary {
        id: parse(id)?,
        name,
        role: role.parse().map_err(|_| DbError::InvalidConfig)?,
    })
}

/// One page of the workspaces `user` belongs to, in id order (oldest
/// first), starting after `after`.
///
/// # Errors
/// [`DbError::Database`] if the query fails.
pub async fn list(
    pool: &PgPool,
    user: &UserId,
    after: Option<&WorkspaceId>,
    limit: i64,
) -> Result<Vec<WorkspaceSummary>, DbError> {
    let mut tx = begin(pool, &Scope::user(user)).await?;
    let rows = sqlx::query!(
        "SELECT w.id, w.name, m.role FROM workspaces w
         JOIN memberships m ON m.workspace_id = w.id AND m.user_id = $1
         WHERE w.id > $2
         ORDER BY w.id
         LIMIT $3",
        user.as_str(),
        after.map_or("", |a| a.as_str()),
        limit
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    rows.into_iter()
        .map(|r| summary(&r.id, r.name, &r.role))
        .collect()
}

/// A workspace member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// The member's user id.
    pub user: UserId,
    /// Their email address.
    pub email: String,
    /// Their role.
    pub role: Role,
}

/// One page of the members of the scope's workspace, in user-id order.
/// Row-level security supplies the workspace.
///
/// # Errors
/// [`DbError::Database`] if the query fails.
pub async fn members(
    pool: &PgPool,
    scope: &Scope,
    after: Option<&UserId>,
    limit: i64,
) -> Result<Vec<Member>, DbError> {
    let mut tx = begin(pool, scope).await?;
    let rows = sqlx::query!(
        "SELECT u.id, u.email, m.role FROM memberships m
         JOIN users u ON u.id = m.user_id
         WHERE m.workspace_id = app_workspace_id() AND u.id > $1
         ORDER BY u.id
         LIMIT $2",
        after.map_or("", |a| a.as_str()),
        limit
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    rows.into_iter()
        .map(|r| {
            Ok(Member {
                user: parse(&r.id)?,
                email: r.email,
                role: r.role.parse().map_err(|_| DbError::InvalidConfig)?,
            })
        })
        .collect()
}

/// An open invitation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invitation {
    /// Its id.
    pub id: InvitationId,
    /// When it stops working, RFC 3339 in UTC.
    pub expires_at: String,
}

/// Invite `email` to `workspace` with `role`, replacing any open invitation
/// for the same address. Only `token_hash` is stored; the token itself goes
/// to the inviter once.
///
/// # Errors
/// [`AccessError::Db`] if a statement fails.
pub async fn invite(
    pool: &PgPool,
    actor: &UserId,
    workspace: &WorkspaceId,
    email: &str,
    role: Role,
    token_hash: &[u8],
    ttl_secs: i64,
) -> Result<Invitation, AccessError> {
    let id: InvitationId = new_id();
    let mut tx = begin(pool, &Scope::member(actor, workspace)).await?;
    sqlx::query!(
        "DELETE FROM invitations WHERE lower(email) = lower($1) AND accepted_at IS NULL",
        email
    )
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    let expires_at = sqlx::query_scalar!(
        r#"INSERT INTO invitations (id, workspace_id, email, role, token_hash, invited_by, expires_at)
           VALUES ($1, $2, $3, $4, $5, $6, now() + make_interval(secs => $7))
           RETURNING to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS "expires_at!""#,
        id.as_str(),
        workspace.as_str(),
        email,
        role.as_str(),
        token_hash,
        actor.as_str(),
        // Whole seconds; f64 holds every realistic lifetime exactly.
        f64::from(i32::try_from(ttl_secs).unwrap_or(i32::MAX))
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    tenancy::record_audit(
        &mut tx,
        workspace,
        actor.as_str(),
        "invitation.created",
        id.as_str(),
        &serde_json::json!({ "role": role.as_str() }),
    )
    .await?;
    tx.commit().await.map_err(db)?;
    Ok(Invitation { id, expires_at })
}

/// Lock the workspace's owners and refuse if `member` is the only one.
async fn keep_an_owner(
    tx: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    member: &UserId,
) -> Result<Role, AccessError> {
    let owners = sqlx::query_scalar!(
        "SELECT user_id FROM memberships
         WHERE workspace_id = app_workspace_id() AND role = 'owner'
         ORDER BY user_id FOR UPDATE"
    )
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    let role = sqlx::query_scalar!(
        "SELECT role FROM memberships WHERE workspace_id = app_workspace_id() AND user_id = $1
         FOR UPDATE",
        member.as_str()
    )
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?
    .ok_or(AccessError::NotFound)?;
    let role: Role = role.parse().map_err(|_| DbError::InvalidConfig)?;
    if role == Role::Owner && owners.len() <= 1 {
        return Err(AccessError::LastOwner);
    }
    Ok(role)
}

/// Change `member`'s role in `workspace`.
///
/// # Errors
/// [`AccessError::NotFound`] if they are not a member,
/// [`AccessError::LastOwner`] if this would leave no owner, or
/// [`AccessError::Db`].
pub async fn set_role(
    pool: &PgPool,
    actor: &UserId,
    workspace: &WorkspaceId,
    member: &UserId,
    role: Role,
) -> Result<(), AccessError> {
    let mut tx = begin(pool, &Scope::member(actor, workspace)).await?;
    let current = if role == Role::Owner {
        // Promoting never removes an owner; only check membership.
        sqlx::query_scalar!(
            "SELECT role FROM memberships WHERE workspace_id = app_workspace_id() AND user_id = $1
             FOR UPDATE",
            member.as_str()
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(AccessError::NotFound)?
        .parse()
        .map_err(|_| DbError::InvalidConfig)?
    } else {
        keep_an_owner(&mut tx, member).await?
    };
    if current == role {
        tx.commit().await.map_err(db)?;
        return Ok(());
    }
    sqlx::query!(
        "UPDATE memberships SET role = $2 WHERE workspace_id = app_workspace_id() AND user_id = $1",
        member.as_str(),
        role.as_str()
    )
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    tenancy::record_audit(
        &mut tx,
        workspace,
        actor.as_str(),
        "member.role_changed",
        member.as_str(),
        &serde_json::json!({ "from": current.as_str(), "to": role.as_str() }),
    )
    .await?;
    tx.commit().await.map_err(db)?;
    Ok(())
}

/// Remove `member` from `workspace`.
///
/// # Errors
/// [`AccessError::NotFound`] if they are not a member,
/// [`AccessError::LastOwner`] if they are the only owner, or
/// [`AccessError::Db`].
pub async fn remove(
    pool: &PgPool,
    actor: &UserId,
    workspace: &WorkspaceId,
    member: &UserId,
) -> Result<(), AccessError> {
    let mut tx = begin(pool, &Scope::member(actor, workspace)).await?;
    let role = keep_an_owner(&mut tx, member).await?;
    sqlx::query!(
        "DELETE FROM memberships WHERE workspace_id = app_workspace_id() AND user_id = $1",
        member.as_str()
    )
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    tenancy::record_audit(
        &mut tx,
        workspace,
        actor.as_str(),
        "member.removed",
        member.as_str(),
        &serde_json::json!({ "role": role.as_str() }),
    )
    .await?;
    tx.commit().await.map_err(db)?;
    Ok(())
}

/// Accept the open invitation whose token hashes to `token_hash`, as
/// `user`. Their stored (verified) email must match the invitation's. An
/// existing member keeps their current role.
///
/// # Errors
/// [`AccessError::NotFound`] for an unknown, used or expired token,
/// [`AccessError::WrongAccount`] if it is for another address, or
/// [`AccessError::Db`].
pub async fn accept(
    pool: &PgPool,
    user: &UserId,
    token_hash: &[u8],
) -> Result<WorkspaceSummary, AccessError> {
    let mut tx = begin(pool, &Scope::user(user)).await?;
    let workspace = sqlx::query_scalar!("SELECT app_invitation_workspace($1)", token_hash)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(AccessError::NotFound)?;
    tx.commit().await.map_err(db)?;
    let workspace: WorkspaceId = parse(&workspace)?;

    let mut tx = begin(pool, &Scope::member(user, &workspace)).await?;
    let invitation = sqlx::query!(
        "SELECT i.id, i.role, lower(i.email) = lower(u.email) AS \"same_address!\"
         FROM invitations i JOIN users u ON u.id = app_user_id()
         WHERE i.token_hash = $1 AND i.accepted_at IS NULL AND i.expires_at > now()
         FOR UPDATE OF i",
        token_hash
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or(AccessError::NotFound)?;
    if !invitation.same_address {
        return Err(AccessError::WrongAccount);
    }
    sqlx::query!(
        "UPDATE invitations SET accepted_at = now() WHERE id = $1",
        invitation.id
    )
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    let joined = sqlx::query!(
        "INSERT INTO memberships (workspace_id, user_id, role) VALUES ($1, $2, $3)
         ON CONFLICT (workspace_id, user_id) DO NOTHING",
        workspace.as_str(),
        user.as_str(),
        invitation.role
    )
    .execute(&mut *tx)
    .await
    .map_err(db)?
    .rows_affected()
        == 1;
    tenancy::record_audit(
        &mut tx,
        &workspace,
        user.as_str(),
        if joined {
            "member.joined"
        } else {
            "invitation.accepted_by_member"
        },
        &invitation.id,
        &serde_json::json!({ "role": invitation.role }),
    )
    .await?;
    let row = sqlx::query!(
        "SELECT w.id, w.name, m.role FROM workspaces w
         JOIN memberships m ON m.workspace_id = w.id AND m.user_id = $1
         WHERE w.id = app_workspace_id()",
        user.as_str()
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(summary(&row.id, row.name, &row.role)?)
}

/// A project as listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRow {
    /// Its id.
    pub id: shipsure_domain::ids::ProjectId,
    /// Display name.
    pub name: String,
    /// Slug, unique in the workspace.
    pub slug: String,
    /// `static` or `server`.
    pub web_kind: String,
}

/// One page of the scope's workspace's active projects, in id order.
/// Row-level security supplies the workspace.
///
/// # Errors
/// [`DbError::Database`] if the query fails.
pub async fn projects(
    pool: &PgPool,
    scope: &Scope,
    after: Option<&shipsure_domain::ids::ProjectId>,
    limit: i64,
) -> Result<Vec<ProjectRow>, DbError> {
    let mut tx = begin(pool, scope).await?;
    let rows = sqlx::query!(
        "SELECT id, name, slug, web_kind FROM projects
         WHERE status = 'active' AND id > $1
         ORDER BY id
         LIMIT $2",
        after.map_or("", |a| a.as_str()),
        limit
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(DbError::Database)?;
    tx.commit().await.map_err(DbError::Database)?;
    rows.into_iter()
        .map(|r| {
            Ok(ProjectRow {
                id: parse(&r.id)?,
                name: r.name,
                slug: r.slug,
                web_kind: r.web_kind,
            })
        })
        .collect()
}

/// Whether `error` is a unique-constraint violation (for example a slug
/// already used in the workspace).
#[must_use]
pub fn is_duplicate(error: &DbError) -> bool {
    matches!(error, DbError::Database(e)
        if e.as_database_error().and_then(sqlx::error::DatabaseError::code).as_deref() == Some("23505"))
}
