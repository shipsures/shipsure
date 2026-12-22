//! The OpenAPI document, generated from the code (docs/BRIEF.md §2: the
//! contract). CI compares it with the previous release to catch breaking
//! changes.

use actix_web::HttpResponse;
use utoipa::{
    Modify, OpenApi,
    openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme},
};

use crate::{admin, chat, health, me, problem, projects, sessions, signin, webhooks, workspaces};

/// Declares the bearer access-token scheme used by authenticated routes.
struct BearerAuth;

impl Modify for BearerAuth {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "bearer",
            SecurityScheme::Http(
                HttpBuilder::new()
                    .scheme(HttpAuthScheme::Bearer)
                    .bearer_format("JWT")
                    .build(),
            ),
        );
    }
}

/// The API description.
#[derive(OpenApi)]
#[openapi(
    info(title = "Shipsure API", description = "Control-plane API. Routes under /v1."),
    paths(health::healthz, health::readyz, signin::login, signin::callback, signin::logout, me::me,
        workspaces::list, workspaces::create, workspaces::get, workspaces::members,
        workspaces::invite, workspaces::set_role, workspaces::remove, workspaces::accept,
        admin::invite_tester, projects::rubric_view, projects::recommend, projects::create,
        projects::list, sessions::start, sessions::get, sessions::preview, sessions::stop,
        chat::post_message, chat::list_messages, chat::list_checkpoints, chat::undo, chat::events,
        webhooks::github),
    components(schemas(health::Status, me::Me, problem::Problem,
        workspaces::Workspace, workspaces::WorkspacePage, workspaces::NewWorkspace,
        workspaces::Member, workspaces::MemberPage, workspaces::NewInvitation,
        workspaces::CreatedInvitation, workspaces::RoleChange, workspaces::Acceptance,
        admin::NewTester, admin::TesterInvited, projects::RubricView, projects::Answers,
        projects::RecommendationView, projects::Choice, projects::NewProjectRequest,
        projects::ProjectView, projects::ProjectPage, sessions::Session, sessions::PreviewLink,
        chat::Message, chat::MessagePage, chat::Checkpoint, chat::CheckpointPage, chat::NewMessage,
        webhooks::DeliveryResult)),
    modifiers(&BearerAuth),
    tags(
        (name = "health", description = "Liveness and readiness"),
        (name = "sign-in", description = "Browser sign-in with a session cookie"),
        (name = "identity", description = "The authenticated caller"),
        (name = "workspaces", description = "Workspaces, members and invitations"),
        (name = "projects", description = "Stack recommendation and projects"),
        (name = "sessions", description = "Builder sessions, sandboxes and previews"),
        (name = "webhooks", description = "Signed deliveries from the platform GitHub App"),
        (name = "admin", description = "Platform administration (admins with a second factor)"),
    ),
)]
pub struct ApiDoc;

/// Serve the OpenAPI document.
pub async fn document() -> HttpResponse {
    HttpResponse::Ok().json(ApiDoc::openapi())
}
