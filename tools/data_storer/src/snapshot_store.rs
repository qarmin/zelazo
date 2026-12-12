use std::io::ErrorKind;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::fs;

use crate::comparison::{COMPARISON_FILE, ComparisonMeta};
use crate::error::{AppError, IoContext};
use crate::names::validate_name;
use crate::snapshot::SnapshotMeta;
use crate::storage::{COMPARISONS_DIR, SNAPSHOTS_DIR, Storage};

pub const SNAPSHOT_FILE: &str = "snapshot.json";

async fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, AppError> {
    let bytes = match fs::read(path).await {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Err(AppError::NotFound),
        Err(error) => return Err(error).at(path),
    };
    serde_json::from_slice(&bytes).map_err(|error| AppError::BadRequest(format!("{}: {error}", path.display())))
}

pub async fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), AppError> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|error| AppError::BadRequest(error.to_string()))?;
    fs::write(path, bytes).await.at(path)
}

impl Storage {
    async fn child_names(&self, dir: &Path) -> Result<Vec<String>, AppError> {
        if !fs::try_exists(dir).await.at(dir)? {
            return Ok(Vec::new());
        }
        let names = self.child_dir_names(dir).await?;
        Ok(names.into_iter().filter(|name| !name.starts_with('.')).collect())
    }

    /// Newest first (by the date of the revision).
    pub async fn list_snapshots(&self, project: &str) -> Result<Vec<SnapshotMeta>, AppError> {
        validate_name("project", project)?;
        let dir = self.project_dir(project).join(SNAPSHOTS_DIR);
        let mut snapshots = Vec::new();
        for id in self.child_names(&dir).await? {
            match read_json::<SnapshotMeta>(&dir.join(&id).join(SNAPSHOT_FILE)).await {
                Ok(meta) => snapshots.push(meta),
                Err(error) => log::warn!("skipping snapshot {project}/{id}: {error}"),
            }
        }
        snapshots.sort_by(|a, b| b.time().cmp(&a.time()).then_with(|| b.id.cmp(&a.id)));
        Ok(snapshots)
    }

    pub async fn snapshot(&self, project: &str, id: &str) -> Result<SnapshotMeta, AppError> {
        validate_name("project", project)?;
        validate_name("snapshot", id)?;
        read_json(&self.snapshot_dir(project, id).join(SNAPSHOT_FILE)).await
    }

    pub async fn write_snapshot_meta(&self, project: &str, meta: &SnapshotMeta) -> Result<(), AppError> {
        write_json(&self.snapshot_dir(project, &meta.id).join(SNAPSHOT_FILE), meta).await
    }

    /// Newest first.
    pub async fn list_comparisons(&self, project: &str) -> Result<Vec<ComparisonMeta>, AppError> {
        validate_name("project", project)?;
        let dir = self.project_dir(project).join(COMPARISONS_DIR);
        let mut comparisons = Vec::new();
        for id in self.child_names(&dir).await? {
            match read_json::<ComparisonMeta>(&dir.join(&id).join(COMPARISON_FILE)).await {
                Ok(meta) => comparisons.push(meta),
                Err(error) => log::warn!("skipping comparison {project}/{id}: {error}"),
            }
        }
        comparisons.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id)));
        Ok(comparisons)
    }

    pub async fn comparison(&self, project: &str, id: &str) -> Result<ComparisonMeta, AppError> {
        validate_name("project", project)?;
        validate_name("comparison", id)?;
        read_json(&self.comparison_dir(project, id).join(COMPARISON_FILE)).await
    }

    pub async fn delete_comparison(&self, project: &str, id: &str) -> Result<(), AppError> {
        validate_name("project", project)?;
        validate_name("comparison", id)?;
        let dir = self.comparison_dir(project, id);
        match fs::remove_dir_all(&dir).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Err(AppError::NotFound),
            Err(error) => Err(error).at(&dir),
        }
    }

    pub async fn set_favourite(&self, project: &str, id: &str, favourite: bool) -> Result<ComparisonMeta, AppError> {
        let mut meta = self.comparison(project, id).await?;
        meta.favourite = favourite;
        write_json(&self.comparison_dir(project, id).join(COMPARISON_FILE), &meta).await?;
        Ok(meta)
    }

    /// Deletes a snapshot and the comparisons that use it; returns the ids of those.
    pub async fn delete_snapshot(&self, project: &str, id: &str) -> Result<Vec<String>, AppError> {
        self.snapshot(project, id).await?;
        let mut removed = Vec::new();
        for comparison in self.list_comparisons(project).await? {
            if comparison.before == id || comparison.after == id {
                self.delete_comparison(project, &comparison.id).await?;
                removed.push(comparison.id);
            }
        }
        let dir = self.snapshot_dir(project, id);
        fs::remove_dir_all(&dir).await.at(&dir)?;
        Ok(removed)
    }
}
