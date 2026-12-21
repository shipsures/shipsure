//! Validation of Cognito tokens (docs/BRIEF.md §5 Authentication): signature
//! (RS256, key from the user pool's JWKS), issuer, expiry, token use and
//! audience. Access tokens carry the app client id in `client_id` (Cognito
//! puts no `aud` in them); ID tokens carry it in `aud` and must also carry
//! the sign-in's nonce. Tokens never reach browser JavaScript: the browser
//! holds only a session cookie (decision 0027).

use std::{
    collections::HashMap,
    sync::RwLock,
    time::{Duration, Instant},
};

use jsonwebtoken::{
    Algorithm, DecodingKey, Validation, decode, decode_header,
    jwk::{Jwk, JwkSet},
};
use serde::Deserialize;

/// How long a JWKS refresh may take.
const JWKS_TIMEOUT: Duration = Duration::from_secs(3);
/// Minimum time between JWKS refreshes triggered by unknown key ids.
const MIN_REFRESH_INTERVAL: Duration = Duration::from_secs(300);
/// Allowed clock skew.
const LEEWAY_SECS: u64 = 30;

/// An authenticated caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    /// Stable user id (`sub`).
    pub subject: String,
}

/// Why a token was rejected. Logged at debug level only; callers see a plain
/// 401 problem.
#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    /// Not a well-formed RS256 token with a key id.
    #[error("malformed token")]
    Malformed,
    /// No key with this id, even after refreshing the JWKS.
    #[error("unknown signing key")]
    UnknownKey,
    /// Signature, issuer, expiry or required claims failed.
    #[error("invalid token")]
    Invalid,
    /// Not an access token for this app client.
    #[error("wrong token use or audience")]
    WrongAudience,
}

#[derive(Debug, Deserialize)]
struct Claims {
    sub: String,
    token_use: String,
    client_id: String,
}

#[derive(Debug, Deserialize)]
struct IdClaims {
    sub: String,
    token_use: String,
    nonce: String,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    email_verified: Option<bool>,
}

/// Who signed in, from a validated ID token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedIn {
    /// Stable user id (`sub`).
    pub subject: String,
    /// The email address, only when the identity provider says it is
    /// verified. Invitations are matched against it.
    pub verified_email: Option<String>,
}

enum KeySource {
    /// Keys given up front (tests, or a pinned JWKS).
    Static,
    /// Keys fetched from the user pool's JWKS URL and refreshed on unknown
    /// key ids.
    Remote {
        url: String,
        http: reqwest::Client,
        last_refresh: RwLock<Option<Instant>>,
    },
}

/// Validates access tokens for one user pool and app client.
pub struct TokenValidator {
    issuer: String,
    client_id: String,
    keys: RwLock<HashMap<String, DecodingKey>>,
    source: KeySource,
}

impl std::fmt::Debug for TokenValidator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenValidator")
            .field("issuer", &self.issuer)
            .finish_non_exhaustive()
    }
}

fn keys_from(set: &JwkSet) -> HashMap<String, DecodingKey> {
    set.keys
        .iter()
        .filter_map(|jwk: &Jwk| {
            let kid = jwk.common.key_id.clone()?;
            DecodingKey::from_jwk(jwk).ok().map(|k| (kid, k))
        })
        .collect()
}

impl TokenValidator {
    /// A validator with a fixed key set.
    #[must_use]
    pub fn with_keys(issuer: &str, client_id: &str, jwks: &JwkSet) -> Self {
        Self {
            issuer: issuer.to_owned(),
            client_id: client_id.to_owned(),
            keys: RwLock::new(keys_from(jwks)),
            source: KeySource::Static,
        }
    }

    /// A validator that fetches `<issuer>/.well-known/jwks.json` on first use
    /// and again (at most every five minutes) when it sees an unknown key id.
    ///
    /// # Errors
    /// If the HTTP client cannot be built.
    pub fn remote(issuer: &str, client_id: &str) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .timeout(JWKS_TIMEOUT)
            .https_only(true)
            .build()?;
        Ok(Self::fetching(issuer, client_id, issuer, http))
    }

    /// A validator that fetches keys from `<key_base>/.well-known/jwks.json`
    /// with `http`. Production passes the issuer and an HTTPS-only client.
    fn fetching(issuer: &str, client_id: &str, key_base: &str, http: reqwest::Client) -> Self {
        Self {
            issuer: issuer.to_owned(),
            client_id: client_id.to_owned(),
            keys: RwLock::new(HashMap::new()),
            source: KeySource::Remote {
                url: format!("{}/.well-known/jwks.json", key_base.trim_end_matches('/')),
                http,
                last_refresh: RwLock::new(None),
            },
        }
    }

    fn key(&self, kid: &str) -> Option<DecodingKey> {
        self.keys.read().ok()?.get(kid).cloned()
    }

    async fn refresh(&self) {
        let KeySource::Remote {
            url,
            http,
            last_refresh,
        } = &self.source
        else {
            return;
        };
        let due = last_refresh
            .read()
            .map(|t| t.is_none_or(|t| t.elapsed() >= MIN_REFRESH_INTERVAL))
            .unwrap_or(false);
        if !due {
            return;
        }
        if let Ok(mut t) = last_refresh.write() {
            *t = Some(Instant::now());
        }
        let fetched = async {
            http.get(url)
                .send()
                .await?
                .error_for_status()?
                .json::<JwkSet>()
                .await
        }
        .await;
        match fetched {
            Ok(set) => {
                if let Ok(mut keys) = self.keys.write() {
                    *keys = keys_from(&set);
                }
                tracing::info!("signing keys refreshed");
            }
            Err(error) => tracing::warn!(%error, "signing key refresh failed"),
        }
    }

    /// The verification key for `token`'s key id, refreshing the JWKS once
    /// if the id is unknown. Only RS256 is accepted.
    async fn key_for(&self, token: &str) -> Result<DecodingKey, AuthError> {
        let header = decode_header(token).map_err(|_| AuthError::Malformed)?;
        if header.alg != Algorithm::RS256 {
            return Err(AuthError::Malformed);
        }
        let kid = header.kid.ok_or(AuthError::Malformed)?;
        if let Some(k) = self.key(&kid) {
            return Ok(k);
        }
        self.refresh().await;
        self.key(&kid).ok_or(AuthError::UnknownKey)
    }

    fn base_validation(&self) -> Validation {
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_issuer(&[&self.issuer]);
        validation.set_required_spec_claims(&["exp", "iss", "sub"]);
        validation.validate_exp = true;
        validation.validate_nbf = true;
        validation.validate_aud = false;
        validation.leeway = LEEWAY_SECS;
        validation
    }

    /// Validate an access token.
    ///
    /// # Errors
    /// An [`AuthError`] describing the first failed check.
    pub async fn validate(&self, token: &str) -> Result<Caller, AuthError> {
        let key = self.key_for(token).await?;
        // Cognito access tokens have no `aud`; the audience is `client_id`.
        let validation = self.base_validation();
        let data = decode::<Claims>(token, &key, &validation).map_err(|_| AuthError::Invalid)?;
        if data.claims.token_use != "access" || data.claims.client_id != self.client_id {
            return Err(AuthError::WrongAudience);
        }
        Ok(Caller {
            subject: data.claims.sub,
        })
    }

    /// Validate an ID token from a sign-in: as for access tokens, plus
    /// `aud` must be this app client, `token_use` must be `id`, and `nonce`
    /// must equal the nonce sent when the sign-in started.
    ///
    /// # Errors
    /// An [`AuthError`] describing the first failed check.
    pub async fn validate_id_token(&self, token: &str, nonce: &str) -> Result<SignedIn, AuthError> {
        let key = self.key_for(token).await?;
        let mut validation = self.base_validation();
        validation.set_audience(&[&self.client_id]);
        validation.set_required_spec_claims(&["exp", "iss", "sub", "aud"]);
        validation.validate_aud = true;
        let data = decode::<IdClaims>(token, &key, &validation).map_err(|_| AuthError::Invalid)?;
        if data.claims.token_use != "id" {
            return Err(AuthError::WrongAudience);
        }
        if !constant_time_eq(data.claims.nonce.as_bytes(), nonce.as_bytes()) {
            return Err(AuthError::Invalid);
        }
        let verified_email = match (data.claims.email, data.claims.email_verified) {
            (Some(email), Some(true)) => Some(email),
            _ => None,
        };
        Ok(SignedIn {
            subject: data.claims.sub,
            verified_email,
        })
    }
}

/// The user pool id from a Cognito issuer URL
/// (`https://cognito-idp.<region>.amazonaws.com/<pool id>`).
#[must_use]
pub fn user_pool_id(issuer: &str) -> Option<&str> {
    let rest = issuer.strip_prefix("https://cognito-idp.")?;
    let (_, id) = rest.split_once(".amazonaws.com/")?;
    let (region, suffix) = id.split_once('_')?;
    let ok = !region.is_empty()
        && !suffix.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    ok.then_some(id)
}

/// Compare secrets without leaking where they differ through timing.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    aws_lc_rs::constant_time::verify_slices_are_equal(a, b).is_ok()
}

#[cfg(test)]
mod pool_id_tests {
    use super::user_pool_id;

    #[test]
    fn takes_the_pool_id_from_the_issuer() {
        assert_eq!(
            user_pool_id("https://cognito-idp.eu-north-1.amazonaws.com/eu-north-1_AbC123"),
            Some("eu-north-1_AbC123")
        );
        for bad in [
            "http://cognito-idp.eu-north-1.amazonaws.com/eu-north-1_A",
            "https://cognito-idp.eu-north-1.amazonaws.com/",
            "https://cognito-idp.eu-north-1.amazonaws.com/nounderscore",
            "https://cognito-idp.eu-north-1.amazonaws.com/eu-north-1_A/x",
            "https://example.com/eu-north-1_A",
        ] {
            assert_eq!(user_pool_id(bad), None, "{bad}");
        }
    }
}

#[cfg(test)]
mod tests {
    //! Key fetching: the code that decides which keys may sign tokens.
    use super::*;
    use aws_lc_rs::{
        rand::SystemRandom,
        rsa::{KeyPair, KeySize},
        signature::{KeyPair as _, RSA_PKCS1_SHA256},
    };
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use serde_json::{Value, json};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const ISSUER: &str = "https://cognito-idp.eu-north-1.amazonaws.com/eu-north-1_UNIT";
    const CLIENT: &str = "unit-client";

    fn b64(bytes: &[u8]) -> String {
        URL_SAFE_NO_PAD.encode(bytes)
    }

    fn jwks(key: &KeyPair, kid: &str) -> Value {
        let public = key.public_key();
        json!({ "keys": [{
            "kty": "RSA", "alg": "RS256", "use": "sig", "kid": kid,
            "n": b64(public.modulus().big_endian_without_leading_zero()),
            "e": b64(public.exponent().big_endian_without_leading_zero()),
        }]})
    }

    fn sign(key: &KeyPair, header: &Value, claims: &Value) -> String {
        let input = format!(
            "{}.{}",
            b64(header.to_string().as_bytes()),
            b64(claims.to_string().as_bytes())
        );
        let mut sig = vec![0; key.public_modulus_len()];
        key.sign(
            &RSA_PKCS1_SHA256,
            &SystemRandom::new(),
            input.as_bytes(),
            &mut sig,
        )
        .expect("sign");
        format!("{input}.{}", b64(&sig))
    }

    fn access_token(key: &KeyPair, kid: &str) -> String {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_secs();
        sign(
            key,
            &json!({ "alg": "RS256", "kid": kid, "typ": "JWT" }),
            &json!({ "sub": "user-1", "iss": ISSUER, "exp": now + 300, "iat": now,
                     "token_use": "access", "client_id": CLIENT }),
        )
    }

    /// A key server answering every request with `status` and `body`,
    /// counting the requests.
    fn key_server(status: u16, body: String) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let base = format!("http://{}", listener.local_addr().expect("addr"));
        let hits = Arc::new(AtomicUsize::new(0));
        let count = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf);
                count.fetch_add(1, Ordering::SeqCst);
                let reply = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        (base, hits)
    }

    fn fetching_from(base: &str) -> TokenValidator {
        // Plain HTTP only in these tests; production builds an HTTPS-only client.
        let http = reqwest::Client::builder()
            .timeout(JWKS_TIMEOUT)
            .build()
            .expect("client");
        TokenValidator::fetching(ISSUER, CLIENT, base, http)
    }

    #[tokio::test]
    async fn unknown_key_fetches_the_key_set_once_then_validates() {
        let key = KeyPair::generate(KeySize::Rsa2048).expect("key");
        let (base, hits) = key_server(200, jwks(&key, "k1").to_string());
        let validator = fetching_from(&base);

        let caller = validator
            .validate(&access_token(&key, "k1"))
            .await
            .expect("valid");
        assert_eq!(caller.subject, "user-1");
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // A known key needs no further fetch.
        validator
            .validate(&access_token(&key, "k1"))
            .await
            .expect("valid again");
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn unknown_keys_cannot_force_repeated_fetches() {
        let key = KeyPair::generate(KeySize::Rsa2048).expect("key");
        let (base, hits) = key_server(200, jwks(&key, "k1").to_string());
        let validator = fetching_from(&base);

        for kid in ["other-1", "other-2", "other-3"] {
            let result = validator.validate(&access_token(&key, kid)).await;
            assert!(matches!(result, Err(AuthError::UnknownKey)));
        }
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "at most one fetch per five minutes"
        );
    }

    #[tokio::test]
    async fn a_failed_fetch_refuses_the_token() {
        let key = KeyPair::generate(KeySize::Rsa2048).expect("key");
        let (base, hits) = key_server(500, "{}".to_owned());
        let validator = fetching_from(&base);
        let result = validator.validate(&access_token(&key, "k1")).await;
        assert!(matches!(result, Err(AuthError::UnknownKey)));
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn only_rs256_tokens_with_a_key_id_are_considered() {
        let key = KeyPair::generate(KeySize::Rsa2048).expect("key");
        let (base, hits) = key_server(200, jwks(&key, "k1").to_string());
        let validator = fetching_from(&base);
        let claims = json!({ "sub": "x" });
        let hs256 = sign(&key, &json!({ "alg": "HS256", "kid": "k1" }), &claims);
        let no_kid = sign(&key, &json!({ "alg": "RS256" }), &claims);
        for token in [hs256.as_str(), no_kid.as_str(), "not-a-token"] {
            assert!(matches!(
                validator.validate(token).await,
                Err(AuthError::Malformed)
            ));
        }
        assert_eq!(
            hits.load(Ordering::SeqCst),
            0,
            "malformed tokens never trigger a fetch"
        );
    }

    #[test]
    fn the_production_validator_fetches_over_https_from_the_issuer() {
        let validator = TokenValidator::remote(&format!("{ISSUER}/"), CLIENT).expect("validator");
        let KeySource::Remote { url, .. } = &validator.source else {
            panic!("remote validator fetches keys");
        };
        assert_eq!(url, &format!("{ISSUER}/.well-known/jwks.json"));
        let debug = format!("{validator:?}");
        assert!(debug.contains(ISSUER));
        assert!(!debug.contains("keys"), "debug output never shows keys");
    }
}
