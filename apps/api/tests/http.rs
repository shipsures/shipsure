//! HTTP tests: routes, permissions, problem details, security headers and
//! readiness against real PostgreSQL in a container.

use std::{collections::BTreeSet, time::Duration};

use actix_web::{http::StatusCode, test as atest};
use std::sync::Arc;

use jsonwebtoken::jwk::JwkSet;
use shipsure_api::{AppState, app, auth::TokenValidator, openapi::ApiDoc, routes};
use shipsure_db::testing::TestDatabase;
use shipsure_db::{PoolConfig, lazy_pool};
use shipsure_domain::Permission;
use utoipa::OpenApi;

fn no_keys() -> Arc<TokenValidator> {
    Arc::new(TokenValidator::with_keys(
        "https://issuer.invalid",
        "client",
        &JwkSet { keys: vec![] },
    ))
}

#[cfg(test)]
mod common;

fn unreachable_db() -> Result<AppState, shipsure_db::DbError> {
    Ok(AppState {
        limiter: std::sync::Arc::default(),
        github_webhook_secret: None,
        preview: None,
        sandbox_limit: 1,
        streams: std::sync::Arc::default(),
        directory: std::sync::Arc::new(
            shipsure_providers::directory::memory::MemoryDirectory::default(),
        ),
        auth: no_keys(),
        oidc: common::oidc("https://auth.platform.test"),
        db: lazy_pool(&PoolConfig {
            connect: shipsure_db::Connect::Url(
                "postgres://nobody:nothing@127.0.0.1:1/none".to_owned(),
            ),
            root_cert: None,
            max_connections: 1,
            acquire_timeout: Duration::from_millis(300),
            require_tls: false,
        })?,
    })
}

#[actix_web::test]
async fn healthz_answers_without_a_database() {
    let srv = atest::init_service(app(unreachable_db().expect("pool"))).await;
    let res =
        atest::call_service(&srv, atest::TestRequest::get().uri("/healthz").to_request()).await;
    assert_eq!(res.status(), StatusCode::OK);
}

#[actix_web::test]
async fn readyz_is_unavailable_without_a_database_and_leaks_nothing() {
    let srv = atest::init_service(app(unreachable_db().expect("pool"))).await;
    let res =
        atest::call_service(&srv, atest::TestRequest::get().uri("/readyz").to_request()).await;
    assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        res.headers().get("content-type").unwrap(),
        "application/problem+json"
    );
    let body = String::from_utf8(atest::read_body(res).await.to_vec()).unwrap();
    assert!(body.contains("\"status\":503"));
    for leak in ["127.0.0.1", "postgres", "nobody", "sqlx", "connection"] {
        assert!(
            !body.to_lowercase().contains(leak),
            "body leaks {leak}: {body}"
        );
    }
}

#[actix_web::test]
async fn readyz_is_ready_when_the_database_answers() {
    let pg = TestDatabase::start().expect("postgres");
    let state = AppState {
        limiter: std::sync::Arc::default(),
        github_webhook_secret: None,
        preview: None,
        sandbox_limit: 1,
        streams: std::sync::Arc::default(),
        directory: std::sync::Arc::new(
            shipsure_providers::directory::memory::MemoryDirectory::default(),
        ),
        auth: no_keys(),
        oidc: common::oidc("https://auth.platform.test"),
        db: lazy_pool(&PoolConfig {
            connect: shipsure_db::Connect::Url(pg.url.clone()),
            root_cert: None,
            max_connections: 2,
            acquire_timeout: Duration::from_secs(5),
            require_tls: false,
        })
        .expect("pool"),
    };
    let srv = atest::init_service(app(state)).await;
    let res =
        atest::call_service(&srv, atest::TestRequest::get().uri("/readyz").to_request()).await;
    assert_eq!(res.status(), StatusCode::OK);
}

#[actix_web::test]
async fn unknown_routes_are_problem_details_404() {
    let srv = atest::init_service(app(unreachable_db().expect("pool"))).await;
    let res =
        atest::call_service(&srv, atest::TestRequest::get().uri("/v1/nope").to_request()).await;
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        res.headers().get("content-type").unwrap(),
        "application/problem+json"
    );
}

#[actix_web::test]
async fn security_headers_are_set() {
    let srv = atest::init_service(app(unreachable_db().expect("pool"))).await;
    let res =
        atest::call_service(&srv, atest::TestRequest::get().uri("/healthz").to_request()).await;
    for (name, value) in [
        ("x-content-type-options", "nosniff"),
        ("cache-control", "no-store"),
        ("referrer-policy", "no-referrer"),
        (
            "content-security-policy",
            "default-src 'none'; frame-ancestors 'none'",
        ),
    ] {
        assert_eq!(
            res.headers().get(name).map(|v| v.to_str().unwrap()),
            Some(value),
            "{name}"
        );
    }
}

#[test]
fn every_route_declares_a_permission_and_public_routes_are_few() {
    let public: BTreeSet<_> = routes::table()
        .iter()
        .filter(|r| r.permission == Permission::Public)
        .map(|r| r.path)
        .collect();
    assert_eq!(
        public,
        BTreeSet::from([
            "/healthz",
            "/readyz",
            "/v1/openapi.json",
            // Sign-in must work before there is a session (decision 0027).
            "/v1/auth/login",
            "/v1/auth/callback",
            "/v1/auth/logout",
            // GitHub proves itself with the delivery's signature (M1.5).
            "/v1/webhooks/github",
        ])
    );
}

#[test]
fn openapi_documents_every_route_except_itself() {
    let documented: BTreeSet<String> = ApiDoc::openapi().paths.paths.keys().cloned().collect();
    let served: BTreeSet<String> = routes::table()
        .iter()
        .map(|r| r.path.to_owned())
        .filter(|p| p != "/v1/openapi.json")
        .collect();
    assert_eq!(documented, served);
}
