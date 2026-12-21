//! Preview tokens (decision 0041; TM-011, TM-049). The API signs a short
//! token that lets one user see one session's preview; the preview proxy
//! checks it. A token is
//!
//! ```text
//! v1.<kind>.<session id>.<user id>.<expiry, unix seconds>.<HMAC-SHA256, base64url>
//! ```
//!
//! `kind` is `enter` for the link the builder opens (five minutes) or
//! `cookie` for the preview cookie the proxy sets (one hour). The MAC covers
//! every other field, so a token for one session, user or kind is useless
//! for any other, and an altered expiry fails.

use aws_lc_rs::{constant_time, hmac};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};

/// How long an entry link is valid.
pub const ENTER_TTL_SECS: u64 = 300;
/// How long the preview cookie is valid.
pub const COOKIE_TTL_SECS: u64 = 3600;
/// The preview cookie's name (host-only, Secure, HttpOnly).
pub const COOKIE_NAME: &str = "__Host-shipsure-preview";
/// The shortest acceptable signing key.
pub const MIN_KEY_LEN: usize = 32;

/// What a token is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The link from the builder to the preview.
    Enter,
    /// The preview cookie.
    Cookie,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Enter => "enter",
            Self::Cookie => "cookie",
        }
    }

    /// The lifetime of a token of this kind.
    #[must_use]
    pub fn ttl(self) -> u64 {
        match self {
            Self::Enter => ENTER_TTL_SECS,
            Self::Cookie => COOKIE_TTL_SECS,
        }
    }
}

/// What a valid token grants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    /// The session whose preview may be seen.
    pub session: String,
    /// The user it was issued to.
    pub user: String,
    /// Expiry, unix seconds.
    pub expires: u64,
}

/// Why a token was refused. Deliberately coarse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TokenError {
    /// Not a token of the expected shape or kind.
    #[error("malformed token")]
    Malformed,
    /// The signature does not match.
    #[error("bad signature")]
    Signature,
    /// Past its expiry.
    #[error("expired")]
    Expired,
    /// The signing key is too short.
    #[error("signing key too short")]
    WeakKey,
}

/// Signs and checks preview tokens with one key.
pub struct PreviewKeys {
    key: hmac::Key,
}

impl std::fmt::Debug for PreviewKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PreviewKeys(<redacted>)")
    }
}

fn id_ok(id: &str, prefix: &str) -> bool {
    id.len() == prefix.len() + 26
        && id.starts_with(prefix)
        && id[prefix.len()..]
            .bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
}

impl PreviewKeys {
    /// Keys from the shared secret (at least [`MIN_KEY_LEN`] bytes).
    ///
    /// # Errors
    /// [`TokenError::WeakKey`] if the secret is too short.
    pub fn new(secret: &[u8]) -> Result<Self, TokenError> {
        if secret.len() < MIN_KEY_LEN {
            return Err(TokenError::WeakKey);
        }
        Ok(Self {
            key: hmac::Key::new(hmac::HMAC_SHA256, secret),
        })
    }

    fn message(kind: Kind, session: &str, user: &str, expires: u64) -> String {
        format!("v1.{}.{session}.{user}.{expires}", kind.as_str())
    }

    /// A token of `kind` for `session` and `user`, valid from `now` for the
    /// kind's lifetime. `session` and `user` must be well-formed ids.
    ///
    /// # Errors
    /// [`TokenError::Malformed`] if an id is not well-formed.
    pub fn issue(
        &self,
        kind: Kind,
        session: &str,
        user: &str,
        now: u64,
    ) -> Result<String, TokenError> {
        if !id_ok(session, "ses_") || !id_ok(user, "usr_") {
            return Err(TokenError::Malformed);
        }
        let message = Self::message(kind, session, user, now.saturating_add(kind.ttl()));
        let tag = hmac::sign(&self.key, message.as_bytes());
        Ok(format!(
            "{message}.{}",
            URL_SAFE_NO_PAD.encode(tag.as_ref())
        ))
    }

    /// Check a token of `kind` at time `now`.
    ///
    /// # Errors
    /// [`TokenError`] if it is malformed, of another kind, altered or expired.
    pub fn verify(&self, kind: Kind, token: &str, now: u64) -> Result<Grant, TokenError> {
        if token.len() > 256 {
            return Err(TokenError::Malformed);
        }
        let parts: Vec<&str> = token.split('.').collect();
        let [version, k, session, user, expires, mac] = parts[..] else {
            return Err(TokenError::Malformed);
        };
        if version != "v1" || k != kind.as_str() || !id_ok(session, "ses_") || !id_ok(user, "usr_")
        {
            return Err(TokenError::Malformed);
        }
        let expires: u64 = expires.parse().map_err(|_| TokenError::Malformed)?;
        let given = URL_SAFE_NO_PAD
            .decode(mac)
            .map_err(|_| TokenError::Malformed)?;
        let expected = hmac::sign(
            &self.key,
            Self::message(kind, session, user, expires).as_bytes(),
        );
        if constant_time::verify_slices_are_equal(expected.as_ref(), &given).is_err() {
            return Err(TokenError::Signature);
        }
        if now >= expires {
            return Err(TokenError::Expired);
        }
        Ok(Grant {
            session: session.to_owned(),
            user: user.to_owned(),
            expires,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SES_A: &str = "ses_01jq0000000000000000000000";
    const SES_B: &str = "ses_01jq0000000000000000000001";
    const USR: &str = "usr_01jq0000000000000000000000";

    fn keys() -> PreviewKeys {
        PreviewKeys::new(&[7u8; 32]).expect("key")
    }

    #[test]
    fn a_token_grants_its_session_and_user_until_expiry() {
        let k = keys();
        let t = k.issue(Kind::Enter, SES_A, USR, 1000).expect("issue");
        let g = k.verify(Kind::Enter, &t, 1000).expect("valid");
        assert_eq!(g.session, SES_A);
        assert_eq!(g.user, USR);
        assert_eq!(g.expires, 1000 + ENTER_TTL_SECS);
        assert!(k.verify(Kind::Enter, &t, 1000 + ENTER_TTL_SECS - 1).is_ok());
        assert_eq!(
            k.verify(Kind::Enter, &t, 1000 + ENTER_TTL_SECS),
            Err(TokenError::Expired)
        );
    }

    #[test]
    fn a_token_is_useless_for_another_session_kind_or_key() {
        let k = keys();
        let t = k.issue(Kind::Enter, SES_A, USR, 1000).expect("issue");
        let forged = t.replace(SES_A, SES_B);
        assert_eq!(
            k.verify(Kind::Enter, &forged, 1000),
            Err(TokenError::Signature)
        );
        assert_eq!(k.verify(Kind::Cookie, &t, 1000), Err(TokenError::Malformed));
        let as_cookie = t.replacen("v1.enter.", "v1.cookie.", 1);
        assert_eq!(
            k.verify(Kind::Cookie, &as_cookie, 1000),
            Err(TokenError::Signature)
        );
        let other = PreviewKeys::new(&[8u8; 32]).expect("key");
        assert_eq!(
            other.verify(Kind::Enter, &t, 1000),
            Err(TokenError::Signature)
        );
    }

    #[test]
    fn an_altered_expiry_fails() {
        let k = keys();
        let t = k.issue(Kind::Cookie, SES_A, USR, 1000).expect("issue");
        let later = t.replace(&format!(".{}.", 1000 + COOKIE_TTL_SECS), ".99999999999.");
        assert_eq!(
            k.verify(Kind::Cookie, &later, 5000),
            Err(TokenError::Signature)
        );
    }

    #[test]
    fn malformed_tokens_and_ids_are_refused() {
        let k = keys();
        for bad in [
            "",
            "v1",
            "v1.enter.x.y.1.z",
            "v2.enter.a.b.1.c",
            &"a".repeat(300),
        ] {
            assert_eq!(
                k.verify(Kind::Enter, bad, 0),
                Err(TokenError::Malformed),
                "{bad}"
            );
        }
        assert_eq!(
            k.issue(Kind::Enter, "ses_../x", USR, 0),
            Err(TokenError::Malformed)
        );
        assert_eq!(
            k.issue(Kind::Enter, SES_A, "admin", 0),
            Err(TokenError::Malformed)
        );
        assert!(PreviewKeys::new(b"short").is_err());
        assert_eq!(format!("{k:?}"), "PreviewKeys(<redacted>)");
    }
}
