//! The egress proxy against real sockets (TM-054): a host not on the list,
//! a listed name that resolves to an internal address, the wrong port and
//! other methods are refused; a listed name with an acceptable address gets
//! a working tunnel; idle tunnels close.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    collections::HashMap,
    io,
    net::{IpAddr, Ipv4Addr},
    sync::Arc,
    time::Duration,
};

use shipsure_domain::net::{HostAllowList, is_public};
use shipsure_egress_proxy::{Policy, Resolver, serve};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::watch,
};

struct Fake(HashMap<&'static str, Vec<IpAddr>>);

impl Resolver for Fake {
    async fn resolve(&self, host: &str) -> io::Result<Vec<IpAddr>> {
        self.0
            .get(host)
            .cloned()
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }
}

fn loopback_only(ip: IpAddr) -> bool {
    ip == IpAddr::V4(Ipv4Addr::LOCALHOST)
}

async fn start(policy: Policy) -> (std::net::SocketAddr, watch::Sender<bool>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let resolver = Fake(HashMap::from([
        ("allowed.test", vec![IpAddr::V4(Ipv4Addr::LOCALHOST)]),
        (
            "internal.test",
            vec![IpAddr::V4(Ipv4Addr::new(169, 254, 169, 254))],
        ),
        (
            "mixed.test",
            vec![
                IpAddr::V4(Ipv4Addr::LOCALHOST),
                IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)),
            ],
        ),
    ]));
    let (tx, rx) = watch::channel(false);
    tokio::spawn(serve(listener, Arc::new(policy), Arc::new(resolver), rx));
    (addr, tx)
}

fn policy(address_ok: fn(IpAddr) -> bool, upstream_port: u16) -> Policy {
    Policy {
        allow: HostAllowList::parse("allowed.test,internal.test,mixed.test"),
        address_ok,
        upstream_port,
        setup_timeout: Duration::from_secs(2),
        idle_timeout: Duration::from_millis(400),
        max_tunnels: 8,
    }
}

async fn ask(proxy: std::net::SocketAddr, request: &str) -> (String, TcpStream) {
    let mut s = TcpStream::connect(proxy).await.unwrap();
    s.write_all(request.as_bytes()).await.unwrap();
    let mut head = Vec::new();
    let mut byte = [0_u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if s.read(&mut byte).await.unwrap() == 0 {
            break;
        }
        head.push(byte[0]);
    }
    (String::from_utf8_lossy(&head).into_owned(), s)
}

async fn status(proxy: std::net::SocketAddr, request: &str) -> String {
    let (head, _) = ask(proxy, request).await;
    head.lines().next().unwrap_or_default().to_owned()
}

#[tokio::test]
async fn refuses_everything_off_the_list_or_internal() {
    let (proxy, _stop) = start(policy(is_public, 443)).await;
    let refused = "HTTP/1.1 403 Forbidden";
    assert_eq!(
        status(proxy, "CONNECT example.com:443 HTTP/1.1\r\n\r\n").await,
        refused
    );
    assert_eq!(
        status(proxy, "CONNECT 169.254.169.254:443 HTTP/1.1\r\n\r\n").await,
        refused
    );
    assert_eq!(
        status(proxy, "CONNECT 10.20.10.10:443 HTTP/1.1\r\n\r\n").await,
        refused
    );
    // On the list, but resolving to metadata or partly internal.
    assert_eq!(
        status(proxy, "CONNECT internal.test:443 HTTP/1.1\r\n\r\n").await,
        refused
    );
    assert_eq!(
        status(proxy, "CONNECT mixed.test:443 HTTP/1.1\r\n\r\n").await,
        refused
    );
    // On the list, loopback: not public in production.
    assert_eq!(
        status(proxy, "CONNECT allowed.test:443 HTTP/1.1\r\n\r\n").await,
        refused
    );
    // Wrong port, plain HTTP proxying, garbage.
    assert_eq!(
        status(proxy, "CONNECT allowed.test:22 HTTP/1.1\r\n\r\n").await,
        refused
    );
    assert_eq!(
        status(proxy, "GET http://allowed.test/ HTTP/1.1\r\n\r\n").await,
        "HTTP/1.1 405 Method Not Allowed"
    );
    assert_eq!(
        status(proxy, "nonsense\r\n\r\n").await,
        "HTTP/1.1 400 Bad Request"
    );
    assert_eq!(
        status(proxy, "GET /healthz HTTP/1.1\r\n\r\n").await,
        "HTTP/1.1 200 OK"
    );
}

#[tokio::test]
async fn tunnels_to_an_allowed_host_and_closes_when_idle() {
    let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = upstream.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut s, _) = upstream.accept().await.unwrap();
        let mut buf = [0_u8; 4];
        s.read_exact(&mut buf).await.unwrap();
        s.write_all(&buf).await.unwrap();
        // Then stay silent: the tunnel must close after the idle timeout.
        tokio::time::sleep(Duration::from_secs(5)).await;
    });
    let (proxy, _stop) = start(policy(loopback_only, port)).await;
    let (head, mut s) = ask(
        proxy,
        "CONNECT allowed.test:443 HTTP/1.1\r\nHost: allowed.test:443\r\n\r\n",
    )
    .await;
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    s.write_all(b"ping").await.unwrap();
    let mut echo = [0_u8; 4];
    s.read_exact(&mut echo).await.unwrap();
    assert_eq!(&echo, b"ping");
    let mut rest = [0_u8; 1];
    let closed = tokio::time::timeout(Duration::from_secs(3), s.read(&mut rest)).await;
    assert!(
        matches!(closed, Ok(Ok(0)) | Ok(Err(_))),
        "idle tunnel stayed open"
    );
}

#[tokio::test]
async fn an_unresolvable_or_silent_upstream_is_a_bad_gateway() {
    let (proxy, _stop) = start(Policy {
        allow: HostAllowList::parse("allowed.test,unknown.test"),
        ..policy(loopback_only, 1)
    })
    .await;
    assert_eq!(
        status(proxy, "CONNECT unknown.test:443 HTTP/1.1\r\n\r\n").await,
        "HTTP/1.1 502 Bad Gateway"
    );
    assert_eq!(
        status(proxy, "CONNECT allowed.test:443 HTTP/1.1\r\n\r\n").await,
        "HTTP/1.1 502 Bad Gateway"
    );
}
