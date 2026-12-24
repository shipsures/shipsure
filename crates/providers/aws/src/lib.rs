//! The AWS implementation of the platform's provider interfaces. This is the
//! only crate allowed to depend on an AWS SDK (decision 0007).
#![forbid(unsafe_code)]

pub mod bedrock;
pub mod cognito;
pub mod ecs;
pub mod secrets;
pub mod sqs;

pub use bedrock::{BedrockConfig, BedrockModels};
pub use cognito::CognitoDirectory;
pub use ecs::{EcsSandboxConfig, EcsSandboxes};
pub use sqs::SqsQueue;
