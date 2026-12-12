use wgpu::{Device, Queue, TextureFormat};
use zelazo_layout::Rect;
use zelazo_raster_cpu::TurnedPictures;
use zelazo_scene::{Assets, DisplayList};
use zelazo_text::SharedText;
use zelazo_theme::Color;

use super::atlas::Atlas;
use super::backdrop::with_quads;
use super::batch::{Batch, batches};
use super::big_glyphs::BigGlyphs;
use super::blur::Backdrops;
use super::frame::{FrameResources, write_glyph};
use super::instances::kept::{Changed, KeptQuads};
use super::instances::{AtlasFull, Instance, Quads, background_quad};
use super::media::Media;
use super::shapes::PolygonCache;
use super::{FIRST_ATLAS_SIDE, INITIAL_INSTANCES, MAX_ATLAS_SIDE, MAX_UPLOADS, SceneFrameStats};
use crate::rects::PixelRect;

const INSTANCE_BYTES: u64 = size_of::<Instance>() as u64;

/// Renders display lists on the GPU. Rounded boxes, borders and shadows are distance fields evaluated per pixel,
/// text comes from an atlas of glyphs rasterized on first use. The CPU renderer stays the reference: this one is
/// checked against it with a tolerance.
pub struct SceneRenderer {
    pipeline: wgpu::RenderPipeline,
    /// The same program writing its color as it is: the background of a repainted region replaces what was there.
    replacing: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    globals: wgpu::Buffer,
    atlas_texture: wgpu::Texture,
    atlas: Atlas,
    largest_atlas: u32,
    /// What the atlas and the globals are bound with, for the bind group of a grown atlas.
    scene_layout: wgpu::BindGroupLayout,
    buffer: wgpu::Buffer,
    capacity: usize,
    quads: Quads,
    /// What the quads were built from, and what of them the buffer on the GPU holds.
    kept: KeptQuads,
    fonts: (usize, usize),
    batches: Vec<Batch>,
    media: Media,
    backdrops: Backdrops,
    polygons: PolygonCache,
    big_glyphs: BigGlyphs,
    turned: TurnedPictures,
    text: SharedText,
    background: Color,
}

/// An empty glyph atlas of `side` pixels and the bind group that shows it to the program with the globals.
fn atlas_parts(
    device: &Device,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    side: u32,
) -> (wgpu::Texture, wgpu::BindGroup) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("zelazo glyph atlas"),
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("zelazo scene"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view),
            },
        ],
    });
    (texture, bind_group)
}

fn instance_buffer(device: &Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("zelazo scene instances"),
        size: capacity as u64 * INSTANCE_BYTES,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl SceneRenderer {
    /// `target_format` is what `draw` renders into; it must not be an sRGB format, because the colors of a display
    /// list are already encoded for the display and are blended as they are, like the CPU renderer does.
    pub fn new(device: &Device, target_format: TextureFormat, text: SharedText) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("zelazo scene"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let media = Media::new(device);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("zelazo scene"),
            bind_group_layouts: &[Some(&layout), Some(media.layout())],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("zelazo scene"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4,
            6 => Float32x4
        ];
        let pipeline_with = |blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("zelazo scene"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: INSTANCE_BYTES,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &attributes,
                    })],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target_format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline = pipeline_with(Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING));
        let replacing = pipeline_with(None);
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("zelazo scene globals"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (atlas_texture, bind_group) = atlas_parts(device, &layout, &globals, FIRST_ATLAS_SIDE);
        Self {
            pipeline,
            replacing,
            bind_group,
            globals,
            atlas_texture,
            atlas: Atlas::new(FIRST_ATLAS_SIDE),
            largest_atlas: MAX_ATLAS_SIDE.min(device.limits().max_texture_dimension_2d),
            scene_layout: layout,
            buffer: instance_buffer(device, INITIAL_INSTANCES),
            capacity: INITIAL_INSTANCES,
            quads: Quads::default(),
            kept: KeptQuads::default(),
            fonts: (0, 0),
            batches: Vec::new(),
            media,
            backdrops: Backdrops::new(device, target_format),
            polygons: PolygonCache::default(),
            big_glyphs: BigGlyphs::default(),
            turned: TurnedPictures::new(text.clone()),
            text,
            background: Color::rgb(0, 0, 0),
        }
    }

    /// Turns `list` into what `draw` needs for a target of `size` pixels: quads in a buffer, new glyphs in the atlas,
    /// new or changed images in their textures.
    pub fn prepare(
        &mut self,
        device: &Device,
        queue: &Queue,
        list: &DisplayList,
        assets: &dyn Assets,
        size: (u32, u32),
        background: Color,
    ) -> SceneFrameStats {
        self.background = background;
        let window = Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32);
        let mut stats = SceneFrameStats::default();
        self.media.begin_frame();
        self.polygons.begin_frame();
        self.big_glyphs.begin_frame();
        self.turned.begin_frame();
        // Other fonts shape the same text into other glyphs.
        let fonts = (self.text.id(), self.text.with(|engine| engine.fonts_revision()));
        if fonts != self.fonts {
            self.fonts = fonts;
            self.kept.forget();
        }
        let ahead = self.atlas.rasterize_ahead(list, window, &self.text);
        stats.glyphs_rasterized += ahead.len();
        for (slot, bitmap) in ahead {
            write_glyph(queue, &self.atlas_texture, slot, &bitmap);
        }
        let mut changed = Changed::All;
        let mut backdrops;
        let (mut last_round, mut failed) = (false, false);
        loop {
            self.atlas.begin_round(self.kept.is_empty());
            let mut resources = FrameResources {
                device,
                queue,
                atlas: &mut self.atlas,
                atlas_texture: &self.atlas_texture,
                media: &mut self.media,
                polygons: &mut self.polygons,
                big_glyphs: &mut self.big_glyphs,
                turned: &mut self.turned,
                assets,
                last_round,
                rasterized: 0,
                dropped: false,
                backdrops: Vec::new(),
            };
            let built = self
                .kept
                .update(list, window, &self.text, &mut resources, &mut self.quads);
            stats.glyphs_rasterized += resources.rasterized;
            backdrops = resources.backdrops;
            // A frame that lost glyphs is not one to build the next from: that one tries the atlas again.
            let dropped = resources.dropped;
            match built {
                Ok((built, ranges)) => {
                    (stats.drawn, stats.skipped, stats.glyphs) = (built.drawn, built.skipped, built.glyphs);
                    stats.missing_media = built.missing_media;
                    // Whatever a failed round wrote into the quads, the buffer does not have.
                    if !failed {
                        changed = ranges;
                    }
                    if dropped {
                        self.kept.forget();
                    }
                    break;
                }
                // The last round drops the glyphs that do not fit instead.
                Err(AtlasFull) if last_round => break,
                Err(AtlasFull) => {
                    failed = true;
                    // A round with quads kept from before cannot tell which glyphs are drawn: the next builds all.
                    let complete = self.atlas.round_is_complete();
                    self.kept.forget();
                    if complete && !self.grow_atlas(device) {
                        self.atlas.clear();
                        stats.atlas_resets += 1;
                        last_round = true;
                    }
                }
            }
        }
        stats.atlas_side = self.atlas.side;
        stats.atlas_evicted = self.atlas.take_evicted();
        self.media.finish(queue);
        let jobs = with_quads(backdrops, &self.quads.textured);
        self.backdrops.prepare(device, &self.media, jobs, size);
        self.batches = batches(&self.quads);
        // One more than the frame's quads: the background quad sits after them.
        if self.quads.instances.len() >= self.capacity {
            self.capacity = (self.quads.instances.len() + 1).next_power_of_two();
            self.buffer = instance_buffer(device, self.capacity);
            changed = Changed::All;
        }
        let instances = &self.quads.instances;
        let bytes: &[u8] = bytemuck::cast_slice(instances);
        stats.instance_bytes = match &changed {
            Changed::Ranges(ranges) if ranges.len() <= MAX_UPLOADS => {
                let mut sent = 0;
                for range in ranges {
                    let part = instances
                        .get(range.start as usize..range.end as usize)
                        .unwrap_or_default();
                    let part: &[u8] = bytemuck::cast_slice(part);
                    queue.write_buffer(&self.buffer, u64::from(range.start) * INSTANCE_BYTES, part);
                    sent += part.len();
                }
                sent
            }
            Changed::Ranges(ranges) => {
                // Too many pieces: everything from the first to the last of them in one.
                let first = ranges.first().map_or(0, |range| range.start as usize);
                let last = ranges.last().map_or(0, |range| range.end as usize);
                let part: &[u8] = bytemuck::cast_slice(instances.get(first..last).unwrap_or_default());
                queue.write_buffer(&self.buffer, first as u64 * INSTANCE_BYTES, part);
                part.len()
            }
            Changed::All => {
                queue.write_buffer(&self.buffer, 0, bytes);
                bytes.len()
            }
        };
        queue.write_buffer(
            &self.buffer,
            bytes.len() as u64,
            bytemuck::bytes_of(&background_quad(window, background)),
        );
        queue.write_buffer(
            &self.globals,
            0,
            bytemuck::cast_slice(&[size.0 as f32, size.1 as f32, 0.0, 0.0]),
        );
        stats.instances = self.quads.instances.len();
        stats.draw_calls = self.batches.len();
        stats.textures = self.media.len();
        stats.texture_uploads = self.media.stats.uploads;
        stats.texture_bytes = self.media.stats.uploaded_bytes;
        stats.imported_frames = self.media.stats.imported;
        stats.atlas_glyphs = self.atlas.len();
        stats
    }

    /// Clears `view` to the background and draws what `prepare` set up.
    pub fn draw(&self, encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView) {
        let channel = |value: u8| f64::from(value) / 255.0;
        let clear = wgpu::Color {
            r: channel(self.background.r),
            g: channel(self.background.g),
            b: channel(self.background.b),
            a: channel(self.background.a),
        };
        self.draw_backdrops(encoder);
        let mut pass = Self::pass(encoder, view, wgpu::LoadOp::Clear(clear));
        self.draw_batches(&mut pass);
    }

    /// What lies under each backdrop, then its blur, before the quads that show them.
    fn draw_backdrops(&self, encoder: &mut wgpu::CommandEncoder) {
        let Some(under) = self.backdrops.under() else {
            return;
        };
        let channel = |value: u8| f64::from(value) / 255.0;
        let clear = wgpu::Color {
            r: channel(self.background.r),
            g: channel(self.background.g),
            b: channel(self.background.b),
            a: channel(self.background.a),
        };
        for (index, job) in self.backdrops.jobs().enumerate() {
            {
                let mut pass = Self::pass(encoder, under, wgpu::LoadOp::Clear(clear));
                let read = job.read(self.backdrops.size());
                pass.set_scissor_rect(read.x, read.y, read.width, read.height);
                self.draw_quads(&mut pass, 0..job.quad);
            }
            self.backdrops.blur(encoder, index);
        }
    }

    /// The quads in `range`, in the draw calls of their batches.
    fn draw_quads(&self, pass: &mut wgpu::RenderPass<'_>, range: std::ops::Range<u32>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, self.buffer.slice(..));
        for batch in &self.batches {
            let quads = batch.quads.start.max(range.start)..batch.quads.end.min(range.end);
            if !quads.is_empty() {
                pass.set_bind_group(1, self.bind_group_of(batch.texture), &[]);
                pass.draw(0..6, quads);
            }
        }
    }

    /// A glyph atlas of twice the side, empty, unless the atlas is as large as it may be.
    fn grow_atlas(&mut self, device: &Device) -> bool {
        let side = self.atlas.side * 2;
        if side > self.largest_atlas {
            return false;
        }
        (self.atlas_texture, self.bind_group) = atlas_parts(device, &self.scene_layout, &self.globals, side);
        self.atlas = Atlas::new(side);
        true
    }

    fn bind_group_of(&self, texture: Option<u32>) -> &wgpu::BindGroup {
        texture
            .and_then(|texture| self.backdrops.bind_group(texture))
            .unwrap_or_else(|| self.media.bind_group(texture))
    }

    /// Paints only `regions` of a `view` that still holds the frame before: the background and then every quad,
    /// cut to each region. The rest of the view is not touched. `regions` must cover everything that changed.
    pub fn draw_regions(&self, encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, regions: &[PixelRect]) {
        let Ok(quads) = u32::try_from(self.quads.instances.len()) else {
            return;
        };
        self.draw_backdrops(encoder);
        let mut pass = Self::pass(encoder, view, wgpu::LoadOp::Load);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, self.buffer.slice(..));
        for region in regions {
            if region.width == 0 || region.height == 0 {
                continue;
            }
            pass.set_scissor_rect(region.x, region.y, region.width, region.height);
            pass.set_pipeline(&self.replacing);
            pass.set_bind_group(1, self.media.bind_group(None), &[]);
            pass.draw(0..6, quads..quads + 1);
            pass.set_pipeline(&self.pipeline);
            for batch in &self.batches {
                pass.set_bind_group(1, self.bind_group_of(batch.texture), &[]);
                pass.draw(0..6, batch.quads.clone());
            }
        }
    }

    /// Draws what `prepare` set up over what `view` already shows.
    pub fn draw_over(&self, encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView) {
        self.draw_backdrops(encoder);
        let mut pass = Self::pass(encoder, view, wgpu::LoadOp::Load);
        self.draw_batches(&mut pass);
    }

    fn draw_batches(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.batches.is_empty() {
            return;
        }
        self.draw_quads(pass, 0..u32::MAX);
    }

    fn pass<'a>(
        encoder: &'a mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        load: wgpu::LoadOp<wgpu::Color>,
    ) -> wgpu::RenderPass<'a> {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("zelazo scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        })
    }
}
