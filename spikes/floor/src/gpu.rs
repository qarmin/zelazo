use crate::layout::Rect;
use crate::yuv::Planes;
use wgpu::util::DeviceExt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Rgba,
    I420,
    Nv12,
}

impl Kind {
    pub fn from_env() -> Self {
        match std::env::var("FLOOR_FORMAT").as_deref() {
            Ok("i420") => Kind::I420,
            Ok("nv12") => Kind::Nv12,
            _ => Kind::Rgba,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Rgba => "rgba",
            Kind::I420 => "i420",
            Kind::Nv12 => "nv12",
        }
    }

    pub fn bytes_per_frame(self, w: u32, h: u32) -> usize {
        let px = w as usize * h as usize;
        match self {
            Kind::Rgba => px * 4,
            _ => px * 3 / 2,
        }
    }
}

/// Frames of one ring converted once up front into the layout that gets uploaded.
pub enum FrameSet {
    Rgba,
    Planar(Vec<Planes>),
    SemiPlanar(Vec<(Planes, Vec<u8>)>),
}

impl FrameSet {
    pub fn build(kind: Kind, ring: &spike_common::FrameRing) -> Self {
        let planes = || ring.frames.iter().map(|f| Planes::from_rgba(f, ring.width, ring.height));
        match kind {
            Kind::Rgba => FrameSet::Rgba,
            Kind::I420 => FrameSet::Planar(planes().collect()),
            Kind::Nv12 => FrameSet::SemiPlanar(planes().map(|p| { let uv = p.interleaved_uv(); (p, uv) }).collect()),
        }
    }
}

struct StreamGpu {
    textures: Vec<wgpu::Texture>,
    bind_group: wgpu::BindGroup,
}

pub struct Renderer {
    kind: Kind,
    pipeline: wgpu::RenderPipeline,
    streams: Vec<StreamGpu>,
    w: u32,
    h: u32,
}

const SHADER: &str = r#"
@group(0) @binding(0) var<uniform> rect: vec4<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var t0: texture_2d<f32>;
@group(0) @binding(3) var t1: texture_2d<f32>;
@group(0) @binding(4) var t2: texture_2d<f32>;

struct VO { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex fn vs(@builtin(vertex_index) i: u32) -> VO {
    let c = vec2<f32>(f32(i & 1u), f32((i >> 1u) & 1u));
    var o: VO;
    o.pos = vec4<f32>(mix(rect.xy, rect.zw, c), 0.0, 1.0);
    o.uv = c;
    return o;
}

fn yuv(y: f32, u: f32, v: f32) -> vec4<f32> {
    let c = (y - 16.0 / 255.0) * 1.164;
    return vec4<f32>(c + 1.596 * (v - 0.5), c - 0.392 * (u - 0.5) - 0.813 * (v - 0.5), c + 2.017 * (u - 0.5), 1.0);
}

@fragment fn fs_rgba(in: VO) -> @location(0) vec4<f32> {
    return textureSample(t0, samp, in.uv);
}

@fragment fn fs_i420(in: VO) -> @location(0) vec4<f32> {
    return yuv(textureSample(t0, samp, in.uv).r, textureSample(t1, samp, in.uv).r, textureSample(t2, samp, in.uv).r);
}

@fragment fn fs_nv12(in: VO) -> @location(0) vec4<f32> {
    let uv = textureSample(t1, samp, in.uv).rg;
    return yuv(textureSample(t0, samp, in.uv).r, uv.x, uv.y);
}
"#;

fn tex_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

impl Renderer {
    pub fn new(device: &wgpu::Device, target: wgpu::TextureFormat, kind: Kind, w: u32, h: u32, tiles: &[Rect], win: (u32, u32)) -> Self {
        let plane_formats: &[(wgpu::TextureFormat, u32, u32)] = match kind {
            Kind::Rgba => &[(wgpu::TextureFormat::Rgba8Unorm, 1, 1)],
            Kind::I420 => &[(wgpu::TextureFormat::R8Unorm, 1, 1), (wgpu::TextureFormat::R8Unorm, 2, 2), (wgpu::TextureFormat::R8Unorm, 2, 2)],
            Kind::Nv12 => &[(wgpu::TextureFormat::R8Unorm, 1, 1), (wgpu::TextureFormat::Rg8Unorm, 2, 2)],
        };
        let mut entries = vec![
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ];
        entries.extend((0..plane_formats.len() as u32).map(|i| tex_entry(2 + i)));
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &entries });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let fs = match kind {
            Kind::Rgba => "fs_rgba",
            Kind::I420 => "fs_i420",
            Kind::Nv12 => "fs_nv12",
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(fs),
                compilation_options: Default::default(),
                targets: &[Some(target.into())],
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let streams = tiles
            .iter()
            .map(|t| {
                let ndc = |v: u32, total: u32| v as f32 / total as f32 * 2.0 - 1.0;
                let rect = [ndc(t.x, win.0), -ndc(t.y, win.1), ndc(t.right(), win.0), -ndc(t.bottom(), win.1)];
                let ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: None,
                    contents: bytemuck::cast_slice(&rect),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
                let textures: Vec<wgpu::Texture> = plane_formats
                    .iter()
                    .map(|&(format, dx, dy)| {
                        device.create_texture(&wgpu::TextureDescriptor {
                            label: None,
                            size: wgpu::Extent3d { width: w / dx, height: h / dy, depth_or_array_layers: 1 },
                            mip_level_count: 1,
                            sample_count: 1,
                            dimension: wgpu::TextureDimension::D2,
                            format,
                            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                            view_formats: &[],
                        })
                    })
                    .collect();
                let views: Vec<_> = textures.iter().map(|t| t.create_view(&Default::default())).collect();
                let mut bg_entries = vec![
                    wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
                ];
                bg_entries.extend(views.iter().enumerate().map(|(i, v)| wgpu::BindGroupEntry { binding: 2 + i as u32, resource: wgpu::BindingResource::TextureView(v) }));
                let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &bgl, entries: &bg_entries });
                StreamGpu { textures, bind_group }
            })
            .collect();
        Self { kind, pipeline, streams, w, h }
    }

    fn write(&self, queue: &wgpu::Queue, tex: &wgpu::Texture, data: &[u8], w: u32, h: u32, bpp: u32) {
        queue.write_texture(
            tex.as_image_copy(),
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * bpp), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
    }

    /// Returns bytes handed to the driver.
    pub fn upload(&self, queue: &wgpu::Queue, stream: usize, ring_index: usize, rgba: &[u8], set: &FrameSet) -> usize {
        let t = &self.streams[stream].textures;
        let (w, h) = (self.w, self.h);
        match (self.kind, set) {
            (Kind::Rgba, _) => self.write(queue, &t[0], rgba, w, h, 4),
            (Kind::I420, FrameSet::Planar(p)) => {
                let p = &p[ring_index];
                self.write(queue, &t[0], &p.y, w, h, 1);
                self.write(queue, &t[1], &p.u, w / 2, h / 2, 1);
                self.write(queue, &t[2], &p.v, w / 2, h / 2, 1);
            }
            (Kind::Nv12, FrameSet::SemiPlanar(p)) => {
                let (p, uv) = &p[ring_index];
                self.write(queue, &t[0], &p.y, w, h, 1);
                self.write(queue, &t[1], uv, w / 2, h / 2, 2);
            }
            _ => unreachable!("frame set does not match kind"),
        }
        self.kind.bytes_per_frame(w, h)
    }

    pub fn draw(&self, encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.08, g: 0.08, b: 0.09, a: 1.0 }), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        for s in &self.streams {
            pass.set_bind_group(0, &s.bind_group, &[]);
            pass.draw(0..4, 0..1);
        }
    }
}

pub fn request_device(instance: &wgpu::Instance, surface: Option<&wgpu::Surface>) -> (wgpu::Adapter, wgpu::Device, wgpu::Queue) {
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: surface,
        ..Default::default()
    }))
    .expect("no adapter");
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("no device");
    (adapter, device, queue)
}

/// Renders into an offscreen texture and returns tightly packed RGBA8 pixels; needs no window system.
pub fn render_offscreen(device: &wgpu::Device, queue: &wgpu::Queue, renderer: &Renderer, w: u32, h: u32) -> Vec<u8> {
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let padded = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (padded * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&Default::default());
    renderer.draw(&mut enc, &target.create_view(&Default::default()));
    enc.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo { buffer: &readback, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(h) } },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    queue.submit([enc.finish()]);
    readback.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let mapped = readback.slice(..).get_mapped_range().expect("range");
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in mapped.chunks(padded as usize).take(h as usize) {
        out.extend_from_slice(&row[..(w * 4) as usize]);
    }
    out
}
