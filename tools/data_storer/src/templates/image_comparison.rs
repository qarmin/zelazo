use std::collections::{BTreeMap, HashSet, VecDeque};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{fs, thread};

use maud::{Markup, PreEscaped, html};
use percent_encoding::utf8_percent_encode;
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::names::safe_relative_path;
use crate::pages::{PATH_SEGMENT, tag_style};
use crate::rgba::RgbaImage;
use crate::tapes::{MAX_CURVES, MAX_MOMENTS, MotionCurve};
use crate::thumbnail::{MAX_DECODE_BYTES, decode_image, is_raster};

const STYLE: &str = include_str!("../assets/comparison.css");
const SCRIPT: &str = include_str!("../assets/comparison.js");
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

fn compare_all(spec: &SpecV1, files_dir: &Path) -> Result<Vec<Outcome>, AppError> {
    let next = AtomicUsize::new(0);
    let workers = thread::available_parallelism()
        .map_or(1, NonZeroUsize::get)
        .min(spec.items.len());
    let mut done: Vec<(usize, Result<Outcome, AppError>)> = thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = spec.items.get(index) else {
                            break done;
                        };
                        done.push((index, compare_item(item, files_dir, spec.tolerance)));
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().unwrap_or_default())
            .collect()
    });
    if done.len() != spec.items.len() {
        return Err(bad("image comparison failed unexpectedly".to_owned()));
    }
    done.sort_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, outcome)| outcome).collect()
}

fn compare_item(item: &ItemV1, files_dir: &Path, tolerance: u8) -> Result<Outcome, AppError> {
    let path = |raw: &str| image_path(files_dir, raw).map_err(bad);
    let outcome = match (&item.before, &item.after) {
        (Some(before), Some(after)) => compare_pair(&path(before)?, &path(after)?, tolerance),
        (None, Some(after)) => dimensions(&path(after)?).map(Outcome::Added),
        (Some(before), None) => dimensions(&path(before)?).map(Outcome::Removed),
        (None, None) => Ok(Outcome::Failed),
    };
    outcome.map_err(|error| bad(format!("item {:?}: {error}", item.name)))
}

fn compare_pair(before: &Path, after: &Path, tolerance: u8) -> Result<Outcome, AppError> {
    let read = |path: &Path| fs::read(path).map_err(|error| bad(format!("{}: {error}", path.display())));
    if read(before)? == read(after)? {
        return dimensions(after).map(Outcome::Identical);
    }
    let (before_image, after_image) = (decode(before)?, decode(after)?);
    let (before_size, after_size) = (size_of(&before_image), size_of(&after_image));
    if before_size != after_size {
        return Ok(Outcome::Resized {
            before: before_size,
            after: after_size,
        });
    }
    Ok(difference(&before_image, &after_image, tolerance).map_or(Outcome::Identical(after_size), Outcome::Changed))
}

fn dimensions(path: &Path) -> Result<Size, AppError> {
    let bytes =
        imagia::read_file(path, MAX_DECODE_BYTES).map_err(|error| bad(format!("{}: {error}", path.display())))?;
    imagia::info(&bytes)
        .map(|info| Size {
            width: info.width,
            height: info.height,
        })
        .map_err(|error| bad(format!("{}: {error}", path.display())))
}

fn decode(path: &Path) -> Result<RgbaImage, AppError> {
    let failed = |error: &dyn std::fmt::Display| bad(format!("{}: {error}", path.display()));
    let image = decode_image(path).map_err(|error| failed(&error))?;
    let (width, height) = (image.width(), image.height());
    RgbaImage::from_rgba8(width, height, image.into_rgba8()).ok_or_else(|| failed(&"inconsistent pixel data"))
}

fn size_of(image: &RgbaImage) -> Size {
    Size {
        width: image.width(),
        height: image.height(),
    }
}

#[expect(clippy::cast_precision_loss, reason = "pixel counts far below 2^52")]
fn difference(before: &RgbaImage, after: &RgbaImage, tolerance: u8) -> Option<Difference> {
    let size = size_of(after);
    let mut changed: Vec<(u32, u32)> = Vec::new();
    let (mut max_delta, mut changed_delta, mut total_delta) = (0_u8, 0_u64, 0_u64);
    for ((x, y, new), old) in after.enumerate_pixels().zip(before.pixels()) {
        let delta = old.iter().zip(new).map(|(a, b)| a.abs_diff(b)).max().unwrap_or(0);
        total_delta += u64::from(delta);
        max_delta = max_delta.max(delta);
        if delta > tolerance {
            changed.push((x, y));
            changed_delta += u64::from(delta);
        }
    }
    let pixels = changed.len() as u64;
    if pixels == 0 {
        return None;
    }
    let regions = regions_of(size, &changed);
    let area = regions.iter().copied().reduce(Area::union)?;
    let image_pixels = u64::from(size.width) * u64::from(size.height);
    let kept = compensate(before, after, tolerance, &changed);
    let kept_regions = regions_of(size, &kept);
    Some(Difference {
        size,
        pixels,
        share: pixels as f64 / image_pixels as f64,
        max_delta,
        mean_delta: changed_delta as f64 / pixels as f64,
        mean_error: total_delta as f64 / image_pixels as f64,
        area,
        region_count: regions.len(),
        regions: regions.into_iter().take(MAX_REGIONS).collect(),
        compensated: Compensated {
            pixels: kept.len() as u64,
            share: kept.len() as f64 / image_pixels as f64,
            area: kept_regions.iter().copied().reduce(Area::union),
            region_count: kept_regions.len(),
            regions: kept_regions.into_iter().take(MAX_REGIONS).collect(),
        },
    })
}

/// The regions of the changed pixels, the largest first.
fn regions_of(size: Size, pixels: &[(u32, u32)]) -> Vec<Area> {
    let tiles_wide = size.width.div_ceil(TILE);
    let tiles_high = size.height.div_ceil(TILE);
    let mut tiles: Vec<Option<Area>> = vec![None; (tiles_wide * tiles_high) as usize];
    for &(x, y) in pixels {
        if let Some(tile) = tiles.get_mut(((y / TILE) * tiles_wide + x / TILE) as usize) {
            *tile = Some(tile.map_or(Area::pixel(x, y), |area| area.union(Area::pixel(x, y))));
        }
    }
    let mut regions = connected_regions(&tiles, tiles_wide, tiles_high);
    regions.sort_by_key(|region| std::cmp::Reverse(region.pixels()));
    regions
}

/// Whether every channel of `color` lies within the range of `image`'s pixels around (x, y), widened by `tolerance`.
fn within_neighbourhood(color: [u8; 4], image: &RgbaImage, x: u32, y: u32, tolerance: u8) -> bool {
    let (mut low, mut high) = ([u8::MAX; 4], [u8::MIN; 4]);
    for ny in y.saturating_sub(COMPENSATION_RADIUS)..=(y + COMPENSATION_RADIUS).min(image.height() - 1) {
        for nx in x.saturating_sub(COMPENSATION_RADIUS)..=(x + COMPENSATION_RADIUS).min(image.width() - 1) {
            for ((low, high), value) in low.iter_mut().zip(high.iter_mut()).zip(image.get_pixel(nx, ny)) {
                *low = (*low).min(value);
                *high = (*high).max(value);
            }
        }
    }
    color.iter().zip(low.iter().zip(&high)).all(|(&value, (&low, &high))| {
        value >= low.saturating_sub(tolerance) && value <= high.saturating_add(tolerance)
    })
}

/// The changed pixels left after the compensation (see `COMPENSATION_RADIUS`).
fn compensate(before: &RgbaImage, after: &RgbaImage, tolerance: u8, changed: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let width = after.width();
    let mut kept: HashSet<(u32, u32)> = changed
        .iter()
        .copied()
        .filter(|&(x, y)| {
            !(within_neighbourhood(after.get_pixel(x, y), before, x, y, tolerance)
                && within_neighbourhood(before.get_pixel(x, y), after, x, y, tolerance))
        })
        .collect();
    let mut seen: HashSet<(u32, u32)> = HashSet::new();
    let mut noise = Vec::new();
    let mut ordered: Vec<(u32, u32)> = kept.iter().copied().collect();
    ordered.sort_unstable_by_key(|&(x, y)| (y, x));
    for start in ordered {
        if !seen.insert(start) {
            continue;
        }
        let mut cluster = vec![start];
        let mut queue = VecDeque::from([start]);
        while let Some((x, y)) = queue.pop_front() {
            for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let (Some(nx), Some(ny)) = (x.checked_add_signed(dx), y.checked_add_signed(dy)) else {
                    continue;
                };
                if nx < width && kept.contains(&(nx, ny)) && seen.insert((nx, ny)) {
                    cluster.push((nx, ny));
                    queue.push_back((nx, ny));
                }
            }
        }
        if cluster.len() < MIN_CLUSTER_PIXELS {
            noise.extend(cluster);
        }
    }
    for pixel in noise {
        kept.remove(&pixel);
    }
    let mut kept: Vec<(u32, u32)> = kept.into_iter().collect();
    kept.sort_unstable_by_key(|&(x, y)| (y, x));
    kept
}

// Changed tiles touching each other (also diagonally) form one region.
fn connected_regions(tiles: &[Option<Area>], tiles_wide: u32, tiles_high: u32) -> Vec<Area> {
    let mut visited = vec![false; tiles.len()];
    let mut regions = Vec::new();
    for start in 0..tiles.len() {
        if visited.get(start) != Some(&false) || tiles.get(start).copied().flatten().is_none() {
            continue;
        }
        let mut region: Option<Area> = None;
        let mut queue = VecDeque::from([start]);
        if let Some(seen) = visited.get_mut(start) {
            *seen = true;
        }
        while let Some(index) = queue.pop_front() {
            let Some(Some(area)) = tiles.get(index).copied() else {
                continue;
            };
            region = Some(region.map_or(area, |region| region.union(area)));
            let (x, y) = ((index as u32) % tiles_wide, (index as u32) / tiles_wide);
            for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let (Some(nx), Some(ny)) = (x.checked_add_signed(dx), y.checked_add_signed(dy)) else {
                    continue;
                };
                if nx >= tiles_wide || ny >= tiles_high {
                    continue;
                }
                let neighbour = (ny * tiles_wide + nx) as usize;
                if tiles.get(neighbour).copied().flatten().is_some()
                    && let Some(seen) = visited.get_mut(neighbour)
                    && !*seen
                {
                    *seen = true;
                    queue.push_back(neighbour);
                }
            }
        }
        regions.extend(region);
    }
    regions
}

fn thumbnail_path(entries: &[(&ItemV1, &Outcome)]) -> Option<String> {
    let after_of = |wanted: fn(&Outcome) -> bool| {
        entries
            .iter()
            .find(|(_, outcome)| wanted(outcome))
            .and_then(|(item, _)| item.after.clone())
    };
    entries
        .iter()
        .filter_map(|(item, outcome)| match outcome {
            Outcome::Changed(difference) => Some((item, difference.share)),
            _ => None,
        })
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .and_then(|(item, _)| item.after.clone())
        .or_else(|| after_of(|outcome| matches!(outcome, Outcome::Resized { .. })))
        .or_else(|| after_of(|outcome| matches!(outcome, Outcome::Added(_))))
        .or_else(|| {
            entries
                .first()
                .and_then(|(item, _)| item.after.clone().or_else(|| item.before.clone()))
        })
}

#[derive(Default)]
struct Counts {
    total: usize,
    changed: usize,
    similar: usize,
    resized: usize,
    added: usize,
    removed: usize,
    identical: usize,
    failed: usize,
    max_share: Option<f64>,
}

impl Counts {
    fn add(&mut self, outcome: &Outcome, view: DiffView) {
        self.total += 1;
        match outcome {
            Outcome::Identical(_) => self.identical += 1,
            Outcome::Changed(difference) if difference.status_in(view) == "similar" => self.similar += 1,
            Outcome::Changed(difference) => {
                self.changed += 1;
                let share = difference.share_in(view);
                self.max_share = Some(self.max_share.map_or(share, |max| max.max(share)));
            }
            Outcome::Resized { .. } => self.resized += 1,
            Outcome::Added(_) => self.added += 1,
            Outcome::Removed(_) => self.removed += 1,
            Outcome::Failed => self.failed += 1,
        }
    }
}

struct Stats<'a> {
    counts: Counts,
    mean_share: Option<f64>,
    changed_pixels: u64,
    biggest: Option<(&'a str, f64)>,
    groups: BTreeMap<&'a str, Counts>,
}

impl<'a> Stats<'a> {
    #[expect(clippy::cast_precision_loss, reason = "item counts are small")]
    fn of(entries: &[(&'a ItemV1, &'a Outcome)], view: DiffView) -> Self {
        let mut counts = Counts::default();
        let mut groups: BTreeMap<&str, Counts> = BTreeMap::new();
        let mut share_sum = 0.0;
        let mut changed_pixels = 0;
        let mut biggest: Option<(&str, f64)> = None;
        for (item, outcome) in entries {
            counts.add(outcome, view);
            if let Some(group) = &item.group {
                groups.entry(group.as_str()).or_default().add(outcome, view);
            }
            if let Outcome::Changed(difference) = outcome
                && difference.status_in(view) == "changed"
            {
                let share = difference.share_in(view);
                share_sum += share;
                changed_pixels += match view {
                    DiffView::Raw => difference.pixels,
                    DiffView::Compensated => difference.compensated.pixels,
                };
                if biggest.is_none_or(|(_, biggest)| share > biggest) {
                    biggest = Some((item.name.as_str(), share));
                }
            }
        }
        Self {
            mean_share: (counts.changed > 0).then(|| share_sum / counts.changed as f64),
            counts,
            changed_pixels,
            biggest,
            groups,
        }
    }

    fn summary(&self, words: &Words<'_>) -> String {
        let counts = &self.counts;
        let changed = if words.peers() {
            counts.changed + counts.resized
        } else {
            counts.changed
        };
        let mut parts = vec![match counts.max_share {
            Some(max) => format!("{changed} {} (max {})", words.changed(), percent(max)),
            None => format!("{changed} {}", words.changed()),
        }];
        if counts.similar > 0 {
            parts.push(format!("{} similar", counts.similar));
        }
        if words.peers() {
            for (status, count) in [("added", counts.added), ("removed", counts.removed)] {
                if count > 0 {
                    parts.push(format!("{count} {}", words.status(status)));
                }
            }
        } else {
            if counts.resized > 0 {
                parts.push(format!("{} resized", counts.resized));
            }
            parts.push(format!("{} added", counts.added));
            parts.push(format!("{} removed", counts.removed));
        }
        if counts.failed > 0 {
            parts.push(format!("{} failed", counts.failed));
        }
        format!("{} of {} images", parts.join(", "), counts.total)
    }
}

fn percent(share: f64) -> String {
    let value = share * 100.0;
    if value > 0.0 && value < 0.01 {
        "<0.01%".to_owned()
    } else {
        format!("{value:.2}%")
    }
}

fn delta_percent(delta: f64) -> String {
    format!("{:.1}%", delta / 255.0 * 100.0)
}

fn href(path: &str) -> String {
    path.split('/')
        .map(|segment| utf8_percent_encode(segment, PATH_SEGMENT).to_string())
        .collect::<Vec<_>>()
        .join("/")
}

fn size_text(size: Size) -> String {
    format!("{}x{}", size.width, size.height)
}

pub fn render(spec: &SpecV1, results: &[u8]) -> Result<Markup, AppError> {
    let results: Results =
        serde_json::from_slice(results).map_err(|error| bad(format!("stored comparison results: {error}")))?;
    if results.outcomes.len() != spec.items.len() {
        return Err(bad("stored comparison results do not match the items".to_owned()));
    }
    let entries: Vec<(&ItemV1, &Outcome)> = spec.items.iter().zip(&results.outcomes).collect();
    let words = Words::of(spec);
    let stats = Stats::of(&entries, spec.default_view);
    let raw = Stats::of(&entries, DiffView::Raw);
    let compensated = Stats::of(&entries, DiffView::Compensated);
    let mut changed: Vec<_> = entries
        .iter()
        .filter_map(|(item, outcome)| match outcome {
            Outcome::Changed(difference) => Some((*item, difference)),
            _ => None,
        })
        .collect();
    changed.sort_by(|(_, a), (_, b)| b.share.total_cmp(&a.share));
    let of_status = |status: &str| -> Vec<(&ItemV1, &Outcome)> {
        entries
            .iter()
            .filter(|(_, outcome)| outcome.status() == status)
            .copied()
            .collect()
    };
    Ok(html! {
        style { (PreEscaped(STYLE)) }
        div class="cmp-root" data-view=(spec.default_view.name()) {
        div class="cmp-head" {
            h1 {
                (spec.before_label)
                span class="arrow" { @if words.peers() { " vs " } @else { " -> " } }
                (spec.after_label)
            }
            div class="view-raw" { (summary_line(&raw, &words)) }
            div class="view-compensated" { (summary_line(&compensated, &words)) }
            (details(spec, &raw, &compensated, &words))
        }
        (toolbar(spec, &stats, &raw, &compensated, &words))
        @if !changed.is_empty() {
            section data-section {
                h2 { @if words.peers() { "Different" } @else { "Changed" } }
                div class="cards" data-sortable { @for (item, difference) in &changed { (changed_card(spec, item, difference)) } }
            }
        }
        @for (status, title) in [("resized", if words.peers() { "Different size" } else { "Resized" }), ("failed", "Failed")] {
            @let items = of_status(status);
            @if !items.is_empty() {
                section data-section {
                    h2 { (title) }
                    div class="cards" data-sortable {
                        @for (item, outcome) in &items {
                            @match outcome {
                                Outcome::Resized { .. } => (resized_card(spec, item, outcome, &words)),
                                _ => (failed_card(item, &words)),
                            }
                        }
                    }
                }
            }
        }
        @for (status, title, label) in [
            ("added", "Added", &spec.after_label),
            ("removed", "Removed", &spec.before_label),
            ("identical", "Identical", &spec.after_label),
        ] {
            @let items = of_status(status);
            @if !items.is_empty() {
                section data-section {
                    @if words.peers() && status != "identical" {
                        h2 { "Only in " (label) }
                    } @else {
                        h2 { (title) span class="muted" { " - " (label) } }
                    }
                    div class="cards" data-sortable { @for (item, outcome) in &items { (tile(item, outcome, &words)) } }
                }
            }
        }
        p class="empty-page hidden" { "Nothing matches the filters." }
        div class="bottom-pager" { (pager()) }
        }
        script { (PreEscaped(SCRIPT)) }
    })
}

fn summary_line(stats: &Stats<'_>, words: &Words<'_>) -> Markup {
    let counts = &stats.counts;
    let changed = if words.peers() {
        counts.changed + counts.resized
    } else {
        counts.changed
    };
    html! {
        p class="summary-line" {
            span class="stat changed" { b { (changed) } " " (words.changed()) }
            @if counts.similar > 0 {
                span class="stat similar" title="differences the compensation removes: antialiasing, sub-pixel shifts, lines 1px thicker" {
                    b { (counts.similar) } " similar"
                }
            }
            @if words.peers() {
                @if counts.added > 0 { span class="stat added" { b { (counts.added) } " " (words.status("added")) } }
                @if counts.removed > 0 { span class="stat removed" { b { (counts.removed) } " " (words.status("removed")) } }
            } @else {
                @if counts.resized > 0 { span class="stat resized" { b { (counts.resized) } " resized" } }
                span class="stat added" { b { (counts.added) } " added" }
                span class="stat removed" { b { (counts.removed) } " removed" }
            }
            @if counts.failed > 0 { span class="stat failed" { b { (counts.failed) } " failed" } }
            span class="stat" { b { (counts.identical) } " identical" }
            span class="stat" { "of " b { (counts.total) } }
            @if let Some(max) = counts.max_share {
                span class="stat" title=(format!("share of differing pixels in the {} image", words.most_changed())) {
                    "largest " (words.change()) " " b { (percent(max)) }
                }
            }
        }
    }
}

fn details(spec: &SpecV1, raw: &Stats<'_>, compensated: &Stats<'_>, words: &Words<'_>) -> Markup {
    html! {
        details class="menu details-menu" {
            summary class="menu-button" title="what was compared, totals, links" { (PreEscaped(INFO_ICON)) "Details" }
            div class="menu-panel details-panel" {
            dl {
                @for property in &spec.properties {
                    dt { (property.name) }
                    dd { @match &property.href { Some(href) => a href=(href) { (property.value) }, None => (property.value) } }
                }
                @for (class, stats) in [("view-raw", raw), ("view-compensated", compensated)] {
                    @if let Some(mean) = stats.mean_share {
                        dt class=(class) { "mean " (words.change()) }
                        dd class=(class) { (percent(mean)) " of the " (words.changed()) " images' pixels" }
                    }
                    @if stats.changed_pixels > 0 { dt class=(class) { (words.changed()) " pixels" } dd class=(class) { (stats.changed_pixels) } }
                    @if let Some((name, share)) = stats.biggest {
                        dt class=(class) { "biggest " (words.change()) } dd class=(class) { (name) " (" (percent(share)) ")" }
                    }
                }
                dt { "tolerance" } dd { "a pixel differs when a channel differs by more than " (spec.tolerance) " of 255" }
                dt { "compensated" } dd {
                    "a changed pixel is left out when its color lies within the colors around it in the other image (3x3, "
                    "both ways): antialiasing, sub-pixel shifts and lines 1px thicker; groups under "
                    (MIN_CLUSTER_PIXELS) " pixels left over are dropped"
                }
            }
            @if !spec.links.is_empty() {
                p class="links" { @for link in &spec.links { a href=(link.href) { (link.label) } } }
            }
            p class="links" { a href="?files" { "Browse the uploaded files" } }
            }
        }
    }
}

fn group_tint(counts: &Counts) -> &'static str {
    if counts.failed > 0 {
        "failed"
    } else if counts.changed + counts.resized > 0 {
        "changed"
    } else if counts.removed > 0 {
        "removed"
    } else if counts.added > 0 {
        "added"
    } else {
        "identical"
    }
}

fn group_menu(stats: &Stats<'_>, words: &Words<'_>) -> Markup {
    html! {
        details class="menu" id="groups" {
            summary class="chip" { "Groups: " span id="groups-label" { "all" } }
            div class="menu-panel groups-panel" {
                div class="menu-actions" {
                    button class="chip" data-groups="all" { "All" }
                    button class="chip" data-groups="none" { "None" }
                    button class="chip" data-groups="changed" { @if words.peers() { "With differences" } @else { "With changes" } }
                }
                div class="group-list" {
                    @for (group, counts) in &stats.groups {
                        @let changed = counts.changed + counts.resized;
                        label class=(format!("group-row {}", group_tint(counts))) {
                            input type="checkbox" checked data-group-check=(group) data-changes=(changed + counts.added + counts.removed + counts.failed);
                            span class="group-name" { (group) }
                            span class="counter" { (counts.total) }
                            @if words.peers() {
                                @if changed > 0 { span class="counter changed" title="different" { "~" (changed) } }
                                @if counts.added > 0 { span class="counter added" title=(words.status("added")) { (words.after) ":" (counts.added) } }
                                @if counts.removed > 0 {
                                    span class="counter removed" title=(words.status("removed")) { (words.before) ":" (counts.removed) }
                                }
                            } @else {
                                @if changed > 0 { span class="counter changed" { "~" (changed) } }
                                @if counts.added > 0 { span class="counter added" { "+" (counts.added) } }
                                @if counts.removed > 0 { span class="counter removed" { "-" (counts.removed) } }
                            }
                            @if counts.failed > 0 { span class="counter failed" { "!" (counts.failed) } }
                        }
                    }
                }
            }
        }
    }
}

fn toolbar(spec: &SpecV1, stats: &Stats<'_>, raw: &Stats<'_>, compensated: &Stats<'_>, words: &Words<'_>) -> Markup {
    let counts = &stats.counts;
    let resized = if words.peers() { 0 } else { counts.resized };
    let statuses = [
        ("resized", resized, true),
        ("added", counts.added, true),
        ("removed", counts.removed, true),
        ("failed", counts.failed, true),
        ("identical", counts.identical, false),
    ];
    let mut tags: Vec<&str> = spec
        .items
        .iter()
        .flat_map(|item| item.tags.iter().map(String::as_str))
        .collect();
    tags.sort_unstable();
    tags.dedup();
    let moving = spec.items.iter().filter(|item| !item.motion.is_empty()).count();
    html! {
        div class="cmp-toolbar" {
            div class="segmented" title="the raw difference, or what is left without antialiasing, sub-pixel shifts and 1px thicker lines" {
                button data-view-choice="compensated" { "Compensated" }
                button data-view-choice="raw" { "Raw" }
            }
            div class="segmented" {
                @for (number, (mode, label)) in [("blink", "Blink"), ("side", "Side by side"), ("swipe", "Swipe"), ("highlight", "Highlight")].iter().enumerate() {
                    button data-mode-choice=(mode) title=(format!("key {}", number + 1)) { (label) }
                }
            }
            label class="mode-option" data-for="blink" title=(if words.peers() { "how long each side stays" } else { "how long each version stays" }) {
                "every " output id="blink-label" { "0.7 s" }
                input id="blink-speed" type="range" min="200" max="2000" step="100" value="700";
            }
            label class="mode-option" data-for="swipe"
                title=(format!("where the line between the {} is (also follows the mouse)", if words.peers() { "sides" } else { "versions" })) {
                "split" input id="swipe-split" type="range" min="0" max="100" value="50";
            }
            label class="mode-option" data-for="onion" title=(if words.peers() {
                format!("how much of {} shows over {}", words.after, words.before)
            } else {
                "how much of the new version shows over the old one".to_owned()
            }) {
                "opacity" input id="onion-opacity" type="range" min="0" max="100" value="50";
            }
            div class="filters" {
                @let merged = if words.peers() { counts.resized } else { 0 };
                @let changed = (raw.counts.changed + merged, compensated.counts.changed + merged);
                @if changed.0 + changed.1 > 0 {
                    button class="chip toggle status changed on" data-status-toggle="changed" title=(format!("show or hide {}", words.images("changed"))) {
                        (words.changed()) " " span class="counter view-raw" { (changed.0) } span class="counter view-compensated" { (changed.1) }
                    }
                }
                @if compensated.counts.similar > 0 {
                    button class="chip toggle status similar view-compensated" data-status-toggle="similar"
                        title="show or hide the images whose difference the compensation removes" {
                        "similar " span class="counter" { (compensated.counts.similar) }
                    }
                }
                @for (status, count, on) in statuses {
                    @if count > 0 {
                        button class=(format!("chip toggle status {status}{}", if on { " on" } else { "" })) data-status-toggle=(status)
                            title=(format!("show or hide {}", words.images(status))) {
                            (words.status(status)) " " span class="counter" { (count) }
                        }
                    }
                }
                @if moving > 0 {
                    button class="chip toggle status motion on" data-motion-toggle
                        title="show the images whose animations changed, whatever their pixels" {
                        "motion changed " span class="counter" { (moving) }
                    }
                }
                @for tag in &tags {
                    button class="chip toggle tag on" style=(tag_style(tag)) data-tag-toggle=(tag) title=(format!("show or hide the images tagged {tag}")) { (tag) }
                }
                @if !stats.groups.is_empty() { (group_menu(stats, words)) }
                input id="search" type="search" placeholder="filter by name";
            }
            div class="toolbar-end" {
                (pager())
                details class="menu" {
                    summary class="menu-button" title="image size, images per page, order, more modes, advanced stats" { (PreEscaped(VIEW_ICON)) "View" }
                    div class="menu-panel view-panel" {
                        div class="option" {
                            span { "More modes" }
                            div class="segmented small" {
                                button data-mode-choice="onion" title="key 5" { "Onion skin" }
                                button data-mode-choice="diff" title="key 6" { "Diff only" }
                            }
                        }
                        div class="option" {
                            span { "Image size" }
                            div class="segmented small" { @for size in ["S", "M", "L", "XL"] { button data-size-choice=(size) { (size) } } }
                        }
                        label class="option" {
                            span { "Per page" }
                            select id="page-size" {
                                @for size in ["10", "25", "50"] { option value=(size) { (size) } }
                                option value="0" { "all" }
                            }
                        }
                        label class="option" {
                            span { "Order" }
                            select id="sort" {
                                option value="change" { (words.most_changed()) " first" }
                                option value="name" { "by name" }
                                option value="group" { "by group" }
                            }
                        }
                        label class="option" {
                            span { "Advanced stats" }
                            input id="advanced" type="checkbox";
                        }
                        label class="option" title="outline the changed regions in highlight and diff only" {
                            span { "Region boxes" }
                            input id="boxes" type="checkbox";
                        }
                    }
                }
            }
        }
    }
}

fn pager() -> Markup {
    html! {
        span class="pager" {
            button class="chip" data-page-step="-1" title="previous page" { "<" }
            span class="page-info" {}
            button class="chip" data-page-step="1" title="next page" { ">" }
        }
    }
}

fn item_heading(item: &ItemV1, status: &str, words: &Words<'_>) -> Markup {
    html! {
        h3 {
            span class="item-name" { (item.name) }
            @if let Some(tag) = words.tag(status) { span class=(format!("tag {status}")) { (tag) } }
            @for tag in &item.tags { span class="tag tinted" style=(tag_style(tag)) { (tag) } }
        }
        @if let Some(note) = &item.note { p class="note" { (note) } }
        @if !item.changes.is_empty() {
            ul class="changes" { @for change in &item.changes { li { (change) } } }
        }
        @if !item.motion.is_empty() {
            p class="motion-title" { "Motion" }
            ul class="changes motion" { @for change in &item.motion { li { (change) } } }
            (super::curves::curves(&item.motion_curves))
        }
        @if !item.links.is_empty() {
            p class="item-links" { @for link in &item.links { a href=(link.href) { (link.label) } } }
        }
        @if let Some(error) = &item.error { pre class="error" { (error) } }
    }
}

struct ItemAttributes {
    search: String,
    status: &'static str,
    tags: String,
    group: String,
    share: String,
    raw: (&'static str, String),
    compensated: (&'static str, String),
}

impl ItemAttributes {
    /// The status and share of a changed item, for each view; the others are the same in both.
    fn with_views(mut self, spec: &SpecV1, difference: &Difference) -> Self {
        self.status = difference.status_in(spec.default_view);
        self.share = format!("{}", difference.share_in(spec.default_view));
        self.raw = (difference.status_in(DiffView::Raw), format!("{}", difference.share));
        self.compensated = (
            difference.status_in(DiffView::Compensated),
            format!("{}", difference.compensated.share),
        );
        self
    }
}

// Read by the filter, sort and view controls of comparison.js.
fn item_attributes(item: &ItemV1, status: &'static str, share: f64) -> ItemAttributes {
    let mut tags: Vec<&str> = item.tags.iter().map(String::as_str).collect();
    if item.error.is_some() && status != "failed" {
        tags.push("failed");
    }
    ItemAttributes {
        search: format!("{} {}", item.name, item.group.as_deref().unwrap_or_default()),
        status,
        tags: tags.join(" "),
        group: item.group.clone().unwrap_or_default(),
        share: format!("{share}"),
        raw: (status, format!("{share}")),
        compensated: (status, format!("{share}")),
    }
}

fn card(item: &ItemV1, attributes: &ItemAttributes, class: &str, content: &Markup) -> Markup {
    html! {
        article class=(class) data-name=(attributes.search) data-status=(attributes.status) data-tags=(attributes.tags)
            data-group=(attributes.group) data-share=(attributes.share) data-label=(item.name)
            data-status-raw=(attributes.raw.0) data-share-raw=(attributes.raw.1)
            data-status-compensated=(attributes.compensated.0) data-share-compensated=(attributes.compensated.1)
            data-motion=(if item.motion.is_empty() { "" } else { "changed" }) {
            (content)
        }
    }
}

#[expect(clippy::cast_precision_loss, reason = "image sizes far below 2^52")]
fn changed_card(spec: &SpecV1, item: &ItemV1, difference: &Difference) -> Markup {
    let (before, after) = (item.before.as_deref().map(href), item.after.as_deref().map(href));
    let size = difference.size;
    let image_pixels = (u64::from(size.width) * u64::from(size.height)) as f64;
    let box_style = |area: Area| {
        format!(
            "left:{:.3}%;top:{:.3}%;width:{:.3}%;height:{:.3}%",
            f64::from(area.left) / f64::from(size.width) * 100.0,
            f64::from(area.top) / f64::from(size.height) * 100.0,
            f64::from(area.right - area.left) / f64::from(size.width) * 100.0,
            f64::from(area.bottom - area.top) / f64::from(size.height) * 100.0,
        )
    };
    let area = difference.area;
    let kept = &difference.compensated;
    let attributes = item_attributes(item, "changed", difference.share).with_views(spec, difference);
    card(
        item,
        &attributes,
        "item",
        &html! {
            (item_heading(item, "changed", &Words::of(spec)))
            div class="stats" {
                span class="view-raw" title="share of the image's pixels that differ" { b { (percent(difference.share)) } }
                span class="view-raw" title="number of differing pixels" { (difference.pixels) " px" }
                span class="view-compensated" title="share of the image's pixels that differ after the compensation" {
                    b { (percent(kept.share)) }
                }
                span class="view-compensated" title="differing pixels after the compensation, and before it" {
                    (kept.pixels) " px (raw " (percent(difference.share)) ")"
                }
                span class="advanced" title="largest difference of a single channel" { "max Δ " b { (delta_percent(f64::from(difference.max_delta))) } }
                span class="advanced" title="average largest-channel difference of the differing pixels" { "mean Δ " b { (delta_percent(difference.mean_delta)) } }
                span class="advanced" title="average largest-channel difference over the whole image" { "mean error " b { (delta_percent(difference.mean_error)) } }
                span class="advanced view-raw" title="separate areas of change" { b { (difference.region_count) } @if difference.region_count == 1 { " region" } @else { " regions" } }
                span class="advanced view-compensated" title="separate areas of change after the compensation" { b { (kept.region_count) } @if kept.region_count == 1 { " region" } @else { " regions" } }
                span class="advanced" title="bounding box of all changes" {
                    "area " b { (area.right - area.left) "x" (area.bottom - area.top) } " at " (area.left) "," (area.top)
                    " (" (percent(area.pixels() as f64 / image_pixels)) ")"
                }
                span class="advanced" { (size_text(size)) }
            }
            div class="compare has-stack" {
                figure class="side" { img loading="lazy" alt="" data-src=[&before]; figcaption { (spec.before_label) } }
                figure class="side" { img loading="lazy" alt="" data-src=[&after]; figcaption { (spec.after_label) } }
                div class="stack-box" {
                    div class="stack" data-tolerance=(spec.tolerance) {
                        img class="under" loading="lazy" alt="" data-src=[&before];
                        img class="over" loading="lazy" alt="" data-src=[&after];
                        canvas class="mask" {}
                        @for region in &difference.regions { div class="box view-raw" style=(box_style(*region)) {} }
                        @for region in &kept.regions { div class="box view-compensated" style=(box_style(*region)) {} }
                        div class="handle" {}
                    }
                    div class="stack-caption" data-before=(spec.before_label) data-after=(spec.after_label) {
                        (spec.before_label) " | " (spec.after_label)
                    }
                }
            }
        },
    )
}

fn resized_card(spec: &SpecV1, item: &ItemV1, outcome: &Outcome, words: &Words<'_>) -> Markup {
    let (before, after) = (item.before.as_deref().map(href), item.after.as_deref().map(href));
    let attributes = item_attributes(item, words.resized_status(), 1.0);
    card(
        item,
        &attributes,
        "item wide",
        &html! {
            (item_heading(item, "resized", words))
            @if let Outcome::Resized { before: old, after: new } = outcome {
                @if words.peers() {
                    div class="stats" {
                        span { (words.before) " " b { (size_text(*old)) } }
                        span { (words.after) " " b { (size_text(*new)) } }
                    }
                } @else {
                    div class="stats" { span { b { (size_text(*old)) } " -> " b { (size_text(*new)) } } }
                }
            }
            div class="compare" {
                figure class="side" { img loading="lazy" alt="" data-src=[&before]; figcaption { (spec.before_label) } }
                figure class="side" { img loading="lazy" alt="" data-src=[&after]; figcaption { (spec.after_label) } }
            }
        },
    )
}

fn failed_card(item: &ItemV1, words: &Words<'_>) -> Markup {
    let attributes = item_attributes(item, "failed", 0.0);
    card(item, &attributes, "item", &item_heading(item, "failed", words))
}

fn tile(item: &ItemV1, outcome: &Outcome, words: &Words<'_>) -> Markup {
    let path = item.after.as_deref().or(item.before.as_deref()).map(href);
    let size = match outcome {
        Outcome::Identical(size) | Outcome::Added(size) | Outcome::Removed(size) => Some(*size),
        Outcome::Changed(_) | Outcome::Resized { .. } | Outcome::Failed => None,
    };
    let attributes = item_attributes(item, outcome.status(), 0.0);
    card(
        item,
        &attributes,
        "item tile",
        &html! {
            (item_heading(item, outcome.status(), words))
            @if let Some(size) = size { div class="stats advanced" { (size_text(size)) } }
            img loading="lazy" alt="" data-src=[&path];
        },
    )
}

fn bad(message: String) -> AppError {
    AppError::BadRequest(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BACKGROUND: [u8; 4] = [249, 249, 255, 255];
    const INK: [u8; 4] = [25, 28, 32, 255];

    fn canvas() -> RgbaImage {
        RgbaImage::from_pixel(120, 60, BACKGROUND)
    }

    fn line(image: &mut RgbaImage, y: u32, from: u32, to: u32, color: [u8; 4]) {
        for x in from..to {
            image.put_pixel(x, y, color);
        }
    }

    fn kept(before: &RgbaImage, after: &RgbaImage) -> (u64, u64) {
        difference(before, after, DEFAULT_TOLERANCE)
            .map_or((0, 0), |difference| (difference.pixels, difference.compensated.pixels))
    }

    #[test]
    fn a_line_one_pixel_thicker_is_compensated() {
        let mut before = canvas();
        line(&mut before, 20, 10, 110, INK);
        let mut after = before.clone();
        line(&mut after, 21, 10, 110, INK);
        let (raw, compensated) = kept(&before, &after);
        assert_eq!(raw, 100);
        assert_eq!(compensated, 0);
    }

    #[test]
    fn a_line_30_pixels_shorter_is_kept() {
        let mut before = canvas();
        line(&mut before, 20, 10, 110, INK);
        let mut after = canvas();
        line(&mut after, 20, 10, 80, INK);
        let (raw, compensated) = kept(&before, &after);
        assert_eq!(raw, 30);
        assert!(compensated >= 29, "{compensated}");
    }

    #[test]
    fn a_changed_background_color_is_kept() {
        let before = canvas();
        let after = RgbaImage::from_pixel(120, 60, [229, 229, 240, 255]);
        let (raw, compensated) = kept(&before, &after);
        assert_eq!(raw, 120 * 60);
        assert_eq!(compensated, raw);
    }

    #[test]
    fn lone_pixels_are_noise() {
        let before = canvas();
        let mut after = canvas();
        after.put_pixel(30, 30, INK);
        after.put_pixel(31, 31, INK);
        after.put_pixel(90, 10, INK);
        let (raw, compensated) = kept(&before, &after);
        assert_eq!(raw, 3);
        assert_eq!(compensated, 0);
    }
}
