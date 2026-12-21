//! A repository per project (M1.5): the worker creates it in the apps
//! organisation from the templates, then protects it. Every step is safe to
//! repeat, because a failed message is delivered again.

use std::sync::Arc;

use serde::Deserialize;
use shipsure_domain::ids::{ProjectId, WorkspaceId};
use shipsure_github::{GitHub, InstallationToken, TokenScope};

use crate::{
    WorkerError,
    templates::{AppSpec, Templates, repository_name},
};

/// The `project.repository` message.
#[derive(Debug, Deserialize)]
struct Job {
    workspace_id: String,
    project_id: String,
    name: String,
    slug: String,
    web_kind: String,
    template_commit: String,
}

/// Creates project repositories.
#[derive(Debug, Clone)]
pub struct Repositories {
    github: Option<Arc<GitHub>>,
    templates: Arc<Templates>,
    topic: Option<String>,
}

fn failed(error: impl std::fmt::Display) -> WorkerError {
    WorkerError::Handler(error.to_string())
}

impl Repositories {
    /// `github` is `None` until the owner has stored the App's key; jobs
    /// then fail and stay queued for retry instead of being dropped.
    #[must_use]
    pub fn new(github: Option<GitHub>, templates: Templates) -> Self {
        Self {
            github: github.map(Arc::new),
            templates: Arc::new(templates),
            topic: None,
        }
    }

    /// Tag every repository created with the topic `shipsure-<environment>`,
    /// so the environment's test repositories can be found and deleted
    /// (decision 0041 §6).
    #[must_use]
    pub fn tagged(mut self, environment: &str) -> Self {
        self.topic = Some(format!("shipsure-{environment}"));
        self
    }

    /// The GitHub App client, if configured.
    #[must_use]
    pub fn github(&self) -> Option<Arc<GitHub>> {
        self.github.clone()
    }

    /// Handle one `project.repository` message.
    ///
    /// # Errors
    /// [`WorkerError::Handler`] if the message is malformed, the App is not
    /// configured, or GitHub refuses; [`WorkerError::Db`] if the project
    /// cannot be updated.
    pub async fn handle(
        &self,
        pool: &shipsure_db::PgPool,
        payload: &serde_json::Value,
    ) -> Result<(), WorkerError> {
        let job: Job = serde_json::from_value(payload.clone())
            .map_err(|_| failed("malformed repository job"))?;
        let workspace = WorkspaceId::parse(&job.workspace_id).map_err(failed)?;
        let project = ProjectId::parse(&job.project_id).map_err(failed)?;
        let github = self
            .github
            .as_ref()
            .ok_or_else(|| failed("the GitHub App key is not stored yet"))?;
        let repo = repository_name(&job.slug, &job.project_id);
        let files = self
            .templates
            .compose(&AppSpec {
                name: job.name.clone(),
                slug: job.slug.clone(),
                web_kind: job.web_kind.clone(),
                template_commit: job.template_commit.clone(),
            })
            .map_err(failed)?;
        github
            .create_repository(&repo, &job.name)
            .await
            .map_err(failed)?;
        if let Some(topic) = &self.topic {
            github
                .set_topics(&repo, std::slice::from_ref(topic))
                .await
                .map_err(failed)?;
        }
        if !github.is_protected(&repo).await.map_err(failed)? {
            github
                .commit_files(
                    &repo,
                    &files,
                    "Första versionen från Shipsure / First version from Shipsure",
                )
                .await
                .map_err(failed)?;
            github.protect(&repo).await.map_err(failed)?;
        }
        let full_name = format!("{}/{repo}", github.org());
        shipsure_db::tenancy::set_repository(pool, &workspace, &project, Some(&full_name), "ready")
            .await?;
        tracing::info!(project = %project, repository = %full_name, "repository ready");
        Ok(())
    }
}

/// What the deploy check proved.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CheckReport {
    /// The sandbox token pushed a new commit to `work/check`.
    pub work_branch_push_allowed: bool,
    /// The same token's push to `main` was refused.
    pub main_push_refused: bool,
    /// Its force-push to `work/check` was refused.
    pub force_push_refused: bool,
    /// It could not touch another repository.
    pub other_repository_refused: bool,
}

impl CheckReport {
    /// Whether every check passed.
    #[must_use]
    pub const fn passed(&self) -> bool {
        self.work_branch_push_allowed
            && self.main_push_refused
            && self.force_push_refused
            && self.other_repository_refused
    }
}

fn refused(status: u16) -> bool {
    !(200..300).contains(&status)
}

/// The deploy's check against the real organisation (M1.5 acceptance):
/// create a throwaway repository from the templates and protect it, then
/// with a sandbox token push a work branch (allowed), push to `main` and
/// force-push the work branch (both refused), and touch a second
/// repository (refused). Both repositories are deleted afterwards, also
/// when a step fails.
///
/// # Errors
/// [`WorkerError::Handler`] if GitHub fails along the way.
pub async fn check(
    github: &GitHub,
    templates: &Templates,
    run: &str,
) -> Result<CheckReport, WorkerError> {
    let repo = format!("platform-check-{run}");
    let other = format!("platform-check-{run}-other");
    let result = check_steps(github, templates, &repo, &other).await;
    for name in [&repo, &other] {
        if let Err(error) = github.delete_repository(name).await {
            tracing::warn!(%error, repository = %name, "could not delete a check repository");
        }
    }
    result
}

async fn check_steps(
    github: &GitHub,
    templates: &Templates,
    repo: &str,
    other: &str,
) -> Result<CheckReport, WorkerError> {
    let files = templates
        .compose(&AppSpec {
            name: "Platform check".to_owned(),
            slug: "platform-check".to_owned(),
            web_kind: "static".to_owned(),
            template_commit: "unknown".to_owned(),
        })
        .map_err(failed)?;
    github
        .create_repository(repo, "Deploy check; deleted at once")
        .await
        .map_err(failed)?;
    github
        .commit_files(repo, &files, "Platform check")
        .await
        .map_err(failed)?;
    github.protect(repo).await.map_err(failed)?;
    github
        .create_repository(other, "Deploy check; deleted at once")
        .await
        .map_err(failed)?;

    let sandbox: InstallationToken = github
        .token(&TokenScope::sandbox(repo))
        .await
        .map_err(failed)?;
    let push = |branch: &'static str, force: bool, target: &str| {
        let target = target.to_owned();
        let sandbox = sandbox.clone();
        async move {
            github
                .try_push(&sandbox, &target, branch, force)
                .await
                .map(|s| s.as_u16())
                .map_err(failed)
        }
    };
    let work = push("work/check", false, repo).await?;
    let main = push("main", false, repo).await?;
    let force = push("work/check", true, repo).await?;
    let elsewhere = push("work/check", false, other).await?;
    tracing::info!(work, main, force, elsewhere, "check statuses");
    Ok(CheckReport {
        work_branch_push_allowed: !refused(work),
        main_push_refused: refused(main),
        force_push_refused: refused(force),
        other_repository_refused: refused(elsewhere),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_passes_only_when_every_check_did() {
        let all = CheckReport {
            work_branch_push_allowed: true,
            main_push_refused: true,
            force_push_refused: true,
            other_repository_refused: true,
        };
        assert!(all.passed());
        assert!(
            !CheckReport {
                main_push_refused: false,
                ..all
            }
            .passed()
        );
        assert!(!CheckReport::default().passed());
        assert!(refused(422) && refused(404) && !refused(201) && !refused(200));
    }
}
