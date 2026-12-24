//! Builder sandboxes (M1.6, decision 0041): the worker starts a session's
//! sandbox on `session.start`, stops it on `session.stop`, and a reaper
//! keeps sessions and sandboxes in step: a started sandbox becomes
//! `running`, a vanished one `failed`, and a sandbox idle for 15 minutes or
//! up for 4 hours is stopped (TM-052). Every step is safe to repeat.

use std::{
    future::Future,
    pin::Pin,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::Deserialize;
use shipsure_db::{PgPool, builder};
use shipsure_domain::{
    ids::{BuilderSessionId, WorkspaceId},
    model::ModelKeys,
};
use shipsure_github::GitHub;
use shipsure_providers::sandbox::{SandboxError, SandboxSpec, SandboxState, Sandboxes};

use crate::WorkerError;

/// A sandbox with no activity for this long is stopped.
pub const IDLE_LIMIT: Duration = Duration::from_secs(15 * 60);
/// No sandbox runs longer than this.
pub const LIFETIME_LIMIT: Duration = Duration::from_secs(4 * 60 * 60);
/// A session whose sandbox is not running by then has failed to start.
pub const START_LIMIT: Duration = Duration::from_secs(15 * 60);

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// [`Sandboxes`] behind a trait object, so the handler is not generic.
pub trait SandboxRuntime: Send + Sync {
    /// See [`Sandboxes::create_sandbox`].
    fn create<'a>(&'a self, spec: &'a SandboxSpec) -> BoxFuture<'a, Result<String, SandboxError>>;
    /// See [`Sandboxes::sandbox_status`].
    fn status<'a>(
        &'a self,
        reference: &'a str,
    ) -> BoxFuture<'a, Result<SandboxState, SandboxError>>;
    /// See [`Sandboxes::stop_sandbox`].
    fn stop<'a>(
        &'a self,
        reference: &'a str,
        reason: &'a str,
    ) -> BoxFuture<'a, Result<(), SandboxError>>;
}

impl<T: Sandboxes> SandboxRuntime for T {
    fn create<'a>(&'a self, spec: &'a SandboxSpec) -> BoxFuture<'a, Result<String, SandboxError>> {
        Box::pin(self.create_sandbox(spec))
    }
    fn status<'a>(
        &'a self,
        reference: &'a str,
    ) -> BoxFuture<'a, Result<SandboxState, SandboxError>> {
        Box::pin(self.sandbox_status(reference))
    }
    fn stop<'a>(
        &'a self,
        reference: &'a str,
        reason: &'a str,
    ) -> BoxFuture<'a, Result<(), SandboxError>> {
        Box::pin(self.stop_sandbox(reference, reason))
    }
}

/// The `session.start` and `session.stop` messages.
#[derive(Debug, Deserialize)]
struct Job {
    workspace_id: String,
    session_id: String,
    #[serde(default)]
    reason: Option<String>,
}

/// Starts, stops and reaps sandboxes.
#[derive(Clone)]
pub struct Sessions {
    sandboxes: Arc<dyn SandboxRuntime>,
    github: Option<Arc<GitHub>>,
    model_keys: Arc<ModelKeys>,
}

impl std::fmt::Debug for Sessions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sessions")
            .field("github", &self.github.is_some())
            .finish_non_exhaustive()
    }
}

fn failed(error: impl std::fmt::Display) -> WorkerError {
    WorkerError::Handler(error.to_string())
}

impl Sessions {
    /// `github` is `None` until the owner has stored the App's key; start
    /// jobs then fail and wait for a retry. `model_keys` signs each
    /// sandbox's model-proxy credential (decision 0045 §3).
    #[must_use]
    pub fn new(
        sandboxes: Arc<dyn SandboxRuntime>,
        github: Option<Arc<GitHub>>,
        model_keys: Arc<ModelKeys>,
    ) -> Self {
        Self {
            sandboxes,
            github,
            model_keys,
        }
    }

    fn ids(job: &Job) -> Result<(WorkspaceId, BuilderSessionId), WorkerError> {
        Ok((
            WorkspaceId::parse(&job.workspace_id).map_err(failed)?,
            BuilderSessionId::parse(&job.session_id).map_err(failed)?,
        ))
    }

    /// Handle `session.start`: create the work branch, sign the session's
    /// model-proxy credential, start the sandbox and record it. The sandbox
    /// fetches GitHub tokens through the model proxy (decision 0045 §3).
    ///
    /// # Errors
    /// [`WorkerError`] to retry later (GitHub or the sandbox runtime failed).
    pub async fn start(
        &self,
        pool: &PgPool,
        payload: &serde_json::Value,
    ) -> Result<(), WorkerError> {
        let job: Job =
            serde_json::from_value(payload.clone()).map_err(|_| failed("malformed session job"))?;
        let (workspace, session) = Self::ids(&job)?;
        let Some(start) = builder::session_for_start(pool, &workspace, &session).await? else {
            tracing::warn!(session_id = %session, "session to start not found");
            return Ok(());
        };
        if start.state != "starting" && start.state != "running" {
            return Ok(());
        }
        if let Some(reference) = &start.sandbox {
            // Started before (a redelivered message): nothing to do unless it died.
            if self.sandboxes.status(reference).await.map_err(failed)? == SandboxState::Stopped {
                builder::end_session(pool, &workspace, &session, "failed", "sandbox-stopped")
                    .await?;
            }
            return Ok(());
        }
        let github = self
            .github
            .as_ref()
            .ok_or_else(|| failed("the GitHub App key is not stored yet"))?;
        let name = start
            .repository
            .strip_prefix(&format!("{}/", github.org()))
            .ok_or_else(|| failed("the repository is not in the apps organisation"))?;
        github
            .create_branch(name, &start.working_branch)
            .await
            .map_err(failed)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let model_token = self
            .model_keys
            .issue(session.as_str(), workspace.as_str(), now)
            .map_err(failed)?;
        let spec = SandboxSpec {
            session_id: session.to_string(),
            repository: start.repository.clone(),
            branch: start.working_branch.clone(),
            model_token,
            web_kind: start.web_kind.clone(),
        };
        let reference = self.sandboxes.create(&spec).await.map_err(failed)?;
        if builder::set_sandbox(pool, &workspace, &session, &reference, "starting").await? {
            tracing::info!(session_id = %session, web_kind = %start.web_kind, "sandbox started");
        } else {
            // Stopped while it started: stop the new sandbox at once.
            self.sandboxes
                .stop(&reference, "session-ended")
                .await
                .map_err(failed)?;
        }
        Ok(())
    }

    /// Handle `session.stop`: stop the sandbox and end the session.
    ///
    /// # Errors
    /// [`WorkerError`] to retry later (the sandbox runtime failed).
    pub async fn stop(
        &self,
        pool: &PgPool,
        payload: &serde_json::Value,
    ) -> Result<(), WorkerError> {
        let job: Job =
            serde_json::from_value(payload.clone()).map_err(|_| failed("malformed session job"))?;
        let (workspace, session) = Self::ids(&job)?;
        let reason = job.reason.as_deref().unwrap_or("stopped-by-user");
        let Some(start) = builder::session_for_start(pool, &workspace, &session).await? else {
            return Ok(());
        };
        if let Some(reference) = &start.sandbox {
            self.sandboxes
                .stop(reference, reason)
                .await
                .map_err(failed)?;
        }
        if builder::end_session(pool, &workspace, &session, "stopped", reason).await? {
            tracing::info!(session_id = %session, reason, "sandbox stopped");
        }
        Ok(())
    }

    /// One pass of the reaper over every active session. Returns how many
    /// sessions it ended.
    ///
    /// # Errors
    /// [`WorkerError::Db`] if the sessions cannot be listed. A failure on one
    /// session is logged and the pass goes on.
    pub async fn reap(&self, pool: &PgPool) -> Result<usize, WorkerError> {
        let mut ended = 0;
        for s in builder::active_sessions(pool).await? {
            match self.reap_one(pool, &s).await {
                Ok(true) => ended += 1,
                Ok(false) => {}
                Err(error) => {
                    tracing::warn!(session_id = %s.id, %error, "reaper could not update a session")
                }
            }
        }
        Ok(ended)
    }

    async fn end(
        &self,
        pool: &PgPool,
        s: &builder::ActiveSession,
        state: &str,
        reason: &str,
    ) -> Result<bool, WorkerError> {
        if let Some(reference) = &s.sandbox {
            self.sandboxes
                .stop(reference, reason)
                .await
                .map_err(failed)?;
        }
        let ended = builder::end_session(pool, &s.workspace, &s.id, state, reason).await?;
        if ended {
            tracing::info!(session_id = %s.id, state, reason, age_seconds = s.age_seconds, "session ended by the reaper");
        }
        Ok(ended)
    }

    async fn reap_one(
        &self,
        pool: &PgPool,
        s: &builder::ActiveSession,
    ) -> Result<bool, WorkerError> {
        let secs = |d: Duration| i64::try_from(d.as_secs()).unwrap_or(i64::MAX);
        if s.age_seconds >= secs(LIFETIME_LIMIT) {
            return self.end(pool, s, "stopped", "time-limit").await;
        }
        if s.idle_seconds >= secs(IDLE_LIMIT) {
            return self.end(pool, s, "stopped", "idle").await;
        }
        let Some(reference) = &s.sandbox else {
            if s.age_seconds >= secs(START_LIMIT) {
                return self.end(pool, s, "failed", "start-timeout").await;
            }
            return Ok(false);
        };
        match self.sandboxes.status(reference).await.map_err(failed)? {
            SandboxState::Running => {
                if s.state == "starting"
                    && builder::set_sandbox(pool, &s.workspace, &s.id, reference, "running").await?
                {
                    tracing::info!(session_id = %s.id, sandbox_ready_seconds = s.age_seconds, "sandbox running");
                }
                Ok(false)
            }
            SandboxState::Starting if s.age_seconds >= secs(START_LIMIT) => {
                self.end(pool, s, "failed", "start-timeout").await
            }
            SandboxState::Starting => Ok(false),
            SandboxState::Stopped => self.end(pool, s, "failed", "sandbox-stopped").await,
        }
    }
}

/// Delete the repositories an environment's browser tests created: those
/// tagged `shipsure-<environment>` whose names start with `e2e-` (decision
/// 0041 §6). Returns their names.
///
/// # Errors
/// [`WorkerError::Handler`] if GitHub fails.
pub async fn cleanup_test_repositories(
    github: &GitHub,
    environment: &str,
) -> Result<Vec<String>, WorkerError> {
    let topic = format!("shipsure-{environment}");
    let mut deleted = Vec::new();
    for name in github
        .repositories_with_topic(&topic)
        .await
        .map_err(failed)?
    {
        if name.starts_with("e2e-") {
            github.delete_repository(&name).await.map_err(failed)?;
            deleted.push(name);
        }
    }
    Ok(deleted)
}
