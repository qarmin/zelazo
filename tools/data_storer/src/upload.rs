use std::num::NonZeroUsize;
use std::path::Path;

use axum::Json;
use axum::extract::multipart::{Field, MultipartError};
use axum::extract::{Multipart, Path as UrlPath, State};
use axum::http::StatusCode;
use serde::Serialize;
use tokio::fs;
use tokio::io::AsyncWriteExt;

use crate::app::AppState;
use crate::client::Client;
use crate::error::{AppError, IoContext};
use crate::extract::extract_zip;
use crate::ingest::{Ingested, ingest, ingest_manifest};
use crate::legacy::{AFTER_DIR, BEFORE_DIR, convert};
use crate::manifest::{Manifest, SNAPSHOT_FORMAT, read_manifest};
use crate::names::{normalize_tags, safe_relative_path, validate_name};
use crate::size::format_size;
use crate::storage::{Description, FILES_DIR, Mode, Thumbnail, UploadInfo};
use crate::templates::{RESULTS_FILE, Template};
use crate::thumbnail::{PREVIEW_FILE, Preview, create_preview, is_raster};

const INCOMING_DIR: &str = "incoming";
const HOISTED_DIR: &str = "hoisted";
const MAX_TITLE_CHARS: usize = 200;
const MAX_SUMMARY_CHARS: usize = 500;
const THUMBNAIL_EXTENSIONS: [&str; 7] = ["png", "jpg", "jpeg", "webp", "gif", "svg", "avif"];

#[derive(Serialize)]
pub struct UploadResponse {
    project: String,
    #[serde(flatten)]
    upload: UploadInfo,
    url: String,
    pruned: Vec<String>,
}

/// What an upload ended as: one stored upload, or snapshots and the comparisons they brought.
#[derive(Serialize)]
#[serde(untagged)]
pub enum Created {
    Upload(UploadResponse),
    Snapshots(SnapshotsResponse),
}

#[derive(Serialize)]
pub struct SnapshotsResponse {
    project: String,
    #[serde(flatten)]
    ingested: Ingested,
    snapshot_urls: Vec<String>,
    comparison_urls: Vec<String>,
    /// The page to open: the first comparison, else the project.
    url: String,
}

fn snapshots_response(project: &str, ingested: Ingested) -> SnapshotsResponse {
    let comparison_urls: Vec<String> = ingested
        .comparisons
        .iter()
        .map(|comparison| format!("/p/{project}/compare/{}/", comparison.id))
        .collect();
    SnapshotsResponse {
        project: project.to_owned(),
        snapshot_urls: ingested
            .snapshots
            .iter()
            .map(|snapshot| format!("/p/{project}/snapshot/{}/", snapshot.id))
            .collect(),
        url: comparison_urls
            .first()
            .cloned()
            .unwrap_or_else(|| format!("/p/{project}")),
        comparison_urls,
        ingested,
    }
}

struct ReceivedUpload {
    description: Description,
    keep: Option<NonZeroUsize>,
    mode: Option<Mode>,
    size_bytes: u64,
}

pub async fn create_upload(
    State(state): State<AppState>,
    client: Client,
    UrlPath(project): UrlPath<String>,
    multipart: Multipart,
) -> Result<(StatusCode, Json<Created>), AppError> {
    validate_name("project", &project)?;
    let staging = state.storage.new_staging().await?;
    let committed = receive_and_commit(&state, &staging, &project, multipart).await;
    if committed.is_err() || matches!(committed, Ok(Committed::Snapshots(_))) {
        state.storage.discard_staging(&staging).await;
    }
    let (upload, mode, keep) = match committed? {
        Committed::Upload(stored) => stored,
        Committed::Snapshots(ingested) => {
            log::info!(
                "stored {} snapshots and {} comparisons in {project} from {client}",
                ingested.snapshots.len(),
                ingested.comparisons.len()
            );
            return Ok((
                StatusCode::CREATED,
                Json(Created::Snapshots(snapshots_response(&project, ingested))),
            ));
        }
    };
    log::info!(
        "stored upload {project}/{} ({}) from {client}",
        upload.id,
        format_size(upload.meta.size_bytes)
    );
    let pruned = match keep {
        Some(keep) => state.storage.prune(&project, keep).await?,
        None => Vec::new(),
    };
    if !pruned.is_empty() {
        log::info!(
            "pruned uploads of {project} after upload from {client}: {}",
            pruned.join(", ")
        );
    }
    let response = UploadResponse {
        url: match mode {
            Mode::Single => format!("/p/{project}/"),
            Mode::History => format!("/p/{project}/{}/", upload.id),
        },
        project,
        upload,
        pruned,
    };
    Ok((StatusCode::CREATED, Json(Created::Upload(response))))
}

async fn receive_and_commit(
    state: &AppState,
    staging: &Path,
    project: &str,
    multipart: Multipart,
) -> Result<Committed, AppError> {
    let mut received = receive_parts(state, staging, multipart).await?;
    let hoisted = hoist_single_directory(staging).await?;
    let mut template = None;
    if let Some(mut manifest) = read_manifest(&staging.join(FILES_DIR)).await? {
        match manifest.version {
            None | Some(1) => {}
            Some(SNAPSHOT_FORMAT) => return commit_snapshots(state, staging, project, manifest, &received).await,
            Some(other) => {
                return Err(AppError::BadRequest(format!(
                    "unsupported manifest version {other}, supported: 1 (the original) and {SNAPSHOT_FORMAT}"
                )));
            }
        }
        template = manifest.template.take();
        received.fill_from_manifest(manifest)?;
    }
    let mode = upload_mode(received.mode, state.storage.project_mode(project).await?, project)?;
    let template = match template {
        Some(Template::ImageComparisonV1(spec)) if mode == Mode::History => {
            return commit_converted(state, staging, project, spec, received.keep).await;
        }
        other => other,
    };
    let keep = match (mode, received.keep) {
        (Mode::Single, Some(_)) => {
            return Err(AppError::BadRequest(
                "`keep` limits a `history` project - a `single` project always holds exactly one upload".to_owned(),
            ));
        }
        (Mode::Single, None) => Some(NonZeroUsize::MIN),
        (Mode::History, keep) => keep,
    };
    if let Some(template) = template {
        apply_template(staging, template, &mut received.description).await?;
    }
    if let Some(Thumbnail::InUpload(path)) = &mut received.description.thumbnail {
        *path = resolve_thumbnail_in_upload(staging, path, hoisted.as_deref()).await?;
    }
    if let Some(thumbnail) = &received.description.thumbnail
        && let Some(preview) = shrink_thumbnail(staging, thumbnail).await?
    {
        received.description.thumbnail = Some(preview);
    }
    let upload = state
        .storage
        .commit(staging, project, mode, received.description, received.size_bytes)
        .await?;
    Ok(Committed::Upload((upload, mode, keep)))
}

enum Committed {
    Upload((UploadInfo, Mode, Option<NonZeroUsize>)),
    Snapshots(Ingested),
}

async fn require_history(state: &AppState, project: &str, asked: Option<Mode>) -> Result<(), AppError> {
    match upload_mode(asked, state.storage.project_mode(project).await?, project)? {
        Mode::History => {}
        Mode::Single => {
            return Err(AppError::BadRequest(
                "snapshots belong to a `history` project, this one is `single`".to_owned(),
            ));
        }
    }
    let mode_file = state.storage.project_dir(project).join("project.json");
    if !fs::try_exists(&mode_file).await.at(&mode_file)? {
        fs::create_dir_all(state.storage.project_dir(project))
            .await
            .at(&mode_file)?;
        fs::write(&mode_file, br#"{"mode":"history"}"#).await.at(&mode_file)?;
    }
    Ok(())
}

async fn commit_snapshots(
    state: &AppState,
    staging: &Path,
    project: &str,
    manifest: Manifest,
    received: &ReceivedUpload,
) -> Result<Committed, AppError> {
    require_history(state, project, received.mode.or(manifest.mode)).await?;
    let files = staging.join(FILES_DIR);
    let ingested = ingest_manifest(&state.storage, project, &files, manifest, received.keep).await?;
    Ok(Committed::Snapshots(ingested))
}

/// An upload of the original format into a `history` project becomes two snapshots and their comparison.
async fn commit_converted(
    state: &AppState,
    staging: &Path,
    project: &str,
    spec: crate::templates::image_comparison::SpecV1,
    keep: Option<NonZeroUsize>,
) -> Result<Committed, AppError> {
    require_history(state, project, None).await?;
    let files = staging.join(FILES_DIR);
    let work = staging.join("converted");
    let spec = {
        let files = files.clone();
        tokio::task::spawn_blocking(move || crate::templates::image_comparison::validate(&spec, &files).map(|()| spec))
            .await
            .map_err(|error| AppError::BadRequest(format!("validation failed: {error}")))??
    };
    let incoming = {
        let (work, files, now) = (work.clone(), files.clone(), time::OffsetDateTime::now_utc());
        tokio::task::spawn_blocking(move || convert(&spec, &files, &work, now))
            .await
            .map_err(|error| AppError::BadRequest(format!("conversion failed: {error}")))??
    };
    let explicit = [(BEFORE_DIR.to_owned(), AFTER_DIR.to_owned())];
    let ingested = ingest(&state.storage, project, incoming, &explicit, false, keep, None).await?;
    Ok(Committed::Snapshots(ingested))
}

fn upload_mode(asked: Option<Mode>, project: Option<Mode>, name: &str) -> Result<Mode, AppError> {
    match (asked, project) {
        (Some(asked), Some(project)) if asked != project => Err(AppError::BadRequest(format!(
            "project {name} is a `{}` project, this upload asks for `{}` - delete the project to change its mode",
            project.name(),
            asked.name()
        ))),
        (asked, project) => Ok(asked.or(project).unwrap_or_default()),
    }
}

async fn receive_parts(state: &AppState, staging: &Path, mut multipart: Multipart) -> Result<ReceivedUpload, AppError> {
    let files_dir = staging.join(FILES_DIR);
    let mut description = Description::default();
    let mut keep = None;
    let mut mode = None;
    let mut size_bytes = 0_u64;
    let mut zip_count = 0_u32;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|error| multipart_error(&error, state))?
    {
        let remaining = state.max_upload_bytes.saturating_sub(size_bytes);
        let name = field.name().unwrap_or_default().to_owned();
        match (name.as_str(), field.file_name().map(str::to_owned)) {
            ("title", None) => description.title = bounded_text(field, "title", MAX_TITLE_CHARS, state).await?,
            ("summary", None) => description.summary = bounded_text(field, "summary", MAX_SUMMARY_CHARS, state).await?,
            ("thumbnail", None) => {
                description.thumbnail = bounded_text(field, "thumbnail", MAX_TITLE_CHARS, state)
                    .await?
                    .map(Thumbnail::InUpload);
            }
            ("thumbnail", Some(file_name)) => {
                let attached = format!("thumbnail.{}", thumbnail_extension(&file_name)?);
                size_bytes += stream_to_file(field, &staging.join(&attached), remaining, state).await?;
                description.thumbnail = Some(Thumbnail::Attached(attached));
            }
            ("tags", None) => {
                let text = field.text().await.map_err(|e| multipart_error(&e, state))?;
                description.tags = normalize_tags(text.split([',', ' ']))?;
            }
            ("mode", None) => {
                mode = Some(field.text().await.map_err(|e| multipart_error(&e, state))?.parse()?);
            }
            ("keep", None) => {
                let text = field.text().await.map_err(|e| multipart_error(&e, state))?;
                keep = Some(text.trim().parse::<NonZeroUsize>().map_err(|_| {
                    AppError::BadRequest(format!("invalid keep {text:?}, expected a positive number of uploads"))
                })?);
            }
            (_, Some(file_name)) if file_name.to_ascii_lowercase().ends_with(".zip") => {
                zip_count += 1;
                let archive = staging.join(INCOMING_DIR).join(format!("{zip_count}.zip"));
                stream_to_file(field, &archive, remaining, state).await?;
                let limit = remaining;
                let limit_mb = state.limit_mb();
                let destination = files_dir.clone();
                size_bytes += tokio::task::spawn_blocking(move || extract_zip(&archive, &destination, limit, limit_mb))
                    .await
                    .map_err(|error| AppError::BadRequest(format!("zip extraction failed: {error}")))??;
            }
            (_, Some(file_name)) => {
                let target = files_dir.join(safe_relative_path(&file_name)?);
                size_bytes += stream_to_file(field, &target, remaining, state).await?;
            }
            (_, None) => {
                return Err(AppError::BadRequest(format!(
                    "unexpected non-file field {name:?}, accepted: title, summary, thumbnail, tags, mode, keep"
                )));
            }
        }
    }
    let incoming = staging.join(INCOMING_DIR);
    if fs::try_exists(&incoming).await.at(&incoming)? {
        fs::remove_dir_all(&incoming).await.at(&incoming)?;
    }
    Ok(ReceivedUpload {
        description,
        keep,
        mode,
        size_bytes,
    })
}

async fn bounded_text(
    field: Field<'_>,
    kind: &str,
    max_chars: usize,
    state: &AppState,
) -> Result<Option<String>, AppError> {
    let text = field.text().await.map_err(|error| multipart_error(&error, state))?;
    bounded(kind, &text, max_chars)
}

fn bounded(kind: &str, text: &str, max_chars: usize) -> Result<Option<String>, AppError> {
    match non_empty(text) {
        Some(text) if text.chars().count() > max_chars => Err(AppError::BadRequest(format!(
            "{kind} is longer than {max_chars} characters"
        ))),
        text => Ok(text),
    }
}

impl ReceivedUpload {
    fn fill_from_manifest(&mut self, manifest: Manifest) -> Result<(), AppError> {
        let description = &mut self.description;
        if description.tags.is_empty() {
            description.tags = normalize_tags(manifest.tags.iter().map(String::as_str))?;
        }
        if description.title.is_none() {
            description.title = bounded("title", &manifest.title.unwrap_or_default(), MAX_TITLE_CHARS)?;
        }
        if description.summary.is_none() {
            description.summary = bounded("summary", &manifest.summary.unwrap_or_default(), MAX_SUMMARY_CHARS)?;
        }
        if description.thumbnail.is_none() {
            description.thumbnail = manifest
                .thumbnail
                .as_deref()
                .and_then(non_empty)
                .map(Thumbnail::InUpload);
        }
        self.keep = self.keep.or(manifest.keep);
        self.mode = self.mode.or(manifest.mode);
        Ok(())
    }
}

fn thumbnail_extension(file_name: &str) -> Result<String, AppError> {
    Path::new(file_name)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|extension| THUMBNAIL_EXTENSIONS.contains(&extension.as_str()))
        .ok_or_else(|| {
            AppError::BadRequest(format!(
                "thumbnail {file_name:?} must be an image: {}",
                THUMBNAIL_EXTENSIONS.join(", ")
            ))
        })
}

async fn apply_template(staging: &Path, template: Template, description: &mut Description) -> Result<(), AppError> {
    let files_dir = staging.join(FILES_DIR);
    if fs::try_exists(files_dir.join("index.html")).await.at(&files_dir)? {
        return Err(AppError::BadRequest(
            "the upload has both its own index.html and a template - keep only one".to_owned(),
        ));
    }
    let prepared = tokio::task::spawn_blocking(move || template.prepare(&files_dir))
        .await
        .map_err(|error| AppError::BadRequest(format!("template processing failed: {error}")))??;
    let results_path = staging.join(RESULTS_FILE);
    fs::write(&results_path, &prepared.results).await.at(&results_path)?;
    description.title.get_or_insert(prepared.title);
    description.summary.get_or_insert(prepared.summary);
    if description.thumbnail.is_none() {
        description.thumbnail = prepared.thumbnail.map(Thumbnail::InUpload);
    }
    Ok(())
}

async fn shrink_thumbnail(staging: &Path, thumbnail: &Thumbnail) -> Result<Option<Thumbnail>, AppError> {
    let source = match thumbnail {
        Thumbnail::Attached(file_name) => staging.join(file_name),
        Thumbnail::InUpload(path) => staging.join(FILES_DIR).join(path),
    };
    if !is_raster(&source) {
        return Ok(None);
    }
    let destination = staging.join(PREVIEW_FILE);
    let (source, preview) = tokio::task::spawn_blocking(move || {
        let preview = create_preview(&source, &destination);
        (source, preview)
    })
    .await
    .map_err(|error| AppError::BadRequest(format!("thumbnail processing failed: {error}")))?;
    match preview {
        Ok(Preview::SourceIsSmallEnough) => Ok(None),
        Ok(Preview::Created) => {
            if matches!(thumbnail, Thumbnail::Attached(file_name) if file_name != PREVIEW_FILE) {
                fs::remove_file(&source).await.at(&source)?;
            }
            Ok(Some(Thumbnail::Attached(PREVIEW_FILE.to_owned())))
        }
        Err(error) => {
            log::warn!("keeping thumbnail {} at its original size: {error}", source.display());
            Ok(None)
        }
    }
}

// The path may still name the wrapping directory that hoist_single_directory removed.
async fn resolve_thumbnail_in_upload(staging: &Path, raw: &str, hoisted: Option<&str>) -> Result<String, AppError> {
    let path = safe_relative_path(raw)?;
    thumbnail_extension(raw)?;
    let files_dir = staging.join(FILES_DIR);
    let candidates = [
        Some(path.clone()),
        hoisted.and_then(|dir| path.strip_prefix(dir).ok().map(Path::to_path_buf)),
    ];
    for candidate in candidates.into_iter().flatten() {
        if fs::metadata(files_dir.join(&candidate))
            .await
            .is_ok_and(|metadata| metadata.is_file())
        {
            return Ok(candidate.to_string_lossy().into_owned());
        }
    }
    Err(AppError::BadRequest(format!(
        "thumbnail {raw:?} is not a file of the upload"
    )))
}

async fn stream_to_file(mut field: Field<'_>, target: &Path, limit: u64, state: &AppState) -> Result<u64, AppError> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).await.at(parent)?;
    }
    let mut file = fs::File::create(target).await.at(target)?;
    let mut written = 0_u64;
    while let Some(chunk) = field.chunk().await.map_err(|error| multipart_error(&error, state))? {
        written += chunk.len() as u64;
        if written > limit {
            return Err(AppError::TooLarge {
                limit_mb: state.limit_mb(),
            });
        }
        file.write_all(&chunk).await.at(target)?;
    }
    file.flush().await.at(target)?;
    Ok(written)
}

// Archives packed as `zip -r out.zip dir/` wrap everything in one directory - serve its contents as the root.
async fn hoist_single_directory(staging: &Path) -> Result<Option<String>, AppError> {
    let files_dir = staging.join(FILES_DIR);
    let mut entries = fs::read_dir(&files_dir).await.at(&files_dir)?;
    let Some(first) = entries.next_entry().await.at(&files_dir)? else {
        return Err(AppError::BadRequest("upload contains no files".to_owned()));
    };
    let is_only_entry = entries.next_entry().await.at(&files_dir)?.is_none();
    if !is_only_entry || !first.file_type().await.at(&first.path())?.is_dir() {
        return Ok(None);
    }
    let hoisted = staging.join(HOISTED_DIR);
    fs::rename(first.path(), &hoisted).await.at(&hoisted)?;
    fs::remove_dir(&files_dir).await.at(&files_dir)?;
    fs::rename(&hoisted, &files_dir).await.at(&files_dir)?;
    Ok(first.file_name().into_string().ok())
}

fn multipart_error(error: &MultipartError, state: &AppState) -> AppError {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        AppError::TooLarge {
            limit_mb: state.limit_mb(),
        }
    } else {
        AppError::BadRequest(format!("invalid multipart body: {}", error.body_text()))
    }
}

fn non_empty(text: &str) -> Option<String> {
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}
