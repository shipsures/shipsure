//! Stack recommendation and project creation (M1.4, decision 0005). The
//! rubric is rules, not a prompt: the server computes the recommendation
//! from the answers, the customer accepts it or takes the alternative, and
//! the choice, answers, rubric version and template commit go to the audit
//! log (TM-053).

use std::{collections::BTreeMap, sync::OnceLock};

use actix_web::{HttpMessage, HttpRequest, HttpResponse, web};
use serde::{Deserialize, Serialize};
use shipsure_db::{
    tenancy::{self, NewProject, Scope},
    workspaces::{self as db, is_duplicate},
};
use shipsure_domain::{
    ids::ProjectId,
    stack::{Answer, Rubric},
};
use utoipa::{IntoParams, ToSchema};

use crate::{
    AppState,
    problem::{ApiError, Problem},
    routes::WorkspaceAccess,
};

/// The platform commit this API was built from: new projects start from
/// the templates at this commit.
#[must_use]
pub fn template_commit() -> &'static str {
    option_env!("SHIPSURE_COMMIT").unwrap_or("unknown")
}

fn rubric() -> Result<&'static Rubric, ApiError> {
    static RUBRIC: OnceLock<Option<Rubric>> = OnceLock::new();
    RUBRIC
        .get_or_init(|| Rubric::shipped().ok())
        .as_ref()
        .ok_or(ApiError::Unavailable)
}

/// The questions and the menu (`GET /v1/stack/rubric`).
#[derive(Debug, Serialize, ToSchema)]
pub struct RubricView {
    /// Rubric version.
    pub version: u32,
    /// The one backend and what to say about it.
    #[schema(value_type = Object)]
    pub backend: serde_json::Value,
    /// Questions in order, with `ask_if` conditions.
    #[schema(value_type = Vec<Object>)]
    pub questions: serde_json::Value,
    /// The menu, by id.
    #[schema(value_type = Object)]
    pub options: serde_json::Value,
}

/// The questions and the menu, for the project creation page.
#[utoipa::path(get, path = "/v1/stack/rubric", tag = "projects",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "The rubric's questions and menu", body = RubricView),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn rubric_view() -> Result<HttpResponse, ApiError> {
    let r = rubric()?;
    let json = |v: &dyn erased::Ser| v.to_json();
    Ok(HttpResponse::Ok().json(RubricView {
        version: r.version,
        backend: json(&r.backend),
        questions: json(&r.questions),
        options: json(&r.options),
    }))
}

mod erased {
    //! Serialise any rubric part to JSON without repeating the types.
    pub trait Ser {
        fn to_json(&self) -> serde_json::Value;
    }
    impl<T: serde::Serialize> Ser for T {
        fn to_json(&self) -> serde_json::Value {
            serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
        }
    }
}

/// Answers to the rubric's questions.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Answers {
    /// Question id to `yes`, `no` or `unsure`.
    #[schema(value_type = Object)]
    pub answers: BTreeMap<String, Answer>,
}

/// A recommendation.
#[derive(Debug, Serialize, ToSchema)]
pub struct RecommendationView {
    /// Rubric version.
    pub rubric_version: u32,
    /// The recommended option id.
    pub recommended: String,
    /// The other option id.
    pub alternative: String,
    /// The one-sentence reason, in Swedish and English.
    #[schema(value_type = Object)]
    pub reason: serde_json::Value,
    /// Extra monthly cost of the recommendation over the alternative, in
    /// US dollars (negative when it costs less).
    pub monthly_cost_difference_usd: i64,
}

fn recommendation(answers: &BTreeMap<String, Answer>) -> Result<RecommendationView, ApiError> {
    let r = rubric()?;
    let rec = r.recommend(answers).map_err(|_| ApiError::BadRequest)?;
    let cost = |id: &str| {
        r.options
            .get(id)
            .map_or(0, |o| i64::from(o.extra_monthly_cost_usd))
    };
    Ok(RecommendationView {
        rubric_version: rec.rubric_version,
        monthly_cost_difference_usd: cost(&rec.recommended) - cost(&rec.alternative),
        reason: serde_json::to_value(&rec.reason).unwrap_or_default(),
        recommended: rec.recommended,
        alternative: rec.alternative,
    })
}

/// The recommendation for a set of answers.
#[utoipa::path(post, path = "/v1/stack/recommendation", tag = "projects",
    request_body = Answers,
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Exactly one recommendation", body = RecommendationView),
        (status = 400, description = "The answers do not fit the questions", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn recommend(body: web::Json<Answers>) -> Result<HttpResponse, ApiError> {
    Ok(HttpResponse::Ok().json(recommendation(&body.answers)?))
}

/// Which option the customer took.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    /// The recommendation.
    Recommended,
    /// The other option.
    Alternative,
}

/// A new project.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewProjectRequest {
    /// Display name, 1 to 100 characters.
    pub name: String,
    /// Answers to the rubric's questions.
    #[schema(value_type = Object)]
    pub answers: BTreeMap<String, Answer>,
    /// The recommendation or the alternative.
    pub choice: Choice,
}

/// A project.
#[derive(Debug, Serialize, ToSchema)]
pub struct ProjectView {
    /// Project id (`prj_…`).
    pub id: String,
    /// Display name.
    pub name: String,
    /// Unique in the workspace.
    pub slug: String,
    /// `static` or `server`.
    pub web_kind: String,
}

/// A page of projects.
#[derive(Debug, Serialize, ToSchema)]
pub struct ProjectPage {
    /// Projects, oldest first.
    pub items: Vec<ProjectView>,
    /// Pass as `after` for the next page; absent on the last page.
    pub next: Option<String>,
}

/// Lowercase letters, digits and single hyphens, at most 40 characters;
/// Swedish letters become their plain forms. `None` if nothing is left.
#[must_use]
pub fn slug_for(name: &str) -> Option<String> {
    let mut slug = String::new();
    for c in name.to_lowercase().chars() {
        let c = match c {
            'å' | 'ä' | 'à' | 'á' | 'â' => 'a',
            'ö' | 'ø' | 'ó' | 'ô' => 'o',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'ü' | 'ú' => 'u',
            c => c,
        };
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let mut slug: String = slug.trim_end_matches('-').chars().take(40).collect();
    while slug.ends_with('-') {
        slug.pop();
    }
    (!slug.is_empty()).then_some(slug)
}

fn access(req: &HttpRequest) -> Result<WorkspaceAccess, ApiError> {
    req.extensions()
        .get::<WorkspaceAccess>()
        .cloned()
        .ok_or(ApiError::Forbidden)
}

/// Create a project from the answers and the customer's choice (editors and
/// owners). A name whose slug is taken in the workspace gets 409, so a
/// retried request never creates a second project.
#[utoipa::path(post, path = "/v1/workspaces/{workspace_id}/projects", tag = "projects",
    params(("workspace_id" = String, Path, description = "Workspace id")),
    request_body = NewProjectRequest,
    security(("bearer" = [])),
    responses(
        (status = 201, description = "Created", body = ProjectView),
        (status = 400, description = "Invalid name or answers", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Not an editor or owner of this workspace", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "A project with this name exists", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn create(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: web::Json<NewProjectRequest>,
) -> Result<HttpResponse, ApiError> {
    let access = access(&req)?;
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
        return Err(ApiError::BadRequest);
    }
    let slug = slug_for(name).ok_or(ApiError::BadRequest)?;
    let rec = recommendation(&body.answers)?;
    let chosen = match body.choice {
        Choice::Recommended => rec.recommended.clone(),
        Choice::Alternative => rec.alternative.clone(),
    };
    let r = rubric()?;
    let web_kind = r
        .options
        .get(&chosen)
        .map(|o| o.web_kind.clone())
        .ok_or(ApiError::Unavailable)?;
    let project = NewProject {
        name: name.to_owned(),
        slug: slug.clone(),
        backend: r.backend.id.clone(),
        web_kind: web_kind.clone(),
    };
    let details = serde_json::json!({
        "rubric_version": rec.rubric_version,
        "answers": body.answers,
        "recommended": rec.recommended,
        "chosen": chosen,
        "template_commit": template_commit(),
    });
    let id = tenancy::create_project_with(
        &state.db,
        &access.user,
        &access.workspace,
        &project,
        &details,
    )
    .await
    .map_err(|error| {
        if is_duplicate(&error) {
            ApiError::Conflict
        } else {
            tracing::warn!(%error, "cannot create project");
            ApiError::Unavailable
        }
    })?;
    Ok(HttpResponse::Created().json(ProjectView {
        id: id.to_string(),
        name: project.name,
        slug,
        web_kind,
    }))
}

/// Paging parameters.
#[derive(Debug, Deserialize, IntoParams)]
pub struct PageQuery {
    /// Return projects after this id.
    pub after: Option<String>,
    /// Page size, 1 to 100 (default 50).
    pub limit: Option<i64>,
}

/// List the workspace's projects (every member).
#[utoipa::path(get, path = "/v1/workspaces/{workspace_id}/projects", tag = "projects",
    params(("workspace_id" = String, Path, description = "Workspace id"), PageQuery),
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Projects", body = ProjectPage),
        (status = 400, description = "Bad paging parameters", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Not a member", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit reached", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn list(
    state: web::Data<AppState>,
    req: HttpRequest,
    query: web::Query<PageQuery>,
) -> Result<HttpResponse, ApiError> {
    let access = access(&req)?;
    let limit = match query.limit {
        None => 50,
        Some(n) if (1..=100).contains(&n) => n,
        Some(_) => return Err(ApiError::BadRequest),
    };
    let after = query
        .after
        .as_deref()
        .map(ProjectId::parse)
        .transpose()
        .map_err(|_| ApiError::BadRequest)?;
    let scope = Scope::member(&access.user, &access.workspace);
    let items = db::projects(&state.db, &scope, after.as_ref(), limit)
        .await
        .map_err(|error| {
            tracing::warn!(%error, "cannot list projects");
            ApiError::Unavailable
        })?;
    let next = (i64::try_from(items.len()).unwrap_or(0) == limit)
        .then(|| items.last().map(|p| p.id.to_string()))
        .flatten();
    Ok(HttpResponse::Ok().json(ProjectPage {
        items: items
            .into_iter()
            .map(|p| ProjectView {
                id: p.id.to_string(),
                name: p.name,
                slug: p.slug,
                web_kind: p.web_kind,
            })
            .collect(),
        next,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_are_plain_and_bounded() {
        assert_eq!(
            slug_for("Bokning för Café Åre"),
            Some("bokning-for-cafe-are".to_owned())
        );
        assert_eq!(
            slug_for("  --Hej!!  Världen-- "),
            Some("hej-varlden".to_owned())
        );
        assert_eq!(slug_for("!!!"), None);
        let long = slug_for(&"a b ".repeat(30)).expect("slug");
        assert!(long.len() <= 40 && !long.ends_with('-'));
        assert_eq!(slug_for("Ölstuga 2"), Some("olstuga-2".to_owned()));
    }

    #[test]
    fn the_shipped_rubric_loads_and_costs_are_signed() {
        let mut answers = BTreeMap::new();
        answers.insert("public_pages".to_owned(), Answer::Yes);
        answers.insert("findable".to_owned(), Answer::Yes);
        let rec = recommendation(&answers).expect("recommendation");
        assert_eq!(
            (rec.recommended.as_str(), rec.monthly_cost_difference_usd),
            ("server", 8)
        );
        answers.insert("findable".to_owned(), Answer::No);
        assert_eq!(
            recommendation(&answers)
                .expect("rec")
                .monthly_cost_difference_usd,
            -8
        );
        answers.clear();
        assert!(recommendation(&answers).is_err());
        assert!(!template_commit().is_empty());
    }
}
