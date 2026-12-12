use std::path::Path;

use axum::extract::multipart::Field;
use tokio::fs;
use tokio::io::AsyncWriteExt;

use super::multipart_error;
use crate::app::AppState;
use crate::error::{AppError, IoContext};
use crate::names::safe_relative_path;
use crate::storage::{Description, FILES_DIR, Thumbnail};
use crate::templates::{RESULTS_FILE, Template};
use crate::thumbnail::{PREVIEW_FILE, Preview, create_preview, is_raster};

const HOISTED_DIR: &str = "hoisted";
const THUMBNAIL_EXTENSIONS: [&str; 7] = ["png", "jpg", "jpeg", "webp", "gif", "svg", "avif"];

pub(super) fn thumbnail_extension(file_name: &str) -> Result<String, AppError> {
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

pub(super) async fn apply_template(
    staging: &Path,
    template: Template,
    description: &mut Description,
) -> Result<(), AppError> {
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

pub(super) async fn shrink_thumbnail(staging: &Path, thumbnail: &Thumbnail) -> Result<Option<Thumbnail>, AppError> {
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
pub(super) async fn resolve_thumbnail_in_upload(
    staging: &Path,
    raw: &str,
    hoisted: Option<&str>,
) -> Result<String, AppError> {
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

pub(super) async fn stream_to_file(
    mut field: Field<'_>,
    target: &Path,
    limit: u64,
    state: &AppState,
) -> Result<u64, AppError> {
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
pub(super) async fn hoist_single_directory(staging: &Path) -> Result<Option<String>, AppError> {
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
