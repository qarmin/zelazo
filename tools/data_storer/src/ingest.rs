use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroUsize,
    path::{Path, PathBuf},
};

use serde::Serialize;
use time::OffsetDateTime;
use tokio::fs;

use crate::{
    comparison::{self, ComparisonMeta, comparison_id, ordered},
    error::{AppError, IoContext},
    manifest::Manifest,
    names::safe_relative_path,
    screens::{SCREENS_FILE, scan},
    snapshot::{SnapshotMeta, SnapshotSpec},
    snapshot_store::{SNAPSHOT_FILE, write_json},
    storage::{FILES_DIR, Storage},
};

const MAX_SNAPSHOTS_PER_UPLOAD: usize = 50;

#[derive(Debug, Serialize)]
pub struct Ingested {
    pub snapshots: Vec<SnapshotMeta>,
    pub comparisons: Vec<ComparisonMeta>,
    /// Tags that moved from an older snapshot to one of these, as `tag (was on <id>)`.
    pub moved_tags: Vec<String>,
    pub pruned: Vec<String>,
}

/// One snapshot of an upload whose images are in `source`, ready to be stored.
pub struct Incoming {
    pub spec: SnapshotSpec,
    pub source: PathBuf,
}

fn dir_size(dir: &Path) -> std::io::Result<u64> {
    let mut size = 0;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        size += if kind.is_dir() {
            dir_size(&entry.path())?
        } else {
            entry.metadata()?.len()
        };
    }
    Ok(size)
}

fn resolve_dirs(files_dir: &Path, specs: Vec<SnapshotSpec>) -> Result<Vec<Incoming>, AppError> {
    if specs.is_empty() || specs.len() > MAX_SNAPSHOTS_PER_UPLOAD {
        return Err(AppError::BadRequest(format!(
            "`snapshots` must hold 1 to {MAX_SNAPSHOTS_PER_UPLOAD} entries"
        )));
    }
    let mut dirs = BTreeSet::new();
    specs
        .into_iter()
        .map(|spec| {
            if !dirs.insert(spec.dir.clone()) {
                return Err(AppError::BadRequest(format!(
                    "two snapshots use the directory {:?}",
                    spec.dir
                )));
            }
            let source = if spec.dir == "." {
                files_dir.to_path_buf()
            } else {
                files_dir.join(safe_relative_path(&spec.dir)?)
            };
            if !source.is_dir() {
                return Err(AppError::BadRequest(format!(
                    "snapshot directory {:?} is not in the upload",
                    spec.dir
                )));
            }
            Ok(Incoming { spec, source })
        })
        .collect()
}

/// Stores snapshots whose images are on disk and makes the comparisons they bring: the ones the manifest names, else
/// the two snapshots against each other, else (for one) against the previous snapshot of its kind.
pub async fn ingest(
    storage: &Storage,
    project: &str,
    incoming: Vec<Incoming>,
    explicit: &[(String, String)],
    auto_compare: bool,
    keep: Option<NonZeroUsize>,
    legacy_id: Option<String>,
) -> Result<Ingested, AppError> {
    let _guard = storage.write_lock.lock().await;
    let now = OffsetDateTime::now_utc();
    let mut stored: Vec<(String, SnapshotMeta)> = Vec::new();
    let mut touched = BTreeSet::new();
    let mut moved_tags = Vec::new();
    for (index, Incoming { spec, source }) in incoming.into_iter().enumerate() {
        // Snapshots without a revision date are ordered by when they arrived, and the order of the manifest breaks the tie.
        let now = now + time::Duration::microseconds(i64::try_from(index).unwrap_or(0));
        let dir = spec.dir.clone();
        let scanned = {
            let source = source.clone();
            tokio::task::spawn_blocking(move || {
                Ok::<_, AppError>((scan(&source, &source)?, dir_size(&source).at(&source)?))
            })
            .await
            .map_err(|error| AppError::BadRequest(format!("reading the screens failed: {error}")))??
        };
        let (screens, size) = scanned;
        let mut meta = spec.into_meta(now, size, screens.count())?;
        if stored.iter().any(|(_, other)| other.id == meta.id) {
            return Err(AppError::BadRequest(format!(
                "two snapshots of the upload are the same one ({})",
                meta.id
            )));
        }
        if let Ok(previous) = storage.snapshot(project, &meta.id).await {
            meta.replaced_at = Some(previous.created_at);
            touched.insert(meta.id.clone());
        }
        place(storage, project, &meta, &source).await?;
        stored.push((dir, meta));
    }
    for (_, meta) in &stored {
        let Some(tag) = &meta.tag else { continue };
        for mut other in storage.list_snapshots(project).await? {
            if other.id != meta.id
                && other.implementation == meta.implementation
                && other.modes == meta.modes
                && other.tag.as_ref() == Some(tag)
            {
                moved_tags.push(format!("{tag} (was on {})", other.id));
                other.tag = None;
                storage.write_snapshot_meta(project, &other).await?;
                touched.insert(other.id);
            }
        }
    }
    let uploaded: Vec<&SnapshotMeta> = stored.iter().map(|(_, meta)| meta).collect();
    let by_dir: BTreeMap<&str, &SnapshotMeta> = stored.iter().map(|(dir, meta)| (dir.as_str(), meta)).collect();
    let mut pairs: Vec<(SnapshotMeta, SnapshotMeta)> = Vec::new();
    if !explicit.is_empty() {
        for (before, after) in explicit {
            let find = |dir: &String| {
                by_dir.get(dir.as_str()).copied().ok_or_else(|| {
                    AppError::BadRequest(format!(
                        "`comparisons` names {dir:?}, which is not a snapshot of the upload"
                    ))
                })
            };
            let (a, b) = ordered(find(before)?, find(after)?);
            pairs.push((a.clone(), b.clone()));
        }
    } else if auto_compare {
        match uploaded.as_slice() {
            [a, b] => {
                let (a, b) = ordered(a, b);
                pairs.push((a.clone(), b.clone()));
            }
            [only] => {
                if let Some(previous) = previous_of(only, &storage.list_snapshots(project).await?) {
                    let (a, b) = ordered(&previous, only);
                    pairs.push((a.clone(), b.clone()));
                }
            }
            _ => {}
        }
    }
    let mut comparisons = Vec::new();
    let mut done = BTreeSet::new();
    for (before, after) in pairs {
        if done.insert(comparison_id(&before.id, &after.id)) {
            comparisons.push(comparison::create(storage, project, &before, &after, legacy_id.clone()).await?);
        }
    }
    touched.extend(uploaded.iter().map(|meta| meta.id.clone()));
    for old in storage.list_comparisons(project).await? {
        if done.contains(&old.id) || !(touched.contains(&old.before) || touched.contains(&old.after)) {
            continue;
        }
        let (before, after) = (
            storage.snapshot(project, &old.before).await,
            storage.snapshot(project, &old.after).await,
        );
        if let (Ok(before), Ok(after)) = (before, after) {
            comparisons.push(comparison::create(storage, project, &before, &after, None).await?);
        }
    }
    let pruned = match keep {
        Some(keep) => prune(storage, project, &uploaded, keep).await?,
        None => Vec::new(),
    };
    let snapshots = uploaded.into_iter().cloned().collect();
    Ok(Ingested {
        snapshots,
        comparisons,
        moved_tags,
        pruned,
    })
}

/// Moves the images of `source` (and its `screens.json`) into the snapshot's place, replacing a snapshot there.
async fn place(storage: &Storage, project: &str, meta: &SnapshotMeta, source: &Path) -> Result<(), AppError> {
    let target = storage.snapshot_dir(project, &meta.id);
    let staged = target.with_file_name(format!(".new-{}", meta.id));
    if fs::try_exists(&staged).await.at(&staged)? {
        fs::remove_dir_all(&staged).await.at(&staged)?;
    }
    fs::create_dir_all(&staged).await.at(&staged)?;
    let info = source.join(SCREENS_FILE);
    if fs::try_exists(&info).await.at(&info)? {
        fs::rename(&info, staged.join(SCREENS_FILE)).await.at(&info)?;
    }
    fs::rename(source, staged.join(FILES_DIR)).await.at(source)?;
    write_json(&staged.join(SNAPSHOT_FILE), meta).await?;
    if fs::try_exists(&target).await.at(&target)? {
        fs::remove_dir_all(&target).await.at(&target)?;
    }
    fs::rename(&staged, &target).await.at(&target)
}

/// The newest older snapshot of the same kind: same implementation, a tag if this has one and none if not (on the
/// same branch when it names one and there is such a snapshot).
pub fn previous_of(snapshot: &SnapshotMeta, all: &[SnapshotMeta]) -> Option<SnapshotMeta> {
    let older = |other: &&SnapshotMeta| {
        other.id != snapshot.id
            && other.implementation == snapshot.implementation
            && other.modes == snapshot.modes
            && other.tag.is_some() == snapshot.tag.is_some()
            && other.time() < snapshot.time()
    };
    let candidates: Vec<&SnapshotMeta> = all.iter().filter(older).collect();
    let same_branch: Vec<&SnapshotMeta> = candidates
        .iter()
        .copied()
        .filter(|other| snapshot.branch.is_some() && other.branch == snapshot.branch)
        .collect();
    let pool = if same_branch.is_empty() {
        candidates
    } else {
        same_branch
    };
    pool.into_iter()
        .max_by_key(|other| (other.time(), other.id.clone()))
        .cloned()
}

/// Deletes the snapshots without a tag beyond the newest `keep` of each implementation of the upload.
async fn prune(
    storage: &Storage,
    project: &str,
    uploaded: &[&SnapshotMeta],
    keep: NonZeroUsize,
) -> Result<Vec<String>, AppError> {
    let kinds: BTreeSet<(&str, &BTreeMap<String, String>)> = uploaded
        .iter()
        .map(|meta| (meta.implementation.as_str(), &meta.modes))
        .collect();
    let mut pruned = Vec::new();
    for (implementation, modes) in kinds {
        let stale: Vec<String> = storage
            .list_snapshots(project)
            .await?
            .into_iter()
            .filter(|meta| meta.implementation == implementation && &meta.modes == modes && meta.tag.is_none())
            .skip(keep.get())
            .filter(|meta| !uploaded.iter().any(|new| new.id == meta.id))
            .map(|meta| meta.id)
            .collect();
        for id in stale {
            storage.delete_snapshot(project, &id).await?;
            pruned.push(id);
        }
    }
    Ok(pruned)
}

pub async fn ingest_manifest(
    storage: &Storage,
    project: &str,
    files_dir: &Path,
    manifest: Manifest,
    keep: Option<NonZeroUsize>,
) -> Result<Ingested, AppError> {
    let explicit: Vec<(String, String)> = manifest.comparisons.into_iter().map(|c| (c.before, c.after)).collect();
    let incoming = resolve_dirs(files_dir, manifest.snapshots)?;
    ingest(
        storage,
        project,
        incoming,
        &explicit,
        manifest.auto_compare.unwrap_or(true),
        keep.or(manifest.keep),
        None,
    )
    .await
}
