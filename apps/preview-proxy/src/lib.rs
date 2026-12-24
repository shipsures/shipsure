//! The preview proxy (decision 0041; TM-007, TM-011, TM-049). It serves
//! builder previews from their own hostname, which shares no cookies with
//! the builder, and only to someone holding a token the API issued for that
//! session.
//!
//! - `GET /_shipsure/enter?token=…` exchanges a five-minute entry token for
//!   the host-only preview cookie (one hour) and redirects to `/`.
//! - Every other path needs the cookie. The proxy asks the sandbox runtime
//!   for the session's running sandbox and forwards to that sandbox's
//!   private address and preview port, and only if the address is inside
//!   the sandbox subnets. Nothing in the request picks the destination.
//! - With a builder origin set (decision 0043), the builder may show the
//!   preview in a frame: every response allows framing by that origin only,
//!   and the preview cookie is partitioned (CHIPS), so it exists only under
//!   the site that set it: the preview itself, or the builder's frame.
//! - A WebSocket upgrade (the development servers' live reload, decision
//!   0043) passes the same checks, then the proxy relays the upgraded
//!   connection to the same sandbox address, for at most the cookie's
//!   lifetime.
#![forbid(unsafe_code)]

use std::{
    collections::HashMap,
    future::Future,
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use actix_web::{
    HttpRequest, HttpResponse,
    http::{StatusCode, header},
    web,
};
use shipsure_domain::{
    net::Cidr,
    preview::{COOKIE_NAME, Kind, PreviewKeys},
};
use shipsure_providers::sandbox::{PREVIEW_PORTS, SandboxAddress, SandboxError, Sandboxes};

/// Largest request body forwarded to a sandbox.
pub const MAX_REQUEST_BODY: usize = 10 * 1024 * 1024;
/// Largest response body forwarded from a sandbox.
pub const MAX_RESPONSE_BODY: usize = 64 * 1024 * 1024;
/// How long a session's address is remembered (the runtime API is rate
/// limited, and one page load makes many requests).
pub const ADDRESS_TTL: Duration = Duration::from_secs(10);

/// Finds a session's running sandbox.
pub trait Locate: Send + Sync + 'static {
    /// The running sandbox for `session`, if any.
    fn locate(
        &self,
        session: &str,
    ) -> impl Future<Output = Result<Option<SandboxAddress>, SandboxError>> + Send;
}

impl<T: Sandboxes + 'static> Locate for T {
    async fn locate(&self, session: &str) -> Result<Option<SandboxAddress>, SandboxError> {
        self.find_sandbox(session).await
    }
}

/// Everything the proxy needs.
pub struct Proxy<L> {
    /// The preview hostname (the CloudFront distribution's).
    pub host: String,
    /// Checks and issues preview tokens.
    pub keys: PreviewKeys,
    /// The sandbox subnets: the only addresses ever forwarded to.
    pub sandbox_cidrs: Vec<Cidr>,
    /// Finds sandboxes.
    pub locator: L,
    /// Forwards requests (no proxy, no redirects).
    pub client: reqwest::Client,
    /// `frame-ancestors` for every response: `'none'`, or the builder's
    /// origin.
    frame_ancestors: String,
    cache: Mutex<HashMap<String, (SandboxAddress, Instant)>>,
}

impl<L> std::fmt::Debug for Proxy<L> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Proxy")
            .field("host", &self.host)
            .finish_non_exhaustive()
    }
}

impl<L: Locate> Proxy<L> {
    /// A proxy for `host`.
    ///
    /// # Errors
    /// If the HTTP client cannot be built.
    pub fn new(
        host: String,
        keys: PreviewKeys,
        sandbox_cidrs: Vec<Cidr>,
        locator: L,
    ) -> Result<Self, reqwest::Error> {
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(60))
            .build()?;
        Ok(Self {
            host,
            keys,
            sandbox_cidrs,
            locator,
            client,
            frame_ancestors: "frame-ancestors 'none'".to_owned(),
            cache: Mutex::new(HashMap::new()),
        })
    }

    /// Let the builder at `origin` (`https://host`) show previews in a
    /// frame. Anything that is not a bare https origin is ignored.
    #[must_use]
    pub fn framed_by(mut self, origin: &str) -> Self {
        if let Some(origin) = bare_https_origin(origin) {
            self.frame_ancestors = format!("frame-ancestors {origin}");
        }
        self
    }

    /// The `frame-ancestors` directive every response carries.
    #[must_use]
    pub fn frame_ancestors(&self) -> &str {
        &self.frame_ancestors
    }

    /// Whether `addr` may be forwarded to: inside the sandbox subnets, on a
    /// preview port.
    #[must_use]
    pub fn allowed(&self, addr: SandboxAddress) -> bool {
        PREVIEW_PORTS.contains(&addr.port) && self.sandbox_cidrs.iter().any(|c| c.contains(addr.ip))
    }

    async fn address(&self, session: &str) -> Result<Option<SandboxAddress>, SandboxError> {
        if let Ok(cache) = self.cache.lock()
            && let Some((addr, at)) = cache.get(session)
            && at.elapsed() < ADDRESS_TTL
        {
            return Ok(Some(*addr));
        }
        let found = self.locator.locate(session).await?;
        if let Ok(mut cache) = self.cache.lock() {
            cache.retain(|_, (_, at)| at.elapsed() < ADDRESS_TTL);
            match found {
                Some(addr) => {
                    cache.insert(session.to_owned(), (addr, Instant::now()));
                }
                None => {
                    cache.remove(session);
                }
            }
        }
        Ok(found)
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// `https://host[:port]` with nothing else, lowercased; `None` otherwise.
fn bare_https_origin(value: &str) -> Option<String> {
    let rest = value
        .trim()
        .trim_end_matches('/')
        .strip_prefix("https://")?;
    let ok = !rest.is_empty()
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b':');
    ok.then(|| format!("https://{}", rest.to_ascii_lowercase()))
}

const PAGE_HEADERS: [(&str, &str); 3] = [
    ("x-content-type-options", "nosniff"),
    ("referrer-policy", "no-referrer"),
    ("cache-control", "no-store"),
];

/// A content security policy without its `frame-ancestors` directive, or
/// `None` if nothing else is left.
fn without_frame_ancestors(policy: &str) -> Option<String> {
    let kept: Vec<&str> = policy
        .split(';')
        .map(str::trim)
        .filter(|d| {
            !d.is_empty()
                && !d
                    .split_ascii_whitespace()
                    .next()
                    .is_some_and(|name| name.eq_ignore_ascii_case("frame-ancestors"))
        })
        .collect();
    (!kept.is_empty()).then(|| kept.join("; "))
}

/// A small page of the proxy's own, in Swedish with English below.
fn page(status: StatusCode, sv: &str, en: &str, refresh: bool, frame: &str) -> HttpResponse {
    let meta = if refresh {
        r#"<meta http-equiv="refresh" content="5">"#
    } else {
        ""
    };
    let body = format!(
        "<!doctype html><html lang=\"sv\"><head><meta charset=\"utf-8\">{meta}<title>Förhandsvisning</title></head>\
         <body style=\"font-family:system-ui;max-width:36rem;margin:4rem auto\"><p>{sv}</p><p lang=\"en\">{en}</p></body></html>"
    );
    let mut res = HttpResponse::build(status);
    for (k, v) in PAGE_HEADERS {
        res.insert_header((k, v));
    }
    res.insert_header((
        "content-security-policy",
        format!("default-src 'none'; style-src 'unsafe-inline'; {frame}"),
    ));
    res.content_type("text/html; charset=utf-8").body(body)
}

fn not_signed_in(frame: &str) -> HttpResponse {
    page(
        StatusCode::UNAUTHORIZED,
        "Öppna förhandsvisningen från byggaren igen.",
        "Open the preview from the builder again.",
        false,
        frame,
    )
}

fn not_ready(frame: &str) -> HttpResponse {
    page(
        StatusCode::SERVICE_UNAVAILABLE,
        "Förhandsvisningen startar eller är stoppad. Sidan laddas om av sig själv.",
        "The preview is starting or has stopped. This page reloads by itself.",
        true,
        frame,
    )
}

#[derive(Debug, serde::Deserialize)]
struct EnterQuery {
    token: String,
}

/// `GET /_shipsure/enter?token=…`
async fn enter<L: Locate>(
    proxy: web::Data<Proxy<L>>,
    query: web::Query<EnterQuery>,
) -> HttpResponse {
    let now = now();
    let Ok(grant) = proxy.keys.verify(Kind::Enter, &query.token, now) else {
        tracing::warn!("preview entry refused");
        return not_signed_in(proxy.frame_ancestors());
    };
    let Ok(cookie_token) = proxy
        .keys
        .issue(Kind::Cookie, &grant.session, &grant.user, now)
    else {
        return not_signed_in(proxy.frame_ancestors());
    };
    tracing::info!(session_id = %grant.session, user_id = %grant.user, "preview opened");
    // Host-only (no Domain), so it never reaches another host (TM-011).
    // Partitioned: it exists only under the top-level site that set it, so
    // it works in the builder's frame and is never sent when another site
    // embeds or calls the preview (decision 0043).
    let cookie = format!(
        "{COOKIE_NAME}={cookie_token}; Path=/; Max-Age={}; Secure; HttpOnly; SameSite=None; Partitioned",
        Kind::Cookie.ttl()
    );
    let mut res = HttpResponse::SeeOther();
    for (k, v) in PAGE_HEADERS {
        res.insert_header((k, v));
    }
    res.insert_header((
        "content-security-policy",
        format!("default-src 'none'; {}", proxy.frame_ancestors()),
    ));
    res.insert_header((header::LOCATION, "/"))
        .insert_header((header::SET_COOKIE, cookie))
        .finish()
}

/// Request headers never forwarded: hop-by-hop, ones the proxy sets itself,
/// and the cookie (rebuilt without the preview cookie).
const DROP_REQUEST: [&str; 13] = [
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "host",
    "cookie",
    "x-forwarded-for",
    "x-forwarded-host",
    "x-forwarded-proto",
];
const DROP_RESPONSE: [&str; 8] = [
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// Every `name=value` pair in the request's Cookie headers.
fn cookie_pairs(req: &HttpRequest) -> impl Iterator<Item = (&str, &str)> {
    req.headers()
        .get_all(header::COOKIE)
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
}

/// The preview cookie's value, if sent.
fn preview_cookie(req: &HttpRequest) -> Option<&str> {
    cookie_pairs(req)
        .find(|(n, _)| *n == COOKIE_NAME)
        .map(|(_, v)| v)
}

/// The request's cookies without the preview cookie, as one header value.
fn other_cookies(req: &HttpRequest) -> Option<String> {
    let kept: Vec<String> = cookie_pairs(req)
        .filter(|(n, _)| *n != COOKIE_NAME)
        .map(|(n, v)| format!("{n}={v}"))
        .collect();
    (!kept.is_empty()).then(|| kept.join("; "))
}

/// Everything else: forward to the session's sandbox.
async fn forward<L: Locate>(
    proxy: web::Data<Proxy<L>>,
    req: HttpRequest,
    body: web::Bytes,
) -> HttpResponse {
    if req.path().starts_with("/_shipsure/") {
        return page(
            StatusCode::NOT_FOUND,
            "Sidan finns inte.",
            "Not found.",
            false,
            proxy.frame_ancestors(),
        );
    }
    let Some(grant) =
        preview_cookie(&req).and_then(|c| proxy.keys.verify(Kind::Cookie, c, now()).ok())
    else {
        return not_signed_in(proxy.frame_ancestors());
    };
    if req.headers().contains_key(header::UPGRADE) {
        // WebSockets come through `websocket` (a guarded route); any other
        // upgrade is refused.
        return HttpResponse::NotImplemented().finish();
    }
    let addr = match proxy.address(&grant.session).await {
        Ok(Some(addr)) => addr,
        Ok(None) => return not_ready(proxy.frame_ancestors()),
        Err(error) => {
            tracing::warn!(%error, "sandbox lookup failed");
            return not_ready(proxy.frame_ancestors());
        }
    };
    if !proxy.allowed(addr) {
        tracing::error!(session_id = %grant.session, ip = %addr.ip, port = addr.port, "sandbox address outside the sandbox subnets refused");
        return HttpResponse::BadGateway().finish();
    }
    let path = req.uri().path_and_query().map_or("/", |p| p.as_str());
    let url = format!("http://{}:{}{path}", addr.ip, addr.port);
    let Ok(method) = reqwest::Method::from_bytes(req.method().as_str().as_bytes()) else {
        return HttpResponse::MethodNotAllowed().finish();
    };
    let mut out = proxy.client.request(method, url).body(body.to_vec());
    for (name, value) in req.headers() {
        if !DROP_REQUEST.contains(&name.as_str()) {
            out = out.header(name.as_str(), value.as_bytes());
        }
    }
    out = out
        .header("host", proxy.host.as_str())
        .header("x-forwarded-host", proxy.host.as_str())
        .header("x-forwarded-proto", "https");
    if let Some(peer) = req.connection_info().realip_remote_addr() {
        out = out.header("x-forwarded-for", peer);
    }
    if let Some(cookies) = other_cookies(&req) {
        out = out.header("cookie", cookies);
    }
    let upstream = match out.send().await {
        Ok(r) => r,
        // The development server is not listening yet.
        Err(_) => return not_ready(proxy.frame_ancestors()),
    };
    let status =
        StatusCode::from_u16(upstream.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let mut res = HttpResponse::build(status);
    for (name, value) in upstream.headers() {
        let n = name.as_str();
        if DROP_RESPONSE.contains(&n) || n == "content-length" {
            continue;
        }
        // Framing is the proxy's decision: the app's own frame rules are
        // replaced by the builder-only one below.
        if n == "x-frame-options" {
            continue;
        }
        if n == "content-security-policy" {
            if let Some(kept) = value.to_str().ok().and_then(without_frame_ancestors) {
                res.append_header((n, kept));
            }
            continue;
        }
        // The previewed app may not replace or read the preview cookie.
        if n == "set-cookie"
            && value.to_str().map_or(true, |v| {
                v.trim_start().starts_with(&format!("{COOKIE_NAME}="))
            })
        {
            continue;
        }
        res.append_header((n, value.as_bytes()));
    }
    res.append_header(("content-security-policy", proxy.frame_ancestors()));
    if upstream
        .content_length()
        .is_some_and(|l| l > MAX_RESPONSE_BODY as u64)
    {
        return HttpResponse::BadGateway().finish();
    }
    match upstream.bytes().await {
        Ok(bytes) if bytes.len() <= MAX_RESPONSE_BODY => res.body(bytes),
        _ => HttpResponse::BadGateway().finish(),
    }
}

/// Longest a relayed WebSocket stays open: the preview cookie's lifetime.
pub const MAX_WEBSOCKET: Duration = Duration::from_secs(60 * 60);
/// Largest upgrade answer head accepted from a sandbox.
const MAX_UPGRADE_HEAD: usize = 16 * 1024;
/// Request headers a WebSocket handshake passes on to the sandbox.
const WEBSOCKET_REQUEST: [&str; 6] = [
    "sec-websocket-key",
    "sec-websocket-version",
    "sec-websocket-protocol",
    "sec-websocket-extensions",
    "origin",
    "user-agent",
];
/// Answer headers passed back to the browser.
const WEBSOCKET_RESPONSE: [&str; 3] = [
    "sec-websocket-accept",
    "sec-websocket-protocol",
    "sec-websocket-extensions",
];

/// The handshake answer's status, the headers passed back, and any bytes
/// that followed the head.
type UpgradeAnswer = (u16, Vec<(String, String)>, Vec<u8>);

/// Read the sandbox's handshake answer.
async fn upgrade_answer(upstream: &mut tokio::net::TcpStream) -> Option<UpgradeAnswer> {
    use tokio::io::AsyncReadExt;
    let mut buf = Vec::with_capacity(1024);
    let end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() >= MAX_UPGRADE_HEAD {
            return None;
        }
        let mut chunk = [0u8; 1024];
        let n = upstream.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = std::str::from_utf8(&buf[..end]).ok()?;
    let mut lines = head.split("\r\n");
    let status: u16 = lines.next()?.split(' ').nth(1)?.parse().ok()?;
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_owned()))
        .filter(|(n, _)| WEBSOCKET_RESPONSE.contains(&n.as_str()))
        .collect();
    Some((status, headers, buf[end..].to_vec()))
}

fn no_line_breaks(value: &str) -> bool {
    !value.contains(['\r', '\n'])
}

/// A WebSocket upgrade: the same checks as any request, then a relay to
/// the session's sandbox for at most [`MAX_WEBSOCKET`].
async fn websocket<L: Locate>(
    proxy: web::Data<Proxy<L>>,
    req: HttpRequest,
    payload: web::Payload,
) -> HttpResponse {
    use futures_util::StreamExt;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    if req.path().starts_with("/_shipsure/") {
        return HttpResponse::NotFound().finish();
    }
    let Some(grant) =
        preview_cookie(&req).and_then(|c| proxy.keys.verify(Kind::Cookie, c, now()).ok())
    else {
        return HttpResponse::Unauthorized().finish();
    };
    let addr = match proxy.address(&grant.session).await {
        Ok(Some(addr)) => addr,
        _ => return HttpResponse::ServiceUnavailable().finish(),
    };
    if !proxy.allowed(addr) {
        tracing::error!(session_id = %grant.session, ip = %addr.ip, port = addr.port, "sandbox address outside the sandbox subnets refused");
        return HttpResponse::BadGateway().finish();
    }
    let path = req.uri().path_and_query().map_or("/", |p| p.as_str());
    if !no_line_breaks(path) {
        return HttpResponse::BadRequest().finish();
    }
    let connect = tokio::net::TcpStream::connect((addr.ip, addr.port));
    let Ok(Ok(mut upstream)) = tokio::time::timeout(Duration::from_secs(5), connect).await else {
        return HttpResponse::ServiceUnavailable().finish();
    };
    let mut head = format!(
        "GET {path} HTTP/1.1\r\nhost: {host}\r\nconnection: Upgrade\r\nupgrade: websocket\r\nx-forwarded-host: {host}\r\nx-forwarded-proto: https\r\n",
        host = proxy.host
    );
    for name in WEBSOCKET_REQUEST {
        if let Some(value) = req.headers().get(name).and_then(|v| v.to_str().ok())
            && no_line_breaks(value)
        {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
    }
    // Never the preview cookie (TM-011).
    if let Some(cookies) = other_cookies(&req)
        && no_line_breaks(&cookies)
    {
        head.push_str(&format!("cookie: {cookies}\r\n"));
    }
    head.push_str("\r\n");
    if upstream.write_all(head.as_bytes()).await.is_err() {
        return HttpResponse::ServiceUnavailable().finish();
    }
    let answer = tokio::time::timeout(Duration::from_secs(10), upgrade_answer(&mut upstream)).await;
    let Ok(Some((101, headers, early))) = answer else {
        return HttpResponse::BadGateway().finish();
    };
    let (reader, mut writer) = upstream.into_split();
    let deadline = tokio::time::Instant::now() + MAX_WEBSOCKET;
    // Browser to sandbox.
    let mut payload = payload;
    actix_web::rt::spawn(async move {
        let relay = async {
            while let Some(Ok(chunk)) = payload.next().await {
                if writer.write_all(&chunk).await.is_err() {
                    break;
                }
            }
            let _ = writer.shutdown().await;
        };
        let _ = tokio::time::timeout_at(deadline, relay).await;
    });
    // Sandbox to browser.
    let first = futures_util::stream::iter(
        (!early.is_empty()).then(|| Ok::<_, actix_web::Error>(web::Bytes::from(early))),
    );
    let rest = futures_util::stream::unfold(reader, move |mut reader| async move {
        let mut buf = vec![0u8; 16 * 1024];
        match tokio::time::timeout_at(deadline, reader.read(&mut buf)).await {
            Ok(Ok(n)) if n > 0 => {
                buf.truncate(n);
                Some((Ok(web::Bytes::from(buf)), reader))
            }
            _ => None,
        }
    });
    tracing::info!(session_id = %grant.session, "preview websocket opened");
    let mut res = HttpResponse::SwitchingProtocols();
    res.upgrade("websocket");
    for (name, value) in headers {
        res.append_header((name, value));
    }
    res.append_header((
        "content-security-policy",
        proxy.frame_ancestors().to_owned(),
    ));
    res.streaming(first.chain(rest))
}

/// Whether the request asks to upgrade to a WebSocket.
fn is_websocket(ctx: &actix_web::guard::GuardContext<'_>) -> bool {
    ctx.head()
        .headers()
        .get(header::UPGRADE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"))
}

/// The proxy's routes.
pub fn configure<L: Locate>(cfg: &mut web::ServiceConfig) {
    cfg.app_data(web::PayloadConfig::new(MAX_REQUEST_BODY))
        .route(
            "/healthz",
            web::get().to(|| async { HttpResponse::Ok().json(serde_json_ok()) }),
        )
        .route("/_shipsure/enter", web::get().to(enter::<L>))
        .route(
            "/{tail:.*}",
            web::get()
                .guard(actix_web::guard::fn_guard(is_websocket))
                .to(websocket::<L>),
        )
        .default_service(web::route().to(forward::<L>));
}

fn serde_json_ok() -> HashMap<&'static str, &'static str> {
    HashMap::from([("status", "ok")])
}
