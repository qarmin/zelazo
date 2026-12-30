//! Glyphs too big for the atlas (`BIG_GLYPH`): of each text, the part of its big glyphs inside the window, filled by
//! the rasterizer the CPU renderer fills them with into one picture, which the text draws as a media quad.

use std::sync::Arc;

use rustc_hash::FxHashMap;
use zelazo_layout::Rect;
use zelazo_raster_cpu::{GlyphImage, RasterPath, picture_origin};
use zelazo_scene::{Command, Rgba8Image};
use zelazo_text::FontFace;
use zelazo_theme::{Color, TextCoverage};

use super::atlas::{GlyphKey, coverage as atlas_coverage, image, outline, subpixel_shift};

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

/// What a big glyph is drawn from.
enum Shape {
    Outline(RasterPath),
    Image(GlyphImage),
}

impl Shape {
    fn of(glyph: &BigGlyph) -> Option<Self> {
        if glyph.face.has_picture(glyph.key.glyph, glyph.size) {
            return image(&glyph.face, glyph.size, glyph.key).map(Self::Image);
        }
        outline(&glyph.face, glyph.key.glyph, glyph.size, glyph.key.raster).map(Self::Outline)
    }

    /// Its box when it is placed from `(x, y)`.
    fn place(&self, (x, y): (f32, f32)) -> Rect {
        match self {
            Self::Outline(path) => {
                let [left, top, right, bottom] = path.bounds();
                Rect::new(left + x, top + y, right - left, bottom - top)
            }
            Self::Image(image) => Rect::new(
                picture_origin(x) + image.left as f32,
                picture_origin(y) + image.top as f32,
                image.width as f32,
                image.height as f32,
            ),
        }
    }

    /// Draws it over `paint`, premultiplied pixels of `size` whose top left corner is at `corner`.
    fn draw(
        &self,
        paint: &mut [[f32; 4]],
        size: (u32, u32),
        (corner, at): ((f32, f32), (f32, f32)),
        (color, curve): (Color, TextCoverage),
    ) -> Option<()> {
        let alpha = f32::from(color.a) / 255.0;
        match self {
            Self::Outline(path) => {
                let mut coverage = atlas_coverage(size, &[(path, (at.0 - corner.0, at.1 - corner.1))])?;
                curve.apply_all(&mut coverage);
                let [r, g, b] = [color.r, color.g, color.b].map(|channel| f32::from(channel) / 255.0);
                for (pixel, covered) in paint.iter_mut().zip(coverage) {
                    let covered = alpha * f32::from(covered) / 255.0;
                    over(pixel, [r, g, b, 1.0].map(|channel| channel * covered));
                }
            }
            Self::Image(image) => {
                let place = self.place(at);
                let (left, top) = ((place.x - corner.0) as i64, (place.y - corner.1) as i64);
                let rows = image.pixels.chunks_exact(image.width as usize * 4);
                for (y, row) in (top..).zip(rows).filter(|(y, _)| (0..i64::from(size.1)).contains(y)) {
                    let shown = (left..).zip(row.as_chunks::<4>().0);
                    for (x, source) in shown.filter(|(x, _)| (0..i64::from(size.0)).contains(x)) {
                        if let Some(pixel) = paint.get_mut((y * i64::from(size.0) + x) as usize) {
                            over(pixel, source.map(|channel| f32::from(channel) / 255.0 * alpha));
                        }
                    }
                }
            }
        }
        Some(())
    }
}

/// Premultiplied source-over.
fn over(pixel: &mut [f32; 4], source: [f32; 4]) {
    for (out, channel) in pixel.iter_mut().zip(source) {
        *out = channel + *out * (1.0 - source[3]);
    }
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
        let shapes: Vec<(Shape, (f32, f32), Color)> = glyphs
            .iter()
            .filter_map(|glyph| {
                let (shift_x, shift_y) = subpixel_shift(glyph.key);
                let at = (glyph.at.0 + shift_x, glyph.at.1 + shift_y);
                Some((Shape::of(glyph)?, at, glyph.color))
            })
            .collect();
        let inked = shapes.iter().map(|(shape, at, _)| shape.place(*at)).reduce(|a, b| {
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
            let mut paint = vec![[0.0_f32; 4]; (width * height) as usize];
            for (shape, at, color) in &shapes {
                let corners = ((place.x, place.y), *at);
                shape.draw(&mut paint, (width, height), corners, (*color, raster.coverage))?;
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
