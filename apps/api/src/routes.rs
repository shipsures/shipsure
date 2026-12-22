//! The route table. Every route is declared here with the permission it
//! requires and its rate limit, and [`configure`] is the only way routes
//! reach the server, so a route cannot be registered without either
//! (docs/BRIEF.md §5; TM-009, TM-013, TM-050).
//!
//! Authorisation is deny by default. Each route is wrapped in a gate that
//! counts the request against the route's limit, looks up the caller's role
//! when the route names a workspace, and refuses the request unless the
//! permission allows it: 401 for anonymous callers, 403 for signed-in ones.
//! A workspace the caller is not a member of gets the same 403 whether or
//! not it exists.

use std::time::Instant;

use actix_web::{
    Error, HttpMessage, ResponseError, Route,
    body::BoxBody,
    dev::{ServiceRequest, ServiceResponse},
    http::Method,
    middleware::{Next, from_fn},
    web,
};
use shipsure_domain::{
    Access, Permission, Role,
    ids::{UserId, WorkspaceId},
};

use crate::{
    AppState, admin, auth::Caller, chat, health, me, openapi, problem::ApiError, projects,
    ratelimit::Limit, sessions, signin, webhooks, workspaces,
};

/// What the gate found for a route that names a workspace: the caller's
/// user id and role in it. Inserted only by the gate, after it checked the
/// membership; handlers act in exactly this workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceAccess {
    /// The caller.
    pub user: UserId,
    /// The workspace in the path.
    pub workspace: WorkspaceId,
    /// The caller's role in it.
    pub role: Role,
}

/// The path segment that names a workspace in `Permission::Workspace` routes.
pub const WORKSPACE_SEGMENT: &str = "{workspace_id}";

/// One route: method, path, required permission, rate limit and handler.
pub struct RouteSpec {
    /// HTTP method.
    pub method: Method,
    /// Path, for example `/v1/me`.
    pub path: &'static str,
    /// What the caller must prove.
    pub permission: Permission,
    /// How often it may be called.
    pub limit: Limit,
    register: fn(Route) -> Route,
}

/// Every route the API serves.
#[must_use]
pub fn table() -> Vec<RouteSpec> {
    let mut routes = platform_routes();
    routes.extend(workspace_routes());
    routes
}

/// Health, the API description, sign-in and the caller.
fn platform_routes() -> Vec<RouteSpec> {
    vec![
        RouteSpec {
            method: Method::GET,
            path: "/healthz",
            permission: Permission::Public,
            limit: Limit::public(1200),
            register: |r| r.to(health::healthz),
        },
        RouteSpec {
            method: Method::GET,
            path: "/readyz",
            permission: Permission::Public,
            limit: Limit::public(1200),
            register: |r| r.to(health::readyz),
        },
        RouteSpec {
            method: Method::GET,
            path: "/v1/openapi.json",
            permission: Permission::Public,
            limit: Limit::public(300),
            register: |r| r.to(openapi::document),
        },
        RouteSpec {
            method: Method::GET,
            path: "/v1/auth/login",
            permission: Permission::Public,
            limit: Limit::public(600),
            register: |r| r.to(signin::login),
        },
        RouteSpec {
            method: Method::GET,
            path: "/v1/auth/callback",
            permission: Permission::Public,
            limit: Limit::public(600),
            register: |r| r.to(signin::callback),
        },
        RouteSpec {
            // Public so a stale cookie can still sign out; the handler
            // requires a same-origin request.
            method: Method::POST,
            path: "/v1/auth/logout",
            permission: Permission::Public,
            limit: Limit::public(600),
            register: |r| r.to(signin::logout),
        },
        RouteSpec {
            // Public: GitHub proves itself with the delivery's signature.
            method: Method::POST,
            path: "/v1/webhooks/github",
            permission: Permission::Public,
            limit: Limit::public(600),
            register: |r| r.to(webhooks::github),
        },
        RouteSpec {
            method: Method::GET,
            path: "/v1/me",
            permission: Permission::Authenticated,
            limit: Limit::signed_in(120),
            register: |r| r.to(me::me),
        },
    ]
}

/// Workspaces, members and invitations (M1.2).
fn workspace_routes() -> Vec<RouteSpec> {
    vec![
        RouteSpec {
            method: Method::GET,
            path: "/v1/workspaces",
            permission: Permission::Authenticated,
            limit: Limit::signed_in(120),
            register: |r| r.to(workspaces::list),
        },
        RouteSpec {
            method: Method::POST,
            path: "/v1/workspaces",
            permission: Permission::Authenticated,
            limit: Limit::signed_in(10),
            register: |r| r.to(workspaces::create),
        },
        RouteSpec {
            method: Method::GET,
            path: "/v1/workspaces/{workspace_id}",
            permission: Permission::Workspace(Role::Viewer),
            limit: Limit::signed_in(120),
            register: |r| r.to(workspaces::get),
        },
        RouteSpec {
            method: Method::GET,
            path: "/v1/workspaces/{workspace_id}/members",
            permission: Permission::Workspace(Role::Viewer),
            limit: Limit::signed_in(120),
            register: |r| r.to(workspaces::members),
        },
        RouteSpec {
            method: Method::POST,
            path: "/v1/workspaces/{workspace_id}/invitations",
            permission: Permission::Workspace(Role::Owner),
            limit: Limit::signed_in(20),
            register: |r| r.to(workspaces::invite),
        },
        RouteSpec {
            method: Method::PUT,
            path: "/v1/workspaces/{workspace_id}/members/{user_id}",
            permission: Permission::Workspace(Role::Owner),
            limit: Limit::signed_in(30),
            register: |r| r.to(workspaces::set_role),
        },
        RouteSpec {
            method: Method::DELETE,
            path: "/v1/workspaces/{workspace_id}/members/{user_id}",
            permission: Permission::Workspace(Role::Owner),
            limit: Limit::signed_in(30),
            register: |r| r.to(workspaces::remove),
        },
        RouteSpec {
            method: Method::GET,
            path: "/v1/workspaces/{workspace_id}/projects",
            permission: Permission::Workspace(Role::Viewer),
            limit: Limit::signed_in(120),
            register: |r| r.to(projects::list),
        },
        RouteSpec {
            method: Method::POST,
            path: "/v1/workspaces/{workspace_id}/projects",
            permission: Permission::Workspace(Role::Editor),
            limit: Limit::signed_in(20),
            register: |r| r.to(projects::create),
        },
        RouteSpec {
            method: Method::POST,
            path: "/v1/workspaces/{workspace_id}/projects/{project_id}/sessions",
            permission: Permission::Workspace(Role::Editor),
            limit: Limit::signed_in(10),
            register: |r| r.to(sessions::start),
        },
        RouteSpec {
            method: Method::GET,
            path: "/v1/workspaces/{workspace_id}/sessions/{session_id}",
            permission: Permission::Workspace(Role::Editor),
            limit: Limit::signed_in(240),
            register: |r| r.to(sessions::get),
        },
        RouteSpec {
            method: Method::POST,
            path: "/v1/workspaces/{workspace_id}/sessions/{session_id}/preview",
            permission: Permission::Workspace(Role::Editor),
            limit: Limit::signed_in(30),
            register: |r| r.to(sessions::preview),
        },
        RouteSpec {
            method: Method::POST,
            path: "/v1/workspaces/{workspace_id}/sessions/{session_id}/stop",
            permission: Permission::Workspace(Role::Editor),
            limit: Limit::signed_in(30),
            register: |r| r.to(sessions::stop),
        },
        // The builder (M1.7, decision 0043): messages are limited per
        // person (TM-052) and checked for key-like text (TM-006).
        RouteSpec {
            method: Method::POST,
            path: "/v1/workspaces/{workspace_id}/sessions/{session_id}/messages",
            permission: Permission::Workspace(Role::Editor),
            limit: Limit::signed_in(20),
            register: |r| r.to(chat::post_message),
        },
        RouteSpec {
            method: Method::GET,
            path: "/v1/workspaces/{workspace_id}/sessions/{session_id}/messages",
            permission: Permission::Workspace(Role::Editor),
            limit: Limit::signed_in(120),
            register: |r| r.to(chat::list_messages),
        },
        RouteSpec {
            method: Method::GET,
            path: "/v1/workspaces/{workspace_id}/sessions/{session_id}/checkpoints",
            permission: Permission::Workspace(Role::Editor),
            limit: Limit::signed_in(120),
            register: |r| r.to(chat::list_checkpoints),
        },
        RouteSpec {
            method: Method::POST,
            path: "/v1/workspaces/{workspace_id}/sessions/{session_id}/checkpoints/{checkpoint_id}/undo",
            permission: Permission::Workspace(Role::Editor),
            limit: Limit::signed_in(20),
            register: |r| r.to(chat::undo),
        },
        RouteSpec {
            method: Method::GET,
            path: "/v1/workspaces/{workspace_id}/sessions/{session_id}/events",
            permission: Permission::Workspace(Role::Editor),
            limit: Limit::signed_in(30),
            register: |r| r.to(chat::events),
        },
        RouteSpec {
            method: Method::GET,
            path: "/v1/stack/rubric",
            permission: Permission::Authenticated,
            limit: Limit::signed_in(120),
            register: |r| r.to(projects::rubric_view),
        },
        RouteSpec {
            method: Method::POST,
            path: "/v1/stack/recommendation",
            permission: Permission::Authenticated,
            limit: Limit::signed_in(60),
            register: |r| r.to(projects::recommend),
        },
        RouteSpec {
            method: Method::POST,
            path: "/v1/invitations/accept",
            permission: Permission::Authenticated,
            limit: Limit::signed_in(10),
            register: |r| r.to(workspaces::accept),
        },
        RouteSpec {
            method: Method::POST,
            path: "/v1/admin/testers",
            permission: Permission::Admin,
            limit: Limit::signed_in(30),
            register: |r| r.to(admin::invite_tester),
        },
    ]
}

fn refuse(req: ServiceRequest, error: &ApiError) -> ServiceResponse<BoxBody> {
    req.into_response(error.error_response())
}

/// The caller's access to the workspace named in the path, if they are a
/// member. A malformed id, an unknown workspace and a workspace the caller
/// does not belong to all give `None`.
async fn workspace_access(
    state: &AppState,
    req: &ServiceRequest,
    caller: &Caller,
) -> Result<Option<WorkspaceAccess>, ApiError> {
    let Some(workspace) = req
        .match_info()
        .get("workspace_id")
        .and_then(|w| WorkspaceId::parse(w).ok())
    else {
        return Ok(None);
    };
    let unavailable = |error: shipsure_db::DbError| {
        tracing::warn!(%error, "workspace access lookup failed");
        ApiError::Unavailable
    };
    let Some(user) = shipsure_db::workspaces::user_for_subject(&state.db, &caller.subject)
        .await
        .map_err(unavailable)?
    else {
        return Ok(None);
    };
    let role = shipsure_db::tenancy::membership_role(&state.db, &user, &workspace)
        .await
        .map_err(unavailable)?;
    Ok(role.map(|role| WorkspaceAccess {
        user,
        workspace,
        role,
    }))
}

async fn gate(
    req: ServiceRequest,
    next: Next<BoxBody>,
    route: usize,
    permission: Permission,
    limit: Limit,
) -> Result<ServiceResponse<BoxBody>, Error> {
    let Some(state) = req.app_data::<web::Data<AppState>>().cloned() else {
        return Ok(refuse(req, &ApiError::Unavailable));
    };
    let caller = req.extensions().get::<Caller>().cloned();
    if !state.limiter.check(
        route,
        caller.as_ref().map(|c| c.subject.as_str()),
        limit,
        Instant::now(),
    ) {
        return Ok(refuse(req, &ApiError::TooManyRequests));
    }
    let mut access = Access {
        authenticated: caller.is_some(),
        ..Access::default()
    };
    if permission.needs_admin_status()
        && let Some(caller) = &caller
    {
        match state.directory.admin_status(&caller.subject).await {
            Ok(status) => {
                access.admin = status.admin;
                access.mfa = status.mfa;
            }
            Err(error) => {
                tracing::warn!(%error, "admin status lookup failed");
                return Ok(refuse(req, &ApiError::Unavailable));
            }
        }
    }
    if permission.needs_role()
        && let Some(caller) = &caller
    {
        match workspace_access(&state, &req, caller).await {
            Ok(Some(found)) => {
                access.role = Some(found.role);
                req.extensions_mut().insert(found);
            }
            Ok(None) => {}
            Err(error) => return Ok(refuse(req, &error)),
        }
    }
    if permission.allows(access) {
        next.call(req).await
    } else if access.authenticated {
        Ok(refuse(req, &ApiError::Forbidden))
    } else {
        Ok(refuse(req, &ApiError::Unauthorized))
    }
}

/// Register every route in [`table`], each behind its gate. Routes that
/// share a path share one resource, so each method reaches its own handler
/// and other methods get 405.
pub fn configure(cfg: &mut web::ServiceConfig) {
    let mut resources: Vec<(&'static str, actix_web::Resource)> = Vec::new();
    for (index, spec) in table().into_iter().enumerate() {
        let permission = spec.permission;
        let limit = spec.limit;
        let route = (spec.register)(web::route().method(spec.method)).wrap(from_fn(
            move |req: ServiceRequest, next: Next<BoxBody>| {
                gate(req, next, index, permission, limit)
            },
        ));
        if let Some((_, resource)) = resources.iter_mut().find(|(p, _)| *p == spec.path) {
            let taken = std::mem::replace(resource, web::resource(spec.path));
            *resource = taken.route(route);
        } else {
            resources.push((spec.path, web::resource(spec.path).route(route)));
        }
    }
    for (_, resource) in resources {
        cfg.service(resource);
    }
}
