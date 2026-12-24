//! Checking a Converse request before it goes to the model (decision 0045
//! §4–6; TM-006, TM-025). The body is Bedrock's own Converse JSON, as the
//! AI SDK's Bedrock provider sends it (decision 0044).
//!
//! - Only the fields the runner needs are accepted; anything else (guardrail
//!   or prompt-management references, request metadata) is refused.
//! - Only text, tool use, tool results and reasoning blocks are accepted;
//!   images, documents and video are refused (the runner sends none, and
//!   binary data cannot be checked for keys).
//! - Every string value is passed through the key redaction, so a key the
//!   agent read from a file never reaches the model.
//! - The text is limited in size, and `maxTokens` is capped.
//! - A tool-use id that looks like a key is replaced by a stable id derived
//!   from it, the same in the tool call and its result, so the pairing the
//!   model needs survives.

use aws_lc_rs::digest;
use serde_json::{Map, Value};
use shipsure_domain::secrets::{SecretKind, find_secret, redact};

/// Top-level fields that may be sent.
const ALLOWED_FIELDS: [&str; 6] = [
    "messages",
    "system",
    "inferenceConfig",
    "toolConfig",
    "additionalModelRequestFields",
    "additionalModelResponseFieldPaths",
];

/// Content block kinds that are refused anywhere in the request.
const REFUSED_BLOCKS: [&str; 5] = ["image", "document", "video", "cachePoint", "guardContent"];

/// Why a request was refused. Shown to the runner as a problem title.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RequestError {
    /// Not a JSON object, or `messages` missing.
    #[error("the request is not a Converse request")]
    Malformed,
    /// A field outside [`ALLOWED_FIELDS`].
    #[error("field not allowed: {0}")]
    Field(String),
    /// A content block in [`REFUSED_BLOCKS`].
    #[error("content block not allowed: {0}")]
    Block(String),
    /// More text than the per-request limit.
    #[error("the request is too large")]
    TooLarge,
}

/// A checked request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    /// The body to forward.
    pub body: Vec<u8>,
    /// Kinds of keys that were redacted, one entry per key.
    pub redacted: Vec<SecretKind>,
    /// Bytes of text in the request (the input estimate is based on it).
    pub text_bytes: usize,
    /// The output cap that applies.
    pub max_tokens: u64,
}

/// Limits for one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestLimits {
    /// Most bytes of text (all string values together).
    pub max_text_bytes: usize,
    /// Most output tokens.
    pub max_output_tokens: u64,
}

fn walk(
    value: &mut Value,
    redacted: &mut Vec<SecretKind>,
    text: &mut usize,
) -> Result<(), RequestError> {
    match value {
        Value::String(s) => {
            *text += s.len();
            let (clean, kinds) = redact(s);
            if !kinds.is_empty() {
                redacted.extend(kinds);
                *s = clean;
            }
        }
        Value::Array(items) => {
            for item in items {
                walk(item, redacted, text)?;
            }
        }
        Value::Object(map) => {
            if let Some(kind) = REFUSED_BLOCKS.iter().find(|k| map.contains_key(**k)) {
                return Err(RequestError::Block((*kind).to_owned()));
            }
            for (k, v) in map.iter_mut() {
                if k == "toolUseId"
                    && let Value::String(id) = v
                {
                    *text += id.len();
                    if let Some(kind) = find_secret(id) {
                        redacted.push(kind);
                        *id = stable_id(id);
                    }
                    continue;
                }
                walk(v, redacted, text)?;
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
    Ok(())
}

/// `tooluse_r` and 24 hexadecimal characters of the id's SHA-256.
fn stable_id(id: &str) -> String {
    let hash = digest::digest(&digest::SHA256, id.as_bytes());
    let hex: String = hash.as_ref()[..12]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("tooluse_r{hex}")
}

fn cap_tokens(object: &mut Map<String, Value>, cap: u64) -> Result<u64, RequestError> {
    let config = object
        .entry("inferenceConfig")
        .or_insert_with(|| Value::Object(Map::new()));
    let Value::Object(config) = config else {
        return Err(RequestError::Malformed);
    };
    let asked = match config.get("maxTokens") {
        None => cap,
        Some(v) => v.as_u64().ok_or(RequestError::Malformed)?,
    };
    let max = asked.clamp(1, cap);
    config.insert("maxTokens".to_owned(), Value::from(max));
    Ok(max)
}

/// Check and clean `body`.
///
/// # Errors
/// [`RequestError`] if the request is refused.
pub fn prepare(body: &[u8], limits: RequestLimits) -> Result<Prepared, RequestError> {
    let mut value: Value = serde_json::from_slice(body).map_err(|_| RequestError::Malformed)?;
    let Value::Object(object) = &mut value else {
        return Err(RequestError::Malformed);
    };
    if let Some(field) = object
        .keys()
        .find(|k| !ALLOWED_FIELDS.contains(&k.as_str()))
    {
        return Err(RequestError::Field(field.clone()));
    }
    if !object.get("messages").is_some_and(Value::is_array) {
        return Err(RequestError::Malformed);
    }
    let max_tokens = cap_tokens(object, limits.max_output_tokens)?;
    let mut redacted = Vec::new();
    let mut text_bytes = 0;
    walk(&mut value, &mut redacted, &mut text_bytes)?;
    if text_bytes > limits.max_text_bytes {
        return Err(RequestError::TooLarge);
    }
    let body = serde_json::to_vec(&value).map_err(|_| RequestError::Malformed)?;
    Ok(Prepared {
        body,
        redacted,
        text_bytes,
        max_tokens,
    })
}

/// A cautious estimate of input tokens from bytes of text: three bytes a
/// token, where real text averages about four.
#[must_use]
pub fn estimated_input_tokens(text_bytes: usize) -> u64 {
    u64::try_from(text_bytes.div_ceil(3)).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use proptest::prelude::*;
    use shipsure_domain::secrets::REDACTED;

    use super::*;

    const LIMITS: RequestLimits = RequestLimits {
        max_text_bytes: 1000,
        max_output_tokens: 8192,
    };

    fn key() -> String {
        // Built from parts so secret scanners do not flag the test.
        format!("{}{}", "AKIA", "QWERTYUIOPASDFGH")
    }

    fn json(p: &Prepared) -> Value {
        serde_json::from_slice(&p.body).unwrap()
    }

    #[test]
    fn keys_anywhere_are_redacted_and_the_rest_kept() {
        let body = serde_json::json!({
            "system": [{"text": format!("system {}", key())}],
            "messages": [
                {"role": "user", "content": [{"text": "Lägg till en knapp"}]},
                {"role": "assistant", "content": [{"toolUse": {"toolUseId": "t1", "name": "read",
                    "input": {"path": "x", "note": key()}}}]},
                {"role": "user", "content": [{"toolResult": {"toolUseId": "t1",
                    "content": [{"text": format!("AWS_KEY={}", key())}, {"json": {"k": key()}}]}}]}
            ],
            "toolConfig": {"tools": [{"toolSpec": {"name": "read", "inputSchema": {"json": {"type": "object"}}}}]}
        });
        let p = prepare(body.to_string().as_bytes(), LIMITS).unwrap();
        assert_eq!(p.redacted.len(), 4);
        let out = String::from_utf8(p.body.clone()).unwrap();
        assert!(!out.contains(&key()));
        assert_eq!(out.matches(REDACTED).count(), 4);
        let v = json(&p);
        assert_eq!(v["messages"][0]["content"][0]["text"], "Lägg till en knapp");
        assert_eq!(
            v["messages"][1]["content"][0]["toolUse"]["input"]["path"],
            "x"
        );
        assert_eq!(v["inferenceConfig"]["maxTokens"], 8192);
    }

    #[test]
    fn key_like_tool_ids_are_replaced_the_same_way_on_both_sides() {
        let id = format!("{}{}", "ghp_", "a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6q7R8");
        let plain = "tooluse_short1";
        let body = serde_json::json!({"messages": [
            {"role": "assistant", "content": [
                {"toolUse": {"toolUseId": id, "name": "read", "input": {}}},
                {"toolUse": {"toolUseId": plain, "name": "read", "input": {}}}]},
            {"role": "user", "content": [
                {"toolResult": {"toolUseId": id, "content": [{"text": "ok"}]}},
                {"toolResult": {"toolUseId": plain, "content": [{"text": "ok"}]}}]}
        ]});
        let p = prepare(body.to_string().as_bytes(), LIMITS).unwrap();
        let v = json(&p);
        let call = v["messages"][0]["content"][0]["toolUse"]["toolUseId"]
            .as_str()
            .unwrap();
        let result = v["messages"][1]["content"][0]["toolResult"]["toolUseId"]
            .as_str()
            .unwrap();
        assert_eq!(call, result);
        assert!(call.starts_with("tooluse_r") && call.len() == 33 && call != id);
        assert_eq!(
            v["messages"][0]["content"][1]["toolUse"]["toolUseId"],
            plain
        );
        assert_eq!(p.redacted.len(), 2);
    }

    #[test]
    fn max_tokens_is_capped_or_kept() {
        let ask = |n: Value| {
            let body = serde_json::json!({"messages": [], "inferenceConfig": {"maxTokens": n, "temperature": 0.2}});
            prepare(body.to_string().as_bytes(), LIMITS)
        };
        assert_eq!(ask(Value::from(100_000)).unwrap().max_tokens, 8192);
        let p = ask(Value::from(512)).unwrap();
        assert_eq!(p.max_tokens, 512);
        assert_eq!(json(&p)["inferenceConfig"]["temperature"], 0.2);
        assert_eq!(ask(Value::from(0)).unwrap().max_tokens, 1);
        assert_eq!(ask(Value::from(-1)), Err(RequestError::Malformed));
        assert_eq!(ask(Value::from("many")), Err(RequestError::Malformed));
    }

    #[test]
    fn other_fields_blocks_and_shapes_are_refused() {
        let refused = |v: Value| prepare(v.to_string().as_bytes(), LIMITS).unwrap_err();
        assert_eq!(
            refused(serde_json::json!({"messages": [], "guardrailConfig": {}})),
            RequestError::Field("guardrailConfig".into())
        );
        assert_eq!(
            refused(serde_json::json!({"messages": [], "promptVariables": {}})),
            RequestError::Field("promptVariables".into())
        );
        assert_eq!(
            refused(
                serde_json::json!({"messages": [{"role": "user", "content": [
                {"image": {"format": "png", "source": {"bytes": "AAAA"}}}]}]})
            ),
            RequestError::Block("image".into())
        );
        assert_eq!(
            refused(
                serde_json::json!({"messages": [{"role": "user", "content": [{"toolResult": {
                "toolUseId": "t", "content": [{"document": {}}]}}]}]})
            ),
            RequestError::Block("document".into())
        );
        assert_eq!(
            refused(serde_json::json!({"system": []})),
            RequestError::Malformed
        );
        assert_eq!(refused(serde_json::json!([1])), RequestError::Malformed);
        assert_eq!(
            refused(serde_json::json!({"messages": [], "inferenceConfig": 3})),
            RequestError::Malformed
        );
        assert_eq!(prepare(b"not json", LIMITS), Err(RequestError::Malformed));
        let big = "a".repeat(1001);
        assert_eq!(
            refused(
                serde_json::json!({"messages": [{"role": "user", "content": [{"text": big}]}]})
            ),
            RequestError::TooLarge
        );
    }

    #[test]
    fn input_estimate_is_cautious() {
        assert_eq!(estimated_input_tokens(0), 0);
        assert_eq!(estimated_input_tokens(4), 2);
        assert_eq!(estimated_input_tokens(300_000), 100_000);
    }

    proptest! {
        #[test]
        fn no_key_survives_in_any_message(prefix in "[a-zåäö ]{0,40}", suffix in "[a-z .,]{0,40}") {
            let text = format!("{prefix} {} {suffix}", key());
            let body = serde_json::json!({"messages": [{"role": "user", "content": [{"text": text}]}]});
            let p = prepare(body.to_string().as_bytes(), RequestLimits { max_text_bytes: 10_000, max_output_tokens: 10 }).unwrap();
            prop_assert!(!String::from_utf8(p.body).unwrap().contains(&key()));
            prop_assert!(!p.redacted.is_empty());
        }
    }
}
