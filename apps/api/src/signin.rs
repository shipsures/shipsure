//! Sign-in, callback and sign-out (decision 0027). The browser only ever
//! holds the session cookie; tokens stay on the server and are discarded
//! once the ID token is checked.

use actix_web::{
    HttpRequest, HttpResponse,
    http::header::{self, HeaderMap, HeaderValue},
    web,
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Deserialize;
use shipsure_db::sessions::{self, LoginAttempt};
use shipsure_domain::session::{
    ABSOLUTE_TIMEOUT_SECS, COOKIE_NAME, LOGIN_ATTEMPT_TTL_SECS, safe_return_to,
};
use utoipa::IntoParams;

use crate::{AppState, problem::ApiError};

/// Longest accepted `code` or `state` query value.
const MAX_PARAM_LEN: usize = 2048;

/// 256 random bits, base64url without padding (43 characters).
///
/// # Errors
/// [`ApiError::Unavailable`] if the system random generator fails.
pub fn random_token() -> Result<String, ApiError> {
    let mut bytes = [0_u8; 32];
    aws_lc_rs::rand::fill(&mut bytes).map_err(|_| ApiError::Unavailable)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// SHA-256 of a secret value; the database stores only this.
#[must_use]
pub fn hash(secret: &str) -> Vec<u8> {
    aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, secret.as_bytes())
        .as_ref()
        .to_vec()
}

/// Longest accepted session cookie value (ids are 43 characters).
pub const MAX_SESSION_ID_BYTES: usize = 64;

/// The `Set-Cookie` value for the session cookie: `__Host-` prefix, Secure,
/// HttpOnly, SameSite=Lax, Path=/, no Domain. Built by hand because the
/// value is always base64url (or empty to clear it), so nothing needs
/// escaping, and to avoid a cookie library (RUSTSEC-2026-0594 in the version
/// actix-web uses).
#[must_use]
pub fn session_set_cookie(value: &str, max_age_secs: i64) -> String {
    format!("{COOKIE_NAME}={value}; Path=/; Max-Age={max_age_secs}; Secure; HttpOnly; SameSite=Lax")
}

/// The session id from the request's `Cookie` headers. `None` when there is
/// none, when it is too long or not base64url, or when the cookie appears
/// more than once (an ambiguous request is treated as anonymous).
#[must_use]
pub fn session_id(headers: &HeaderMap) -> Option<String> {
    let mut found = headers
        .get_all(header::COOKIE)
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .filter(|(name, _)| *name == COOKIE_NAME)
        .map(|(_, value)| value);
    let value = found.next()?;
    if found.next().is_some()
        || value.is_empty()
        || value.len() > MAX_SESSION_ID_BYTES
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    Some(value.to_owned())
}

fn add_cookie(response: &mut HttpResponse, set_cookie: &str) -> Result<(), ApiError> {
    let value = HeaderValue::from_str(set_cookie).map_err(|_| ApiError::Unavailable)?;
    response.headers_mut().append(header::SET_COOKIE, value);
    Ok(())
}

fn see_other(location: &str) -> HttpResponse {
    HttpResponse::Found()
        .insert_header((header::LOCATION, location))
        .finish()
}

/// Query for [`login`].
#[derive(Debug, Deserialize, IntoParams)]
pub struct LoginQuery {
    /// Same-origin path to return to after sign-in. Anything else becomes `/`.
    pub return_to: Option<String>,
}

/// Start a sign-in: redirect to Cognito with PKCE, state and nonce.
#[utoipa::path(get, path = "/v1/auth/login", tag = "sign-in",
    params(LoginQuery),
    responses(
        (status = 302, description = "Redirect to the sign-in page"),
        (status = 503, description = "Sign-in is unavailable", body = crate::problem::Problem,
            content_type = "application/problem+json"),
    ))]
pub async fn login(
    state: web::Data<AppState>,
    query: web::Query<LoginQuery>,
) -> Result<HttpResponse, ApiError> {
    let oauth_state = random_token()?;
    let attempt = LoginAttempt {
        code_verifier: random_token()?,
        nonce: random_token()?,
        return_to: safe_return_to(query.return_to.as_deref()),
    };
    let url = state
        .oidc
        .authorize_url(&oauth_state, &attempt.nonce, &attempt.code_verifier)
        .map_err(|_| ApiError::Unavailable)?;
    sessions::create_login_attempt(
        &state.db,
        &hash(&oauth_state),
        &attempt,
        LOGIN_ATTEMPT_TTL_SECS,
    )
    .await
    .map_err(|error| {
        tracing::warn!(%error, "cannot store sign-in attempt");
        ApiError::Unavailable
    })?;
    Ok(see_other(url.as_str()))
}

/// Query for [`callback`].
#[derive(Debug, Deserialize, IntoParams)]
pub struct CallbackQuery {
    /// Authorization code from Cognito.
    pub code: Option<String>,
    /// The `state` sent when the sign-in started.
    pub state: Option<String>,
}

/// Finish a sign-in: check state, exchange the code, check the ID token,
/// then start a session and return to where the user was going.
#[utoipa::path(get, path = "/v1/auth/callback", tag = "sign-in",
    params(CallbackQuery),
    responses(
        (status = 302, description = "Signed in; session cookie set"),
        (status = 400, description = "Unknown, used or expired sign-in", body = crate::problem::Problem,
            content_type = "application/problem+json"),
        (status = 502, description = "The identity provider failed", body = crate::problem::Problem,
            content_type = "application/problem+json"),
    ))]
pub async fn callback(
    state: web::Data<AppState>,
    query: web::Query<CallbackQuery>,
) -> Result<HttpResponse, ApiError> {
    let (Some(code), Some(oauth_state)) = (query.code.as_deref(), query.state.as_deref()) else {
        return Err(ApiError::BadRequest);
    };
    if code.len() > MAX_PARAM_LEN || oauth_state.len() > MAX_PARAM_LEN {
        return Err(ApiError::BadRequest);
    }
    let attempt = sessions::take_login_attempt(&state.db, &hash(oauth_state))
        .await
        .map_err(|error| {
            tracing::warn!(%error, "cannot read sign-in attempt");
            ApiError::Unavailable
        })?
        .ok_or(ApiError::BadRequest)?;

    let id_token = state
        .oidc
        .exchange_code(code, &attempt.code_verifier)
        .await
        .map_err(|error| {
            tracing::warn!(%error, "token exchange failed");
            ApiError::BadGateway
        })?;
    let caller = state
        .auth
        .validate_id_token(&id_token, &attempt.nonce)
        .await
        .map_err(|error| {
            tracing::warn!(%error, "ID token rejected");
            ApiError::BadGateway
        })?;
    // A user record (and so any workspace rights) only for a verified
    // address: invitations are matched against it (TM-047).
    if let Some(email) = &caller.verified_email {
        shipsure_db::tenancy::ensure_user(&state.db, &caller.subject, email)
            .await
            .map_err(|error| {
                tracing::warn!(%error, "cannot store user");
                ApiError::Unavailable
            })?;
    }

    // Always a fresh id: a session id known before sign-in is never reused.
    let session_id = random_token()?;
    sessions::create_session(
        &state.db,
        &hash(&session_id),
        &caller.subject,
        ABSOLUTE_TIMEOUT_SECS,
    )
    .await
    .map_err(|error| {
        tracing::warn!(%error, "cannot store session");
        ApiError::Unavailable
    })?;
    tracing::info!(subject = %caller.subject, "signed in");
    let mut response = see_other(&attempt.return_to);
    add_cookie(
        &mut response,
        &session_set_cookie(&session_id, ABSOLUTE_TIMEOUT_SECS),
    )?;
    Ok(response)
}

/// Whether the request's `Origin` is the platform's own origin.
#[must_use]
pub fn same_origin(req: &HttpRequest, public_origin: &str) -> bool {
    req.headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|origin| origin == public_origin)
}

/// Sign out: end the session, clear the cookie and end the Cognito session.
/// Requires a same-origin `Origin` header (CSRF protection).
#[utoipa::path(post, path = "/v1/auth/logout", tag = "sign-in",
    responses(
        (status = 303, description = "Signed out; redirect to the identity provider's sign-out"),
        (status = 403, description = "Request from another origin", body = crate::problem::Problem,
            content_type = "application/problem+json"),
    ))]
pub async fn logout(
    state: web::Data<AppState>,
    req: HttpRequest,
) -> Result<HttpResponse, ApiError> {
    if !same_origin(&req, &state.oidc.config().public_origin) {
        return Err(ApiError::Forbidden);
    }
    if let Some(id) = session_id(req.headers()) {
        sessions::delete_session(&state.db, &hash(&id))
            .await
            .map_err(|error| {
                tracing::warn!(%error, "cannot end session");
                ApiError::Unavailable
            })?;
    }
    let url = state.oidc.logout_url().map_err(|_| ApiError::Unavailable)?;
    let mut response = HttpResponse::SeeOther()
        .insert_header((header::LOCATION, url.as_str()))
        .finish();
    add_cookie(&mut response, &session_set_cookie("", 0))?;
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::http::header::HeaderName;

    fn headers(cookies: &[&str]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for c in cookies {
            map.append(
                HeaderName::from_static("cookie"),
                HeaderValue::from_str(c).unwrap(),
            );
        }
        map
    }

    #[test]
    fn reads_the_session_cookie_among_others() {
        let id = "a".repeat(43);
        let h = headers(&[&format!("theme=dark; {COOKIE_NAME}={id}; other=1")]);
        assert_eq!(session_id(&h), Some(id));
    }

    #[test]
    fn ambiguous_or_malformed_cookies_are_ignored() {
        let id = "a".repeat(43);
        for h in [
            headers(&[]),
            headers(&["other=1"]),
            headers(&[&format!("{COOKIE_NAME}=")]),
            headers(&[&format!("{COOKIE_NAME}={id}; {COOKIE_NAME}={id}")]),
            headers(&[&format!("{COOKIE_NAME}={id}"), &format!("{COOKIE_NAME}=b")]),
            headers(&[&format!("{COOKIE_NAME}={}", "a".repeat(65))]),
            headers(&[&format!("{COOKIE_NAME}=abc%3D")]),
            headers(&[&format!("{COOKIE_NAME}=\"quoted\"")]),
            headers(&[&format!("shipsure_session={id}")]),
        ] {
            assert_eq!(session_id(&h), None, "{h:?}");
        }
    }

    #[test]
    fn set_cookie_has_every_attribute() {
        assert_eq!(
            session_set_cookie("abc", 60),
            "__Host-shipsure_session=abc; Path=/; Max-Age=60; Secure; HttpOnly; SameSite=Lax"
        );
    }
}
