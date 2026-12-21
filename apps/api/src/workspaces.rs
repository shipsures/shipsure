//! Workspaces, members and invitations (Phase 1 M1.2, decision 0036).
//!
//! Handlers stay thin: parse and check the input, take the caller from the
//! route gate, call `shipsure_db::workspaces`, map the result. Routes that
//! name a workspace receive a [`WorkspaceAccess`] that the gate inserted
//! after checking the caller's membership and role.

use actix_web::{HttpMessage, HttpRequest, HttpResponse, http::header, web};
use serde::{Deserialize, Serialize};
use shipsure_db::{
    tenancy::WorkspaceSummary,
    workspaces::{self as db, AccessError},
};
use shipsure_domain::{
    Role,
    ids::{UserId, WorkspaceId},
};
use utoipa::{IntoParams, ToSchema};

use crate::{
    AppState,
    auth::Caller,
    problem::{ApiError, Problem},
    routes::WorkspaceAccess,
    signin::{hash, random_token},
};

/// Most workspaces one person may create (TM-047).
pub const MAX_WORKSPACES_PER_USER: i64 = 3;
/// How long an invitation works.
pub const INVITATION_TTL_SECS: i64 = 7 * 24 * 60 * 60;
/// Default and largest page size.
const DEFAULT_PAGE: i64 = 50;
const MAX_PAGE: i64 = 100;
/// Longest accepted `Idempotency-Key` header.
const MAX_IDEMPOTENCY_KEY: usize = 128;

fn unavailable(error: impl std::fmt::Display) -> ApiError {
    tracing::warn!(%error, "workspace operation failed");
    ApiError::Unavailable
}

fn from_access(error: AccessError) -> ApiError {
    match error {
        AccessError::Db(error) => unavailable(error),
        AccessError::Limit | AccessError::LastOwner => ApiError::Conflict,
        AccessError::NotFound => ApiError::NotFound,
        AccessError::WrongAccount => ApiError::Forbidden,
    }
}

/// The signed-in caller's user id. A caller without a user record (they
/// never signed in in a browser with a verified address) has no workspace
/// rights (TM-047).
async fn signed_in_user(req: &HttpRequest, state: &AppState) -> Result<UserId, ApiError> {
    let caller = req
        .extensions()
        .get::<Caller>()
        .cloned()
        .ok_or(ApiError::Unauthorized)?;
    db::user_for_subject(&state.db, &caller.subject)
        .await
        .map_err(unavailable)?
        .ok_or(ApiError::Forbidden)
}

fn access(req: &HttpRequest) -> Result<WorkspaceAccess, ApiError> {
    // Only reachable through the gate, which inserts it; refuse otherwise.
    req.extensions()
        .get::<WorkspaceAccess>()
        .cloned()
        .ok_or(ApiError::Forbidden)
}

fn has_control_chars(text: &str) -> bool {
    text.chars().any(char::is_control)
}

/// A workspace as the caller sees it.
#[derive(Debug, Serialize, ToSchema)]
pub struct Workspace {
    /// Workspace id (`ws_…`).
    pub id: String,
    /// Display name.
    pub name: String,
    /// The caller's role in it: `owner`, `editor` or `viewer`.
    pub role: String,
}

impl From<WorkspaceSummary> for Workspace {
    fn from(w: WorkspaceSummary) -> Self {
        Self {
            id: w.id.to_string(),
            name: w.name,
            role: w.role.as_str().to_owned(),
        }
    }
}

/// A page of workspaces.
#[derive(Debug, Serialize, ToSchema)]
pub struct WorkspacePage {
    /// The workspaces, oldest first.
    pub items: Vec<Workspace>,
    /// Pass as `after` for the next page; absent on the last page.
    pub next: Option<String>,
}

/// Paging parameters.
#[derive(Debug, Deserialize, IntoParams)]
pub struct PageQuery {
    /// Return items after this id.
    pub after: Option<String>,
    /// Page size, 1 to 100 (default 50).
    pub limit: Option<i64>,
}

fn page_size(query: &PageQuery) -> Result<i64, ApiError> {
    match query.limit {
        None => Ok(DEFAULT_PAGE),
        Some(n) if (1..=MAX_PAGE).contains(&n) => Ok(n),
        Some(_) => Err(ApiError::BadRequest),
    }
}

/// List the caller's workspaces.
#[utoipa::path(get, path = "/v1/workspaces", tag = "workspaces",
    params(PageQuery),
    security(("bearer" = [])),
    responses(
        (status = 200, description = "The caller's workspaces", body = WorkspacePage),
        (status = 400, description = "Bad paging parameters", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "No workspace rights", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn list(
    state: web::Data<AppState>,
    req: HttpRequest,
    query: web::Query<PageQuery>,
) -> Result<HttpResponse, ApiError> {
    let user = signed_in_user(&req, &state).await?;
    let limit = page_size(&query)?;
    let after = query
        .after
        .as_deref()
        .map(WorkspaceId::parse)
        .transpose()
        .map_err(|_| ApiError::BadRequest)?;
    let items = db::list(&state.db, &user, after.as_ref(), limit)
        .await
        .map_err(unavailable)?;
    let next = (i64::try_from(items.len()).unwrap_or(0) == limit)
        .then(|| items.last().map(|w| w.id.to_string()))
        .flatten();
    Ok(HttpResponse::Ok().json(WorkspacePage {
        items: items.into_iter().map(Workspace::from).collect(),
        next,
    }))
}

/// A new workspace.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewWorkspace {
    /// Display name, 1 to 100 characters.
    pub name: String,
}

/// Create a workspace with the caller as its owner. Send an
/// `Idempotency-Key` header to make retries safe: the same key returns the
/// same workspace.
#[utoipa::path(post, path = "/v1/workspaces", tag = "workspaces",
    request_body = NewWorkspace,
    params(("Idempotency-Key" = Option<String>, Header, description = "Up to 128 visible ASCII characters; a retry with the same key returns the first result")),
    security(("bearer" = [])),
    responses(
        (status = 201, description = "Created", body = Workspace),
        (status = 200, description = "Replayed: created earlier with the same key", body = Workspace),
        (status = 400, description = "Invalid name or key", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "No workspace rights", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Workspace limit reached", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn create(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: web::Json<NewWorkspace>,
) -> Result<HttpResponse, ApiError> {
    let user = signed_in_user(&req, &state).await?;
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > 100 || has_control_chars(name) {
        return Err(ApiError::BadRequest);
    }
    let key = idempotency_key(&req)?;
    let created = db::create(
        &state.db,
        &user,
        name,
        key.as_deref(),
        MAX_WORKSPACES_PER_USER,
    )
    .await
    .map_err(from_access)?;
    let workspace = db::get(&state.db, &user, &created.id)
        .await
        .map_err(unavailable)?
        .ok_or(ApiError::Conflict)?;
    let mut response = if created.replayed {
        HttpResponse::Ok()
    } else {
        HttpResponse::Created()
    };
    Ok(response.json(Workspace::from(workspace)))
}

fn idempotency_key(req: &HttpRequest) -> Result<Option<String>, ApiError> {
    let Some(value) = req.headers().get("idempotency-key") else {
        return Ok(None);
    };
    let key = value.to_str().map_err(|_| ApiError::BadRequest)?;
    if key.is_empty()
        || key.len() > MAX_IDEMPOTENCY_KEY
        || !key.bytes().all(|b| b.is_ascii_graphic())
    {
        return Err(ApiError::BadRequest);
    }
    Ok(Some(key.to_owned()))
}

/// Read a workspace.
#[utoipa::path(get, path = "/v1/workspaces/{workspace_id}", tag = "workspaces",
    params(("workspace_id" = String, Path, description = "Workspace id")),
    security(("bearer" = [])),
    responses(
        (status = 200, description = "The workspace", body = Workspace),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Not a member", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn get(state: web::Data<AppState>, req: HttpRequest) -> Result<HttpResponse, ApiError> {
    let access = access(&req)?;
    let workspace = db::get(&state.db, &access.user, &access.workspace)
        .await
        .map_err(unavailable)?
        .ok_or(ApiError::Forbidden)?;
    Ok(HttpResponse::Ok().json(Workspace::from(workspace)))
}

/// A workspace member.
#[derive(Debug, Serialize, ToSchema)]
pub struct Member {
    /// User id (`usr_…`).
    pub user_id: String,
    /// Email address.
    pub email: String,
    /// `owner`, `editor` or `viewer`.
    pub role: String,
}

/// A page of members.
#[derive(Debug, Serialize, ToSchema)]
pub struct MemberPage {
    /// The members, in user-id order.
    pub items: Vec<Member>,
    /// Pass as `after` for the next page; absent on the last page.
    pub next: Option<String>,
}

/// List a workspace's members.
#[utoipa::path(get, path = "/v1/workspaces/{workspace_id}/members", tag = "workspaces",
    params(("workspace_id" = String, Path, description = "Workspace id"), PageQuery),
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Members", body = MemberPage),
        (status = 400, description = "Bad paging parameters", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Not a member", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn members(
    state: web::Data<AppState>,
    req: HttpRequest,
    query: web::Query<PageQuery>,
) -> Result<HttpResponse, ApiError> {
    let access = access(&req)?;
    let limit = page_size(&query)?;
    let after = query
        .after
        .as_deref()
        .map(UserId::parse)
        .transpose()
        .map_err(|_| ApiError::BadRequest)?;
    let scope = shipsure_db::tenancy::Scope::member(&access.user, &access.workspace);
    let items = db::members(&state.db, &scope, after.as_ref(), limit)
        .await
        .map_err(unavailable)?;
    let next = (i64::try_from(items.len()).unwrap_or(0) == limit)
        .then(|| items.last().map(|m| m.user.to_string()))
        .flatten();
    Ok(HttpResponse::Ok().json(MemberPage {
        items: items
            .into_iter()
            .map(|m| Member {
                user_id: m.user.to_string(),
                email: m.email,
                role: m.role.as_str().to_owned(),
            })
            .collect(),
        next,
    }))
}

/// An invitation to send.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewInvitation {
    /// The invitee's email address. Only a person signed in with this
    /// verified address can accept.
    pub email: String,
    /// `owner`, `editor` or `viewer`.
    #[schema(value_type = String)]
    pub role: Role,
}

/// A created invitation. The token is shown once; only its hash is stored.
#[derive(Debug, Serialize, ToSchema)]
pub struct CreatedInvitation {
    /// Invitation id (`inv_…`).
    pub id: String,
    /// The secret the invitee presents to accept. Shown only now.
    pub token: String,
    /// When it stops working (RFC 3339, UTC).
    pub expires_at: String,
}

/// Whether `email` looks like a deliverable address. Deliberately loose: the
/// identity provider verifies addresses; this only refuses obvious garbage.
pub(crate) fn plausible_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    (3..=320).contains(&email.len())
        && !local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains('@')
        && !email.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Invite someone to the workspace (owners only). Inviting the same address
/// again replaces the earlier invitation, so a retry is safe.
#[utoipa::path(post, path = "/v1/workspaces/{workspace_id}/invitations", tag = "workspaces",
    params(("workspace_id" = String, Path, description = "Workspace id")),
    request_body = NewInvitation,
    security(("bearer" = [])),
    responses(
        (status = 201, description = "Invitation created", body = CreatedInvitation),
        (status = 400, description = "Invalid address or role", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Not an owner of this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn invite(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: web::Json<NewInvitation>,
) -> Result<HttpResponse, ApiError> {
    let access = access(&req)?;
    let email = body.email.trim();
    if !plausible_email(email) {
        return Err(ApiError::BadRequest);
    }
    let token = random_token()?;
    let invitation = db::invite(
        &state.db,
        &access.user,
        &access.workspace,
        email,
        body.role,
        &hash(&token),
        INVITATION_TTL_SECS,
    )
    .await
    .map_err(from_access)?;
    Ok(HttpResponse::Created().json(CreatedInvitation {
        id: invitation.id.to_string(),
        token,
        expires_at: invitation.expires_at,
    }))
}

/// A role change.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RoleChange {
    /// `owner`, `editor` or `viewer`.
    #[schema(value_type = String)]
    pub role: Role,
}

fn member_id(req: &HttpRequest) -> Result<UserId, ApiError> {
    req.match_info()
        .get("user_id")
        .and_then(|id| UserId::parse(id).ok())
        .ok_or(ApiError::NotFound)
}

/// Change a member's role (owners only). The last owner cannot be demoted.
#[utoipa::path(put, path = "/v1/workspaces/{workspace_id}/members/{user_id}", tag = "workspaces",
    params(("workspace_id" = String, Path, description = "Workspace id"),
           ("user_id" = String, Path, description = "The member's user id")),
    request_body = RoleChange,
    security(("bearer" = [])),
    responses(
        (status = 204, description = "Role set"),
        (status = 400, description = "Invalid role", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Not an owner of this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such member", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Would leave the workspace without an owner", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn set_role(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: web::Json<RoleChange>,
) -> Result<HttpResponse, ApiError> {
    let access = access(&req)?;
    let member = member_id(&req)?;
    db::set_role(
        &state.db,
        &access.user,
        &access.workspace,
        &member,
        body.role,
    )
    .await
    .map_err(from_access)?;
    Ok(HttpResponse::NoContent().finish())
}

/// Remove a member (owners only). The last owner cannot be removed.
#[utoipa::path(delete, path = "/v1/workspaces/{workspace_id}/members/{user_id}", tag = "workspaces",
    params(("workspace_id" = String, Path, description = "Workspace id"),
           ("user_id" = String, Path, description = "The member's user id")),
    security(("bearer" = [])),
    responses(
        (status = 204, description = "Removed"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Not an owner of this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such member", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The last owner", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn remove(
    state: web::Data<AppState>,
    req: HttpRequest,
) -> Result<HttpResponse, ApiError> {
    let access = access(&req)?;
    let member = member_id(&req)?;
    db::remove(&state.db, &access.user, &access.workspace, &member)
        .await
        .map_err(from_access)?;
    Ok(HttpResponse::NoContent().finish())
}

/// An invitation token to accept.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Acceptance {
    /// The token from the invitation.
    pub token: String,
}

/// Accept an invitation as the signed-in user. The invitation's address
/// must be the caller's verified address.
#[utoipa::path(post, path = "/v1/invitations/accept", tag = "workspaces",
    request_body = Acceptance,
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Joined (or already a member)", body = Workspace),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "For another address, or no workspace rights", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Unknown, used or expired invitation", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn accept(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: web::Json<Acceptance>,
) -> Result<HttpResponse, ApiError> {
    let user = signed_in_user(&req, &state).await?;
    if body.token.is_empty() || body.token.len() > 128 {
        return Err(ApiError::NotFound);
    }
    let workspace = db::accept(&state.db, &user, &hash(&body.token))
        .await
        .map_err(from_access)?;
    Ok(HttpResponse::Ok()
        .insert_header((header::CACHE_CONTROL, "no-store"))
        .json(Workspace::from(workspace)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_check_refuses_obvious_garbage_only() {
        let at = '@';
        for good in [
            format!("a{at}b.se"),
            format!("first.last+tag{at}example.co.uk"),
        ] {
            assert!(plausible_email(&good), "{good}");
        }
        for bad in [
            "no-at-sign".to_owned(),
            format!("{at}b.se"),
            format!("a{at}nodot"),
            format!("a{at}.b.se"),
            format!("a{at}b.se."),
            format!("a{at}b{at}c.se"),
            format!("a b{at}c.se"),
            format!("a{at}b.se\n"),
            format!("{}{at}b.se", "x".repeat(320)),
        ] {
            assert!(!plausible_email(&bad), "{bad:?}");
        }
    }

    #[test]
    fn page_size_defaults_and_bounds() {
        let q = |limit| PageQuery { after: None, limit };
        assert_eq!(page_size(&q(None)).ok(), Some(DEFAULT_PAGE));
        assert_eq!(page_size(&q(Some(1))).ok(), Some(1));
        assert_eq!(page_size(&q(Some(MAX_PAGE))).ok(), Some(MAX_PAGE));
        assert!(page_size(&q(Some(0))).is_err());
        assert!(page_size(&q(Some(MAX_PAGE + 1))).is_err());
    }
}
