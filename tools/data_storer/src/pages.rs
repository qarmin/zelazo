use std::{collections::BTreeMap, num::NonZeroUsize};

use axum::extract::{Path, Query, RawQuery, State};
use maud::{DOCTYPE, Html, html};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::{
    api::props_of_query,
    app::AppState,
    error::AppError,
    manifest::MANIFEST_FILE,
    size::format_size,
    snapshot_pages::{has_content, sections},
    storage::{LATEST_ALIAS, Mode, ProjectInfo, UploadInfo},
};

const STYLE: &str = include_str!("assets/style.css");
const TRASH_ICON: &str = r#"<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 6h18M8 6V4h8v2M19 6l-1 14H6L5 6M10 11v6M14 11v6"/></svg>"#;
const SCRIPT: &str = include_str!("assets/script.js");
const UPLOADS_PER_PAGE: usize = 50;
pub const PATH_SEGMENT: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');

#[derive(Deserialize, Default)]
pub struct PageQuery {
    pub page: Option<NonZeroUsize>,
    pub tab: Option<String>,
    pub q: Option<String>,
    pub author: Option<String>,
    pub source: Option<String>,
    pub implementation: Option<String>,
    pub branch: Option<String>,
    pub min_screens: Option<String>,
    pub property: Option<String>,
    /// A property key: the snapshot list is grouped by its value.
    pub group_by: Option<String>,
    /// Every `prop.<key>=<value>` of the query.
    #[serde(skip)]
    pub props: BTreeMap<String, String>,
}

pub struct ListingEntry {
    pub name: String,
    pub kind: EntryKind,
}

pub enum EntryKind {
    Directory,
    File { size_bytes: u64 },
}

pub struct ListingLocation<'a> {
    pub project: &'a str,
    pub id: &'a str,
    pub path: &'a str,
}

pub async fn index(State(state): State<AppState>) -> Result<Html, AppError> {
    let projects = state.storage.list_projects().await?;
    Ok(layout(
        "data_storer",
        &html! {},
        &html! {
            h1 { "Projects" }
            p class="subtitle" { (count(projects.len(), "project", "projects")) }
            @if projects.is_empty() {
                div class="empty" { "Nothing here yet - the first upload creates its project." }
            } @else {
                (tag_filter(&projects))
                div class="grid" {
                    @for project in &projects { (project_card(project)) }
                }
            }
            (upload_help("<project>"))
        },
    ))
}

pub async fn project(
    State(state): State<AppState>,
    Path(project): Path<String>,
    RawQuery(raw): RawQuery,
    Query(mut query): Query<PageQuery>,
) -> Result<Html, AppError> {
    query.props = props_of_query(raw.as_deref());
    project_page(&state, &project, &query).await
}

pub async fn project_page(state: &AppState, project: &str, query: &PageQuery) -> Result<Html, AppError> {
    let page = query.page;
    let uploads = state.storage.list_uploads(project).await?;
    let snapshots = state.storage.list_snapshots(project).await?;
    let comparisons = state.storage.list_comparisons(project).await?;
    let mode = state.storage.project_mode(project).await?.unwrap_or_default();
    let total_size: u64 = uploads.iter().map(|upload| upload.meta.size_bytes).sum::<u64>()
        + snapshots.iter().map(|snapshot| snapshot.size_bytes).sum::<u64>();
    let page_count = uploads.len().div_ceil(UPLOADS_PER_PAGE).max(1);
    let page = page.map_or(1, NonZeroUsize::get).min(page_count);
    let first = (page - 1) * UPLOADS_PER_PAGE;
    let shown = uploads
        .get(first..uploads.len().min(first + UPLOADS_PER_PAGE))
        .unwrap_or_default();
    let has_covers = shown.iter().any(|upload| upload.meta.description.thumbnail.is_some());
    Ok(layout(
        project,
        &html! { span class="sep" { "/" } span { (project) } },
        &html! {
            h1 { (project) span class=(format!("mode {}", mode.name())) { (mode.name()) } }
            p class="subtitle" {
                @match mode {
                    Mode::Single => { "One instance - every upload replaces it, always at " a href=(format!("/p/{project}/")) { "/p/" (project) "/" } }
                    Mode::History if has_content(&snapshots, &comparisons) => {
                        (count(snapshots.len(), "snapshot", "snapshots")) ", " (count(comparisons.len(), "comparison", "comparisons"))
                        @if !uploads.is_empty() { ", " (count(uploads.len(), "upload", "uploads")) }
                    }
                    Mode::History => { (count(uploads.len(), "upload", "uploads")) " side by side" }
                }
                " · " (format_size(total_size))
            }
            div class="toolbar" {
                @if !uploads.is_empty() {
                    @let open_url = match mode {
                        Mode::Single => format!("/p/{project}/"),
                        Mode::History => format!("/p/{project}/{LATEST_ALIAS}/"),
                    };
                    a class="button primary" href=(open_url) { "Open newest" }
                }
            }
            @if has_content(&snapshots, &comparisons) { (sections(project, &snapshots, &comparisons, query)) }
            @if uploads.is_empty() {
                @if !has_content(&snapshots, &comparisons) { div class="empty" { "No uploads." } }
            } @else {
                @if has_content(&snapshots, &comparisons) { h2 class="section" { "Uploads of the original format" } }
                div class="uploads" {
                    @for (index, upload) in shown.iter().enumerate() {
                        (upload_row(project, upload, first + index == 0, has_covers))
                    }
                }
                @if page_count > 1 { (pager(page, page_count)) }
            }
            (upload_help(project))
            div class="danger-zone" {
                div {
                    b { "Delete project" }
                    div class="muted" { "Removes " (project) " with all its " (count(uploads.len(), "upload", "uploads")) " - cannot be undone." }
                }
                button class="button destructive" data-delete=(format!("/api/projects/{project}")) data-after="/"
                    data-confirm=(format!("Delete project {project} with all its uploads?")) { "Delete project" }
            }
        },
    ))
}

pub fn directory_listing(location: &ListingLocation<'_>, entries: &[ListingEntry]) -> Html {
    let ListingLocation { project, id, path } = *location;
    let is_upload_root = path.trim_matches('/').is_empty();
    layout(
        &format!("{project}/{id}/{path}"),
        &html! {
            span class="sep" { "/" } a href=(format!("/projects/{project}")) { (project) }
            span class="sep" { "/" } a href=(format!("/p/{project}/{id}/")) { (id) }
            @for segment in path.split('/').filter(|segment| !segment.is_empty()) {
                span class="sep" { "/" } span { (segment) }
            }
        },
        &html! {
            table class="files" {
                tr { th { "Name" } th class="num" { "Size" } }
                @if !is_upload_root {
                    tr { td { a href="../" { "../" } } td {} }
                }
                @for entry in entries {
                    @let href = utf8_percent_encode(&entry.name, PATH_SEGMENT).to_string();
                    tr {
                        @match entry.kind {
                            EntryKind::Directory => {
                                td { a href=(format!("{href}/")) { (entry.name) "/" } }
                                td {}
                            }
                            EntryKind::File { size_bytes } => {
                                td { a href=(href) { (entry.name) } }
                                td class="num" { (format_size(size_bytes)) }
                            }
                        }
                    }
                }
            }
        },
    )
}

pub fn template_page(project: &str, id: &str, content: &Html) -> Html {
    layout(
        id,
        &html! {
            span class="sep" { "/" } a href=(format!("/projects/{project}")) { (project) }
            span class="sep" { "/" } span { (id) }
        },
        content,
    )
}

fn project_card(project: &ProjectInfo) -> Html {
    let name = &project.name;
    html! {
        div class="card" data-tags=(project.tags.join(" ")) {
            a class="card-link" href=(format!("/p/{name}")) aria-label=(name) {}
            button class="card-delete" title=(format!("Delete project {name}")) aria-label=(format!("Delete project {name}"))
                data-delete=(format!("/api/projects/{name}")) data-after="/"
                data-confirm=(format!("Delete project {name} with all its {}?", count(project.upload_count, "upload", "uploads"))) {
                (Html::from_already_escaped_const(TRASH_ICON))
            }
            div class="cover" {
                @match &project.cover_upload_id {
                    Some(id) => (cover_image(&thumbnail_url(name, id))),
                    None => (placeholder(name)),
                }
            }
            div class="body" {
                h2 {
                    (name)
                    @if project.mode == Mode::Single { span class="mode single" title="one instance, replaced by every upload" { "single" } }
                }
                (tag_list(&project.tags))
                @if project.snapshot_count > 0 || project.comparison_count > 0 {
                    div class="meta" {
                        span { (count(project.snapshot_count, "snapshot", "snapshots")) }
                        span { (count(project.comparison_count, "comparison", "comparisons")) }
                        span { (format_size(project.size_bytes)) }
                        @if let Some(moment) = project.last_activity { (time_tag(moment, true)) }
                    }
                }
                @if let Some(latest) = &project.latest {
                    @if let Some(title) = &latest.meta.description.title { div class="title" { (title) } }
                    @if let Some(summary) = &latest.meta.description.summary { div class="summary" { (summary) } }
                    div class="meta" {
                        @match project.mode {
                            Mode::Single => { a class="card-manage" href=(format!("/projects/{name}")) { "uploads" } }
                            Mode::History => { span { (count(project.upload_count, "upload", "uploads")) } }
                        }
                        span { (format_size(project.size_bytes)) }
                        (time_tag(latest.meta.created_at, true))
                    }
                }
            }
        }
    }
}

fn upload_row(project: &str, upload: &UploadInfo, is_newest: bool, has_covers: bool) -> Html {
    let url = format!("/p/{project}/{}/", upload.id);
    let description = &upload.meta.description;
    html! {
        div class=(if has_covers { "upload" } else { "upload no-cover" }) {
            @if has_covers {
                a class="cover" href=(url) {
                    @if description.thumbnail.is_some() {
                        (cover_image(&thumbnail_url(project, &upload.id)))
                    } @else {
                        (placeholder(project))
                    }
                }
            }
            div class="info" {
                a class="title" href=(url) {
                    (description.title.as_deref().unwrap_or(&upload.id))
                    @if is_newest { span class="badge" { "newest" } }
                }
                @if let Some(summary) = &description.summary { div class="summary" { (summary) } }
                (tag_list(&description.tags))
                div class="meta" {
                    (time_tag(upload.meta.created_at, false))
                    span { (format_size(upload.meta.size_bytes)) }
                    span class="id" { (upload.id) }
                }
            }
            div class="actions" {
                a class="button" href=(url) { "Open" }
                button class="button danger" data-delete=(format!("/api/projects/{project}/uploads/{}", upload.id))
                    data-confirm=(format!("Delete upload {}?", upload.id)) { "Delete" }
            }
        }
    }
}

fn upload_help(project: &str) -> Html {
    html! {
        details class="help" {
            summary { "How to upload" }
            p {
                "One request with a zip (or plain files) of anything a browser can show. A directory with "
                code { "index.html" } " is served as a website, any other one as a file listing; a zip wrapped in one directory is served from inside it."
            }
            pre data-origin { "curl -F file=@report.zip ORIGIN/api/projects/" (project) "/uploads" }
            p { "Optional " code { (MANIFEST_FILE) } " in the root of the upload describes it:" }
            pre {
                "{\n"
                "  \"title\": \"fix-x -> develop (21-06-2026)\",\n"
                "  \"summary\": \"10% diff (2/3 screens)\",\n"
                "  \"thumbnail\": \"changed/001.png\",\n"
                "  \"tags\": [\"app\", \"egui\"],\n"
                "  \"mode\": \"history\"\n"
                "}"
            }
            dl {
                dt { code { "title" } } dd { "shown instead of the upload id, also used in the id." }
                dt { code { "summary" } } dd { "one line visible without opening the upload." }
                dt { code { "thumbnail" } } dd { "path of an image inside the upload, shown as its preview and as the project cover." }
                dt { code { "tags" } } dd { "labels like " code { "app" } ", " code { "egui" } " shown on the project list, which can be filtered by them." }
                dt { code { "mode" } } dd { code { "history" } " (default): uploads side by side; " code { "single" } ": one instance replaced by every upload, always at " code { "/p/<project>/" } ". The first upload fixes it for the project." }
                dt { code { "keep" } } dd { "only for " code { "history" } ": keep the newest N uploads." }
            }
            p { "Full description: " a href="/usage" { "/usage" } " (also the README of data_storer)." }
            p { "The same names also work as form fields (" code { "-F title=..." } "), which take precedence over the file; a " code { "thumbnail" } " form field may also be an image file." }
        }
    }
}

fn layout(title: &str, crumbs: &Html, body: &Html) -> Html {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { (title) }
                style { (Html::from_already_escaped_const(STYLE)) }
            }
            body {
                header class="top" { nav { a class="brand" href="/" { "data_storer" } (crumbs) } }
                main { (body) }
                script { (Html::from_already_escaped_const(SCRIPT)) }
            }
        }
    }
}

fn pager(page: usize, page_count: usize) -> Html {
    html! {
        nav class="pager" {
            @if page > 1 { a class="button" href=(format!("?page={}", page - 1)) { "Newer" } }
            span { "Page " (page) " of " (page_count) }
            @if page < page_count { a class="button" href=(format!("?page={}", page + 1)) { "Older" } }
        }
    }
}

// The blurred copy fills the frame, so screenshots of any aspect ratio are shown whole.
fn cover_image(src: &str) -> Html {
    html! {
        img class="backdrop" loading="lazy" alt="" src=(src);
        img class="picture" loading="lazy" alt="" src=(src);
    }
}

fn tag_filter(projects: &[ProjectInfo]) -> Html {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for tag in projects.iter().flat_map(|project| &project.tags) {
        *counts.entry(tag).or_default() += 1;
    }
    html! {
        @if !counts.is_empty() {
            div class="tag-filter" {
                button class="chip on" data-tag-choice="" { "All" }
                @for (tag, used) in &counts {
                    button class="chip tinted" style=(tag_style(tag)) data-tag-choice=(tag) { (tag) " " span class="counter" { (used) } }
                }
            }
        }
    }
}

fn tag_list(tags: &[String]) -> Html {
    html! {
        @if !tags.is_empty() {
            div class="tags" { @for tag in tags { span class="upload-tag tinted" style=(tag_style(tag)) { (tag) } } }
        }
    }
}

// FNV-1a spread by the golden angle, so similar names still get clearly different hues.
pub fn hue_of(text: &str) -> u32 {
    let hash = text.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    (u64::from(hash) * 137_508 / 1000 % 360) as u32
}

pub fn tag_style(tag: &str) -> String {
    format!("--hue: {}", hue_of(tag))
}

fn placeholder(name: &str) -> Html {
    let hue = hue_of(name);
    let initial = name.chars().next().unwrap_or('?').to_ascii_uppercase();
    html! { div class="placeholder" style=(format!("--hue: {hue}")) { (initial) } }
}

fn thumbnail_url(project: &str, id: &str) -> String {
    format!("/api/projects/{project}/uploads/{id}/thumbnail")
}

pub fn count(value: usize, singular: &str, plural: &str) -> String {
    format!("{value} {}", if value == 1 { singular } else { plural })
}

pub fn time_tag(moment: OffsetDateTime, relative: bool) -> Html {
    let rfc3339 = moment.format(&Rfc3339).unwrap_or_default();
    html! { time datetime=(rfc3339) data-relative[relative] { (rfc3339) } }
}
