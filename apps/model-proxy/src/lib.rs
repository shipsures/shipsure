//! The model proxy (decision 0045; TM-006, TM-015, TM-025). Sandboxes reach
//! it through the egress proxy and its own CloudFront address. Every route
//! but the health checks needs the session's credential as a bearer token,
//! and the session must still be starting or running.
//!
//! - `POST /v1/bedrock/model/agent/converse` and `…/converse-stream`: a
//!   model call in Bedrock's Converse format. The request is checked and
//!   redacted ([`converse`]), the budgets are checked against its worst
//!   case ([`budget`]), and the usage is recorded after the answer.
//! - `GET /v1/session/messages?after=`: the chat, for the runner.
//! - `POST /v1/session/messages`: the agent's reply, redacted, stored.
//! - `POST /v1/session/checkpoints`: a pushed commit and its summaries,
//!   queued for the worker to check and record.
//! - `POST /v1/session/git-token`: forwarded to the worker, which checks the
//!   credential again and mints a short GitHub token.
//!
//! Logs carry ids, the model, token counts, cost and outcomes, never
//! content.
#![forbid(unsafe_code)]

pub mod budget;
pub mod converse;

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use actix_web::{
    HttpRequest, HttpResponse,
    http::{StatusCode, header},
    web,
};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use shipsure_db::{
    PgPool,
    chat::{MessageView, PostOutcome},
    model::{self as db, ModelUsage, ReportedCheckpoint},
};
use shipsure_domain::{
    ids::{BuilderSessionId, MessageId, WorkspaceId},
    model::{AGENT_MODEL_ALIAS, ModelKeys},
    secrets::redact,
};
use shipsure_providers::{ModelError, Models, TokenUsage};
use shipsure_telemetry::metrics::ModelProxyMetrics;

use crate::{
    budget::{Budgets, Limit, Price},
    converse::{Prepared, RequestError, RequestLimits, estimated_input_tokens, prepare},
};

/// Largest request body (decision 0045 §4).
pub const MAX_BODY_BYTES: usize = 1024 * 1024;
/// Most characters in an agent message (the database allows 16,000).
pub const MAX_AGENT_MESSAGE_CHARS: usize = 16_000;
/// Most messages returned at once.
pub const MAX_MESSAGES: i64 = 100;
/// Most characters in a checkpoint's summary for the customer.
pub const MAX_SUMMARY_CHARS: usize = 200;
/// Most characters in a checkpoint's technical summary.
pub const MAX_TECHNICAL_SUMMARY_CHARS: usize = 2000;
/// How long a database check may take before the call is refused.
pub const DB_TIMEOUT: Duration = Duration::from_secs(3);

/// The User-Agent on the proxy's own calls to the worker.
pub const USER_AGENT: &str = concat!("shipsure-model-proxy/", env!("CARGO_PKG_VERSION"));

const FORWARDED_FOR: &str = "x-forwarded-for";
const MAX_FORWARDED_FOR_BYTES: usize = 1024;

/// The proxy's settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The proxy's host name (its CloudFront distribution's); requests for
    /// any other host are refused.
    pub host: String,
    /// The model the alias `agent` maps to.
    pub model_id: String,
    /// Its price.
    pub price: Price,
    /// The spend limits.
    pub budgets: Budgets,
    /// The per-request limits.
    pub limits: RequestLimits,
    /// The worker's internal git-token address.
    pub worker_git_token_url: String,
}

/// Everything the proxy needs.
pub struct Proxy<M> {
    /// Settings.
    pub settings: Settings,
    /// Checks credentials.
    pub keys: ModelKeys,
    /// The database, as the application role.
    pub db: PgPool,
    /// Calls models.
    pub models: M,
    /// Calls the worker.
    pub client: reqwest::Client,
    /// Instruments.
    pub metrics: ModelProxyMetrics,
}

impl<M> std::fmt::Debug for Proxy<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Proxy")
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// RFC 9457 problem details; never internals.
#[derive(Debug, Serialize)]
struct Problem<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    title: &'a str,
    status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    limit: Option<&'a str>,
}

fn problem(status: StatusCode, kind: &str, title: &str) -> HttpResponse {
    problem_with(status, kind, title, None)
}

fn problem_with(status: StatusCode, kind: &str, title: &str, limit: Option<&str>) -> HttpResponse {
    HttpResponse::build(status)
        .content_type("application/problem+json")
        .json(Problem {
            kind,
            title,
            status: status.as_u16(),
            limit,
        })
}

fn unauthorized() -> HttpResponse {
    problem(
        StatusCode::UNAUTHORIZED,
        "urn:shipsure:problem:unauthorized",
        "A valid session credential is required",
    )
}

fn unavailable() -> HttpResponse {
    problem(
        StatusCode::SERVICE_UNAVAILABLE,
        "urn:shipsure:problem:unavailable",
        "Try again shortly",
    )
}

fn bad_request(title: &str) -> HttpResponse {
    problem(
        StatusCode::BAD_REQUEST,
        "urn:shipsure:problem:bad-request",
        title,
    )
}

/// A response refusing the request (boxed: responses are large).
type Refusal = Box<HttpResponse>;

/// A verified, active session.
#[derive(Debug, Clone)]
pub struct Caller {
    /// The session.
    pub session: BuilderSessionId,
    /// Its workspace.
    pub workspace: WorkspaceId,
    /// The credential, to forward to the worker.
    token: String,
}

fn bearer(req: &HttpRequest) -> Option<&str> {
    req.headers()
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
}

impl<M: Models> Proxy<M> {
    /// Check host, credential and session. `Err` is the response to send.
    async fn caller(&self, req: &HttpRequest) -> Result<Caller, Refusal> {
        // The Host header itself (CloudFront passes the viewer's), not a
        // forwarded header a client could set.
        let host = req
            .headers()
            .get(header::HOST)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if host != self.settings.host {
            self.metrics.refused("host");
            return Err(Box::new(problem(
                StatusCode::MISDIRECTED_REQUEST,
                "urn:shipsure:problem:wrong-host",
                "Wrong host",
            )));
        }
        let Some(token) = bearer(req) else {
            self.metrics.refused("credential");
            return Err(Box::new(unauthorized()));
        };
        let Ok(grant) = self.keys.verify(token, now()) else {
            self.metrics.refused("credential");
            return Err(Box::new(unauthorized()));
        };
        let (Ok(session), Ok(workspace)) = (
            BuilderSessionId::parse(&grant.session),
            WorkspaceId::parse(&grant.workspace),
        ) else {
            self.metrics.refused("credential");
            return Err(Box::new(unauthorized()));
        };
        let found = tokio::time::timeout(DB_TIMEOUT, db::session(&self.db, &workspace, &session))
            .await
            .map_err(|_| "timed out".to_owned())
            .and_then(|r| r.map_err(|e| e.to_string()));
        match found {
            Ok(Some(s)) if s.active() => Ok(Caller {
                session,
                workspace,
                token: token.to_owned(),
            }),
            Ok(_) => {
                self.metrics.refused("session_ended");
                Err(Box::new(unauthorized()))
            }
            Err(error) => {
                tracing::error!(session_id = %grant.session, %error, "session check failed");
                self.metrics.refused("db");
                Err(Box::new(unavailable()))
            }
        }
    }

    /// Check the budgets against `worst_case`. `Err` is the response.
    async fn within_budget(&self, caller: &Caller, worst_case: u64) -> Result<(), Refusal> {
        let since = budget::month_start(now());
        let spend = tokio::time::timeout(
            DB_TIMEOUT,
            db::spend(&self.db, &caller.workspace, &caller.session, &since),
        )
        .await
        .map_err(|_| "timed out".to_owned())
        .and_then(|r| r.map_err(|e| e.to_string()));
        let spend = match spend {
            Ok(s) => s,
            Err(error) => {
                // Fail closed (0045 §6).
                tracing::error!(session_id = %caller.session, %error, "spend check failed");
                self.metrics.refused("db");
                return Err(Box::new(unavailable()));
            }
        };
        let platform = u64::try_from(spend.platform.max(0)).unwrap_or(0);
        self.metrics.platform_spend(platform);
        // The 80 % alarm reads this field through a log metric filter
        // (alarms on OTLP metrics are not documented by AWS; decision 0031).
        tracing::info!(
            platform_spend_usd_micro = platform,
            platform_cap_usd_micro = self.settings.budgets.platform,
            "model budget checked"
        );
        match self.settings.budgets.exceeded(spend, worst_case) {
            None => Ok(()),
            Some(limit) => {
                tracing::warn!(session_id = %caller.session, workspace_id = %caller.workspace,
                    limit = limit.as_str(), "model budget exhausted");
                self.metrics.refused(match limit {
                    Limit::Session => "budget_session",
                    Limit::Workspace => "budget_workspace",
                    Limit::Platform => "budget_platform",
                });
                Err(Box::new(problem_with(
                    StatusCode::TOO_MANY_REQUESTS,
                    "urn:shipsure:problem:model-budget-exhausted",
                    "The AI budget is used up",
                    Some(limit.as_str()),
                )))
            }
        }
    }
}

/// Records one call's usage, once. If the answer ends without reporting
/// usage, or the caller goes away, the worst case is recorded instead:
/// the model service may have billed it.
struct Meter {
    db: PgPool,
    workspace: WorkspaceId,
    session: BuilderSessionId,
    price: Price,
    metrics: ModelProxyMetrics,
    worst_case: TokenUsage,
    recorded: AtomicBool,
}

impl Meter {
    async fn record(&self, usage: TokenUsage) {
        if self.recorded.swap(true, Ordering::SeqCst) {
            return;
        }
        record(
            self.db.clone(),
            self.workspace.clone(),
            self.session.clone(),
            self.price,
            self.metrics.clone(),
            usage,
        )
        .await;
    }

    /// Nothing was billed (the model service refused the call).
    fn nothing(&self) {
        self.recorded.store(true, Ordering::SeqCst);
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        if !self.recorded.swap(true, Ordering::SeqCst) {
            tracing::warn!(session_id = %self.session, "answer ended without usage; recording the worst case");
            let fut = record(
                self.db.clone(),
                self.workspace.clone(),
                self.session.clone(),
                self.price,
                self.metrics.clone(),
                self.worst_case,
            );
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                handle.spawn(fut);
            }
        }
    }
}

async fn record(
    pool: PgPool,
    workspace: WorkspaceId,
    session: BuilderSessionId,
    price: Price,
    metrics: ModelProxyMetrics,
    usage: TokenUsage,
) {
    let (input_cost, output_cost) = price.cost(usage);
    let as_i64 = |n: u64| i64::try_from(n).unwrap_or(i64::MAX);
    let result = db::record_usage(
        &pool,
        &workspace,
        &session,
        ModelUsage {
            input_tokens: as_i64(usage.input),
            output_tokens: as_i64(usage.output),
            input_cost: as_i64(input_cost),
            output_cost: as_i64(output_cost),
        },
    )
    .await;
    metrics.usage(usage.input, usage.output, input_cost + output_cost);
    match result {
        Ok(()) => tracing::info!(
            session_id = %session, workspace_id = %workspace,
            input_tokens = usage.input, output_tokens = usage.output,
            cost_usd_micro = input_cost + output_cost, "model usage recorded"
        ),
        Err(error) => tracing::error!(
            session_id = %session, workspace_id = %workspace, %error,
            input_tokens = usage.input, output_tokens = usage.output,
            "model usage could not be recorded"
        ),
    }
}

/// Check, redact and budget a model call. `Err` is the response.
async fn admit<M: Models>(
    proxy: &Proxy<M>,
    req: &HttpRequest,
    model: &str,
    body: &[u8],
) -> Result<(Caller, Prepared, Meter), Refusal> {
    let caller = proxy.caller(req).await?;
    if model != AGENT_MODEL_ALIAS {
        proxy.metrics.refused("model");
        return Err(Box::new(problem(
            StatusCode::NOT_FOUND,
            "urn:shipsure:problem:not-found",
            "No such model",
        )));
    }
    let prepared = match prepare(body, proxy.settings.limits) {
        Ok(p) => p,
        Err(e) => {
            proxy.metrics.refused(match e {
                RequestError::TooLarge => "too_large",
                _ => "malformed",
            });
            return Err(Box::new(if e == RequestError::TooLarge {
                problem(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "urn:shipsure:problem:too-large",
                    "The request is too large",
                )
            } else {
                bad_request(&e.to_string())
            }));
        }
    };
    for kind in &prepared.redacted {
        proxy.metrics.redacted(kind.as_str());
    }
    if !prepared.redacted.is_empty() {
        tracing::warn!(session_id = %caller.session, count = prepared.redacted.len(),
            "key-like text removed before a model call");
    }
    let worst_case = TokenUsage {
        input: estimated_input_tokens(prepared.text_bytes),
        output: prepared.max_tokens,
    };
    let (i, o) = proxy.settings.price.cost(worst_case);
    proxy.within_budget(&caller, i + o).await?;
    let meter = Meter {
        db: proxy.db.clone(),
        workspace: caller.workspace.clone(),
        session: caller.session.clone(),
        price: proxy.settings.price,
        metrics: proxy.metrics.clone(),
        worst_case,
        recorded: AtomicBool::new(false),
    };
    Ok((caller, prepared, meter))
}

fn model_failure(
    proxy_metrics: &ModelProxyMetrics,
    e: &ModelError,
    started: Instant,
) -> HttpResponse {
    tracing::error!(error = %e, "model call failed");
    proxy_metrics.call("unavailable", started.elapsed());
    problem(
        StatusCode::BAD_GATEWAY,
        "urn:shipsure:problem:model-unavailable",
        "The AI model could not be reached",
    )
}

fn status_of(code: u16) -> StatusCode {
    StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_GATEWAY)
}

async fn converse_route<M: Models + 'static>(
    proxy: web::Data<Proxy<M>>,
    req: HttpRequest,
    path: web::Path<String>,
    body: web::Bytes,
) -> HttpResponse {
    let (caller, prepared, meter) = match admit(&proxy, &req, &path, &body).await {
        Ok(a) => a,
        Err(res) => return *res,
    };
    let started = Instant::now();
    let reply = match proxy
        .models
        .converse(&proxy.settings.model_id, prepared.body)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            // The call may have reached the model: the meter records the
            // worst case when it is dropped.
            return model_failure(&proxy.metrics, &e, started);
        }
    };
    if reply.status == 200 {
        meter.record(reply.usage.unwrap_or(meter.worst_case)).await;
        proxy.metrics.call("ok", started.elapsed());
    } else {
        meter.nothing();
        tracing::warn!(session_id = %caller.session, status = reply.status, "model refused the call");
        proxy.metrics.call("model_error", started.elapsed());
    }
    HttpResponse::build(status_of(reply.status))
        .content_type(reply.content_type)
        .body(reply.body)
}

async fn converse_stream_route<M: Models + 'static>(
    proxy: web::Data<Proxy<M>>,
    req: HttpRequest,
    path: web::Path<String>,
    body: web::Bytes,
) -> HttpResponse {
    let (caller, prepared, meter) = match admit(&proxy, &req, &path, &body).await {
        Ok(a) => a,
        Err(res) => return *res,
    };
    let started = Instant::now();
    let reply = match proxy
        .models
        .converse_stream(&proxy.settings.model_id, prepared.body)
        .await
    {
        Ok(r) => r,
        Err(e) => return model_failure(&proxy.metrics, &e, started),
    };
    if reply.status != 200 {
        meter.nothing();
        tracing::warn!(session_id = %caller.session, status = reply.status, "model refused the call");
        proxy.metrics.call("model_error", started.elapsed());
    }
    let meter = Arc::new(meter);
    let metrics = proxy.metrics.clone();
    let ended = Arc::new(AtomicBool::new(false));
    let body = reply.chunks.then(move |item| {
        let meter = Arc::clone(&meter);
        let metrics = metrics.clone();
        let ended = Arc::clone(&ended);
        async move {
            match item {
                Ok(chunk) => {
                    if let Some(usage) = chunk.usage {
                        meter.record(usage).await;
                        if !ended.swap(true, Ordering::SeqCst) {
                            metrics.call("ok", started.elapsed());
                        }
                    }
                    Ok::<_, actix_web::Error>(web::Bytes::from(chunk.bytes))
                }
                Err(e) => {
                    tracing::error!(error = %e, "model stream failed");
                    if !ended.swap(true, Ordering::SeqCst) {
                        metrics.call("stream_error", started.elapsed());
                    }
                    Err(actix_web::error::ErrorBadGateway("stream"))
                }
            }
        }
    });
    HttpResponse::build(status_of(reply.status))
        .content_type(reply.content_type)
        .streaming(body)
}

/// `GET /v1/session/messages` query.
#[derive(Debug, Deserialize)]
pub struct After {
    /// Only messages after this one.
    pub after: Option<String>,
}

/// A message as the runner sees it.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Message {
    /// Its id.
    pub id: String,
    /// `customer` or `agent`.
    pub author: String,
    /// The text.
    pub content: String,
    /// RFC 3339.
    pub created_at: String,
}

impl From<MessageView> for Message {
    fn from(m: MessageView) -> Self {
        Self {
            id: m.id.as_str().to_owned(),
            author: m.author,
            content: m.content,
            created_at: m.created_at,
        }
    }
}

async fn list_messages<M: Models + 'static>(
    proxy: web::Data<Proxy<M>>,
    req: HttpRequest,
    query: web::Query<After>,
) -> HttpResponse {
    let caller = match proxy.caller(&req).await {
        Ok(c) => c,
        Err(res) => return *res,
    };
    let after = match query.after.as_deref().map(MessageId::parse).transpose() {
        Ok(a) => a,
        Err(_) => return bad_request("Bad message id"),
    };
    match db::messages(
        &proxy.db,
        &caller.workspace,
        &caller.session,
        after.as_ref(),
        MAX_MESSAGES,
    )
    .await
    {
        Ok(Some(list)) => {
            HttpResponse::Ok().json(list.into_iter().map(Message::from).collect::<Vec<_>>())
        }
        Ok(None) => unauthorized(),
        Err(error) => {
            tracing::error!(%error, "messages could not be read");
            unavailable()
        }
    }
}

/// `POST /v1/session/messages` body.
#[derive(Debug, Deserialize)]
pub struct NewMessage {
    /// The text.
    pub content: String,
    /// The runner's idempotency key.
    pub client_key: String,
}

async fn post_message<M: Models + 'static>(
    proxy: web::Data<Proxy<M>>,
    req: HttpRequest,
    body: web::Bytes,
) -> HttpResponse {
    // The credential first: nothing about the body is answered before it.
    let caller = match proxy.caller(&req).await {
        Ok(c) => c,
        Err(res) => return *res,
    };
    let Ok(body) = serde_json::from_slice::<NewMessage>(&body) else {
        return bad_request("Bad request");
    };
    let text = body.content.trim();
    let key = body.client_key.as_str();
    if text.is_empty()
        || text.chars().count() > MAX_AGENT_MESSAGE_CHARS
        || key.is_empty()
        || key.len() > 128
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return bad_request("Bad message");
    }
    // The model's answer is checked like its input (0045 §5): a key is
    // removed before the text is stored.
    let (clean, kinds) = redact(text);
    for kind in &kinds {
        proxy.metrics.redacted(kind.as_str());
    }
    match db::post_agent_message(&proxy.db, &caller.workspace, &caller.session, &clean, key).await {
        Ok(PostOutcome::Posted(m)) => HttpResponse::Created().json(Message::from(m)),
        Ok(PostOutcome::Replayed(m)) => HttpResponse::Ok().json(Message::from(m)),
        Ok(PostOutcome::NoSession | PostOutcome::NotActive) => unauthorized(),
        Err(error) => {
            tracing::error!(%error, "message could not be stored");
            unavailable()
        }
    }
}

/// `POST /v1/session/checkpoints` body.
#[derive(Debug, Deserialize)]
pub struct NewCheckpoint {
    /// The pushed commit, 40 lowercase hexadecimal characters.
    pub commit: String,
    /// For the customer, plain language.
    pub summary: String,
    /// For a reviewer.
    pub technical_summary: String,
}

/// Whether `text` is a checkpoint summary: 1 to `max` characters, no
/// control characters, no key.
fn summary_ok(text: &str, max: usize) -> bool {
    let n = text.chars().count();
    (1..=max).contains(&n)
        && !text.chars().any(|c| c.is_control() && c != '\n')
        && shipsure_domain::secrets::find_secret(text).is_none()
}

async fn post_checkpoint<M: Models + 'static>(
    proxy: web::Data<Proxy<M>>,
    req: HttpRequest,
    body: web::Bytes,
) -> HttpResponse {
    // The credential first: nothing about the body is answered before it.
    let caller = match proxy.caller(&req).await {
        Ok(c) => c,
        Err(res) => return *res,
    };
    let Ok(body) = serde_json::from_slice::<NewCheckpoint>(&body) else {
        return bad_request("Bad request");
    };
    let summary = body.summary.trim();
    let technical = body.technical_summary.trim();
    if body.commit.len() != 40
        || !body
            .commit
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || !summary_ok(summary, MAX_SUMMARY_CHARS)
        || !summary_ok(technical, MAX_TECHNICAL_SUMMARY_CHARS)
    {
        return bad_request("Bad checkpoint");
    }
    match db::report_checkpoint(
        &proxy.db,
        &caller.workspace,
        &caller.session,
        ReportedCheckpoint {
            commit_sha: &body.commit,
            summary,
            technical_summary: technical,
        },
    )
    .await
    {
        Ok(true) => HttpResponse::Accepted().finish(),
        Ok(false) => unauthorized(),
        Err(error) => {
            tracing::error!(%error, "checkpoint could not be queued");
            unavailable()
        }
    }
}

/// `POST /v1/session/activity` body.
#[derive(Debug, Deserialize)]
pub struct NewActivity {
    /// One of [`db::ACTIVITY_KINDS`].
    pub kind: String,
}

/// What the agent is doing now, for the builder's progress line (decision
/// 0052). Only a fixed kind is stored; nothing the model wrote.
async fn post_activity<M: Models + 'static>(
    proxy: web::Data<Proxy<M>>,
    req: HttpRequest,
    body: web::Bytes,
) -> HttpResponse {
    // The credential first: nothing about the body is answered before it.
    let caller = match proxy.caller(&req).await {
        Ok(c) => c,
        Err(res) => return *res,
    };
    let Ok(body) = serde_json::from_slice::<NewActivity>(&body) else {
        return bad_request("Bad request");
    };
    if !db::ACTIVITY_KINDS.contains(&body.kind.as_str()) {
        return bad_request("Bad activity");
    }
    match db::report_activity(&proxy.db, &caller.workspace, &caller.session, &body.kind).await {
        Ok(true) => HttpResponse::NoContent().finish(),
        Ok(false) => unauthorized(),
        Err(error) => {
            tracing::error!(%error, "activity could not be stored");
            unavailable()
        }
    }
}

async fn git_token<M: Models + 'static>(
    proxy: web::Data<Proxy<M>>,
    req: HttpRequest,
) -> HttpResponse {
    let caller = match proxy.caller(&req).await {
        Ok(c) => c,
        Err(res) => return *res,
    };
    // The load balancer's WAF refuses requests without a User-Agent and
    // rate-limits by X-Forwarded-For: pass on the chain the load balancer
    // gave us, so the limit still counts the sandbox's own address.
    let mut request = proxy
        .client
        .post(&proxy.settings.worker_git_token_url)
        .bearer_auth(&caller.token)
        .header("user-agent", USER_AGENT);
    if let Some(chain) = req
        .headers()
        .get(FORWARDED_FOR)
        .and_then(|v| v.to_str().ok())
        .filter(|v| v.len() <= MAX_FORWARDED_FOR_BYTES)
    {
        request = request.header(FORWARDED_FOR, chain);
    }
    let sent = request.send().await;
    let res = match sent {
        Ok(r) => r,
        Err(error) => {
            tracing::error!(%error, "worker unreachable for a git token");
            return unavailable();
        }
    };
    let status = res.status().as_u16();
    match res.bytes().await {
        Ok(bytes) if status == 200 && bytes.len() <= 4096 => HttpResponse::Ok()
            .content_type("application/json")
            .insert_header((header::CACHE_CONTROL, "no-store"))
            .body(bytes),
        _ => {
            tracing::warn!(session_id = %caller.session, status, "worker refused a git token");
            if status == 401 {
                unauthorized()
            } else {
                unavailable()
            }
        }
    }
}

async fn readyz<M: Models + 'static>(proxy: web::Data<Proxy<M>>) -> HttpResponse {
    match shipsure_db::ping(&proxy.db, DB_TIMEOUT).await {
        Ok(()) => HttpResponse::Ok().json(serde_json::json!({"status": "ready"})),
        Err(error) => {
            tracing::warn!(%error, "readiness check failed");
            unavailable()
        }
    }
}

/// The proxy's routes.
pub fn configure<M: Models + 'static>(cfg: &mut web::ServiceConfig) {
    cfg.app_data(web::PayloadConfig::new(MAX_BODY_BYTES))
        .app_data(
            web::JsonConfig::default()
                .limit(MAX_BODY_BYTES)
                .error_handler(|_, _| {
                    actix_web::error::InternalError::from_response(
                        "bad request",
                        bad_request("Bad request"),
                    )
                    .into()
                }),
        )
        .app_data(web::QueryConfig::default().error_handler(|_, _| {
            actix_web::error::InternalError::from_response("bad query", bad_request("Bad query"))
                .into()
        }))
        .route(
            "/healthz",
            web::get()
                .to(|| async { HttpResponse::Ok().json(serde_json::json!({"status": "ok"})) }),
        )
        .route("/readyz", web::get().to(readyz::<M>))
        .route(
            "/v1/bedrock/model/{model}/converse",
            web::post().to(converse_route::<M>),
        )
        .route(
            "/v1/bedrock/model/{model}/converse-stream",
            web::post().to(converse_stream_route::<M>),
        )
        .route("/v1/session/messages", web::get().to(list_messages::<M>))
        .route("/v1/session/messages", web::post().to(post_message::<M>))
        .route(
            "/v1/session/checkpoints",
            web::post().to(post_checkpoint::<M>),
        )
        .route("/v1/session/activity", web::post().to(post_activity::<M>))
        .route("/v1/session/git-token", web::post().to(git_token::<M>))
        .default_service(web::route().to(|| async {
            problem(
                StatusCode::NOT_FOUND,
                "urn:shipsure:problem:not-found",
                "Not found",
            )
        }));
}
