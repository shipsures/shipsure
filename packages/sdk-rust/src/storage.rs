//! `storage(name)`: put, get, delete and signed links. Locally, each storage
//! area is a folder under `PLATFORM_LOCAL_DIR/storage/<name>/`, and signed
//! links are app-relative paths with an expiry and an HMAC-SHA256 signature
//! that the app checks with [`Storage::verify_link`] before serving a file.

use std::{
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::{Error, Settings};

type HmacSha256 = Hmac<Sha256>;

/// Largest object the local back end accepts.
pub const MAX_OBJECT_BYTES: usize = 25 * 1024 * 1024;
/// Longest signed link lifetime.
pub const MAX_LINK_TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// A storage area.
#[derive(Debug, Clone)]
pub struct Storage {
    name: String,
    root: PathBuf,
    key: Vec<u8>,
}

/// Object keys: 1 to 512 characters of letters, digits and `-_./`, made of
/// segments that are neither empty nor `.` or `..`, so a key can never
/// leave its storage area.
fn valid_key(key: &str) -> Result<&str, Error> {
    let chars_ok = key
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'));
    let segments_ok = key
        .split('/')
        .all(|s| !s.is_empty() && s != "." && s != "..");
    if (1..=512).contains(&key.len()) && chars_ok && segments_ok {
        Ok(key)
    } else {
        Err(Error::Invalid("key"))
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Storage {
    pub(crate) fn local(settings: &Settings, name: &str) -> Result<Self, Error> {
        Ok(Self {
            name: name.to_owned(),
            root: settings.local_dir.join("storage").join(name),
            key: settings.signing_key.clone(),
        })
    }

    fn path(&self, key: &str) -> Result<PathBuf, Error> {
        Ok(self.root.join(valid_key(key)?))
    }

    /// Store `bytes` under `key`, replacing what was there.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a bad key or an object over
    /// [`MAX_OBJECT_BYTES`]; [`Error::Io`] if writing fails.
    pub async fn put(&self, key: &str, bytes: &[u8]) -> Result<(), Error> {
        if bytes.len() > MAX_OBJECT_BYTES {
            return Err(Error::Invalid("object size"));
        }
        let path = self.path(key)?;
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| Error::Io("storage put", e))?;
        }
        tokio::fs::write(&path, bytes)
            .await
            .map_err(|e| Error::Io("storage put", e))
    }

    /// The object under `key`.
    ///
    /// # Errors
    /// [`Error::NotFound`] if there is none.
    pub async fn get(&self, key: &str) -> Result<Vec<u8>, Error> {
        match tokio::fs::read(self.path(key)?).await {
            Ok(bytes) => Ok(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(Error::NotFound),
            Err(e) => Err(Error::Io("storage get", e)),
        }
    }

    /// Delete the object under `key`. Deleting nothing succeeds.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a bad key; [`Error::Io`] if deleting fails.
    pub async fn delete(&self, key: &str) -> Result<(), Error> {
        match tokio::fs::remove_file(self.path(key)?).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(Error::Io("storage delete", e)),
        }
    }

    fn signature(&self, key: &str, expires: u64) -> Result<Vec<u8>, Error> {
        let mut mac = HmacSha256::new_from_slice(&self.key)
            .map_err(|_| Error::Config("signing key".to_owned()))?;
        mac.update(format!("{}\n{key}\n{expires}", self.name).as_bytes());
        Ok(mac.finalize().into_bytes().to_vec())
    }

    /// A link to download `key` that works for `ttl` (at most
    /// [`MAX_LINK_TTL`]). Locally it is an app-relative path:
    /// `/_storage/<name>/<key>?expires=<unix>&signature=<hex>`.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a bad key or a lifetime over the maximum.
    pub fn signed_link(&self, key: &str, ttl: Duration) -> Result<String, Error> {
        valid_key(key)?;
        if ttl > MAX_LINK_TTL {
            return Err(Error::Invalid("link lifetime"));
        }
        let expires = now_secs() + ttl.as_secs();
        let signature = hex::encode(self.signature(key, expires)?);
        Ok(format!(
            "/_storage/{}/{key}?expires={expires}&signature={signature}",
            self.name
        ))
    }

    /// Whether a link's `key`, `expires` and `signature` were made by
    /// [`Storage::signed_link`] for this area and have not expired. The
    /// comparison takes the same time wherever the signatures differ.
    #[must_use]
    pub fn verify_link(&self, key: &str, expires: u64, signature: &str) -> bool {
        if valid_key(key).is_err() || expires < now_secs() {
            return false;
        }
        let (Ok(given), Ok(mut mac)) = (
            hex::decode(signature),
            HmacSha256::new_from_slice(&self.key),
        ) else {
            return false;
        };
        mac.update(format!("{}\n{key}\n{expires}", self.name).as_bytes());
        mac.verify_slice(&given).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::Platform;

    fn platform(dir: &std::path::Path) -> Platform {
        let vars: HashMap<String, String> =
            [("PLATFORM_LOCAL_DIR".to_owned(), dir.display().to_string())].into();
        Platform::new(crate::Settings::from_vars(&vars).expect("settings"))
    }

    fn query(link: &str, name: &str) -> String {
        link.split(['?', '&'])
            .find_map(|p| p.strip_prefix(&format!("{name}=")))
            .unwrap_or_default()
            .to_owned()
    }

    #[tokio::test]
    async fn put_get_delete() {
        let dir = tempfile::tempdir().expect("dir");
        let s = platform(dir.path()).storage("uploads").expect("storage");
        s.put("a/b.txt", b"hello").await.expect("put");
        assert_eq!(s.get("a/b.txt").await.expect("get"), b"hello");
        assert!(dir.path().join("storage/uploads/a/b.txt").exists());
        s.delete("a/b.txt").await.expect("delete");
        assert!(matches!(s.get("a/b.txt").await, Err(Error::NotFound)));
        s.delete("a/b.txt").await.expect("deleting nothing is fine");
    }

    #[tokio::test]
    async fn keys_cannot_leave_the_storage_area() {
        let dir = tempfile::tempdir().expect("dir");
        let s = platform(dir.path()).storage("uploads").expect("storage");
        for bad in [
            "../x",
            "a/../../x",
            "/etc/passwd",
            "a//b",
            ".",
            "a/./b",
            "",
            "a b",
            "a\\b",
        ] {
            assert!(
                matches!(s.put(bad, b"x").await, Err(Error::Invalid(_))),
                "{bad:?}"
            );
            assert!(s.get(bad).await.is_err(), "{bad:?}");
        }
        assert!(matches!(
            s.put("big", &vec![0; MAX_OBJECT_BYTES + 1]).await,
            Err(Error::Invalid(_))
        ));
        assert!(platform(dir.path()).storage("../up").is_err());
    }

    #[tokio::test]
    async fn signed_links_check_key_expiry_signature_and_area() {
        let dir = tempfile::tempdir().expect("dir");
        let p = platform(dir.path());
        let s = p.storage("uploads").expect("storage");
        let link = s
            .signed_link("a/b.txt", Duration::from_secs(60))
            .expect("link");
        assert!(link.starts_with("/_storage/uploads/a/b.txt?expires="));
        let expires: u64 = query(&link, "expires").parse().expect("expires");
        let sig = query(&link, "signature");
        assert!(s.verify_link("a/b.txt", expires, &sig));
        assert!(!s.verify_link("a/c.txt", expires, &sig), "another key");
        assert!(
            !s.verify_link("a/b.txt", expires + 1, &sig),
            "another expiry"
        );
        assert!(
            !s.verify_link("a/b.txt", expires, "00"),
            "a made-up signature"
        );
        assert!(!s.verify_link("a/b.txt", expires, "not hex"));
        assert!(!s.verify_link("a/b.txt", 1, &sig), "expired");
        let other = p.storage("avatars").expect("storage");
        assert!(!other.verify_link("a/b.txt", expires, &sig), "another area");
        assert!(
            s.signed_link("a/b.txt", MAX_LINK_TTL + Duration::from_secs(1))
                .is_err()
        );
        assert!(s.signed_link("../x", Duration::from_secs(1)).is_err());
    }
}
