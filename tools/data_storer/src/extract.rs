use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use crate::error::{AppError, IoContext};

pub fn extract_zip(archive_path: &Path, destination: &Path, size_limit: u64, limit_mb: u64) -> Result<u64, AppError> {
    let archive_file = File::open(archive_path).at(archive_path)?;
    let mut archive = zip::ZipArchive::new(archive_file)?;
    let mut total_written = 0_u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let relative = entry
            .enclosed_name()
            .ok_or_else(|| AppError::BadRequest(format!("unsafe path in zip: {:?}", entry.name())))?;
        let target = destination.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&target).at(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).at(parent)?;
        }
        let mut output = File::create(&target).at(&target)?;
        let budget = size_limit.saturating_sub(total_written);
        let copied = io::copy(&mut entry.by_ref().take(budget.saturating_add(1)), &mut output).at(&target)?;
        total_written += copied;
        if total_written > size_limit {
            return Err(AppError::TooLarge { limit_mb });
        }
    }
    Ok(total_written)
}
