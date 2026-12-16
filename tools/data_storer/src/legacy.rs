//! The original upload (one `image-comparison` v1 template with a `before` and an `after` side) as two snapshots.
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};

use crate::{
    error::{AppError, IoContext},
    ingest::Incoming,
    screens::{SCREENS_FILE, ScreenInfo},
    snapshot::SnapshotSpec,
    templates::image_comparison::{Comparison, ItemV1, SpecV1},
};

pub const BEFORE_DIR: &str = "before";
pub const AFTER_DIR: &str = "after";

/// Links a file into place, copying it when they are on different file systems.
pub fn link_or_copy(from: &Path, to: &Path) -> Result<(), AppError> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).at(parent)?;
    }
    if fs::hard_link(from, to).is_err() {
        fs::copy(from, to).at(from)?;
    }
    Ok(())
}

fn clean(part: &str) -> String {
    part.chars()
        .map(|c| if matches!(c, '/' | '\\' | '\0') { '_' } else { c })
        .collect()
}

fn looks_like_version(label: &str) -> bool {
    let digits = label.strip_prefix('v').unwrap_or(label);
    digits.starts_with(|c: char| c.is_ascii_digit()) && digits.contains('.')
}

fn screen_key(item: &ItemV1) -> String {
    let name = clean(&item.name);
    match &item.group {
        Some(group) => format!("{}/{name}", clean(group)),
        None => name,
    }
}

fn info_of(item: &ItemV1) -> Option<ScreenInfo> {
    let links: Vec<(String, String)> = item
        .links
        .iter()
        .filter(|link| link.href.starts_with("http://") || link.href.starts_with("https://"))
        .map(|link| (link.label.clone(), link.href.clone()))
        .collect();
    let info = ScreenInfo {
        tags: item.tags.clone(),
        filters: item.filters.clone(),
        note: item.note.clone(),
        error: item.error.clone(),
        links,
    };
    (!info.tags.is_empty()
        || !info.filters.is_empty()
        || info.note.is_some()
        || info.error.is_some()
        || !info.links.is_empty())
    .then_some(info)
}

fn properties(spec: &SpecV1) -> BTreeMap<String, String> {
    let mut properties: BTreeMap<String, String> = spec
        .properties
        .iter()
        .map(|property| (property.name.clone(), property.value.clone()))
        .collect();
    for link in &spec.links {
        properties.insert(format!("link: {}", link.label), link.href.clone());
    }
    properties.insert(
        "converted from".to_owned(),
        "an upload of the original format".to_owned(),
    );
    properties
}

/// Lays the two sides of `spec` out under `work/before` and `work/after`, one image per item at `group/name.ext`, and
/// describes them as snapshots. The `before` side gets a date a second older, so that it stays the earlier one.
pub fn convert(spec: &SpecV1, files_dir: &Path, work: &Path, when: OffsetDateTime) -> Result<Vec<Incoming>, AppError> {
    let peers = spec.comparison == Comparison::Peers;
    let sides = [
        (BEFORE_DIR, &spec.before_label, when - Duration::seconds(1)),
        (AFTER_DIR, &spec.after_label, when),
    ];
    let stamp = when.format(&Rfc3339).unwrap_or_default();
    let mut incoming = Vec::new();
    for (dir, label, date) in sides {
        let side_dir: PathBuf = work.join(dir);
        fs::create_dir_all(&side_dir).at(&side_dir)?;
        let mut infos: BTreeMap<String, ScreenInfo> = BTreeMap::new();
        for item in &spec.items {
            let source = if dir == BEFORE_DIR { &item.before } else { &item.after };
            let key = screen_key(item);
            if let Some(source) = source {
                let from = files_dir.join(source);
                let extension = from
                    .extension()
                    .map_or_else(|| "png".to_owned(), |e| e.to_string_lossy().into_owned());
                link_or_copy(&from, &side_dir.join(format!("{key}.{extension}")))?;
            }
            if let Some(info) = info_of(item) {
                infos.insert(key, info);
            }
        }
        if !infos.is_empty() {
            let path = side_dir.join(SCREENS_FILE);
            let bytes = serde_json::to_vec(&infos).map_err(|error| AppError::BadRequest(error.to_string()))?;
            fs::write(&path, bytes).at(&path)?;
        }
        let spec_of_side = SnapshotSpec {
            dir: dir.to_owned(),
            rev: Some(if peers {
                format!("converted-{}", crate::names::slugify(&stamp))
            } else {
                label.clone()
            }),
            tag: (!peers && looks_like_version(label)).then(|| label.clone()),
            branch: None,
            implementation: peers.then(|| label.clone()),
            author: None,
            source: None,
            rev_date: date.format(&Rfc3339).ok(),
            properties: if dir == AFTER_DIR {
                properties(spec)
            } else {
                BTreeMap::new()
            },
            modes: BTreeMap::new(),
        };
        incoming.push(Incoming {
            spec: spec_of_side,
            source: side_dir,
        });
    }
    Ok(incoming)
}
