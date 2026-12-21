//! `secrets`: read a named secret (a manifest `secrets` entry). Locally a
//! secret comes from the environment variable of the same name, or from
//! the file `PLATFORM_LOCAL_DIR/secrets/<NAME>`. Values are never logged
//! and the `Debug` form of a secret hides it.

use std::{collections::HashMap, fmt, path::PathBuf};

use crate::{Error, Settings};

/// A secret value. Printing it with `{:?}` shows `Secret(…)`.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretValue(String);

impl SecretValue {
    /// The value. Pass it straight to the client that needs it.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(…)")
    }
}

/// Named secrets.
#[derive(Debug, Clone)]
pub struct Secrets {
    dir: PathBuf,
    env: HashMap<String, String>,
}

/// Secret names: uppercase letters, digits and underscores, starting with a
/// letter, at most 128 characters.
fn valid_secret_name(name: &str) -> Result<&str, Error> {
    let ok = (1..=128).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_uppercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
    if ok {
        Ok(name)
    } else {
        Err(Error::Invalid("secret name"))
    }
}

impl Secrets {
    pub(crate) fn local(settings: &Settings) -> Self {
        Self {
            dir: settings.local_dir.join("secrets"),
            env: std::env::vars().collect(),
        }
    }

    /// The secret `name`.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a bad name, [`Error::NotFound`] if it is not
    /// set.
    pub async fn get(&self, name: &str) -> Result<SecretValue, Error> {
        let name = valid_secret_name(name)?;
        if let Some(value) = self.env.get(name) {
            return Ok(SecretValue(value.clone()));
        }
        match tokio::fs::read_to_string(self.dir.join(name)).await {
            Ok(value) => Ok(SecretValue(value.trim_end_matches(['\r', '\n']).to_owned())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(Error::NotFound),
            Err(e) => Err(Error::Io("secret", e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reads_from_the_environment_then_files_and_never_prints_values() {
        let dir = tempfile::tempdir().expect("dir");
        std::fs::create_dir_all(dir.path().join("secrets")).expect("dir");
        std::fs::write(dir.path().join("secrets/FROM_FILE"), "file-value\n").expect("write");
        let secrets = Secrets {
            dir: dir.path().join("secrets"),
            env: HashMap::from([("FROM_ENV".to_owned(), "env-value".to_owned())]),
        };
        let env = secrets.get("FROM_ENV").await.expect("env");
        assert_eq!(env.expose(), "env-value");
        assert_eq!(format!("{env:?}"), "Secret(…)");
        assert_eq!(
            secrets.get("FROM_FILE").await.expect("file").expose(),
            "file-value"
        );
        assert!(matches!(secrets.get("MISSING").await, Err(Error::NotFound)));
        for bad in ["lower", "../X", "A-B", ""] {
            assert!(
                matches!(secrets.get(bad).await, Err(Error::Invalid(_))),
                "{bad}"
            );
        }
    }
}
