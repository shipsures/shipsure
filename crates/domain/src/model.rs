//! The sandbox's model-proxy credential (decision 0045; TM-015). The worker
//! signs one when it starts a sandbox; the model proxy and the worker check
//! it. A credential is
//!
//! ```text
//! v1.model.<session id>.<workspace id>.<expiry, unix seconds>.<HMAC-SHA256, base64url>
//! ```
//!
//! It lasts as long as a sandbox may run. The proxy also checks on every
//! request that the session still runs, so a stopped session's credential
//! is useless at once.

use aws_lc_rs::{constant_time, hmac};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};

/// How long a credential is valid: the sandbox's own limit (4 hours and
/// 10 minutes, `SANDBOX_MAX_SECONDS` in the sandbox image).
pub const MODEL_TOKEN_TTL_SECS: u64 = 15_000;
/// The shortest acceptable signing key.
pub const MIN_KEY_LEN: usize = 32;
/// The model alias the runner sends; the proxy maps it to the configured
/// model (decision 0044).
pub const AGENT_MODEL_ALIAS: &str = "agent";

/// What a valid credential grants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionGrant {
    /// The builder session.
    pub session: String,
    /// Its workspace.
    pub workspace: String,
    /// Expiry, unix seconds.
    pub expires: u64,
}

/// Why a credential was refused. Deliberately coarse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CredentialError {
    /// Not a credential of the expected shape.
    #[error("malformed credential")]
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

/// Signs and checks model-proxy credentials with one key.
pub struct ModelKeys {
    key: hmac::Key,
}

impl std::fmt::Debug for ModelKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ModelKeys(<redacted>)")
    }
}

fn id_ok(id: &str, prefix: &str) -> bool {
    id.len() == prefix.len() + 26
        && id.starts_with(prefix)
        && id[prefix.len()..]
            .bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
}

impl ModelKeys {
    /// Keys from the shared secret (at least [`MIN_KEY_LEN`] bytes).
    ///
    /// # Errors
    /// [`CredentialError::WeakKey`] if the secret is too short.
    pub fn new(secret: &[u8]) -> Result<Self, CredentialError> {
        if secret.len() < MIN_KEY_LEN {
            return Err(CredentialError::WeakKey);
        }
        Ok(Self {
            key: hmac::Key::new(hmac::HMAC_SHA256, secret),
        })
    }

    fn message(session: &str, workspace: &str, expires: u64) -> String {
        format!("v1.model.{session}.{workspace}.{expires}")
    }

    /// A credential for `session` in `workspace`, valid from `now` for
    /// [`MODEL_TOKEN_TTL_SECS`].
    ///
    /// # Errors
    /// [`CredentialError::Malformed`] if an id is not well-formed.
    pub fn issue(
        &self,
        session: &str,
        workspace: &str,
        now: u64,
    ) -> Result<String, CredentialError> {
        if !id_ok(session, "ses_") || !id_ok(workspace, "ws_") {
            return Err(CredentialError::Malformed);
        }
        let message = Self::message(session, workspace, now.saturating_add(MODEL_TOKEN_TTL_SECS));
        let tag = hmac::sign(&self.key, message.as_bytes());
        Ok(format!(
            "{message}.{}",
            URL_SAFE_NO_PAD.encode(tag.as_ref())
        ))
    }

    /// Check a credential at time `now`.
    ///
    /// # Errors
    /// [`CredentialError`] if it is malformed, altered or expired.
    pub fn verify(&self, token: &str, now: u64) -> Result<SessionGrant, CredentialError> {
        if token.len() > 256 {
            return Err(CredentialError::Malformed);
        }
        let parts: Vec<&str> = token.split('.').collect();
        let [version, kind, session, workspace, expires, mac] = parts[..] else {
            return Err(CredentialError::Malformed);
        };
        if version != "v1" || kind != "model" || !id_ok(session, "ses_") || !id_ok(workspace, "ws_")
        {
            return Err(CredentialError::Malformed);
        }
        let expires: u64 = expires.parse().map_err(|_| CredentialError::Malformed)?;
        let given = URL_SAFE_NO_PAD
            .decode(mac)
            .map_err(|_| CredentialError::Malformed)?;
        let expected = hmac::sign(
            &self.key,
            Self::message(session, workspace, expires).as_bytes(),
        );
        if constant_time::verify_slices_are_equal(expected.as_ref(), &given).is_err() {
            return Err(CredentialError::Signature);
        }
        if now >= expires {
            return Err(CredentialError::Expired);
        }
        Ok(SessionGrant {
            session: session.to_owned(),
            workspace: workspace.to_owned(),
            expires,
        })
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const SES: &str = "ses_01jq0000000000000000000000";
    const WS: &str = "ws_01jq0000000000000000000000";

    fn keys() -> ModelKeys {
        ModelKeys::new(&[9u8; 32]).expect("key")
    }

    #[test]
    fn a_credential_grants_its_session_until_expiry() {
        let k = keys();
        let t = k.issue(SES, WS, 1000).expect("issue");
        let g = k.verify(&t, 1000).expect("valid");
        assert_eq!((g.session.as_str(), g.workspace.as_str()), (SES, WS));
        assert_eq!(g.expires, 1000 + MODEL_TOKEN_TTL_SECS);
        assert!(k.verify(&t, 1000 + MODEL_TOKEN_TTL_SECS - 1).is_ok());
        assert_eq!(
            k.verify(&t, 1000 + MODEL_TOKEN_TTL_SECS),
            Err(CredentialError::Expired)
        );
    }

    #[test]
    fn another_key_or_an_altered_field_is_refused() {
        let t = keys().issue(SES, WS, 1000).expect("issue");
        let other = ModelKeys::new(&[8u8; 32]).expect("key");
        assert_eq!(other.verify(&t, 1000), Err(CredentialError::Signature));
        let longer = t.replacen(".16000.", ".99999.", 1);
        assert_eq!(
            keys().verify(&longer, 1000),
            Err(CredentialError::Signature)
        );
        let moved = t.replacen(SES, "ses_01jq0000000000000000000001", 1);
        assert_eq!(keys().verify(&moved, 1000), Err(CredentialError::Signature));
        for bad in ["", "v1.model", "v2.model.a.b.1.x", &format!("{t}.x")] {
            assert_eq!(
                keys().verify(bad, 1000),
                Err(CredentialError::Malformed),
                "{bad}"
            );
        }
    }

    #[test]
    fn bad_ids_and_weak_keys_are_refused() {
        assert_eq!(
            keys().issue("ses_x", WS, 1),
            Err(CredentialError::Malformed)
        );
        assert_eq!(
            keys().issue(SES, "usr_01jq0000000000000000000000", 1),
            Err(CredentialError::Malformed)
        );
        assert_eq!(
            ModelKeys::new(&[1u8; 31]).err(),
            Some(CredentialError::WeakKey)
        );
        assert_eq!(format!("{:?}", keys()), "ModelKeys(<redacted>)");
    }

    proptest! {
        #[test]
        fn any_change_to_a_credential_is_refused(i in 0usize..80, c in "[A-Za-z0-9._-]") {
            let t = keys().issue(SES, WS, 1000).expect("issue");
            let i = i % t.len();
            let mut changed = t.clone();
            changed.replace_range(i..=i, &c);
            prop_assume!(changed != t);
            prop_assert!(keys().verify(&changed, 1000).is_err());
        }
    }
}
