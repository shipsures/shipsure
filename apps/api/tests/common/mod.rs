//! Shared test support: a token issuer with a key generated for each run
//! (no private key is ever committed), app state builders and a request
//! helper. Each test file uses only part of it.
#![allow(dead_code)]

use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use actix_web::{http::StatusCode, test as atest};
use aws_lc_rs::{
    rand::SystemRandom,
    rsa::{KeyPair, KeySize},
    signature::{KeyPair as _, RSA_PKCS1_SHA256},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use jsonwebtoken::jwk::JwkSet;
use serde_json::{Value, json};
use shipsure_api::{
    AppState, app,
    auth::TokenValidator,
    oidc::{OidcClient, OidcConfig},
};
use shipsure_db::{PgPool, PoolConfig, lazy_pool};

pub const ISSUER: &str = "https://cognito-idp.eu-north-1.amazonaws.com/eu-north-1_TEST";
pub const CLIENT: &str = "test-client";
pub const KID: &str = "test-key";
pub const ORIGIN: &str = "https://platform.test";

pub fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub struct Issuer {
    key: KeyPair,
}

impl Issuer {
    pub fn new() -> Self {
        Self {
            key: KeyPair::generate(KeySize::Rsa2048).expect("generate key"),
        }
    }

    pub fn jwks(&self, kid: &str) -> JwkSet {
        let public = self.key.public_key();
        serde_json::from_value(json!({ "keys": [{
            "kty": "RSA", "alg": "RS256", "use": "sig", "kid": kid,
            "n": b64(public.modulus().big_endian_without_leading_zero()),
            "e": b64(public.exponent().big_endian_without_leading_zero()),
        }]}))
        .expect("jwks")
    }

    pub fn sign(&self, header: &Value, claims: &Value) -> String {
        let signing_input = format!(
            "{}.{}",
            b64(header.to_string().as_bytes()),
            b64(claims.to_string().as_bytes())
        );
        let mut sig = vec![0; self.key.public_modulus_len()];
        self.key
            .sign(
                &RSA_PKCS1_SHA256,
                &SystemRandom::new(),
                signing_input.as_bytes(),
                &mut sig,
            )
            .expect("sign");
        format!("{signing_input}.{}", b64(&sig))
    }

    pub fn token(&self, claims: &Value) -> String {
        self.sign(&json!({ "alg": "RS256", "kid": KID, "typ": "JWT" }), claims)
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs()
}

pub fn access_claims() -> Value {
    json!({
        "sub": "user-123", "iss": ISSUER, "client_id": CLIENT, "token_use": "access",
        "exp": now() + 600, "iat": now(), "scope": "openid",
    })
}

pub fn id_claims(nonce: &str) -> Value {
    json!({
        "sub": "user-123", "iss": ISSUER, "aud": CLIENT, "token_use": "id",
        "nonce": nonce, "exp": now() + 600, "iat": now(), "auth_time": now(),
    })
}

/// A pool for a database that does not exist (connects lazily, fails fast).
pub fn unreachable_pool() -> PgPool {
    lazy_pool(&PoolConfig {
        connect: shipsure_db::Connect::Url("postgres://nobody:nothing@127.0.0.1:1/none".to_owned()),
        root_cert: None,
        max_connections: 1,
        acquire_timeout: Duration::from_millis(300),
        require_tls: false,
    })
    .expect("pool")
}

/// Sign-in settings pointing at `domain` (a local stand-in for Cognito).
pub fn oidc(domain: &str) -> Arc<OidcClient> {
    Arc::new(OidcClient::with_http(
        OidcConfig {
            domain: domain.parse().expect("domain"),
            client_id: CLIENT.to_owned(),
            client_secret: Some("test-secret".to_owned()),
            public_origin: ORIGIN.to_owned(),
        },
        reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .expect("http client"),
    ))
}

pub fn state(jwks: &JwkSet) -> AppState {
    AppState {
        limiter: std::sync::Arc::default(),
        github_webhook_secret: None,
        preview: None,
        sandbox_limit: 1,
        streams: std::sync::Arc::default(),
        directory: std::sync::Arc::new(
            shipsure_providers::directory::memory::MemoryDirectory::default(),
        ),
        auth: Arc::new(TokenValidator::with_keys(ISSUER, CLIENT, jwks)),
        db: unreachable_pool(),
        oidc: oidc("https://auth.platform.test"),
    }
}

pub async fn get_me(state: AppState, token: Option<&str>) -> (StatusCode, String) {
    let srv = atest::init_service(app(state)).await;
    let mut req = atest::TestRequest::get().uri("/v1/me");
    if let Some(t) = token {
        req = req.insert_header(("authorization", format!("Bearer {t}")));
    }
    let res = atest::call_service(&srv, req.to_request()).await;
    let status = res.status();
    (
        status,
        String::from_utf8(atest::read_body(res).await.to_vec()).expect("utf8"),
    )
}
