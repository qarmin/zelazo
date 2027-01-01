//! A stand-in for a hardware decoder: NV12 pictures with rows padded to 64 bytes, written into pooled RAM buffers or
//! into pooled textures of the window's own wgpu device, and handed to zelazo without a copy. A real decoder would
//! fill the same buffers and textures from a bitstream; zelazo decodes nothing itself.

use std::{any::Any, sync::Arc};

use zelazo_gpu::{WgpuDevice, WgpuPlanes, wgpu};
use zelazo_video::{
    ColorMatrix, FrameBuffer, GpuSurface, PixelFormat, PlaneLayout, Pool, Pooled, VideoError, VideoFrame,
};

/// Rows start this many bytes apart at least, as decoders align them.
pub const ROW_ALIGN: usize = 64;
const FORMAT: PixelFormat = PixelFormat::Nv12;
const MATRIX: ColorMatrix = ColorMatrix::Bt709Limited;

/// Where the planes of a `size` picture lie in one buffer: luma, then a gap, then interleaved chroma.
pub fn layout((width, height): (u32, u32)) -> ([PlaneLayout; 2], usize) {
    let stride = (width as usize).next_multiple_of(2).next_multiple_of(ROW_ALIGN);
    let chroma_offset = stride * height as usize + ROW_ALIGN;
    let chroma_rows = height.div_ceil(2) as usize;
    let planes = [
        PlaneLayout { offset: 0, stride },
        PlaneLayout {
            offset: chroma_offset,
            stride,
        },
    ];
    (planes, chroma_offset + stride * chroma_rows)
}

/// Picture `frame` of stream `stream`: diagonal luma bands moving right, chroma changing across and down.
pub fn paint(stream: usize, frame: u64, (width, height): (u32, u32), bytes: &mut [u8]) {
    let ([luma, chroma], _) = layout((width, height));
    let shift = frame as usize * 4 + stream * 40;
    for (y, row) in bytes.chunks_mut(luma.stride).take(height as usize).enumerate() {
        for (x, texel) in row.iter_mut().take(width as usize).enumerate() {
            *texel = 16 + ((x + 2 * y + shift) % 220) as u8;
        }
    }
    let rows = bytes.get_mut(chroma.offset..).unwrap_or_default();
    let (cw, ch) = FORMAT.plane_size(1, width, height);
    for (y, row) in rows.chunks_mut(chroma.stride).take(ch as usize).enumerate() {
        for (x, pair) in row.as_chunks_mut::<2>().0.iter_mut().take(cw as usize).enumerate() {
            *pair = [
                (64 + (x * 128 / cw as usize + stream * 30) % 128) as u8,
                (64 + (y * 128 / ch as usize + frame as usize) % 128) as u8,
            ];
        }
    }
}

/// The picture in RAM, its planes where `layout` puts them.
fn in_memory(size: (u32, u32), buffer: Arc<dyn FrameBuffer>) -> Result<VideoFrame, VideoError> {
    let (planes, _) = layout(size);
    Ok(VideoFrame::from_planes(FORMAT, size, buffer, &planes)?.with_matrix(MATRIX))
}

/// A decoded picture that stays in the decoder's textures; the set goes back to the pool when the frame is dropped.
struct DecodedTextures {
    planes: WgpuPlanes,
    _slot: Pooled<Vec<wgpu::Texture>>,
    stream: usize,
    frame: u64,
    size: (u32, u32),
}

impl GpuSurface for DecodedTextures {
    fn native(&self) -> Option<&dyn Any> {
        Some(&self.planes)
    }

    /// For the CPU renderer and screenshots: a hardware decoder would map its surface here, this one paints again.
    fn download(&self) -> Option<VideoFrame> {
        let (_, len) = layout(self.size);
        let mut bytes = vec![0; len];
        paint(self.stream, self.frame, self.size, &mut bytes);
        in_memory(self.size, Arc::new(bytes)).ok()
    }
}

/// One stream's decoder with its pools.
pub struct SyntheticDecoder {
    stream: usize,
    size: (u32, u32),
    frame: u64,
    pub buffers: Pool<Vec<u8>>,
    pub textures: Pool<Vec<wgpu::Texture>>,
    scratch: Vec<u8>,
}

impl SyntheticDecoder {
    pub fn new(stream: usize, size: (u32, u32)) -> Self {
        Self {
            stream,
            size,
            frame: 0,
            buffers: Pool::default(),
            textures: Pool::default(),
            scratch: Vec::new(),
        }
    }

    /// Pictures from now on are `size`: what a hardware decoder's scaler gives when asked for the box the window shows
    /// the stream in, instead of the stream's own size.
    pub fn set_size(&mut self, size: (u32, u32)) {
        self.size = size;
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The next picture in a pooled buffer, shown as it lies there.
    pub fn decode(&mut self) -> Result<VideoFrame, VideoError> {
        let (_, len) = layout(self.size);
        let mut buffer = self.buffers.take(|buffer| buffer.len() == len, || vec![0; len]);
        if let Some(bytes) = buffer.get_mut() {
            paint(self.stream, self.frame, self.size, bytes);
        }
        let frame = in_memory(self.size, Arc::new(buffer));
        self.frame += 1;
        frame
    }

    /// The next picture in pooled textures of `device`, drawn by a wgpu window straight from them.
    pub fn decode_on(&mut self, device: &WgpuDevice) -> Result<VideoFrame, VideoError> {
        let size = self.size;
        let mut slot = self.textures.take(
            |set| set.first().is_some_and(|luma| (luma.width(), luma.height()) == size),
            || plane_textures(device, size),
        );
        let (planes, len) = layout(size);
        self.scratch.resize(len, 0);
        paint(self.stream, self.frame, size, &mut self.scratch);
        let textures = slot.get_mut().map_or_default(|set| set.clone());
        for (texture, plane) in textures.iter().zip(planes) {
            // A hardware decoder writes its output there itself; this upload only stands in for it.
            device.queue.write_texture(
                texture.as_image_copy(),
                self.scratch.get(plane.offset..).unwrap_or_default(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: u32::try_from(plane.stride).ok(),
                    rows_per_image: None,
                },
                texture.size(),
            );
        }
        let surface = DecodedTextures {
            planes: WgpuPlanes::new(device, textures),
            _slot: slot,
            stream: self.stream,
            frame: self.frame,
            size,
        };
        self.frame += 1;
        Ok(VideoFrame::from_surface(FORMAT, size, Arc::new(surface))?.with_matrix(MATRIX))
    }
}

fn plane_textures(device: &WgpuDevice, (width, height): (u32, u32)) -> Vec<wgpu::Texture> {
    [wgpu::TextureFormat::R8Unorm, wgpu::TextureFormat::Rg8Unorm]
        .into_iter()
        .enumerate()
        .map(|(index, format)| {
            let (width, height) = FORMAT.plane_size(index, width, height);
            device.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("decoder plane"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        })
        .collect()
}
