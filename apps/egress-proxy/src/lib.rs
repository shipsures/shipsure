//! The sandbox egress proxy (decision 0041; TM-054). Builder sandboxes have
//! no route out of their subnets; this proxy is their only way to the
//! internet, and it opens HTTPS tunnels (`CONNECT host:443`) only to host
//! names on the allow-list. It resolves each name once and refuses the
//! tunnel if any address is not public, then connects to an address it
//! checked, so a name that resolves to an internal address (or changes its
//! answer between check and use) cannot reach the platform, metadata or
//! private ranges. It is a TCP tunnel, not an HTTP application: the bytes
//! inside a tunnel are TLS the proxy never sees.
#![forbid(unsafe_code)]

use std::{
    future::Future,
    io,
    net::{IpAddr, SocketAddr},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use shipsure_domain::net::HostAllowList;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{Semaphore, watch},
};

/// The only port a tunnel may go to.
pub const HTTPS_PORT: u16 = 443;
/// Largest request head accepted.
pub const MAX_HEAD: usize = 8 * 1024;

/// Resolves host names. Production uses the system resolver.
pub trait Resolver: Send + Sync + 'static {
    /// All addresses for `host`.
    fn resolve(&self, host: &str) -> impl Future<Output = io::Result<Vec<IpAddr>>> + Send;
}

/// The system resolver (the VPC's, behind DNS Firewall).
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemResolver;

impl Resolver for SystemResolver {
    async fn resolve(&self, host: &str) -> io::Result<Vec<IpAddr>> {
        Ok(tokio::net::lookup_host((host, HTTPS_PORT))
            .await?
            .map(|a| a.ip())
            .collect())
    }
}

/// What the proxy allows, and its limits.
#[derive(Debug, Clone)]
pub struct Policy {
    /// Host names a tunnel may go to.
    pub allow: HostAllowList,
    /// Which resolved addresses may be connected to. Production:
    /// [`shipsure_domain::net::is_public`].
    pub address_ok: fn(IpAddr) -> bool,
    /// Port tunnels connect to (443; tests use a local port).
    pub upstream_port: u16,
    /// Time to read the request head and to resolve and connect.
    pub setup_timeout: Duration,
    /// A tunnel with no traffic either way for this long is closed.
    pub idle_timeout: Duration,
    /// Most tunnels open at once.
    pub max_tunnels: usize,
}

impl Policy {
    /// The production policy for `allow`.
    #[must_use]
    pub fn production(allow: HostAllowList) -> Self {
        Self {
            allow,
            address_ok: shipsure_domain::net::is_public,
            upstream_port: HTTPS_PORT,
            setup_timeout: Duration::from_secs(10),
            idle_timeout: Duration::from_secs(300),
            max_tunnels: 512,
        }
    }
}

/// The outcome of one request, as logged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Health check answered.
    Health,
    /// Tunnel opened.
    Allowed,
    /// Host not on the list, wrong port or a non-public address.
    Refused,
    /// Not a request the proxy serves.
    BadRequest,
    /// The name did not resolve or the upstream did not answer.
    Unreachable,
}

/// A parsed request line.
#[derive(Debug, PartialEq, Eq)]
enum Request {
    Health,
    Connect { host: String, port: u16 },
    Other,
}

fn parse_head(head: &str) -> Option<Request> {
    let line = head.lines().next()?;
    let mut parts = line.split(' ');
    let (method, target, version) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || !version.starts_with("HTTP/1.") {
        return None;
    }
    match method {
        "GET" if target == "/healthz" => Some(Request::Health),
        "CONNECT" => {
            // host:port only; IPv6 literals are never on the allow-list.
            let (host, port) = target.rsplit_once(':')?;
            let port = port.parse().ok()?;
            Some(Request::Connect {
                host: host.to_owned(),
                port,
            })
        }
        _ => Some(Request::Other),
    }
}

async fn read_head<S: AsyncRead + Unpin>(stream: &mut S) -> io::Result<String> {
    let mut buf = Vec::with_capacity(512);
    let mut byte = [0_u8; 1];
    // Byte by byte: nothing past the head may be consumed, because after a
    // CONNECT the client's TLS bytes follow immediately.
    while !buf.ends_with(b"\r\n\r\n") {
        if buf.len() >= MAX_HEAD {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "head too large"));
        }
        if stream.read(&mut byte).await? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        buf.push(byte[0]);
    }
    String::from_utf8(buf).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "not text"))
}

async fn reply<S: AsyncWrite + Unpin>(stream: &mut S, status: &str) {
    let body = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    let _ = stream.write_all(body.as_bytes()).await;
    let _ = stream.shutdown().await;
}

/// Handle one client connection. Returns what happened, for logs and tests.
pub async fn handle<R: Resolver>(
    mut client: TcpStream,
    policy: &Policy,
    resolver: &R,
) -> (Verdict, String) {
    let head = match tokio::time::timeout(policy.setup_timeout, read_head(&mut client)).await {
        Ok(Ok(head)) => head,
        _ => {
            reply(&mut client, "400 Bad Request").await;
            return (Verdict::BadRequest, String::new());
        }
    };
    let (host, port) = match parse_head(&head) {
        Some(Request::Health) => {
            let _ = client
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 15\r\nConnection: close\r\n\r\n{\"status\":\"ok\"}")
                .await;
            let _ = client.shutdown().await;
            return (Verdict::Health, String::new());
        }
        Some(Request::Connect { host, port }) => (host, port),
        Some(Request::Other) => {
            reply(&mut client, "405 Method Not Allowed").await;
            return (Verdict::BadRequest, String::new());
        }
        None => {
            reply(&mut client, "400 Bad Request").await;
            return (Verdict::BadRequest, String::new());
        }
    };
    let target = format!("{host}:{port}");
    if port != HTTPS_PORT || !policy.allow.allows(&host) {
        reply(&mut client, "403 Forbidden").await;
        return (Verdict::Refused, target);
    }
    let addresses = match tokio::time::timeout(policy.setup_timeout, resolver.resolve(&host)).await
    {
        Ok(Ok(a)) if !a.is_empty() => a,
        _ => {
            reply(&mut client, "502 Bad Gateway").await;
            return (Verdict::Unreachable, target);
        }
    };
    // Every answer must be public: a name with one internal address is
    // refused outright rather than tried address by address.
    if !addresses.iter().all(|a| (policy.address_ok)(*a)) {
        reply(&mut client, "403 Forbidden").await;
        return (Verdict::Refused, target);
    }
    let upstream = SocketAddr::new(addresses[0], policy.upstream_port);
    let Ok(Ok(server)) =
        tokio::time::timeout(policy.setup_timeout, TcpStream::connect(upstream)).await
    else {
        reply(&mut client, "502 Bad Gateway").await;
        return (Verdict::Unreachable, target);
    };
    if client
        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
        .await
        .is_err()
    {
        return (Verdict::Unreachable, target);
    }
    tunnel(client, server, policy.idle_timeout).await;
    (Verdict::Allowed, target)
}

async fn pump<R, W>(mut from: R, mut to: W, last: Arc<AtomicU64>, start: Instant)
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut buf = vec![0_u8; 16 * 1024];
    loop {
        match from.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if to.write_all(&buf[..n]).await.is_err() {
                    break;
                }
                let elapsed = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
                last.store(elapsed, Ordering::Relaxed);
            }
        }
    }
    let _ = to.shutdown().await;
}

/// Copy both ways until both sides finish or nothing moves for `idle`.
async fn tunnel(client: TcpStream, server: TcpStream, idle: Duration) {
    let start = Instant::now();
    let last = Arc::new(AtomicU64::new(0));
    let (cr, cw) = client.into_split();
    let (sr, sw) = server.into_split();
    let both = async {
        tokio::join!(
            pump(cr, sw, last.clone(), start),
            pump(sr, cw, last.clone(), start)
        )
    };
    let watchdog = async {
        let step = (idle / 10).max(Duration::from_millis(50));
        loop {
            tokio::time::sleep(step).await;
            let quiet = start
                .elapsed()
                .saturating_sub(Duration::from_millis(last.load(Ordering::Relaxed)));
            if quiet >= idle {
                break;
            }
        }
    };
    tokio::select! {
        _ = both => {}
        () = watchdog => {}
    }
}

/// Accept connections until `stop` turns true.
///
/// # Errors
/// If accepting fails persistently.
pub async fn serve<R: Resolver>(
    listener: TcpListener,
    policy: Arc<Policy>,
    resolver: Arc<R>,
    mut stop: watch::Receiver<bool>,
) -> io::Result<()> {
    let slots = Arc::new(Semaphore::new(policy.max_tunnels));
    loop {
        let (mut stream, peer) = tokio::select! {
            accepted = listener.accept() => accepted?,
            _ = stop.changed() => return Ok(()),
        };
        let Ok(permit) = slots.clone().try_acquire_owned() else {
            tracing::warn!(%peer, "egress proxy at capacity");
            tokio::spawn(async move { reply(&mut stream, "503 Service Unavailable").await });
            continue;
        };
        let (policy, resolver) = (policy.clone(), resolver.clone());
        tokio::spawn(async move {
            let started = Instant::now();
            let (verdict, target) = handle(stream, &policy, resolver.as_ref()).await;
            let seconds = started.elapsed().as_secs();
            match verdict {
                Verdict::Health => {}
                Verdict::Allowed => {
                    tracing::info!(%peer, host = %target, verdict = "allowed", seconds, "egress tunnel closed")
                }
                Verdict::Refused => {
                    tracing::warn!(%peer, host = %target, verdict = "refused", "egress refused")
                }
                Verdict::BadRequest => {
                    tracing::warn!(%peer, verdict = "bad-request", "egress refused")
                }
                Verdict::Unreachable => {
                    tracing::warn!(%peer, host = %target, verdict = "unreachable", "egress failed")
                }
            }
            drop(permit);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_lines_parse() {
        assert_eq!(
            parse_head("GET /healthz HTTP/1.1\r\n\r\n"),
            Some(Request::Health)
        );
        assert_eq!(
            parse_head("CONNECT github.com:443 HTTP/1.1\r\nHost: github.com:443\r\n\r\n"),
            Some(Request::Connect {
                host: "github.com".into(),
                port: 443
            })
        );
        assert_eq!(
            parse_head("GET http://example.com/ HTTP/1.1\r\n\r\n"),
            Some(Request::Other)
        );
        assert_eq!(parse_head("CONNECT github.com HTTP/1.1\r\n\r\n"), None);
        assert_eq!(parse_head("CONNECT a:99999 HTTP/1.1\r\n\r\n"), None);
        assert_eq!(parse_head("CONNECT a:443 SPDY/3\r\n\r\n"), None);
        assert_eq!(parse_head("CONNECT a:443 HTTP/1.1 extra\r\n\r\n"), None);
        assert_eq!(parse_head(""), None);
    }
}
