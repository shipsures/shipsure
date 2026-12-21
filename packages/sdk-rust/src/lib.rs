//! The Shipsure platform SDK for Rust apps (docs/plan/07, "Platform SDK").
//!
//! App code talks to storage, queues, email, SMS and secrets through this
//! crate only, never through a cloud SDK. [`Platform::from_env`] picks the
//! back end from `PLATFORM_PROVIDER`:
//!
//! - `local`: the file system and an in-memory queue, so an app runs in a
//!   build sandbox or on a laptop with no cloud account. Email and SMS are
//!   written to an outbox file instead of being sent.
//! - `aws` and `azure` arrive with the deploy pipeline (Phase 2) and the
//!   Azure provider (Phase 6). Until then they are refused at start-up.
#![forbid(unsafe_code)]

mod local;

pub mod email;
pub mod queue;
pub mod secrets;
pub mod sms;
pub mod storage;

use std::{collections::HashMap, path::PathBuf};

pub use email::{Email, EmailMessage, EmailTemplate};
pub use queue::{Queue, Received};
pub use secrets::Secrets;
pub use sms::Sms;
pub use storage::Storage;

/// Errors from the SDK. Messages name the operation and never include
/// secret values, message bodies or personal data.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A setting is missing or invalid.
    #[error("configuration: {0}")]
    Config(String),
    /// The provider named in `PLATFORM_PROVIDER` is not available yet.
    #[error("provider {0} is not available in this SDK version")]
    UnsupportedProvider(String),
    /// A name or key the SDK does not accept (for example a storage key
    /// with `..` in it).
    #[error("invalid {0}")]
    Invalid(&'static str),
    /// The item does not exist.
    #[error("not found")]
    NotFound,
    /// The number has not opted in to SMS.
    #[error("the recipient has not opted in")]
    NotOptedIn,
    /// An I/O error in the back end.
    #[error("{0} failed")]
    Io(&'static str, #[source] std::io::Error),
}

/// Which back end serves the SDK.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    /// File system and memory; nothing leaves the machine.
    Local,
}

/// Settings for the SDK, normally from the environment the platform injects
/// (docs/plan/05, "Injected environment variables").
#[derive(Debug, Clone)]
pub struct Settings {
    /// The back end.
    pub provider: Provider,
    /// For `local`: where files, the outbox and secrets live.
    pub local_dir: PathBuf,
    /// The address emails are sent from (`EMAIL_FROM`).
    pub email_from: Option<String>,
    /// Key for signing local storage links. Random per process when unset.
    pub signing_key: Vec<u8>,
}

impl Settings {
    /// Read settings from a map of environment variables.
    ///
    /// # Errors
    /// [`Error::UnsupportedProvider`] for `aws` or `azure`, and
    /// [`Error::Config`] for anything else that is not `local`.
    pub fn from_vars(vars: &HashMap<String, String>) -> Result<Self, Error> {
        let provider = match vars.get("PLATFORM_PROVIDER").map(String::as_str) {
            None | Some("local") => Provider::Local,
            Some(p @ ("aws" | "azure")) => return Err(Error::UnsupportedProvider(p.to_owned())),
            Some(_) => return Err(Error::Config("PLATFORM_PROVIDER".to_owned())),
        };
        let local_dir = vars
            .get("PLATFORM_LOCAL_DIR")
            .map_or_else(|| PathBuf::from(".platform-local"), PathBuf::from);
        let signing_key = match vars.get("PLATFORM_LOCAL_SIGNING_KEY") {
            Some(hex_key) => hex::decode(hex_key)
                .ok()
                .filter(|k| k.len() >= 32)
                .ok_or_else(|| Error::Config("PLATFORM_LOCAL_SIGNING_KEY".to_owned()))?,
            None => random_key()?,
        };
        Ok(Self {
            provider,
            local_dir,
            email_from: vars.get("EMAIL_FROM").cloned(),
            signing_key,
        })
    }
}

fn random_key() -> Result<Vec<u8>, Error> {
    let mut key = vec![0u8; 32];
    getrandom::fill(&mut key).map_err(|_| Error::Config("random key".to_owned()))?;
    Ok(key)
}

/// Entry point: one handle per app, cheap to clone.
#[derive(Debug, Clone)]
pub struct Platform {
    settings: Settings,
    queues: local::Queues,
}

impl Platform {
    /// Build from the process environment.
    ///
    /// # Errors
    /// As [`Settings::from_vars`].
    pub fn from_env() -> Result<Self, Error> {
        Ok(Self::new(Settings::from_vars(&std::env::vars().collect())?))
    }

    /// Build from explicit settings (tests).
    #[must_use]
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            queues: local::Queues::default(),
        }
    }

    /// The settings in use.
    #[must_use]
    pub const fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The storage area `name` (a manifest `storage` entry).
    ///
    /// # Errors
    /// [`Error::Invalid`] if `name` is not lowercase letters, digits and
    /// hyphens.
    pub fn storage(&self, name: &str) -> Result<Storage, Error> {
        Storage::local(&self.settings, valid_name(name)?)
    }

    /// The queue `name` (a manifest `queues` entry).
    ///
    /// # Errors
    /// [`Error::Invalid`] for a bad name.
    pub fn queue(&self, name: &str) -> Result<Queue, Error> {
        Ok(Queue::local(self.queues.get(valid_name(name)?)))
    }

    /// Email sending.
    #[must_use]
    pub fn email(&self) -> Email {
        Email::local(&self.settings)
    }

    /// SMS sending to opted-in numbers.
    #[must_use]
    pub fn sms(&self) -> Sms {
        Sms::local(&self.settings)
    }

    /// Named secrets.
    #[must_use]
    pub fn secrets(&self) -> Secrets {
        Secrets::local(&self.settings)
    }
}

/// Manifest names: 1 to 63 lowercase letters, digits and hyphens, starting
/// with a letter.
pub(crate) fn valid_name(name: &str) -> Result<&str, Error> {
    let ok = (1..=63).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if ok {
        Ok(name)
    } else {
        Err(Error::Invalid("name"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn local_is_the_default_and_cloud_providers_are_refused_for_now() {
        let s = Settings::from_vars(&vars(&[])).expect("defaults");
        assert_eq!(s.provider, Provider::Local);
        assert_eq!(s.local_dir, PathBuf::from(".platform-local"));
        assert_eq!(s.signing_key.len(), 32);
        for p in ["aws", "azure"] {
            assert!(matches!(
                Settings::from_vars(&vars(&[("PLATFORM_PROVIDER", p)])),
                Err(Error::UnsupportedProvider(_))
            ));
        }
        assert!(matches!(
            Settings::from_vars(&vars(&[("PLATFORM_PROVIDER", "gcp")])),
            Err(Error::Config(_))
        ));
    }

    #[test]
    fn signing_key_must_be_long_hex() {
        let key = "ab".repeat(32);
        let s = Settings::from_vars(&vars(&[("PLATFORM_LOCAL_SIGNING_KEY", &key)])).expect("key");
        assert_eq!(s.signing_key, vec![0xab; 32]);
        for bad in ["zz", "abcd"] {
            assert!(Settings::from_vars(&vars(&[("PLATFORM_LOCAL_SIGNING_KEY", bad)])).is_err());
        }
    }

    #[test]
    fn names_follow_the_manifest_rules() {
        for good in ["uploads", "a", "nightly-report2"] {
            assert!(valid_name(good).is_ok(), "{good}");
        }
        for bad in ["", "Uploads", "2x", "a_b", "../x", &"a".repeat(64)] {
            assert!(valid_name(bad).is_err(), "{bad}");
        }
    }
}
