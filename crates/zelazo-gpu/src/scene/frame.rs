//! What one frame's quads are built with: the atlas and the textures as the build sees them.

use wgpu::{Device, Queue};
use zelazo_ir::Sampling;
use zelazo_layout::Rect;
use zelazo_raster_cpu::TurnedPictures;
use zelazo_scene::{Assets, Command};
use zelazo_text::FontFace;

use super::atlas::{Atlas, Bitmap, Glyph, GlyphKey, Lookup, Slot};
use super::backdrop::{BACKDROP, Job};
use super::big_glyphs::{BigGlyph, BigGlyphs};
use super::instances::{AtlasFull, Resources};
use super::media::Media;
use super::pixels::{MediaKind, Pixels, level_of};
use super::shapes::{PolygonCache, Triangle};

/// The atlas and the textures as `build` sees them for one round of one frame.
pub(super) struct FrameResources<'a> {
    pub device: &'a Device,
    pub queue: &'a Queue,
    pub atlas: &'a mut Atlas,
    pub atlas_texture: &'a wgpu::Texture,
    pub media: &'a mut Media,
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
                write_glyph(self.queue, self.atlas_texture, slot, &bitmap);
                self.rasterized += 1;
                Ok(Glyph::InAtlas(slot))
            }
            // The second round starts with an empty atlas; a frame that does not fit even then loses the glyphs
            // that are left over rather than looping.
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
        let texture = (self.media).texture((self.device, self.queue), source, drawn, &Pixels::Image(picture.image))?;
        Some((texture, picture.place))
    }

    fn turned(&mut self, command: &Command) -> Option<u32> {
        let (image, _) = self.turned.picture(command, self.assets)?;
        let source = format!("zelazo-turned:{}", command.key);
        let drawn = (image.width as f32, image.height as f32);
        self.media.texture(
            (self.device, self.queue),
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
        self.media
            .texture((self.device, self.queue), (kind, source, sampling), drawn, &pixels)
    }
}

/// Writes a rasterized glyph into its slot of the atlas texture.
pub(crate) fn write_glyph(queue: &wgpu::Queue, atlas: &wgpu::Texture, slot: Slot, bitmap: &Bitmap) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: atlas,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: slot.x,
                y: slot.y,
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        &bitmap.alpha,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(bitmap.width),
            rows_per_image: None,
        },
        wgpu::Extent3d {
            width: bitmap.width,
            height: bitmap.height,
            depth_or_array_layers: 1,
        },
    );
}
