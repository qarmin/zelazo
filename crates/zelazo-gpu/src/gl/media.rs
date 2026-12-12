use glow::HasContext;
use zelazo_ir::Sampling;
use zelazo_scene::ImageLevels;
use zelazo_video::{PixelFormat, VideoFrame};

use super::dmabuf::{DmaBufImporter, Imported};
use super::external::GlExternalConverter;
use super::native::GlPlanes;
use super::pictures::SharedPictures;
use super::yuv::{GlYuvConverter, GlYuvPlanes};
use super::{GlLevel, texture, write_texels};
use crate::error::GpuError;
use crate::scene::instances::Place;
use crate::scene::pixels::{
    MediaKind, MediaStats, Origin, Pixels, UNDRAWN_BUDGET, kept, level_of, leveled, premultiplied,
};

/// The index `texture` gives a picture in the shared texture.
const SHARED: u32 = u32::MAX;

struct Entry {
    kind: MediaKind,
    source: String,
    sampling: Sampling,
    level: u32,
    /// The pixels of the source the texture was made of (the image itself for a level of it).
    origin: Origin,
    texture: glow::Texture,
    size: (u32, u32),
    /// Plane textures of a YUV stream.
    planes: Option<GlYuvPlanes>,
    used: u64,
}

impl Entry {
    fn lru(&self) -> (u64, usize) {
        let bytes = u64::from(self.size.0) * u64::from(self.size.1) * 4;
        (self.used, usize::try_from(bytes).unwrap_or(usize::MAX))
    }

    fn delete(self, gl: &glow::Context) {
        // SAFETY: the context is current and made the texture (the module's contract).
        unsafe { gl.delete_texture(self.texture) };
        if let Some(planes) = self.planes {
            planes.delete(gl);
        }
    }
}

/// One texture per image, video or canvas source, kept as `Media` of the wgpu side keeps them.
pub(super) struct GlMedia {
    level: GlLevel,
    blank: glow::Texture,
    entries: Vec<Entry>,
    levels: ImageLevels,
    frame: u64,
    max_side: u32,
    yuv: GlYuvConverter,
    /// Where the context samples external images: frames a driver takes only whole.
    external: Option<GlExternalConverter>,
    shared: SharedPictures,
    /// Where the picture of the last `texture` lies in the shared texture.
    last_place: Option<Place>,
    importer: Option<DmaBufImporter>,
    pub stats: MediaStats,
}

impl GlMedia {
    pub fn new(gl: &glow::Context, level: GlLevel) -> Result<Self, GpuError> {
        // SAFETY: the context is current (the module's contract).
        let max_side = unsafe { gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) };
        let yuv = GlYuvConverter::new(gl, level)?;
        Ok(Self {
            level,
            blank: texture(gl, (1, 1), level.rgba(), glow::LINEAR)?,
            entries: Vec::new(),
            levels: ImageLevels::default(),
            frame: 0,
            max_side: u32::try_from(max_side).unwrap_or(0),
            yuv,
            external: GlExternalConverter::new(gl, level)?,
            shared: SharedPictures::default(),
            last_place: None,
            importer: None,
            stats: MediaStats::default(),
        })
    }

    /// Frames in a decoder's DMA-BUF are imported with `importer` from now on.
    pub fn set_importer(&mut self, importer: Option<DmaBufImporter>) {
        self.importer = importer;
    }

    pub const fn imports_dma_buf(&self) -> bool {
        self.importer.is_some()
    }

    /// Starts a frame: of the textures the frame before did not draw, those beyond `UNDRAWN_BUDGET` are freed.
    pub fn begin_frame(&mut self, gl: &glow::Context) {
        let sizes: Vec<(u64, usize)> = self.entries.iter().map(Entry::lru).collect();
        let keep = kept(&sizes, self.frame, UNDRAWN_BUDGET);
        let (stay, gone): (Vec<_>, Vec<_>) = std::mem::take(&mut self.entries)
            .into_iter()
            .zip(keep)
            .partition(|(_, keep)| *keep);
        self.entries = stay.into_iter().map(|(entry, _)| entry).collect();
        for (entry, _) in gone {
            entry.delete(gl);
        }
        self.shared.begin_frame(gl);
        self.levels.next_pass();
        self.frame += 1;
        self.stats = MediaStats::default();
    }

    /// The texture holding `pixels`, uploaded when it is not there yet; `None` for pixels a texture cannot hold. A
    /// picture sampled at its nearest texels has a texture of its own, which samples so.
    pub fn texture(
        &mut self,
        gl: &glow::Context,
        (kind, source, sampling): (MediaKind, &str, Sampling),
        drawn: (f32, f32),
        pixels: &Pixels,
    ) -> Option<u32> {
        self.last_place = None;
        let origin = pixels;
        let level = level_of((kind, sampling), drawn, origin);
        let found = self.entries.iter().position(|entry| {
            (entry.kind, entry.source.as_str(), entry.sampling, entry.level) == (kind, source, sampling, level)
        });
        if let Some(index) = found
            && let Some(entry) = self.entries.get_mut(index)
            && entry.origin.is(origin)
        {
            entry.used = self.frame;
            return u32::try_from(index).ok();
        }
        let (_, pixels) = leveled(&mut self.levels, (kind, source, sampling), drawn, origin);
        let pixels = &pixels;
        if kind == MediaKind::Image
            && sampling == Sampling::Linear
            && let Some((place, sent)) = self.shared.place(gl, self.level, (source, level), pixels)
        {
            if sent > 0 {
                self.stats.uploads += 1;
                self.stats.uploaded_bytes += sent;
            }
            self.last_place = Some(place);
            return Some(SHARED);
        }
        let (size, rgba) = (pixels.level_size(level), self.level.rgba());
        if !pixels.usable() || size.0 == 0 || size.1 == 0 || size.0 > self.max_side || size.1 > self.max_side {
            return None;
        }
        let filter = match sampling {
            Sampling::Linear => glow::LINEAR,
            Sampling::Nearest => glow::NEAREST,
        };
        // SAFETY: the context is current (the module's contract).
        unsafe { gl.active_texture(glow::TEXTURE1) };
        let index = match found {
            Some(index) => {
                let entry = self.entries.get_mut(index)?;
                entry.used = self.frame;
                if entry.size != size {
                    let old = std::mem::replace(&mut entry.texture, texture(gl, size, rgba, filter).ok()?);
                    // SAFETY: the context is current and made the texture (the module's contract).
                    unsafe { gl.delete_texture(old) };
                    entry.size = size;
                }
                entry.origin = origin.origin();
                index
            }
            None => {
                self.entries.push(Entry {
                    kind,
                    source: source.to_owned(),
                    sampling,
                    level,
                    origin: origin.origin(),
                    texture: texture(gl, size, rgba, filter).ok()?,
                    size,
                    planes: None,
                    used: self.frame,
                });
                self.entries.len() - 1
            }
        };
        let bytes = self.upload(gl, (index, level), pixels)?;
        self.stats.uploads += 1;
        self.stats.uploaded_bytes += bytes;
        u32::try_from(index).ok()
    }

    fn upload(&mut self, gl: &glow::Context, (index, level): (usize, u32), pixels: &Pixels) -> Option<usize> {
        let imported = match pixels {
            Pixels::Video(frame) => self.imported(gl, frame),
            Pixels::Image(_) => None,
        };
        let entry = self.entries.get_mut(index)?;
        let imported = match (imported, pixels, &self.external) {
            (Some(Imported::Whole(image)), Pixels::Video(frame), Some(external)) => {
                let drawn = external.convert(gl, (image, frame, level), entry.texture);
                // SAFETY: the context is current and made the texture (the module's contract); OpenGL keeps it
                // until the draw that samples it is done.
                unsafe { gl.delete_texture(image) };
                if drawn {
                    if let Some(old) = entry.planes.take() {
                        old.delete(gl);
                    }
                    self.stats.imported += 1;
                    return Some(0);
                }
                None
            }
            (Some(Imported::Planes(textures)), ..) => Some(textures),
            (Some(Imported::Whole(image)), ..) => {
                // SAFETY: as above.
                unsafe { gl.delete_texture(image) };
                None
            }
            (None, ..) => None,
        };
        let leveled;
        let data = match pixels {
            Pixels::Image(image) => image.data.as_slice(),
            Pixels::Video(frame) if frame.format() == PixelFormat::Rgba8 && imported.is_none() => frame.rgba8(),
            Pixels::Video(frame) => {
                let planes = match imported {
                    Some(textures) => {
                        if let Some(old) = entry.planes.take() {
                            old.delete(gl);
                        }
                        self.stats.imported += 1;
                        self.yuv.imported(frame, textures)
                    }
                    None => self.yuv.planes_for(gl, entry.planes.take(), frame).ok()?,
                };
                let sent = self.yuv.convert(gl, (&planes, frame, level), entry.texture);
                entry.planes = Some(planes);
                if let Some(bytes) = sent {
                    return Some(bytes);
                }
                // A driver that cannot draw into the texture gets the frame converted here.
                leveled = frame.level_rgba8(level);
                leveled.as_deref().unwrap_or_else(|| frame.rgba8())
            }
        };
        let data = premultiplied(data);
        // SAFETY: the context is current and made the texture (the module's contract).
        unsafe {
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(entry.texture));
        }
        let part = (0, 0, entry.size.0, entry.size.1);
        write_texels(gl, self.level, self.level.rgba(), part, entry.size.0, &data);
        Some(data.len())
    }

    /// The textures of a frame the application makes itself (`GlPlanes`), or of its DMA-BUF, by planes or whole.
    fn imported(&self, gl: &glow::Context, frame: &VideoFrame) -> Option<Imported> {
        let surface = frame.surface()?;
        if let Some(planes) = surface.native().and_then(|native| native.downcast_ref::<GlPlanes>()) {
            return planes.textures(gl, self.level, frame).map(Imported::Planes);
        }
        let dma_buf = surface.dma_buf()?;
        self.importer?.import_any(gl, frame, dma_buf, self.external.is_some())
    }

    /// What a batch binds: its texture, or a blank one for a batch without media.
    pub fn bound(&self, texture: Option<u32>) -> glow::Texture {
        match texture {
            Some(SHARED) => self.shared.texture().unwrap_or(self.blank),
            texture => texture
                .and_then(|index| self.entries.get(index as usize))
                .map_or(self.blank, |entry| entry.texture),
        }
    }

    /// Where the picture of the last `texture` lies in the shared texture; `None` when it has its own.
    pub const fn last_place(&self) -> Option<Place> {
        self.last_place
    }

    pub fn len(&self) -> usize {
        self.entries.len() + usize::from(self.shared.texture().is_some())
    }
}
