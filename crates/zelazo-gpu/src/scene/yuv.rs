use wgpu::util::DeviceExt;
use wgpu::{Device, Queue};
use zelazo_video::{Chroma, PixelFormat, VideoFrame};

/// The pipeline that turns YUV planes into RGBA; one for the renderer, shared by every stream.
pub(crate) struct YuvConverter {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

/// The plane textures of one stream, kept while its size and format stay, so a playing stream allocates nothing.
pub(crate) struct YuvPlanes {
    format: PixelFormat,
    size: (u32, u32),
    planes: Vec<wgpu::Texture>,
    params: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

fn plane_texture(device: &Device, (width, height): (u32, u32), format: wgpu::TextureFormat) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("zelazo video plane"),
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
}

fn plane_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

impl YuvConverter {
    pub fn new(device: &Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("zelazo yuv"),
            entries: &[
                plane_entry(0),
                plane_entry(1),
                plane_entry(2),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("zelazo yuv"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("zelazo yuv"),
            source: wgpu::ShaderSource::Wgsl(include_str!("yuv.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("zelazo yuv"),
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
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Self { pipeline, layout }
    }

    /// Plane textures for `frame`, reusing `planes` when they fit.
    pub fn planes_for(&self, device: &Device, planes: Option<YuvPlanes>, frame: &VideoFrame) -> YuvPlanes {
        let size = (frame.width(), frame.height());
        if let Some(planes) = planes.filter(|p| p.format == frame.format() && p.size == size) {
            return planes;
        }
        let planes = (0..frame.format().plane_count())
            .map(|index| {
                let texels = match frame.format().texel_bytes(index) {
                    1 => wgpu::TextureFormat::R8Unorm,
                    _ => wgpu::TextureFormat::Rg8Unorm,
                };
                plane_texture(device, frame.format().plane_size(index, size.0, size.1), texels)
            })
            .collect::<Vec<_>>();
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("zelazo yuv params"),
            size: PARAMS_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let views: Vec<_> = planes
            .iter()
            .map(|texture| texture.create_view(&wgpu::TextureViewDescriptor::default()))
            .collect();
        let bind_group = self.bind_group(device, &views, &params);
        YuvPlanes {
            format: frame.format(),
            size,
            planes,
            params,
            bind_group,
        }
    }

    /// Uploads the planes of `frame` and records the pass that writes level `level` of it into `target`; returns the
    /// bytes uploaded.
    pub fn convert(
        &self,
        queue: &Queue,
        encoder: &mut wgpu::CommandEncoder,
        (planes, frame, level): (&YuvPlanes, &VideoFrame, u32),
        target: &wgpu::Texture,
    ) -> usize {
        queue.write_buffer(&planes.params, 0, bytemuck::cast_slice(&params(frame, level)));
        let mut bytes = 0;
        for (texture, plane) in planes.planes.iter().zip(frame.planes()) {
            queue.write_texture(
                texture.as_image_copy(),
                plane.data(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(plane.stride() as u32),
                    rows_per_image: None,
                },
                texture.size(),
            );
            bytes += plane.row_bytes() * plane.size().1 as usize;
        }
        self.pass(encoder, &planes.bind_group, target);
        bytes
    }

    /// Records the pass that writes level `level` of `frame` into `target` from a decoder's own plane textures.
    pub fn convert_imported(
        &self,
        device: &Device,
        encoder: &mut wgpu::CommandEncoder,
        (textures, frame, level): (&[wgpu::Texture], &VideoFrame, u32),
        target: &wgpu::Texture,
    ) {
        let params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("zelazo yuv params"),
            contents: bytemuck::cast_slice(&params(frame, level)),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let views: Vec<_> = textures
            .iter()
            .map(|texture| texture.create_view(&wgpu::TextureViewDescriptor::default()))
            .collect();
        let bind_group = self.bind_group(device, &views, &params);
        self.pass(encoder, &bind_group, target);
    }

    fn pass(&self, encoder: &mut wgpu::CommandEncoder, bind_group: &wgpu::BindGroup, target: &wgpu::Texture) {
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("zelazo yuv"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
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
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Plane views at bindings 0-2 and the parameters at 3. Interleaved chroma has one view and grey none; the last
    /// one fills the empty slots, which the shader ignores.
    fn bind_group(&self, device: &Device, views: &[wgpu::TextureView], params: &wgpu::Buffer) -> wgpu::BindGroup {
        let view = |index: usize| views.get(index).or_else(|| views.last());
        let mut entries = Vec::new();
        for binding in 0..3_u32 {
            if let Some(view) = view(binding as usize) {
                entries.push(wgpu::BindGroupEntry {
                    binding,
                    resource: wgpu::BindingResource::TextureView(view),
                });
            }
        }
        entries.push(wgpu::BindGroupEntry {
            binding: 3,
            resource: params.as_entire_binding(),
        });
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("zelazo yuv"),
            layout: &self.layout,
            entries: &entries,
        })
    }
}

const PARAMS_BYTES: u64 = 80;

/// The conversion's uniform: the matrix, where the chroma is and how it is subsampled, and level `level`'s block.
fn params(frame: &VideoFrame, level: u32) -> [f32; 20] {
    let map = frame.orientation().source_map(frame.level_size(level));
    let c = frame.matrix().coefficients();
    let (across, down) = frame.format().subsampling();
    let chroma = match frame.format().chroma() {
        Chroma::Planar => 0.0,
        Chroma::Interleaved => 1.0,
        Chroma::None => 2.0,
    };
    [
        c.y_offset,
        c.y_scale,
        c.c_scale,
        c.rv,
        c.gu,
        c.gv,
        c.bu,
        chroma,
        across as f32,
        down as f32,
        map.t[0] as f32,
        map.t[1] as f32,
        map.m[0] as f32,
        map.m[1] as f32,
        map.m[2] as f32,
        map.m[3] as f32,
        (1_u32 << level) as f32,
        frame.width() as f32,
        frame.height() as f32,
        0.0,
    ]
}
