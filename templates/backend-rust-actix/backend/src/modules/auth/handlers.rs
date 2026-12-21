//! The auth module's HTTP handlers.

use std::{collections::HashMap, time::Instant};

use actix_web::{HttpRequest, HttpResponse, http::header, web};
use serde::Deserialize;
use shipsure_sdk::EmailTemplate;
use uuid::Uuid;

use super::{
    COOKIE, CurrentUser, RESET_SECS, Role, SESSION_SECS, VERIFY_SECS, secrets, session_id, store,
};
use crate::{AppState, error::AppError};

const VERIFY_EMAIL: EmailTemplate = EmailTemplate {
    subject: "Bekräfta din e-postadress / Confirm your email address",
    text: "Öppna länken för att bekräfta din e-postadress (giltig i 24 timmar):\n{link}\n\n\
           Open the link to confirm your email address (valid for 24 hours):\n{link}\n",
};
const ALREADY_REGISTERED: EmailTemplate = EmailTemplate {
    subject: "Du har redan ett konto / You already have an account",
    text: "Någon försökte skapa ett konto med den här adressen. Du har redan ett; logga in eller återställ lösenordet.\n\n\
           Someone tried to create an account with this address. You already have one; sign in or reset your password.\n",
};
const RESET_EMAIL: EmailTemplate = EmailTemplate {
    subject: "Återställ ditt lösenord / Reset your password",
    text: "Öppna länken för att välja ett nytt lösenord (giltig i en timme):\n{link}\n\n\
           Open the link to choose a new password (valid for one hour):\n{link}\n",
};

/// Email and password.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credentials {
    email: String,
    password: String,
}

/// An address only.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Address {
    email: String,
}

/// A token from an email link.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Token {
    token: String,
}

/// A token and a new password.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewPassword {
    token: String,
    password: String,
}

/// A role.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleChange {
    role: Role,
}

fn plausible_email(email: &str) -> bool {
    email.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty() && domain.contains('.') && !domain.contains('@')
    }) && (3..=320).contains(&email.len())
        && !email.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn plausible_token(token: &str) -> bool {
    token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit())
}

fn limit(state: &AppState, action: &'static str, email: &str) -> Result<(), AppError> {
    if state.attempts.allow(action, email, Instant::now()) {
        Ok(())
    } else {
        Err(AppError::TooManyRequests)
    }
}

async fn send_link(
    state: &AppState,
    to: &str,
    template: &EmailTemplate,
    path: &str,
    token: &str,
) -> Result<(), AppError> {
    // The token is in the fragment, which browsers never send to a server.
    let link = format!("{}{path}#{token}", state.config.app_origin);
    state
        .platform
        .email()
        .send(to, template, &HashMap::from([("link", link.as_str())]))
        .await
        .map(|_| ())
        .map_err(AppError::internal)
}

/// The `Set-Cookie` value. Built by hand: the value is always hex (or
/// empty to clear it), so nothing needs escaping, and no cookie library is
/// needed (the one actix-web bundles has a known advisory).
fn session_cookie(value: &str, max_age_secs: i64) -> (header::HeaderName, String) {
    (
        header::SET_COOKIE,
        format!("{COOKIE}={value}; Path=/; Max-Age={max_age_secs}; Secure; HttpOnly; SameSite=Lax"),
    )
}

/// `POST /api/auth/sign-up`: always 202 for a valid request, whether or
/// not the address has an account. New accounts get a verification link;
/// existing ones get a notice.
pub async fn sign_up(
    state: web::Data<AppState>,
    body: web::Json<Credentials>,
) -> Result<HttpResponse, AppError> {
    let email = body.email.trim();
    if !plausible_email(email) || !secrets::acceptable_password(&body.password) {
        return Err(AppError::BadRequest);
    }
    limit(&state, "sign-up", email)?;
    let hash = secrets::hash_password(&body.password)?;
    match store::create_account(&state.db, email, &hash).await? {
        Some(user) => {
            let token = secrets::random_token()?;
            store::create_token(
                &state.db,
                user,
                "verify",
                &secrets::token_hash(&token),
                VERIFY_SECS,
            )
            .await?;
            send_link(&state, email, &VERIFY_EMAIL, "/verify-email", &token).await?;
        }
        None => {
            state
                .platform
                .email()
                .send(email, &ALREADY_REGISTERED, &HashMap::new())
                .await
                .map_err(AppError::internal)?;
        }
    }
    Ok(HttpResponse::Accepted().json(serde_json::json!({})))
}

/// `POST /api/auth/verify`: confirm an address with the link's token.
pub async fn verify(
    state: web::Data<AppState>,
    body: web::Json<Token>,
) -> Result<HttpResponse, AppError> {
    if !plausible_token(&body.token) {
        return Err(AppError::NotFound);
    }
    let user = store::use_token(&state.db, "verify", &secrets::token_hash(&body.token))
        .await?
        .ok_or(AppError::NotFound)?;
    store::mark_verified(&state.db, user).await?;
    Ok(HttpResponse::NoContent().finish())
}

/// `POST /api/auth/sign-in`: a session cookie for a verified account with
/// the right password. 401 for a wrong address or password alike; 403 for
/// the right password on an unverified address.
pub async fn sign_in(
    state: web::Data<AppState>,
    body: web::Json<Credentials>,
) -> Result<HttpResponse, AppError> {
    let email = body.email.trim();
    if !plausible_email(email) || body.password.len() > secrets::MAX_PASSWORD_BYTES {
        return Err(AppError::Unauthorized);
    }
    limit(&state, "sign-in", email)?;
    let account = store::account_by_email(&state.db, email).await?;
    let stored = account
        .as_ref()
        .map_or(state.decoy_hash.as_str(), |a| a.password_hash.as_str());
    let matches = secrets::verify_password(&body.password, stored);
    let Some(account) = account.filter(|_| matches) else {
        return Err(AppError::Unauthorized);
    };
    if !account.verified {
        return Err(AppError::Forbidden);
    }
    // Always a fresh id: a session id known before sign-in is never reused.
    let id = secrets::random_token()?;
    store::create_session(
        &state.db,
        account.id,
        &secrets::token_hash(&id),
        SESSION_SECS,
    )
    .await?;
    tracing::info!(user = %account.id, "signed in");
    Ok(HttpResponse::NoContent()
        .insert_header(session_cookie(&id, SESSION_SECS))
        .finish())
}

/// `POST /api/auth/sign-out`: end the session and clear the cookie.
pub async fn sign_out(
    state: web::Data<AppState>,
    req: HttpRequest,
) -> Result<HttpResponse, AppError> {
    if let Some(id) = session_id(&req) {
        store::delete_session(&state.db, &secrets::token_hash(&id)).await?;
    }
    Ok(HttpResponse::NoContent()
        .insert_header(session_cookie("", 0))
        .finish())
}

/// `POST /api/auth/password-reset`: always 202; an account gets a link.
pub async fn request_reset(
    state: web::Data<AppState>,
    body: web::Json<Address>,
) -> Result<HttpResponse, AppError> {
    let email = body.email.trim();
    if !plausible_email(email) {
        return Err(AppError::BadRequest);
    }
    limit(&state, "reset", email)?;
    if let Some(account) = store::account_by_email(&state.db, email).await? {
        let token = secrets::random_token()?;
        store::create_token(
            &state.db,
            account.id,
            "reset",
            &secrets::token_hash(&token),
            RESET_SECS,
        )
        .await?;
        send_link(&state, email, &RESET_EMAIL, "/reset-password", &token).await?;
    }
    Ok(HttpResponse::Accepted().json(serde_json::json!({})))
}

/// `POST /api/auth/password-reset/confirm`: set a new password with the
/// link's token. Ends every session of the account. Following the link
/// also proves the address, so it counts as verified.
pub async fn confirm_reset(
    state: web::Data<AppState>,
    body: web::Json<NewPassword>,
) -> Result<HttpResponse, AppError> {
    if !secrets::acceptable_password(&body.password) {
        return Err(AppError::BadRequest);
    }
    if !plausible_token(&body.token) {
        return Err(AppError::NotFound);
    }
    let user = store::use_token(&state.db, "reset", &secrets::token_hash(&body.token))
        .await?
        .ok_or(AppError::NotFound)?;
    store::reset_password(&state.db, user, &secrets::hash_password(&body.password)?).await?;
    store::mark_verified(&state.db, user).await?;
    Ok(HttpResponse::NoContent().finish())
}

/// `GET /api/auth/me`: the signed-in user.
pub async fn me(user: CurrentUser) -> HttpResponse {
    HttpResponse::Ok().json(user)
}

/// `PUT /api/auth/users/{id}/role`: admins only.
pub async fn set_role(
    state: web::Data<AppState>,
    user: CurrentUser,
    path: web::Path<String>,
    body: web::Json<RoleChange>,
) -> Result<HttpResponse, AppError> {
    user.require(Role::Admin)?;
    let target = Uuid::parse_str(&path).map_err(|_| AppError::NotFound)?;
    if !store::set_role(&state.db, target, body.role).await? {
        return Err(AppError::NotFound);
    }
    tracing::info!(admin = %user.id, user = %target, role = body.role.as_str(), "role changed");
    Ok(HttpResponse::NoContent().finish())
}
