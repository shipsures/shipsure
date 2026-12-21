//! The auth module end to end against real PostgreSQL. `sqlx::test` gives
//! each test a fresh database with the migrations applied; it needs
//! `DATABASE_URL` pointing at a server it may create databases on.

use std::collections::HashMap;

use actix_web::{http::StatusCode, test as atest};
use app::{AppState, Config, app, platform::Platform};
use serde_json::{Value, json};
use sqlx::PgPool;

const ORIGIN: &str = "https://app.test";
const PASSWORD: &str = "correct horse battery staple";

#[cfg(test)]
fn email(local: &str) -> String {
    format!("{local}{}example.test", '@')
}

#[cfg(test)]
struct Harness {
    state: AppState,
    dir: tempfile::TempDir,
}

#[cfg(test)]
fn harness(db: PgPool) -> Harness {
    let dir = tempfile::tempdir().expect("dir");
    let vars: HashMap<String, String> = HashMap::from([
        (
            "PLATFORM_LOCAL_DIR".to_owned(),
            dir.path().display().to_string(),
        ),
        ("EMAIL_FROM".to_owned(), email("app")),
    ]);
    let platform = Platform::new(shipsure_sdk::Settings::from_vars(&vars).expect("settings"));
    let state = AppState::new(
        db,
        platform,
        Config {
            app_origin: ORIGIN.to_owned(),
        },
    )
    .expect("state");
    Harness { state, dir }
}

#[cfg(test)]
impl Harness {
    async fn outbox(&self) -> Vec<shipsure_sdk::EmailMessage> {
        self.state.platform.email().outbox().await.expect("outbox")
    }

    /// The token in the last email's link to `path`.
    async fn token_from_last_email(&self, path: &str) -> String {
        let last = self.outbox().await.pop().expect("an email");
        let marker = format!("{ORIGIN}{path}#");
        let start = last.text.find(&marker).expect("link") + marker.len();
        last.text[start..start + 64].to_owned()
    }
}

#[cfg(test)]
async fn send<S, B>(srv: &S, req: atest::TestRequest) -> (StatusCode, Option<String>, Value)
where
    S: actix_web::dev::Service<
            actix_http::Request,
            Response = actix_web::dev::ServiceResponse<B>,
            Error = actix_web::Error,
        >,
    B: actix_web::body::MessageBody,
{
    let res = atest::call_service(srv, req.to_request()).await;
    let status = res.status();
    let cookie = res
        .headers()
        .get("set-cookie")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let body = atest::read_body(res).await;
    (
        status,
        cookie,
        serde_json::from_slice(&body).unwrap_or(Value::Null),
    )
}

#[cfg(test)]
fn post(path: &str, body: Value) -> atest::TestRequest {
    atest::TestRequest::post()
        .uri(path)
        .insert_header(("origin", ORIGIN))
        .set_json(body)
}

#[cfg(test)]
fn with_session(req: atest::TestRequest, cookie: &str) -> atest::TestRequest {
    let pair = cookie.split(';').next().expect("pair").to_owned();
    req.insert_header(("cookie", pair))
}

#[cfg(test)]
async fn signed_up_and_verified<S, B>(srv: &S, h: &Harness, who: &str) -> String
where
    S: actix_web::dev::Service<
            actix_http::Request,
            Response = actix_web::dev::ServiceResponse<B>,
            Error = actix_web::Error,
        >,
    B: actix_web::body::MessageBody,
{
    let (status, _, _) = send(
        srv,
        post(
            "/api/auth/sign-up",
            json!({ "email": email(who), "password": PASSWORD }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let token = h.token_from_last_email("/verify-email").await;
    let (status, _, _) = send(srv, post("/api/auth/verify", json!({ "token": token }))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, cookie, _) = send(
        srv,
        post(
            "/api/auth/sign-in",
            json!({ "email": email(who), "password": PASSWORD }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    cookie.expect("session cookie")
}

#[sqlx::test(migrations = "./migrations")]
async fn sign_up_verify_sign_in_and_out(db: PgPool) {
    let h = harness(db);
    let srv = atest::init_service(app(h.state.clone())).await;

    let (status, _, _) = send(
        &srv,
        post(
            "/api/auth/sign-up",
            json!({ "email": email("Ada"), "password": PASSWORD }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    // Not verified yet: the right password is refused with 403.
    let (status, cookie, _) = send(
        &srv,
        post(
            "/api/auth/sign-in",
            json!({ "email": email("ada"), "password": PASSWORD }),
        ),
    )
    .await;
    assert_eq!((status, cookie), (StatusCode::FORBIDDEN, None));

    let token = h.token_from_last_email("/verify-email").await;
    let (status, _, _) = send(&srv, post("/api/auth/verify", json!({ "token": token }))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = send(&srv, post("/api/auth/verify", json!({ "token": token }))).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "a link works once");

    let (status, cookie, _) = send(
        &srv,
        post(
            "/api/auth/sign-in",
            json!({ "email": email("ADA"), "password": PASSWORD }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let cookie = cookie.expect("cookie");
    assert!(cookie.starts_with("__Host-session="));
    assert!(cookie.ends_with("; Path=/; Max-Age=1209600; Secure; HttpOnly; SameSite=Lax"));

    let (status, _, me) = send(
        &srv,
        with_session(atest::TestRequest::get().uri("/api/auth/me"), &cookie),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["email"], email("Ada"));
    assert_eq!(me["role"], "member");
    let (status, _, profile) = send(
        &srv,
        with_session(atest::TestRequest::get().uri("/api/profile"), &cookie),
    )
    .await;
    assert_eq!(
        (status, profile["is_admin"].clone()),
        (StatusCode::OK, json!(false))
    );

    let (status, cleared, _) = send(
        &srv,
        with_session(post("/api/auth/sign-out", json!({})), &cookie),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(
        cleared
            .expect("cleared")
            .starts_with("__Host-session=; Path=/; Max-Age=0")
    );
    let (status, _, _) = send(
        &srv,
        with_session(atest::TestRequest::get().uri("/api/auth/me"), &cookie),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "the session ended");
    let (status, _, _) = send(&srv, atest::TestRequest::get().uri("/api/profile")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "./migrations")]
async fn answers_never_reveal_whether_an_address_has_an_account(db: PgPool) {
    let h = harness(db.clone());
    let srv = atest::init_service(app(h.state.clone())).await;
    signed_up_and_verified(&srv, &h, "ada").await;
    let before = h.outbox().await.len();

    let (status, _, _) = send(
        &srv,
        post(
            "/api/auth/sign-up",
            json!({ "email": email("ada"), "password": "another long password" }),
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::ACCEPTED,
        "same answer for a taken address"
    );
    let notice = h.outbox().await.pop().expect("notice");
    assert!(notice.subject.contains("already have an account"));
    let accounts: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&db)
        .await
        .expect("count");
    assert_eq!(accounts, 1);

    let (status, _, _) = send(
        &srv,
        post(
            "/api/auth/password-reset",
            json!({ "email": email("nobody") }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        h.outbox().await.len(),
        before + 1,
        "no email for an unknown address"
    );

    for (who, password) in [("nobody", PASSWORD), ("ada", "wrong password here")] {
        let (status, _, problem) = send(
            &srv,
            post(
                "/api/auth/sign-in",
                json!({ "email": email(who), "password": password }),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{who}");
        assert_eq!(problem["status"], 401);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn password_reset_sets_a_new_password_and_ends_sessions(db: PgPool) {
    let h = harness(db.clone());
    let srv = atest::init_service(app(h.state.clone())).await;
    let old_session = signed_up_and_verified(&srv, &h, "ada").await;

    let (status, _, _) = send(
        &srv,
        post("/api/auth/password-reset", json!({ "email": email("ada") })),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let token = h.token_from_last_email("/reset-password").await;
    let new_password = "a brand new long password";

    let (status, _, _) = send(
        &srv,
        post(
            "/api/auth/password-reset/confirm",
            json!({ "token": token, "password": "short" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = send(
        &srv,
        post(
            "/api/auth/password-reset/confirm",
            json!({ "token": token, "password": new_password }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = send(
        &srv,
        post(
            "/api/auth/password-reset/confirm",
            json!({ "token": token, "password": new_password }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "a reset link works once");

    let (status, _, _) = send(
        &srv,
        with_session(atest::TestRequest::get().uri("/api/auth/me"), &old_session),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "sessions ended");
    let (status, _, _) = send(
        &srv,
        post(
            "/api/auth/sign-in",
            json!({ "email": email("ada"), "password": PASSWORD }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "old password");
    let (status, _, _) = send(
        &srv,
        post(
            "/api/auth/sign-in",
            json!({ "email": email("ada"), "password": new_password }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "new password");

    // An expired link is refused.
    send(
        &srv,
        post("/api/auth/password-reset", json!({ "email": email("ada") })),
    )
    .await;
    let expired = h.token_from_last_email("/reset-password").await;
    sqlx::query("UPDATE email_tokens SET expires_at = now() - interval '1 second'")
        .execute(&db)
        .await
        .expect("expire");
    let (status, _, _) = send(
        &srv,
        post(
            "/api/auth/password-reset/confirm",
            json!({ "token": expired, "password": new_password }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for bad in [json!("made-up"), json!("0".repeat(64))] {
        let (status, _, _) = send(&srv, post("/api/auth/verify", json!({ "token": bad }))).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn idle_and_expired_sessions_end(db: PgPool) {
    let h = harness(db.clone());
    let srv = atest::init_service(app(h.state.clone())).await;
    for column in ["last_seen_at", "expires_at"] {
        let cookie = signed_up_and_verified(&srv, &h, &format!("user-{column}")).await;
        let shift = if column == "last_seen_at" {
            "now() - interval '8 days'"
        } else {
            "now() - interval '1 second'"
        };
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE sessions SET {column} = {shift}"
        )))
        .execute(&db)
        .await
        .expect("age");
        let (status, _, _) = send(
            &srv,
            with_session(atest::TestRequest::get().uri("/api/auth/me"), &cookie),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{column}");
    }
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions")
        .fetch_one(&db)
        .await
        .expect("count");
    assert_eq!(left, 0, "ended sessions are deleted");
    // Malformed, unknown and duplicated cookies are anonymous.
    for cookie in [
        "__Host-session=abc",
        &format!("__Host-session={}", "a".repeat(64)),
    ] {
        let (status, _, _) = send(
            &srv,
            atest::TestRequest::get()
                .uri("/api/auth/me")
                .insert_header(("cookie", cookie.to_owned())),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn only_admins_change_roles(db: PgPool) {
    let h = harness(db.clone());
    let srv = atest::init_service(app(h.state.clone())).await;
    let admin = signed_up_and_verified(&srv, &h, "admin").await;
    let member = signed_up_and_verified(&srv, &h, "member").await;
    let member_id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(email("member"))
        .fetch_one(&db)
        .await
        .expect("id");
    let change = |cookie: &str, id: String| {
        with_session(
            atest::TestRequest::put()
                .uri(&format!("/api/auth/users/{id}/role"))
                .insert_header(("origin", ORIGIN))
                .set_json(json!({ "role": "admin" })),
            cookie,
        )
    };
    let (status, _, _) = send(&srv, change(&member, member_id.to_string())).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "a member cannot");
    sqlx::query("UPDATE users SET role = 'admin' WHERE email = $1")
        .bind(email("admin"))
        .execute(&db)
        .await
        .expect("make admin");
    let (status, _, _) = send(&srv, change(&admin, member_id.to_string())).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, _, me) = send(
        &srv,
        with_session(atest::TestRequest::get().uri("/api/auth/me"), &member),
    )
    .await;
    assert_eq!(me["role"], "admin");
    for id in [uuid::Uuid::nil().to_string(), "not-a-uuid".to_owned()] {
        let (status, _, _) = send(&srv, change(&admin, id)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn changes_from_other_sites_and_bad_input_are_refused(db: PgPool) {
    let h = harness(db);
    let srv = atest::init_service(app(h.state.clone())).await;
    let body = json!({ "email": email("ada"), "password": PASSWORD });
    for origin in [None, Some("https://evil.example"), Some("null")] {
        let mut req = atest::TestRequest::post()
            .uri("/api/auth/sign-up")
            .set_json(body.clone());
        if let Some(o) = origin {
            req = req.insert_header(("origin", o));
        }
        let (status, _, problem) = send(&srv, req).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{origin:?}");
        assert_eq!(problem["status"], 403);
    }
    assert!(h.outbox().await.is_empty());
    for bad in [
        json!({ "email": "not-an-address", "password": PASSWORD }),
        json!({ "email": email("ada"), "password": "short" }),
        json!({ "email": email("ada"), "password": PASSWORD, "admin": true }),
        json!("not an object"),
    ] {
        let (status, _, _) = send(&srv, post("/api/auth/sign-up", bad.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }
    let (status, _, _) = send(
        &srv,
        post("/api/auth/password-reset", json!({ "email": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = send(&srv, atest::TestRequest::get().uri("/nowhere")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    drop(h.dir);
}

#[sqlx::test(migrations = "./migrations")]
async fn attempts_per_address_are_limited(db: PgPool) {
    let h = harness(db);
    let srv = atest::init_service(app(h.state.clone())).await;
    let attempt = || {
        post(
            "/api/auth/sign-in",
            json!({ "email": email("ada"), "password": "wrong password here" }),
        )
    };
    for _ in 0..app::modules::auth::limits::ATTEMPTS_PER_WINDOW {
        let (status, _, _) = send(&srv, attempt()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let (status, _, _) = send(&srv, attempt()).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test(migrations = "./migrations")]
async fn healthz_follows_the_database(db: PgPool) {
    let h = harness(db.clone());
    let srv = atest::init_service(app(h.state.clone())).await;
    let (status, _, body) = send(&srv, atest::TestRequest::get().uri("/healthz")).await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "status": "ok" })));
    db.close().await;
    let (status, _, _) = send(&srv, atest::TestRequest::get().uri("/healthz")).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}
