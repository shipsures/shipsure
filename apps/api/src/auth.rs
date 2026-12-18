//! Validation of Cognito access tokens (docs/BRIEF.md §5 Authentication):
//! signature (RS256, key from the user pool's JWKS), issuer, expiry, token
//! use (`access`) and audience (`client_id` claim; Cognito access tokens carry
//! the app client id there instead of `aud`). Tokens never reach browser
//! JavaScript: the web server holds them and calls the API on the user's
//! behalf.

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
        Ok(Self {
            issuer: issuer.to_owned(),
            client_id: client_id.to_owned(),
            keys: RwLock::new(HashMap::new()),
            source: KeySource::Remote {
                url: format!("{}/.well-known/jwks.json", issuer.trim_end_matches('/')),
                http,
                last_refresh: RwLock::new(None),
            },
        })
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

    /// Validate an access token.
    ///
    /// # Errors
    /// An [`AuthError`] describing the first failed check.
    pub async fn validate(&self, token: &str) -> Result<Caller, AuthError> {
        let header = decode_header(token).map_err(|_| AuthError::Malformed)?;
        if header.alg != Algorithm::RS256 {
            return Err(AuthError::Malformed);
        }
        let kid = header.kid.ok_or(AuthError::Malformed)?;
        let key = match self.key(&kid) {
            Some(k) => k,
            None => {
                self.refresh().await;
                self.key(&kid).ok_or(AuthError::UnknownKey)?
            }
        };

        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_issuer(&[&self.issuer]);
        validation.set_required_spec_claims(&["exp", "iss", "sub"]);
        validation.validate_exp = true;
        validation.validate_nbf = true;
        // Cognito access tokens have no `aud`; the audience is `client_id`.
        validation.validate_aud = false;
        validation.leeway = LEEWAY_SECS;

        let data = decode::<Claims>(token, &key, &validation).map_err(|_| AuthError::Invalid)?;
        if data.claims.token_use != "access" || data.claims.client_id != self.client_id {
            return Err(AuthError::WrongAudience);
        }
        Ok(Caller {
            subject: data.claims.sub,
        })
    }
}
