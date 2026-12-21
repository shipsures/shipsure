//! The pre-built `auth` module (docs/plan/07): sign-up with a verified
//! email address, sign-in, server-side sessions, password reset, and roles
//! with permission checks.
//!
//! This is a protected path. The coding agent uses it and never rewrites
//! it; a change here needs a reviewer's sign-off.
//!
//! - Passwords are hashed with Argon2id. Only hashes of session ids and of
//!   email tokens are stored.
//! - The browser holds one cookie: `__Host-session`, Secure, HttpOnly,
//!   SameSite=Lax. Changes from another site are refused by the origin
//!   check in `crate::app`.
//! - Answers never tell whether an address has an account: sign-up and
//!   reset requests always answer 202, and a wrong address takes as long
//!   as a wrong password.
//! - Each address gets a limited number of attempts per action.

mod handlers;
pub mod limits;
pub mod secrets;
mod store;

use std::{future::Future, pin::Pin};

use actix_web::{FromRequest, HttpRequest, dev::Payload, web};
use serde::Serialize;
use uuid::Uuid;

use crate::{AppState, error::AppError};

/// The session cookie's name. `__Host-` makes browsers require Secure,
/// Path=/ and no Domain.
pub const COOKIE: &str = "__Host-session";
/// A session ends this long after sign-in.
pub const SESSION_SECS: i64 = 14 * 24 * 60 * 60;
/// A session ends after this long without use.
pub const IDLE_SECS: i64 = 7 * 24 * 60 * 60;
/// How long an email verification link works.
pub const VERIFY_SECS: i64 = 24 * 60 * 60;
/// How long a password reset link works.
pub const RESET_SECS: i64 = 60 * 60;

/// A user's role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// An ordinary signed-in user.
    Member,
    /// Can manage users.
    Admin,
}

impl Role {
    /// The stored name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Member => "member",
            Self::Admin => "admin",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "member" => Some(Self::Member),
            "admin" => Some(Self::Admin),
            _ => None,
        }
    }
}

/// The signed-in user. Use it as a handler argument: requests without a
/// live session get 401 before the handler runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CurrentUser {
    /// User id.
    pub id: Uuid,
    /// Verified email address.
    pub email: String,
    /// Role.
    pub role: Role,
}

impl CurrentUser {
    /// Refuse unless the user has at least `role`.
    ///
    /// # Errors
    /// [`AppError::Forbidden`] if the role is lower.
    pub fn require(&self, role: Role) -> Result<(), AppError> {
        if self.role >= role {
            Ok(())
        } else {
            Err(AppError::Forbidden)
        }
    }
}

/// The session id from the request's `Cookie` headers, if there is exactly
/// one that looks like one (an ambiguous request is anonymous).
fn session_id(req: &HttpRequest) -> Option<String> {
    let mut found = req
        .headers()
        .get_all(actix_web::http::header::COOKIE)
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .filter(|(name, _)| *name == COOKIE)
        .map(|(_, value)| value);
    let value = found.next()?;
    let ok =
        found.next().is_none() && value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit());
    ok.then(|| value.to_owned())
}

impl FromRequest for CurrentUser {
    type Error = AppError;
    type Future = Pin<Box<dyn Future<Output = Result<Self, AppError>>>>;

    fn from_request(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        let state = req.app_data::<web::Data<AppState>>().cloned();
        let id = session_id(req);
        Box::pin(async move {
            let (Some(state), Some(id)) = (state, id) else {
                return Err(AppError::Unauthorized);
            };
            store::session_user(&state.db, &secrets::token_hash(&id))
                .await?
                .ok_or(AppError::Unauthorized)
        })
    }
}

/// Register the module's routes under `/api/auth`.
pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/api/auth")
            .route("/sign-up", web::post().to(handlers::sign_up))
            .route("/verify", web::post().to(handlers::verify))
            .route("/sign-in", web::post().to(handlers::sign_in))
            .route("/sign-out", web::post().to(handlers::sign_out))
            .route("/password-reset", web::post().to(handlers::request_reset))
            .route(
                "/password-reset/confirm",
                web::post().to(handlers::confirm_reset),
            )
            .route("/me", web::get().to(handlers::me))
            .route("/users/{id}/role", web::put().to(handlers::set_role)),
    );
}
