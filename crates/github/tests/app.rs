//! The GitHub App client against a local stand-in for GitHub's REST API:
//! the JWT it signs, the token scope each call asks for, and the order of
//! calls that creates, fills and protects a repository. The real
//! organisation is checked by the deploy (`shipsure-worker github-check`).

use std::{
    net::TcpListener,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use actix_web::{App, HttpRequest, HttpResponse, HttpServer, web};
use aws_lc_rs::{
    encoding::AsDer,
    rsa::{KeyPair, KeySize},
    signature::KeyPair as _,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde_json::{Value, json};
use shipsure_github::{AppCredentials, File, GitHub, PEM_BEGIN, PEM_END, TokenScope};

/// A key generated for this run, as a PKCS#1 PEM (the form GitHub issues),
/// and its public half for checking signatures.
#[cfg(test)]
fn app_key() -> (String, DecodingKey) {
    let pair = KeyPair::generate(KeySize::Rsa2048).expect("key");
    let pkcs8 = pair.as_der().expect("der");
    let pkcs1 = pkcs1_from_pkcs8(pkcs8.as_ref());
    let body = STANDARD.encode(pkcs1);
    let lines: Vec<&str> = body
        .as_bytes()
        .chunks(64)
        .map(|c| std::str::from_utf8(c).expect("ascii"))
        .collect();
    let pem = format!("{PEM_BEGIN}\n{}\n{PEM_END}\n", lines.join("\n"));
    let public = pair.public_key();
    let decoding = DecodingKey::from_rsa_raw_components(
        public.modulus().big_endian_without_leading_zero(),
        public.exponent().big_endian_without_leading_zero(),
    );
    (pem, decoding)
}

/// The RSAPrivateKey inside a PKCS#8 PrivateKeyInfo: SEQUENCE { INTEGER,
/// SEQUENCE { OID, NULL }, OCTET STRING { RSAPrivateKey } }.
#[cfg(test)]
fn pkcs1_from_pkcs8(der: &[u8]) -> Vec<u8> {
    fn header(d: &[u8]) -> (u8, usize, usize) {
        let tag = d[0];
        let first = d[1];
        if first < 0x80 {
            (tag, 2, usize::from(first))
        } else {
            let n = usize::from(first & 0x7f);
            let len = d[2..2 + n]
                .iter()
                .fold(0usize, |acc, b| (acc << 8) | usize::from(*b));
            (tag, 2 + n, len)
        }
    }
    let (_, h, _) = header(der); // outer SEQUENCE
    let mut rest = &der[h..];
    for _ in 0..2 {
        let (_, h, len) = header(rest); // version INTEGER, then the algorithm SEQUENCE
        rest = &rest[h + len..];
    }
    let (tag, h, len) = header(rest);
    assert_eq!(tag, 0x04, "OCTET STRING");
    rest[h..h + len].to_vec()
}

#[cfg(test)]
fn credentials(pem: &str) -> AppCredentials {
    AppCredentials::from_secret(
        &json!({ "app_id": 42, "installation_id": 7, "private_key": pem }).to_string(),
    )
    .expect("credentials")
}

#[test]
fn the_app_jwt_is_signed_with_the_key_and_short_lived() {
    let (pem, public) = app_key();
    let creds = credentials(&pem);
    assert!(!format!("{creds:?}").contains("PRIVATE"));
    let now = SystemTime::now();
    let jwt = creds.app_jwt(now).expect("jwt");
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_required_spec_claims(&["exp", "iat", "iss"]);
    validation.validate_aud = false;
    let claims = jsonwebtoken::decode::<Value>(&jwt, &public, &validation)
        .expect("valid")
        .claims;
    let secs = now.duration_since(UNIX_EPOCH).expect("clock").as_secs();
    assert_eq!(claims["iss"], "42");
    assert_eq!(claims["iat"], secs - 60);
    assert_eq!(claims["exp"], secs + 540);
    let other = app_key().1;
    assert!(
        jsonwebtoken::decode::<Value>(&jwt, &other, &validation).is_err(),
        "another key"
    );
}

#[test]
fn malformed_keys_are_refused_without_echoing_them() {
    for key in [
        "",
        &format!("{PEM_BEGIN}\nbm90IGEga2V5\n{PEM_END}"),
        &format!(
            "{}\nAAAA\n{}",
            PEM_BEGIN.replace("RSA ", ""),
            PEM_END.replace("RSA ", "")
        ),
    ] {
        let err = AppCredentials::from_secret(
            &json!({ "app_id": 1, "installation_id": 2, "private_key": key }).to_string(),
        )
        .expect_err("refused");
        assert!(!err.to_string().contains("bm90"));
    }
}

#[cfg(test)]
#[derive(Default)]
struct Fake {
    calls: Mutex<Vec<(String, String, Value)>>,
    repos: Mutex<Vec<String>>,
    rulesets: Mutex<Vec<String>>,
    tokens: Mutex<Vec<Value>>,
}

#[cfg(test)]
async fn handle(fake: web::Data<Fake>, req: HttpRequest, body: web::Bytes) -> HttpResponse {
    let path = req.path().to_owned();
    let method = req.method().to_string();
    let json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let auth = req
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    fake.calls
        .lock()
        .expect("lock")
        .push((method.clone(), path.clone(), json.clone()));
    assert_eq!(
        req.headers()
            .get("x-github-api-version")
            .and_then(|v| v.to_str().ok()),
        Some("2022-11-28")
    );
    match (method.as_str(), path.as_str()) {
        ("POST", "/app/installations/7/access_tokens") => {
            assert!(auth.starts_with("Bearer ey"), "the App JWT");
            let mut tokens = fake.tokens.lock().expect("lock");
            tokens.push(json);
            HttpResponse::Created().json(json!({ "token": format!("ghs_{}", tokens.len()) }))
        }
        ("POST", "/orgs/apps-org/repos") => {
            assert!(auth.starts_with("Bearer ghs_"));
            let name = json["name"].as_str().unwrap_or_default().to_owned();
            let mut repos = fake.repos.lock().expect("lock");
            if repos.contains(&name) {
                return HttpResponse::UnprocessableEntity()
                    .json(json!({ "message": "name already exists" }));
            }
            repos.push(name);
            HttpResponse::Created().json(json!({}))
        }
        ("GET", "/repos/apps-org/shop/git/ref/heads/main") => {
            HttpResponse::Ok().json(json!({ "object": { "sha": "c0" } }))
        }
        ("POST", "/repos/apps-org/shop/git/blobs") => HttpResponse::Created()
            .json(json!({ "sha": format!("b{}", fake.calls.lock().expect("lock").len()) })),
        ("POST", "/repos/apps-org/shop/git/trees") => {
            HttpResponse::Created().json(json!({ "sha": "t1" }))
        }
        ("POST", "/repos/apps-org/shop/git/commits") => {
            HttpResponse::Created().json(json!({ "sha": "c1" }))
        }
        ("PATCH", "/repos/apps-org/shop/git/refs/heads/main") => HttpResponse::Ok().json(json!({})),
        ("GET", "/repos/apps-org/shop/rulesets") => {
            let names: Vec<Value> = fake
                .rulesets
                .lock()
                .expect("lock")
                .iter()
                .map(|n| json!({ "name": n }))
                .collect();
            HttpResponse::Ok().json(names)
        }
        ("POST", "/repos/apps-org/shop/rulesets") => {
            fake.rulesets
                .lock()
                .expect("lock")
                .push(json["name"].as_str().unwrap_or_default().to_owned());
            HttpResponse::Created().json(json!({}))
        }
        ("DELETE", "/repos/apps-org/shop") => HttpResponse::NoContent().finish(),
        ("POST", "/repos/apps-org/shop/git/refs") => {
            if json["ref"] == "refs/heads/work/ses_01jq0000000000000000000009" {
                HttpResponse::UnprocessableEntity()
                    .json(json!({ "message": "Reference already exists" }))
            } else {
                HttpResponse::Created().json(json!({}))
            }
        }
        ("PUT", "/repos/apps-org/shop/topics") => {
            HttpResponse::Ok().json(json!({ "names": json["names"] }))
        }
        ("GET", "/orgs/apps-org/repos") => {
            let page = req.query_string().contains("page=1");
            if page {
                HttpResponse::Ok().json(json!([
                    { "name": "e2e-butik-1a2b3c4d", "topics": ["shipsure-staging"] },
                    { "name": "kundapp-1a2b3c4d", "topics": ["shipsure-dev"] },
                    { "name": "untagged" }
                ]))
            } else {
                HttpResponse::Ok().json(json!([]))
            }
        }
        _ => HttpResponse::NotFound().json(json!({ "message": "Not Found" })),
    }
}

#[cfg(test)]
fn start(fake: web::Data<Fake>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let server = HttpServer::new(move || {
        App::new()
            .app_data(fake.clone())
            .default_service(web::to(handle))
    })
    .listen(listener)
    .expect("listen")
    .workers(1)
    .run();
    actix_web::rt::spawn(server);
    format!("http://127.0.0.1:{port}")
}

#[actix_web::test]
async fn creates_fills_and_protects_a_repository_with_least_privilege_tokens() {
    let fake = web::Data::new(Fake::default());
    let base = start(fake.clone());
    let (pem, _) = app_key();
    let gh = GitHub::with_api(&base, "apps-org", credentials(&pem), false).expect("client");
    assert!(!format!("{gh:?}").contains("PRIVATE"));

    gh.create_repository("shop", "A test shop")
        .await
        .expect("create");
    gh.create_repository("shop", "A test shop")
        .await
        .expect("a retry reuses it");
    let files = vec![
        File {
            path: "platform.yaml".to_owned(),
            bytes: b"version: 1\n".to_vec(),
        },
        File {
            path: "backend/src/main.rs".to_owned(),
            bytes: b"fn main() {}\n".to_vec(),
        },
    ];
    assert_eq!(
        gh.commit_files("shop", &files, "First version")
            .await
            .expect("commit"),
        "c1"
    );
    gh.protect("shop").await.expect("protect");
    gh.protect("shop")
        .await
        .expect("protecting again changes nothing");
    gh.delete_repository("shop").await.expect("delete");

    let tokens = fake.tokens.lock().expect("lock").clone();
    assert_eq!(
        tokens[0],
        serde_json::to_value(TokenScope::create_repositories()).expect("scope")
    );
    assert!(
        tokens[2..]
            .iter()
            .all(|t| t == &serde_json::to_value(TokenScope::setup("shop")).expect("scope")),
        "{tokens:?}"
    );

    let calls = fake.calls.lock().expect("lock").clone();
    let create = calls
        .iter()
        .find(|c| c.1 == "/orgs/apps-org/repos")
        .expect("create call");
    assert_eq!(
        create.2["private"], false,
        "public while the organisation is on the free plan (decision 0040)"
    );
    assert_eq!(create.2["auto_init"], true);
    let blobs: Vec<&Value> = calls
        .iter()
        .filter(|c| c.1.ends_with("/git/blobs"))
        .map(|c| &c.2)
        .collect();
    assert_eq!(blobs[0]["content"], STANDARD.encode(b"version: 1\n"));
    assert_eq!(blobs[0]["encoding"], "base64");
    let tree = calls
        .iter()
        .find(|c| c.1.ends_with("/git/trees"))
        .expect("tree");
    let paths: Vec<&str> = tree.2["tree"]
        .as_array()
        .expect("tree")
        .iter()
        .filter_map(|e| e["path"].as_str())
        .collect();
    assert_eq!(paths, ["platform.yaml", "backend/src/main.rs"]);
    let commit = calls
        .iter()
        .find(|c| c.1.ends_with("/git/commits"))
        .expect("commit");
    assert_eq!(commit.2["parents"], json!(["c0"]));
    let update = calls.iter().find(|c| c.0 == "PATCH").expect("update");
    assert_eq!(update.2, json!({ "sha": "c1", "force": false }));
    assert_eq!(
        *fake.rulesets.lock().expect("lock"),
        ["platform: main", "platform: work branches"],
        "each ruleset once"
    );
}

#[actix_web::test]
async fn bad_names_paths_and_unreachable_github_are_errors() {
    let fake = web::Data::new(Fake::default());
    let base = start(fake.clone());
    let (pem, _) = app_key();
    let gh = GitHub::with_api(&base, "apps-org", credentials(&pem), false).expect("client");
    assert!(gh.create_repository("../etc", "x").await.is_err());
    assert!(
        gh.commit_files(
            "shop",
            &[File {
                path: ".git/config".to_owned(),
                bytes: vec![]
            }],
            "x"
        )
        .await
        .is_err()
    );
    assert!(gh.commit_files("shop", &[], "x").await.is_err());
    assert!(
        fake.calls.lock().expect("lock").is_empty(),
        "nothing was sent"
    );
    // A repository the fake does not know: GitHub's 404 becomes an error.
    assert!(gh.protect("other").await.is_err());

    let dead = GitHub::with_api("http://127.0.0.1:1", "apps-org", credentials(&pem), false)
        .expect("client");
    let started = std::time::Instant::now();
    assert!(dead.create_repository("shop", "x").await.is_err());
    assert!(started.elapsed() < Duration::from_secs(15));
    let _ = Arc::new(());
}

/// Work branches, topics and the listing used by the clean-up (M1.6).
#[actix_web::test]
async fn work_branches_topics_and_listing() {
    let fake = web::Data::new(Fake::default());
    let base = start(fake.clone());
    let (pem, _) = app_key();
    let gh = GitHub::with_api(&base, "apps-org", credentials(&pem), false).expect("client");
    gh.create_branch("shop", "work/ses_01jq0000000000000000000001")
        .await
        .expect("new branch");
    gh.create_branch("shop", "work/ses_01jq0000000000000000000009")
        .await
        .expect("existing branch is fine");
    for bad in [
        "main",
        "work/other",
        "work/ses_x",
        "work/ses_01jq0000000000000000000001/../main",
    ] {
        assert!(gh.create_branch("shop", bad).await.is_err(), "{bad}");
    }
    gh.set_topics("shop", &["shipsure-staging".to_owned()])
        .await
        .expect("topics");
    assert!(
        gh.set_topics("shop", &["Not Valid".to_owned()])
            .await
            .is_err()
    );
    let calls = fake.calls.lock().expect("lock").clone();
    let refs: Vec<&Value> = calls
        .iter()
        .filter(|(m, p, _)| m == "POST" && p.ends_with("/git/refs"))
        .map(|(_, _, b)| b)
        .collect();
    assert_eq!(
        refs[0],
        &json!({ "ref": "refs/heads/work/ses_01jq0000000000000000000001", "sha": "c0" })
    );
    assert_eq!(
        gh.repositories_with_topic("shipsure-staging")
            .await
            .expect("list"),
        vec!["e2e-butik-1a2b3c4d".to_owned()]
    );
}
