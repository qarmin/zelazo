//! Frames a decoder made on the window's own wgpu device, drawn from its textures without a copy.

use wgpu::{TextureFormat, TextureUsages};
use zelazo_video::PixelFormat;

/// The device and queue a window draws with, in `RenderDevice::native` when wgpu draws: a decoder that makes its
/// textures on it hands frames over as `WgpuPlanes`.
#[derive(Clone, Debug)]
pub struct WgpuDevice {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

/// The planes of one frame as textures of the window's device, returned by `GpuSurface::native`: `R8Unorm` for a
/// one-byte plane, `Rg8Unorm` for interleaved chroma, `Rgba8Unorm` with premultiplied alpha for RGBA, each of its
/// plane's size and with `TEXTURE_BINDING` (RGBA: `COPY_SRC`). The renderer converts YUV with the same pass as
/// uploaded planes; a frame whose textures do not fit, or are of another device (another window's, or the one a window had
/// before its driver was reset), is downloaded instead.
#[derive(Clone, Debug)]
pub struct WgpuPlanes {
    device: wgpu::Device,
    textures: Vec<wgpu::Texture>,
}

impl WgpuPlanes {
    /// `textures` were made on `device`.
    pub fn new(device: &WgpuDevice, textures: Vec<wgpu::Texture>) -> Self {
        Self {
            device: device.device.clone(),
            textures,
        }
    }

    pub fn textures(&self) -> &[wgpu::Texture] {
        &self.textures
    }

    /// `device` can draw the textures as a `format` frame of `size`.
    pub(crate) fn fit(&self, device: &wgpu::Device, format: PixelFormat, (width, height): (u32, u32)) -> bool {
        self.device == *device
            && self.textures.len() == format.plane_count()
            && self.textures.iter().enumerate().all(|(index, texture)| {
                let (texel, usage) = match (format, format.texel_bytes(index)) {
                    (PixelFormat::Rgba8, _) => (TextureFormat::Rgba8Unorm, TextureUsages::COPY_SRC),
                    (_, 2) => (TextureFormat::Rg8Unorm, TextureUsages::TEXTURE_BINDING),
                    _ => (TextureFormat::R8Unorm, TextureUsages::TEXTURE_BINDING),
                };
                texture.format() == texel
                    && texture.usage().contains(usage)
                    && (texture.width(), texture.height()) == format.plane_size(index, width, height)
                    && texture.depth_or_array_layers() == 1
                    && texture.sample_count() == 1
            })
    }
}
