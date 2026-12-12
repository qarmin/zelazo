use std::num::NonZeroUsize;
use std::path::Path;

use serde::Deserialize;
use tokio::fs;

use crate::error::{AppError, IoContext};
use crate::snapshot::{ComparisonSpec, SnapshotSpec};
use crate::storage::Mode;
use crate::templates::Template;

/// The manifest version that carries `snapshots`; a manifest without it is the original single-comparison format.
pub const SNAPSHOT_FORMAT: u32 = 2;

pub const MANIFEST_FILE: &str = "data_storer.json";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub title: Option<String>,
    pub summary: Option<String>,
    pub thumbnail: Option<String>,
    pub keep: Option<NonZeroUsize>,
    pub mode: Option<Mode>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub template: Option<Template>,
    pub version: Option<u32>,
    #[serde(default)]
    pub snapshots: Vec<SnapshotSpec>,
    #[serde(default)]
    pub comparisons: Vec<ComparisonSpec>,
    pub auto_compare: Option<bool>,
}

pub async fn read_manifest(files_dir: &Path) -> Result<Option<Manifest>, AppError> {
    let path = files_dir.join(MANIFEST_FILE);
    if !fs::try_exists(&path).await.at(&path)? {
        return Ok(None);
    }
    let bytes = fs::read(&path).await.at(&path)?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|error| AppError::BadRequest(format!("invalid {MANIFEST_FILE}: {error}")))
}
