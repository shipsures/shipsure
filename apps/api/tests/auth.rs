//! Access-token checks for `/v1/me` (docs/BRIEF.md §5: signature, issuer,
//! audience, expiry and token use on every request). Tokens are signed with
//! a key generated for each run; no private key is ever committed.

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
use jsonwebtoken::jwk::JwkSet;
use serde_json::{Value, json};
use shipsure_api::{AppState, app, auth::TokenValidator};
use shipsure_db::{PoolConfig, lazy_pool};

#[cfg(test)]
mod support {
    use super::*;

    pub const ISSUER: &str = "https://cognito-idp.eu-north-1.amazonaws.com/eu-north-1_TEST";
    pub const CLIENT: &str = "test-client";
    pub const KID: &str = "test-key";

    pub fn b64(bytes: &[u8]) -> String {
        const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let n = chunk
                .iter()
                .enumerate()
                .fold(0u32, |acc, (i, b)| acc | (u32::from(*b) << (16 - 8 * i)));
            for i in 0..=chunk.len() {
                out.push(char::from(A[((n >> (18 - 6 * i)) & 63) as usize]));
            }
        }
        out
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

    pub fn state(jwks: &JwkSet) -> AppState {
        AppState {
            auth: Arc::new(TokenValidator::with_keys(ISSUER, CLIENT, jwks)),
            db: lazy_pool(&PoolConfig {
                url: "postgres://nobody:nothing@127.0.0.1:1/none".to_owned(),
                max_connections: 1,
                acquire_timeout: Duration::from_millis(300),
                require_tls: false,
            })
            .expect("pool"),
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
}

use support::*;

#[actix_web::test]
async fn valid_access_token_identifies_the_caller() {
    let issuer = Issuer::new();
    let (status, body) = get_me(
        state(&issuer.jwks(KID)),
        Some(&issuer.token(&access_claims())),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("\"subject\":\"user-123\""));
}

#[actix_web::test]
async fn missing_token_is_refused() {
    let issuer = Issuer::new();
    let (status, body) = get_me(state(&issuer.jwks(KID)), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(body.contains("\"status\":401"));
}

#[actix_web::test]
async fn invalid_tokens_are_refused() {
    let issuer = Issuer::new();
    let other = Issuer::new();
    let jwks = issuer.jwks(KID);
    let mut cases: Vec<(&str, String)> = Vec::new();

    let mut expired = access_claims();
    expired["exp"] = json!(now() - 3600);
    cases.push(("expired", issuer.token(&expired)));

    let mut wrong_issuer = access_claims();
    wrong_issuer["iss"] = json!("https://cognito-idp.eu-north-1.amazonaws.com/eu-north-1_OTHER");
    cases.push(("wrong issuer", issuer.token(&wrong_issuer)));

    let mut id_token = access_claims();
    id_token["token_use"] = json!("id");
    cases.push(("id token instead of access token", issuer.token(&id_token)));

    let mut wrong_client = access_claims();
    wrong_client["client_id"] = json!("another-client");
    cases.push(("wrong audience", issuer.token(&wrong_client)));

    let mut no_sub = access_claims();
    no_sub.as_object_mut().expect("object").remove("sub");
    cases.push(("missing sub", issuer.token(&no_sub)));

    cases.push(("signed by another key", other.token(&access_claims())));
    cases.push((
        "unknown key id",
        issuer.sign(
            &json!({ "alg": "RS256", "kid": "unknown", "typ": "JWT" }),
            &access_claims(),
        ),
    ));
    cases.push((
        "alg none",
        format!(
            "{}.{}.",
            b64(br#"{"alg":"none","kid":"test-key"}"#),
            b64(access_claims().to_string().as_bytes())
        ),
    ));
    cases.push((
        "alg HS256",
        format!(
            "{}.{}.{}",
            b64(br#"{"alg":"HS256","kid":"test-key"}"#),
            b64(access_claims().to_string().as_bytes()),
            b64(b"forged")
        ),
    ));
    cases.push(("garbage", "not-a-token".to_owned()));
    cases.push(("oversized", "a".repeat(9 * 1024)));

    for (name, token) in cases {
        let (status, _) = get_me(state(&jwks), Some(&token)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "case: {name}");
    }
}

#[actix_web::test]
async fn public_routes_ignore_invalid_tokens() {
    let issuer = Issuer::new();
    let srv = atest::init_service(app(state(&issuer.jwks(KID)))).await;
    let res = atest::call_service(
        &srv,
        atest::TestRequest::get()
            .uri("/healthz")
            .insert_header(("authorization", "Bearer junk"))
            .to_request(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
}
