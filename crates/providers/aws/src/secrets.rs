//! Reading one secret from AWS Secrets Manager at run time. Used for the
//! GitHub App key, which only the worker's task role may read (M1.5): it is
//! not injected into any container's environment, so the task execution
//! role never sees it.

use std::time::Duration;

use aws_config::{BehaviorVersion, timeout::TimeoutConfig};
use aws_sdk_secretsmanager::{Client, error::ProvideErrorMetadata};

/// Why a secret could not be read. Never contains the value.
#[derive(Debug, thiserror::Error)]
pub enum SecretError {
    /// The secret exists but has no value yet (the owner has not stored it).
    #[error("the secret has no value yet")]
    Empty,
    /// Secrets Manager refused or could not be reached.
    #[error("secrets manager: {0}")]
    Unavailable(String),
}

/// Read the current string value of `secret_id` (a name or ARN).
///
/// # Errors
/// [`SecretError`] if there is no value or the call fails.
pub async fn read_secret(secret_id: &str) -> Result<String, SecretError> {
    let config = aws_config::defaults(BehaviorVersion::latest())
        .timeout_config(
            TimeoutConfig::builder()
                .connect_timeout(Duration::from_secs(3))
                .operation_timeout(Duration::from_secs(5))
                .build(),
        )
        .load()
        .await;
    let out = Client::new(&config)
        .get_secret_value()
        .secret_id(secret_id)
        .send()
        .await
        .map_err(|e| match e.code() {
            // No AWSCURRENT version yet.
            Some("ResourceNotFoundException") => SecretError::Empty,
            code => SecretError::Unavailable(code.unwrap_or("unknown error").to_owned()),
        })?;
    out.secret_string()
        .map(str::to_owned)
        .ok_or(SecretError::Empty)
}
