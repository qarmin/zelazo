use std::collections::BTreeMap;

use axum::{
    Json,
    extract::{Path, Query, RawQuery, State},
    http::{StatusCode, header::CONTENT_TYPE},
    response::{IntoResponse, Response},
};

use crate::{
    app::AppState,
    client::Client,
    comparison::{self, ComparisonMeta, ordered},
    error::AppError,
    snapshot::{SnapshotMeta, Source},
    storage::{ProjectInfo, UploadInfo},
};

pub async fn list_projects(State(state): State<AppState>) -> Result<Json<Vec<ProjectInfo>>, AppError> {
    Ok(Json(state.storage.list_projects().await?))
}

pub async fn list_uploads(
    State(state): State<AppState>,
    Path(project): Path<String>,
) -> Result<Json<Vec<UploadInfo>>, AppError> {
    Ok(Json(state.storage.list_uploads(&project).await?))
}

pub async fn delete_upload(
    State(state): State<AppState>,
    client: Client,
    Path((project, id)): Path<(String, String)>,
) -> Result<StatusCode, AppError> {
    state.storage.delete_upload(&project, &id).await?;
    log::info!("deleted upload {project}/{id} by {client}");
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_project(
    State(state): State<AppState>,
    client: Client,
    Path(project): Path<String>,
) -> Result<StatusCode, AppError> {
    state.storage.delete_project(&project).await?;
    log::info!("deleted project {project} by {client}");
    Ok(StatusCode::NO_CONTENT)
}

/// The version and the commit the running binary was built from.
#[derive(serde::Serialize)]
pub struct Version {
    name: &'static str,
    version: &'static str,
    commit: &'static str,
    commit_date: &'static str,
    /// Built from a tree with uncommitted changes to tracked files.
    dirty: bool,
}

pub const VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (",
    env!("DATA_STORER_COMMIT"),
    " ",
    env!("DATA_STORER_COMMIT_DATE"),
    ", dirty: ",
    env!("DATA_STORER_DIRTY"),
    ")"
);

pub async fn version() -> Json<Version> {
    Json(Version {
        name: env!("CARGO_PKG_NAME"),
        version: env!("CARGO_PKG_VERSION"),
        commit: env!("DATA_STORER_COMMIT"),
        commit_date: env!("DATA_STORER_COMMIT_DATE"),
        dirty: env!("DATA_STORER_DIRTY") == "true",
    })
}

pub async fn usage() -> impl IntoResponse {
    (
        [(CONTENT_TYPE, "text/plain; charset=utf-8")],
        include_str!("../README.md"),
    )
}

/// Which snapshots to list: every given field must match; `tag=any` means "has a tag", `tag=none` "has none".
#[derive(serde::Deserialize, Default)]
pub struct SnapshotFilter {
    pub rev: Option<String>,
    pub tag: Option<String>,
    pub branch: Option<String>,
    pub implementation: Option<String>,
    pub author: Option<String>,
    pub source: Option<Source>,
    pub min_screens: Option<usize>,
    /// `key:value` of a property.
    pub property: Option<String>,
    /// Part of the revision, the tag, the branch or the author.
    pub q: Option<String>,
    /// Every `prop.<key>=<value>` of the query: all must match; an empty value means "has the key".
    #[serde(skip)]
    pub props: BTreeMap<String, String>,
}

pub const PROP_PREFIX: &str = "prop.";
const GROUP_BY_PARAM: &str = "group_by";

/// The `prop.<key>=<value>` pairs of a raw query string.
pub fn props_of_query(raw: Option<&str>) -> BTreeMap<String, String> {
    raw.and_then(|raw| Query::<Vec<(String, String)>>::try_from_uri(&format!("/?{raw}").parse().ok()?).ok())
        .map(|Query(pairs)| pairs)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(name, value)| Some((name.strip_prefix(PROP_PREFIX)?.to_owned(), value)))
        .collect()
}

/// The value of one plain parameter of a raw query string.
fn param_of_query(raw: Option<&str>, wanted: &str) -> Option<String> {
    raw.and_then(|raw| Query::<Vec<(String, String)>>::try_from_uri(&format!("/?{raw}").parse().ok()?).ok())
        .and_then(|Query(pairs)| {
            pairs
                .into_iter()
                .find_map(|(name, value)| (name == wanted).then_some(value))
        })
        .filter(|value| !value.is_empty())
}

impl SnapshotFilter {
    pub fn matches(&self, snapshot: &SnapshotMeta) -> bool {
        let same = |wanted: &Option<String>, actual: &Option<String>| {
            wanted.as_ref().is_none_or(|wanted| actual.as_ref() == Some(wanted))
        };
        let tag_ok = match self.tag.as_deref() {
            None | Some("") => true,
            Some("any") => snapshot.tag.is_some(),
            Some("none") => snapshot.tag.is_none(),
            Some(tag) => snapshot.tag.as_deref() == Some(tag),
        };
        let property_ok = self.property.as_deref().is_none_or(|text| match text.split_once(':') {
            Some((key, value)) => snapshot.properties.get(key).is_some_and(|actual| actual == value),
            None => snapshot.properties.contains_key(text),
        });
        let q_ok = self.q.as_deref().filter(|q| !q.is_empty()).is_none_or(|q| {
            let q = q.to_lowercase();
            [
                Some(&snapshot.rev),
                snapshot.tag.as_ref(),
                snapshot.branch.as_ref(),
                snapshot.author.as_ref(),
            ]
            .into_iter()
            .flatten()
            .any(|field| field.to_lowercase().contains(&q))
        });
        let props_ok = self
            .props
            .iter()
            .all(|(key, value)| match snapshot.properties.get(key) {
                Some(actual) => value.is_empty() || actual == value,
                None => false,
            });
        tag_ok
            && property_ok
            && props_ok
            && q_ok
            && self.rev.as_ref().is_none_or(|rev| &snapshot.rev == rev)
            && same(&self.branch, &snapshot.branch)
            && same(&self.author, &snapshot.author)
            && self
                .implementation
                .as_ref()
                .is_none_or(|implementation| &snapshot.implementation == implementation)
            && self.source.is_none_or(|source| snapshot.source == Some(source))
            && self.min_screens.is_none_or(|least| snapshot.screens >= least)
    }
}

/// Snapshots newest first; `prop.<key>=<value>` filters by any property and `group_by=<key>` answers an object
/// `{value: [snapshots]}` (snapshots without the key under `""`) instead of the list.
pub async fn list_snapshots(
    State(state): State<AppState>,
    Path(project): Path<String>,
    RawQuery(raw): RawQuery,
    Query(mut filter): Query<SnapshotFilter>,
) -> Result<Response, AppError> {
    filter.props = props_of_query(raw.as_deref());
    let all = state.storage.list_snapshots(&project).await?;
    let matching: Vec<SnapshotMeta> = all.into_iter().filter(|snapshot| filter.matches(snapshot)).collect();
    let Some(key) = param_of_query(raw.as_deref(), GROUP_BY_PARAM) else {
        return Ok(Json(matching).into_response());
    };
    let mut groups: BTreeMap<String, Vec<SnapshotMeta>> = BTreeMap::new();
    for snapshot in matching {
        let value = snapshot.properties.get(&key).cloned().unwrap_or_default();
        groups.entry(value).or_default().push(snapshot);
    }
    Ok(Json(groups).into_response())
}

#[derive(serde::Serialize)]
pub struct Deleted {
    deleted_comparisons: Vec<String>,
}

pub async fn delete_snapshot(
    State(state): State<AppState>,
    client: Client,
    Path((project, id)): Path<(String, String)>,
) -> Result<Json<Deleted>, AppError> {
    let _guard = state.storage.write_lock.lock().await;
    let deleted_comparisons = state.storage.delete_snapshot(&project, &id).await?;
    log::info!(
        "deleted snapshot {project}/{id} and {} comparisons by {client}",
        deleted_comparisons.len()
    );
    Ok(Json(Deleted { deleted_comparisons }))
}

pub async fn list_comparisons(
    State(state): State<AppState>,
    Path(project): Path<String>,
) -> Result<Json<Vec<ComparisonMeta>>, AppError> {
    Ok(Json(state.storage.list_comparisons(&project).await?))
}

#[derive(serde::Deserialize)]
pub struct NewComparison {
    pub before: String,
    pub after: String,
}

#[derive(serde::Serialize)]
pub struct CreatedComparison {
    #[serde(flatten)]
    comparison: ComparisonMeta,
    url: String,
}

/// Compares two stored snapshots; which one is the "before" side follows from their dates, not from the order given.
pub async fn create_comparison(
    State(state): State<AppState>,
    client: Client,
    Path(project): Path<String>,
    Json(request): Json<NewComparison>,
) -> Result<(StatusCode, Json<CreatedComparison>), AppError> {
    if request.before == request.after {
        return Err(AppError::BadRequest(
            "a snapshot cannot be compared with itself".to_owned(),
        ));
    }
    let _guard = state.storage.write_lock.lock().await;
    let (a, b) = (
        state.storage.snapshot(&project, &request.before).await?,
        state.storage.snapshot(&project, &request.after).await?,
    );
    let (before, after) = ordered(&a, &b);
    let comparison = comparison::create(&state.storage, &project, before, after, None).await?;
    log::info!("created comparison {project}/{} by {client}", comparison.id);
    let url = format!("/p/{project}/compare/{}/", comparison.id);
    Ok((StatusCode::CREATED, Json(CreatedComparison { comparison, url })))
}

pub async fn delete_comparison(
    State(state): State<AppState>,
    client: Client,
    Path((project, id)): Path<(String, String)>,
) -> Result<StatusCode, AppError> {
    let _guard = state.storage.write_lock.lock().await;
    state.storage.delete_comparison(&project, &id).await?;
    log::info!("deleted comparison {project}/{id} by {client}");
    Ok(StatusCode::NO_CONTENT)
}

#[derive(serde::Deserialize)]
pub struct Favourite {
    pub favourite: bool,
}

pub async fn set_favourite(
    State(state): State<AppState>,
    Path((project, id)): Path<(String, String)>,
    Json(request): Json<Favourite>,
) -> Result<Json<ComparisonMeta>, AppError> {
    Ok(Json(
        state.storage.set_favourite(&project, &id, request.favourite).await?,
    ))
}
