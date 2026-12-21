//! Example feature: the signed-in user's own profile. It shows the pattern
//! every feature follows: routes under `/api`, the `CurrentUser` extractor
//! for sign-in, and a test in `tests/`.

use actix_web::{HttpResponse, web};
use serde::Serialize;

use crate::modules::auth::CurrentUser;

#[derive(Serialize)]
struct Profile {
    email: String,
    is_admin: bool,
}

async fn profile(user: CurrentUser) -> HttpResponse {
    HttpResponse::Ok().json(Profile {
        is_admin: user.role == crate::modules::auth::Role::Admin,
        email: user.email,
    })
}

/// Register the feature's routes.
pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.route("/api/profile", web::get().to(profile));
}
