use wgpu::{Device, Queue, TextureFormat};

use crate::error::GpuError;

/// A texture to render into when there is no window: tests and GPU screenshots.
pub struct OffscreenTarget {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub width: u32,
    pub height: u32,
}

impl OffscreenTarget {
    pub const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

    pub fn new(device: &Device, width: u32, height: u32) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("zelazo offscreen"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Self::FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            texture,
            view,
            width,
            height,
        }
    }
}

/// The pixels of an offscreen target as tightly packed RGBA rows.
pub fn read_pixels(device: &Device, queue: &Queue, target: &OffscreenTarget) -> Result<Vec<u8>, GpuError> {
    read_texture(device, queue, &target.texture)
}

/// The texels of a texture that allows `COPY_SRC`, as tightly packed RGBA rows of a byte per channel. A window
/// surface can be BGRA, 10 bit or half float; those are converted, as a screenshot holds display-encoded bytes.
pub(crate) fn read_texture(device: &Device, queue: &Queue, texture: &wgpu::Texture) -> Result<Vec<u8>, GpuError> {
    let format = texture.format();
    let texel = Texel::of(format).ok_or_else(|| GpuError::Readback(format!("pixels of {format:?} cannot be read")))?;
    let (width, height) = (texture.width(), texture.height());
    let padded = (width * texel.bytes()).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("zelazo readback"),
        size: u64::from(padded) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    let (sender, receiver) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| {
        // The receiver lives until the poll below returns, a failed send only means nobody waits any more.
        drop(sender.send(result));
    });
    // A page cannot wait for the promise that maps the buffer: its own event loop settles it.
    if cfg!(target_family = "wasm") {
        return Err(GpuError::Readback(
            "a browser cannot read the GPU back synchronously".to_owned(),
        ));
    }
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|error| GpuError::Readback(error.to_string()))?;
    receiver
        .recv()
        .map_err(|error| GpuError::Readback(error.to_string()))?
        .map_err(|error| GpuError::Readback(error.to_string()))?;
    let mapped = buffer
        .slice(..)
        .get_mapped_range()
        .map_err(|error| GpuError::Readback(error.to_string()))?;
    let row = width as usize * texel.bytes() as usize;
    let mut pixels = Vec::with_capacity(width as usize * 4 * height as usize);
    for line in mapped.chunks(padded as usize).take(height as usize) {
        let texels = line
            .get(..row)
            .ok_or_else(|| GpuError::Readback(format!("a row of {} bytes is shorter than {row}", line.len())))?;
        texel.to_rgba8(texels, &mut pixels);
    }
    Ok(pixels)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Texel {
    Rgba8,
    Bgra8,
    Rgb10A2,
    Rgba16Float,
}

impl Texel {
    const fn of(format: TextureFormat) -> Option<Self> {
        match format {
            TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb => Some(Self::Rgba8),
            TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb => Some(Self::Bgra8),
            TextureFormat::Rgb10a2Unorm => Some(Self::Rgb10A2),
            TextureFormat::Rgba16Float => Some(Self::Rgba16Float),
            _ => None,
        }
    }

    const fn bytes(self) -> u32 {
        match self {
            Self::Rgba8 | Self::Bgra8 | Self::Rgb10A2 => 4,
            Self::Rgba16Float => 8,
        }
    }

    fn to_rgba8(self, row: &[u8], out: &mut Vec<u8>) {
        match self {
            Self::Rgba8 => out.extend_from_slice(row),
            Self::Bgra8 => {
                for &[b, g, r, a] in row.as_chunks::<4>().0 {
                    out.extend_from_slice(&[r, g, b, a]);
                }
            }
            Self::Rgb10A2 => {
                for texel in row.as_chunks::<4>().0 {
                    let bits = u32::from_le_bytes(*texel);
                    let channel = |shift: u32| unorm_to_u8((bits >> shift) & 0x3ff, 0x3ff);
                    out.extend_from_slice(&[channel(0), channel(10), channel(20), unorm_to_u8(bits >> 30, 3)]);
                }
            }
            Self::Rgba16Float => {
                for texel in row.as_chunks::<8>().0 {
                    for half in texel.as_chunks::<2>().0 {
                        let value = f16_to_f32(u16::from_le_bytes(*half));
                        out.push((value.clamp(0.0, 1.0) * 255.0).round() as u8);
                    }
                }
            }
        }
    }
}

fn unorm_to_u8(value: u32, max: u32) -> u8 {
    ((value * 255 + max / 2) / max) as u8
}

fn f16_to_f32(bits: u16) -> f32 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exponent = i32::from((bits >> 10) & 0x1f);
    let mantissa = f32::from(bits & 0x3ff);
    match exponent {
        0 => sign * mantissa * 2f32.powi(-24),
        0x1f if mantissa == 0.0 => sign * f32::INFINITY,
        0x1f => f32::NAN,
        _ => sign * (1.0 + mantissa / 1024.0) * 2f32.powi(exponent - 15),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_floats_convert_exactly() {
        assert_eq!(f16_to_f32(0x0000), 0.0);
        assert_eq!(f16_to_f32(0x3c00), 1.0);
        assert_eq!(f16_to_f32(0x3800), 0.5);
        assert_eq!(f16_to_f32(0xc000), -2.0);
        assert_eq!(f16_to_f32(0x0001), 2f32.powi(-24));
        assert_eq!(f16_to_f32(0x7c00), f32::INFINITY);
        assert!(f16_to_f32(0x7e00).is_nan());
    }

    #[test]
    fn every_surface_format_reads_as_rgba_bytes() {
        let mut out = Vec::new();
        Texel::Bgra8.to_rgba8(&[3, 2, 1, 4], &mut out);
        assert_eq!(out, [1, 2, 3, 4]);

        out.clear();
        let packed: u32 = 0x3ff | (0x200 << 10) | (3 << 30);
        Texel::Rgb10A2.to_rgba8(&packed.to_le_bytes(), &mut out);
        assert_eq!(out, [255, 128, 0, 255]);

        out.clear();
        let halves = [0x3c00u16, 0x3800, 0xbc00, 0x4000];
        let bytes: Vec<u8> = halves.iter().flat_map(|half| half.to_le_bytes()).collect();
        Texel::Rgba16Float.to_rgba8(&bytes, &mut out);
        assert_eq!(out, [255, 128, 0, 255]);
    }

    #[test]
    fn only_formats_it_converts_are_read() {
        assert_eq!(Texel::of(TextureFormat::Rgba16Float).map(Texel::bytes), Some(8));
        assert_eq!(Texel::of(TextureFormat::Bgra8UnormSrgb), Some(Texel::Bgra8));
        assert_eq!(Texel::of(TextureFormat::Rgba32Float), None);
    }
}
