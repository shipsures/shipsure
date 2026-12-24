//! Builder sandboxes (docs/plan/08, decisions 0034 and 0041): one isolated
//! task per builder session, with no cloud credentials, reaching only the
//! egress proxy. The platform starts, watches, finds and stops them through
//! this interface; `crates/providers/aws` implements it with ECS on Fargate.

use std::{fmt, future::Future, net::Ipv4Addr};

/// What a sandbox starts with. Everything here ends up inside the sandbox,
/// so it holds only what the session needs: one repository, its working
/// branch, and the session's model-proxy credential, with which it fetches
/// short GitHub tokens through the model proxy (decision 0045 §3).
#[derive(Clone, PartialEq, Eq)]
pub struct SandboxSpec {
    /// The builder session (`ses_…`); the sandbox is found by it.
    pub session_id: String,
    /// `<organisation>/<name>` of the app repository.
    pub repository: String,
    /// The session's working branch, `work/<session-id>`.
    pub branch: String,
    /// The session's model-proxy credential (decision 0045 §3; TM-015).
    pub model_token: String,
    /// `static` or `server` (decision 0005): which development server runs.
    pub web_kind: String,
}

impl fmt::Debug for SandboxSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SandboxSpec")
            .field("session_id", &self.session_id)
            .field("repository", &self.repository)
            .field("branch", &self.branch)
            .field("model_token", &"<redacted>")
            .field("web_kind", &self.web_kind)
            .finish()
    }
}

impl SandboxSpec {
    /// The port the preview proxy forwards to for this web kind: Next.js
    /// on 3000, Vite on 5173.
    #[must_use]
    pub fn preview_port(&self) -> u16 {
        preview_port(&self.web_kind)
    }
}

/// The preview port for a web kind. Anything but `server` is static.
#[must_use]
pub fn preview_port(web_kind: &str) -> u16 {
    if web_kind == "server" { 3000 } else { 5173 }
}

/// The only ports a preview may be served from.
pub const PREVIEW_PORTS: [u16; 2] = [3000, 5173];

/// Where a sandbox stands, as the cloud reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxState {
    /// Accepted, not yet running (image pull, start-up).
    Starting,
    /// Running.
    Running,
    /// Stopped or stopping, for any reason.
    Stopped,
}

/// A running sandbox's address, for the preview proxy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SandboxAddress {
    /// Private address inside the sandbox subnets.
    pub ip: Ipv4Addr,
    /// The preview port recorded when the sandbox started.
    pub port: u16,
}

/// Failures talking to the sandbox runtime.
#[derive(Debug, thiserror::Error)]
pub enum SandboxError {
    /// The runtime refused or failed the request; retry later.
    #[error("sandbox runtime: {0}")]
    Runtime(String),
    /// The runtime could not place the sandbox (capacity); retry later.
    #[error("no capacity: {0}")]
    Capacity(String),
}

/// Starting, watching, finding and stopping sandboxes.
pub trait Sandboxes: Send + Sync {
    /// Start a sandbox for `spec`; returns the runtime's reference for it
    /// (an opaque string the platform stores and passes back).
    fn create_sandbox(
        &self,
        spec: &SandboxSpec,
    ) -> impl Future<Output = Result<String, SandboxError>> + Send;

    /// The state of the sandbox `reference`; `Stopped` if it is unknown.
    fn sandbox_status(
        &self,
        reference: &str,
    ) -> impl Future<Output = Result<SandboxState, SandboxError>> + Send;

    /// Stop the sandbox `reference`. Stopping a stopped sandbox succeeds.
    fn stop_sandbox(
        &self,
        reference: &str,
        reason: &str,
    ) -> impl Future<Output = Result<(), SandboxError>> + Send;

    /// The address of the running sandbox started for `session_id`, if one
    /// is running. The answer comes from the runtime, never from a request.
    fn find_sandbox(
        &self,
        session_id: &str,
    ) -> impl Future<Output = Result<Option<SandboxAddress>, SandboxError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_ports_follow_the_web_kind() {
        assert_eq!(preview_port("server"), 3000);
        assert_eq!(preview_port("static"), 5173);
        assert_eq!(preview_port("anything"), 5173);
        assert!(PREVIEW_PORTS.contains(&preview_port("server")));
    }

    #[test]
    fn the_token_never_shows_in_debug_output() {
        let spec = SandboxSpec {
            session_id: "ses_1".into(),
            repository: "org/app".into(),
            branch: "work/ses_1".into(),
            model_token: "v1.model.secret_value".into(),
            web_kind: "static".into(),
        };
        let shown = format!("{spec:?}");
        assert!(!shown.contains("secret_value"));
        assert!(shown.contains("<redacted>"));
        assert_eq!(spec.preview_port(), 5173);
    }
}
