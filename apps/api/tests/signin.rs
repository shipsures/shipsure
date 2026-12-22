//! Browser sign-in end to end (decision 0027) against real PostgreSQL and a
//! local stand-in for Cognito's token endpoint that enforces PKCE: login,
//! callback, session cookie, `/v1/me`, timeouts, CSRF, open redirects,
//! replay and sign-out.

use std::{
    net::TcpListener,
    sync::{Arc, Mutex},
    time::Duration,
};

use actix_web::{
    App, HttpRequest, HttpResponse, HttpServer,
    http::{StatusCode, header},
    test as atest, web,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use reqwest::Url;
use serde::Deserialize;
use serde_json::json;
use shipsure_api::{AppState, app, auth::TokenValidator, oidc::pkce_challenge, signin};
use shipsure_db::{PoolConfig, lazy_pool, migrate, testing::TestDatabase};
use shipsure_domain::session::{ABSOLUTE_TIMEOUT_SECS, COOKIE_NAME};

#[cfg(test)]
mod common;
use common::*;

#[cfg(test)]
mod support {
    use super::*;

    /// What the stand-in Cognito expects and how it answers.
    #[derive(Default)]
    pub struct Expect {
        /// PKCE challenge from the authorize URL; the verifier must match it.
        pub challenge: String,
        /// Nonce to put in the ID token.
        pub nonce: String,
        /// Extra ID-token claims (for example `email` and `email_verified`).
        pub extra: serde_json::Map<String, serde_json::Value>,
    }

    pub struct FakeCognito {
        pub issuer: Issuer,
        pub expect: Mutex<Expect>,
    }

    #[derive(Deserialize)]
    pub struct TokenForm {
        grant_type: String,
        client_id: String,
        code: String,
        redirect_uri: String,
        code_verifier: String,
    }

    pub async fn token_endpoint(
        fake: web::Data<FakeCognito>,
        req: HttpRequest,
        form: web::Form<TokenForm>,
    ) -> HttpResponse {
        let basic = format!("Basic {}", STANDARD.encode(format!("{CLIENT}:test-secret")));
        let authorised = req
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            == Some(basic.as_str());
        let expect = fake.expect.lock().expect("lock");
        let valid = authorised
            && form.grant_type == "authorization_code"
            && form.client_id == CLIENT
            && form.code == "good-code"
            && form.redirect_uri == format!("{ORIGIN}/v1/auth/callback")
            && pkce_challenge(&form.code_verifier) == expect.challenge;
        if !valid {
            return HttpResponse::BadRequest().json(json!({ "error": "invalid_grant" }));
        }
        let mut claims = id_claims(&expect.nonce);
        if let Some(map) = claims.as_object_mut() {
            map.extend(expect.extra.clone());
        }
        HttpResponse::Ok().json(json!({
            "id_token": fake.issuer.token(&claims),
            "access_token": "not-used", "token_type": "Bearer", "expires_in": 3600,
        }))
    }

    pub struct Harness {
        pub state: AppState,
        pub fake: web::Data<FakeCognito>,
        pub _db: TestDatabase,
    }

    pub async fn harness() -> Harness {
        let db = TestDatabase::start().expect("postgres");
        let pool = lazy_pool(&PoolConfig {
            connect: shipsure_db::Connect::Url(db.url.clone()),
            root_cert: None,
            max_connections: 4,
            acquire_timeout: Duration::from_secs(5),
            require_tls: false,
        })
        .expect("pool");
        migrate(&pool).await.expect("migrate");

        let issuer = Issuer::new();
        let jwks = issuer.jwks(KID);
        let fake = web::Data::new(FakeCognito {
            issuer,
            expect: Mutex::new(Expect::default()),
        });
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let server_fake = fake.clone();
        let server = HttpServer::new(move || {
            App::new()
                .app_data(server_fake.clone())
                .route("/oauth2/token", web::post().to(token_endpoint))
        })
        .listen(listener)
        .expect("listen")
        .workers(1)
        .run();
        actix_web::rt::spawn(server);

        Harness {
            state: AppState {
                limiter: std::sync::Arc::default(),
                github_webhook_secret: None,
                preview: None,
                sandbox_limit: 1,
                streams: std::sync::Arc::default(),
                directory: std::sync::Arc::new(
                    shipsure_providers::directory::memory::MemoryDirectory::default(),
                ),
                auth: Arc::new(TokenValidator::with_keys(ISSUER, CLIENT, &jwks)),
                db: pool,
                oidc: oidc(&format!("http://127.0.0.1:{port}")),
            },
            fake,
            _db: db,
        }
    }

    pub fn param(url: &Url, name: &str) -> String {
        url.query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
            .unwrap_or_default()
    }

    /// Run login; tell the fake what Cognito would have seen; return `state`.
    pub async fn start_login<S, B>(srv: &S, h: &Harness, return_to: &str) -> String
    where
        S: actix_web::dev::Service<
                actix_http::Request,
                Response = actix_web::dev::ServiceResponse<B>,
                Error = actix_web::Error,
            >,
    {
        let uri = format!("/v1/auth/login?return_to={}", urlencode(return_to));
        let res = atest::call_service(srv, atest::TestRequest::get().uri(&uri).to_request()).await;
        assert_eq!(res.status(), StatusCode::FOUND);
        let url: Url = location_of(&res).parse().expect("url");
        assert_eq!(url.path(), "/oauth2/authorize");
        for (k, v) in [
            ("response_type", "code"),
            ("client_id", CLIENT),
            ("scope", "openid email"),
            ("code_challenge_method", "S256"),
        ] {
            assert_eq!(param(&url, k), v, "{k}");
        }
        assert_eq!(
            param(&url, "redirect_uri"),
            format!("{ORIGIN}/v1/auth/callback")
        );
        let mut expect = h.fake.expect.lock().expect("lock");
        expect.challenge = param(&url, "code_challenge");
        expect.nonce = param(&url, "nonce");
        param(&url, "state")
    }

    pub fn location_of<B>(res: &actix_web::dev::ServiceResponse<B>) -> String {
        res.headers()
            .get(header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .expect("location")
            .to_owned()
    }

    pub fn urlencode(s: &str) -> String {
        url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
    }

    /// Full sign-in; returns the session id from the cookie and the redirect.
    pub async fn sign_in<S, B>(srv: &S, h: &Harness, return_to: &str) -> (String, String)
    where
        S: actix_web::dev::Service<
                actix_http::Request,
                Response = actix_web::dev::ServiceResponse<B>,
                Error = actix_web::Error,
            >,
    {
        let state = start_login(srv, h, return_to).await;
        let res = atest::call_service(
            srv,
            atest::TestRequest::get()
                .uri(&format!("/v1/auth/callback?code=good-code&state={state}"))
                .to_request(),
        )
        .await;
        assert_eq!(res.status(), StatusCode::FOUND);
        let set = set_cookie_of(&res).expect("session cookie");
        let (pair, attrs) = set.split_once("; ").expect("attributes");
        let value = pair
            .strip_prefix(&format!("{COOKIE_NAME}="))
            .expect("cookie name");
        // Secure, HttpOnly, SameSite=Lax, Path=/ and no Domain.
        assert_eq!(
            attrs,
            format!("Path=/; Max-Age={ABSOLUTE_TIMEOUT_SECS}; Secure; HttpOnly; SameSite=Lax")
        );
        (value.to_owned(), location_of(&res))
    }

    pub async fn me_with_cookie<S, B>(srv: &S, session: &str) -> StatusCode
    where
        S: actix_web::dev::Service<
                actix_http::Request,
                Response = actix_web::dev::ServiceResponse<B>,
                Error = actix_web::Error,
            >,
    {
        atest::call_service(
            srv,
            atest::TestRequest::get()
                .uri("/v1/me")
                .insert_header((
                    header::COOKIE,
                    format!("{COOKIE_NAME}={}", session.to_owned()),
                ))
                .to_request(),
        )
        .await
        .status()
    }

    pub async fn sqlx_count(h: &Harness, sql: &'static str, arg: &[u8]) -> i64 {
        shipsure_db::sqlx::query_scalar::<_, i64>(sql)
            .bind(arg)
            .fetch_one(&h.state.db)
            .await
            .expect("count")
    }

    pub async fn exec(h: &Harness, sql: &'static str) {
        shipsure_db::sqlx::query(sql)
            .execute(&h.state.db)
            .await
            .expect("exec");
    }

    pub fn set_cookie_of<B>(res: &actix_web::dev::ServiceResponse<B>) -> Option<String> {
        res.headers()
            .get(header::SET_COOKIE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    }
}
use support::*;

#[actix_web::test]
async fn sign_in_sets_a_session_cookie_that_authenticates() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;
    let (session, to) = sign_in(&srv, &h, "/projects/1").await;
    assert_eq!(to, "/projects/1");
    assert_eq!(session.len(), 43);

    let res = atest::call_service(
        &srv,
        atest::TestRequest::get()
            .uri("/v1/me")
            .insert_header((header::COOKIE, format!("{COOKIE_NAME}={}", session.clone())))
            .to_request(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let body = String::from_utf8(atest::read_body(res).await.to_vec()).expect("utf8");
    assert!(body.contains("\"subject\":\"user-123\""), "{body}");

    // Only the hash of the id is stored, and no token at all.
    let raw: i64 = sqlx_count(
        &h,
        "SELECT count(*) FROM sessions WHERE id_hash = $1",
        session.as_bytes(),
    )
    .await;
    let hashed: i64 = sqlx_count(
        &h,
        "SELECT count(*) FROM sessions WHERE id_hash = $1",
        &signin::hash(&session),
    )
    .await;
    assert_eq!((raw, hashed), (0, 1));
}

#[actix_web::test]
async fn a_sign_in_state_works_once() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;
    let state = start_login(&srv, &h, "/").await;
    let callback = format!("/v1/auth/callback?code=good-code&state={state}");
    let first =
        atest::call_service(&srv, atest::TestRequest::get().uri(&callback).to_request()).await;
    assert_eq!(first.status(), StatusCode::FOUND);
    let replay =
        atest::call_service(&srv, atest::TestRequest::get().uri(&callback).to_request()).await;
    assert_eq!(replay.status(), StatusCode::BAD_REQUEST);
    assert!(set_cookie_of(&replay).is_none());
}

#[actix_web::test]
async fn bad_callbacks_are_refused_without_a_session() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;

    // Unknown state, missing parameters, oversized values.
    let long = "a".repeat(4096);
    for uri in [
        "/v1/auth/callback?code=good-code&state=unknown".to_owned(),
        "/v1/auth/callback?code=good-code".to_owned(),
        "/v1/auth/callback?state=x".to_owned(),
        "/v1/auth/callback?error=access_denied".to_owned(),
        format!("/v1/auth/callback?code={long}&state=x"),
    ] {
        let res = atest::call_service(&srv, atest::TestRequest::get().uri(&uri).to_request()).await;
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{uri}");
        assert!(set_cookie_of(&res).is_none(), "{uri}");
    }

    // Expired attempt.
    let state = start_login(&srv, &h, "/").await;
    exec(
        &h,
        "UPDATE login_attempts SET expires_at = now() - interval '1 second'",
    )
    .await;
    let res = atest::call_service(
        &srv,
        atest::TestRequest::get()
            .uri(&format!("/v1/auth/callback?code=good-code&state={state}"))
            .to_request(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // Wrong code (the provider refuses the exchange).
    let state = start_login(&srv, &h, "/").await;
    let res = atest::call_service(
        &srv,
        atest::TestRequest::get()
            .uri(&format!("/v1/auth/callback?code=stolen-code&state={state}"))
            .to_request(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::BAD_GATEWAY);
    assert!(set_cookie_of(&res).is_none());
}

#[actix_web::test]
async fn pkce_verifier_must_match_the_challenge() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;
    let state = start_login(&srv, &h, "/").await;
    // An attacker's challenge: the server's real verifier no longer matches.
    h.fake.expect.lock().expect("lock").challenge =
        pkce_challenge("attacker-verifier-attacker-verifier-attacker");
    let res = atest::call_service(
        &srv,
        atest::TestRequest::get()
            .uri(&format!("/v1/auth/callback?code=good-code&state={state}"))
            .to_request(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::BAD_GATEWAY);
    assert!(set_cookie_of(&res).is_none());
}

#[actix_web::test]
async fn id_token_must_carry_the_sign_in_nonce() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;
    let state = start_login(&srv, &h, "/").await;
    h.fake.expect.lock().expect("lock").nonce = "a-different-nonce-value".to_owned();
    let res = atest::call_service(
        &srv,
        atest::TestRequest::get()
            .uri(&format!("/v1/auth/callback?code=good-code&state={state}"))
            .to_request(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::BAD_GATEWAY);
    assert!(set_cookie_of(&res).is_none());
}

#[actix_web::test]
async fn sign_in_never_redirects_off_site() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;
    for evil in ["https://evil.example/", "//evil.example", "/\\evil.example"] {
        let (_, to) = sign_in(&srv, &h, evil).await;
        assert_eq!(to, "/", "{evil}");
    }
}

#[actix_web::test]
async fn sessions_end_when_idle_or_expired() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;

    let (idle, _) = sign_in(&srv, &h, "/").await;
    assert_eq!(me_with_cookie(&srv, &idle).await, StatusCode::OK);
    exec(
        &h,
        "UPDATE sessions SET last_seen_at = now() - interval '61 minutes'",
    )
    .await;
    assert_eq!(me_with_cookie(&srv, &idle).await, StatusCode::UNAUTHORIZED);

    let (old, _) = sign_in(&srv, &h, "/").await;
    assert_eq!(me_with_cookie(&srv, &old).await, StatusCode::OK);
    exec(
        &h,
        "UPDATE sessions SET expires_at = now() - interval '1 second'",
    )
    .await;
    assert_eq!(me_with_cookie(&srv, &old).await, StatusCode::UNAUTHORIZED);

    // Unknown and oversized cookies are anonymous.
    assert_eq!(
        me_with_cookie(&srv, "made-up").await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        me_with_cookie(&srv, &"a".repeat(100)).await,
        StatusCode::UNAUTHORIZED
    );
}

#[actix_web::test]
async fn cookie_changes_need_a_same_origin_request() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;
    let (session, _) = sign_in(&srv, &h, "/").await;
    let post = |origin: Option<&str>| {
        let mut req = atest::TestRequest::post()
            .uri("/v1/invitations/accept")
            .set_json(serde_json::json!({ "token": "unknown" }))
            .insert_header((header::COOKIE, format!("{COOKIE_NAME}={}", session.clone())));
        if let Some(o) = origin {
            req = req.insert_header((header::ORIGIN, o.to_owned()));
        }
        req.to_request()
    };
    // No Origin, or another origin: the cookie is ignored (anonymous → 401).
    assert_eq!(
        atest::call_service(&srv, post(None)).await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        atest::call_service(&srv, post(Some("https://evil.example")))
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    // Same origin: authenticated, then refused only because this test user
    // signed in without a verified address and so has no workspace rights.
    assert_eq!(
        atest::call_service(&srv, post(Some(ORIGIN))).await.status(),
        StatusCode::FORBIDDEN
    );
}

#[actix_web::test]
async fn sign_out_ends_the_session() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;
    let (session, _) = sign_in(&srv, &h, "/").await;
    let logout = |origin: Option<&str>| {
        let mut req = atest::TestRequest::post()
            .uri("/v1/auth/logout")
            .insert_header((header::COOKIE, format!("{COOKIE_NAME}={}", session.clone())));
        if let Some(o) = origin {
            req = req.insert_header((header::ORIGIN, o.to_owned()));
        }
        req.to_request()
    };

    let cross = atest::call_service(&srv, logout(Some("https://evil.example"))).await;
    assert_eq!(cross.status(), StatusCode::FORBIDDEN);
    assert_eq!(me_with_cookie(&srv, &session).await, StatusCode::OK);

    let res = atest::call_service(&srv, logout(Some(ORIGIN))).await;
    assert_eq!(res.status(), StatusCode::SEE_OTHER);
    let to: Url = location_of(&res).parse().expect("url");
    assert_eq!(to.path(), "/logout");
    assert_eq!(param(&to, "client_id"), CLIENT);
    assert_eq!(param(&to, "logout_uri"), format!("{ORIGIN}/"));
    assert_eq!(
        set_cookie_of(&res).as_deref(),
        Some(format!("{COOKIE_NAME}=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax").as_str())
    );

    assert_eq!(
        me_with_cookie(&srv, &session).await,
        StatusCode::UNAUTHORIZED
    );
}

/// A sign-in with a verified address creates the user record that workspace
/// rights hang on; an unverified or missing address creates none (TM-047).
#[actix_web::test]
async fn only_a_verified_address_creates_a_user() {
    let at = '@';
    for (extra, creates) in [
        (
            json!({ "email": format!("tester{at}example.test"), "email_verified": true }),
            true,
        ),
        (
            json!({ "email": format!("tester{at}example.test"), "email_verified": false }),
            false,
        ),
        (json!({ "email": format!("tester{at}example.test") }), false),
        (json!({}), false),
    ] {
        let h = harness().await;
        h.fake.expect.lock().expect("lock").extra = extra.as_object().cloned().unwrap_or_default();
        let srv = atest::init_service(app(h.state.clone())).await;
        let _ = sign_in(&srv, &h, "/").await;
        let user = shipsure_db::workspaces::user_for_subject(&h.state.db, "user-123")
            .await
            .expect("lookup");
        assert_eq!(user.is_some(), creates, "{extra}");
    }
}
