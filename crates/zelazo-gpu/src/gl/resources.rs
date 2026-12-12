//! The glyph atlas and the textures of one frame, as the shared instance builder asks for them.

use glow::HasContext;
use zelazo_ir::Sampling;
use zelazo_layout::Rect;
use zelazo_raster_cpu::TurnedPictures;
use zelazo_scene::{Assets, Command};
use zelazo_text::FontFace;

use super::media::GlMedia;
use super::{GlLevel, write_texels};
use crate::scene::atlas::{Atlas, Bitmap, Glyph, GlyphKey, Lookup, Slot};
use crate::scene::backdrop::{BACKDROP, Job};
use crate::scene::big_glyphs::{BigGlyph, BigGlyphs};
use crate::scene::instances::{AtlasFull, Place, Resources};
use crate::scene::pixels::{MediaKind, Pixels, level_of};
use crate::scene::shapes::{PolygonCache, Triangle};

/// The atlas and the textures as `build_one` sees them for one round of one frame.
pub(super) struct FrameResources<'a> {
    pub gl: &'a glow::Context,
    pub atlas: &'a mut Atlas,
    /// Glyphs rasterized this round, sent to the atlas texture together by `send_glyphs`.
    pub added: &'a mut Vec<(Slot, Bitmap)>,
    pub media: &'a mut GlMedia,
    pub polygons: &'a mut PolygonCache,
    pub big_glyphs: &'a mut BigGlyphs,
    pub turned: &'a mut TurnedPictures,
    pub assets: &'a dyn Assets,
    pub last_round: bool,
    pub rasterized: usize,
    /// A glyph was left out because the atlas is full even after it was emptied.
    pub dropped: bool,
    pub backdrops: Vec<Job>,
}

impl Resources for FrameResources<'_> {
    fn glyph(&mut self, key: GlyphKey, face: &FontFace, size: f32) -> Result<Glyph, AtlasFull> {
        match self.atlas.slot(key, face, size) {
            Lookup::Known(slot) => Ok(slot),
            Lookup::Added(slot, bitmap) => {
                self.added.push((slot, bitmap));
                self.rasterized += 1;
                Ok(Glyph::InAtlas(slot))
            }
            Lookup::Full if self.last_round => {
                self.dropped = true;
                Ok(Glyph::Blank)
            }
            Lookup::Full => Err(AtlasFull),
        }
    }

    fn big_glyphs(&mut self, command: &Command, glyphs: &[BigGlyph], visible: Rect) -> Option<(u32, Rect)> {
        let picture = self.big_glyphs.picture(command, glyphs, visible)?;
        let drawn = (picture.place.width, picture.place.height);
        let source = (MediaKind::Image, picture.source, Sampling::Nearest);
        let texture = self
            .media
            .texture(self.gl, source, drawn, &Pixels::Image(picture.image))?;
        Some((texture, picture.place))
    }

    fn turned(&mut self, command: &Command) -> Option<u32> {
        let (image, _) = self.turned.picture(command, self.assets)?;
        let source = format!("zelazo-turned:{}", command.key);
        let drawn = (image.width as f32, image.height as f32);
        self.media.texture(
            self.gl,
            (MediaKind::Image, &source, Sampling::Nearest),
            drawn,
            &Pixels::Image(image),
        )
    }

    fn backdrop(&mut self, job: Job) -> Option<u32> {
        let index = u32::try_from(self.backdrops.len()).ok()?;
        self.backdrops.push(job);
        Some(BACKDROP + index)
    }

    fn triangles(&mut self, hash: u64, points: &[[f32; 2]]) -> std::sync::Arc<[Triangle]> {
        self.polygons.triangles(hash, points)
    }

    fn video_waiting(&self, source: &str) -> bool {
        self.assets.video_waiting(source)
    }

    fn media_size(&self, kind: MediaKind, source: &str, drawn: (f32, f32)) -> Option<(u32, u32)> {
        match kind {
            MediaKind::Video => self.assets.video_frame(source).map(|frame| {
                let pixels = Pixels::Video(frame);
                pixels.level_size(level_of((kind, Sampling::Linear), drawn, &pixels))
            }),
            MediaKind::Image => self.assets.image(source).map(|image| (image.width, image.height)),
            MediaKind::Canvas => self.assets.canvas(source).map(|image| (image.width, image.height)),
        }
    }

    fn media(
        &mut self,
        kind: MediaKind,
        source: &str,
        sampling: zelazo_ir::Sampling,
        drawn: (f32, f32),
    ) -> Option<u32> {
        let pixels = match kind {
            MediaKind::Image => Pixels::Image(self.assets.image(source)?),
            MediaKind::Video => Pixels::Video(self.assets.video_frame(source)?),
            MediaKind::Canvas => Pixels::Image(self.assets.canvas(source)?),
        };
        self.media.texture(self.gl, (kind, source, sampling), drawn, &pixels)
    }

    fn shared_place(&self) -> Option<Place> {
        self.media.last_place()
    }
}

/// Writes the glyphs of a frame into the atlas texture, one write per row of the atlas they went into: a driver pays
/// for every write (the first frame of a list had 189 glyphs), and the glyphs a frame adds to a row are side by side
/// at its end. The texels between and under them are unused, so they are written as zero.
pub(super) fn send_glyphs(gl: &glow::Context, level: GlLevel, texture: glow::Texture, added: &mut Vec<(Slot, Bitmap)>) {
    if added.is_empty() {
        return;
    }
    added.sort_unstable_by_key(|(slot, _)| (slot.y, slot.x));
    // SAFETY: the context is current and made the atlas texture (the module's contract).
    unsafe {
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
    }
    for row in added.chunk_by(|(a, _), (b, _)| a.y == b.y) {
        let left = row.iter().map(|(slot, _)| slot.x).min().unwrap_or(0);
        let right = row.iter().map(|(slot, _)| slot.x + slot.width).max().unwrap_or(0);
        let height = row.iter().map(|(slot, _)| slot.height).max().unwrap_or(0);
        let (Some((first, _)), width) = (row.first(), right - left) else {
            continue;
        };
        let mut texels = vec![0_u8; (width * height) as usize];
        for (slot, bitmap) in row {
            let from = (slot.x - left) as usize;
            for (line, source) in bitmap.alpha.chunks(bitmap.width as usize).enumerate() {
                let at = line * width as usize + from;
                if let Some(target) = texels.get_mut(at..at + source.len()) {
                    target.copy_from_slice(source);
                }
            }
        }
        write_texels(gl, level, level.gray(), (left, first.y, width, height), width, &texels);
    }
    added.clear();
}
