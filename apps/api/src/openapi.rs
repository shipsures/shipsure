//! The OpenAPI document, generated from the code (docs/BRIEF.md §2: the
//! contract). CI compares it with the previous release to catch breaking
//! changes.

use actix_web::HttpResponse;
use utoipa::OpenApi;

use crate::{health, problem};

/// The API description.
#[derive(OpenApi)]
#[openapi(
    info(title = "Shipsure API", description = "Control-plane API. Routes under /v1."),
    paths(health::healthz, health::readyz),
    components(schemas(health::Status, problem::Problem)),
    tags((name = "health", description = "Liveness and readiness")),
)]
pub struct ApiDoc;

/// Serve the OpenAPI document.
pub async fn document() -> HttpResponse {
    HttpResponse::Ok().json(ApiDoc::openapi())
}
