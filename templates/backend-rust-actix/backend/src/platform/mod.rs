//! Glue to the platform SDK. App code reaches storage, queues, email, SMS
//! and secrets only through `shipsure_sdk`, never a cloud SDK.

pub use shipsure_sdk::{Error, Platform};
