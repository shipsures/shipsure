//! Shared parts of the `local` back end: the in-memory queues and the
//! outbox file that stands in for sending email and SMS.

use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex},
};

use serde::Serialize;
use tokio::io::AsyncWriteExt;

use crate::{Error, queue::LocalQueue};

/// Queues by name, shared by every clone of one `Platform`.
#[derive(Debug, Clone, Default)]
pub(crate) struct Queues(Arc<Mutex<HashMap<String, LocalQueue>>>);

impl Queues {
    pub(crate) fn get(&self, name: &str) -> LocalQueue {
        // A poisoned lock still holds a usable map.
        let mut map = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        map.entry(name.to_owned()).or_default().clone()
    }
}

/// Append one JSON line to `<dir>/outbox/<file>`, creating the folders.
pub(crate) async fn append_outbox(
    dir: &Path,
    file: &str,
    record: &impl Serialize,
) -> Result<(), Error> {
    let folder = dir.join("outbox");
    tokio::fs::create_dir_all(&folder)
        .await
        .map_err(|e| Error::Io("outbox", e))?;
    let mut line = serde_json::to_vec(record).map_err(|_| Error::Invalid("message"))?;
    line.push(b'\n');
    let mut out = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder.join(file))
        .await
        .map_err(|e| Error::Io("outbox", e))?;
    out.write_all(&line)
        .await
        .map_err(|e| Error::Io("outbox", e))?;
    // Tokio finishes file writes in the background; without a flush a
    // reader right after this call may not see the line yet.
    out.flush().await.map_err(|e| Error::Io("outbox", e))
}
