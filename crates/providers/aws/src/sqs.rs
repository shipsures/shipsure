//! [`Queue`] on Amazon SQS. Credentials come from the environment (the ECS
//! task role in AWS); there are no keys in configuration.

use std::time::Duration;

use aws_config::{BehaviorVersion, timeout::TimeoutConfig};
use aws_sdk_sqs::Client;
use shipsure_providers::{Queue, QueueError, QueueMessage};

/// Longest SQS long poll.
const MAX_WAIT: Duration = Duration::from_secs(20);

/// A queue on Amazon SQS.
#[derive(Debug, Clone)]
pub struct SqsQueue {
    client: Client,
    url: String,
}

impl SqsQueue {
    /// Connect using the default AWS configuration chain, with timeouts on
    /// every call (connect 3 s; operations 5 s plus the long-poll wait).
    pub async fn from_env(queue_url: String) -> Self {
        let config = aws_config::defaults(BehaviorVersion::latest())
            .timeout_config(
                TimeoutConfig::builder()
                    .connect_timeout(Duration::from_secs(3))
                    .operation_timeout(MAX_WAIT + Duration::from_secs(5))
                    .build(),
            )
            .load()
            .await;
        Self {
            client: Client::new(&config),
            url: queue_url,
        }
    }

    /// Use an existing client (tests, or custom endpoints).
    #[must_use]
    pub const fn with_client(client: Client, queue_url: String) -> Self {
        Self {
            client,
            url: queue_url,
        }
    }
}

fn unavailable(operation: &str, error: &impl std::error::Error) -> QueueError {
    // The SDK's display text names the operation and error code; it does not
    // contain credentials.
    QueueError::Unavailable(format!("{operation}: {error}"))
}

impl Queue for SqsQueue {
    async fn send(&self, body: &str) -> Result<(), QueueError> {
        self.client
            .send_message()
            .queue_url(&self.url)
            .message_body(body)
            .send()
            .await
            .map(|_| ())
            .map_err(|e| unavailable("send", &e))
    }

    async fn receive(&self, max: i32, wait: Duration) -> Result<Vec<QueueMessage>, QueueError> {
        let wait_secs = i32::try_from(wait.min(MAX_WAIT).as_secs()).unwrap_or(20);
        let out = self
            .client
            .receive_message()
            .queue_url(&self.url)
            .max_number_of_messages(max.clamp(1, 10))
            .wait_time_seconds(wait_secs)
            .send()
            .await
            .map_err(|e| unavailable("receive", &e))?;
        Ok(out
            .messages
            .unwrap_or_default()
            .into_iter()
            .filter_map(|m| {
                Some(QueueMessage {
                    receipt: m.receipt_handle?,
                    body: m.body?,
                })
            })
            .collect())
    }

    async fn delete(&self, receipt: &str) -> Result<(), QueueError> {
        self.client
            .delete_message()
            .queue_url(&self.url)
            .receipt_handle(receipt)
            .send()
            .await
            .map(|_| ())
            .map_err(|e| unavailable("delete", &e))
    }
}
