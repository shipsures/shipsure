//! Container health probe. The runtime images have no shell and no HTTP
//! client, so each binary answers `<binary> healthcheck` by calling its own
//! `/healthz` over loopback. ECS runs this as the container health check.

use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    time::Duration,
};

/// How long the probe waits to connect, write and read.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(2);

/// Why a probe failed.
#[derive(Debug, thiserror::Error)]
pub enum ProbeError {
    /// The bind address has no usable port.
    #[error("invalid bind address {0}")]
    Address(String),
    /// Connecting, writing or reading failed or timed out.
    #[error("health endpoint unreachable")]
    Io(#[from] std::io::Error),
    /// The endpoint answered with something other than HTTP 200.
    #[error("health endpoint answered: {0}")]
    Status(String),
}

/// The loopback address for a service bound to `bind` (for example
/// `0.0.0.0:8080` becomes `127.0.0.1:8080`).
///
/// # Errors
/// [`ProbeError::Address`] when `bind` is not `host:port`.
pub fn loopback(bind: &str) -> Result<SocketAddr, ProbeError> {
    let port = bind
        .rsplit_once(':')
        .and_then(|(_, p)| p.parse::<u16>().ok())
        .ok_or_else(|| ProbeError::Address(bind.to_owned()))?;
    Ok(SocketAddr::from(([127, 0, 0, 1], port)))
}

/// `GET /healthz` on `addr`; succeeds only on HTTP 200.
///
/// # Errors
/// [`ProbeError`] when the endpoint cannot be reached in time or is not healthy.
pub fn healthz(addr: SocketAddr, timeout: Duration) -> Result<(), ProbeError> {
    let mut stream = TcpStream::connect_timeout(&addr, timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    stream.write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
    let mut head = [0_u8; 64];
    let n = stream.read(&mut head)?;
    let status_line = String::from_utf8_lossy(&head[..n]);
    let status_line = status_line.lines().next().unwrap_or_default();
    if status_line.starts_with("HTTP/1.1 200") || status_line.starts_with("HTTP/1.0 200") {
        Ok(())
    } else {
        Err(ProbeError::Status(status_line.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, thread};

    fn serve_once(response: &'static [u8]) -> Result<SocketAddr, std::io::Error> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        thread::spawn(move || {
            if let Ok((mut conn, _)) = listener.accept() {
                let mut buf = [0_u8; 256];
                let _ = conn.read(&mut buf);
                let _ = conn.write_all(response);
            }
        });
        Ok(addr)
    }

    #[test]
    fn healthy_endpoint_passes() -> Result<(), ProbeError> {
        let addr = serve_once(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n")?;
        healthz(addr, PROBE_TIMEOUT)
    }

    #[test]
    fn unhealthy_endpoint_fails() -> Result<(), ProbeError> {
        let addr = serve_once(b"HTTP/1.1 503 Service Unavailable\r\n\r\n")?;
        assert!(matches!(
            healthz(addr, PROBE_TIMEOUT),
            Err(ProbeError::Status(_))
        ));
        Ok(())
    }

    #[test]
    fn closed_port_fails() -> Result<(), ProbeError> {
        let addr = TcpListener::bind("127.0.0.1:0")?.local_addr()?; // listener dropped: port closed
        assert!(matches!(
            healthz(addr, PROBE_TIMEOUT),
            Err(ProbeError::Io(_))
        ));
        Ok(())
    }

    #[test]
    fn loopback_keeps_the_port() -> Result<(), ProbeError> {
        assert_eq!(
            loopback("0.0.0.0:8081")?,
            SocketAddr::from(([127, 0, 0, 1], 8081))
        );
        assert!(loopback("no-port").is_err());
        Ok(())
    }
}
