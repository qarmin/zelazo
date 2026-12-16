use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    fs,
    num::NonZeroUsize,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

use maud::{Markup, PreEscaped, html};
use percent_encoding::utf8_percent_encode;
use serde::{Deserialize, Serialize};

use crate::{
    error::AppError,
    names::{safe_relative_path, validate_filters},
    pages::{PATH_SEGMENT, tag_style},
    rgba::RgbaImage,
    tapes::{MAX_CURVES, MAX_MOMENTS, MotionCurve},
    thumbnail::{MAX_DECODE_BYTES, decode_image, is_raster},
};

mod cards;
mod compare;
mod page;
mod stats;
#[cfg(test)]
mod tests;

pub use self::page::render;
use self::{
    cards::{changed_card, failed_card, pager, resized_card, tile},
    compare::compare_all,
    stats::{Counts, Stats, delta_percent, href, percent, size_text, thumbnail_path},
};

const STYLE: &str = include_str!("../../assets/comparison.css");
const SCRIPT: &str = include_str!("../../assets/comparison.js");
const INFO_ICON: &str = r#"<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/></svg>"#;
const VIEW_ICON: &str = r#"<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M4 6h10M18 6h2M4 12h4M12 12h8M4 18h12M20 18h0"/><circle cx="16" cy="6" r="2"/><circle cx="10" cy="12" r="2"/><circle cx="18" cy="18" r="2"/></svg>"#;
const DEFAULT_TOLERANCE: u8 = 8;
const MAX_ITEMS: usize = 10_000;
const MAX_LABEL_CHARS: usize = 200;
const MAX_TEXT_CHARS: usize = 1000;
const MAX_CHANGES: usize = 200;
const MAX_ERROR_CHARS: usize = 20_000;
const TILE: u32 = 16;
const MAX_REGIONS: usize = 50;
// The compensated difference: a changed pixel whose color lies within the range of the other image's pixels around it
// (both ways) is antialiasing, a sub-pixel shift or a line one pixel thicker; what is left in groups this small is
// dropped as noise.
const COMPENSATION_RADIUS: u32 = 1;
const MIN_CLUSTER_PIXELS: usize = 4;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecV1 {
    pub before_label: String,
    pub after_label: String,
    #[serde(default = "default_tolerance")]
    pub tolerance: u8,
    #[serde(default)]
    pub default_view: DiffView,
    #[serde(default)]
    pub comparison: Comparison,
    #[serde(default)]
    pub properties: Vec<Property>,
    #[serde(default)]
    pub links: Vec<Link>,
    pub items: Vec<ItemV1>,
}

/// Which difference the page shows first; the toolbar switches between them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffView {
    Raw,
    #[default]
    Compensated,
}

impl DiffView {
    fn name(self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::Compensated => "compensated",
        }
    }
}

/// `versions`: two revisions of one thing (changed, added, removed); `peers`: two implementations of the same thing
/// compared against each other, where nothing is added or removed, only different or only on one side.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Comparison {
    #[default]
    Versions,
    Peers,
}

/// The visible words of a page; the statuses in the data attributes, CSS classes and stored results stay the same.
struct Words<'a> {
    comparison: Comparison,
    before: &'a str,
    after: &'a str,
}

impl<'a> Words<'a> {
    fn of(spec: &'a SpecV1) -> Self {
        Self {
            comparison: spec.comparison,
            before: &spec.before_label,
            after: &spec.after_label,
        }
    }

    fn peers(&self) -> bool {
        self.comparison == Comparison::Peers
    }

    fn title(&self) -> String {
        match self.comparison {
            Comparison::Versions => format!("{} -> {}", self.before, self.after),
            Comparison::Peers => format!("{} vs {}", self.before, self.after),
        }
    }

    fn status(&self, status: &str) -> String {
        match (self.comparison, status) {
            (Comparison::Peers, "changed" | "resized") => "different".to_owned(),
            (Comparison::Peers, "added") => format!("only in {}", self.after),
            (Comparison::Peers, "removed") => format!("only in {}", self.before),
            _ => status.to_owned(),
        }
    }

    /// The tag of a card; changed ones need none, their section and stats say it.
    fn tag(&self, status: &str) -> Option<String> {
        match (self.comparison, status) {
            (_, "changed") => None,
            (Comparison::Peers, "resized") => Some("different size".to_owned()),
            _ => Some(self.status(status)),
        }
    }

    fn images(&self, status: &str) -> String {
        match (self.comparison, status) {
            (Comparison::Peers, "added" | "removed") => format!("the images {}", self.status(status)),
            _ => format!("the {} images", self.status(status)),
        }
    }

    fn changed(&self) -> &'static str {
        match self.comparison {
            Comparison::Versions => "changed",
            Comparison::Peers => "different",
        }
    }

    fn change(&self) -> &'static str {
        match self.comparison {
            Comparison::Versions => "change",
            Comparison::Peers => "difference",
        }
    }

    fn most_changed(&self) -> &'static str {
        match self.comparison {
            Comparison::Versions => "most changed",
            Comparison::Peers => "most different",
        }
    }

    /// Status of a resized item in the filters: peers count it among the different ones.
    fn resized_status(&self) -> &'static str {
        match self.comparison {
            Comparison::Versions => "resized",
            Comparison::Peers => "changed",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Property {
    pub name: String,
    pub value: String,
    pub href: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub label: String,
    pub href: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemV1 {
    pub name: String,
    pub group: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// `key: value` pairs; the page has one select per key, so any grouping (theme, scale, locale) needs no change here.
    #[serde(default)]
    pub filters: BTreeMap<String, String>,
    pub note: Option<String>,
    pub error: Option<String>,
    #[serde(default)]
    pub links: Vec<Link>,
    /// What changed in the screen besides its pixels, one sentence each.
    #[serde(default)]
    pub changes: Vec<String>,
    /// How its animations changed, one sentence each.
    #[serde(default)]
    pub motion: Vec<String>,
    /// The numbers behind `motion`: a channel of a node over the moments of a tape, both sides.
    #[serde(default)]
    pub motion_curves: Vec<MotionCurve>,
    pub before: Option<String>,
    pub after: Option<String>,
}

fn default_tolerance() -> u8 {
    DEFAULT_TOLERANCE
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl Area {
    fn pixel(x: u32, y: u32) -> Self {
        Self {
            left: x,
            top: y,
            right: x + 1,
            bottom: y + 1,
        }
    }

    fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    fn pixels(self) -> u64 {
        u64::from(self.right - self.left) * u64::from(self.bottom - self.top)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Difference {
    pub size: Size,
    pub pixels: u64,
    pub share: f64,
    pub max_delta: u8,
    pub mean_delta: f64,
    pub mean_error: f64,
    pub area: Area,
    pub region_count: usize,
    pub regions: Vec<Area>,
    pub compensated: Compensated,
}

/// What is left of a difference after the compensation.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Compensated {
    pub pixels: u64,
    pub share: f64,
    pub area: Option<Area>,
    pub region_count: usize,
    pub regions: Vec<Area>,
}

impl Difference {
    fn share_in(&self, view: DiffView) -> f64 {
        match view {
            DiffView::Raw => self.share,
            DiffView::Compensated => self.compensated.share,
        }
    }

    /// The status of the item in `view`: a difference that the compensation removes entirely is `similar`.
    fn status_in(&self, view: DiffView) -> &'static str {
        if view == DiffView::Compensated && self.compensated.pixels == 0 {
            "similar"
        } else {
            "changed"
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "status")]
pub enum Outcome {
    Identical(Size),
    Changed(Difference),
    Resized { before: Size, after: Size },
    Added(Size),
    Removed(Size),
    Failed,
}

impl Outcome {
    fn status(&self) -> &'static str {
        match self {
            Self::Identical(_) => "identical",
            Self::Changed(_) => "changed",
            Self::Resized { .. } => "resized",
            Self::Added(_) => "added",
            Self::Removed(_) => "removed",
            Self::Failed => "failed",
        }
    }
}

// Bump when the computed statistics change: stored results of an older format are computed again from the upload.
const RESULTS_FORMAT: u32 = 2;

#[derive(Debug, Serialize, Deserialize)]
pub struct Results {
    #[serde(default)]
    pub format: u32,
    pub outcomes: Vec<Outcome>,
}

pub fn results_are_current(spec: &SpecV1, results: &[u8]) -> bool {
    serde_json::from_slice::<Results>(results)
        .is_ok_and(|results| results.format == RESULTS_FORMAT && results.outcomes.len() == spec.items.len())
}

pub fn prepare(spec: &SpecV1, files_dir: &Path) -> Result<super::Prepared, AppError> {
    validate(spec, files_dir)?;
    let outcomes = compare_all(spec, files_dir)?;
    let entries: Vec<(&ItemV1, &Outcome)> = spec.items.iter().zip(&outcomes).collect();
    let thumbnail = thumbnail_path(&entries);
    let words = Words::of(spec);
    let stats = Stats::of(&entries, spec.default_view);
    let summary = stats.summary(&words);
    let headline = super::Headline {
        total: stats.counts.total,
        changed: stats.counts.changed,
        similar: stats.counts.similar,
        resized: stats.counts.resized,
        added: stats.counts.added,
        removed: stats.counts.removed,
        failed: stats.counts.failed,
        max_percent: stats.counts.max_share.map(|share| share * 100.0),
    };
    let results = serde_json::to_vec(&Results {
        format: RESULTS_FORMAT,
        outcomes,
    })
    .map_err(|error| AppError::BadRequest(error.to_string()))?;
    Ok(super::Prepared {
        headline,
        results,
        title: words.title(),
        summary,
        thumbnail,
    })
}

pub fn validate(spec: &SpecV1, files_dir: &Path) -> Result<(), AppError> {
    check_text("before_label", &spec.before_label, MAX_LABEL_CHARS, false)?;
    check_text("after_label", &spec.after_label, MAX_LABEL_CHARS, false)?;
    for property in &spec.properties {
        check_text("property name", &property.name, MAX_LABEL_CHARS, false)?;
        check_text("property value", &property.value, MAX_TEXT_CHARS, true)?;
        if let Some(href) = &property.href {
            check_link(href)?;
        }
    }
    for link in &spec.links {
        check_text("link label", &link.label, MAX_LABEL_CHARS, false)?;
        check_link(&link.href)?;
    }
    if spec.items.is_empty() || spec.items.len() > MAX_ITEMS {
        return Err(bad(format!("items must hold 1 to {MAX_ITEMS} images")));
    }
    let mut names = HashSet::new();
    for item in &spec.items {
        check_text("item name", &item.name, MAX_LABEL_CHARS, false)?;
        if !names.insert(item.name.as_str()) {
            return Err(bad(format!("item name {:?} is not unique", item.name)));
        }
        if let Some(group) = &item.group {
            check_text("group", group, MAX_LABEL_CHARS, false)?;
        }
        if let Some(note) = &item.note {
            check_text("note", note, MAX_TEXT_CHARS, true)?;
        }
        if item.changes.len() > MAX_CHANGES {
            return Err(bad(format!("item {:?} has more than {MAX_CHANGES} changes", item.name)));
        }
        for change in &item.changes {
            check_text("change", change, MAX_TEXT_CHARS, false)?;
        }
        if item.motion.len() > MAX_CHANGES {
            return Err(bad(format!(
                "item {:?} has more than {MAX_CHANGES} motion changes",
                item.name
            )));
        }
        for change in &item.motion {
            check_text("motion change", change, MAX_TEXT_CHARS, false)?;
        }
        if item.motion_curves.len() > MAX_CURVES {
            return Err(bad(format!(
                "item {:?} has more than {MAX_CURVES} motion curves",
                item.name
            )));
        }
        for curve in &item.motion_curves {
            check_text("motion curve", &curve.title, MAX_TEXT_CHARS, false)?;
            let moments = curve.at_ms.len();
            if moments > MAX_MOMENTS || curve.before.len() != moments || curve.after.len() != moments {
                return Err(bad(format!(
                    "motion curve {:?} needs one value a side per moment, at most {MAX_MOMENTS}",
                    curve.title
                )));
            }
        }
        validate_filters(&item.name, &item.filters)?;
        for tag in &item.tags {
            let valid = !tag.is_empty()
                && tag.len() <= 50
                && tag.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
            if !valid {
                return Err(bad(format!(
                    "tag {tag:?} of {:?} must be 1-50 characters of [A-Za-z0-9_-]",
                    item.name
                )));
            }
        }
        if let Some(error) = &item.error {
            check_text("error", error, MAX_ERROR_CHARS, false)?;
        }
        for link in &item.links {
            check_text("link label", &link.label, MAX_LABEL_CHARS, false)?;
            check_link(&link.href)?;
        }
        if item.before.is_none() && item.after.is_none() && item.error.is_none() {
            return Err(bad(format!("item {:?} needs `before`, `after` or `error`", item.name)));
        }
        for path in item.before.iter().chain(&item.after) {
            image_path(files_dir, path).map_err(|error| bad(format!("item {:?}: {error}", item.name)))?;
        }
    }
    Ok(())
}

fn check_text(kind: &str, text: &str, max_chars: usize, may_be_empty: bool) -> Result<(), AppError> {
    if (!may_be_empty && text.trim().is_empty()) || text.chars().count() > max_chars {
        return Err(bad(format!(
            "{kind} must be {}1-{max_chars} characters",
            if may_be_empty { "0 or " } else { "" }
        )));
    }
    Ok(())
}

fn check_link(href: &str) -> Result<(), AppError> {
    let is_web = href.starts_with("http://") || href.starts_with("https://");
    if is_web || (!href.contains(':') && safe_relative_path(href).is_ok()) {
        Ok(())
    } else {
        Err(bad(format!(
            "link {href:?} must be an http(s) URL or a relative path inside the upload"
        )))
    }
}

fn image_path(files_dir: &Path, raw: &str) -> Result<PathBuf, String> {
    let path = files_dir.join(safe_relative_path(raw).map_err(|error| error.to_string())?);
    if !is_raster(&path) {
        return Err(format!("{raw:?} is not a png, jpg, jpeg, webp or gif image"));
    }
    if !path.is_file() {
        return Err(format!("{raw:?} is not a file of the upload"));
    }
    Ok(path)
}

fn bad(message: String) -> AppError {
    AppError::BadRequest(message)
}
