//! Cloud-neutral interfaces the platform depends on, implemented per cloud
//! in `crates/providers/<cloud>` (decision 0007). No cloud SDK may be
//! imported here. The customer-app `Provider` trait
//! (docs/plan/06-cloud-provider-layer.md) is added in Phase 1.
#![forbid(unsafe_code)]

pub mod directory;
pub mod models;
pub mod queue;
pub mod sandbox;

pub use directory::{AdminStatus, Directory, DirectoryError, Invited};
pub use models::{ModelError, ModelReply, ModelStream, Models, StreamChunk, TokenUsage};
pub use queue::{Queue, QueueError, QueueMessage};
pub use sandbox::{SandboxAddress, SandboxError, SandboxSpec, SandboxState, Sandboxes};
