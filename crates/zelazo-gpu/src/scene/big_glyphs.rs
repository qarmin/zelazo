//! Glyphs too big for the atlas (`BIG_GLYPH`): of each text, the part of its big glyphs inside the window, filled by
//! the rasterizer the CPU renderer fills them with into one picture, which the text draws as a media quad.

use std::sync::Arc;

use rustc_hash::FxHashMap;
use tiny_skia::{FillRule, Mask, Path, Transform};
use zelazo_layout::Rect;
use zelazo_scene::{Command, Rgba8Image};
use zelazo_text::FontFace;
use zelazo_theme::Color;

use super::atlas::{GlyphKey, outline, subpixel_shift};

/// A glyph of a text that stays out of the atlas, with the whole pixel its variant `key` is placed from.
pub(crate) struct BigGlyph {
    pub key: GlyphKey,
    pub face: FontFace,
    pub size: f32,
    pub at: (f32, f32),
    pub color: Color,
}

/// The big glyphs of one text as straight RGBA covering `place` in the window; `source` names its texture.
pub(crate) struct Picture<'a> {
    pub source: &'a str,
    pub image: Arc<Rgba8Image>,
    pub place: Rect,
}

struct Kept {
    hash: u64,
    place: [i32; 4],
    source: String,
    image: Arc<Rgba8Image>,
    used: u64,
}

/// The pictures of the texts drawn in the last frame, so a text that stays is not filled again.
#[derive(Default)]
pub(crate) struct BigGlyphs {
    kept: FxHashMap<String, Kept>,
    frame: u64,
}

impl BigGlyphs {
    pub fn begin_frame(&mut self) {
        let last = self.frame;
        self.kept.retain(|_, kept| kept.used == last);
        self.frame += 1;
    }

    /// The picture of the big glyphs of the text `command`, cut to `visible`; `None` when they show nothing there.
    pub fn picture(&mut self, command: &Command, glyphs: &[BigGlyph], visible: Rect) -> Option<Picture<'_>> {
        let outlines: Vec<(Path, (f32, f32), Color)> = glyphs
            .iter()
            .filter_map(|glyph| {
                let path = outline(&glyph.face, glyph.key.glyph, glyph.size, glyph.key.raster)?;
                let (shift_x, shift_y) = subpixel_shift(glyph.key);
                Some((path, (glyph.at.0 + shift_x, glyph.at.1 + shift_y), glyph.color))
            })
            .collect();
        let inked = outlines
            .iter()
            .map(|(path, (x, y), _)| {
                let bounds = path.bounds();
                Rect::new(bounds.x() + x, bounds.y() + y, bounds.width(), bounds.height())
            })
            .reduce(|a, b| {
                let (left, top) = (a.x.min(b.x), a.y.min(b.y));
                Rect::new(
                    left,
                    top,
                    a.right().max(b.right()) - left,
                    a.bottom().max(b.bottom()) - top,
                )
            })?;
        let shown = inked.intersect(visible)?;
        let (left, top) = (shown.x.floor(), shown.y.floor());
        let place = Rect::new(left, top, shown.right().ceil() - left, shown.bottom().ceil() - top);
        let place_bits = [place.x, place.y, place.width, place.height].map(|value| value as i32);
        let raster = glyphs.first()?.key.raster;
        let name = format!("zelazo-big-glyphs:{}:{:?}", command.key, command.part);
        let frame = self.frame;
        let kept = self.kept.entry(name).or_insert_with_key(|name| Kept {
            hash: !command.hash,
            place: [0; 4],
            source: name.clone(),
            image: Arc::new(Rgba8Image {
                width: 0,
                height: 0,
                data: Vec::new(),
            }),
            used: frame,
        });
        kept.used = frame;
        if (kept.hash, kept.place) != (command.hash, place_bits) {
            let (width, height) = (place_bits[2].max(1) as u32, place_bits[3].max(1) as u32);
            let mut mask = Mask::new(width, height)?;
            let mut paint = vec![[0.0_f32; 4]; (width * height) as usize];
            for (path, (x, y), color) in &outlines {
                mask.clear();
                let shift = Transform::from_translate(x - place.x, y - place.y);
                mask.fill_path(path, FillRule::Winding, true, shift);
                let mut coverage = mask.data().to_vec();
                raster.coverage.apply_all(&mut coverage);
                let channels = [color.r, color.g, color.b].map(|channel| f32::from(channel) / 255.0);
                let alpha = f32::from(color.a) / 255.0;
                for (pixel, covered) in paint.iter_mut().zip(coverage) {
                    let over = alpha * f32::from(covered) / 255.0;
                    for (out, channel) in pixel.iter_mut().zip(channels) {
                        *out = channel * over + *out * (1.0 - over);
                    }
                    pixel[3] = over + pixel[3] * (1.0 - over);
                }
            }
            let data = paint
                .iter()
                .flat_map(|&[r, g, b, a]| {
                    let straight = |channel: f32| if a > 0.0 { channel / a } else { 0.0 };
                    [straight(r), straight(g), straight(b), a]
                        .map(|value| (value * 255.0).round().clamp(0.0, 255.0) as u8)
                })
                .collect();
            kept.image = Arc::new(Rgba8Image { width, height, data });
            (kept.hash, kept.place) = (command.hash, place_bits);
        }
        Some(Picture {
            source: &kept.source,
            image: Arc::clone(&kept.image),
            place,
        })
    }
}
