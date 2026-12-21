//! `sms`: send to an opted-in number. Every number must opt in before it
//! receives anything, and opting out (STOP) is honoured at once. Locally
//! the opt-in list is `PLATFORM_LOCAL_DIR/sms-opt-in.json` and messages go
//! to `outbox/sms.jsonl`.

use std::{collections::BTreeSet, path::PathBuf, sync::Arc};

use serde::Serialize;
use tokio::sync::Mutex;

use crate::{Error, Settings, local::append_outbox};

/// Longest message (ten concatenated segments).
pub const MAX_SMS_CHARS: usize = 1530;

#[derive(Serialize)]
struct Record<'a> {
    to: &'a str,
    text: &'a str,
}

/// SMS sending.
#[derive(Debug, Clone)]
pub struct Sms {
    dir: PathBuf,
    lock: Arc<Mutex<()>>,
}

/// E.164: a plus sign and 8 to 15 digits.
fn valid_number(number: &str) -> Result<&str, Error> {
    let digits = number.strip_prefix('+').ok_or(Error::Invalid("number"))?;
    if (8..=15).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()) {
        Ok(number)
    } else {
        Err(Error::Invalid("number"))
    }
}

impl Sms {
    pub(crate) fn local(settings: &Settings) -> Self {
        Self {
            dir: settings.local_dir.clone(),
            lock: Arc::default(),
        }
    }

    fn list_path(&self) -> PathBuf {
        self.dir.join("sms-opt-in.json")
    }

    async fn read_list(&self) -> Result<BTreeSet<String>, Error> {
        match tokio::fs::read(self.list_path()).await {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| Error::Invalid("opt-in list")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeSet::new()),
            Err(e) => Err(Error::Io("opt-in list", e)),
        }
    }

    async fn write_list(&self, list: &BTreeSet<String>) -> Result<(), Error> {
        tokio::fs::create_dir_all(&self.dir)
            .await
            .map_err(|e| Error::Io("opt-in list", e))?;
        let bytes = serde_json::to_vec(list).map_err(|_| Error::Invalid("opt-in list"))?;
        tokio::fs::write(self.list_path(), bytes)
            .await
            .map_err(|e| Error::Io("opt-in list", e))
    }

    /// Record that `number` agreed to receive messages.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a number not in E.164 form.
    pub async fn opt_in(&self, number: &str) -> Result<(), Error> {
        let number = valid_number(number)?;
        let _guard = self.lock.lock().await;
        let mut list = self.read_list().await?;
        list.insert(number.to_owned());
        self.write_list(&list).await
    }

    /// Record that `number` sent STOP.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a number not in E.164 form.
    pub async fn opt_out(&self, number: &str) -> Result<(), Error> {
        let number = valid_number(number)?;
        let _guard = self.lock.lock().await;
        let mut list = self.read_list().await?;
        list.remove(number);
        self.write_list(&list).await
    }

    /// Send `text` to `number`.
    ///
    /// # Errors
    /// [`Error::NotOptedIn`] unless the number opted in; [`Error::Invalid`]
    /// for a bad number or a message that is empty or too long.
    pub async fn send(&self, number: &str, text: &str) -> Result<(), Error> {
        let number = valid_number(number)?;
        if text.is_empty() || text.chars().count() > MAX_SMS_CHARS {
            return Err(Error::Invalid("message"));
        }
        if !self.read_list().await?.contains(number) {
            return Err(Error::NotOptedIn);
        }
        append_outbox(&self.dir, "sms.jsonl", &Record { to: number, text }).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn sends_only_to_opted_in_numbers() {
        let dir = tempfile::tempdir().expect("dir");
        let sms = Sms {
            dir: dir.path().to_owned(),
            lock: Arc::default(),
        };
        let number = "+46701234567";
        assert!(matches!(
            sms.send(number, "hi").await,
            Err(Error::NotOptedIn)
        ));
        sms.opt_in(number).await.expect("opt in");
        sms.send(number, "hi").await.expect("send");
        let outbox = std::fs::read_to_string(dir.path().join("outbox/sms.jsonl")).expect("outbox");
        assert_eq!(outbox, "{\"to\":\"+46701234567\",\"text\":\"hi\"}\n");
        sms.opt_out(number).await.expect("stop");
        assert!(matches!(
            sms.send(number, "hi").await,
            Err(Error::NotOptedIn)
        ));
        for bad in ["0701234567", "+4670", "+46 70 123", "+1234567890123456"] {
            assert!(sms.opt_in(bad).await.is_err(), "{bad}");
        }
        sms.opt_in(number).await.expect("opt in");
        assert!(sms.send(number, "").await.is_err());
        assert!(
            sms.send(number, &"x".repeat(MAX_SMS_CHARS + 1))
                .await
                .is_err()
        );
    }
}
