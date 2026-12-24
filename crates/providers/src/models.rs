//! Calling hosted AI models (decision 0045). The model proxy forwards the
//! runner's request body unchanged in the cloud's own wire format (decision
//! 0044) after its own checks, and reads token usage from the answer for
//! metering. Implementations sign the call with the proxy's own identity;
//! no credential ever comes from the caller.

use std::{future::Future, pin::Pin};

use futures_util::Stream;

/// Token counts of one model call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TokenUsage {
    /// Input tokens.
    pub input: u64,
    /// Output tokens.
    pub output: u64,
}

/// A whole answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelReply {
    /// The model service's HTTP status.
    pub status: u16,
    /// Its content type.
    pub content_type: String,
    /// Its body, unchanged.
    pub body: Vec<u8>,
    /// Usage, if the answer reported it.
    pub usage: Option<TokenUsage>,
}

/// One piece of a streamed answer: one whole event, unchanged, and the
/// usage if this event reported it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamChunk {
    /// The event's bytes in the wire format.
    pub bytes: Vec<u8>,
    /// Usage, if this event carried it.
    pub usage: Option<TokenUsage>,
}

/// The events of a streamed answer.
pub type ChunkStream = Pin<Box<dyn Stream<Item = Result<StreamChunk, ModelError>> + Send>>;

/// A streamed answer.
pub struct ModelStream {
    /// The model service's HTTP status. When it is not 200, `chunks`
    /// yields the error body as one chunk.
    pub status: u16,
    /// Its content type.
    pub content_type: String,
    /// The events.
    pub chunks: ChunkStream,
}

impl std::fmt::Debug for ModelStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModelStream")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

/// Why a model call failed before an answer arrived. Never holds content.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ModelError {
    /// The model is not one this service may call.
    #[error("model not allowed")]
    NotAllowed,
    /// No credentials for the call.
    #[error("no credentials: {0}")]
    Credentials(String),
    /// The call failed or timed out.
    #[error("model service unavailable: {0}")]
    Unavailable(String),
    /// A streamed answer was cut or malformed.
    #[error("malformed stream: {0}")]
    Stream(String),
}

/// Calls models by their cloud id.
pub trait Models: Send + Sync {
    /// One call; the whole answer.
    fn converse(
        &self,
        model: &str,
        body: Vec<u8>,
    ) -> impl Future<Output = Result<ModelReply, ModelError>> + Send;

    /// One call; the answer as it streams.
    fn converse_stream(
        &self,
        model: &str,
        body: Vec<u8>,
    ) -> impl Future<Output = Result<ModelStream, ModelError>> + Send;
}
