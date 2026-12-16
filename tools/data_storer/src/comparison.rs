use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::OffsetDateTime;
use tokio::fs;

use crate::{
    elements::changes_of,
    error::{AppError, IoContext},
    manifest::{MANIFEST_FILE, read_manifest},
    screens::{ScreenInfo, Screens, scan},
    snapshot::{SnapshotMeta, short_rev},
    storage::{FILES_DIR, Storage},
    tapes::{MotionCurve, curves_of, motion_of, tapes_of},
    templates::{
        RESULTS_FILE,
        image_comparison::{Comparison, DiffView},
    },
    thumbnail::{PREVIEW_FILE, Preview, create_preview},
};

pub const COMPARISON_FILE: &str = "comparison.json";
const SIDE_BEFORE: &str = "before";
const SIDE_AFTER: &str = "after";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComparisonMeta {
    pub id: String,
    pub before: String,
    pub after: String,
    pub kind: Comparison,
    pub before_label: String,
    pub after_label: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(default)]
    pub favourite: bool,
    pub title: String,
    pub summary: String,
    #[serde(default)]
    pub headline: Option<crate::templates::Headline>,
    /// A picture of the comparison, relative to its files: a shrunk copy of the screen that changed most.
    #[serde(default)]
    pub thumbnail: Option<String>,
    /// The id of the upload this comparison was made from, when the data predates snapshots; its old address redirects.
    pub legacy_id: Option<String>,
}

pub fn comparison_id(before: &str, after: &str) -> String {
    format!("{before}..{after}")
}

/// Two revisions of one implementation are versions of it, anything else two implementations against each other.
pub fn kind_of(a: &SnapshotMeta, b: &SnapshotMeta) -> Comparison {
    if a.implementation == b.implementation {
        Comparison::Versions
    } else {
        Comparison::Peers
    }
}

/// The side that comes first: the older one for versions, the alphabetically first implementation for peers.
pub fn ordered<'a>(a: &'a SnapshotMeta, b: &'a SnapshotMeta) -> (&'a SnapshotMeta, &'a SnapshotMeta) {
    let a_first = match kind_of(a, b) {
        Comparison::Versions => (a.time(), &a.id) <= (b.time(), &b.id),
        Comparison::Peers => (&a.implementation, &a.id) <= (&b.implementation, &b.id),
    };
    if a_first { (a, b) } else { (b, a) }
}

fn label(snapshot: &SnapshotMeta, kind: Comparison) -> String {
    match kind {
        Comparison::Versions => snapshot.label(),
        Comparison::Peers => snapshot.implementation.clone(),
    }
}

fn describe(snapshot: &SnapshotMeta) -> String {
    let mut parts = vec![format!("rev {}", short_rev(&snapshot.rev))];
    parts.extend(snapshot.tag.iter().map(|tag| format!("tag {tag}")));
    parts.extend(snapshot.branch.iter().map(|branch| format!("branch {branch}")));
    parts.extend(snapshot.author.iter().map(|author| format!("by {author}")));
    parts.join(", ")
}

fn properties(before: &SnapshotMeta, after: &SnapshotMeta, kind: Comparison, labels: (&str, &str)) -> Vec<Value> {
    let mut list = vec![
        json!({"name": labels.0, "value": describe(before)}),
        json!({"name": labels.1, "value": describe(after)}),
    ];
    if kind == Comparison::Peers && before.rev != after.rev {
        list.push(json!({"name": "warning", "value": "the two sides differ in version and in implementation at once"}));
    }
    let differing: Vec<String> = before
        .properties
        .iter()
        .filter_map(|(key, value)| {
            let other = after.properties.get(key)?;
            (other != value).then(|| format!("{key}: {value} vs {other}"))
        })
        .collect();
    if !differing.is_empty() {
        let text: String = format!("the environments differ ({})", differing.join("; "))
            .chars()
            .take(900)
            .collect();
        list.push(json!({"name": "warning", "value": text}));
    }
    for (snapshot, side) in [(before, labels.0), (after, labels.1)] {
        for (key, value) in &snapshot.properties {
            list.push(json!({"name": format!("{key} ({side})"), "value": value}));
        }
    }
    list
}

/// The items of the comparison: every screen of either side, by key, with the paths below `before/` and `after/`.
/// What a comparison says of a screen besides its pixels: changes of its elements and of its animations.
#[derive(Default)]
struct Said {
    changes: BTreeMap<String, Vec<String>>,
    motion: BTreeMap<String, Vec<String>>,
    curves: BTreeMap<String, Vec<MotionCurve>>,
}

fn items(before: &Screens, after: &Screens, said: &Said) -> Vec<Value> {
    let keys: BTreeSet<&String> = before
        .images
        .keys()
        .chain(after.images.keys())
        .chain(before.info.keys())
        .chain(after.info.keys())
        .collect();
    let plain = |key: &str| key.rsplit_once('/').map_or(key.to_owned(), |(_, last)| last.to_owned());
    let mut seen = BTreeSet::new();
    let duplicated: BTreeSet<String> = keys
        .iter()
        .filter(|key| !seen.insert(plain(key)))
        .map(|key| plain(key))
        .collect();
    keys.into_iter()
        .map(|key| {
            let infos: Vec<&ScreenInfo> = [before.info.get(key), after.info.get(key)]
                .into_iter()
                .flatten()
                .collect();
            let mut tags: Vec<&String> = infos.iter().flat_map(|info| &info.tags).collect();
            tags.sort();
            tags.dedup();
            let filters: BTreeMap<&String, &String> = infos.iter().flat_map(|info| &info.filters).collect();
            let name = if duplicated.contains(&plain(key)) {
                key.clone()
            } else {
                plain(key)
            };
            let mut item = json!({"name": name});
            let slot = item.as_object_mut();
            if let Some(slot) = slot {
                if let Some((group, _)) = key.split_once('/') {
                    slot.insert("group".to_owned(), json!(group));
                }
                if !tags.is_empty() {
                    slot.insert("tags".to_owned(), json!(tags));
                }
                if !filters.is_empty() {
                    slot.insert("filters".to_owned(), json!(filters));
                }
                if let Some(note) = infos.iter().rev().find_map(|info| info.note.clone()) {
                    slot.insert("note".to_owned(), json!(note));
                }
                if let Some(error) = infos.iter().rev().find_map(|info| info.error.clone()) {
                    slot.insert("error".to_owned(), json!(error));
                }
                let links: Vec<Value> = infos
                    .iter()
                    .flat_map(|info| &info.links)
                    .map(|(label, href)| json!({"label": label, "href": href}))
                    .collect();
                if !links.is_empty() {
                    slot.insert("links".to_owned(), json!(links));
                }
                if let Some(changes) = said.changes.get(key) {
                    slot.insert("changes".to_owned(), json!(changes));
                }
                if let Some(motion) = said.motion.get(key) {
                    slot.insert("motion".to_owned(), json!(motion));
                }
                if let Some(curves) = said.curves.get(key) {
                    slot.insert("motion_curves".to_owned(), json!(curves));
                }
                for (side, screens) in [(SIDE_BEFORE, before), (SIDE_AFTER, after)] {
                    if let Some(path) = screens.images.get(key) {
                        slot.insert(side.to_owned(), json!(format!("{side}/{path}")));
                    }
                }
            }
            item
        })
        .collect()
}

#[cfg(unix)]
fn link_dir(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(not(unix))]
fn link_dir(_target: &Path, _link: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other(
        "comparisons need symbolic links, which this system does not offer",
    ))
}

/// Compares two stored snapshots and stores the result; an existing comparison of the same pair is replaced and keeps
/// its favourite mark, its creation date and its old address.
pub async fn create(
    storage: &Storage,
    project: &str,
    before: &SnapshotMeta,
    after: &SnapshotMeta,
    legacy_id: Option<String>,
) -> Result<ComparisonMeta, AppError> {
    let id = comparison_id(&before.id, &after.id);
    let kind = kind_of(before, after);
    let (before_label, after_label) = (label(before, kind), label(after, kind));
    let dir = storage.comparison_dir(project, &id);
    let previous = storage.comparison(project, &id).await.ok();
    let staged = dir.with_file_name(format!(".new-{id}"));
    if fs::try_exists(&staged).await.at(&staged)? {
        fs::remove_dir_all(&staged).await.at(&staged)?;
    }
    let files = staged.join(FILES_DIR);
    fs::create_dir_all(&files).await.at(&files)?;
    for (side, snapshot) in [(SIDE_BEFORE, before), (SIDE_AFTER, after)] {
        let target = Path::new("..")
            .join("..")
            .join("..")
            .join(crate::storage::SNAPSHOTS_DIR)
            .join(&snapshot.id)
            .join(FILES_DIR);
        link_dir(&target, &files.join(side)).at(&files)?;
    }
    let (before_dir, after_dir) = (
        storage.snapshot_dir(project, &before.id),
        storage.snapshot_dir(project, &after.id),
    );
    let (screens_before, screens_after, said) = tokio::task::spawn_blocking(move || {
        let (before_files, after_files) = (before_dir.join(FILES_DIR), after_dir.join(FILES_DIR));
        let before = scan(&before_files, &before_dir)?;
        let after = scan(&after_files, &after_dir)?;
        let changes: BTreeMap<String, Vec<String>> = before
            .images
            .keys()
            .filter(|key| after.images.contains_key(*key))
            .map(|key| (key.clone(), changes_of(&before_files, &after_files, key)))
            .filter(|(_, changes)| !changes.is_empty())
            .collect();
        let keys: BTreeSet<&String> = before.images.keys().chain(after.images.keys()).collect();
        let tapes_before = tapes_of(&before_files, keys.iter().copied());
        let tapes_after = tapes_of(&after_files, keys.iter().copied());
        let motion: BTreeMap<String, Vec<String>> = keys
            .iter()
            .map(|key| {
                let said = motion_of(&before_files, &after_files, key, &tapes_before, &tapes_after);
                ((*key).clone(), said)
            })
            .filter(|(_, motion)| !motion.is_empty())
            .collect();
        let curves: BTreeMap<String, Vec<MotionCurve>> = motion
            .keys()
            .map(|key| {
                let curves = curves_of(&before_files, &after_files, key, &tapes_before, &tapes_after);
                (key.clone(), curves)
            })
            .filter(|(_, curves)| !curves.is_empty())
            .collect();
        Ok::<_, AppError>((
            before,
            after,
            Said {
                changes,
                motion,
                curves,
            },
        ))
    })
    .await
    .map_err(|error| AppError::BadRequest(format!("reading the screens failed: {error}")))??;
    let view = if kind == Comparison::Peers {
        DiffView::Compensated
    } else {
        DiffView::Raw
    };
    let manifest = json!({"template": {
        "name": "image-comparison", "version": 1,
        "before_label": before_label, "after_label": after_label,
        "comparison": kind, "default_view": match view { DiffView::Raw => "raw", DiffView::Compensated => "compensated" },
        "properties": properties(before, after, kind, (&before_label, &after_label)),
        "items": items(&screens_before, &screens_after, &said),
    }});
    let manifest_path = files.join(MANIFEST_FILE);
    fs::write(
        &manifest_path,
        serde_json::to_vec(&manifest).map_err(|error| AppError::BadRequest(error.to_string()))?,
    )
    .await
    .at(&manifest_path)?;
    let template = read_manifest(&files)
        .await?
        .and_then(|manifest| manifest.template)
        .ok_or_else(|| AppError::BadRequest("the generated comparison has no template".to_owned()))?;
    let prepared_dir = files.clone();
    let prepared = tokio::task::spawn_blocking(move || template.prepare(&prepared_dir))
        .await
        .map_err(|error| AppError::BadRequest(format!("comparing failed: {error}")))??;
    let results = staged.join(RESULTS_FILE);
    fs::write(&results, &prepared.results).await.at(&results)?;
    let thumbnail = match prepared.thumbnail {
        Some(picture) => {
            let files = files.clone();
            tokio::task::spawn_blocking(move || cover_of(&files, picture))
                .await
                .map_err(|error| AppError::BadRequest(format!("making the thumbnail failed: {error}")))?
        }
        None => None,
    };
    let meta = ComparisonMeta {
        id,
        before: before.id.clone(),
        after: after.id.clone(),
        kind,
        before_label,
        after_label,
        created_at: previous
            .as_ref()
            .map_or_else(OffsetDateTime::now_utc, |old| old.created_at),
        favourite: previous.as_ref().is_some_and(|old| old.favourite),
        title: prepared.title,
        summary: prepared.summary,
        headline: Some(prepared.headline),
        thumbnail,
        legacy_id: legacy_id.or_else(|| previous.and_then(|old| old.legacy_id)),
    };
    let meta_path = staged.join(COMPARISON_FILE);
    fs::write(
        &meta_path,
        serde_json::to_vec_pretty(&meta).map_err(|error| AppError::BadRequest(error.to_string()))?,
    )
    .await
    .at(&meta_path)?;
    if fs::try_exists(&dir).await.at(&dir)? {
        fs::remove_dir_all(&dir).await.at(&dir)?;
    }
    fs::create_dir_all(dir.parent().unwrap_or(&dir)).await.at(&dir)?;
    fs::rename(&staged, &dir).await.at(&dir)?;
    Ok(meta)
}

/// The picture a comparison's tile shows: `picture` itself when it is small, else a shrunk copy beside the files.
fn cover_of(files: &Path, picture: String) -> Option<String> {
    match create_preview(&files.join(&picture), &files.join(PREVIEW_FILE)) {
        Ok(Preview::Created) => Some(PREVIEW_FILE.to_owned()),
        Ok(Preview::SourceIsSmallEnough) => Some(picture),
        Err(error) => {
            log::warn!("no thumbnail for the comparison from {picture}: {error}");
            None
        }
    }
}
