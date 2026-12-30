//! Text on the CPU: each glyph outline filled at its place. A text whose coverage is not linear (`Fuller`, `Lifted`)
//! cannot be a plain fill, because the curve applies to the coverage before blending: its glyphs are drawn from small
//! premultiplied pictures made from the outline's coverage, one per outline, fraction of a pixel and color.

use std::{
    hash::{Hash, Hasher},
    sync::Arc,
};

use rustc_hash::{FxHashMap, FxHasher};
use vello_cpu::{Pixmap, peniko::Fill};
use zelazo_ir::{TextDecoration, TextPlacement};
use zelazo_layout::Rect;
use zelazo_scene::{SpanPaint, glyph_color};
use zelazo_text::{FontFace, ShapedText, glyph_origin};
use zelazo_theme::{Color as ThemeColor, TextCoverage, TextRaster, Typography};

use crate::{
    boxes::fill,
    coverage::{CoverageRaster, RasterPath},
    outlines::Shape,
    paths::srgb,
    pictures::{glyph_image, picture_origin},
    pixel::{new_pixmap, pixmap_from_bytes, premultiply_channel},
    renderer::{CpuRenderer, Pass, Surface},
    text_bars::text_bars,
    text_runs::{Placed, too_big},
};

/// Passes an unused picture survives, and the bytes above which all are dropped.
const KEEP_PASSES: u64 = 64;
const MAX_BYTES: usize = 32 << 20;
/// Pixels of margin around an outline's box so anti-aliasing is never cut.
const MARGIN: i32 = 1;
/// Largest side of a glyph picture; a bigger glyph is drawn as a plain fill.
const MAX_SIDE: i32 = 512;

type SpriteKey = (u64, u32, u32, u32, u32, u32, TextRaster, [u8; 4]);

struct Sprite {
    pixmap: Arc<Pixmap>,
    left: i32,
    top: i32,
    used: u64,
}

#[derive(Default)]
pub(crate) struct Sprites {
    kept: FxHashMap<SpriteKey, Option<Sprite>>,
    bytes: usize,
    pass: u64,
    raster: CoverageRaster,
}

impl Sprites {
    pub(crate) fn next_pass(&mut self) {
        self.pass += 1;
        if self.pass.is_multiple_of(KEEP_PASSES) {
            let oldest = self.pass - KEEP_PASSES;
            self.kept
                .retain(|_, sprite| sprite.as_ref().is_none_or(|sprite| sprite.used >= oldest));
            self.bytes = self.kept.values().flatten().map(|sprite| bytes(&sprite.pixmap)).sum();
        }
    }

    fn get(&mut self, key: SpriteKey, path: &RasterPath, fraction: (f32, f32)) -> Option<(Arc<Pixmap>, i32, i32)> {
        self.kept_or(key, |sprites| sprites.make(path, fraction, key.6.coverage, key.7))
    }

    /// The picture a font has of a glyph, placed from whole pixels, the parts of it in the text's color in `color`.
    fn picture(
        &mut self,
        face: &FontFace,
        (glyph, size): (u32, f32),
        color: [u8; 4],
    ) -> Option<(Arc<Pixmap>, i32, i32)> {
        let key = (
            face.id,
            face.index,
            glyph,
            size.to_bits(),
            0,
            0,
            TextRaster::PLAIN,
            color,
        );
        self.kept_or(key, |sprites| {
            let [r, g, b, alpha] = color;
            let mut image = glyph_image(face, glyph, size, [r, g, b])?;
            if alpha < u8::MAX {
                for channel in &mut image.pixels {
                    *channel = premultiply_channel(*channel, alpha);
                }
            }
            Some(Sprite {
                pixmap: Arc::new(pixmap_from_bytes(image.width, image.height, &image.pixels)?),
                left: image.left,
                top: image.top,
                used: sprites.pass,
            })
        })
    }

    fn kept_or(
        &mut self,
        key: SpriteKey,
        make: impl FnOnce(&mut Self) -> Option<Sprite>,
    ) -> Option<(Arc<Pixmap>, i32, i32)> {
        let pass = self.pass;
        if !self.kept.contains_key(&key) {
            if self.bytes > MAX_BYTES {
                self.kept.clear();
                self.bytes = 0;
            }
            let made = make(self);
            self.bytes += made.as_ref().map_or(0, |sprite| bytes(&sprite.pixmap));
            self.kept.insert(key, made);
        }
        let sprite = self.kept.get_mut(&key)?.as_mut()?;
        sprite.used = pass;
        Some((Arc::clone(&sprite.pixmap), sprite.left, sprite.top))
    }

    fn make(&mut self, path: &RasterPath, (fx, fy): (f32, f32), curve: TextCoverage, color: [u8; 4]) -> Option<Sprite> {
        let [l, t, r, b] = path.bounds();
        let (left, top) = ((l + fx).floor() as i32 - MARGIN, (t + fy).floor() as i32 - MARGIN);
        let (right, bottom) = ((r + fx).ceil() as i32 + MARGIN, (b + fy).ceil() as i32 + MARGIN);
        let (width, height) = (right - left, bottom - top);
        if width <= 0 || height <= 0 || width > MAX_SIDE || height > MAX_SIDE {
            return None;
        }
        let mut alpha = self.raster.render(
            (width as u32, height as u32),
            &[(path, (fx - left as f32, fy - top as f32))],
        )?;
        curve.apply_all(&mut alpha);
        let mut pixmap = new_pixmap(width as u32, height as u32)?;
        for (pixel, coverage) in pixmap
            .data_as_u8_slice_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(&alpha)
        {
            let level = premultiply_channel(*coverage, color[3]);
            *pixel = [
                premultiply_channel(color[0], level),
                premultiply_channel(color[1], level),
                premultiply_channel(color[2], level),
                level,
            ];
        }
        pixmap.recompute_may_have_transparency();
        Some(Sprite {
            pixmap: Arc::new(pixmap),
            left,
            top,
            used: self.pass,
        })
    }
}

fn bytes(pixmap: &Pixmap) -> usize {
    pixmap.data_as_u8_slice().len()
}

impl CpuRenderer {
    /// Draws a text of glyph pictures as one composed picture (`text_runs.rs`); false when it has to go glyph by glyph.
    fn draw_text_picture(
        &mut self,
        surface: &mut Surface<'_>,
        (rect, shaped): (Rect, &ShapedText),
        raster: TextRaster,
        (color, spans): (ThemeColor, &[SpanPaint]),
        pass: &mut Pass<'_>,
    ) -> bool {
        let (ink_width, ink_height) = self.text.with(|engine| engine.ink_size(shaped));
        if too_big(ink_width, ink_height) {
            return false;
        }
        let (whole_x, whole_y) = (rect.x.floor(), rect.y.floor());
        let key = run_key(shaped, (rect.x - whole_x, rect.y - whole_y), raster, (color, spans));
        let drawn = if let Some(known) = self.runs.get(key) {
            known.map(|run| (Arc::clone(&run.pixmap), run.left, run.top, run.glyphs))
        } else {
            let glyphs = self.placed_glyphs(shaped, (rect, (whole_x, whole_y)), raster, (color, spans), pass);
            self.runs
                .insert(key, glyphs)
                .map(|run| (Arc::clone(&run.pixmap), run.left, run.top, run.glyphs))
        };
        let Some((pixmap, left, top, glyphs)) = drawn else {
            return false;
        };
        pass.stats.glyphs += glyphs;
        surface
            .canvas
            .draw_glyph_pixels(&pixmap, (whole_x as i32 + left, whole_y as i32 + top));
        true
    }

    /// The glyph pictures of a text at their offsets from `whole`; `None` when one has no picture (too big).
    fn placed_glyphs(
        &mut self,
        shaped: &ShapedText,
        (rect, whole): (Rect, (f32, f32)),
        raster: TextRaster,
        (color, spans): (ThemeColor, &[SpanPaint]),
        pass: &mut Pass<'_>,
    ) -> Option<Vec<Placed>> {
        let mut placed = Vec::new();
        for run in &shaped.runs {
            for glyph in &run.glyphs {
                let color = glyph_color(color, spans, glyph.text);
                let Some(shape) =
                    self.outlines
                        .get(&run.face, (glyph.id, run.font_size, raster.hinting), &mut pass.found)
                else {
                    continue;
                };
                let (x, y) = glyph_origin(rect.x + glyph.x, rect.y + glyph.y, raster.position);
                let Shape::Outline(outline) = shape else {
                    let color = [color.r, color.g, color.b, color.a];
                    if let Some((pixmap, left, top)) = self.sprites.picture(&run.face, (glyph.id, run.font_size), color)
                    {
                        placed.push(Placed {
                            pixmap,
                            left: (picture_origin(x) - whole.0) as i32 + left,
                            top: (picture_origin(y) - whole.1) as i32 + top,
                        });
                    }
                    continue;
                };
                let (whole_x, whole_y) = (x.floor(), y.floor());
                let key = (
                    run.face.id,
                    run.face.index,
                    glyph.id,
                    run.font_size.to_bits(),
                    (x - whole_x).to_bits(),
                    (y - whole_y).to_bits(),
                    raster,
                    [color.r, color.g, color.b, color.a],
                );
                let (pixmap, left, top) = self.sprites.get(key, &outline, (x - whole_x, y - whole_y))?;
                placed.push(Placed {
                    pixmap,
                    left: (whole_x - whole.0) as i32 + left,
                    top: (whole_y - whole.1) as i32 + top,
                });
            }
        }
        Some(placed)
    }

    pub(crate) fn draw_text(
        &mut self,
        surface: &mut Surface<'_>,
        (rect, wrap, placement, decoration): (Rect, Option<f32>, TextPlacement, TextDecoration),
        (text, typography, raster): (&str, &Typography, TextRaster),
        (color, spans): (ThemeColor, &[SpanPaint]),
        pass: &mut Pass<'_>,
    ) {
        let shaped = self
            .text
            .with(|engine| engine.shape_placed(text, typography, (rect.width, rect.height, wrap), placement));
        let bars = text_bars(&shaped, (rect.x, rect.y), decoration, (color, spans));
        let decorate = |surface: &mut Surface<'_>, under: bool| {
            for bar in bars.iter().filter(|bar| bar.under == under) {
                fill(surface, bar.rect, bar.radii, bar.color);
            }
        };
        decorate(surface, true);
        if !raster.coverage.is_linear()
            && self.draw_text_picture(surface, (rect, &shaped), raster, (color, spans), pass)
        {
            decorate(surface, false);
            return;
        }
        let (clip, size) = (surface.canvas.clip().rect(), surface.size());
        let page = Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32);
        let Some(shown) = clip.map_or(Some(page), |clip| clip.intersect(page)) else {
            return;
        };
        let window = [
            shown.x - rect.x,
            shown.y - rect.y,
            shown.right() - rect.x,
            shown.bottom() - rect.y,
        ];
        let runs = self.text.with(|engine| engine.glyphs_within(&shaped, window));
        for (run, glyphs) in runs {
            for glyph in glyphs {
                let color = glyph_color(color, spans, glyph.text);
                let Some(shape) =
                    self.outlines
                        .get(&run.face, (glyph.id, run.font_size, raster.hinting), &mut pass.found)
                else {
                    continue;
                };
                let (x, y) = glyph_origin(rect.x + glyph.x, rect.y + glyph.y, raster.position);
                let Shape::Outline(outline) = shape else {
                    let color = [color.r, color.g, color.b, color.a];
                    if let Some((pixmap, left, top)) = self.sprites.picture(&run.face, (glyph.id, run.font_size), color)
                    {
                        let at = (picture_origin(x) as i32 + left, picture_origin(y) as i32 + top);
                        let (width, height) = (f32::from(pixmap.width()), f32::from(pixmap.height()));
                        if shows(Rect::new(at.0 as f32, at.1 as f32, width, height), clip, size) {
                            pass.stats.glyphs += 1;
                            surface.canvas.draw_glyph_pixels(&pixmap, at);
                        }
                    }
                    continue;
                };
                let [left, top, right, bottom] = outline.bounds();
                let inked = Rect::new(left + x, top + y, right - left, bottom - top);
                if !shows(inked, clip, size) {
                    continue;
                }
                pass.stats.glyphs += 1;
                if raster.coverage.is_linear() {
                    surface
                        .canvas
                        .fill_path_at(&outline.path, (x, y), srgb(color), Fill::NonZero);
                    continue;
                }
                let (whole_x, whole_y) = (x.floor(), y.floor());
                let key = (
                    run.face.id,
                    run.face.index,
                    glyph.id,
                    run.font_size.to_bits(),
                    (x - whole_x).to_bits(),
                    (y - whole_y).to_bits(),
                    raster,
                    [color.r, color.g, color.b, color.a],
                );
                match self.sprites.get(key, &outline, (x - whole_x, y - whole_y)) {
                    Some((pixmap, at_x, at_y)) => surface
                        .canvas
                        .draw_glyph_pixels(&pixmap, (whole_x as i32 + at_x, whole_y as i32 + at_y)),
                    None => surface
                        .canvas
                        .fill_path_at(&outline.path, (x, y), srgb(color), Fill::NonZero),
                }
            }
        }
        decorate(surface, false);
    }
}

/// What a composed text picture shows: the glyphs with their places, the fraction of a pixel the text starts at,
/// how glyphs are rasterised and their colors.
fn run_key(
    shaped: &ShapedText,
    fraction: (f32, f32),
    raster: TextRaster,
    (color, spans): (ThemeColor, &[SpanPaint]),
) -> u64 {
    let mut hasher = FxHasher::default();
    (fraction.0.to_bits(), fraction.1.to_bits(), raster).hash(&mut hasher);
    [color.r, color.g, color.b, color.a].hash(&mut hasher);
    for span in spans.iter().filter(|span| span.color.is_some()) {
        let channels = span.color.map(|color| [color.r, color.g, color.b, color.a]);
        (span.start, span.end, channels).hash(&mut hasher);
    }
    for run in &shaped.runs {
        (run.face.id, run.face.index, run.font_size.to_bits(), run.glyphs.len()).hash(&mut hasher);
        for glyph in &run.glyphs {
            (glyph.id, glyph.x.to_bits(), glyph.y.to_bits(), glyph.text).hash(&mut hasher);
        }
    }
    hasher.finish()
}

/// Whether ink within `inked` can reach a pixel of the surface inside `clip`: anti-aliasing reaches at most the pixel
/// an edge is in, so a pixel of room on each side.
pub(crate) fn shows(inked: Rect, clip: Option<Rect>, (width, height): (u32, u32)) -> bool {
    let room = Rect::new(inked.x - 1.0, inked.y - 1.0, inked.width + 2.0, inked.height + 2.0);
    let surface = Rect::new(0.0, 0.0, width as f32, height as f32);
    let meets = |other: Rect| {
        room.x < other.right() && other.x < room.right() && room.y < other.bottom() && other.y < room.bottom()
    };
    meets(surface) && clip.is_none_or(meets)
}
