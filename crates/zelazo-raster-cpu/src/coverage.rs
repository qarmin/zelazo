use std::hash::Hash;

use rustc_hash::{FxHashMap, FxHashSet};
use tiny_skia::{Color, FillRule, Mask, Path, Pixmap, Transform};
use zelazo_theme::{TextCoverage, TextRaster};

mod memo;

use memo::Memo;

/// Passes an unused coverage survives, and how often the old ones are swept.
const KEEP_PASSES: u64 = 64;
/// Above this many cached bytes everything is dropped.
const MAX_BYTES: usize = 32 << 20;
const SKIP_RUN: usize = 16;
const FACTOR: f32 = 1.0 / 255.0;

/// The glyph outline, its size, the fraction of a pixel it is drawn at, how its outline is hinted and its coverage curved and, only
/// when it crosses the surface's edge (where tiny-skia cuts it), the whole pixels; elsewhere whole pixels only move the
/// coverage.
pub(crate) type GlyphKey = (u64, u32, u32, u32, u32, u32, TextRaster, Option<(i32, i32)>);

/// The exact bits of a rounded rectangle's `x`, `y`, `width`, `height` and the radii of its four corners.
pub(crate) type ShapeKey = [u32; 8];

/// A [`ShapeKey`] and the width of the ring drawn along the shape's edge.
pub(crate) type RingKey = [u32; 9];

/// Anti-aliased coverage of paths, as tiny-skia's scan converter computes it for `fill_path`, kept between frames
/// and blended with the same float steps as its high precision pipeline, so pixels come out bit for bit the same.
pub(crate) struct CoverageCache<K> {
    scratch: Option<Mask>,
    local: Option<Mask>,
    memo: Memo,
    cache: FxHashMap<K, Coverage>,
    /// Keys drawn once without the cache since the last sweep: the next time one comes, it is kept.
    once: FxHashSet<K>,
    bytes: usize,
    pass: u64,
    /// How the paths are filled; a ring (an outline and the outline inside it) is filled even-odd.
    rule: FillRule,
}

impl<K> Default for CoverageCache<K> {
    fn default() -> Self {
        Self {
            scratch: None,
            local: None,
            memo: Memo::default(),
            cache: FxHashMap::default(),
            once: FxHashSet::default(),
            bytes: 0,
            pass: 0,
            rule: FillRule::Winding,
        }
    }
}

impl<K> CoverageCache<K> {
    pub(crate) fn even_odd() -> Self {
        Self {
            rule: FillRule::EvenOdd,
            ..Self::default()
        }
    }
}

struct Coverage {
    left: i32,
    top: i32,
    width: u32,
    alpha: Box<[u8]>,
    used: u64,
}

impl<K: Hash + Eq + Copy> CoverageCache<K> {
    pub(crate) fn next_pass(&mut self) {
        self.pass += 1;
        if self.pass.is_multiple_of(KEEP_PASSES) {
            let oldest = self.pass - KEEP_PASSES;
            let mut bytes = 0;
            self.cache.retain(|_, coverage| {
                let keep = coverage.used >= oldest;
                bytes += if keep { coverage.alpha.len() } else { 0 };
                keep
            });
            self.bytes = bytes;
            self.once.clear();
        }
    }

    /// Whether a coverage under `key` is kept or worth keeping now: `false` the first time a key comes, when
    /// measuring a coverage that may never be asked for again costs more than drawing the path.
    pub(crate) fn comes_again(&mut self, key: K) -> bool {
        self.cache.contains_key(&key) || !self.once.insert(key)
    }

    /// Draws `path` moved to `(x, y)` in `color` like `fill_path` with anti-aliasing under `mask` would.
    pub(crate) fn fill(
        &mut self,
        pixmap: &mut Pixmap,
        key: K,
        path: &Path,
        (x, y): (f32, f32),
        (color, curve): (Color, TextCoverage),
        mask: Option<&Mask>,
    ) {
        self.fill_within(pixmap, (key, path), (x, y), (color, curve), mask, None);
    }

    /// [`CoverageCache::fill`] under a mask that is zero outside `within` (left, top, right, bottom): only the
    /// pixels there are looked at.
    pub(crate) fn fill_within(
        &mut self,
        pixmap: &mut Pixmap,
        (key, path): (K, &Path),
        (x, y): (f32, f32),
        (color, curve): (Color, TextCoverage),
        mask: Option<&Mask>,
        within: Option<[i32; 4]>,
    ) {
        let pass = self.pass;
        // A coverage is cut to the surface it was measured on.
        if self
            .scratch
            .as_ref()
            .is_some_and(|scratch| (scratch.width(), scratch.height()) != (pixmap.width(), pixmap.height()))
        {
            self.cache.clear();
            self.bytes = 0;
        }
        if !self.cache.contains_key(&key) {
            let Some(mut coverage) = self.measure(pixmap.width(), pixmap.height(), path, (x, y)) else {
                return;
            };
            curve.apply_all(&mut coverage.alpha);
            if self.bytes > MAX_BYTES {
                self.cache.clear();
                self.bytes = 0;
            }
            self.bytes += coverage.alpha.len();
            self.cache.insert(key, coverage);
        }
        if let Some(coverage) = self.cache.get_mut(&key) {
            coverage.used = pass;
            blend(pixmap, coverage, (0, 0), (color, mask, within), &mut self.memo);
        }
    }

    /// Draws `path` at the fraction of `(x, y)` and moves the coverage by its whole pixels, so `key` names only the
    /// fraction; the coverage is measured away from any edge, never cut by the surface.
    pub(crate) fn fill_moved(
        &mut self,
        pixmap: &mut Pixmap,
        key: K,
        path: &Path,
        (x, y): (f32, f32),
        (color, curve): (Color, TextCoverage),
        mask: Option<&Mask>,
    ) {
        let pass = self.pass;
        let (whole_x, whole_y) = (x.floor(), y.floor());
        if !self.cache.contains_key(&key) {
            let Some(mut coverage) = self.measure_alone(path, (x - whole_x, y - whole_y)) else {
                return;
            };
            curve.apply_all(&mut coverage.alpha);
            if self.bytes > MAX_BYTES {
                self.cache.clear();
                self.bytes = 0;
            }
            self.bytes += coverage.alpha.len();
            self.cache.insert(key, coverage);
        }
        if let Some(coverage) = self.cache.get_mut(&key) {
            coverage.used = pass;
            blend(
                pixmap,
                coverage,
                (whole_x as i32, whole_y as i32),
                (color, mask, None),
                &mut self.memo,
            );
        }
    }

    fn measure_alone(&mut self, path: &Path, (x, y): (f32, f32)) -> Option<Coverage> {
        const MARGIN: f32 = 2.0;
        let bounds = path.bounds();
        let (shift_x, shift_y) = (MARGIN - bounds.left().floor(), MARGIN - bounds.top().floor());
        let width = (bounds.width().ceil() + 2.0 * MARGIN + 1.0) as u32;
        let height = (bounds.height().ceil() + 2.0 * MARGIN + 1.0) as u32;
        if self
            .local
            .as_ref()
            .is_none_or(|local| local.width() < width || local.height() < height)
        {
            let (old_width, old_height) = self
                .local
                .as_ref()
                .map_or((0, 0), |local| (local.width(), local.height()));
            self.local = Mask::new(width.max(old_width), height.max(old_height));
        }
        let local = self.local.as_mut()?;
        let stride = local.width() as usize;
        local.fill_path(
            path,
            self.rule,
            true,
            Transform::from_translate(x + shift_x, y + shift_y),
        );
        let mut alpha = Vec::with_capacity(width as usize * height as usize);
        let data = local.data_mut();
        for line in 0..height as usize {
            let pixels = data.get_mut(line * stride..line * stride + width as usize)?;
            alpha.extend_from_slice(pixels);
            pixels.fill(0);
        }
        Some(Coverage {
            left: -(shift_x as i32),
            top: -(shift_y as i32),
            width,
            alpha: alpha.into_boxed_slice(),
            used: 0,
        })
    }

    fn measure(&mut self, width: u32, height: u32, path: &Path, (x, y): (f32, f32)) -> Option<Coverage> {
        if self
            .scratch
            .as_ref()
            .is_none_or(|scratch| scratch.width() != width || scratch.height() != height)
        {
            self.scratch = Mask::new(width, height);
        }
        let rule = self.rule;
        let scratch = self.scratch.as_mut()?;
        scratch.fill_path(path, rule, true, Transform::from_translate(x, y));
        let bounds = path.bounds();
        let span = |start: f32, size: f32, limit: u32| {
            let first = ((start.floor() - 1.0).max(0.0) as u32).min(limit);
            let end = ((start + size).ceil() + 1.0).clamp(0.0, limit as f32) as u32;
            (first, end.max(first))
        };
        let (left, right) = span(bounds.x() + x, bounds.width(), width);
        let (top, bottom) = span(bounds.y() + y, bounds.height(), height);
        let row = (right - left) as usize;
        let mut alpha = Vec::with_capacity(row * (bottom - top) as usize);
        let data = scratch.data_mut();
        for line in top..bottom {
            let start = line as usize * width as usize + left as usize;
            if let Some(pixels) = data.get_mut(start..start + row) {
                alpha.extend_from_slice(pixels);
                pixels.fill(0);
            }
        }
        Some(Coverage {
            left: left as i32,
            top: top as i32,
            width: right - left,
            alpha: alpha.into_boxed_slice(),
            used: 0,
        })
    }
}

/// Blends `alpha`, rows `width` wide whose first pixel is at `(left, top)`, in `color` under `mask` as
/// [`CoverageCache::fill`] blends a cached coverage.
pub(crate) fn blend_alpha(
    pixmap: &mut Pixmap,
    (left, top, width): (i32, i32, u32),
    alpha: Box<[u8]>,
    color: Color,
    mask: Option<&Mask>,
) {
    let coverage = Coverage {
        left,
        top,
        width,
        alpha,
        used: 0,
    };
    blend(pixmap, &coverage, (0, 0), (color, mask, None), &mut Memo::default());
}

/// The pixel math of tiny-skia's high precision pipeline for a solid anti-aliased fill: an opaque color without a
/// mask is a `Source` blend (lerp by coverage, memset where fully covered), anything else is `SourceOver` with the
/// mask and then the coverage scaling the color.
fn blend(
    pixmap: &mut Pixmap,
    coverage: &Coverage,
    (origin_x, origin_y): (i32, i32),
    (color, mask, within): (Color, Option<&Mask>, Option<[i32; 4]>),
    memo: &mut Memo,
) {
    let premultiplied = color.premultiply();
    let source = [
        premultiplied.red(),
        premultiplied.green(),
        premultiplied.blue(),
        premultiplied.alpha(),
    ];
    let solid = premultiplied.to_color_u8();
    let solid = [solid.red(), solid.green(), solid.blue(), solid.alpha()];
    let replace = color.is_opaque() && mask.is_none();
    memo.paint(source.map(f32::to_bits));
    let (width, height) = (pixmap.width() as i32, pixmap.height() as i32);
    let mask = mask.map(Mask::data);
    let data = pixmap.data_mut();
    let full = coverage.width as usize;
    if full == 0 {
        return;
    }
    let left = coverage.left + origin_x;
    let [within_left, within_top, within_right, within_bottom] = within.unwrap_or([0, 0, width, height]);
    let (first, end) = (
        (within_left.max(0) - left).max(0),
        (within_right.min(width) - left).min(coverage.width as i32),
    );
    if first >= end {
        return;
    }
    let (first, row) = (first as usize, (end as usize) - first as usize);
    let rows = within_top.max(0)..within_bottom.min(height);
    let start = coverage.top + origin_y;
    let skipped = (rows.start - start).max(0) as usize;
    for (line, alphas) in coverage.alpha.chunks_exact(full).enumerate().skip(skipped) {
        let top = start + line as i32;
        if top >= rows.end {
            break;
        }
        if !rows.contains(&top) {
            continue;
        }
        let Some(alphas) = alphas.get(first..first + row) else {
            continue;
        };
        let offset = top as usize * width as usize + (left + first as i32) as usize;
        let Some(pixels) = data.get_mut(offset * 4..(offset + row) * 4) else {
            continue;
        };
        let pixels = pixels.as_chunks_mut::<4>().0;
        match mask {
            Some(mask) => {
                if let Some(masks) = mask.get(offset..offset + row) {
                    blend_masked(pixels, alphas, masks, source);
                }
            }
            None => blend_unmasked(pixels, alphas, (source, solid, replace), memo),
        }
    }
}

/// A row of `blend` under a mask, always `SourceOver`.
fn blend_masked(pixels: &mut [[u8; 4]], alphas: &[u8], masks: &[u8], source: [f32; 4]) {
    let runs = pixels
        .chunks_mut(SKIP_RUN)
        .zip(alphas.chunks(SKIP_RUN))
        .zip(masks.chunks(SKIP_RUN));
    for ((pixels, alphas), masks) in runs {
        if is_clear(alphas) || is_clear(masks) {
            continue;
        }
        for ((pixel, &alpha), &value) in pixels.iter_mut().zip(alphas).zip(masks) {
            if alpha == 0 || value == 0 {
                continue;
            }
            let scale = f32::from(value) / 255.0;
            mix(pixel, source.map(|channel| channel * scale), alpha, false);
        }
    }
}

/// A row of `blend` without a mask, in runs of fixed size the optimizer sees through.
fn blend_unmasked(
    pixels: &mut [[u8; 4]],
    alphas: &[u8],
    (source, solid, replace): ([f32; 4], [u8; 4], bool),
    memo: &mut Memo,
) {
    let mut pixel_at = |pixel: &mut [u8; 4], alpha: u8| match alpha {
        0 => {}
        255 if replace => *pixel = solid,
        _ => memo.blend(pixel, alpha, |pixel| mix(pixel, source, alpha, replace)),
    };
    let (pixel_runs, pixels_left) = pixels.as_chunks_mut::<SKIP_RUN>();
    let (alpha_runs, alphas_left) = alphas.as_chunks::<SKIP_RUN>();
    for (pixels, alphas) in pixel_runs.iter_mut().zip(alpha_runs) {
        match u128::from_ne_bytes(*alphas) {
            0 => {}
            u128::MAX if replace => *pixels = [solid; SKIP_RUN],
            _ => {
                for (pixel, &alpha) in pixels.iter_mut().zip(alphas) {
                    pixel_at(pixel, alpha);
                }
            }
        }
    }
    for (pixel, &alpha) in pixels_left.iter_mut().zip(alphas_left) {
        pixel_at(pixel, alpha);
    }
}

fn mix(pixel: &mut [u8; 4], mut src: [f32; 4], alpha: u8, replace: bool) {
    let scale = f32::from(alpha) * FACTOR;
    if replace {
        for (channel, src) in pixel.iter_mut().zip(src) {
            let dst = f32::from(*channel) * FACTOR;
            *channel = store((src - dst) * scale + dst);
        }
    } else {
        if alpha != 255 {
            for channel in &mut src {
                *channel *= scale;
            }
        }
        let keep = 1.0 - src[3];
        for (channel, src) in pixel.iter_mut().zip(src) {
            *channel = store(f32::from(*channel) * FACTOR * keep + src);
        }
    }
}

/// Exponent of the lowest set bit of `value`, `i32::MAX` for zero.
pub(crate) fn lowest_bit(value: f32) -> i32 {
    if value == 0.0 {
        return i32::MAX;
    }
    let bits = value.to_bits();
    let exponent = ((bits >> 23) & 0xff) as i32;
    let mantissa = (bits & 0x7f_ffff) | if exponent == 0 { 0 } else { 0x80_0000 };
    exponent.max(1) - 150 + mantissa.trailing_zeros() as i32
}

/// Whether `fill_moved` gives the pixels of `fill` for a path whose coordinates are multiples of `2^grain`: tiny-skia
/// adds the translation to every point in f32, and only when each sum is exact, at the full position and at the
/// fraction, do both differ by whole pixels alone (glyphs crossing a power of two, like x 1019.99994 + 5, round).
pub(crate) fn moves_exactly(grain: i32, bounds: tiny_skia::Rect, (x, y): (f32, f32)) -> bool {
    const LOCAL_REACH: f32 = 8.0;
    let axis = |position: f32, start: f32, end: f32, size: f32| {
        let grain = grain.min(lowest_bit(position - position.floor()));
        let reach = (start + position)
            .abs()
            .max((end + position).abs())
            .max(position.abs())
            .max(size + LOCAL_REACH)
            .max(start.abs() + LOCAL_REACH);
        let limit = grain.saturating_add(24);
        (-126..=127).contains(&limit) && reach < 2f32.powi(limit)
    };
    axis(x, bounds.left(), bounds.right(), bounds.width()) && axis(y, bounds.top(), bounds.bottom(), bounds.height())
}

fn is_clear(bytes: &[u8]) -> bool {
    let (runs, rest) = bytes.as_chunks::<SKIP_RUN>();
    runs.iter().all(|run| u128::from_ne_bytes(*run) == 0) && rest.iter().all(|&byte| byte == 0)
}

pub(crate) fn store(value: f32) -> u8 {
    round_ties_even(value.clamp(0.0, 1.0) * 255.0) as u8
}

/// `f32::round_ties_even` for `0..=255`: adding 2^23 leaves no fraction bits, so the sum rounds to the nearest even
/// integer; baseline `x86_64` has no rounding instruction and calls `rintf` instead.
fn round_ties_even(value: f32) -> f32 {
    const SHIFT: f32 = 8_388_608.0;
    value + SHIFT - SHIFT
}

#[cfg(test)]
#[path = "coverage_tests.rs"]
mod tests;
