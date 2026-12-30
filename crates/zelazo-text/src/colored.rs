//! Glyphs a font has as pictures: layers of colors (`COLR`) or bitmaps (`CBDT`, `sbix`), as emoji fonts do. A font may
//! have an outline of such a glyph as well, for programs without color; the picture goes before it.

use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    bitmap::{BitmapData, BitmapFormat, BitmapGlyph, BitmapStrikes, Origin},
    color::{Brush, ColorGlyph, ColorGlyphCollection, ColorPainter, CompositeMode, Transform},
    instance::{LocationRef, NormalizedCoord, Size},
    raw::{TableProvider, types::BoundingBox},
    string::StringId,
};
use zelazo_theme::TextHinting;

use crate::{
    ink::{Corners, points_box},
    outline::glyph_path,
    shaped::{FontFace, GlyphRun},
};

/// The widest and highest picture of a glyph that is drawn, in pixels.
pub const LARGEST_PICTURE: f32 = 2048.0;

/// Apple Color Emoji is drawn this part of its size below where its tables say.
const APPLE_SHIFT: f32 = 1.0 / 8.0;
const APPLE_COLOR_EMOJI: &str = "AppleColorEmoji";

/// What a font has of a glyph in color.
pub enum GlyphPicture<'a> {
    /// Shapes filled with colors and gradients, in font units.
    Layers(ColorGlyph<'a>),
    Bitmap(PlacedBitmap<'a>),
}

/// A bitmap of a glyph and where it goes at the size it was asked for.
pub struct PlacedBitmap<'a> {
    pub glyph: BitmapGlyph<'a>,
    /// Left, top, right, bottom in pixels from the origin of the glyph, y down.
    pub place: Corners,
}

fn bitmaps<'a>(font: &FontRef<'a>) -> Option<BitmapStrikes<'a>> {
    // `EBDT` holds black and white drawings of small sizes, which the outlines replace.
    [BitmapFormat::Sbix, BitmapFormat::Cbdt]
        .into_iter()
        .find_map(|format| BitmapStrikes::with_format(font, format))
        .filter(|strikes| !strikes.is_empty())
}

pub(crate) fn has_pictures(font: &FontRef<'_>) -> bool {
    font.colr().is_ok() || bitmaps(font).is_some()
}

impl FontFace {
    pub fn font(&self) -> Option<FontRef<'_>> {
        FontRef::from_index(self.bytes(), self.index).ok()
    }

    /// Whether the font has `glyph` in color for `size` pixels per em, so its outline, if it has one, is not drawn.
    pub fn has_picture(&self, glyph: u32, size: f32) -> bool {
        self.font().is_some_and(|font| picture_of(&font, glyph, size).is_some())
    }

    /// The face's place on the axes of a variable font, as `LocationRef::new` takes it.
    pub fn location(&self) -> Vec<NormalizedCoord> {
        self.coords()
            .iter()
            .map(|coord| NormalizedCoord::from_bits(*coord))
            .collect()
    }
}

/// The picture `font`, the font of a face, has of `glyph` for `size` pixels per em; `None` for a glyph it has only as an
/// outline.
pub fn picture_of<'a>(font: &FontRef<'a>, glyph: u32, size: f32) -> Option<GlyphPicture<'a>> {
    let id = GlyphId::new(glyph);
    if font.colr().is_ok()
        && let Some(layers) = ColorGlyphCollection::new(font).get(id)
    {
        return Some(GlyphPicture::Layers(layers));
    }
    let found = bitmaps(font)?.glyph_for_size(Size::new(size), id)?;
    (found.width > 0 && found.height > 0 && found.ppem_x > 0.0 && found.ppem_y > 0.0).then(|| {
        GlyphPicture::Bitmap(PlacedBitmap {
            place: bitmap_place(font, &found, size),
            glyph: found,
        })
    })
}

fn bitmap_place(font: &FontRef<'_>, glyph: &BitmapGlyph<'_>, size: f32) -> Corners {
    let is_apple = || {
        font.localized_strings(StringId::POSTSCRIPT_NAME)
            .any(|name| name.chars().eq(APPLE_COLOR_EMOJI.chars()))
    };
    let from_bottom = glyph.placement_origin == Origin::BottomLeft;
    let (outer_x, outer_y) = if from_bottom && is_apple() {
        (0.0, size * APPLE_SHIFT)
    } else {
        let em = font.head().map_or(0, |head| head.units_per_em()).max(1);
        let scale = size / f32::from(em);
        (glyph.bearing_x * scale, -glyph.bearing_y * scale)
    };
    let (across, down) = (size / glyph.ppem_x, size / glyph.ppem_y);
    let height = glyph.height as f32;
    let above = if from_bottom { height } else { 0.0 };
    let left = outer_x + glyph.inner_bearing_x * across;
    let top = outer_y - (glyph.inner_bearing_y + above) * down;
    [left, top, left + glyph.width as f32 * across, top + height * down]
}

/// Left, top, right, bottom of `glyph`'s picture in pixels from its origin, y down: outside or `None` for a glyph without
/// a picture, inside or `None` for a picture that shows nothing.
pub fn picture_box(face: &FontFace, glyph: u32, size: f32) -> Option<Option<Corners>> {
    let font = face.font()?;
    match picture_of(&font, glyph, size)? {
        GlyphPicture::Bitmap(bitmap) => Some(Some(bitmap.place)),
        GlyphPicture::Layers(layers) => {
            let em = f32::from(font.head().map_or(0, |head| head.units_per_em()).max(1));
            let mut inked = Inked {
                face,
                em,
                transforms: vec![Transform::default()],
                clips: Vec::new(),
                found: None,
            };
            let coords = face.location();
            // A broken layer ends the picture where it is, as it does when it is drawn.
            let _ = layers.paint(LocationRef::new(&coords), &mut inked);
            let scale = size / em;
            Some(
                inked
                    .found
                    .map(|[x0, y0, x1, y1]| [x0 * scale, -y1 * scale, x1 * scale, -y0 * scale]),
            )
        }
    }
}

/// Collects the box of what a glyph's layers fill, in font units with y up.
struct Inked<'a> {
    face: &'a FontFace,
    em: f32,
    transforms: Vec<Transform>,
    /// The box each clip leaves of the ones around it; `None` leaves nothing.
    clips: Vec<Option<Corners>>,
    found: Option<Corners>,
}

/// Where `by` takes a point, its shift left out.
fn turned(by: Transform, (x, y): (f32, f32)) -> (f32, f32) {
    (by.xx * x + by.xy * y, by.yx * x + by.yy * y)
}

/// `second` applied first, then `first`.
fn then(first: Transform, second: Transform) -> Transform {
    let (xx, yx) = turned(first, (second.xx, second.yx));
    let (xy, yy) = turned(first, (second.xy, second.yy));
    let (dx, dy) = turned(first, (second.dx, second.dy));
    Transform {
        xx,
        yx,
        xy,
        yy,
        dx: dx + first.dx,
        dy: dy + first.dy,
    }
}

impl Inked<'_> {
    fn clip(&mut self, inside: Option<Corners>) {
        let current = self.transforms.last().copied().unwrap_or_default();
        let shown = inside.and_then(|[x0, y0, x1, y1]| {
            let mut held = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
            for corner in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
                let (x, y) = turned(current, corner);
                let (x, y) = (x + current.dx, y + current.dy);
                held = [held[0].min(x), held[1].min(y), held[2].max(x), held[3].max(y)];
            }
            match self.clips.last() {
                None => Some(held),
                Some(around) => around.and_then(|around| {
                    let [left, bottom, right, top] = [
                        held[0].max(around[0]),
                        held[1].max(around[1]),
                        held[2].min(around[2]),
                        held[3].min(around[3]),
                    ];
                    (left < right && bottom < top).then_some([left, bottom, right, top])
                }),
            }
        });
        self.clips.push(shown);
    }
}

impl ColorPainter for Inked<'_> {
    fn push_transform(&mut self, transform: Transform) {
        let current = self.transforms.last().copied().unwrap_or_default();
        self.transforms.push(then(current, transform));
    }

    fn pop_transform(&mut self) {
        self.transforms.pop();
    }

    fn push_clip_glyph(&mut self, glyph: GlyphId) {
        let outline = glyph_path(self.face, glyph.to_u32(), self.em, TextHinting::Off).ok();
        let inside = outline.and_then(|outline| points_box(&outline.commands));
        self.clip(inside.map(|[left, top, right, bottom]| [left, -bottom, right, -top]));
    }

    fn push_clip_box(&mut self, inside: BoundingBox<f32>) {
        self.clip(Some([inside.x_min, inside.y_min, inside.x_max, inside.y_max]));
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn fill(&mut self, _: Brush<'_>) {
        // A fill without any clip has no end: the font is broken, and nothing is drawn of it.
        if let Some(Some([x0, y0, x1, y1])) = self.clips.last().copied() {
            let [left, bottom, right, top] = self.found.unwrap_or([x0, y0, x1, y1]);
            self.found = Some([left.min(x0), bottom.min(y0), right.max(x1), top.max(y1)]);
        }
    }

    fn push_layer(&mut self, _: CompositeMode) {}
}

impl GlyphRun {
    /// How many glyphs of the run its font has as pictures that are not drawn: larger than `LARGEST_PICTURE`, or without
    /// color in a table for pictures in color.
    pub fn undrawable_pictures(&self) -> usize {
        let Some(font) = self.face.font() else {
            return 0;
        };
        if !has_pictures(&font) {
            return 0;
        }
        let cannot = |glyph: u32| match picture_of(&font, glyph, self.font_size) {
            Some(GlyphPicture::Bitmap(bitmap)) if matches!(bitmap.glyph.data, BitmapData::Mask(_)) => true,
            Some(_) => picture_box(&self.face, glyph, self.font_size)
                .flatten()
                .is_some_and(|[left, top, right, bottom]| (right - left).max(bottom - top) > LARGEST_PICTURE),
            None => false,
        };
        self.glyphs.iter().filter(|glyph| cannot(glyph.id)).count()
    }
}
