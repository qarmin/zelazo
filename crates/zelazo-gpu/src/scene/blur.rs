//! The textures and passes of the frame's backdrops on wgpu (see `backdrop.rs`).

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;
use wgpu::{Device, TextureFormat};

use super::backdrop::{BACKDROP, Job};
use super::media::Media;
use crate::rects::PixelRect;

/// The uniforms of one pass, as `Blur` in blur.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    origin: [f32; 2],
    step: [f32; 2],
    limit: [f32; 2],
    sigma: f32,
    reach: f32,
    rect: [f32; 4],
    radii: [f32; 4],
    mask: f32,
    unused: [f32; 3],
}

/// The two passes of one backdrop and the texture of its box.
#[derive(Clone)]
struct Blurred {
    job: Job,
    across: wgpu::BindGroup,
    down: wgpu::BindGroup,
    view: wgpu::TextureView,
    shown: wgpu::BindGroup,
}

/// What the quads under a backdrop are drawn into (`under`, in the target's format) and the pass across writes
/// (`across`), both the size of the window, and the frame's backdrops.
pub(crate) struct Backdrops {
    format: TextureFormat,
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    under: Option<(wgpu::TextureView, wgpu::TextureView)>,
    size: (u32, u32),
    blurred: Vec<Blurred>,
}

fn texture(device: &Device, (width, height): (u32, u32), format: TextureFormat) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("zelazo backdrop"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

impl Backdrops {
    pub fn new(device: &Device, format: TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("zelazo blur"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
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
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("zelazo blur"),
            source: wgpu::ShaderSource::Wgsl(include_str!("blur.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("zelazo blur"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("zelazo blur"),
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
                    format: TextureFormat::Rgba8Unorm,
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
        Self {
            format,
            layout,
            pipeline,
            under: None,
            size: (0, 0),
            blurred: Vec::new(),
        }
    }

    /// Sets up the passes of `jobs` for a window of `size`. The textures under them live while a frame has
    /// backdrops; a backdrop of the frame before, at the same place in the list, gives its own on.
    pub fn prepare(&mut self, device: &Device, media: &Media, jobs: Vec<Job>, size: (u32, u32)) {
        let mut before = std::mem::take(&mut self.blurred).into_iter();
        if jobs.is_empty() {
            self.under = None;
            return;
        }
        if self.size != size || self.under.is_none() {
            before = Vec::new().into_iter();
            self.size = size;
            self.under = Some((
                texture(device, size, self.format),
                texture(device, size, TextureFormat::Rgba8Unorm),
            ));
        }
        let Some((under, across)) = &self.under else {
            return;
        };
        let limit = [size.0.saturating_sub(1) as f32, size.1.saturating_sub(1) as f32];
        let bind = |source: &wgpu::TextureView, uniforms: Uniforms| {
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("zelazo blur"),
                contents: bytemuck::bytes_of(&uniforms),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("zelazo blur"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(source),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: buffer.as_entire_binding(),
                    },
                ],
            })
        };
        for job in jobs {
            let kept = before.next();
            if let Some(kept) = kept.as_ref().filter(|kept| kept.job == job) {
                self.blurred.push(kept.clone());
                continue;
            }
            let pass = Uniforms {
                origin: [0.0, 0.0],
                step: [1.0, 0.0],
                limit,
                sigma: job.sigma(),
                reach: job.reach() as f32,
                rect: [job.rect.x, job.rect.y, job.rect.width, job.rect.height],
                radii: job.radii.array(),
                mask: 0.0,
                unused: [0.0; 3],
            };
            let down = Uniforms {
                origin: [job.shown.x as f32, job.shown.y as f32],
                step: [0.0, 1.0],
                mask: 1.0,
                ..pass
            };
            let (view, shown) = match kept {
                Some(kept) if (kept.job.shown.width, kept.job.shown.height) == (job.shown.width, job.shown.height) => {
                    (kept.view, kept.shown)
                }
                _ => {
                    let view = texture(device, (job.shown.width, job.shown.height), TextureFormat::Rgba8Unorm);
                    let shown = media.bind(device, &view);
                    (view, shown)
                }
            };
            self.blurred.push(Blurred {
                job,
                across: bind(under, pass),
                down: bind(across, down),
                shown,
                view,
            });
        }
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn jobs(&self) -> impl Iterator<Item = &Job> {
        self.blurred.iter().map(|blurred| &blurred.job)
    }

    /// Where the quads under a backdrop are drawn.
    pub fn under(&self) -> Option<&wgpu::TextureView> {
        self.under.as_ref().map(|(under, _)| under)
    }

    /// What a quad showing `texture` binds, when that is a backdrop's box.
    pub fn bind_group(&self, texture: u32) -> Option<&wgpu::BindGroup> {
        let index = texture.checked_sub(BACKDROP)?;
        self.blurred.get(index as usize).map(|blurred| &blurred.shown)
    }

    /// The two passes of the backdrop at `index`, after its quads under it are drawn.
    pub fn blur(&self, encoder: &mut wgpu::CommandEncoder, index: usize) {
        let (Some(blurred), Some((_, across))) = (self.blurred.get(index), &self.under) else {
            return;
        };
        let job = &blurred.job;
        let steps = [
            (across, &blurred.across, job.across(self.size)),
            (
                &blurred.view,
                &blurred.down,
                PixelRect {
                    x: 0,
                    y: 0,
                    ..job.shown
                },
            ),
        ];
        for (target, bind_group, scissor) in steps {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("zelazo blur"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if scissor.width == 0 || scissor.height == 0 {
                continue;
            }
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, bind_group, &[]);
            pass.set_scissor_rect(scissor.x, scissor.y, scissor.width, scissor.height);
            pass.draw(0..3, 0..1);
        }
    }
}
