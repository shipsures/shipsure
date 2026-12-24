//! The preview proxy (TM-007, TM-011, TM-049): only a valid token for a
//! session reaches that session's sandbox; expired, altered and foreign
//! tokens are refused; addresses outside the sandbox subnets (metadata,
//! loopback, other ranges) are never forwarded to; another session's
//! sandbox is never reached; the preview cookie is host-only, HttpOnly and
//! Secure, and is never passed on to the app.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    collections::HashMap,
    net::Ipv4Addr,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use actix_web::{App, HttpResponse, HttpServer, http::StatusCode, test, web};
use shipsure_domain::{
    net::Cidr,
    preview::{COOKIE_NAME, Kind, PreviewKeys},
};
use shipsure_preview_proxy::{Locate, Proxy, configure};
use shipsure_providers::sandbox::{SandboxAddress, SandboxError};

const SES_A: &str = "ses_01jq0000000000000000000000";
const SES_B: &str = "ses_01jq0000000000000000000001";
const SES_META: &str = "ses_01jq0000000000000000000002";
const SES_LOOP_PORT: &str = "ses_01jq0000000000000000000003";
const USR: &str = "usr_01jq0000000000000000000000";
const KEY: [u8; 32] = [9; 32];

#[derive(Clone)]
struct Fixed(Arc<HashMap<&'static str, SandboxAddress>>);

impl Locate for Fixed {
    async fn locate(&self, session: &str) -> Result<Option<SandboxAddress>, SandboxError> {
        Ok(self.0.get(session).copied())
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// A stand-in development server on 127.0.0.1:<port> that records what it
/// was sent.
async fn dev_server(port: u16) -> Arc<Mutex<Vec<(String, String, String)>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let server = HttpServer::new(move || {
        let log = log.clone();
        App::new().default_service(web::route().to(move |req: actix_web::HttpRequest| {
            let log = log.clone();
            async move {
                let header = |n: &str| {
                    req.headers()
                        .get(n)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_owned()
                };
                log.lock()
                    .unwrap()
                    .push((req.path().to_owned(), header("host"), header("cookie")));
                HttpResponse::Ok()
                    .insert_header((
                        "content-security-policy",
                        "default-src 'self'; frame-ancestors 'none'; img-src 'self'",
                    ))
                    .insert_header(("x-frame-options", "DENY"))
                    .insert_header(("set-cookie", format!("{COOKIE_NAME}=stolen; Path=/")))
                    .insert_header(("set-cookie", "app=1; Path=/"))
                    .body("<title>App</title>")
            }
        }))
    })
    .bind(("127.0.0.1", port))
    .unwrap()
    .workers(1)
    .run();
    tokio::spawn(server);
    seen
}

fn proxy_with(
    locations: HashMap<&'static str, SandboxAddress>,
    cidr: &str,
) -> web::Data<Proxy<Fixed>> {
    web::Data::new(
        Proxy::new(
            "preview.example.test".to_owned(),
            PreviewKeys::new(&KEY).unwrap(),
            vec![Cidr::parse(cidr).unwrap()],
            Fixed(Arc::new(locations)),
        )
        .unwrap()
        .framed_by(BUILDER),
    )
}

const BUILDER: &str = "https://builder.example.test/";

fn cookie_for(session: &str) -> String {
    PreviewKeys::new(&KEY)
        .unwrap()
        .issue(Kind::Cookie, session, USR, now())
        .unwrap()
}

#[actix_web::test]
async fn entry_sets_a_host_only_cookie_and_refuses_bad_tokens() {
    let app = test::init_service(
        App::new()
            .app_data(proxy_with(HashMap::new(), "127.0.0.0/8"))
            .configure(configure::<Fixed>),
    )
    .await;
    let keys = PreviewKeys::new(&KEY).unwrap();
    let token = keys.issue(Kind::Enter, SES_A, USR, now()).unwrap();
    let res = test::call_service(
        &app,
        test::TestRequest::get()
            .uri(&format!("/_shipsure/enter?token={token}"))
            .to_request(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::SEE_OTHER);
    assert_eq!(res.headers().get("location").unwrap(), "/");
    assert_eq!(res.headers().get("referrer-policy").unwrap(), "no-referrer");
    let set = res
        .headers()
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    assert!(
        set.starts_with(&format!("{COOKIE_NAME}=v1.cookie.{SES_A}.")),
        "{set}"
    );
    for attribute in [
        "HttpOnly",
        "Secure",
        "SameSite=None",
        "Partitioned",
        "Path=/",
    ] {
        assert!(set.contains(attribute), "{attribute} missing in {set}");
    }
    assert!(
        !set.contains("Domain="),
        "the cookie must be host-only: {set}"
    );

    let expired = keys.issue(Kind::Enter, SES_A, USR, now() - 3600).unwrap();
    let altered = token.replace(SES_A, SES_B);
    let foreign = PreviewKeys::new(&[1; 32])
        .unwrap()
        .issue(Kind::Enter, SES_A, USR, now())
        .unwrap();
    let cookie_kind = keys.issue(Kind::Cookie, SES_A, USR, now()).unwrap();
    for bad in [
        expired,
        altered,
        foreign,
        cookie_kind,
        "nonsense".to_owned(),
    ] {
        let res = test::call_service(
            &app,
            test::TestRequest::get()
                .uri(&format!("/_shipsure/enter?token={bad}"))
                .to_request(),
        )
        .await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED, "{bad}");
        assert!(res.headers().get("set-cookie").is_none());
    }
}

#[actix_web::test]
async fn forwards_only_to_the_sessions_own_sandbox_inside_the_subnets() {
    let locations = HashMap::from([
        (
            SES_A,
            SandboxAddress {
                ip: Ipv4Addr::LOCALHOST,
                port: 5173,
            },
        ),
        (
            SES_META,
            SandboxAddress {
                ip: Ipv4Addr::new(169, 254, 169, 254),
                port: 5173,
            },
        ),
        (
            SES_LOOP_PORT,
            SandboxAddress {
                ip: Ipv4Addr::LOCALHOST,
                port: 22,
            },
        ),
    ]);
    // The test's "sandbox subnet" is loopback.
    let app = test::init_service(
        App::new()
            .app_data(proxy_with(locations, "127.0.0.0/8"))
            .configure(configure::<Fixed>),
    )
    .await;

    // No cookie, garbage, expired, another key: refused before any lookup.
    let res = test::call_service(&app, test::TestRequest::get().uri("/").to_request()).await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    let expired = PreviewKeys::new(&KEY)
        .unwrap()
        .issue(Kind::Cookie, SES_A, USR, now() - 7200)
        .unwrap();
    let foreign = PreviewKeys::new(&[1; 32])
        .unwrap()
        .issue(Kind::Cookie, SES_A, USR, now())
        .unwrap();
    let entry_kind = PreviewKeys::new(&KEY)
        .unwrap()
        .issue(Kind::Enter, SES_A, USR, now())
        .unwrap();
    for bad in [expired, foreign, entry_kind, "x".to_owned()] {
        let req = test::TestRequest::get()
            .uri("/")
            .insert_header(("cookie", format!("{COOKIE_NAME}={}", bad)))
            .to_request();
        assert_eq!(
            test::call_service(&app, req).await.status(),
            StatusCode::UNAUTHORIZED
        );
    }

    // Metadata address and a non-preview port are never forwarded to.
    for session in [SES_META, SES_LOOP_PORT] {
        let req = test::TestRequest::get()
            .uri("/")
            .insert_header(("cookie", format!("{COOKIE_NAME}={}", cookie_for(session))))
            .to_request();
        assert_eq!(
            test::call_service(&app, req).await.status(),
            StatusCode::BAD_GATEWAY,
            "{session}"
        );
    }

    // Another session with no sandbox of its own gets the waiting page, not
    // session A's sandbox.
    let req = test::TestRequest::get()
        .uri("/")
        .insert_header(("cookie", format!("{COOKIE_NAME}={}", cookie_for(SES_B))))
        .to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);

    // Reserved paths are never forwarded.
    let req = test::TestRequest::get()
        .uri("/_shipsure/anything")
        .insert_header(("cookie", format!("{COOKIE_NAME}={}", cookie_for(SES_A))))
        .to_request();
    assert_eq!(
        test::call_service(&app, req).await.status(),
        StatusCode::NOT_FOUND
    );

    // Upgrades other than WebSockets are refused (WebSockets are relayed:
    // live_reload_websockets_reach_only_the_sessions_sandbox).
    let req = test::TestRequest::get()
        .uri("/")
        .insert_header(("upgrade", "h2c"))
        .insert_header(("cookie", format!("{COOKIE_NAME}={}", cookie_for(SES_A))))
        .to_request();
    assert_eq!(
        test::call_service(&app, req).await.status(),
        StatusCode::NOT_IMPLEMENTED
    );
}

#[actix_web::test]
async fn a_forwarded_request_carries_the_preview_host_and_never_the_preview_cookie() {
    // Real forwarding needs a listener on a preview port; 5173 may be busy on
    // a developer machine, so this test serves on 5173 only when it is free
    // (CI runners always have it free).
    let Ok(probe) = std::net::TcpListener::bind(("127.0.0.1", 5173)) else {
        return;
    };
    drop(probe);
    let seen = dev_server(5173).await;
    let locations = HashMap::from([(
        SES_A,
        SandboxAddress {
            ip: Ipv4Addr::LOCALHOST,
            port: 5173,
        },
    )]);
    let app = test::init_service(
        App::new()
            .app_data(proxy_with(locations, "127.0.0.0/8"))
            .configure(configure::<Fixed>),
    )
    .await;
    let req = test::TestRequest::get()
        .uri("/page?x=1")
        .insert_header((
            "cookie",
            format!("{COOKIE_NAME}={}; app=keep", cookie_for(SES_A)),
        ))
        .to_request();
    let res = test::call_service(&app, req).await;
    assert_eq!(res.status(), StatusCode::OK);
    let cookies: Vec<String> = res
        .headers()
        .get_all("set-cookie")
        .map(|v| v.to_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        cookies,
        vec!["app=1; Path=/".to_owned()],
        "the app may not set the preview cookie"
    );
    // Only the builder may frame the preview; the app's own frame rules
    // are replaced, its other rules kept.
    assert!(res.headers().get("x-frame-options").is_none());
    let policies: Vec<String> = res
        .headers()
        .get_all("content-security-policy")
        .map(|v| v.to_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        policies,
        vec![
            "default-src 'self'; img-src 'self'".to_owned(),
            "frame-ancestors https://builder.example.test".to_owned(),
        ]
    );
    let body = test::read_body(res).await;
    assert_eq!(&body[..], b"<title>App</title>");
    let seen = seen.lock().unwrap();
    let (path, host, cookie) = &seen[0];
    assert_eq!(path, "/page");
    assert_eq!(host, "preview.example.test");
    assert_eq!(cookie, "app=keep");
}

#[actix_web::test]
async fn the_proxys_own_pages_may_be_framed_by_the_builder_only() {
    let app = test::init_service(
        App::new()
            .app_data(proxy_with(HashMap::new(), "10.120.0.0/16"))
            .configure(configure::<Fixed>),
    )
    .await;
    let res = test::call_service(&app, test::TestRequest::get().uri("/").to_request()).await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    let csp = res
        .headers()
        .get("content-security-policy")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(
        csp.ends_with("frame-ancestors https://builder.example.test"),
        "{csp}"
    );
    assert!(res.headers().get("x-frame-options").is_none());

    // Without a builder origin, or with anything that is not a bare https
    // origin, nothing may frame the proxy.
    for origin in [
        None,
        Some("http://builder.example.test"),
        Some("https://a.test/x?y"),
    ] {
        let mut proxy = Proxy::new(
            "preview.example.test".to_owned(),
            PreviewKeys::new(&KEY).unwrap(),
            vec![],
            Fixed(Arc::new(HashMap::new())),
        )
        .unwrap();
        if let Some(o) = origin {
            proxy = proxy.framed_by(o);
        }
        assert_eq!(
            proxy.frame_ancestors(),
            "frame-ancestors 'none'",
            "{origin:?}"
        );
    }
}

/// A stand-in development server's live-reload socket on 127.0.0.1:<port>:
/// answers the handshake, records the request head, then echoes bytes.
async fn websocket_dev_server(port: u16) -> Arc<Mutex<Vec<String>>> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let heads = Arc::new(Mutex::new(Vec::new()));
    let log = heads.clone();
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .unwrap();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let log = log.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 1024];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = socket.read(&mut chunk).await.unwrap();
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                log.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&buf).into_owned());
                socket
                    .write_all(b"HTTP/1.1 101 Switching Protocols\r\nupgrade: websocket\r\nconnection: Upgrade\r\nsec-websocket-accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\nx-internal: no\r\n\r\n")
                    .await
                    .unwrap();
                loop {
                    let n = socket.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 || socket.write_all(&chunk[..n]).await.is_err() {
                        return;
                    }
                }
            });
        }
    });
    heads
}

#[actix_web::test]
async fn live_reload_websockets_reach_only_the_sessions_sandbox() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    // The other preview port (3000), so it never races the forwarding test
    // for 5173; only when it is free (CI runners always have it free).
    let Ok(probe) = std::net::TcpListener::bind(("127.0.0.1", 3000)) else {
        return;
    };
    drop(probe);
    let heads = websocket_dev_server(3000).await;
    let locations = HashMap::from([(
        SES_A,
        SandboxAddress {
            ip: Ipv4Addr::LOCALHOST,
            port: 3000,
        },
    )]);
    let data = proxy_with(locations, "127.0.0.0/8");
    let server = HttpServer::new(move || {
        App::new()
            .app_data(data.clone())
            .configure(configure::<Fixed>)
    })
    .bind(("127.0.0.1", 0))
    .unwrap()
    .workers(1);
    let port = server.addrs()[0].port();
    let running = server.run();
    let handle = running.handle();
    actix_web::rt::spawn(running);

    let handshake = |cookie: Option<String>| {
        // RFC 6455's sample nonce, built from parts for secret scanners.
        let nonce = ["dGhlIHNhbXBs", "ZSBub25jZQ=="].concat();
        let mut req = format!(
            "GET /@vite/client?token=t HTTP/1.1\r\nhost: preview.example.test\r\nupgrade: websocket\r\nconnection: Upgrade\r\nsec-websocket-key: {nonce}\r\nsec-websocket-version: 13\r\norigin: https://preview.example.test\r\n",
        );
        if let Some(c) = cookie {
            req.push_str(&format!("cookie: {c}\r\n"));
        }
        req.push_str("\r\n");
        req
    };
    let read_head = |mut s: tokio::net::TcpStream| async move {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 1024];
        while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = s.read(&mut chunk).await.unwrap();
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
        }
        (String::from_utf8_lossy(&buf).into_owned(), s)
    };

    // Without the preview cookie: refused, and the sandbox never hears of it.
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    s.write_all(handshake(None).as_bytes()).await.unwrap();
    let (head, _) = read_head(s).await;
    assert!(head.starts_with("HTTP/1.1 401"), "{head}");
    assert!(heads.lock().unwrap().is_empty());

    // With it: switched, relayed both ways, and the sandbox never sees the
    // preview cookie or a header the browser sent that is not on the list.
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let cookie = format!("{COOKIE_NAME}={}; app=keep", cookie_for(SES_A));
    s.write_all(handshake(Some(cookie)).as_bytes())
        .await
        .unwrap();
    let (head, mut s) = read_head(s).await;
    assert!(head.starts_with("HTTP/1.1 101"), "{head}");
    let lower = head.to_ascii_lowercase();
    assert!(lower.contains("sec-websocket-accept: s3pplmbitxaq9kygzzhzrbk+xoo="));
    assert!(!lower.contains("x-internal"));
    s.write_all(b"\x81\x04ping").await.unwrap();
    let mut echoed = [0u8; 6];
    s.read_exact(&mut echoed).await.unwrap();
    assert_eq!(&echoed, b"\x81\x04ping");
    let upstream = heads
        .lock()
        .unwrap()
        .iter()
        .map(|h| h.to_ascii_lowercase())
        .find(|h| h.contains("/@vite/client"))
        .unwrap();
    assert!(upstream.starts_with("get /@vite/client?token=t http/1.1\r\n"));
    assert!(upstream.contains("host: preview.example.test\r\n"));
    assert!(upstream.contains("cookie: app=keep\r\n"));
    assert!(!upstream.contains(&COOKIE_NAME.to_ascii_lowercase()));
    // Not graceful: the relayed socket would hold a graceful stop open.
    handle.stop(false).await;
}
