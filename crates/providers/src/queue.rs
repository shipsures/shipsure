//! A message queue with at-least-once delivery (SQS on AWS).

use std::{future::Future, time::Duration};

/// A received message. Delete it with its `receipt` once handled; otherwise
/// it is delivered again after the queue's visibility timeout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueMessage {
    /// Handle for deleting this delivery.
    pub receipt: String,
    /// Message body.
    pub body: String,
}

/// Queue errors, without endpoints or credentials.
#[derive(Debug, thiserror::Error)]
pub enum QueueError {
    /// The queue could not be reached or refused the request.
    #[error("queue unavailable: {0}")]
    Unavailable(String),
}

/// A message queue.
pub trait Queue: Send + Sync {
    /// Send one message.
    fn send(&self, body: &str) -> impl Future<Output = Result<(), QueueError>> + Send;
    /// Receive up to `max` messages, waiting up to `wait` for the first.
    fn receive(
        &self,
        max: i32,
        wait: Duration,
    ) -> impl Future<Output = Result<Vec<QueueMessage>, QueueError>> + Send;
    /// Delete a handled message.
    fn delete(&self, receipt: &str) -> impl Future<Output = Result<(), QueueError>> + Send;
}

/// An in-memory queue for tests.
#[cfg(feature = "testing")]
pub mod memory {
    use std::{
        collections::{HashMap, VecDeque},
        sync::Mutex,
        time::Duration,
    };

    use super::{Queue, QueueError, QueueMessage};

    #[derive(Debug, Default)]
    struct State {
        ready: VecDeque<String>,
        in_flight: HashMap<String, String>,
        next_receipt: u64,
        failing: bool,
    }

    /// An in-memory queue. Received messages stay in flight until deleted;
    /// [`MemoryQueue::expire_visibility`] makes them deliverable again.
    #[derive(Debug, Default)]
    pub struct MemoryQueue {
        state: Mutex<State>,
    }

    impl MemoryQueue {
        fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> Result<T, QueueError> {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| QueueError::Unavailable("poisoned".to_owned()))?;
            if guard.failing {
                return Err(QueueError::Unavailable("simulated outage".to_owned()));
            }
            Ok(f(&mut guard))
        }

        /// Make every call fail, to simulate an outage.
        pub fn set_failing(&self, failing: bool) {
            if let Ok(mut s) = self.state.lock() {
                s.failing = failing;
            }
        }

        /// Messages waiting to be received.
        #[must_use]
        pub fn ready(&self) -> Vec<String> {
            self.state
                .lock()
                .map(|s| s.ready.iter().cloned().collect())
                .unwrap_or_default()
        }

        /// Messages received but not deleted.
        #[must_use]
        pub fn in_flight(&self) -> usize {
            self.state
                .lock()
                .map(|s| s.in_flight.len())
                .unwrap_or_default()
        }

        /// Return all undeleted messages to the queue (visibility timeout).
        pub fn expire_visibility(&self) {
            if let Ok(mut s) = self.state.lock() {
                let bodies: Vec<String> = s.in_flight.drain().map(|(_, b)| b).collect();
                s.ready.extend(bodies);
            }
        }
    }

    impl Queue for MemoryQueue {
        async fn send(&self, body: &str) -> Result<(), QueueError> {
            self.with(|s| s.ready.push_back(body.to_owned()))
        }

        async fn receive(
            &self,
            max: i32,
            _wait: Duration,
        ) -> Result<Vec<QueueMessage>, QueueError> {
            self.with(|s| {
                let n = usize::try_from(max).unwrap_or(0).min(s.ready.len());
                (0..n)
                    .filter_map(|_| s.ready.pop_front())
                    .map(|body| {
                        s.next_receipt += 1;
                        let receipt = s.next_receipt.to_string();
                        s.in_flight.insert(receipt.clone(), body.clone());
                        QueueMessage { receipt, body }
                    })
                    .collect()
            })
        }

        async fn delete(&self, receipt: &str) -> Result<(), QueueError> {
            self.with(|s| {
                s.in_flight.remove(receipt);
            })
        }
    }
}
