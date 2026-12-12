use std::io::ErrorKind;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::BorrowedFormatItem;
use time::macros::format_description;
use tokio::fs;

use crate::error::{AppError, IoContext};
use crate::names::{slugify, validate_name};

const STAGING_DIR: &str = ".staging";
const MAX_ID_ATTEMPTS: u32 = 1000;
const META_FILE: &str = "meta.json";
const PROJECT_FILE: &str = "project.json";
pub const FILES_DIR: &str = "files";
pub const SNAPSHOTS_DIR: &str = "snapshots";
pub const COMPARISONS_DIR: &str = "comparisons";
pub const LATEST_ALIAS: &str = "latest";
const ID_FORMAT: &[BorrowedFormatItem<'static>] = format_description!("[year][month][day]-[hour][minute][second]");

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "source", content = "path")]
pub enum Thumbnail {
    Attached(String),
    InUpload(String),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    History,
    Single,
}

impl std::str::FromStr for Mode {
    type Err = AppError;

    fn from_str(text: &str) -> Result<Self, AppError> {
        match text.trim() {
            "history" => Ok(Self::History),
            "single" => Ok(Self::Single),
            other => Err(AppError::BadRequest(format!(
                "invalid mode {other:?}, expected `history` (uploads side by side) or `single` (one instance, replaced)"
            ))),
        }
    }
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::History => "history",
            Self::Single => "single",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectMeta {
    mode: Mode,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Description {
    pub title: Option<String>,
    pub summary: Option<String>,
    pub thumbnail: Option<Thumbnail>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadMeta {
    #[serde(flatten)]
    pub description: Description,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct UploadInfo {
    pub id: String,
    #[serde(flatten)]
    pub meta: UploadMeta,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectInfo {
    pub name: String,
    pub upload_count: usize,
    pub size_bytes: u64,
    pub latest: Option<UploadInfo>,
    pub cover_upload_id: Option<String>,
    pub tags: Vec<String>,
    pub mode: Mode,
    pub snapshot_count: usize,
    pub comparison_count: usize,
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_activity: Option<OffsetDateTime>,
}

pub struct Storage {
    root: PathBuf,
    staging_counter: AtomicU64,
    /// Held while snapshots and comparisons of a project change, so two uploads never interleave their replacements.
    pub write_lock: tokio::sync::Mutex<()>,
}

impl Storage {
    pub async fn open(root: PathBuf) -> Result<Self, AppError> {
        let staging = root.join(STAGING_DIR);
        if fs::try_exists(&staging).await.at(&staging)? {
            fs::remove_dir_all(&staging).await.at(&staging)?;
        }
        fs::create_dir_all(&staging).await.at(&staging)?;
        Ok(Self {
            root,
            staging_counter: AtomicU64::new(0),
            write_lock: tokio::sync::Mutex::new(()),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn project_dir(&self, project: &str) -> PathBuf {
        self.root.join(project)
    }

    pub fn snapshot_dir(&self, project: &str, id: &str) -> PathBuf {
        self.root.join(project).join(SNAPSHOTS_DIR).join(id)
    }

    pub fn comparison_dir(&self, project: &str, id: &str) -> PathBuf {
        self.root.join(project).join(COMPARISONS_DIR).join(id)
    }

    pub fn upload_dir(&self, project: &str, id: &str) -> PathBuf {
        self.root.join(project).join(id)
    }

    pub fn files_dir(&self, project: &str, id: &str) -> PathBuf {
        self.upload_dir(project, id).join(FILES_DIR)
    }

    pub fn thumbnail_path(&self, project: &str, id: &str, thumbnail: &Thumbnail) -> PathBuf {
        match thumbnail {
            Thumbnail::Attached(file_name) => self.root.join(project).join(id).join(file_name),
            Thumbnail::InUpload(path) => self.files_dir(project, id).join(path),
        }
    }

    pub async fn new_staging(&self) -> Result<PathBuf, AppError> {
        let sequence = self.staging_counter.fetch_add(1, Ordering::Relaxed);
        let staging = self.root.join(STAGING_DIR).join(format!(
            "{}-{sequence}",
            OffsetDateTime::now_utc().unix_timestamp_nanos()
        ));
        let files = staging.join(FILES_DIR);
        fs::create_dir_all(&files).await.at(&files)?;
        Ok(staging)
    }

    pub async fn discard_staging(&self, staging: &Path) {
        if let Err(error) = fs::remove_dir_all(staging).await {
            log::warn!("cannot remove staging dir {}: {error}", staging.display());
        }
    }

    pub async fn commit(
        &self,
        staging: &Path,
        project: &str,
        mode: Mode,
        description: Description,
        size_bytes: u64,
    ) -> Result<UploadInfo, AppError> {
        let created_at = OffsetDateTime::now_utc();
        let meta = UploadMeta {
            description,
            created_at,
            size_bytes,
        };
        let meta_path = staging.join(META_FILE);
        let meta_json = serde_json::to_vec_pretty(&meta).map_err(|error| AppError::BadRequest(error.to_string()))?;
        fs::write(&meta_path, meta_json).await.at(&meta_path)?;

        let project_dir = self.root.join(project);
        fs::create_dir_all(&project_dir).await.at(&project_dir)?;
        let project_file = project_dir.join(PROJECT_FILE);
        if !fs::try_exists(&project_file).await.at(&project_file)? {
            let project_json = serde_json::to_vec_pretty(&ProjectMeta { mode })
                .map_err(|error| AppError::BadRequest(error.to_string()))?;
            fs::write(&project_file, project_json).await.at(&project_file)?;
        }

        let base_id = upload_base_id(created_at, meta.description.title.as_deref());
        for attempt in 1..=MAX_ID_ATTEMPTS {
            let id = if attempt == 1 {
                base_id.clone()
            } else {
                format!("{base_id}-{attempt}")
            };
            match fs::rename(staging, project_dir.join(&id)).await {
                Ok(()) => return Ok(UploadInfo { id, meta }),
                Err(error) if matches!(error.kind(), ErrorKind::DirectoryNotEmpty | ErrorKind::AlreadyExists) => {}
                Err(error) => return Err(error).at(&project_dir),
            }
        }
        Err(AppError::BadRequest(format!(
            "cannot allocate a free upload id for {base_id}"
        )))
    }

    pub async fn list_projects(&self) -> Result<Vec<ProjectInfo>, AppError> {
        let mut projects = Vec::new();
        for name in self.child_dir_names(&self.root).await? {
            if name.starts_with('.') {
                continue;
            }
            let uploads = self.list_uploads(&name).await?;
            let mode = self.project_mode(&name).await?.unwrap_or_default();
            let snapshots = self.list_snapshots(&name).await?;
            let comparisons = self.list_comparisons(&name).await?;
            let last_activity = uploads
                .first()
                .map(|upload| upload.meta.created_at)
                .into_iter()
                .chain(snapshots.iter().map(|snapshot| snapshot.created_at))
                .chain(comparisons.iter().map(|comparison| comparison.created_at))
                .max();
            projects.push(ProjectInfo {
                mode,
                snapshot_count: snapshots.len(),
                comparison_count: comparisons.len(),
                last_activity,
                upload_count: uploads.len(),
                size_bytes: uploads.iter().map(|upload| upload.meta.size_bytes).sum::<u64>()
                    + snapshots.iter().map(|snapshot| snapshot.size_bytes).sum::<u64>(),
                tags: {
                    let mut tags: Vec<String> = uploads
                        .iter()
                        .flat_map(|upload| upload.meta.description.tags.iter().cloned())
                        .collect();
                    tags.sort_unstable();
                    tags.dedup();
                    tags
                },
                cover_upload_id: uploads
                    .iter()
                    .find(|upload| upload.meta.description.thumbnail.is_some())
                    .map(|upload| upload.id.clone()),
                latest: uploads.into_iter().next(),
                name,
            });
        }
        projects.sort_by(|a, b| b.last_activity.cmp(&a.last_activity).then_with(|| a.name.cmp(&b.name)));
        Ok(projects)
    }

    pub async fn project_mode(&self, project: &str) -> Result<Option<Mode>, AppError> {
        validate_name("project", project)?;
        let path = self.root.join(project).join(PROJECT_FILE);
        match fs::read(&path).await {
            Ok(bytes) => serde_json::from_slice::<ProjectMeta>(&bytes)
                .map(|meta| Some(meta.mode))
                .map_err(|error| AppError::BadRequest(format!("{}: {error}", path.display()))),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).at(&path),
        }
    }

    pub async fn list_uploads(&self, project: &str) -> Result<Vec<UploadInfo>, AppError> {
        validate_name("project", project)?;
        let project_dir = self.root.join(project);
        if !fs::try_exists(&project_dir).await.at(&project_dir)? {
            return Err(AppError::NotFound);
        }
        let mut uploads = Vec::new();
        for id in self.child_dir_names(&project_dir).await? {
            if id == SNAPSHOTS_DIR || id == COMPARISONS_DIR {
                continue;
            }
            match read_meta(&project_dir.join(&id).join(META_FILE)).await {
                Ok(meta) => uploads.push(UploadInfo { id, meta }),
                Err(error) => log::warn!("skipping upload {project}/{id}: {error}"),
            }
        }
        uploads.sort_by(|a, b| b.meta.created_at.cmp(&a.meta.created_at).then_with(|| b.id.cmp(&a.id)));
        Ok(uploads)
    }

    pub async fn upload(&self, project: &str, id: &str) -> Result<UploadInfo, AppError> {
        let id = self.resolve_upload_id(project, id).await?;
        let meta = read_meta(&self.root.join(project).join(&id).join(META_FILE))
            .await
            .map_err(|_| AppError::NotFound)?;
        Ok(UploadInfo { id, meta })
    }

    pub async fn resolve_upload_id(&self, project: &str, id: &str) -> Result<String, AppError> {
        if id != LATEST_ALIAS {
            return Ok(id.to_owned());
        }
        let newest = self.list_uploads(project).await?.into_iter().next();
        newest.map(|upload| upload.id).ok_or(AppError::NotFound)
    }

    pub async fn prune(&self, project: &str, keep: NonZeroUsize) -> Result<Vec<String>, AppError> {
        let stale: Vec<String> = self
            .list_uploads(project)
            .await?
            .into_iter()
            .skip(keep.get())
            .map(|upload| upload.id)
            .collect();
        for id in &stale {
            self.delete_upload(project, id).await?;
        }
        Ok(stale)
    }

    pub async fn delete_upload(&self, project: &str, id: &str) -> Result<(), AppError> {
        validate_name("project", project)?;
        validate_name("upload", id)?;
        self.remove_existing_dir(&self.root.join(project).join(id)).await
    }

    pub async fn delete_project(&self, project: &str) -> Result<(), AppError> {
        validate_name("project", project)?;
        self.remove_existing_dir(&self.root.join(project)).await
    }

    async fn remove_existing_dir(&self, dir: &Path) -> Result<(), AppError> {
        match fs::remove_dir_all(dir).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Err(AppError::NotFound),
            Err(error) => Err(error).at(dir),
        }
    }

    pub async fn child_dir_names(&self, dir: &Path) -> Result<Vec<String>, AppError> {
        let mut entries = fs::read_dir(dir).await.at(dir)?;
        let mut names = Vec::new();
        while let Some(entry) = entries.next_entry().await.at(dir)? {
            if entry.file_type().await.at(dir)?.is_dir() {
                names.extend(entry.file_name().into_string().ok());
            }
        }
        Ok(names)
    }
}

fn upload_base_id(created_at: OffsetDateTime, title: Option<&str>) -> String {
    let timestamp = created_at
        .format(ID_FORMAT)
        .unwrap_or_else(|_| created_at.unix_timestamp().to_string());
    match title.map(slugify).filter(|slug| !slug.is_empty()) {
        Some(slug) => format!("{timestamp}-{slug}"),
        None => timestamp,
    }
}

async fn read_meta(path: &Path) -> Result<UploadMeta, AppError> {
    let bytes = fs::read(path).await.at(path)?;
    serde_json::from_slice(&bytes).map_err(|error| AppError::BadRequest(format!("{}: {error}", path.display())))
}
