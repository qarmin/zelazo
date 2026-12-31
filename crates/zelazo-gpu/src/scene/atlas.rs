use std::cell::RefCell;

use etagere::{AllocId, Allocation, AtlasAllocator, Size, size2};
use rustc_hash::{FxHashMap, FxHashSet};
use zelazo_layout::Rect;
use zelazo_raster_cpu::{CoverageRaster, GlyphImage, RasterPath, glyph_image, picture_origin};
use zelazo_scene::DisplayList;
use zelazo_text::{FontFace, GLYPH_STEPS, SharedText, glyph_path};
use zelazo_theme::{Color, TextRaster};

use crate::scene::instances::text_glyphs;

/// Positions between pixels a glyph is rasterized at, the grid the CPU renderer puts glyphs on too.
pub(crate) const SUBPIXEL_STEPS_X: u32 = GLYPH_STEPS.0;
pub(crate) const SUBPIXEL_STEPS_Y: u32 = GLYPH_STEPS.1;

/// Free space between glyphs, so one never bleeds into its neighbour.
const PADDING: i32 = 1;

/// One glyph variant: which outline, at which size, shifted by which fraction of a pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GlyphKey {
    pub face: u64,
    pub index: u32,
    pub glyph: u32,
    pub size: u32,
    pub step_x: u32,
    pub step_y: u32,
    pub raster: TextRaster,
    /// The color of a text a picture has parts in, as `ink_of` packs it; 0 for a glyph that is the same in any color.
    pub ink: u32,
}

/// The color a picture is painted with, never 0.
pub(crate) fn ink_of(color: Color) -> u32 {
    u32::from_be_bytes([u8::MAX, color.r, color.g, color.b])
}

/// Where a rasterized glyph is in the atlas and where its bitmap sits relative to the glyph origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Slot {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
    /// A picture in color: its four channels lie as a square of planes, red and green over blue and alpha, each `width`
    /// by `height`. The atlas so has one texture and one kind of texel for all that is text.
    pub colored: bool,
}

#[cfg(feature = "glow")]
impl Slot {
    /// The texels it takes of the atlas.
    pub fn texels(&self) -> (u32, u32) {
        let planes = 1 + u32::from(self.colored);
        (self.width * planes, self.height * planes)
    }
}

/// Glyph bitmaps wider or taller than this stay out of the atlas: `BigGlyphs` draws the part of them on screen.
pub(crate) const BIG_GLYPH: u32 = 512;

/// What a glyph is drawn from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Glyph {
    /// It has no outline (a space).
    Blank,
    InAtlas(Slot),
    Big,
    /// Parts of its picture have the color of the text: it is asked for again with `GlyphKey::ink`.
    Inked,
}

/// A glyph rasterized for the atlas, or why it was not.
pub(crate) enum Raster {
    Blank,
    Big,
    Inked,
    Bitmap(Bitmap),
}

/// The coverage of one glyph as bytes, or the planes of a picture, before it has a place in the atlas.
pub(crate) struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
    pub alpha: Vec<u8>,
    pub colored: bool,
}

thread_local! {
    static RASTER: RefCell<CoverageRaster> = RefCell::new(CoverageRaster::new());
}

/// The coverage of `parts` (outlines moved by offsets) over `width` x `height` pixels, by the rasterizer the CPU
/// renderer fills paths with.
pub(crate) fn coverage((width, height): (u32, u32), parts: &[(&RasterPath, (f32, f32))]) -> Option<Vec<u8>> {
    RASTER.with(|raster| raster.borrow_mut().render((width, height), parts))
}

/// The glyph's outline as a path at its origin, `None` for one without an outline.
pub(crate) fn outline(face: &FontFace, glyph: u32, size: f32, raster: TextRaster) -> Option<RasterPath> {
    let outline = glyph_path(face, glyph, size, raster.hinting).ok()?;
    RasterPath::from_commands(&outline.commands)
}

/// How far past its whole pixel origin the variant `key` places a glyph.
pub(crate) fn subpixel_shift(key: GlyphKey) -> (f32, f32) {
    (
        key.step_x as f32 / SUBPIXEL_STEPS_X as f32,
        key.step_y as f32 / SUBPIXEL_STEPS_Y as f32,
    )
}

/// The picture the font has of the glyph in color, with the parts in the text's color as `key` has it.
pub(crate) fn image(face: &FontFace, size: f32, key: GlyphKey) -> Option<GlyphImage> {
    let [_, r, g, b] = key.ink.to_be_bytes();
    glyph_image(face, key.glyph, size, [r, g, b])
}

fn rasterize_picture(face: &FontFace, size: f32, key: GlyphKey) -> Raster {
    let Some(image) = image(face, size, key) else {
        return Raster::Blank;
    };
    if image.inked && key.ink == 0 {
        return Raster::Inked;
    }
    let (width, height) = (image.width, image.height);
    if 2 * width > BIG_GLYPH || 2 * height > BIG_GLYPH {
        return Raster::Big;
    }
    let plane = |channel: usize| {
        image
            .pixels
            .iter()
            .copied()
            .skip(channel)
            .step_by(4)
            .collect::<Vec<u8>>()
    };
    let row = width as usize;
    let side_by_side = |[left, right]: [Vec<u8>; 2]| {
        let rows = left.chunks_exact(row).zip(right.chunks_exact(row));
        rows.flat_map(|(left, right)| left.iter().chain(right).copied())
            .collect::<Vec<u8>>()
    };
    let (shift_x, shift_y) = subpixel_shift(key);
    Raster::Bitmap(Bitmap {
        width: 2 * width,
        height: 2 * height,
        left: image.left + picture_origin(shift_x) as i32,
        top: image.top + picture_origin(shift_y) as i32,
        alpha: [[0, 1], [2, 3]].map(|pair| side_by_side(pair.map(plane))).concat(),
        colored: true,
    })
}

/// Rasterizes the outline with the rasterizer the CPU renderer fills paths with, so both draw the same edges.
pub(crate) fn rasterize(face: &FontFace, glyph: u32, size: f32, key: GlyphKey) -> Raster {
    if face.has_picture(glyph, size) {
        return rasterize_picture(face, size, key);
    }
    let Some(path) = outline(face, glyph, size, key.raster) else {
        return Raster::Blank;
    };
    let (shift_x, shift_y) = subpixel_shift(key);
    let [bounds_left, bounds_top, bounds_right, bounds_bottom] = path.bounds();
    let (left, top) = ((bounds_left + shift_x).floor(), (bounds_top + shift_y).floor());
    let width = ((bounds_right + shift_x).ceil() - left).max(1.0) as u32;
    let height = ((bounds_bottom + shift_y).ceil() - top).max(1.0) as u32;
    if width > BIG_GLYPH || height > BIG_GLYPH {
        return Raster::Big;
    }
    let Some(mut alpha) = coverage((width, height), &[(&path, (shift_x - left, shift_y - top))]) else {
        return Raster::Blank;
    };
    key.raster.coverage.apply_all(&mut alpha);
    Raster::Bitmap(Bitmap {
        width,
        height,
        left: left as i32,
        top: top as i32,
        alpha,
        colored: false,
    })
}

/// Which glyph variants are in the atlas texture and where. Glyphs without an outline (spaces) and big ones are
/// remembered too, so they are not rasterized again.
pub(crate) struct Atlas {
    pub(crate) side: u32,
    space: AtlasAllocator,
    slots: FxHashMap<GlyphKey, Placed>,
    /// Counts the rounds of building quads; a glyph remembers the last one that looked it up.
    round: u64,
    /// This round looks up every glyph it draws (no quads kept from before), so a glyph it has not looked up yet
    /// may make room for one it needs.
    complete: bool,
    evicted: usize,
}

struct Placed {
    glyph: Glyph,
    id: Option<AllocId>,
    used: u64,
}

/// What `Atlas::slot` found.
pub(crate) enum Lookup {
    Known(Glyph),
    /// Rasterized just now: the caller uploads the bitmap to the slot.
    Added(Slot, Bitmap),
    /// No room left, even after letting go of the glyphs this round does not draw; the caller grows or clears the
    /// atlas and starts the frame again.
    Full,
}

impl Atlas {
    pub(crate) fn new(side: u32) -> Self {
        let side_i = i32::try_from(side).unwrap_or(i32::MAX);
        Self {
            side,
            space: AtlasAllocator::new(size2(side_i, side_i)),
            slots: FxHashMap::default(),
            round: 0,
            complete: false,
            evicted: 0,
        }
    }

    pub(crate) fn clear(&mut self) {
        self.space.clear();
        self.slots.clear();
    }

    /// Starts a round of building quads; `complete` when it looks up every glyph it draws.
    pub(crate) fn begin_round(&mut self, complete: bool) {
        self.round += 1;
        self.complete = complete;
    }

    /// Whether the round going on looks up every glyph it draws.
    pub(crate) fn round_is_complete(&self) -> bool {
        self.complete
    }

    /// Glyphs let go of to make room since the last call.
    pub(crate) fn take_evicted(&mut self) -> usize {
        std::mem::take(&mut self.evicted)
    }

    pub(crate) fn len(&self) -> usize {
        self.slots.len()
    }

    pub(crate) fn knows(&self, key: &GlyphKey) -> bool {
        self.slots.contains_key(key)
    }

    pub(crate) fn slot(&mut self, key: GlyphKey, face: &FontFace, size: f32) -> Lookup {
        if let Some(known) = self.slots.get_mut(&key) {
            known.used = self.round;
            return Lookup::Known(known.glyph);
        }
        self.insert(key, rasterize(face, key.glyph, size, key))
    }

    /// Rasterizes on several threads the glyphs `list` asks for, when the atlas is empty (the first frame, or one
    /// after the atlas filled up: forty milliseconds of glyphs on an i.MX6) and they are many, and places them in the
    /// order building the quads would; returns the placed ones for the texture. Building the quads then finds them
    /// all. A warm atlas is left alone: going through every glyph of every frame would cost more than it saves.
    pub(crate) fn rasterize_ahead(
        &mut self,
        list: &DisplayList,
        window: Rect,
        text: &SharedText,
    ) -> Vec<(Slot, Bitmap)> {
        const AHEAD_FROM: usize = 24;
        if !self.slots.is_empty() {
            return Vec::new();
        }
        let mut seen = FxHashSet::default();
        let mut missing: Vec<(GlyphKey, FontFace, f32)> = Vec::new();
        text_glyphs(list, window, text, |key, face, size| {
            if !self.knows(&key) && seen.insert(key) {
                missing.push((key, face.clone(), size));
            }
        });
        if missing.len() < AHEAD_FROM {
            return Vec::new();
        }
        let threads = std::thread::available_parallelism().map_or(1, usize::from).clamp(1, 4);
        let part = missing.len().div_ceil(threads);
        // A browser page cannot spawn a thread, and a single core gains nothing from one.
        let bitmaps: Vec<Raster> = if threads == 1 {
            missing
                .iter()
                .map(|(key, face, size)| rasterize(face, key.glyph, *size, *key))
                .collect()
        } else {
            std::thread::scope(|scope| {
                #[expect(clippy::needless_collect, reason = "every thread starts before the first is joined")]
                let parts: Vec<_> = missing
                    .chunks(part)
                    .map(|glyphs| {
                        let raster = scope.spawn(move || {
                            glyphs
                                .iter()
                                .map(|(key, face, size)| rasterize(face, key.glyph, *size, *key))
                                .collect::<Vec<_>>()
                        });
                        (raster, glyphs.len())
                    })
                    .collect();
                parts
                    .into_iter()
                    .flat_map(|(raster, count)| {
                        raster
                            .join()
                            .unwrap_or_else(|_| (0..count).map(|_| Raster::Blank).collect())
                    })
                    .collect()
            })
        };
        let mut added = Vec::new();
        for ((key, _, _), bitmap) in missing.into_iter().zip(bitmaps) {
            match self.insert(key, bitmap) {
                Lookup::Added(slot, bitmap) => added.push((slot, bitmap)),
                Lookup::Known(_) => {}
                // Building the quads finds the atlas full as well, empties it and starts again.
                Lookup::Full => break,
            }
        }
        added
    }

    /// Places a glyph rasterized elsewhere (`rasterize`), as `slot` would.
    pub(crate) fn insert(&mut self, key: GlyphKey, raster: Raster) -> Lookup {
        let used = self.round;
        let bitmap = match raster {
            Raster::Bitmap(bitmap) => bitmap,
            Raster::Blank | Raster::Big | Raster::Inked => {
                let glyph = match raster {
                    Raster::Big => Glyph::Big,
                    Raster::Inked => Glyph::Inked,
                    _ => Glyph::Blank,
                };
                self.slots.insert(key, Placed { glyph, id: None, used });
                return Lookup::Known(glyph);
            }
        };
        let size = size2(
            i32::try_from(bitmap.width).unwrap_or(i32::MAX).saturating_add(PADDING),
            i32::try_from(bitmap.height).unwrap_or(i32::MAX).saturating_add(PADDING),
        );
        let Some(allocation) = self.space.allocate(size).or_else(|| self.make_room(size)) else {
            return Lookup::Full;
        };
        let corner = allocation.rectangle.min;
        let planes = 1 + u32::from(bitmap.colored);
        let slot = Slot {
            x: u32::try_from(corner.x).unwrap_or(0),
            y: u32::try_from(corner.y).unwrap_or(0),
            width: bitmap.width / planes,
            height: bitmap.height / planes,
            left: bitmap.left,
            top: bitmap.top,
            colored: bitmap.colored,
        };
        let placed = Placed {
            glyph: Glyph::InAtlas(slot),
            id: Some(allocation.id),
            used,
        };
        self.slots.insert(key, placed);
        Lookup::Added(slot, bitmap)
    }

    /// Lets go of the glyphs this round has not drawn, least recently drawn first, until `size` fits; only in a round
    /// that looks up every glyph it draws, since a quad kept from before draws a glyph without looking it up.
    fn make_room(&mut self, size: Size) -> Option<Allocation> {
        if !self.complete {
            return None;
        }
        let round = self.round;
        let mut unused: Vec<(u64, GlyphKey)> = self
            .slots
            .iter()
            .filter(|(_, placed)| placed.used != round && placed.id.is_some())
            .map(|(key, placed)| (placed.used, *key))
            .collect();
        unused.sort_unstable_by_key(|(used, _)| *used);
        for (_, key) in unused {
            if let Some(id) = self.slots.remove(&key).and_then(|placed| placed.id) {
                self.space.deallocate(id);
                self.evicted += 1;
            }
            if let Some(allocation) = self.space.allocate(size) {
                return Some(allocation);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use zelazo_text::SharedText;
    use zelazo_theme::Theme;

    use super::*;

    fn first_glyph(text: &str) -> (FontFace, u32, f32) {
        let typography = Theme::dark().typography(&"type.body".into()).unwrap();
        let shaped = SharedText::new().with(|engine| engine.shape(text, &typography, None));
        let run = &shaped.runs[0];
        (run.face.clone(), run.glyphs[0].id, run.font_size)
    }

    #[test]
    fn a_glyph_is_rasterized_once_and_a_shifted_variant_is_another_bitmap() {
        let (face, glyph, size) = first_glyph("H");
        let key = |step_x| GlyphKey {
            face: face.id,
            index: face.index,
            glyph,
            size: size.to_bits(),
            step_x,
            step_y: 0,
            raster: TextRaster::PLAIN,
            ink: 0,
        };
        let mut atlas = Atlas::new(256);
        let Lookup::Added(slot, bitmap) = atlas.slot(key(0), &face, size) else {
            panic!("the first lookup rasterizes");
        };
        assert_eq!(bitmap.alpha.len(), (slot.width * slot.height) as usize);
        assert!(bitmap.alpha.contains(&255), "an H has fully covered pixels");
        assert!(slot.top < 0, "the bitmap starts above the baseline");
        assert!(matches!(atlas.slot(key(0), &face, size), Lookup::Known(Glyph::InAtlas(known)) if known == slot));
        let Lookup::Added(shifted, shifted_bitmap) = atlas.slot(key(2), &face, size) else {
            panic!("another subpixel position is another bitmap");
        };
        assert_ne!((shifted.x, shifted.y), (slot.x, slot.y));
        assert_ne!(shifted_bitmap.alpha, bitmap.alpha);
        assert_eq!(atlas.len(), 2);
    }

    #[test]
    fn a_space_has_no_bitmap_and_a_full_atlas_says_so() {
        let (face, glyph, size) = first_glyph(" ");
        let key = GlyphKey {
            face: face.id,
            index: face.index,
            glyph,
            size: size.to_bits(),
            step_x: 0,
            step_y: 0,
            raster: TextRaster::PLAIN,
            ink: 0,
        };
        let mut atlas = Atlas::new(256);
        assert!(matches!(atlas.slot(key, &face, size), Lookup::Known(Glyph::Blank)));
        let (face, glyph, size) = first_glyph("W");
        let mut tiny = Atlas::new(4);
        let key = GlyphKey {
            face: face.id,
            index: face.index,
            glyph,
            size: size.to_bits(),
            step_x: 0,
            step_y: 0,
            raster: TextRaster::PLAIN,
            ink: 0,
        };
        assert!(matches!(tiny.slot(key, &face, size), Lookup::Full));
        tiny.clear();
        assert_eq!(tiny.len(), 0);
    }

    #[test]
    fn a_glyph_larger_than_the_atlas_takes_is_remembered_as_big_without_a_bitmap() {
        let (face, glyph, _) = first_glyph("W");
        let size = 2000.0_f32;
        let key = GlyphKey {
            face: face.id,
            index: face.index,
            glyph,
            size: size.to_bits(),
            step_x: 0,
            step_y: 0,
            raster: TextRaster::PLAIN,
            ink: 0,
        };
        let mut atlas = Atlas::new(4096);
        assert!(matches!(atlas.slot(key, &face, size), Lookup::Known(Glyph::Big)));
        assert!(matches!(atlas.slot(key, &face, size), Lookup::Known(Glyph::Big)));
        assert_eq!(atlas.len(), 1);
    }
}
