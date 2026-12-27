//! Workspaces, members, invitations and the admin tester invitation over
//! HTTP (M1.2), against real
//! PostgreSQL with the API connected as the application role, so row-level
//! security applies exactly as in staging.
//!
//! The cross-tenant and role tests walk the route table: every route that
//! names a workspace is called by a member of another workspace, by members
//! whose role is too low, by a signed-in person with no workspace rights and
//! anonymously. A new workspace route is covered without anyone writing a
//! test for it (TM-008, TM-047, TM-050).

use std::{sync::Arc, time::Duration};

use actix_web::{
    http::{Method, StatusCode},
    test as atest,
};
use serde_json::{Value, json};
use shipsure_api::{AppState, app, auth::TokenValidator, routes};
use shipsure_db::{PgPool, PoolConfig, lazy_pool, migrate, testing::TestDatabase};
use shipsure_domain::{Permission, Role, ids::UserId};
use shipsure_providers::{AdminStatus, directory::memory::MemoryDirectory};

#[cfg(test)]
mod common;
use common::*;

#[cfg(test)]
fn email(local: &str) -> String {
    format!("{local}{}example.test", '@')
}

#[cfg(test)]
struct Harness {
    state: AppState,
    directory: Arc<MemoryDirectory>,
    issuer: Issuer,
    admin: PgPool,
    _db: TestDatabase,
}

#[cfg(test)]
async fn harness() -> Harness {
    let db = TestDatabase::start().expect("postgres");
    let admin = lazy_pool(&PoolConfig {
        connect: shipsure_db::Connect::Url(db.url.clone()),
        root_cert: None,
        max_connections: 2,
        acquire_timeout: Duration::from_secs(5),
        require_tls: false,
    })
    .expect("admin pool");
    migrate(&admin).await.expect("migrate");
    shipsure_db::set_app_role_password(&admin, "app password")
        .await
        .expect("password");
    let app_pool = lazy_pool(&PoolConfig {
        connect: shipsure_db::Connect::Parts {
            host: "127.0.0.1".to_owned(),
            port: db.port,
            database: "postgres".to_owned(),
            user: shipsure_db::APP_ROLE.to_owned(),
            password: "app password".to_owned(),
        },
        root_cert: None,
        max_connections: 4,
        acquire_timeout: Duration::from_secs(5),
        require_tls: false,
    })
    .expect("app pool");
    let issuer = Issuer::new();
    let jwks = issuer.jwks(KID);
    let directory = Arc::new(MemoryDirectory::default());
    Harness {
        directory: directory.clone(),
        state: AppState {
            auth: Arc::new(TokenValidator::with_keys(ISSUER, CLIENT, &jwks)),
            db: app_pool,
            oidc: oidc("https://auth.platform.test"),
            limiter: Arc::default(),
            directory,
            github_webhook_secret: None,
            preview: None,
            sandbox_limit: 1,
            streams: std::sync::Arc::default(),
        },
        issuer,
        admin,
        _db: db,
    }
}

/// A signed-in person: their user id and a bearer token.
#[cfg(test)]
struct Person {
    id: UserId,
    token: String,
}

#[cfg(test)]
impl Harness {
    fn token_for(&self, subject: &str) -> String {
        let mut claims = access_claims();
        claims["sub"] = json!(subject);
        self.issuer.token(&claims)
    }

    /// Someone who signed in with a verified address.
    async fn person(&self, name: &str) -> Person {
        let id = shipsure_db::tenancy::ensure_user(&self.state.db, name, &email(name))
            .await
            .expect("user");
        Person {
            id,
            token: self.token_for(name),
        }
    }

    async fn count(&self, sql: &str) -> i64 {
        shipsure_db::sqlx::query_scalar(shipsure_db::sqlx::AssertSqlSafe(sql.to_owned()))
            .fetch_one(&self.admin)
            .await
            .expect("count")
    }
}

#[cfg(test)]
async fn call<S, B>(
    srv: &S,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value)
where
    S: actix_web::dev::Service<
            actix_http::Request,
            Response = actix_web::dev::ServiceResponse<B>,
            Error = actix_web::Error,
        >,
    B: actix_web::body::MessageBody,
{
    let mut req = atest::TestRequest::default().method(method).uri(uri);
    if let Some(t) = token {
        req = req.insert_header(("authorization", format!("Bearer {t}")));
    }
    if let Some(b) = body {
        req = req.set_json(b);
    }
    let res = atest::call_service(srv, req.to_request()).await;
    let status = res.status();
    let bytes = atest::read_body(res).await;
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

#[cfg(test)]
macro_rules! call {
    ($srv:expr, $method:ident, $uri:expr, $who:expr) => {
        call($srv, Method::$method, &$uri, Some(&$who.token), None)
    };
    ($srv:expr, $method:ident, $uri:expr, $who:expr, $body:expr) => {
        call($srv, Method::$method, &$uri, Some(&$who.token), Some($body))
    };
}

/// The path of `spec` for `workspace` and `member`, and a valid body.
#[cfg(test)]
fn request_for(spec: &routes::RouteSpec, workspace: &str, member: &str) -> (String, Option<Value>) {
    let path = spec
        .path
        .replace("{workspace_id}", workspace)
        .replace("{user_id}", member)
        .replace("{project_id}", "prj_00000000000000000000000000")
        .replace("{session_id}", "ses_00000000000000000000000000")
        .replace("{checkpoint_id}", "chk_00000000000000000000000000");
    let body = match (spec.method.as_str(), spec.path) {
        ("POST", p) if p.ends_with("/invitations") => {
            Some(json!({ "email": email("newcomer"), "role": "viewer" }))
        }
        ("PUT", _) => Some(json!({ "role": "viewer" })),
        ("POST", p) if p.ends_with("/messages") => Some(json!({ "content": "Hej" })),
        ("POST", p) if p.ends_with("/projects") => Some(json!({
            "name": "Intrång", "answers": { "public_pages": "no" }, "choice": "recommended"
        })),
        _ => None,
    };
    (path, body)
}

#[cfg(test)]
fn workspace_routes() -> Vec<routes::RouteSpec> {
    routes::table()
        .into_iter()
        .filter(|r| matches!(r.permission, Permission::Workspace(_)))
        .collect()
}

#[test]
fn every_workspace_route_names_its_workspace() {
    let routes = workspace_routes();
    assert!(routes.len() >= 5, "workspace routes missing from the table");
    for spec in &routes {
        assert!(
            spec.path.contains(routes::WORKSPACE_SEGMENT),
            "{} {} has a workspace permission but no {{workspace_id}}",
            spec.method,
            spec.path
        );
    }
    // And every route that names a workspace checks membership.
    for spec in routes::table() {
        if spec.path.contains(routes::WORKSPACE_SEGMENT) {
            assert!(
                matches!(spec.permission, Permission::Workspace(_)),
                "{} {} names a workspace without a workspace permission",
                spec.method,
                spec.path
            );
        }
    }
}

#[actix_web::test]
async fn create_invite_accept_and_list() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;
    let alice = h.person("alice").await;
    let bob = h.person("bob").await;

    let (status, ws) = call!(
        &srv,
        POST,
        "/v1/workspaces",
        alice,
        json!({ "name": "  Alice AB " })
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(ws["name"], "Alice AB");
    assert_eq!(ws["role"], "owner");
    let id = ws["id"].as_str().expect("id").to_owned();
    assert!(id.starts_with("ws_"));

    let (status, got) = call!(&srv, GET, format!("/v1/workspaces/{id}"), alice).await;
    assert_eq!((status, &got), (StatusCode::OK, &ws));

    let (status, inv) = call!(
        &srv,
        POST,
        format!("/v1/workspaces/{id}/invitations"),
        alice,
        json!({ "email": email("BOB"), "role": "editor" })
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let token = inv["token"].as_str().expect("token").to_owned();
    assert_eq!(token.len(), 43);
    assert!(inv["expires_at"].as_str().expect("expiry").ends_with('Z'));
    // Only the hash is stored.
    assert_eq!(
        h.count(&format!(
            "SELECT count(*) FROM invitations WHERE token_hash = sha256('{token}'::bytea)"
        ))
        .await,
        1
    );

    // Before accepting, bob sees nothing of it.
    let (status, _) = call!(&srv, GET, format!("/v1/workspaces/{id}"), bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, joined) = call!(
        &srv,
        POST,
        "/v1/invitations/accept",
        bob,
        json!({ "token": token })
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(joined["id"], json!(id));
    assert_eq!(joined["role"], "editor");
    // A used invitation does not work again.
    let (status, _) = call!(
        &srv,
        POST,
        "/v1/invitations/accept",
        bob,
        json!({ "token": token })
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, members) = call!(&srv, GET, format!("/v1/workspaces/{id}/members"), bob).await;
    assert_eq!(status, StatusCode::OK);
    let roles: Vec<_> = members["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|m| {
            (
                m["user_id"].as_str().expect("id").to_owned(),
                m["role"].clone(),
            )
        })
        .collect();
    let mut expected = vec![
        (alice.id.to_string(), json!("owner")),
        (bob.id.to_string(), json!("editor")),
    ];
    expected.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(roles, expected);
    assert_eq!(members["next"], Value::Null);

    let (status, list) = call!(&srv, GET, "/v1/workspaces", bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["items"], json!([joined]));

    // Every change is in the audit log.
    let actions: Vec<String> = shipsure_db::sqlx::query_scalar(
        "SELECT action FROM audit_events WHERE workspace_id = $1 ORDER BY id",
    )
    .bind(&id)
    .fetch_all(&h.admin)
    .await
    .expect("audit");
    assert_eq!(
        actions,
        ["workspace.created", "invitation.created", "member.joined"]
    );
}

#[actix_web::test]
async fn invitations_are_bound_to_their_address_and_expire() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;
    let alice = h.person("alice").await;
    let carol = h.person("carol").await;
    let (_, ws) = call!(&srv, POST, "/v1/workspaces", alice, json!({ "name": "A" })).await;
    let id = ws["id"].as_str().expect("id").to_owned();
    let uri = format!("/v1/workspaces/{id}/invitations");
    let invite = |who: &str| {
        call(
            &srv,
            Method::POST,
            &uri,
            Some(&alice.token),
            Some(json!({ "email": email(who), "role": "viewer" })),
        )
    };

    // Carol holds a link meant for dave: refused.
    let (_, for_dave) = invite("dave").await;
    let (status, _) = call!(
        &srv,
        POST,
        "/v1/invitations/accept",
        carol,
        json!({ "token": for_dave["token"] })
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Inviting the same address again replaces the earlier invitation.
    let (_, first) = invite("carol").await;
    let (_, second) = invite("carol").await;
    let (status, _) = call!(
        &srv,
        POST,
        "/v1/invitations/accept",
        carol,
        json!({ "token": first["token"] })
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // An expired invitation is refused.
    shipsure_db::sqlx::query("UPDATE invitations SET expires_at = now() - interval '1 second'")
        .execute(&h.admin)
        .await
        .expect("expire");
    let (status, _) = call!(
        &srv,
        POST,
        "/v1/invitations/accept",
        carol,
        json!({ "token": second["token"] })
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Made-up and oversized tokens are refused alike.
    for token in [json!("made-up"), json!("x".repeat(500)), json!("")] {
        let (status, _) = call!(
            &srv,
            POST,
            "/v1/invitations/accept",
            carol,
            json!({ "token": token })
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    assert_eq!(
        h.count("SELECT count(*) FROM memberships").await,
        1,
        "only alice is a member"
    );
}

/// Every workspace route, called on workspace A by the owner of workspace B,
/// is refused, and A is unchanged (TM-008).
#[actix_web::test]
async fn no_workspace_route_reaches_another_workspace() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;
    let alice = h.person("alice").await;
    let bob = h.person("bob").await;
    let mallory = h.person("mallory").await;
    let (_, a) = call!(&srv, POST, "/v1/workspaces", alice, json!({ "name": "A" })).await;
    let a = a["id"].as_str().expect("id").to_owned();
    let (_, inv) = call!(
        &srv,
        POST,
        format!("/v1/workspaces/{a}/invitations"),
        alice,
        json!({ "email": email("bob"), "role": "editor" })
    )
    .await;
    call!(
        &srv,
        POST,
        "/v1/invitations/accept",
        bob,
        json!({ "token": inv["token"] })
    )
    .await;
    let (status, _) = call!(
        &srv,
        POST,
        "/v1/workspaces",
        mallory,
        json!({ "name": "B" })
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let state = "SELECT (SELECT count(*) FROM memberships)
                      + (SELECT count(*) FROM projects) * 100
                      + (SELECT count(*) FROM invitations) * 1000
                      + (SELECT count(*) FROM audit_events) * 1000000
                      + (SELECT count(*) FROM memberships WHERE role = 'owner') * 1000000000";
    let before = h.count(state).await;
    let routes = workspace_routes();
    for spec in &routes {
        for target in [a.as_str(), "ws_00000000000000000000000000", "not-an-id"] {
            let (path, body) = request_for(spec, target, bob.id.as_str());
            let (status, problem) =
                call(&srv, spec.method.clone(), &path, Some(&mallory.token), body).await;
            assert_eq!(
                status,
                StatusCode::FORBIDDEN,
                "{} {path} as another workspace's owner",
                spec.method
            );
            assert_eq!(problem["status"], 403);
        }
    }
    assert_eq!(h.count(state).await, before, "workspace A changed");
}

/// Members whose role is too low are refused on every route that needs more
/// (TM-050); anonymous callers get 401 and people with no user record 403
/// (TM-047).
#[actix_web::test]
async fn every_workspace_route_checks_the_role() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;
    let alice = h.person("alice").await;
    let (_, ws) = call!(&srv, POST, "/v1/workspaces", alice, json!({ "name": "A" })).await;
    let id = ws["id"].as_str().expect("id").to_owned();
    let mut members = Vec::new();
    for (name, role) in [("vera", Role::Viewer), ("eddie", Role::Editor)] {
        let person = h.person(name).await;
        let (_, inv) = call!(
            &srv,
            POST,
            format!("/v1/workspaces/{id}/invitations"),
            alice,
            json!({ "email": email(name), "role": role.as_str() })
        )
        .await;
        let (status, _) = call!(
            &srv,
            POST,
            "/v1/invitations/accept",
            person,
            json!({ "token": inv["token"] })
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        members.push((person, role));
    }
    let nobody = Person {
        id: alice.id.clone(),
        token: h.token_for("signed-in-but-never-recorded"),
    };
    let before = h.count("SELECT count(*) FROM audit_events").await;

    for spec in workspace_routes() {
        let Permission::Workspace(required) = spec.permission else {
            continue;
        };
        for (person, role) in &members {
            if role.includes(required) {
                continue;
            }
            let (path, body) = request_for(&spec, &id, alice.id.as_str());
            let (status, _) =
                call(&srv, spec.method.clone(), &path, Some(&person.token), body).await;
            assert_eq!(
                status,
                StatusCode::FORBIDDEN,
                "{} {path} as {role:?}",
                spec.method
            );
        }
        let (path, body) = request_for(&spec, &id, alice.id.as_str());
        let (status, _) = call(&srv, spec.method.clone(), &path, None, body.clone()).await;
        assert_eq!(
            status,
            StatusCode::UNAUTHORIZED,
            "{} {path} anonymous",
            spec.method
        );
        let (status, _) = call(&srv, spec.method.clone(), &path, Some(&nobody.token), body).await;
        assert_eq!(
            status,
            StatusCode::FORBIDDEN,
            "{} {path} with no user",
            spec.method
        );
    }
    assert_eq!(h.count("SELECT count(*) FROM audit_events").await, before);

    // Viewers and editors can read.
    for (person, _) in &members {
        let (status, _) = call!(&srv, GET, format!("/v1/workspaces/{id}/members"), person).await;
        assert_eq!(status, StatusCode::OK);
    }
    // Without a user record there are no workspace rights at all.
    for (method, uri, body) in [
        (Method::POST, "/v1/workspaces", Some(json!({ "name": "X" }))),
        (Method::GET, "/v1/workspaces", None),
        (
            Method::POST,
            "/v1/invitations/accept",
            Some(json!({ "token": "t" })),
        ),
    ] {
        let (status, _) = call(&srv, method, uri, Some(&nobody.token), body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
    }
}

#[actix_web::test]
async fn the_last_owner_stays() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;
    let alice = h.person("alice").await;
    let bob = h.person("bob").await;
    let (_, ws) = call!(&srv, POST, "/v1/workspaces", alice, json!({ "name": "A" })).await;
    let id = ws["id"].as_str().expect("id").to_owned();
    let me = format!("/v1/workspaces/{id}/members/{}", alice.id);
    let them = format!("/v1/workspaces/{id}/members/{}", bob.id);

    let (status, _) = call!(&srv, PUT, me, alice, json!({ "role": "editor" })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call!(&srv, DELETE, me, alice).await;
    assert_eq!(status, StatusCode::CONFLICT);
    // Not a member yet.
    let (status, _) = call!(&srv, PUT, them, alice, json!({ "role": "owner" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call!(&srv, DELETE, them, alice).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call!(
        &srv,
        DELETE,
        format!("/v1/workspaces/{id}/members/bogus"),
        alice
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (_, inv) = call!(
        &srv,
        POST,
        format!("/v1/workspaces/{id}/invitations"),
        alice,
        json!({ "email": email("bob"), "role": "viewer" })
    )
    .await;
    call!(
        &srv,
        POST,
        "/v1/invitations/accept",
        bob,
        json!({ "token": inv["token"] })
    )
    .await;
    let (status, _) = call!(&srv, PUT, them, alice, json!({ "role": "owner" })).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    // Setting the same role again is a no-op.
    let (status, _) = call!(&srv, PUT, them, alice, json!({ "role": "owner" })).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    // With two owners, one may step down, and then the other stays.
    let (status, _) = call!(&srv, PUT, me, alice, json!({ "role": "viewer" })).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call!(&srv, DELETE, them, bob).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call!(&srv, DELETE, me, bob).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    // Removed: alice no longer sees the workspace.
    let (status, _) = call!(&srv, GET, format!("/v1/workspaces/{id}"), alice).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        h.count("SELECT count(*) FROM memberships WHERE role = 'owner'")
            .await,
        1
    );
}

#[actix_web::test]
async fn creating_is_capped_and_idempotent() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;
    let alice = h.person("alice").await;
    let create = |key: Option<&str>| {
        let mut req = atest::TestRequest::post()
            .uri("/v1/workspaces")
            .insert_header(("authorization", format!("Bearer {}", alice.token)))
            .set_json(json!({ "name": "A" }));
        if let Some(k) = key {
            req = req.insert_header(("idempotency-key", k.to_owned()));
        }
        req.to_request()
    };
    let first = atest::call_service(&srv, create(Some("key-1"))).await;
    assert_eq!(first.status(), StatusCode::CREATED);
    let first: Value = atest::read_body_json(first).await;
    let again = atest::call_service(&srv, create(Some("key-1"))).await;
    assert_eq!(again.status(), StatusCode::OK);
    let again: Value = atest::read_body_json(again).await;
    assert_eq!(first, again);

    for key in ["", "has space", &"k".repeat(129)] {
        let res = atest::call_service(&srv, create(Some(key))).await;
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{key:?}");
    }
    for _ in 1..shipsure_api::workspaces::MAX_WORKSPACES_PER_USER {
        let res = atest::call_service(&srv, create(None)).await;
        assert_eq!(res.status(), StatusCode::CREATED);
    }
    let res = atest::call_service(&srv, create(None)).await;
    assert_eq!(res.status(), StatusCode::CONFLICT, "over the cap");
    // A replay still answers once the cap is reached.
    let res = atest::call_service(&srv, create(Some("key-1"))).await;
    assert_eq!(res.status(), StatusCode::OK);

    // Pages of one.
    let (_, page) = call!(&srv, GET, "/v1/workspaces?limit=1", alice).await;
    assert_eq!(page["items"].as_array().map(Vec::len), Some(1));
    let next = page["next"].as_str().expect("next").to_owned();
    let (_, rest) = call!(
        &srv,
        GET,
        format!("/v1/workspaces?limit=5&after={next}"),
        alice
    )
    .await;
    assert_eq!(rest["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(rest["next"], Value::Null);
    let (status, _) = call!(
        &srv,
        GET,
        format!(
            "/v1/workspaces/{}/members?limit=1",
            first["id"].as_str().expect("id")
        ),
        alice
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[actix_web::test]
async fn bad_input_is_a_problem_400() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;
    let alice = h.person("alice").await;
    let (_, ws) = call!(&srv, POST, "/v1/workspaces", alice, json!({ "name": "A" })).await;
    let id = ws["id"].as_str().expect("id").to_owned();
    for (method, uri, body) in [
        (
            Method::POST,
            "/v1/workspaces".to_owned(),
            json!({ "name": "" }),
        ),
        (
            Method::POST,
            "/v1/workspaces".to_owned(),
            json!({ "name": "x".repeat(101) }),
        ),
        (
            Method::POST,
            "/v1/workspaces".to_owned(),
            json!({ "name": "a\u{0007}b" }),
        ),
        (
            Method::POST,
            "/v1/workspaces".to_owned(),
            json!({ "name": "A", "extra": 1 }),
        ),
        (
            Method::POST,
            format!("/v1/workspaces/{id}/invitations"),
            json!({ "email": "nope", "role": "viewer" }),
        ),
        (
            Method::POST,
            format!("/v1/workspaces/{id}/invitations"),
            json!({ "email": email("x"), "role": "admin" }),
        ),
        (
            Method::PUT,
            format!("/v1/workspaces/{id}/members/{}", alice.id),
            json!({ "role": "root" }),
        ),
    ] {
        let (status, problem) =
            call(&srv, method, &uri, Some(&alice.token), Some(body.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri} {body}");
        assert_eq!(problem["status"], 400, "problem details for {uri} {body}");
    }
    for query in ["limit=0", "limit=101", "limit=x", "after=nope"] {
        for path in [
            "/v1/workspaces".to_owned(),
            format!("/v1/workspaces/{id}/members"),
        ] {
            let (status, _) = call!(&srv, GET, format!("{path}?{query}"), alice).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{path}?{query}");
        }
    }
}

/// Each signed-in caller has their own count per route (TM-013).
#[actix_web::test]
async fn routes_are_rate_limited_per_caller() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;
    let alice = h.person("alice").await;
    let bob = h.person("bob").await;
    let limit = routes::table()
        .into_iter()
        .find(|r| r.path == "/v1/invitations/accept")
        .expect("route")
        .limit
        .per_caller;
    for _ in 0..limit {
        let (status, _) = call!(
            &srv,
            POST,
            "/v1/invitations/accept",
            alice,
            json!({ "token": "t" })
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (status, problem) = call!(
        &srv,
        POST,
        "/v1/invitations/accept",
        alice,
        json!({ "token": "t" })
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(problem["status"], 429);
    let (status, _) = call!(
        &srv,
        POST,
        "/v1/invitations/accept",
        bob,
        json!({ "token": "t" })
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "another caller is not affected"
    );
    let (status, _) = call!(&srv, GET, "/v1/workspaces", alice).await;
    assert_eq!(status, StatusCode::OK, "another route is not affected");
}

#[test]
fn admin_routes_and_the_admin_permission_go_together() {
    let table = routes::table();
    assert!(table.iter().any(|r| r.permission == Permission::Admin));
    for spec in table {
        assert_eq!(
            spec.path.starts_with("/v1/admin/"),
            spec.permission == Permission::Admin,
            "{} {}",
            spec.method,
            spec.path
        );
    }
}

/// Only a platform admin with a second factor can invite testers, and each
/// invitation is in the platform audit log (TM-047).
#[actix_web::test]
async fn only_an_admin_with_a_second_factor_invites_testers() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;
    let body = || Some(json!({ "email": email("tester") }));
    let invite = |token: Option<String>, body: Option<Value>| {
        let srv = &srv;
        async move {
            call(
                srv,
                Method::POST,
                "/v1/admin/testers",
                token.as_deref(),
                body,
            )
            .await
        }
    };
    for (subject, status) in [
        (
            "admin-no-mfa",
            AdminStatus {
                admin: true,
                mfa: false,
            },
        ),
        (
            "member-with-mfa",
            AdminStatus {
                admin: false,
                mfa: true,
            },
        ),
        ("nobody", AdminStatus::default()),
    ] {
        h.directory.set_status(subject, status);
        let (code, _) = invite(Some(h.token_for(subject)), body()).await;
        assert_eq!(code, StatusCode::FORBIDDEN, "{subject}");
    }
    let (code, _) = invite(None, body()).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);
    assert!(h.directory.accounts().is_empty(), "nothing was created");

    h.directory.set_status(
        "root-admin",
        AdminStatus {
            admin: true,
            mfa: true,
        },
    );
    let admin = Some(h.token_for("root-admin"));
    let (code, answer) = invite(admin.clone(), body()).await;
    assert_eq!(
        (code, answer),
        (StatusCode::CREATED, json!({ "status": "invited" }))
    );
    let (code, answer) = invite(admin.clone(), body()).await;
    assert_eq!(
        (code, answer),
        (StatusCode::OK, json!({ "status": "already_exists" }))
    );
    assert_eq!(h.directory.accounts(), [email("tester")]);
    let audit: Vec<(String, String, String)> = shipsure_db::sqlx::query_as(
        "SELECT actor, action, subject FROM platform_audit_events ORDER BY id",
    )
    .fetch_all(&h.admin)
    .await
    .expect("audit");
    assert_eq!(
        audit,
        [
            (
                "root-admin".to_owned(),
                "tester.invited".to_owned(),
                "sub-1".to_owned()
            ),
            (
                "root-admin".to_owned(),
                "tester.already_exists".to_owned(),
                "sub-1".to_owned()
            ),
        ]
    );
    // The application cannot read the platform audit log.
    let read = shipsure_db::sqlx::query("SELECT * FROM platform_audit_events")
        .execute(&h.state.db)
        .await;
    assert!(read.is_err(), "the app role read the platform audit log");

    for bad in [
        json!({ "email": "nope" }),
        json!({ "email": email("x"), "role": "admin" }),
    ] {
        let (code, _) = invite(admin.clone(), Some(bad.clone())).await;
        assert_eq!(code, StatusCode::BAD_REQUEST, "{bad}");
    }
    // A directory outage refuses, whether checking the admin or inviting.
    h.directory.set_failing(true);
    let (code, _) = invite(admin, body()).await;
    assert_eq!(code, StatusCode::SERVICE_UNAVAILABLE);
}

/// M1.4: the recommendation comes from the rubric, the customer's choice
/// decides `web_kind`, and the audit event records answers, choice, rubric
/// version and template commit (TM-053).
#[actix_web::test]
async fn projects_are_created_from_the_recommendation_and_audited() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;
    let alice = h.person("alice").await;
    let (_, ws) = call!(&srv, POST, "/v1/workspaces", alice, json!({ "name": "A" })).await;
    let id = ws["id"].as_str().expect("id").to_owned();

    let (status, rubric) = call!(&srv, GET, "/v1/stack/rubric", alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(rubric["version"], 1);
    assert!(
        rubric["questions"]
            .as_array()
            .is_some_and(|q| !q.is_empty() && q.len() <= 3)
    );

    let shop = json!({ "public_pages": "yes", "findable": "yes" });
    let (status, rec) = call!(
        &srv,
        POST,
        "/v1/stack/recommendation",
        alice,
        json!({ "answers": shop })
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (rec["recommended"].clone(), rec["alternative"].clone()),
        (json!("server"), json!("static"))
    );
    assert_eq!(rec["monthly_cost_difference_usd"], 8);
    assert!(rec["reason"]["sv"].as_str().is_some_and(|r| !r.is_empty()));

    let projects_uri = format!("/v1/workspaces/{id}/projects");
    let create = |name: &str, answers: Value, choice: &str| {
        call(
            &srv,
            Method::POST,
            &projects_uri,
            Some(&alice.token),
            Some(json!({ "name": name, "answers": answers, "choice": choice })),
        )
    };
    let (status, shop_project) = create("Café Åre butik", shop.clone(), "recommended").await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(shop_project["slug"], "cafe-are-butik");
    assert_eq!(shop_project["web_kind"], "server");
    let (status, other) = create("Intern lista", shop.clone(), "alternative").await;
    assert_eq!(
        (status, other["web_kind"].clone()),
        (StatusCode::CREATED, json!("static"))
    );

    let (status, _) = create("Café Åre butik", shop.clone(), "recommended").await;
    assert_eq!(status, StatusCode::CONFLICT, "same name, same slug");
    for (name, answers) in [
        ("X", json!({ "public_pages": "yes" })),
        ("X", json!({ "public_pages": "no", "findable": "yes" })),
        ("X", json!({ "colour": "yes" })),
        ("!!!", json!({ "public_pages": "no" })),
        ("", json!({ "public_pages": "no" })),
    ] {
        let (status, _) = create(name, answers.clone(), "recommended").await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{name:?} {answers}");
    }

    let (status, page) = call!(
        &srv,
        GET,
        format!("/v1/workspaces/{id}/projects?limit=1"),
        alice
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["items"][0]["id"], shop_project["id"]);
    let next = page["next"].as_str().expect("next").to_owned();
    let (_, rest) = call!(
        &srv,
        GET,
        format!("/v1/workspaces/{id}/projects?after={next}"),
        alice
    )
    .await;
    assert_eq!(rest["items"][0]["id"], other["id"]);

    let details: Value = shipsure_db::sqlx::query_scalar(
        "SELECT details FROM audit_events WHERE action = 'project.created' AND subject = $1",
    )
    .bind(shop_project["id"].as_str().expect("id"))
    .fetch_one(&h.admin)
    .await
    .expect("audit");
    assert_eq!(details["rubric_version"], 1);
    assert_eq!(details["answers"], shop);
    assert_eq!(
        (details["recommended"].clone(), details["chosen"].clone()),
        (json!("server"), json!("server"))
    );
    assert_eq!(details["web_kind"], "server");
    assert_eq!(details["backend"], "rust-actix");
    assert_eq!(
        details["template_commit"],
        shipsure_api::projects::template_commit()
    );
}

/// GitHub webhooks (M1.5, TM-014): only a delivery signed with the secret
/// is recorded, each delivery id once; without a secret everything is
/// refused.
#[actix_web::test]
async fn github_webhooks_need_the_signature_and_count_each_delivery_once() {
    let h = harness().await;
    let secret = "s".repeat(40);
    let mut state = h.state.clone();
    state.github_webhook_secret = Some(Arc::new(secret.clone().into_bytes()));
    let srv = atest::init_service(app(state)).await;
    let body = br#"{"action":"created","installation":{"id":1}}"#;
    let delivery = "6f1ed002-ab5d-42e0-868f-9e45e2bfbc3b";
    let send = |signature: Option<String>, delivery: &str, event: &str, body: &[u8]| {
        let mut req = atest::TestRequest::post()
            .uri("/v1/webhooks/github")
            .insert_header(("x-github-delivery", delivery.to_owned()))
            .insert_header(("x-github-event", event.to_owned()))
            .set_payload(body.to_vec());
        if let Some(s) = signature {
            req = req.insert_header(("x-hub-signature-256", s));
        }
        req.to_request()
    };
    let signed = |b: &[u8]| Some(shipsure_github::webhook::sign(secret.as_bytes(), b));

    let res = atest::call_service(&srv, send(signed(body), delivery, "installation", body)).await;
    assert_eq!(res.status(), StatusCode::OK);
    let answer: Value = atest::read_body_json(res).await;
    assert_eq!(answer["status"], "recorded");

    let res = atest::call_service(&srv, send(signed(body), delivery, "installation", body)).await;
    assert_eq!(res.status(), StatusCode::OK);
    let answer: Value = atest::read_body_json(res).await;
    assert_eq!(
        answer["status"], "duplicate",
        "a replay is not processed again"
    );

    for (signature, what) in [
        (None, "unsigned"),
        (Some("sha256=00".to_owned()), "malformed"),
        (
            Some(shipsure_github::webhook::sign(
                b"another secret of forty characters!!!!!",
                body,
            )),
            "another secret",
        ),
        (
            signed(br#"{"action":"deleted"}"#),
            "signature of another body",
        ),
    ] {
        let res = atest::call_service(
            &srv,
            send(
                signature,
                "11111111-ab5d-42e0-868f-9e45e2bfbc3b",
                "installation",
                body,
            ),
        )
        .await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED, "{what}");
    }
    for (delivery, event) in [
        ("not-a-uuid", "installation"),
        ("22222222-ab5d-42e0-868f-9e45e2bfbc3b", "Bad-Event"),
    ] {
        let res = atest::call_service(&srv, send(signed(body), delivery, event, body)).await;
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{delivery} {event}");
    }
    assert_eq!(h.count("SELECT count(*) FROM github_deliveries").await, 1);
    let stored: (String, Option<String>) =
        shipsure_db::sqlx::query_as("SELECT event, action FROM github_deliveries")
            .fetch_one(&h.admin)
            .await
            .expect("row");
    assert_eq!(
        stored,
        ("installation".to_owned(), Some("created".to_owned()))
    );

    // Without a configured secret every delivery is refused.
    let unconfigured = atest::init_service(app(h.state.clone())).await;
    let res = atest::call_service(
        &unconfigured,
        send(
            signed(body),
            "33333333-ab5d-42e0-868f-9e45e2bfbc3b",
            "installation",
            body,
        ),
    )
    .await;
    assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
}

/// Builder sessions (M1.6, TM-049, TM-052): a session needs a ready
/// repository; one active sandbox per tester; a preview link only for a
/// running session, signed for the caller and that session; another
/// workspace can neither see nor stop it.
#[actix_web::test]
async fn sessions_start_preview_and_stop() {
    use shipsure_domain::preview::{Kind, PreviewKeys};
    let h = harness().await;
    let key = [5_u8; 32];
    let mut state = h.state.clone();
    state.preview =
        shipsure_api::sessions::PreviewConfig::new("https://preview.example.test/", &key);
    let srv = atest::init_service(app(state)).await;
    let alice = h.person("alice").await;
    let bob = h.person("bob").await;
    let (_, ws) = call!(&srv, POST, "/v1/workspaces", alice, json!({ "name": "A" })).await;
    let id = ws["id"].as_str().expect("id").to_owned();
    let (_, other) = call!(&srv, POST, "/v1/workspaces", bob, json!({ "name": "B" })).await;
    let bob_ws = other["id"].as_str().expect("id").to_owned();
    let (status, project) = call!(
        &srv,
        POST,
        format!("/v1/workspaces/{id}/projects"),
        alice,
        json!({ "name": "Butik", "answers": { "public_pages": "no" }, "choice": "recommended" })
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let project = project["id"].as_str().expect("project").to_owned();

    // Not before the repository is ready.
    let start = format!("/v1/workspaces/{id}/projects/{project}/sessions");
    let (status, problem) = call(&srv, Method::POST, &start, Some(&alice.token), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(problem["type"], "urn:shipsure:problem:not-ready");
    shipsure_db::sqlx::query(
        "UPDATE projects SET repository = 'org/butik', repository_status = 'ready'",
    )
    .execute(&h.admin)
    .await
    .expect("ready");

    let (status, session) = call(&srv, Method::POST, &start, Some(&alice.token), None).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(session["state"], "starting");
    let sid = session["id"].as_str().expect("session").to_owned();
    assert!(sid.starts_with("ses_"));
    assert_eq!(
        h.count("SELECT count(*) FROM outbox WHERE topic = 'session.start'")
            .await,
        1
    );
    assert_eq!(
        h.count("SELECT count(*) FROM audit_events WHERE action = 'session.started'")
            .await,
        1
    );

    // One active sandbox per tester.
    let (status, problem) = call(&srv, Method::POST, &start, Some(&alice.token), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(problem["type"], "urn:shipsure:problem:sandbox-limit");
    assert_eq!(h.count("SELECT count(*) FROM builder_sessions").await, 1);

    // A preview link only once the sandbox runs.
    let preview = format!("/v1/workspaces/{id}/sessions/{sid}/preview");
    let (status, problem) = call(&srv, Method::POST, &preview, Some(&alice.token), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(problem["type"], "urn:shipsure:problem:not-ready");
    shipsure_db::sqlx::query("UPDATE builder_sessions SET state = 'running'")
        .execute(&h.admin)
        .await
        .expect("running");
    let (status, link) = call(&srv, Method::POST, &preview, Some(&alice.token), None).await;
    assert_eq!(status, StatusCode::OK);
    let url = link["url"].as_str().expect("url");
    let token = url
        .strip_prefix("https://preview.example.test/_shipsure/enter?token=")
        .expect("preview origin");
    let grant = PreviewKeys::new(&key)
        .expect("key")
        .verify(Kind::Enter, token, u64::try_from(time_now()).expect("now"))
        .expect("valid token");
    assert_eq!(grant.session, sid);
    assert_eq!(grant.user, alice.id.as_str());

    // Another workspace: alice's session does not exist there, and naming
    // alice's workspace is refused at the gate.
    for (path, method) in [
        (
            format!("/v1/workspaces/{bob_ws}/sessions/{sid}"),
            Method::GET,
        ),
        (
            format!("/v1/workspaces/{bob_ws}/sessions/{sid}/preview"),
            Method::POST,
        ),
        (
            format!("/v1/workspaces/{bob_ws}/sessions/{sid}/stop"),
            Method::POST,
        ),
    ] {
        let (status, _) = call(&srv, method, &path, Some(&bob.token), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    let (status, _) = call(
        &srv,
        Method::GET,
        &format!("/v1/workspaces/{id}/sessions/{sid}"),
        Some(&bob.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(
        &srv,
        Method::POST,
        &format!("/v1/workspaces/{bob_ws}/projects/{project}/sessions"),
        Some(&bob.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "another workspace's project");

    // Alice reads and stops her own.
    let (status, got) = call(
        &srv,
        Method::GET,
        &format!("/v1/workspaces/{id}/sessions/{sid}"),
        Some(&alice.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(got["state"], "running");
    let (status, _) = call(
        &srv,
        Method::POST,
        &format!("/v1/workspaces/{id}/sessions/{sid}/stop"),
        Some(&alice.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        h.count("SELECT count(*) FROM outbox WHERE topic = 'session.stop'")
            .await,
        1
    );

    // Without preview settings, links are unavailable.
    let srv = atest::init_service(app(h.state.clone())).await;
    let (status, _) = call(&srv, Method::POST, &preview, Some(&alice.token), None).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

/// A log writer that keeps everything written, to prove what is not logged.
#[cfg(test)]
#[derive(Clone, Default)]
struct Captured(Arc<std::sync::Mutex<Vec<u8>>>);

#[cfg(test)]
impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("lock").extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Captured {
    type Writer = Self;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

/// The first chunk of a streaming response.
#[cfg(test)]
async fn first_chunk<B: actix_web::body::MessageBody + Unpin>(body: B) -> String {
    let mut body = std::pin::pin!(body);
    let chunk = std::future::poll_fn(|cx| body.as_mut().poll_next(cx))
        .await
        .expect("a chunk")
        .map_err(|_| ())
        .expect("no error");
    String::from_utf8(chunk.to_vec()).expect("utf-8")
}

/// The builder (M1.7): messages with idempotency, the key check before
/// storage and logs (TM-006), checkpoints, undo queued for the worker
/// (TM-051), the event stream and its per-person limit (TM-052), and
/// another workspace finding none of it (TM-049).
#[actix_web::test]
async fn builder_chat_checkpoints_undo_and_events() {
    let h = harness().await;
    let srv = atest::init_service(app(h.state.clone())).await;
    let alice = h.person("alice").await;
    let bob = h.person("bob").await;
    let (_, ws) = call!(&srv, POST, "/v1/workspaces", alice, json!({ "name": "A" })).await;
    let id = ws["id"].as_str().expect("id").to_owned();
    let (_, other) = call!(&srv, POST, "/v1/workspaces", bob, json!({ "name": "B" })).await;
    let bob_ws = other["id"].as_str().expect("id").to_owned();
    let (_, project) = call!(
        &srv,
        POST,
        format!("/v1/workspaces/{id}/projects"),
        alice,
        json!({ "name": "Butik", "answers": { "public_pages": "no" }, "choice": "recommended" })
    )
    .await;
    let project = project["id"].as_str().expect("project").to_owned();
    shipsure_db::sqlx::query(
        "UPDATE projects SET repository = 'org/butik', repository_status = 'ready'",
    )
    .execute(&h.admin)
    .await
    .expect("ready");
    let (_, session) = call(
        &srv,
        Method::POST,
        &format!("/v1/workspaces/{id}/projects/{project}/sessions"),
        Some(&alice.token),
        None,
    )
    .await;
    let sid = session["id"].as_str().expect("session").to_owned();
    shipsure_db::sqlx::query("UPDATE builder_sessions SET state = 'running'")
        .execute(&h.admin)
        .await
        .expect("running");
    let messages = format!("/v1/workspaces/{id}/sessions/{sid}/messages");

    // A message, and a retry with the same key stores nothing new.
    let send = |key: &'static str, content: String| {
        atest::TestRequest::post()
            .uri(&messages)
            .insert_header(("authorization", format!("Bearer {}", alice.token)))
            .insert_header(("idempotency-key", key))
            .set_json(json!({ "content": content }))
            .to_request()
    };
    let res = atest::call_service(&srv, send("k1", "Gör rubriken blå".to_owned())).await;
    assert_eq!(res.status(), StatusCode::CREATED);
    let first: Value = atest::read_body_json(res).await;
    let res = atest::call_service(&srv, send("k1", "Gör rubriken blå".to_owned())).await;
    assert_eq!(res.status(), StatusCode::OK);
    let again: Value = atest::read_body_json(res).await;
    assert_eq!(first["id"], again["id"]);
    assert_eq!(first["author"], "customer");

    // Key-like text is refused, and neither stored nor logged.
    let key = ["gh", "p_", "Zq9xV2mK7pL4nR8sT1wY3bC6dF0gH5jA2eUk"].concat();
    let logs = Captured::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(logs.clone())
        .with_max_level(tracing::Level::TRACE)
        .finish();
    let guard = tracing::subscriber::set_default(subscriber);
    let res = atest::call_service(&srv, send("k2", format!("Här är min nyckel: {key}"))).await;
    drop(guard);
    assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let problem: Value = atest::read_body_json(res).await;
    assert_eq!(problem["type"], "urn:shipsure:problem:secret-in-message");
    let logged = String::from_utf8(logs.0.lock().expect("lock").clone()).expect("utf-8");
    assert!(
        logged.contains("github-token"),
        "the kind is logged: {logged}"
    );
    assert!(!logged.contains(&key), "the key reached the logs");
    assert!(!logged.contains("min nyckel"), "the text reached the logs");
    assert_eq!(h.count("SELECT count(*) FROM messages").await, 1);
    let stored = h
        .count(&format!(
            "SELECT count(*) FROM messages WHERE content LIKE '%{}%'",
            &key[..10]
        ))
        .await;
    assert_eq!(stored, 0);

    // Too long.
    let res = atest::call_service(
        &srv,
        send("k3", "a".repeat(shipsure_api::chat::MAX_MESSAGE_CHARS + 1)),
    )
    .await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    let problem: Value = atest::read_body_json(res).await;
    assert_eq!(problem["type"], "urn:shipsure:problem:message-too-long");

    let (status, page) = call!(&srv, GET, messages, alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["items"].as_array().map(Vec::len), Some(1));

    // A checkpoint (recorded by the worker), listed and undone.
    let chk = shipsure_domain::ids::CheckpointId::from_u128(time_now() << 64).to_string();
    shipsure_db::sqlx::query(
        "INSERT INTO checkpoints (id, workspace_id, session_id, commit_sha, kind, summary)
         VALUES ($1, $2, $3, $4, 'change', 'Ändrade sidans titel')",
    )
    .bind(&chk)
    .bind(&id)
    .bind(&sid)
    .bind("a".repeat(40))
    .execute(&h.admin)
    .await
    .expect("checkpoint");
    let (status, page) = call!(
        &srv,
        GET,
        format!("/v1/workspaces/{id}/sessions/{sid}/checkpoints"),
        alice
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["items"][0]["id"], chk.as_str());
    assert_eq!(page["items"][0]["summary"], "Ändrade sidans titel");
    let undo = format!("/v1/workspaces/{id}/sessions/{sid}/checkpoints/{chk}/undo");
    let (status, _) = call(&srv, Method::POST, &undo, Some(&alice.token), None).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        h.count("SELECT count(*) FROM outbox WHERE topic = 'checkpoint.undo'")
            .await,
        1
    );
    assert_eq!(
        h.count("SELECT count(*) FROM audit_events WHERE action = 'checkpoint.undo_requested'")
            .await,
        1
    );
    let (status, _) = call(
        &srv,
        Method::POST,
        &format!(
            "/v1/workspaces/{id}/sessions/{sid}/checkpoints/chk_00000000000000000000000000/undo"
        ),
        Some(&alice.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // The event stream starts with the current state.
    let events = format!("/v1/workspaces/{id}/sessions/{sid}/events");
    let open = || {
        atest::TestRequest::get()
            .uri(&events)
            .insert_header(("authorization", format!("Bearer {}", alice.token)))
            .to_request()
    };
    let res = atest::call_service(&srv, open()).await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok()),
        Some("text/event-stream")
    );
    let chunk = first_chunk(res.into_body()).await;
    assert!(
        chunk.starts_with("event: session\ndata: {\"state\":\"running\""),
        "{chunk}"
    );
    assert!(
        chunk.contains("event: message\n") && chunk.contains("Gör rubriken blå"),
        "{chunk}"
    );
    assert!(
        chunk.contains("event: checkpoint\n") && chunk.contains(&chk),
        "{chunk}"
    );

    // At most three open streams per person.
    let held: Vec<_> =
        futures_util::future::join_all((0..3).map(|_| atest::call_service(&srv, open()))).await;
    assert!(held.iter().all(|r| r.status() == StatusCode::OK));
    let res = atest::call_service(&srv, open()).await;
    assert_eq!(res.status(), StatusCode::TOO_MANY_REQUESTS);
    drop(held);
    let res = atest::call_service(&srv, open()).await;
    assert_eq!(res.status(), StatusCode::OK);
    drop(res);

    // Another workspace finds none of it; naming alice's is refused.
    for (method, path, body) in [
        (
            Method::GET,
            format!("/v1/workspaces/{bob_ws}/sessions/{sid}/messages"),
            None,
        ),
        (
            Method::POST,
            format!("/v1/workspaces/{bob_ws}/sessions/{sid}/messages"),
            Some(json!({ "content": "intrång" })),
        ),
        (
            Method::GET,
            format!("/v1/workspaces/{bob_ws}/sessions/{sid}/checkpoints"),
            None,
        ),
        (
            Method::POST,
            format!("/v1/workspaces/{bob_ws}/sessions/{sid}/checkpoints/{chk}/undo"),
            None,
        ),
        (
            Method::GET,
            format!("/v1/workspaces/{bob_ws}/sessions/{sid}/events"),
            None,
        ),
    ] {
        let (status, _) = call(&srv, method, &path, Some(&bob.token), body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    let (status, _) = call!(&srv, GET, events, bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(h.count("SELECT count(*) FROM messages").await, 1);

    // After the session ends: no more messages or undo.
    shipsure_db::sqlx::query("UPDATE builder_sessions SET state = 'stopped'")
        .execute(&h.admin)
        .await
        .expect("stopped");
    let res = atest::call_service(&srv, send("k4", "Hallå?".to_owned())).await;
    assert_eq!(res.status(), StatusCode::CONFLICT);
    let (status, _) = call(&srv, Method::POST, &undo, Some(&alice.token), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[cfg(test)]
fn time_now() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_secs()
        .into()
}
