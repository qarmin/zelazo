use wgpu::{Device, Queue, TextureFormat};

use crate::{
    error::GpuError,
    rects::{PixelRect, UploadStats},
};

const SHADER: &str = "
@group(0) @binding(0) var frame: texture_2d<f32>;

@vertex fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

@fragment fn fs(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(frame, vec2<i32>(position.xy), 0);
}
";

struct Target {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
    size: (u32, u32),
}

/// Shows frames painted on the CPU: one texture of the window size that lives as long as the size does, updated
/// with the damaged regions only and copied to the surface pixel for pixel.
pub struct FramePresenter {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    source_format: TextureFormat,
    target: Option<Target>,
}

impl FramePresenter {
    /// `surface_format` is the format of what `draw` renders into.
    pub fn new(device: &Device, surface_format: TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("zelazo frame"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("zelazo frame"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("zelazo frame"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("zelazo frame"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(surface_format.into())],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        // The frame holds display-encoded bytes. An sRGB surface encodes what the shader returns, so the texture
        // must decode on read for the bytes to arrive unchanged.
        let source_format = if surface_format.has_srgb_suffix() {
            TextureFormat::Rgba8UnormSrgb
        } else {
            TextureFormat::Rgba8Unorm
        };
        Self {
            pipeline,
            layout,
            source_format,
            target: None,
        }
    }

    /// A presenter whose frame texture has the format of the surface itself, for a renderer that draws into
    /// `canvas`: such a frame can also be copied to the surface without a render pass (`copy_to`).
    pub fn for_canvas(device: &Device, surface_format: TextureFormat) -> Self {
        Self {
            source_format: surface_format,
            ..Self::new(device, surface_format)
        }
    }

    /// Copies the whole frame into `surface`, a texture of the same size and format that allows `COPY_DST`.
    /// Returns false when there is no frame of that size and format to copy.
    pub fn copy_to(&self, encoder: &mut wgpu::CommandEncoder, surface: &wgpu::Texture) -> bool {
        let Some(target) = self.target.as_ref().filter(|target| {
            target.size == (surface.width(), surface.height()) && surface.format() == self.source_format
        }) else {
            return false;
        };
        encoder.copy_texture_to_texture(
            target.texture.as_image_copy(),
            surface.as_image_copy(),
            wgpu::Extent3d {
                width: target.size.0,
                height: target.size.1,
                depth_or_array_layers: 1,
            },
        );
        true
    }

    fn create_target(&self, device: &Device, size: (u32, u32)) -> Target {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("zelazo frame"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.source_format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("zelazo frame"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        Target {
            texture,
            view,
            bind_group,
            size,
        }
    }

    /// The format of the frame texture: what a renderer drawing into `canvas` must be made for.
    pub const fn source_format(&self) -> TextureFormat {
        self.source_format
    }

    /// The frame as the window gets it, as its size and tightly packed RGBA rows: what a screenshot of the window
    /// compares with the reference frame. `None` before the first frame.
    pub fn read_pixels(&self, device: &Device, queue: &Queue) -> Result<Option<((u32, u32), Vec<u8>)>, GpuError> {
        let Some(target) = &self.target else {
            return Ok(None);
        };
        let pixels = crate::readback::read_texture(device, queue, &target.texture)?;
        Ok(Some((target.size, pixels)))
    }

    /// The frame texture as something to draw into, for a renderer that keeps its last frame and repaints parts
    /// of it. The flag says the texture is new (first use or another size) and holds nothing yet.
    pub fn canvas(&mut self, device: &Device, size: (u32, u32)) -> Option<(&wgpu::TextureView, bool)> {
        if size.0 == 0 || size.1 == 0 {
            return None;
        }
        let fresh = self.target.as_ref().is_none_or(|target| target.size != size);
        if fresh {
            self.target = Some(self.create_target(device, size));
        }
        self.target.as_ref().map(|target| (&target.view, fresh))
    }

    /// Takes a frame of tightly packed RGBA rows. `damage` lists what changed since the last upload; `None` means
    /// everything. A frame of a new size is always uploaded whole.
    pub fn upload(
        &mut self,
        device: &Device,
        queue: &Queue,
        size: (u32, u32),
        rgba: &[u8],
        damage: Option<&[PixelRect]>,
    ) -> Result<UploadStats, GpuError> {
        let (width, height) = size;
        let expected = width as usize * height as usize * 4;
        if expected == 0 || rgba.len() != expected {
            return Err(GpuError::FrameSize {
                width,
                height,
                expected,
                actual: rgba.len(),
            });
        }
        let reallocated = self.target.as_ref().is_none_or(|target| target.size != size);
        if reallocated {
            self.target = Some(self.create_target(device, size));
        }
        let Some(target) = &self.target else {
            return Ok(UploadStats::default());
        };
        let whole = [PixelRect {
            x: 0,
            y: 0,
            width,
            height,
        }];
        let regions = match damage {
            Some(regions) if !reallocated => regions,
            _ => &whole,
        };
        let mut stats = UploadStats {
            reallocated,
            ..UploadStats::default()
        };
        for region in regions {
            let (right, bottom) = (
                region.x.saturating_add(region.width),
                region.y.saturating_add(region.height),
            );
            if region.width == 0 || region.height == 0 || right > width || bottom > height {
                continue;
            }
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &target.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: region.x,
                        y: region.y,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: (u64::from(region.y) * u64::from(width) + u64::from(region.x)) * 4,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width: region.width,
                    height: region.height,
                    depth_or_array_layers: 1,
                },
            );
            stats.regions += 1;
            stats.bytes += region.width as usize * region.height as usize * 4;
        }
        Ok(stats)
    }

    /// Copies the uploaded frame onto `view`; nothing is drawn before the first upload.
    pub fn draw(&self, encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("zelazo frame"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if let Some(target) = &self.target {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &target.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_rectangle_becomes_the_pixels_it_touches() {
        let frame = (100, 50);
        let rect = |x, y, w, h| PixelRect::covering(x, y, w, h, frame);
        assert_eq!(
            rect(1.5, 2.0, 3.0, 4.25),
            Some(PixelRect {
                x: 1,
                y: 2,
                width: 4,
                height: 5
            })
        );
        assert_eq!(
            rect(-10.0, -10.0, 500.0, 500.0),
            Some(PixelRect {
                x: 0,
                y: 0,
                width: 100,
                height: 50
            })
        );
        assert_eq!(rect(200.0, 0.0, 10.0, 10.0), None);
        assert_eq!(rect(5.0, 5.0, 0.0, 10.0), None);
        assert_eq!(rect(f32::NAN, 0.0, 10.0, 10.0), None);
    }
}
