use wgpu::{Device, Queue};
use zelazo_ir::Sampling;
use zelazo_scene::ImageLevels;
use zelazo_video::{PixelFormat, VideoFrame};

use super::{
    pixels::{MediaKind, MediaStats, Origin, Pixels, UNDRAWN_BUDGET, kept, level_of, leveled, premultiplied},
    yuv::{YuvConverter, YuvPlanes},
};
use crate::native::WgpuPlanes;

struct Entry {
    kind: MediaKind,
    source: String,
    sampling: Sampling,
    level: u32,
    /// The pixels of the source the texture was made of (the image itself for a level of it).
    origin: Origin,
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    /// Plane textures of a YUV stream.
    planes: Option<YuvPlanes>,
    used: u64,
}

impl Entry {
    /// When it was last drawn and what it holds, for choosing which textures stay.
    fn lru(&self) -> (u64, usize) {
        let bytes = u64::from(self.texture.width()) * u64::from(self.texture.height()) * 4;
        (self.used, usize::try_from(bytes).unwrap_or(usize::MAX))
    }
}

/// One texture per image, video or canvas source. A texture lives while its source is drawn, and after that while
/// it fits in `UNDRAWN_BUDGET`; a new frame of the same size is written into it, so a playing video allocates
/// nothing.
pub(crate) struct Media {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    nearest: wgpu::Sampler,
    blank: wgpu::BindGroup,
    entries: Vec<Entry>,
    levels: ImageLevels,
    frame: u64,
    max_side: u32,
    yuv: YuvConverter,
    /// Conversions of YUV frames recorded for this frame, submitted before it is drawn.
    conversions: Option<wgpu::CommandEncoder>,
    pub stats: MediaStats,
}

fn texture_for(device: &Device, width: u32, height: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("zelazo media"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn bind(
    device: &Device,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    texture: &wgpu::Texture,
) -> wgpu::BindGroup {
    bind_view(
        device,
        layout,
        sampler,
        &texture.create_view(&wgpu::TextureViewDescriptor::default()),
    )
}

fn bind_view(
    device: &Device,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("zelazo media"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

impl Media {
    pub fn new(device: &Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("zelazo media"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("zelazo media"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let nearest = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("zelazo media nearest"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..wgpu::SamplerDescriptor::default()
        });
        let blank = bind(device, &layout, &sampler, &texture_for(device, 1, 1));
        Self {
            layout,
            sampler,
            nearest,
            blank,
            entries: Vec::new(),
            levels: ImageLevels::default(),
            frame: 0,
            max_side: device.limits().max_texture_dimension_2d,
            yuv: YuvConverter::new(device),
            conversions: None,
            stats: MediaStats::default(),
        }
    }

    pub fn layout(&self) -> &wgpu::BindGroupLayout {
        &self.layout
    }

    /// What a quad binds to show `view`, sampled as a picture.
    pub fn bind(&self, device: &Device, view: &wgpu::TextureView) -> wgpu::BindGroup {
        bind_view(device, &self.layout, &self.sampler, view)
    }

    /// Starts a frame: of the textures the frame before did not draw, those beyond `UNDRAWN_BUDGET` are freed.
    pub fn begin_frame(&mut self) {
        let sizes: Vec<(u64, usize)> = self.entries.iter().map(Entry::lru).collect();
        let mut keep = kept(&sizes, self.frame, UNDRAWN_BUDGET).into_iter();
        self.entries.retain(|_| keep.next().unwrap_or(false));
        self.levels.next_pass();
        self.frame += 1;
        self.stats = MediaStats::default();
    }

    /// The texture holding `pixels`, uploaded when it is not there yet; `None` for pixels a texture cannot hold.
    pub fn texture(
        &mut self,
        (device, queue): (&Device, &Queue),
        (kind, source, sampling): (MediaKind, &str, Sampling),
        drawn: (f32, f32),
        pixels: &Pixels,
    ) -> Option<u32> {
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
        let (width, height) = pixels.level_size(level);
        if !pixels.usable() || width > self.max_side || height > self.max_side {
            return None;
        }
        let sampler = match sampling {
            Sampling::Linear => &self.sampler,
            Sampling::Nearest => &self.nearest,
        };
        let index = match found {
            Some(index) => {
                let entry = self.entries.get_mut(index)?;
                entry.used = self.frame;
                if (entry.texture.width(), entry.texture.height()) != (width, height) {
                    entry.texture = texture_for(device, width, height);
                    entry.bind_group = bind(device, &self.layout, sampler, &entry.texture);
                }
                entry.origin = origin.origin();
                index
            }
            None => {
                let texture = texture_for(device, width, height);
                self.entries.push(Entry {
                    kind,
                    source: source.to_owned(),
                    sampling,
                    level,
                    origin: origin.origin(),
                    bind_group: bind(device, &self.layout, sampler, &texture),
                    texture,
                    planes: None,
                    used: self.frame,
                });
                self.entries.len() - 1
            }
        };
        let bytes = self.upload(device, queue, (index, level), pixels)?;
        self.stats.uploads += 1;
        self.stats.uploaded_bytes += bytes;
        u32::try_from(index).ok()
    }

    fn upload(
        &mut self,
        device: &Device,
        queue: &Queue,
        (index, level): (usize, u32),
        pixels: &Pixels,
    ) -> Option<usize> {
        let entry = self.entries.get_mut(index)?;
        let imported = match pixels {
            Pixels::Video(frame) => native_planes(frame)
                .map(|native| native.textures().to_vec())
                .or_else(|| super::dmabuf::import(device, frame))
                .map(|textures| (frame, textures)),
            Pixels::Image(_) => None,
        };
        if let Some((frame, textures)) = imported {
            let encoder = self.conversions.get_or_insert_with(|| {
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("zelazo yuv"),
                })
            });
            match textures.as_slice() {
                [rgba] if frame.format() == PixelFormat::Rgba8 => {
                    encoder.copy_texture_to_texture(rgba.as_image_copy(), entry.texture.as_image_copy(), rgba.size());
                }
                planes => self
                    .yuv
                    .convert_imported(device, encoder, (planes, frame, level), &entry.texture),
            }
            entry.planes = None;
            self.stats.imported += 1;
            return Some(0);
        }
        let (width, height, data) = match pixels {
            Pixels::Image(image) => (image.width, image.height, image.data.as_slice()),
            Pixels::Video(frame) if frame.format() == PixelFormat::Rgba8 => {
                let (width, height) = frame.displayed_size();
                (width, height, frame.rgba8())
            }
            Pixels::Video(frame) => {
                let planes = self.yuv.planes_for(device, entry.planes.take(), frame);
                let encoder = self.conversions.get_or_insert_with(|| {
                    device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("zelazo yuv"),
                    })
                });
                let bytes = self
                    .yuv
                    .convert(queue, encoder, (&planes, frame, level), &entry.texture);
                entry.planes = Some(planes);
                return Some(bytes);
            }
        };
        let pixels = premultiplied(data);
        queue.write_texture(
            entry.texture.as_image_copy(),
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        Some(pixels.len())
    }

    /// Submits the YUV conversions of this frame, so the textures are ready before anything samples them.
    pub fn finish(&mut self, queue: &Queue) {
        if let Some(encoder) = self.conversions.take() {
            queue.submit([encoder.finish()]);
        }
    }

    /// What a batch binds: its texture, or a blank one for a batch without media.
    pub fn bind_group(&self, texture: Option<u32>) -> &wgpu::BindGroup {
        texture
            .and_then(|index| self.entries.get(index as usize))
            .map_or(&self.blank, |entry| &entry.bind_group)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

/// The decoder's own textures of a frame in a GPU surface, when they fit it.
fn native_planes(frame: &VideoFrame) -> Option<&WgpuPlanes> {
    let planes = frame.surface()?.native()?.downcast_ref::<WgpuPlanes>()?;
    // An RGBA texture is copied as it is, so a turned one is taken from RAM.
    if frame.format() == PixelFormat::Rgba8 && !frame.orientation().is_upright() {
        return None;
    }
    planes
        .fit(frame.format(), (frame.width(), frame.height()))
        .then_some(planes)
}
