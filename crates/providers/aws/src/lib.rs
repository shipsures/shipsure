//! The AWS implementation of the platform's provider interfaces. This is the
//! only crate allowed to depend on an AWS SDK (decision 0007).
#![forbid(unsafe_code)]

pub mod sqs;

pub use sqs::SqsQueue;
