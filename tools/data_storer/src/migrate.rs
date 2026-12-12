//! Moves the uploads of the original format (an `image-comparison` template in a `history` project) into snapshots and
//! comparisons; run at start, it does nothing once there is nothing left to move.
use std::path::Path;

use time::OffsetDateTime;
use tokio::fs;

use crate::error::{AppError, IoContext};
use crate::ingest::ingest;
use crate::legacy::{AFTER_DIR, BEFORE_DIR, convert, link_or_copy};
use crate::manifest::read_manifest;
use crate::storage::{Mode, Storage};
use crate::templates::Template;

pub const BACKUP_DIR: &str = ".backup";

/// A copy of a directory made of hard links: the migration only moves and links files, so nothing it does can change
/// the content the backup points at.
fn backup_tree(from: &Path, to: &Path) -> Result<(), AppError> {
    std::fs::create_dir_all(to).at(to)?;
    for entry in std::fs::read_dir(from).at(from)? {
        let entry = entry.at(from)?;
        let target = to.join(entry.file_name());
        if entry.file_type().at(from)?.is_dir() {
            backup_tree(&entry.path(), &target)?;
        } else {
            link_or_copy(&entry.path(), &target)?;
        }
    }
    Ok(())
}

pub async fn migrate(storage: &Storage) -> Result<Vec<String>, AppError> {
    let mut moved = Vec::new();
    let stamp = OffsetDateTime::now_utc().unix_timestamp();
    for project in storage.child_dir_names(storage.root()).await? {
        if project.starts_with('.') || storage.project_mode(&project).await?.unwrap_or_default() != Mode::History {
            continue;
        }
        let mut backed_up = false;
        for upload in storage.list_uploads(&project).await?.into_iter().rev() {
            let files = storage.files_dir(&project, &upload.id);
            let Some(Template::ImageComparisonV1(spec)) =
                read_manifest(&files).await?.and_then(|manifest| manifest.template)
            else {
                continue;
            };
            if !backed_up {
                let (from, to) = (
                    storage.project_dir(&project),
                    storage.root().join(BACKUP_DIR).join(stamp.to_string()).join(&project),
                );
                tokio::task::spawn_blocking(move || backup_tree(&from, &to))
                    .await
                    .map_err(|error| AppError::BadRequest(format!("backup failed: {error}")))??;
                log::info!("backed up {project} before migrating it");
                backed_up = true;
            }
            let work = storage.project_dir(&project).join(format!(".migrate-{}", upload.id));
            let created = upload.meta.created_at;
            let incoming = {
                let (work, files) = (work.clone(), files.clone());
                tokio::task::spawn_blocking(move || convert(&spec, &files, &work, created))
                    .await
                    .map_err(|error| AppError::BadRequest(format!("conversion failed: {error}")))??
            };
            let explicit = [(BEFORE_DIR.to_owned(), AFTER_DIR.to_owned())];
            ingest(
                storage,
                &project,
                incoming,
                &explicit,
                false,
                None,
                Some(upload.id.clone()),
            )
            .await?;
            fs::remove_dir_all(&work).await.at(&work)?;
            storage.delete_upload(&project, &upload.id).await?;
            log::info!("migrated upload {project}/{} into snapshots", upload.id);
            moved.push(format!("{project}/{}", upload.id));
        }
    }
    Ok(moved)
}
