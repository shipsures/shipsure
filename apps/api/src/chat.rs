//! The builder's chat, checkpoints, undo and event stream (M1.7, decision
//! 0043). Every route sits under the workspace gate (editors and owners),
//! and every query runs in the workspace's scope under row-level security,
//! so a session of another workspace is simply not found (TM-049).
//!
//! - A message is at most [`MAX_MESSAGE_CHARS`] characters. Key-like text is
//!   refused with `urn:shipsure:problem:secret-in-message` before anything
//!   is stored or logged; only the kind of key is logged (TM-006).
//! - Undo is queued for the worker, which adds a new commit (TM-051).
//! - The event stream (server-sent events) polls the database every
//!   [`POLL`] and sends the session's state, new messages and new
//!   checkpoints. Each person may hold [`MAX_STREAMS_PER_USER`] streams per
//!   API task; a stream ends after [`MAX_STREAM_AGE`] and the browser
//!   reconnects (TM-052).

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use actix_web::{HttpMessage, HttpRequest, HttpResponse, web};
use futures_util::stream;
use serde::{Deserialize, Serialize};
use shipsure_db::{
    chat::{self, CheckpointView, MessageView, PostOutcome, UndoOutcome},
    tenancy::Scope,
};
use shipsure_domain::{
    ids::{BuilderSessionId, CheckpointId, MessageId, UserId},
    secrets::find_secret,
};
use utoipa::{IntoParams, ToSchema};

use crate::{
    AppState,
    problem::{ApiError, Problem},
    routes::WorkspaceAccess,
};

/// Longest accepted message, in characters.
pub const MAX_MESSAGE_CHARS: usize = 16_000;
/// Longest accepted `Idempotency-Key` header.
pub const MAX_IDEMPOTENCY_KEY: usize = 128;
/// Most event streams one person may hold open on one API task.
pub const MAX_STREAMS_PER_USER: u32 = 3;
/// How often a stream looks for news.
pub const POLL: Duration = Duration::from_secs(2);
/// A comment line keeps proxies from closing a quiet stream.
pub const KEEPALIVE: Duration = Duration::from_secs(15);
/// How often an open stream counts as activity for the idle stop.
pub const TOUCH: Duration = Duration::from_secs(30);
/// A stream ends after this; the browser reconnects by itself.
pub const MAX_STREAM_AGE: Duration = Duration::from_secs(30 * 60);
/// Largest page of messages or checkpoints.
pub const MAX_PAGE: i64 = 100;

/// Counts open event streams per person (TM-052).
#[derive(Debug, Default)]
pub struct StreamLimiter {
    open: Mutex<HashMap<String, u32>>,
}

/// One open stream; dropping it frees the place.
#[derive(Debug)]
pub struct StreamGuard {
    limiter: Arc<StreamLimiter>,
    user: String,
}

impl StreamLimiter {
    /// A place for `user`'s new stream, or `None` at the limit.
    #[must_use]
    pub fn acquire(self: &Arc<Self>, user: &UserId) -> Option<StreamGuard> {
        let mut open = self.open.lock().ok()?;
        let n = open.entry(user.to_string()).or_insert(0);
        if *n >= MAX_STREAMS_PER_USER {
            return None;
        }
        *n += 1;
        Some(StreamGuard {
            limiter: Arc::clone(self),
            user: user.to_string(),
        })
    }

    /// Streams `user` holds now.
    #[must_use]
    pub fn open_for(&self, user: &UserId) -> u32 {
        self.open
            .lock()
            .map_or(0, |o| o.get(user.as_str()).copied().unwrap_or(0))
    }
}

impl Drop for StreamGuard {
    fn drop(&mut self) {
        if let Ok(mut open) = self.limiter.open.lock()
            && let Some(n) = open.get_mut(&self.user)
        {
            *n = n.saturating_sub(1);
            if *n == 0 {
                open.remove(&self.user);
            }
        }
    }
}

/// A chat message.
#[derive(Debug, Serialize, ToSchema)]
pub struct Message {
    /// Message id (`msg_…`).
    pub id: String,
    /// `customer`, `agent` or `system`.
    pub author: String,
    /// The text.
    pub content: String,
    /// When it was sent (RFC 3339, UTC).
    pub created_at: String,
}

impl From<MessageView> for Message {
    fn from(m: MessageView) -> Self {
        Self {
            id: m.id.to_string(),
            author: m.author,
            content: m.content,
            created_at: m.created_at,
        }
    }
}

/// A page of messages, oldest first.
#[derive(Debug, Serialize, ToSchema)]
pub struct MessagePage {
    /// The messages.
    pub items: Vec<Message>,
}

/// A checkpoint: a saved state of the app.
#[derive(Debug, Serialize, ToSchema)]
pub struct Checkpoint {
    /// Checkpoint id (`chk_…`).
    pub id: String,
    /// `change`, or `undo` for one that restored an earlier state.
    pub kind: String,
    /// What changed, in plain language; for an undo, what was undone.
    pub summary: String,
    /// For an undo, the checkpoint it undid.
    pub undoes: Option<String>,
    /// When it was saved (RFC 3339, UTC).
    pub created_at: String,
}

impl From<CheckpointView> for Checkpoint {
    fn from(c: CheckpointView) -> Self {
        Self {
            id: c.id.to_string(),
            kind: c.kind,
            summary: c.summary,
            undoes: c.undoes.map(|u| u.to_string()),
            created_at: c.created_at,
        }
    }
}

/// A page of checkpoints, oldest first.
#[derive(Debug, Serialize, ToSchema)]
pub struct CheckpointPage {
    /// The checkpoints.
    pub items: Vec<Checkpoint>,
}

/// A new message.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewMessage {
    /// The text, 1 to 16,000 characters.
    pub content: String,
}

/// Paging.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct After {
    /// Return items after this id.
    pub after: Option<String>,
    /// At most this many (1 to 100, default 100).
    pub limit: Option<i64>,
}

fn access(req: &HttpRequest) -> Result<WorkspaceAccess, ApiError> {
    req.extensions()
        .get::<WorkspaceAccess>()
        .cloned()
        .ok_or(ApiError::Forbidden)
}

fn unavailable(error: shipsure_db::DbError) -> ApiError {
    tracing::warn!(%error, "chat query failed");
    ApiError::Unavailable
}

fn session_id(id: &str) -> Result<BuilderSessionId, ApiError> {
    BuilderSessionId::parse(id).map_err(|_| ApiError::NotFound)
}

fn limit(after: &After) -> Result<i64, ApiError> {
    match after.limit {
        None => Ok(MAX_PAGE),
        Some(n) if (1..=MAX_PAGE).contains(&n) => Ok(n),
        Some(_) => Err(ApiError::BadRequest),
    }
}

fn idempotency_key(req: &HttpRequest) -> Result<Option<String>, ApiError> {
    let Some(value) = req.headers().get("idempotency-key") else {
        return Ok(None);
    };
    let key = value.to_str().map_err(|_| ApiError::BadRequest)?;
    if key.is_empty()
        || key.len() > MAX_IDEMPOTENCY_KEY
        || !key.bytes().all(|b| b.is_ascii_graphic())
    {
        return Err(ApiError::BadRequest);
    }
    Ok(Some(key.to_owned()))
}

/// Check a message: length, control characters and key-like text. Returns
/// the trimmed text.
///
/// # Errors
/// [`ApiError::MessageTooLong`], [`ApiError::BadRequest`] or
/// [`ApiError::SecretInMessage`].
pub fn checked_message(content: &str) -> Result<&str, ApiError> {
    let text = content.trim();
    if text.is_empty() {
        return Err(ApiError::BadRequest);
    }
    if text.chars().count() > MAX_MESSAGE_CHARS {
        return Err(ApiError::MessageTooLong);
    }
    if text
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\r' && c != '\t')
    {
        return Err(ApiError::BadRequest);
    }
    if let Some(kind) = find_secret(text) {
        // The kind only: never the text (TM-006).
        tracing::warn!(kind = kind.as_str(), "message with key-like text refused");
        return Err(ApiError::SecretInMessage);
    }
    Ok(text)
}

/// Send a message in an active session (editors and owners). Key-like text
/// is refused and not stored. Send an `Idempotency-Key` header to make
/// retries safe.
#[utoipa::path(post, path = "/v1/workspaces/{workspace_id}/sessions/{session_id}/messages", tag = "sessions",
    request_body = NewMessage,
    params(("workspace_id" = String, Path, description = "Workspace id"),
           ("session_id" = String, Path, description = "Session id"),
           ("Idempotency-Key" = Option<String>, Header, description = "Up to 128 visible ASCII characters; a retry with the same key returns the first message")),
    security(("bearer" = [])),
    responses(
        (status = 201, description = "Stored", body = Message),
        (status = 200, description = "Replayed: stored earlier with the same key", body = Message),
        (status = 400, description = "Empty or invalid text or key, or longer than 16,000 characters (`urn:shipsure:problem:message-too-long`)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Not an editor or owner of this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such session in this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The session has ended (`urn:shipsure:problem:not-ready`)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The text looks like a key or password (`urn:shipsure:problem:secret-in-message`); nothing was stored", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn post_message(
    state: web::Data<AppState>,
    req: HttpRequest,
    path: web::Path<(String, String)>,
    body: web::Json<NewMessage>,
) -> Result<HttpResponse, ApiError> {
    let access = access(&req)?;
    let id = session_id(&path.1)?;
    let text = checked_message(&body.content)?;
    let key = idempotency_key(&req)?;
    match chat::post_message(
        &state.db,
        &access.user,
        &access.workspace,
        &id,
        text,
        key.as_deref(),
    )
    .await
    .map_err(unavailable)?
    {
        PostOutcome::Posted(m) => {
            tracing::info!(session_id = %id, message_id = %m.id, chars = text.chars().count(), "message stored");
            Ok(HttpResponse::Created().json(Message::from(m)))
        }
        PostOutcome::Replayed(m) => Ok(HttpResponse::Ok().json(Message::from(m))),
        PostOutcome::NoSession => Err(ApiError::NotFound),
        PostOutcome::NotActive => Err(ApiError::NotReady),
    }
}

/// A session's messages, oldest first (editors and owners).
#[utoipa::path(get, path = "/v1/workspaces/{workspace_id}/sessions/{session_id}/messages", tag = "sessions",
    params(("workspace_id" = String, Path, description = "Workspace id"),
           ("session_id" = String, Path, description = "Session id"), After),
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Messages", body = MessagePage),
        (status = 400, description = "Invalid paging", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Not an editor or owner of this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such session in this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn list_messages(
    state: web::Data<AppState>,
    req: HttpRequest,
    path: web::Path<(String, String)>,
    query: web::Query<After>,
) -> Result<HttpResponse, ApiError> {
    let access = access(&req)?;
    let id = session_id(&path.1)?;
    let limit = limit(&query)?;
    let after = query
        .after
        .as_deref()
        .map(MessageId::parse)
        .transpose()
        .map_err(|_| ApiError::BadRequest)?;
    let scope = Scope::member(&access.user, &access.workspace);
    let items = chat::list_messages(&state.db, &scope, &id, after.as_ref(), limit)
        .await
        .map_err(unavailable)?
        .ok_or(ApiError::NotFound)?;
    Ok(HttpResponse::Ok().json(MessagePage {
        items: items.into_iter().map(Message::from).collect(),
    }))
}

/// A session's checkpoints, oldest first (editors and owners).
#[utoipa::path(get, path = "/v1/workspaces/{workspace_id}/sessions/{session_id}/checkpoints", tag = "sessions",
    params(("workspace_id" = String, Path, description = "Workspace id"),
           ("session_id" = String, Path, description = "Session id"), After),
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Checkpoints", body = CheckpointPage),
        (status = 400, description = "Invalid paging", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Not an editor or owner of this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such session in this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn list_checkpoints(
    state: web::Data<AppState>,
    req: HttpRequest,
    path: web::Path<(String, String)>,
    query: web::Query<After>,
) -> Result<HttpResponse, ApiError> {
    let access = access(&req)?;
    let id = session_id(&path.1)?;
    let limit = limit(&query)?;
    let after = query
        .after
        .as_deref()
        .map(CheckpointId::parse)
        .transpose()
        .map_err(|_| ApiError::BadRequest)?;
    let scope = Scope::member(&access.user, &access.workspace);
    let items = chat::list_checkpoints(&state.db, &scope, &id, after.as_ref(), limit)
        .await
        .map_err(unavailable)?
        .ok_or(ApiError::NotFound)?;
    Ok(HttpResponse::Ok().json(CheckpointPage {
        items: items.into_iter().map(Checkpoint::from).collect(),
    }))
}

/// Undo a checkpoint: the app goes back to how it was before it (editors
/// and owners). A new checkpoint records the undo; nothing is deleted.
/// Repeating an undo changes nothing more.
#[utoipa::path(post, path = "/v1/workspaces/{workspace_id}/sessions/{session_id}/checkpoints/{checkpoint_id}/undo", tag = "sessions",
    params(("workspace_id" = String, Path, description = "Workspace id"),
           ("session_id" = String, Path, description = "Session id"),
           ("checkpoint_id" = String, Path, description = "Checkpoint id")),
    security(("bearer" = [])),
    responses(
        (status = 202, description = "Undoing"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Not an editor or owner of this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such session or checkpoint in this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The session has ended (`urn:shipsure:problem:not-ready`)", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn undo(
    state: web::Data<AppState>,
    req: HttpRequest,
    path: web::Path<(String, String, String)>,
) -> Result<HttpResponse, ApiError> {
    let access = access(&req)?;
    let id = session_id(&path.1)?;
    let checkpoint = CheckpointId::parse(&path.2).map_err(|_| ApiError::NotFound)?;
    match chat::request_undo(&state.db, &access.user, &access.workspace, &id, &checkpoint)
        .await
        .map_err(unavailable)?
    {
        UndoOutcome::Queued => {
            tracing::info!(session_id = %id, checkpoint_id = %checkpoint, "undo requested");
            Ok(HttpResponse::Accepted().finish())
        }
        UndoOutcome::NoSession | UndoOutcome::NoCheckpoint => Err(ApiError::NotFound),
        UndoOutcome::NotActive => Err(ApiError::NotReady),
    }
}

/// The session's state on the stream.
#[derive(Debug, Serialize, PartialEq, Eq, Clone)]
struct SessionEvent {
    state: String,
    stop_reason: Option<String>,
}

/// What the agent is doing now (decision 0052); `kind` is `null` when it
/// is not working on a request.
#[derive(Debug, Serialize, PartialEq, Eq, Clone)]
struct ActivityEvent {
    kind: Option<String>,
    since: Option<String>,
}

impl From<Option<chat::Activity>> for ActivityEvent {
    fn from(a: Option<chat::Activity>) -> Self {
        match a {
            Some(a) => Self {
                kind: Some(a.kind),
                since: Some(a.since),
            },
            None => Self {
                kind: None,
                since: None,
            },
        }
    }
}

/// One server-sent event.
fn event(name: &str, data: &impl Serialize) -> String {
    let json = serde_json::to_string(data).unwrap_or_else(|_| "null".to_owned());
    format!("event: {name}\ndata: {json}\n\n")
}

struct Stream {
    state: web::Data<AppState>,
    scope: Scope,
    session: BuilderSessionId,
    last_message: Option<MessageId>,
    last_checkpoint: Option<CheckpointId>,
    last_session: Option<SessionEvent>,
    last_activity: Option<ActivityEvent>,
    started: Instant,
    last_sent: Instant,
    last_touch: Instant,
    first: bool,
    done: bool,
    _guard: StreamGuard,
}

impl Stream {
    /// The next chunk to send, or `None` to end the stream.
    async fn next(&mut self) -> Option<String> {
        if self.done || self.started.elapsed() >= MAX_STREAM_AGE {
            return None;
        }
        loop {
            if !self.first {
                tokio::time::sleep(POLL).await;
            }
            self.first = false;
            let touch = self.last_touch.elapsed() >= TOUCH;
            let snap = match chat::snapshot(
                &self.state.db,
                &self.scope,
                &self.session,
                self.last_message.as_ref(),
                self.last_checkpoint.as_ref(),
                touch,
            )
            .await
            {
                Ok(Some(s)) => s,
                Ok(None) => return None,
                Err(error) => {
                    tracing::warn!(%error, "event stream query failed");
                    return None;
                }
            };
            if touch {
                self.last_touch = Instant::now();
            }
            let mut out = String::new();
            let now = SessionEvent {
                state: snap.session.state.clone(),
                stop_reason: snap.session.stop_reason.clone(),
            };
            if self.last_session.as_ref() != Some(&now) {
                out.push_str(&event("session", &now));
                self.last_session = Some(now.clone());
            }
            let activity = ActivityEvent::from(snap.activity);
            if self.last_activity.as_ref() != Some(&activity) {
                out.push_str(&event("activity", &activity));
                self.last_activity = Some(activity);
            }
            for m in snap.messages {
                self.last_message = Some(m.id.clone());
                out.push_str(&event("message", &Message::from(m)));
            }
            for c in snap.checkpoints {
                self.last_checkpoint = Some(c.id.clone());
                out.push_str(&event("checkpoint", &Checkpoint::from(c)));
            }
            if now.state == "stopped" || now.state == "failed" {
                self.done = true;
            }
            if !out.is_empty() {
                self.last_sent = Instant::now();
                return Some(out);
            }
            if self.last_sent.elapsed() >= KEEPALIVE {
                self.last_sent = Instant::now();
                return Some(": keepalive\n\n".to_owned());
            }
            if self.started.elapsed() >= MAX_STREAM_AGE {
                return None;
            }
        }
    }
}

/// Live updates for the builder (editors and owners), as server-sent
/// events: `session` (state and stop reason), `activity` (what the agent
/// is doing now, decision 0052), `message` and `checkpoint`.
/// The first events repeat the current state; a reconnecting browser drops
/// what it already has by id. An open stream keeps the sandbox from the
/// idle stop.
#[utoipa::path(get, path = "/v1/workspaces/{workspace_id}/sessions/{session_id}/events", tag = "sessions",
    params(("workspace_id" = String, Path, description = "Workspace id"),
           ("session_id" = String, Path, description = "Session id")),
    security(("bearer" = [])),
    responses(
        (status = 200, description = "An event stream (`text/event-stream`)", content_type = "text/event-stream", body = String),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Not an editor or owner of this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such session in this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached, or too many open streams", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn events(
    state: web::Data<AppState>,
    req: HttpRequest,
    path: web::Path<(String, String)>,
) -> Result<HttpResponse, ApiError> {
    let access = access(&req)?;
    let id = session_id(&path.1)?;
    let scope = Scope::member(&access.user, &access.workspace);
    // Refuse an unknown session before taking a place.
    chat::snapshot(&state.db, &scope, &id, None, None, false)
        .await
        .map_err(unavailable)?
        .ok_or(ApiError::NotFound)?;
    let guard = state
        .streams
        .acquire(&access.user)
        .ok_or(ApiError::TooManyRequests)?;
    let now = Instant::now();
    let s = Stream {
        state: state.clone(),
        scope,
        session: id,
        last_message: None,
        last_checkpoint: None,
        last_session: None,
        last_activity: None,
        started: now,
        last_sent: now,
        last_touch: now.checked_sub(TOUCH).unwrap_or(now),
        first: true,
        done: false,
        _guard: guard,
    };
    let body = stream::unfold(s, |mut s| async move {
        s.next()
            .await
            .map(|chunk| (Ok::<_, actix_web::Error>(web::Bytes::from(chunk)), s))
    });
    Ok(HttpResponse::Ok()
        .insert_header(("content-type", "text/event-stream"))
        .insert_header(("cache-control", "no-store"))
        .insert_header(("x-accel-buffering", "no"))
        .streaming(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_checked_before_anything_else() {
        assert_eq!(checked_message("  Hej!  ").ok(), Some("Hej!"));
        assert!(matches!(checked_message("   "), Err(ApiError::BadRequest)));
        assert!(matches!(
            checked_message(&"a".repeat(MAX_MESSAGE_CHARS + 1)),
            Err(ApiError::MessageTooLong)
        ));
        assert!(checked_message(&"ä".repeat(MAX_MESSAGE_CHARS)).is_ok());
        assert!(matches!(
            checked_message("bell \u{7} here"),
            Err(ApiError::BadRequest)
        ));
        let key = ["gh", "p_", "abcdefghijklmnopqrstuvwxyz0123456789"].concat();
        assert!(matches!(
            checked_message(&format!("min nyckel {key}")),
            Err(ApiError::SecretInMessage)
        ));
    }

    #[test]
    fn streams_are_limited_per_person_and_freed_on_drop() {
        let limiter = Arc::new(StreamLimiter::default());
        let alice = UserId::from_u128(1);
        let bob = UserId::from_u128(2);
        let held: Vec<_> = (0..MAX_STREAMS_PER_USER)
            .map(|_| limiter.acquire(&alice).expect("place"))
            .collect();
        assert!(limiter.acquire(&alice).is_none());
        assert!(limiter.acquire(&bob).is_some());
        drop(held);
        assert_eq!(limiter.open_for(&alice), 0);
        assert!(limiter.acquire(&alice).is_some());
    }

    #[test]
    fn events_are_server_sent_event_frames() {
        let e = event(
            "session",
            &SessionEvent {
                state: "running".to_owned(),
                stop_reason: None,
            },
        );
        assert_eq!(
            e,
            "event: session\ndata: {\"state\":\"running\",\"stop_reason\":null}\n\n"
        );
        let idle = event("activity", &ActivityEvent::from(None));
        assert_eq!(
            idle,
            "event: activity\ndata: {\"kind\":null,\"since\":null}\n\n"
        );
        let busy = event(
            "activity",
            &ActivityEvent::from(Some(chat::Activity {
                kind: "reading".to_owned(),
                since: "2026-12-27T18:00:00Z".to_owned(),
            })),
        );
        assert_eq!(
            busy,
            "event: activity\ndata: {\"kind\":\"reading\",\"since\":\"2026-12-27T18:00:00Z\"}\n\n"
        );
    }
}
