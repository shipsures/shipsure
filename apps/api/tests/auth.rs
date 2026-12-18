//! Access-token checks for `/v1/me` (docs/BRIEF.md §5: signature, issuer,
//! audience, expiry and token use on every request). Tokens are signed with
//! a key generated for each run; no private key is ever committed.

use actix_web::{http::StatusCode, test as atest};
use serde_json::json;
use shipsure_api::app;

#[cfg(test)]
mod common;
use common::*;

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
