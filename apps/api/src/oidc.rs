//! The Cognito side of sign-in (decision 0027): the authorization URL with
//! PKCE, the code-for-token exchange, and the sign-out URL. Plain OIDC over
//! HTTPS; no AWS SDK.

use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::Url;
use serde::Deserialize;

/// How long the token exchange may take.
pub const TOKEN_TIMEOUT: Duration = Duration::from_secs(5);

/// Sign-in settings for one environment.
#[derive(Clone)]
pub struct OidcConfig {
    /// Cognito domain base URL, for example
    /// `https://shipsure-dev.auth.eu-north-1.amazoncognito.com`.
    pub domain: Url,
    /// App client id.
    pub client_id: String,
    /// App client secret (from Secrets Manager); `None` for a public client.
    pub client_secret: Option<String>,
    /// The platform's public origin, for example `https://d1234.cloudfront.net`.
    /// Used for the callback URL, sign-out return and the CSRF origin check.
    pub public_origin: String,
}

impl std::fmt::Debug for OidcConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OidcConfig")
            .field("domain", &self.domain.as_str())
            .field("client_id", &self.client_id)
            .field("public_origin", &self.public_origin)
            .finish_non_exhaustive() // never the secret
    }
}

/// Why the token exchange failed. Details are logged, never returned.
#[derive(Debug, thiserror::Error)]
pub enum ExchangeError {
    /// Network failure, timeout or a non-success status.
    #[error("token endpoint request failed")]
    Http(#[from] reqwest::Error),
    /// The URL could not be built.
    #[error("invalid token endpoint")]
    Url(#[from] url::ParseError),
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    id_token: String,
}

/// Talks to the user pool's OAuth endpoints.
#[derive(Debug)]
pub struct OidcClient {
    config: OidcConfig,
    http: reqwest::Client,
}

/// `BASE64URL(SHA-256(verifier))`, the PKCE S256 challenge (RFC 7636).
#[must_use]
pub fn pkce_challenge(verifier: &str) -> String {
    let digest = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest.as_ref())
}

impl OidcClient {
    /// A client that only speaks HTTPS, with a timeout on every call.
    ///
    /// # Errors
    /// If the HTTP client cannot be built.
    pub fn new(config: OidcConfig) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .timeout(TOKEN_TIMEOUT)
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self { config, http })
    }

    /// A client with a caller-supplied HTTP client (tests use a local
    /// plain-HTTP token endpoint).
    #[must_use]
    pub fn with_http(config: OidcConfig, http: reqwest::Client) -> Self {
        Self { config, http }
    }

    /// The settings.
    #[must_use]
    pub fn config(&self) -> &OidcConfig {
        &self.config
    }

    /// Where Cognito sends the browser back after sign-in.
    #[must_use]
    pub fn redirect_uri(&self) -> String {
        format!("{}/v1/auth/callback", self.config.public_origin)
    }

    /// The authorization URL for a new sign-in.
    ///
    /// # Errors
    /// If the domain cannot be joined with the endpoint path.
    pub fn authorize_url(
        &self,
        state: &str,
        nonce: &str,
        code_verifier: &str,
    ) -> Result<Url, url::ParseError> {
        let mut url = self.config.domain.join("/oauth2/authorize")?;
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &self.config.client_id)
            .append_pair("redirect_uri", &self.redirect_uri())
            .append_pair("scope", "openid email")
            .append_pair("state", state)
            .append_pair("nonce", nonce)
            .append_pair("code_challenge", &pkce_challenge(code_verifier))
            .append_pair("code_challenge_method", "S256");
        Ok(url)
    }

    /// Where to send the browser to end the Cognito session after sign-out.
    ///
    /// # Errors
    /// If the domain cannot be joined with the endpoint path.
    pub fn logout_url(&self) -> Result<Url, url::ParseError> {
        let mut url = self.config.domain.join("/logout")?;
        url.query_pairs_mut()
            .append_pair("client_id", &self.config.client_id)
            .append_pair("logout_uri", &format!("{}/", self.config.public_origin));
        Ok(url)
    }

    /// Exchange an authorization code for the ID token.
    ///
    /// # Errors
    /// [`ExchangeError`] on network failure, timeout or a non-success answer.
    pub async fn exchange_code(
        &self,
        code: &str,
        code_verifier: &str,
    ) -> Result<String, ExchangeError> {
        let url = self.config.domain.join("/oauth2/token")?;
        let redirect_uri = self.redirect_uri();
        let form = [
            ("grant_type", "authorization_code"),
            ("client_id", self.config.client_id.as_str()),
            ("code", code),
            ("redirect_uri", redirect_uri.as_str()),
            ("code_verifier", code_verifier),
        ];
        let mut request = self.http.post(url).form(&form);
        if let Some(secret) = &self.config.client_secret {
            request = request.basic_auth(&self.config.client_id, Some(secret));
        }
        let response: TokenResponse = request.send().await?.error_for_status()?.json().await?;
        Ok(response.id_token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_matches_rfc_7636_example() {
        // RFC 7636 Appendix B.
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }
}
