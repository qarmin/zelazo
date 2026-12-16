use std::{collections::BTreeMap, fs, path::Path};

use serde::{Deserialize, Serialize};

use crate::{
    error::{AppError, IoContext},
    names::validate_filters,
    thumbnail::is_raster,
};

pub const SCREENS_FILE: &str = "screens.json";
const MAX_SCREENS: usize = 10_000;

/// What the sender says about one screen of a snapshot: unstable ones, notes, a failed screenshot.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScreenInfo {
    #[serde(default)]
    pub tags: Vec<String>,
    /// `key: value` pairs the page can filter by, e.g. `theme: dark`.
    #[serde(default)]
    pub filters: BTreeMap<String, String>,
    pub note: Option<String>,
    pub error: Option<String>,
    #[serde(default)]
    pub links: Vec<(String, String)>,
}

/// The screens of a snapshot: its images by key (the path without the extension, so `home/a.png` is `home/a`) and what
/// is known about them.
#[derive(Debug, Default)]
pub struct Screens {
    /// Key to the path of the image inside the snapshot's files.
    pub images: BTreeMap<String, String>,
    pub info: BTreeMap<String, ScreenInfo>,
}

impl Screens {
    pub fn count(&self) -> usize {
        self.images.len() + self.info.keys().filter(|key| !self.images.contains_key(*key)).count()
    }
}

pub fn scan(files_dir: &Path, snapshot_dir: &Path) -> Result<Screens, AppError> {
    let mut screens = Screens::default();
    walk(files_dir, files_dir, &mut screens.images)?;
    let info_path = snapshot_dir.join(SCREENS_FILE);
    match fs::read(&info_path) {
        Ok(bytes) => {
            screens.info = serde_json::from_slice(&bytes)
                .map_err(|error| AppError::BadRequest(format!("invalid {SCREENS_FILE}: {error}")))?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error).at(&info_path),
    }
    for (key, info) in &screens.info {
        validate_filters(key, &info.filters)?;
        for tag in &info.tags {
            let valid = !tag.is_empty()
                && tag.len() <= 50
                && tag.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
            if !valid {
                return Err(AppError::BadRequest(format!(
                    "tag {tag:?} of {key:?} must be 1-50 characters of [A-Za-z0-9_-]"
                )));
            }
        }
        if !screens.images.contains_key(key) && info.error.is_none() {
            return Err(AppError::BadRequest(format!(
                "{SCREENS_FILE} names {key:?}, which has no image and no `error`"
            )));
        }
    }
    if screens.count() == 0 {
        return Err(AppError::BadRequest("a snapshot needs at least one image".to_owned()));
    }
    Ok(screens)
}

fn walk(root: &Path, dir: &Path, images: &mut BTreeMap<String, String>) -> Result<(), AppError> {
    for entry in fs::read_dir(dir).at(dir)? {
        let entry = entry.at(dir)?;
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let kind = entry.file_type().at(&path)?;
        if kind.is_dir() {
            walk(root, &path, images)?;
        } else if kind.is_file() && is_raster(&path) {
            let relative = path.strip_prefix(root).unwrap_or(&path);
            let path_text = relative.to_string_lossy().replace('\\', "/");
            let key = relative.with_extension("").to_string_lossy().replace('\\', "/");
            if images.insert(key.clone(), path_text).is_some() {
                return Err(AppError::BadRequest(format!(
                    "two images share the screen name {key:?}"
                )));
            }
            if images.len() > MAX_SCREENS {
                return Err(AppError::BadRequest(format!(
                    "a snapshot holds at most {MAX_SCREENS} images"
                )));
            }
        }
    }
    Ok(())
}
