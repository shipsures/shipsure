//! Models on Amazon Bedrock (decisions 0033, 0044 and 0045). The model
//! proxy passes the runner's Converse request body through unchanged after
//! its own checks; this module signs it with the proxy's task role (SigV4)
//! and sends it to the Converse or ConverseStream operation. Streamed
//! answers are split into whole event-stream messages, passed on unchanged,
//! and the `metadata` event's usage is read for metering.
//!
//! Only model ids on the allow-list are ever called; the task role's IAM
//! policy refuses every other model and region as well.

use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

use aws_config::BehaviorVersion;
use aws_credential_types::{
    Credentials,
    provider::{ProvideCredentials, SharedCredentialsProvider},
};
use aws_sigv4::{
    http_request::{SignableBody, SignableRequest, SigningSettings, sign},
    sign::v4,
};
use aws_smithy_runtime_api::client::identity::Identity;
use bytes::{Bytes, BytesMut};
use futures_util::{StreamExt, stream};
use shipsure_providers::models::{
    ModelError, ModelReply, ModelStream, Models, StreamChunk, TokenUsage,
};
use tokio::sync::Mutex;

/// The signing name of Bedrock Runtime.
const SERVICE: &str = "bedrock";
/// Largest whole answer read.
pub const MAX_REPLY_BYTES: usize = 4 * 1024 * 1024;
/// Largest single event-stream message accepted.
pub const MAX_EVENT_BYTES: usize = 1024 * 1024;
/// Refresh credentials this long before they expire.
const REFRESH_BEFORE: Duration = Duration::from_secs(300);

/// Where and what [`BedrockModels`] may call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BedrockConfig {
    /// The region, `eu-north-1`.
    pub region: String,
    /// Model ids that may be called.
    pub allowed_models: Vec<String>,
    /// The endpoint, `https://bedrock-runtime.<region>.amazonaws.com`
    /// unless a test points elsewhere.
    pub endpoint: String,
}

impl BedrockConfig {
    /// The public endpoint of `region` (resolved to the interface endpoint
    /// inside the VPC by its private DNS name).
    #[must_use]
    pub fn new(region: &str, allowed_models: Vec<String>) -> Self {
        Self {
            region: region.to_owned(),
            allowed_models,
            endpoint: format!("https://bedrock-runtime.{region}.amazonaws.com"),
        }
    }
}

/// [`Models`] on Bedrock.
#[derive(Clone)]
pub struct BedrockModels {
    config: Arc<BedrockConfig>,
    credentials: SharedCredentialsProvider,
    cached: Arc<Mutex<Option<Credentials>>>,
    /// Whole answers: a bounded total time.
    client: reqwest::Client,
    /// Streams: a bound between reads instead.
    streaming: reqwest::Client,
}

impl std::fmt::Debug for BedrockModels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BedrockModels")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

fn unavailable(e: &reqwest::Error) -> ModelError {
    let what = if e.is_timeout() {
        "timeout"
    } else if e.is_connect() {
        "connect"
    } else {
        "request"
    };
    ModelError::Unavailable(what.to_owned())
}

/// Percent-encode a model id for a URL path segment (ids hold `:`).
fn encode_segment(id: &str) -> String {
    let mut out = String::with_capacity(id.len());
    for b in id.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

impl BedrockModels {
    /// A client with the environment's credentials (the task role).
    ///
    /// # Errors
    /// [`ModelError::Credentials`] if there is no credential provider, or
    /// [`ModelError::Unavailable`] if an HTTP client cannot be built.
    pub async fn from_env(config: BedrockConfig) -> Result<Self, ModelError> {
        let sdk = aws_config::defaults(BehaviorVersion::latest())
            .region(aws_config::Region::new(config.region.clone()))
            .load()
            .await;
        let credentials = sdk
            .credentials_provider()
            .ok_or_else(|| ModelError::Credentials("no provider".to_owned()))?;
        Self::with_credentials(config, credentials)
    }

    /// A client with explicit credentials (tests).
    ///
    /// # Errors
    /// [`ModelError::Unavailable`] if an HTTP client cannot be built.
    pub fn with_credentials(
        config: BedrockConfig,
        credentials: SharedCredentialsProvider,
    ) -> Result<Self, ModelError> {
        let base = || {
            reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(3))
        };
        let client = base()
            .timeout(Duration::from_secs(300))
            .build()
            .map_err(|e| unavailable(&e))?;
        let streaming = base()
            .read_timeout(Duration::from_secs(90))
            .timeout(Duration::from_secs(900))
            .build()
            .map_err(|e| unavailable(&e))?;
        Ok(Self {
            config: Arc::new(config),
            credentials,
            cached: Arc::new(Mutex::new(None)),
            client,
            streaming,
        })
    }

    async fn credentials(&self) -> Result<Credentials, ModelError> {
        let mut cached = self.cached.lock().await;
        if let Some(c) = cached.as_ref() {
            let fresh = c
                .expiry()
                .is_none_or(|e| e > SystemTime::now() + REFRESH_BEFORE);
            if fresh {
                return Ok(c.clone());
            }
        }
        let c = self
            .credentials
            .provide_credentials()
            .await
            .map_err(|_| ModelError::Credentials("provider refused".to_owned()))?;
        *cached = Some(c.clone());
        Ok(c)
    }

    /// A signed request for `operation` (`converse` or `converse-stream`).
    async fn request(
        &self,
        client: &reqwest::Client,
        model: &str,
        operation: &str,
        body: Vec<u8>,
    ) -> Result<reqwest::Response, ModelError> {
        if !self.config.allowed_models.iter().any(|m| m == model) {
            return Err(ModelError::NotAllowed);
        }
        let url = format!(
            "{}/model/{}/{operation}",
            self.config.endpoint.trim_end_matches('/'),
            encode_segment(model)
        );
        let accept = if operation == "converse-stream" {
            "application/vnd.amazon.eventstream"
        } else {
            "application/json"
        };
        let headers = [("content-type", "application/json"), ("accept", accept)];
        let identity: Identity = self.credentials().await?.into();
        let params = v4::SigningParams::builder()
            .identity(&identity)
            .region(&self.config.region)
            .name(SERVICE)
            .time(SystemTime::now())
            .settings(SigningSettings::default())
            .build()
            .map_err(|_| ModelError::Credentials("signing parameters".to_owned()))?
            .into();
        let signable = SignableRequest::new(
            "POST",
            url.as_str(),
            headers.iter().copied(),
            SignableBody::Bytes(&body),
        )
        .map_err(|_| ModelError::Unavailable("signing".to_owned()))?;
        let (instructions, _) = sign(signable, &params)
            .map_err(|_| ModelError::Unavailable("signing".to_owned()))?
            .into_parts();
        let mut req = client.post(&url);
        for (name, value) in headers.iter().copied().chain(instructions.headers()) {
            req = req.header(name, value);
        }
        req.body(body).send().await.map_err(|e| unavailable(&e))
    }
}

fn content_type(res: &reqwest::Response) -> String {
    res.headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_owned()
}

/// Usage from a Converse answer or a `metadata` event's payload:
/// `{"usage": {"inputTokens": n, "outputTokens": n}}`.
#[must_use]
pub fn usage_of(json: &[u8]) -> Option<TokenUsage> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let u = v.get("usage")?;
    Some(TokenUsage {
        input: u.get("inputTokens")?.as_u64()?,
        output: u.get("outputTokens")?.as_u64()?,
    })
}

/// Splits an event stream into whole messages.
#[derive(Debug, Default)]
pub struct EventSplitter {
    buf: BytesMut,
}

impl EventSplitter {
    /// Add bytes; returns the whole messages now complete, each checked and
    /// with its usage if it is a `metadata` event.
    ///
    /// # Errors
    /// [`ModelError::Stream`] if a message is too long or fails its checks.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<StreamChunk>, ModelError> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        while self.buf.len() >= 4 {
            let len = usize::try_from(u32::from_be_bytes([
                self.buf[0],
                self.buf[1],
                self.buf[2],
                self.buf[3],
            ]))
            .map_err(|_| ModelError::Stream("length".to_owned()))?;
            if !(16..=MAX_EVENT_BYTES).contains(&len) {
                return Err(ModelError::Stream("message length".to_owned()));
            }
            if self.buf.len() < len {
                break;
            }
            let frame = self.buf.split_to(len).freeze();
            out.push(chunk_of(frame)?);
        }
        Ok(out)
    }

    /// Whether bytes of an unfinished message remain.
    #[must_use]
    pub fn has_partial(&self) -> bool {
        !self.buf.is_empty()
    }
}

fn chunk_of(frame: Bytes) -> Result<StreamChunk, ModelError> {
    let message = aws_smithy_eventstream::frame::read_message_from(frame.clone())
        .map_err(|_| ModelError::Stream("message checksum".to_owned()))?;
    let header = |name: &str| {
        message
            .headers()
            .iter()
            .find(|h| h.name().as_str() == name)
            .and_then(|h| h.value().as_string().ok())
            .map(|s| s.as_str().to_owned())
    };
    let usage = if header(":message-type").as_deref() == Some("event")
        && header(":event-type").as_deref() == Some("metadata")
    {
        usage_of(message.payload())
    } else {
        None
    };
    Ok(StreamChunk {
        bytes: frame.to_vec(),
        usage,
    })
}

impl Models for BedrockModels {
    async fn converse(&self, model: &str, body: Vec<u8>) -> Result<ModelReply, ModelError> {
        let mut res = self.request(&self.client, model, "converse", body).await?;
        let status = res.status().as_u16();
        let content_type = content_type(&res);
        let mut body = Vec::new();
        while let Some(chunk) = res.chunk().await.map_err(|e| unavailable(&e))? {
            if body.len() + chunk.len() > MAX_REPLY_BYTES {
                return Err(ModelError::Unavailable("answer too long".to_owned()));
            }
            body.extend_from_slice(&chunk);
        }
        let usage = if status == 200 { usage_of(&body) } else { None };
        Ok(ModelReply {
            status,
            content_type,
            body,
            usage,
        })
    }

    async fn converse_stream(&self, model: &str, body: Vec<u8>) -> Result<ModelStream, ModelError> {
        let res = self
            .request(&self.streaming, model, "converse-stream", body)
            .await?;
        let status = res.status().as_u16();
        let content_type = content_type(&res);
        if status != 200 {
            // An error answer is a small JSON body, not an event stream.
            let bytes = res.bytes().await.map_err(|e| unavailable(&e))?;
            let bytes = bytes.slice(..bytes.len().min(MAX_EVENT_BYTES)).to_vec();
            let chunk = StreamChunk { bytes, usage: None };
            return Ok(ModelStream {
                status,
                content_type,
                chunks: Box::pin(stream::iter([Ok(chunk)])),
            });
        }
        let state = (res.bytes_stream(), EventSplitter::default(), false);
        let chunks = stream::unfold(state, |(mut body, mut splitter, done)| async move {
            if done {
                return None;
            }
            loop {
                match body.next().await {
                    Some(Ok(bytes)) => match splitter.push(&bytes) {
                        Ok(chunks) if chunks.is_empty() => {}
                        Ok(chunks) => {
                            let items: Vec<Result<StreamChunk, ModelError>> =
                                chunks.into_iter().map(Ok).collect();
                            return Some((items, (body, splitter, false)));
                        }
                        Err(e) => return Some((vec![Err(e)], (body, splitter, true))),
                    },
                    Some(Err(e)) => {
                        return Some((vec![Err(unavailable(&e))], (body, splitter, true)));
                    }
                    None if splitter.has_partial() => {
                        let e = ModelError::Stream("cut off".to_owned());
                        return Some((vec![Err(e)], (body, splitter, true)));
                    }
                    None => return None,
                }
            }
        })
        .flat_map(stream::iter);
        Ok(ModelStream {
            status,
            content_type,
            chunks: Box::pin(chunks),
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use aws_smithy_eventstream::frame::write_message_to;
    use aws_smithy_types::event_stream::{Header, HeaderValue, Message};

    use super::*;

    fn event(kind: &str, payload: &str) -> Vec<u8> {
        let message = Message::new(Bytes::from(payload.to_owned()))
            .add_header(Header::new(
                ":message-type",
                HeaderValue::String("event".into()),
            ))
            .add_header(Header::new(
                ":event-type",
                HeaderValue::String(kind.to_owned().into()),
            ));
        let mut out = Vec::new();
        write_message_to(&message, &mut out).unwrap();
        out
    }

    #[test]
    fn model_ids_are_encoded_for_the_path() {
        assert_eq!(
            encode_segment("qwen.qwen3-coder-480b-a35b-v1:0"),
            "qwen.qwen3-coder-480b-a35b-v1%3A0"
        );
        assert_eq!(encode_segment("a/b"), "a%2Fb");
    }

    #[test]
    fn usage_is_read_from_an_answer() {
        let body = br#"{"output":{},"usage":{"inputTokens":12,"outputTokens":3,"totalTokens":15}}"#;
        assert_eq!(
            usage_of(body),
            Some(TokenUsage {
                input: 12,
                output: 3
            })
        );
        assert_eq!(usage_of(b"{}"), None);
        assert_eq!(usage_of(b"not json"), None);
    }

    #[test]
    fn a_stream_split_anywhere_gives_whole_events_and_the_usage() {
        let mut all = event("contentBlockDelta", r#"{"delta":{"text":"Hej"}}"#);
        all.extend(event(
            "metadata",
            r#"{"usage":{"inputTokens":100,"outputTokens":7},"metrics":{"latencyMs":5}}"#,
        ));
        for cut in 1..all.len() {
            let mut s = EventSplitter::default();
            let mut got = s.push(&all[..cut]).unwrap();
            got.extend(s.push(&all[cut..]).unwrap());
            assert!(!s.has_partial());
            assert_eq!(got.len(), 2, "cut at {cut}");
            assert_eq!(got.iter().map(|c| c.bytes.len()).sum::<usize>(), all.len());
            assert_eq!(got[0].usage, None);
            assert_eq!(
                got[1].usage,
                Some(TokenUsage {
                    input: 100,
                    output: 7
                })
            );
        }
    }

    #[test]
    fn a_damaged_or_oversized_event_is_refused() {
        let mut e = event(
            "metadata",
            r#"{"usage":{"inputTokens":1,"outputTokens":1}}"#,
        );
        let last = e.len() - 1;
        e[last] ^= 1;
        assert!(EventSplitter::default().push(&e).is_err());
        let huge = u32::try_from(MAX_EVENT_BYTES + 1).unwrap().to_be_bytes();
        assert!(EventSplitter::default().push(&huge).is_err());
        assert!(EventSplitter::default().push(&[0, 0, 0, 3]).is_err());
    }

    #[tokio::test]
    async fn a_model_off_the_list_is_never_called() {
        let creds = SharedCredentialsProvider::new(Credentials::for_tests());
        let models = BedrockModels::with_credentials(
            BedrockConfig {
                region: "eu-north-1".into(),
                allowed_models: vec!["qwen.qwen3-coder-480b-a35b-v1:0".into()],
                // Nothing listens here; a call would fail with Unavailable.
                endpoint: "http://127.0.0.1:9".into(),
            },
            creds,
        )
        .unwrap();
        assert_eq!(
            models.converse("anthropic.claude", b"{}".to_vec()).await,
            Err(ModelError::NotAllowed)
        );
        assert!(matches!(
            models.converse_stream("other", b"{}".to_vec()).await,
            Err(ModelError::NotAllowed)
        ));
    }
}
