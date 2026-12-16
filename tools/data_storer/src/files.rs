use std::path::{Path as FsPath, PathBuf};

use axum::{
    extract::{Path, Query, Request, State},
    http::{HeaderValue, Uri, header::CONTENT_TYPE},
    response::{IntoResponse, Redirect, Response},
};
use percent_encoding::percent_decode_str;
use tokio::{fs, io::AsyncReadExt};
use tower::ServiceExt;
use tower_http::services::{ServeDir, ServeFile};

use crate::{
    api::props_of_query,
    app::AppState,
    error::{AppError, IoContext},
    names::{safe_relative_path, validate_name},
    pages::{EntryKind, ListingEntry, ListingLocation, PageQuery, directory_listing, project_page},
    storage::{FILES_DIR, LATEST_ALIAS, Mode},
    templates::render_in,
};

const SNIFF_BYTES: usize = 8192;
const PLAIN_TEXT: &str = "text/plain; charset=utf-8";
const BROWSER_RENDERED_TEXT: [&str; 4] = ["text/html", "text/css", "text/javascript", "text/xml"];

pub async fn thumbnail(
    State(state): State<AppState>,
    Path((project, id)): Path<(String, String)>,
    request: Request,
) -> Result<Response, AppError> {
    validate_name("project", &project)?;
    validate_name("upload", &id)?;
    let upload = state.storage.upload(&project, &id).await?;
    let thumbnail = upload.meta.description.thumbnail.ok_or(AppError::NotFound)?;
    let path = state.storage.thumbnail_path(&project, &upload.id, &thumbnail);
    match ServeFile::new(path).oneshot(request).await {
        Ok(response) => Ok(response.into_response()),
        Err(never) => match never {},
    }
}

enum Resolved<'a> {
    Response(Response),
    Upload { id: String, rest: &'a str },
    Comparison { id: String, rest: &'a str },
    Snapshot { id: String, rest: &'a str },
}

const COMPARE_SEGMENT: &str = "compare";
const SNAPSHOT_SEGMENT: &str = "snapshot";

// `/p/<project>` is the project itself: the list of a `history` project, the content of a `single` one at
// `/p/<project>/`. Below it `<id>/` or `latest/` name an upload; anything else is a path in a `single` project's upload.
async fn resolve<'a>(state: &AppState, path: &'a str, query: Option<&str>) -> Result<Resolved<'a>, AppError> {
    let below_prefix = path.strip_prefix("/p/").ok_or(AppError::NotFound)?;
    let (project, below) = match below_prefix.split_once('/') {
        Some((project, below)) => (project, Some(below)),
        None => (below_prefix, None),
    };
    validate_name("project", project)?;
    let uploads = state.storage.list_uploads(project).await?;
    let mode = state.storage.project_mode(project).await?.unwrap_or_default();
    let redirect = |to: String| Ok(Resolved::Response(Redirect::permanent(&to).into_response()));
    match (below, mode) {
        (None, Mode::Single) => redirect(format!("/p/{project}/")),
        (None, Mode::History) => {
            let page_query = PageQuery {
                props: props_of_query(query),
                ..query
                    .and_then(|query| Query::<PageQuery>::try_from_uri(&format!("/?{query}").parse().ok()?).ok())
                    .map_or_else(PageQuery::default, |Query(query)| query)
            };
            Ok(Resolved::Response(
                project_page(state, project, &page_query).await?.into_response(),
            ))
        }
        (Some(""), Mode::History) => redirect(format!("/p/{project}")),
        (Some(below), mode) => {
            let (first, inner) = below
                .split_once('/')
                .map_or((below, None), |(first, inner)| (first, Some(inner)));
            if mode == Mode::History && (first == COMPARE_SEGMENT || first == SNAPSHOT_SEGMENT) {
                let Some((id, rest)) = inner.and_then(|inner| inner.split_once('/')) else {
                    return match inner {
                        Some(id) if !id.is_empty() => redirect(format!("{path}/")),
                        _ => redirect(format!("/projects/{project}")),
                    };
                };
                validate_name(first, id)?;
                let id = id.to_owned();
                Ok(if first == COMPARE_SEGMENT {
                    Resolved::Comparison { id, rest }
                } else {
                    Resolved::Snapshot { id, rest }
                })
            } else if let Some(comparison) = state
                .storage
                .list_comparisons(project)
                .await?
                .into_iter()
                .find(|comparison| comparison.legacy_id.as_deref() == Some(first))
            {
                let tail = inner.unwrap_or_default();
                redirect(format!("/p/{project}/{COMPARE_SEGMENT}/{}/{tail}", comparison.id))
            } else if first == LATEST_ALIAS || uploads.iter().any(|upload| upload.id == first) {
                let Some(rest) = inner else {
                    return redirect(format!("{path}/"));
                };
                let id = state.storage.resolve_upload_id(project, first).await?;
                Ok(Resolved::Upload { id, rest })
            } else if mode == Mode::Single
                && let Some(newest) = uploads.first()
            {
                Ok(Resolved::Upload {
                    id: newest.id.clone(),
                    rest: below,
                })
            } else {
                Err(AppError::NotFound)
            }
        }
    }
}

pub async fn serve(State(state): State<AppState>, request: Request) -> Result<Response, AppError> {
    let (mut parts, body) = request.into_parts();
    let path = parts.uri.path().to_owned();
    let resolved = resolve(&state, &path, parts.uri.query()).await?;
    let project = path.trim_start_matches("/p/").split('/').next().unwrap_or_default();
    let (id, label, rest, base_dir, root) = match resolved {
        Resolved::Response(response) => return Ok(response),
        Resolved::Upload { id, rest } => {
            let (base, root) = (
                state.storage.upload_dir(project, &id),
                state.storage.files_dir(project, &id),
            );
            (id.clone(), id, rest, base, root)
        }
        Resolved::Comparison { id, rest } => {
            let base = state.storage.comparison_dir(project, &id);
            let title = state
                .storage
                .comparison(project, &id)
                .await
                .map_or_else(|_| id.clone(), |meta| meta.title);
            let root = base.join(FILES_DIR);
            (format!("{COMPARE_SEGMENT}/{id}"), title, rest, base, root)
        }
        Resolved::Snapshot { id, rest } => {
            let base = state.storage.snapshot_dir(project, &id);
            let root = base.join(FILES_DIR);
            (format!("{SNAPSHOT_SEGMENT}/{id}"), id, rest, base, root)
        }
    };
    let target = root.join(decode_relative_path(rest)?);
    let metadata = fs::metadata(&target).await.map_err(|_| AppError::NotFound)?;

    if metadata.is_dir() {
        if !path.ends_with('/') {
            return Ok(Redirect::permanent(&format!("{path}/")).into_response());
        }
        if !fs::try_exists(target.join("index.html")).await.at(&target)? {
            let is_upload_root = rest.trim_matches('/').is_empty();
            if is_upload_root
                && parts.uri.query() != Some("files")
                && let Some(page) = render_in(&root, &base_dir, project, &label).await?
            {
                return Ok(page.into_response());
            }
            let location = ListingLocation {
                project,
                id: &id,
                path: &percent_decode_str(rest).decode_utf8_lossy(),
            };
            return Ok(directory_listing(&location, &list_directory(&target).await?).into_response());
        }
    }

    parts.uri = format!("/{rest}").parse::<Uri>().map_err(|_| AppError::NotFound)?;
    let mut response = match ServeDir::new(root).oneshot(Request::from_parts(parts, body)).await {
        Ok(response) => response.into_response(),
        Err(never) => match never {},
    };
    if metadata.is_file() && response.status().is_success() {
        make_text_viewable(&mut response, &target).await;
    }
    Ok(response)
}

fn decode_relative_path(raw: &str) -> Result<PathBuf, AppError> {
    let decoded = percent_decode_str(raw).decode_utf8().map_err(|_| AppError::NotFound)?;
    if decoded.trim_matches('/').is_empty() {
        return Ok(PathBuf::new());
    }
    safe_relative_path(&decoded).map_err(|_| AppError::NotFound)
}

async fn list_directory(dir: &FsPath) -> Result<Vec<ListingEntry>, AppError> {
    let mut entries = Vec::new();
    let mut read_dir = fs::read_dir(dir).await.at(dir)?;
    while let Some(entry) = read_dir.next_entry().await.at(dir)? {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let metadata = entry.metadata().await.at(&entry.path())?;
        let kind = if metadata.is_dir() {
            EntryKind::Directory
        } else {
            EntryKind::File {
                size_bytes: metadata.len(),
            }
        };
        entries.push(ListingEntry { name, kind });
    }
    entries.sort_by(|a, b| {
        let a_is_file = matches!(a.kind, EntryKind::File { .. });
        let b_is_file = matches!(b.kind, EntryKind::File { .. });
        a_is_file.cmp(&b_is_file).then_with(|| a.name.cmp(&b.name))
    });
    Ok(entries)
}

// Browsers download text types they do not render themselves (markdown, source code, diffs, extensionless files).
async fn make_text_viewable(response: &mut Response, file: &FsPath) {
    let essence = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .map_or_else(String::new, |value| value.trim().to_ascii_lowercase());
    let plain = if essence == "application/octet-stream" {
        looks_like_text(file).await
    } else {
        essence.starts_with("text/") && !BROWSER_RENDERED_TEXT.contains(&essence.as_str())
    };
    if plain {
        response
            .headers_mut()
            .insert(CONTENT_TYPE, HeaderValue::from_static(PLAIN_TEXT));
    }
}

async fn looks_like_text(file: &FsPath) -> bool {
    let Ok(opened) = fs::File::open(file).await else {
        return false;
    };
    let mut head = Vec::with_capacity(SNIFF_BYTES);
    if opened.take(SNIFF_BYTES as u64).read_to_end(&mut head).await.is_err() {
        return false;
    }
    !head.contains(&0)
        && match std::str::from_utf8(&head) {
            Ok(_) => true,
            Err(error) => error.error_len().is_none(),
        }
}
