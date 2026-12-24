//! Checkpoints and undo (M1.7, decision 0043). A checkpoint is a commit on
//! the session's working branch. Undo adds a new commit whose tree is the
//! tree from before the checkpoint, and moves the branch forward only, so
//! every earlier checkpoint stays reachable (TM-051). The sandbox picks up
//! the new commit by itself (`apps/sandbox/start.sh`).

use serde::Deserialize;
use shipsure_db::{
    PgPool,
    chat::{self, NewCheckpoint},
};
use shipsure_domain::ids::{BuilderSessionId, CheckpointId, WorkspaceId};
use shipsure_github::GitHub;

use crate::WorkerError;

/// The page the seeded checkpoint changes, and how (deploy check only).
pub const SEED_PATH: &str = "frontend/index.html";
/// The page title before the seeded checkpoint.
pub const SEED_TITLE_BEFORE: &str = "<title>App</title>";
/// The page title after it.
pub const SEED_TITLE_AFTER: &str = "<title>App (ändrad)</title>";
/// The seeded checkpoint's summary.
pub const SEED_SUMMARY: &str = "Ändrade sidans titel";

fn failed(error: impl std::fmt::Display) -> WorkerError {
    WorkerError::Handler(error.to_string())
}

/// The `checkpoint.undo` message.
#[derive(Debug, Deserialize)]
struct UndoJob {
    workspace_id: String,
    session_id: String,
    checkpoint_id: String,
}

fn repository_name<'a>(github: &GitHub, repository: &'a str) -> Result<&'a str, WorkerError> {
    repository
        .strip_prefix(&format!("{}/", github.org()))
        .ok_or_else(|| failed("the repository is not in the apps organisation"))
}

/// Handle `checkpoint.undo`: add the restoring commit and record it as a
/// checkpoint of kind `undo`. Safe to repeat: when the branch already has
/// the earlier tree, nothing is committed.
///
/// # Errors
/// [`WorkerError`] to retry later (GitHub failed).
pub async fn undo(
    pool: &PgPool,
    github: &GitHub,
    payload: &serde_json::Value,
) -> Result<(), WorkerError> {
    let job: UndoJob =
        serde_json::from_value(payload.clone()).map_err(|_| failed("malformed undo job"))?;
    let workspace = WorkspaceId::parse(&job.workspace_id).map_err(failed)?;
    let session = BuilderSessionId::parse(&job.session_id).map_err(failed)?;
    let checkpoint = CheckpointId::parse(&job.checkpoint_id).map_err(failed)?;
    let Some(target) = chat::undo_target(pool, &workspace, &session, &checkpoint).await? else {
        tracing::warn!(checkpoint_id = %checkpoint, "checkpoint to undo not found");
        return Ok(());
    };
    let name = repository_name(github, &target.repository)?;
    let message = format!(
        "Ångra: {}\n\nShipsure-Undoes: {}",
        target.summary, checkpoint
    );
    let Some(commit) = github
        .restore_before(name, &target.working_branch, &target.commit_sha, &message)
        .await
        .map_err(failed)?
    else {
        tracing::info!(checkpoint_id = %checkpoint, "already undone");
        return Ok(());
    };
    let id = chat::record_checkpoint(
        pool,
        &workspace,
        &session,
        NewCheckpoint {
            commit_sha: &commit,
            summary: &target.summary,
            undoes: Some(&checkpoint),
            technical_summary: None,
        },
    )
    .await?;
    tracing::info!(session_id = %session, checkpoint_id = %id, undoes = %checkpoint, "checkpoint undone");
    Ok(())
}

/// The deploy's seeded checkpoint (M1.7 acceptance): change the page title
/// of a browser-test project's frontend on the session's branch and record
/// it as a checkpoint. Refuses any repository that is not a browser test's
/// (`e2e-…`).
///
/// # Errors
/// [`WorkerError`] if the session is not an active test session or GitHub
/// fails.
pub async fn seed(
    pool: &PgPool,
    github: &GitHub,
    workspace: &WorkspaceId,
    session: &BuilderSessionId,
) -> Result<CheckpointId, WorkerError> {
    let (repository, branch) = chat::test_session(pool, workspace, session)
        .await?
        .ok_or_else(|| failed("not an active browser-test session"))?;
    let name = repository_name(github, &repository)?;
    let commit = github
        .change_file(name, &branch, SEED_PATH, SEED_SUMMARY, |bytes| {
            String::from_utf8_lossy(bytes)
                .replacen(SEED_TITLE_BEFORE, SEED_TITLE_AFTER, 1)
                .into_bytes()
        })
        .await
        .map_err(failed)?;
    let id = chat::record_checkpoint(
        pool,
        workspace,
        session,
        NewCheckpoint {
            commit_sha: &commit,
            summary: SEED_SUMMARY,
            undoes: None,
            technical_summary: None,
        },
    )
    .await?;
    tracing::info!(session_id = %session, checkpoint_id = %id, "seeded checkpoint recorded");
    Ok(id)
}
