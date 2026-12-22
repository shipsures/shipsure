//! The platform GitHub App (plan section 9, M1.5). All GitHub calls live in
//! this crate.
//!
//! - **Tokens:** the App signs a short JWT with its private key and
//!   exchanges it for an installation token. Each token is limited to the
//!   repositories and permissions one job needs, and expires within the hour
//!   (TM-048).
//! - **Repositories:** created in the apps organisation, filled with the
//!   template files in one commit, then protected by rulesets (TM-051):
//!   - `main` has no direct pushes, deletion or force-pushes, applying to
//!     everyone (no bypass actors);
//!   - `work/*` refuses force-pushes and deletion.
//! - **Webhooks:** [`webhook::verify`] checks the HMAC-SHA256 signature
//!   (TM-014).
#![forbid(unsafe_code)]

pub mod webhook;

use std::{
    collections::BTreeMap,
    fmt,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use reqwest::{Method, StatusCode};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

/// Timeout for every GitHub call.
pub const TIMEOUT: Duration = Duration::from_secs(10);
/// GitHub's REST API version this crate speaks.
pub const API_VERSION: &str = "2022-11-28";

/// The App's identity. Built from the secret the owner stored; the key never
/// leaves this struct and is not printed.
#[derive(Clone)]
pub struct AppCredentials {
    /// App id.
    pub app_id: u64,
    /// Installation id in the apps organisation.
    pub installation_id: u64,
    key: EncodingKey,
}

impl fmt::Debug for AppCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppCredentials")
            .field("app_id", &self.app_id)
            .field("installation_id", &self.installation_id)
            .finish_non_exhaustive()
    }
}

/// The first line of a PKCS#1 PEM key, the form GitHub gives App keys in.
/// Built from parts so secret scanning does not take the code for a key.
pub const PEM_BEGIN: &str = concat!("-----BEGIN RSA ", "PRIVATE KEY-----");
/// The last line of a PKCS#1 PEM key.
pub const PEM_END: &str = concat!("-----END RSA ", "PRIVATE KEY-----");

/// The DER bytes of a PKCS#1 PEM key ([`PEM_BEGIN`] … [`PEM_END`]).
fn pem_to_der(pem: &str) -> Result<Vec<u8>, GitHubError> {
    let body = pem
        .trim()
        .strip_prefix(PEM_BEGIN)
        .and_then(|rest| rest.strip_suffix(PEM_END))
        .ok_or(GitHubError::Credentials)?;
    let compact: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    let der = STANDARD
        .decode(compact)
        .map_err(|_| GitHubError::Credentials)?;
    // Signing would fail later on a key that is not RSA; check it now.
    aws_lc_rs::rsa::KeyPair::from_der(&der).map_err(|_| GitHubError::Credentials)?;
    Ok(der)
}

/// The secret's JSON shape: `{"app_id": …, "installation_id": …,
/// "private_key": "<PKCS#1 PEM>"}`.
#[derive(Deserialize)]
struct StoredSecret {
    app_id: u64,
    installation_id: u64,
    private_key: String,
}

impl AppCredentials {
    /// Parse the stored secret.
    ///
    /// # Errors
    /// [`GitHubError::Credentials`] if it is not the expected JSON or the key
    /// is not an RSA private key in PEM form. The error never includes the
    /// secret.
    pub fn from_secret(json: &str) -> Result<Self, GitHubError> {
        let stored: StoredSecret =
            serde_json::from_str(json).map_err(|_| GitHubError::Credentials)?;
        let key = EncodingKey::from_rsa_der(&pem_to_der(&stored.private_key)?);
        Ok(Self {
            app_id: stored.app_id,
            installation_id: stored.installation_id,
            key,
        })
    }

    /// A JWT for the App itself, valid for nine minutes (GitHub allows ten),
    /// issued a minute in the past to allow for clock drift.
    ///
    /// # Errors
    /// [`GitHubError::Credentials`] if signing fails.
    pub fn app_jwt(&self, now: SystemTime) -> Result<String, GitHubError> {
        #[derive(Serialize)]
        struct Claims {
            iat: u64,
            exp: u64,
            iss: String,
        }
        let now = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let claims = Claims {
            iat: now.saturating_sub(60),
            exp: now + 9 * 60,
            iss: self.app_id.to_string(),
        };
        jsonwebtoken::encode(&Header::new(Algorithm::RS256), &claims, &self.key)
            .map_err(|_| GitHubError::Credentials)
    }
}

/// Errors from GitHub calls. They name the call and status, never a token
/// or key.
#[derive(Debug, thiserror::Error)]
pub enum GitHubError {
    /// The stored App secret is missing or malformed.
    #[error("GitHub App credentials are missing or invalid")]
    Credentials,
    /// GitHub could not be reached or timed out.
    #[error("GitHub unreachable during {0}")]
    Unreachable(&'static str),
    /// GitHub answered with an unexpected status.
    #[error("GitHub refused {call}: {status}")]
    Status {
        /// The call.
        call: &'static str,
        /// The HTTP status.
        status: u16,
    },
    /// GitHub answered with something that does not parse.
    #[error("unexpected GitHub answer to {0}")]
    Answer(&'static str),
    /// A name or path this crate does not accept.
    #[error("invalid {0}")]
    Invalid(&'static str),
}

/// What an installation token may do. Each job asks for the least it needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TokenScope {
    /// Repository names (in the organisation). Empty means every repository
    /// of the installation, which only repository creation needs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub repositories: Vec<String>,
    /// Permission name to `read` or `write`.
    pub permissions: BTreeMap<&'static str, &'static str>,
}

impl TokenScope {
    /// The build sandbox's token: read and write contents on one repository
    /// and nothing else. The rulesets refuse its pushes to `main` and its
    /// force-pushes to `work/*` (TM-048, TM-051).
    #[must_use]
    pub fn sandbox(repository: &str) -> Self {
        Self {
            repositories: vec![repository.to_owned()],
            permissions: BTreeMap::from([("contents", "write")]),
        }
    }

    /// The worker's token for setting up one repository: contents and its
    /// rulesets.
    #[must_use]
    pub fn setup(repository: &str) -> Self {
        Self {
            repositories: vec![repository.to_owned()],
            permissions: BTreeMap::from([("administration", "write"), ("contents", "write")]),
        }
    }

    /// The worker's token for creating repositories in the organisation.
    #[must_use]
    pub fn create_repositories() -> Self {
        Self {
            repositories: Vec::new(),
            permissions: BTreeMap::from([("administration", "write")]),
        }
    }
}

/// A short-lived installation token. Its `Debug` form hides the value.
#[derive(Clone, PartialEq, Eq)]
pub struct InstallationToken(String);

impl InstallationToken {
    /// The value, for an `Authorization` header or a git credential.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for InstallationToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("InstallationToken(…)")
    }
}

/// A file for the first commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// Path in the repository, with `/` separators.
    pub path: String,
    /// Contents.
    pub bytes: Vec<u8>,
}

/// GitHub repository names: letters, digits, `-`, `_` and `.`, at most 100
/// characters, not `.` or `..`.
fn valid_repo_name(name: &str) -> Result<&str, GitHubError> {
    let ok = (1..=100).contains(&name.len())
        && name != "."
        && name != ".."
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    if ok {
        Ok(name)
    } else {
        Err(GitHubError::Invalid("repository name"))
    }
}

/// `work/ses_<26 characters>` (decision 0040: sessions work on their own
/// branch).
fn valid_work_branch(branch: &str) -> bool {
    branch.strip_prefix("work/ses_").is_some_and(|rest| {
        rest.len() == 26
            && rest
                .bytes()
                .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
    })
}

/// A GitHub topic: lowercase letters, digits and hyphens, at most 50.
fn valid_topic(topic: &str) -> bool {
    (1..=50).contains(&topic.len())
        && !topic.starts_with('-')
        && topic
            .bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase() || b == b'-')
}

fn valid_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 1024
        && !path.starts_with('/')
        && path
            .split('/')
            .all(|s| !s.is_empty() && s != "." && s != ".." && s != ".git")
}

/// A branch's head: its commit and that commit's tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    /// The commit id.
    pub commit: String,
    /// The commit's tree id.
    pub tree: String,
}

#[derive(Debug, Deserialize)]
struct Sha {
    sha: String,
}

#[derive(Debug, Deserialize)]
struct CommitObject {
    tree: Sha,
    #[serde(default)]
    parents: Vec<Sha>,
}

/// A full commit id: 40 lowercase hexadecimal characters.
#[must_use]
pub fn valid_sha(sha: &str) -> bool {
    sha.len() == 40
        && sha
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The GitHub API for one organisation.
#[derive(Clone)]
pub struct GitHub {
    http: reqwest::Client,
    api: String,
    org: String,
    credentials: AppCredentials,
}

impl fmt::Debug for GitHub {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GitHub")
            .field("api", &self.api)
            .field("org", &self.org)
            .finish_non_exhaustive()
    }
}

/// The rulesets every app repository gets (TM-051). No bypass actors: they
/// apply to the App and to organisation owners alike.
#[must_use]
pub fn rulesets() -> [Value; 2] {
    [
        json!({
            "name": "platform: main",
            "target": "branch",
            "enforcement": "active",
            "bypass_actors": [],
            "conditions": { "ref_name": { "include": ["~DEFAULT_BRANCH"], "exclude": [] } },
            "rules": [
                { "type": "deletion" },
                { "type": "non_fast_forward" },
                { "type": "pull_request", "parameters": {
                    "required_approving_review_count": 0,
                    "dismiss_stale_reviews_on_push": true,
                    "require_code_owner_review": false,
                    "require_last_push_approval": false,
                    "required_review_thread_resolution": false
                } }
            ]
        }),
        json!({
            "name": "platform: work branches",
            "target": "branch",
            "enforcement": "active",
            "bypass_actors": [],
            "conditions": { "ref_name": { "include": ["refs/heads/work/**"], "exclude": [] } },
            "rules": [ { "type": "deletion" }, { "type": "non_fast_forward" } ]
        }),
    ]
}

impl GitHub {
    /// A client for `org` at `https://api.github.com`.
    ///
    /// # Errors
    /// If the HTTP client cannot be built.
    pub fn new(org: &str, credentials: AppCredentials) -> Result<Self, GitHubError> {
        Self::with_api("https://api.github.com", org, credentials, true)
    }

    /// A client for another API base (tests use a local stand-in, so HTTPS
    /// is not required there).
    ///
    /// # Errors
    /// If the HTTP client cannot be built.
    pub fn with_api(
        api: &str,
        org: &str,
        credentials: AppCredentials,
        https_only: bool,
    ) -> Result<Self, GitHubError> {
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .https_only(https_only)
            .user_agent("shipsure-platform")
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| GitHubError::Unreachable("client"))?;
        Ok(Self {
            http,
            api: api.trim_end_matches('/').to_owned(),
            org: org.to_owned(),
            credentials,
        })
    }

    /// The organisation.
    #[must_use]
    pub fn org(&self) -> &str {
        &self.org
    }

    async fn send(
        &self,
        call: &'static str,
        method: Method,
        path: &str,
        bearer: &str,
        body: Option<&Value>,
    ) -> Result<(StatusCode, Value), GitHubError> {
        let mut req = self
            .http
            .request(method, format!("{}{path}", self.api))
            .bearer_auth(bearer)
            .header("accept", "application/vnd.github+json")
            .header("x-github-api-version", API_VERSION);
        if let Some(b) = body {
            req = req.json(b);
        }
        let res = req
            .send()
            .await
            .map_err(|_| GitHubError::Unreachable(call))?;
        let status = res.status();
        let value = if status == StatusCode::NO_CONTENT {
            Value::Null
        } else {
            res.json().await.unwrap_or(Value::Null)
        };
        Ok((status, value))
    }

    async fn expect<T: DeserializeOwned>(
        &self,
        call: &'static str,
        method: Method,
        path: &str,
        bearer: &str,
        body: Option<&Value>,
        ok: &[StatusCode],
    ) -> Result<T, GitHubError> {
        let (status, value) = self.send(call, method, path, bearer, body).await?;
        if !ok.contains(&status) {
            return Err(GitHubError::Status {
                call,
                status: status.as_u16(),
            });
        }
        serde_json::from_value(value).map_err(|_| GitHubError::Answer(call))
    }

    /// An installation token limited to `scope`.
    ///
    /// # Errors
    /// [`GitHubError`] if GitHub refuses or cannot be reached.
    pub async fn token(&self, scope: &TokenScope) -> Result<InstallationToken, GitHubError> {
        #[derive(Deserialize)]
        struct Answer {
            token: String,
        }
        for name in &scope.repositories {
            valid_repo_name(name)?;
        }
        let jwt = self.credentials.app_jwt(SystemTime::now())?;
        let body = serde_json::to_value(scope).map_err(|_| GitHubError::Invalid("scope"))?;
        let answer: Answer = self
            .expect(
                "installation token",
                Method::POST,
                &format!(
                    "/app/installations/{}/access_tokens",
                    self.credentials.installation_id
                ),
                &jwt,
                Some(&body),
                &[StatusCode::CREATED],
            )
            .await?;
        Ok(InstallationToken(answer.token))
    }

    /// Create a public repository in the organisation (decision 0040), with
    /// a first commit so the Git data API can build on it. An existing
    /// repository with this name is reused (retries are safe).
    ///
    /// # Errors
    /// [`GitHubError`] if GitHub refuses.
    pub async fn create_repository(
        &self,
        name: &str,
        description: &str,
    ) -> Result<(), GitHubError> {
        valid_repo_name(name)?;
        let token = self.token(&TokenScope::create_repositories()).await?;
        let body = json!({
            "name": name,
            "description": description,
            "private": false,
            "auto_init": true,
            "has_issues": false,
            "has_projects": false,
            "has_wiki": false,
            "allow_merge_commit": false,
            "allow_rebase_merge": false,
            "allow_squash_merge": true,
            "delete_branch_on_merge": false
        });
        let (status, _) = self
            .send(
                "create repository",
                Method::POST,
                &format!("/orgs/{}/repos", self.org),
                token.expose(),
                Some(&body),
            )
            .await?;
        match status {
            StatusCode::CREATED => Ok(()),
            // 422: the name exists in the organisation; a retry after a
            // partial run reuses it.
            StatusCode::UNPROCESSABLE_ENTITY => Ok(()),
            other => Err(GitHubError::Status {
                call: "create repository",
                status: other.as_u16(),
            }),
        }
    }

    /// The commit `main` points at, waiting briefly for a new repository's
    /// first commit to appear.
    async fn main_head(
        &self,
        repo: &str,
        token: &InstallationToken,
    ) -> Result<String, GitHubError> {
        #[derive(Deserialize)]
        struct Ref {
            object: Object,
        }
        #[derive(Deserialize)]
        struct Object {
            sha: String,
        }
        for attempt in 0..10u32 {
            let (status, value) = self
                .send(
                    "read main",
                    Method::GET,
                    &format!("/repos/{}/{repo}/git/ref/heads/main", self.org),
                    token.expose(),
                    None,
                )
                .await?;
            if status == StatusCode::OK {
                let r: Ref =
                    serde_json::from_value(value).map_err(|_| GitHubError::Answer("read main"))?;
                return Ok(r.object.sha);
            }
            if status != StatusCode::NOT_FOUND && status != StatusCode::CONFLICT {
                return Err(GitHubError::Status {
                    call: "read main",
                    status: status.as_u16(),
                });
            }
            tokio::time::sleep(Duration::from_millis(500 * u64::from(attempt + 1))).await;
        }
        Err(GitHubError::Status {
            call: "read main",
            status: 404,
        })
    }

    /// Commit `files` as the whole tree of `main` (replacing the first
    /// commit's README) and return the new commit id. Must run before
    /// [`GitHub::protect`], which forbids direct pushes to `main`.
    ///
    /// # Errors
    /// [`GitHubError`] if GitHub refuses or a path is invalid.
    pub async fn commit_files(
        &self,
        repo: &str,
        files: &[File],
        message: &str,
    ) -> Result<String, GitHubError> {
        #[derive(Deserialize)]
        struct Sha {
            sha: String,
        }
        valid_repo_name(repo)?;
        if files.is_empty() || files.iter().any(|f| !valid_path(&f.path)) {
            return Err(GitHubError::Invalid("file path"));
        }
        let token = self.token(&TokenScope::setup(repo)).await?;
        let parent = self.main_head(repo, &token).await?;
        let mut tree = Vec::with_capacity(files.len());
        for file in files {
            let blob: Sha = self
                .expect(
                    "create blob",
                    Method::POST,
                    &format!("/repos/{}/{repo}/git/blobs", self.org),
                    token.expose(),
                    Some(&json!({ "content": STANDARD.encode(&file.bytes), "encoding": "base64" })),
                    &[StatusCode::CREATED],
                )
                .await?;
            tree.push(
                json!({ "path": file.path, "mode": "100644", "type": "blob", "sha": blob.sha }),
            );
        }
        let tree: Sha = self
            .expect(
                "create tree",
                Method::POST,
                &format!("/repos/{}/{repo}/git/trees", self.org),
                token.expose(),
                Some(&json!({ "tree": tree })),
                &[StatusCode::CREATED],
            )
            .await?;
        let commit: Sha = self
            .expect(
                "create commit",
                Method::POST,
                &format!("/repos/{}/{repo}/git/commits", self.org),
                token.expose(),
                Some(&json!({ "message": message, "tree": tree.sha, "parents": [parent] })),
                &[StatusCode::CREATED],
            )
            .await?;
        self.expect::<Value>(
            "update main",
            Method::PATCH,
            &format!("/repos/{}/{repo}/git/refs/heads/main", self.org),
            token.expose(),
            Some(&json!({ "sha": commit.sha, "force": false })),
            &[StatusCode::OK],
        )
        .await?;
        Ok(commit.sha)
    }

    /// Apply the platform's rulesets ([`rulesets`]) to `repo`. Rulesets that
    /// already exist by name are left alone, so retries are safe.
    ///
    /// # Errors
    /// [`GitHubError`] if GitHub refuses.
    pub async fn protect(&self, repo: &str) -> Result<(), GitHubError> {
        #[derive(Deserialize)]
        struct Existing {
            name: String,
        }
        valid_repo_name(repo)?;
        let token = self.token(&TokenScope::setup(repo)).await?;
        let existing: Vec<Existing> = self
            .expect(
                "list rulesets",
                Method::GET,
                &format!("/repos/{}/{repo}/rulesets?includes_parents=false", self.org),
                token.expose(),
                None,
                &[StatusCode::OK],
            )
            .await?;
        for ruleset in rulesets() {
            let name = ruleset["name"].as_str().unwrap_or_default();
            if existing.iter().any(|e| e.name == name) {
                continue;
            }
            self.expect::<Value>(
                "create ruleset",
                Method::POST,
                &format!("/repos/{}/{repo}/rulesets", self.org),
                token.expose(),
                Some(&ruleset),
                &[StatusCode::CREATED],
            )
            .await?;
        }
        Ok(())
    }

    /// Whether both platform rulesets are on `repo` (a repository set up
    /// earlier; its `main` then refuses the first-commit update).
    ///
    /// # Errors
    /// [`GitHubError`] if GitHub refuses.
    pub async fn is_protected(&self, repo: &str) -> Result<bool, GitHubError> {
        #[derive(Deserialize)]
        struct Existing {
            name: String,
        }
        valid_repo_name(repo)?;
        let token = self.token(&TokenScope::setup(repo)).await?;
        let existing: Vec<Existing> = self
            .expect(
                "list rulesets",
                Method::GET,
                &format!("/repos/{}/{repo}/rulesets?includes_parents=false", self.org),
                token.expose(),
                None,
                &[StatusCode::OK],
            )
            .await?;
        Ok(rulesets().iter().all(|r| {
            existing
                .iter()
                .any(|e| Some(e.name.as_str()) == r["name"].as_str())
        }))
    }

    /// Create `branch` (for example `work/<session-id>`) at `main`'s
    /// current commit. An existing branch is left as it is, so a resumed
    /// session keeps its checkpoints and retries are safe.
    ///
    /// # Errors
    /// [`GitHubError`] if GitHub refuses or the branch name is invalid.
    pub async fn create_branch(&self, repo: &str, branch: &str) -> Result<(), GitHubError> {
        valid_repo_name(repo)?;
        if !valid_work_branch(branch) {
            return Err(GitHubError::Invalid("branch name"));
        }
        let token = self.token(&TokenScope::setup(repo)).await?;
        let head = self.main_head(repo, &token).await?;
        let (status, _) = self
            .send(
                "create branch",
                Method::POST,
                &format!("/repos/{}/{repo}/git/refs", self.org),
                token.expose(),
                Some(&json!({ "ref": format!("refs/heads/{branch}"), "sha": head })),
            )
            .await?;
        match status {
            // 422: the branch exists already.
            StatusCode::CREATED | StatusCode::UNPROCESSABLE_ENTITY => Ok(()),
            other => Err(GitHubError::Status {
                call: "create branch",
                status: other.as_u16(),
            }),
        }
    }

    /// The head commit of a session's working `branch` and that commit's
    /// tree.
    ///
    /// # Errors
    /// [`GitHubError`] if GitHub refuses or the branch name is invalid.
    pub async fn branch_head(&self, repo: &str, branch: &str) -> Result<Head, GitHubError> {
        valid_repo_name(repo)?;
        if !valid_work_branch(branch) {
            return Err(GitHubError::Invalid("branch name"));
        }
        let token = self.token(&TokenScope::setup(repo)).await?;
        self.head_of(repo, branch, &token).await
    }

    async fn head_of(
        &self,
        repo: &str,
        branch: &str,
        token: &InstallationToken,
    ) -> Result<Head, GitHubError> {
        #[derive(Deserialize)]
        struct Ref {
            object: Sha,
        }
        let r: Ref = self
            .expect(
                "read branch",
                Method::GET,
                &format!("/repos/{}/{repo}/git/ref/heads/{branch}", self.org),
                token.expose(),
                None,
                &[StatusCode::OK],
            )
            .await?;
        let commit = self.commit(repo, &r.object.sha, token).await?;
        Ok(Head {
            commit: r.object.sha,
            tree: commit.tree.sha,
        })
    }

    async fn commit(
        &self,
        repo: &str,
        sha: &str,
        token: &InstallationToken,
    ) -> Result<CommitObject, GitHubError> {
        if !valid_sha(sha) {
            return Err(GitHubError::Invalid("commit id"));
        }
        self.expect(
            "read commit",
            Method::GET,
            &format!("/repos/{}/{repo}/git/commits/{sha}", self.org),
            token.expose(),
            None,
            &[StatusCode::OK],
        )
        .await
    }

    /// Undo `checkpoint` on a session's working `branch`: add one commit on
    /// top of the branch whose tree is the tree from before `checkpoint`
    /// (its first parent's). History is never rewritten: the ref moves only
    /// forward (TM-051). `None` if the branch already has that tree.
    ///
    /// # Errors
    /// [`GitHubError`] if GitHub refuses (for example, the branch moved in
    /// the meantime) or an argument is invalid.
    pub async fn restore_before(
        &self,
        repo: &str,
        branch: &str,
        checkpoint: &str,
        message: &str,
    ) -> Result<Option<String>, GitHubError> {
        valid_repo_name(repo)?;
        if !valid_work_branch(branch) {
            return Err(GitHubError::Invalid("branch name"));
        }
        let token = self.token(&TokenScope::setup(repo)).await?;
        let undone = self.commit(repo, checkpoint, &token).await?;
        let parent = undone
            .parents
            .first()
            .ok_or(GitHubError::Invalid("a first commit cannot be undone"))?;
        let before = self.commit(repo, &parent.sha, &token).await?;
        let head = self.head_of(repo, branch, &token).await?;
        if head.tree == before.tree.sha {
            return Ok(None);
        }
        self.advance(
            repo,
            branch,
            &head.commit,
            &before.tree.sha,
            message,
            &token,
        )
        .await
        .map(Some)
    }

    /// Commit one file changed on top of a working `branch` and return the
    /// new commit id. `change` gets the file's current bytes and returns the
    /// new ones.
    ///
    /// # Errors
    /// [`GitHubError`] if GitHub refuses, the file is missing or an argument
    /// is invalid.
    pub async fn change_file(
        &self,
        repo: &str,
        branch: &str,
        path: &str,
        message: &str,
        change: impl FnOnce(&[u8]) -> Vec<u8> + Send,
    ) -> Result<String, GitHubError> {
        #[derive(Deserialize)]
        struct Contents {
            content: String,
        }
        valid_repo_name(repo)?;
        if !valid_work_branch(branch) {
            return Err(GitHubError::Invalid("branch name"));
        }
        if !valid_path(path) {
            return Err(GitHubError::Invalid("file path"));
        }
        let token = self.token(&TokenScope::setup(repo)).await?;
        let head = self.head_of(repo, branch, &token).await?;
        let file: Contents = self
            .expect(
                "read file",
                Method::GET,
                &format!(
                    "/repos/{}/{repo}/contents/{path}?ref={}",
                    self.org, head.commit
                ),
                token.expose(),
                None,
                &[StatusCode::OK],
            )
            .await?;
        let current = STANDARD
            .decode(file.content.replace('\n', ""))
            .map_err(|_| GitHubError::Answer("read file"))?;
        let blob: Sha = self
            .expect(
                "create blob",
                Method::POST,
                &format!("/repos/{}/{repo}/git/blobs", self.org),
                token.expose(),
                Some(
                    &json!({ "content": STANDARD.encode(change(&current)), "encoding": "base64" }),
                ),
                &[StatusCode::CREATED],
            )
            .await?;
        let tree: Sha = self
            .expect(
                "create tree",
                Method::POST,
                &format!("/repos/{}/{repo}/git/trees", self.org),
                token.expose(),
                Some(&json!({
                    "base_tree": head.tree,
                    "tree": [{ "path": path, "mode": "100644", "type": "blob", "sha": blob.sha }],
                })),
                &[StatusCode::CREATED],
            )
            .await?;
        self.advance(repo, branch, &head.commit, &tree.sha, message, &token)
            .await
    }

    /// A commit with `tree` on top of `parent`, then the branch moved to it
    /// without force.
    async fn advance(
        &self,
        repo: &str,
        branch: &str,
        parent: &str,
        tree: &str,
        message: &str,
        token: &InstallationToken,
    ) -> Result<String, GitHubError> {
        let commit: Sha = self
            .expect(
                "create commit",
                Method::POST,
                &format!("/repos/{}/{repo}/git/commits", self.org),
                token.expose(),
                Some(&json!({ "message": message, "tree": tree, "parents": [parent] })),
                &[StatusCode::CREATED],
            )
            .await?;
        self.expect::<Value>(
            "update branch",
            Method::PATCH,
            &format!("/repos/{}/{repo}/git/refs/heads/{branch}", self.org),
            token.expose(),
            Some(&json!({ "sha": commit.sha, "force": false })),
            &[StatusCode::OK],
        )
        .await?;
        Ok(commit.sha)
    }

    /// Replace `repo`'s topics (lowercase letters, digits and hyphens).
    ///
    /// # Errors
    /// [`GitHubError`] if GitHub refuses or a topic is invalid.
    pub async fn set_topics(&self, repo: &str, topics: &[String]) -> Result<(), GitHubError> {
        valid_repo_name(repo)?;
        if !topics.iter().all(|t| valid_topic(t)) {
            return Err(GitHubError::Invalid("topic"));
        }
        let token = self.token(&TokenScope::setup(repo)).await?;
        self.expect::<Value>(
            "set topics",
            Method::PUT,
            &format!("/repos/{}/{repo}/topics", self.org),
            token.expose(),
            Some(&json!({ "names": topics })),
            &[StatusCode::OK],
        )
        .await
        .map(|_| ())
    }

    /// The names of the organisation's repositories that carry `topic`
    /// (up to 1,000 repositories are looked at).
    ///
    /// # Errors
    /// [`GitHubError`] if GitHub refuses.
    pub async fn repositories_with_topic(&self, topic: &str) -> Result<Vec<String>, GitHubError> {
        #[derive(Deserialize)]
        struct Repo {
            name: String,
            #[serde(default)]
            topics: Vec<String>,
        }
        let token = self.token(&TokenScope::create_repositories()).await?;
        let mut names = Vec::new();
        for page in 1..=10u32 {
            let repos: Vec<Repo> = self
                .expect(
                    "list repositories",
                    Method::GET,
                    &format!(
                        "/orgs/{}/repos?per_page=100&page={page}&sort=created",
                        self.org
                    ),
                    token.expose(),
                    None,
                    &[StatusCode::OK],
                )
                .await?;
            let last = repos.len() < 100;
            names.extend(
                repos
                    .into_iter()
                    .filter(|r| r.topics.iter().any(|t| t == topic))
                    .map(|r| r.name),
            );
            if last {
                break;
            }
        }
        Ok(names)
    }

    /// Delete `repo` (the deploy check's throwaway repository only).
    ///
    /// # Errors
    /// [`GitHubError`] if GitHub refuses.
    pub async fn delete_repository(&self, repo: &str) -> Result<(), GitHubError> {
        valid_repo_name(repo)?;
        let token = self.token(&TokenScope::setup(repo)).await?;
        let (status, _) = self
            .send(
                "delete repository",
                Method::DELETE,
                &format!("/repos/{}/{repo}", self.org),
                token.expose(),
                None,
            )
            .await?;
        if status == StatusCode::NO_CONTENT || status == StatusCode::NOT_FOUND {
            Ok(())
        } else {
            Err(GitHubError::Status {
                call: "delete repository",
                status: status.as_u16(),
            })
        }
    }

    /// Try to move `branch` of `repo` to a new commit with `token`, as a push
    /// would: a new commit on top of the branch (or, with `force`, a commit
    /// that is not), and report GitHub's status. The deploy check uses it to
    /// prove that the rulesets and token limits refuse what they must.
    ///
    /// # Errors
    /// [`GitHubError`] if GitHub cannot be reached.
    pub async fn try_push(
        &self,
        token: &InstallationToken,
        repo: &str,
        branch: &str,
        force: bool,
    ) -> Result<StatusCode, GitHubError> {
        #[derive(Deserialize)]
        struct Sha {
            sha: String,
        }
        #[derive(Deserialize)]
        struct Commit {
            tree: Sha,
        }
        valid_repo_name(repo)?;
        let head = match self.main_head(repo, token).await {
            Ok(sha) => sha,
            Err(GitHubError::Status { status, .. }) => {
                return Ok(StatusCode::from_u16(status).unwrap_or(StatusCode::NOT_FOUND));
            }
            Err(e) => return Err(e),
        };
        let (status, value) = self
            .send(
                "read commit",
                Method::GET,
                &format!("/repos/{}/{repo}/git/commits/{head}", self.org),
                token.expose(),
                None,
            )
            .await?;
        if status != StatusCode::OK {
            return Ok(status);
        }
        let commit: Commit =
            serde_json::from_value(value).map_err(|_| GitHubError::Answer("read commit"))?;
        // A force-push: a commit with no parents, unrelated to the branch.
        let parents: Vec<String> = if force {
            Vec::new()
        } else {
            vec![head.clone()]
        };
        let (status, value) = self
            .send(
                "create commit",
                Method::POST,
                &format!("/repos/{}/{repo}/git/commits", self.org),
                token.expose(),
                Some(&json!({ "message": "platform check", "tree": commit.tree.sha, "parents": parents })),
            )
            .await?;
        if status != StatusCode::CREATED {
            return Ok(status);
        }
        let new: Sha =
            serde_json::from_value(value).map_err(|_| GitHubError::Answer("create commit"))?;
        let ref_path = format!("/repos/{}/{repo}/git/refs/heads/{branch}", self.org);
        let (status, _) = self
            .send(
                "update branch",
                Method::PATCH,
                &ref_path,
                token.expose(),
                Some(&json!({ "sha": new.sha, "force": force })),
            )
            .await?;
        if status == StatusCode::UNPROCESSABLE_ENTITY && !force {
            // The branch may not exist yet: create it.
            let (created, _) = self
                .send(
                    "create branch",
                    Method::POST,
                    &format!("/repos/{}/{repo}/git/refs", self.org),
                    token.expose(),
                    Some(&json!({ "ref": format!("refs/heads/{branch}"), "sha": new.sha })),
                )
                .await?;
            return Ok(created);
        }
        Ok(status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_paths_are_checked() {
        for good in ["shop-1a2b3c4d", "a", "x.y_z"] {
            assert!(valid_repo_name(good).is_ok(), "{good}");
        }
        for bad in ["", ".", "..", "a/b", "a b", &"x".repeat(101)] {
            assert!(valid_repo_name(bad).is_err(), "{bad}");
        }
        for good in [
            "README.md",
            "backend/src/main.rs",
            ".platform/protected-paths.yaml",
        ] {
            assert!(valid_path(good), "{good}");
        }
        for bad in [
            "",
            "/etc",
            "a//b",
            "../x",
            "a/./b",
            ".git/config",
            "x/.git/hooks",
        ] {
            assert!(!valid_path(bad), "{bad}");
        }
    }

    #[test]
    fn scopes_ask_for_the_least() {
        let sandbox = serde_json::to_value(TokenScope::sandbox("shop")).expect("json");
        assert_eq!(
            sandbox,
            json!({ "repositories": ["shop"], "permissions": { "contents": "write" } })
        );
        let create = serde_json::to_value(TokenScope::create_repositories()).expect("json");
        assert_eq!(
            create,
            json!({ "permissions": { "administration": "write" } })
        );
    }

    #[test]
    fn rulesets_have_no_bypass_and_cover_main_and_work_branches() {
        let [main, work] = rulesets();
        for r in [&main, &work] {
            assert_eq!(r["bypass_actors"], json!([]));
            assert_eq!(r["enforcement"], "active");
        }
        assert_eq!(
            main["conditions"]["ref_name"]["include"],
            json!(["~DEFAULT_BRANCH"])
        );
        let types = |r: &Value| -> Vec<String> {
            r["rules"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| x["type"].as_str().map(str::to_owned))
                .collect()
        };
        assert_eq!(
            types(&main),
            ["deletion", "non_fast_forward", "pull_request"]
        );
        assert_eq!(
            work["conditions"]["ref_name"]["include"],
            json!(["refs/heads/work/**"])
        );
        assert_eq!(types(&work), ["deletion", "non_fast_forward"]);
    }

    #[test]
    fn tokens_and_credentials_never_print_secrets() {
        assert_eq!(
            format!("{:?}", InstallationToken("ghs_secret".to_owned())),
            "InstallationToken(…)"
        );
        assert!(AppCredentials::from_secret("{}").is_err());
        assert!(
            AppCredentials::from_secret(r#"{"app_id":1,"installation_id":2,"private_key":"nope"}"#)
                .is_err()
        );
    }
}
