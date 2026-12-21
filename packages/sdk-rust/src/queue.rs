//! `queue(name)`: send, receive and acknowledge, with at-least-once
//! delivery. Locally the queue lives in memory: a received message stays
//! in flight until acknowledged, and comes back after its visibility
//! timeout if it is not.

use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use crate::Error;

/// Largest message body.
pub const MAX_MESSAGE_BYTES: usize = 256 * 1024;

/// A received message. Acknowledge it with its `receipt` once handled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Received {
    /// Handle for [`Queue::acknowledge`].
    pub receipt: String,
    /// The message body.
    pub body: String,
}

#[derive(Debug, Default)]
struct State {
    ready: VecDeque<String>,
    in_flight: HashMap<String, (String, Instant)>,
    next: u64,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct LocalQueue(Arc<Mutex<State>>);

/// A queue.
#[derive(Debug, Clone)]
pub struct Queue {
    inner: LocalQueue,
}

impl Queue {
    pub(crate) const fn local(inner: LocalQueue) -> Self {
        Self { inner }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.inner.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Send one message.
    ///
    /// # Errors
    /// [`Error::Invalid`] if the body is over [`MAX_MESSAGE_BYTES`].
    pub async fn send(&self, body: &str) -> Result<(), Error> {
        if body.len() > MAX_MESSAGE_BYTES {
            return Err(Error::Invalid("message size"));
        }
        self.state().ready.push_back(body.to_owned());
        Ok(())
    }

    /// Up to `max` messages, each hidden from other receivers for
    /// `visibility`. Messages whose visibility ran out are delivered again.
    ///
    /// # Errors
    /// None locally; the signature matches the cloud back ends.
    pub async fn receive(&self, max: usize, visibility: Duration) -> Result<Vec<Received>, Error> {
        let mut state = self.state();
        let now = Instant::now();
        let expired: Vec<String> = state
            .in_flight
            .iter()
            .filter(|(_, (_, until))| *until <= now)
            .map(|(receipt, _)| receipt.clone())
            .collect();
        for receipt in expired {
            if let Some((body, _)) = state.in_flight.remove(&receipt) {
                state.ready.push_front(body);
            }
        }
        let mut out = Vec::new();
        while out.len() < max.clamp(1, 10) {
            let Some(body) = state.ready.pop_front() else {
                break;
            };
            state.next += 1;
            let receipt = format!("r{}", state.next);
            state
                .in_flight
                .insert(receipt.clone(), (body.clone(), now + visibility));
            out.push(Received { receipt, body });
        }
        Ok(out)
    }

    /// Remove a handled message. An unknown receipt is ignored, as a
    /// message may be acknowledged twice under at-least-once delivery.
    ///
    /// # Errors
    /// None locally; the signature matches the cloud back ends.
    pub async fn acknowledge(&self, receipt: &str) -> Result<(), Error> {
        self.state().in_flight.remove(receipt);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue() -> Queue {
        Queue::local(LocalQueue::default())
    }

    #[tokio::test]
    async fn delivers_in_order_and_forgets_acknowledged_messages() {
        let q = queue();
        for body in ["a", "b", "c"] {
            q.send(body).await.expect("send");
        }
        let got = q
            .receive(2, Duration::from_secs(30))
            .await
            .expect("receive");
        assert_eq!(
            got.iter().map(|m| m.body.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );
        for m in &got {
            q.acknowledge(&m.receipt).await.expect("ack");
        }
        q.acknowledge("unknown")
            .await
            .expect("unknown receipt is fine");
        let rest = q
            .receive(10, Duration::from_secs(30))
            .await
            .expect("receive");
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].body, "c");
        assert!(
            q.receive(10, Duration::from_secs(30))
                .await
                .expect("empty")
                .is_empty()
        );
    }

    #[tokio::test]
    async fn an_unacknowledged_message_comes_back() {
        let q = queue();
        q.send("job").await.expect("send");
        let first = q.receive(1, Duration::ZERO).await.expect("receive");
        assert_eq!(first.len(), 1);
        let again = q
            .receive(1, Duration::from_secs(30))
            .await
            .expect("receive");
        assert_eq!(again[0].body, "job");
        assert_ne!(again[0].receipt, first[0].receipt);
    }

    #[tokio::test]
    async fn refuses_oversized_messages_and_shares_queues_by_name() {
        let q = queue();
        assert!(q.send(&"x".repeat(MAX_MESSAGE_BYTES + 1)).await.is_err());
        let p = crate::Platform::new(
            crate::Settings::from_vars(&std::collections::HashMap::new()).expect("settings"),
        );
        p.queue("jobs")
            .expect("queue")
            .send("shared")
            .await
            .expect("send");
        let other = p.clone().queue("jobs").expect("queue");
        let got = other
            .receive(1, Duration::from_secs(1))
            .await
            .expect("receive");
        assert_eq!(got[0].body, "shared");
        assert!(p.queue("Jobs").is_err());
    }
}
