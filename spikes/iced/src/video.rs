use crate::app::Message;
use bytes::Bytes;
use iced::widget::shader;
use iced::wgpu;
use iced::widget::{column, container, image, row, stack, text};
use iced::{Color, ContentFit, Element, Length, Rectangle, mouse};
use spike_common::{Args, FrameRing, StreamHandle};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Path {
    Handle,
    Shader,
}

pub struct Video {
    streams: Vec<StreamHandle>,
    seq: Vec<u64>,
    frames: Vec<Arc<[u8]>>,
    handles: Vec<Option<image::Handle>>,
    counts: Vec<u32>,
    fps: Vec<f32>,
    window_start: Instant,
    w: u32,
    h: u32,
    pub path: Path,
}

impl Video {
    pub fn new(args: &Args, path: Path) -> Self {
        let ring = FrameRing::generate(args.width, args.height);
        let n = args.streams;
        Self {
            streams: (0..n).map(|i| StreamHandle::spawn(ring.clone(), args.fps, i)).collect(),
            seq: vec![0; n],
            frames: vec![ring.frames[0].clone(); n],
            handles: vec![None; n],
            counts: vec![0; n],
            fps: vec![0.0; n],
            window_start: Instant::now(),
            w: args.width,
            h: args.height,
            path,
        }
    }

    pub fn produced(&self) -> Vec<u64> {
        self.streams.iter().map(StreamHandle::produced).collect()
    }

    pub fn poll(&mut self) {
        for (i, s) in self.streams.iter().enumerate() {
            let (seq, frame) = s.latest();
            if seq == self.seq[i] {
                continue;
            }
            self.seq[i] = seq;
            self.counts[i] += 1;
            if self.path == Path::Handle {
                self.handles[i] = Some(image::Handle::from_rgba(self.w, self.h, Bytes::from_owner(frame)));
            } else {
                self.frames[i] = frame;
            }
            crate::probe::rec(|r| r.presented(i));
        }
        let dt = self.window_start.elapsed().as_secs_f32();
        if dt >= 1.0 {
            for (f, c) in self.fps.iter_mut().zip(self.counts.iter_mut()) {
                *f = *c as f32 / dt;
                *c = 0;
            }
            self.window_start = Instant::now();
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let n = self.streams.len();
        let cols = (n as f32).sqrt().ceil() as usize;
        let mut rows = column![].spacing(2).width(Length::Fill).height(Length::Fill);
        for chunk in (0..n).collect::<Vec<_>>().chunks(cols) {
            let mut r = row![].spacing(2).width(Length::Fill).height(Length::Fill);
            for &i in chunk {
                r = r.push(self.tile(i));
            }
            rows = rows.push(r);
        }
        rows.into()
    }

    fn tile(&self, i: usize) -> Element<'_, Message> {
        let content: Element<'_, Message> = match (self.path, &self.handles[i]) {
            (Path::Handle, Some(h)) => image(h.clone()).width(Length::Fill).height(Length::Fill).content_fit(ContentFit::Contain).into(),
            (Path::Handle, None) => container("").into(),
            (Path::Shader, _) => shader(Tile { id: i, seq: self.seq[i], w: self.w, h: self.h, frame: self.frames[i].clone() })
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
        };
        let label = container(text(format!("s{i} {:.1} fps", self.fps[i])).size(14).color(Color::WHITE))
            .padding(3)
            .style(|_| container::background(Color::from_rgba(0.0, 0.0, 0.0, 0.6)));
        stack![content, label].width(Length::Fill).height(Length::Fill).into()
    }
}

#[derive(Debug)]
struct Tile {
    id: usize,
    seq: u64,
    w: u32,
    h: u32,
    frame: Arc<[u8]>,
}

impl shader::Program<Message> for Tile {
    type State = ();
    type Primitive = TilePrimitive;

    fn draw(&self, _state: &(), _cursor: mouse::Cursor, _bounds: Rectangle) -> TilePrimitive {
        TilePrimitive { id: self.id, seq: self.seq, w: self.w, h: self.h, frame: self.frame.clone() }
    }
}

#[derive(Debug)]
pub struct TilePrimitive {
    id: usize,
    seq: u64,
    w: u32,
    h: u32,
    frame: Arc<[u8]>,
}

struct Gpu {
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    seq: u64,
}

pub struct TilePipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    tiles: HashMap<usize, Gpu>,
}

const WGSL: &str = "
struct Out { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@builtin(vertex_index) i: u32) -> Out {
    var p = array<vec2<f32>, 4>(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0), vec2(1.0, 1.0));
    var o: Out;
    o.pos = vec4(p[i], 0.0, 1.0);
    o.uv = vec2((p[i].x + 1.0) / 2.0, (1.0 - p[i].y) / 2.0);
    return o;
}
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;
@fragment fn fs(i: Out) -> @location(0) vec4<f32> { return textureSample(tex, smp, i.uv); }
";

impl shader::Pipeline for TilePipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(WGSL.into()) });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&pl),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        Self { pipeline, layout, sampler, tiles: HashMap::new() }
    }
}

impl shader::Primitive for TilePrimitive {
    type Pipeline = TilePipeline;

    fn prepare(&self, p: &mut TilePipeline, device: &wgpu::Device, queue: &wgpu::Queue, _bounds: &Rectangle, _viewport: &shader::Viewport) {
        let size = wgpu::Extent3d { width: self.w, height: self.h, depth_or_array_layers: 1 };
        let gpu = p.tiles.entry(self.id).or_insert_with(|| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &p.layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&p.sampler) }],
            });
            Gpu { texture, bind_group, seq: u64::MAX }
        });
        if gpu.seq != self.seq {
            gpu.seq = self.seq;
            queue.write_texture(
                gpu.texture.as_image_copy(),
                &self.frame,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.w * 4), rows_per_image: Some(self.h) },
                size,
            );
        }
    }

    fn draw(&self, p: &TilePipeline, pass: &mut wgpu::RenderPass<'_>) -> bool {
        let Some(gpu) = p.tiles.get(&self.id) else { return false };
        pass.set_pipeline(&p.pipeline);
        pass.set_bind_group(0, &gpu.bind_group, &[]);
        pass.draw(0..4, 0..1);
        true
    }
}
