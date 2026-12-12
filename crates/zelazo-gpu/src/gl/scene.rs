//! Draws a display list with OpenGL: the quads the wgpu renderer draws, built by the same code, in one pass.

use glow::HasContext;
use zelazo_layout::Rect;
use zelazo_raster_cpu::TurnedPictures;
use zelazo_scene::{Assets, DisplayList};
use zelazo_text::SharedText;
use zelazo_theme::Color;

use super::blur::GlBackdrops;
use super::frame::GlTarget;
use super::kinds::{Class, KeptClasses, Programs, classes, runs};
use super::media::GlMedia;
use super::merge::{Draw, Span, merge, merging, unmerged};
use super::program::{CORNERS, Corners, QUAD_ATTRIBUTES};
use super::resources::{FrameResources, send_glyphs};
use super::vertices::{self, Indices, QUAD_BYTES};
use super::{GlLevel, check, enough, plain_state, texture};
use crate::error::GpuError;
use crate::rects::PixelRect;
use crate::scene::atlas::{Atlas, Bitmap, Slot};
use crate::scene::backdrop::with_quads;
use crate::scene::batch::{Batch, batches};
use crate::scene::big_glyphs::BigGlyphs;
use crate::scene::instances::kept::{Changed, KeptQuads};
use crate::scene::instances::{AtlasFull, Instance, Quads, background_quad};
use crate::scene::shapes::PolygonCache;
use crate::scene::{FIRST_ATLAS_SIDE, INITIAL_INSTANCES, MAX_ATLAS_SIDE, SceneFrameStats};

mod backdrops;
mod uploads;

use uploads::uploads;

const INSTANCE_BYTES: usize = size_of::<Instance>();
/// What the shader's attributes are called, in the order of their places: the corner, then the fields of `Instance`.
const ATTRIBUTES: [&str; 8] = [
    "a_corner",
    "a_bounds",
    "a_shape",
    "a_clip",
    "a_color",
    "a_params",
    "a_radii",
    "a_clip_radii",
];

/// Renders display lists with OpenGL, as `SceneRenderer` does with wgpu; the CPU renderer is the reference for
/// both. On `GlLevel::Gles2` the pixels are the same, each quad sent as four vertices.
pub struct GlSceneRenderer {
    level: GlLevel,
    programs: Programs,
    /// A program a frame needed could not be built; `take_refused` hands it on.
    refused: Option<GpuError>,
    corners: Corners,
    buffer: glow::Buffer,
    capacity: usize,
    atlas_texture: glow::Texture,
    atlas: Atlas,
    largest_atlas: u32,
    quads: Quads,
    /// What the quads were built from, and what of them the buffer on the GPU holds.
    kept: KeptQuads,
    fonts: (usize, usize),
    classes: KeptClasses,
    draws: Vec<Draw>,
    /// The quad count and the batches `draws` were made for, while its programs are built.
    drawn: Option<(usize, Vec<Batch>)>,
    /// Glyphs rasterized in this frame, not yet in the atlas texture.
    added: Vec<(Slot, Bitmap)>,
    indices: Indices,
    pub(super) media: GlMedia,
    backdrops: GlBackdrops,
    polygons: PolygonCache,
    big_glyphs: BigGlyphs,
    turned: TurnedPictures,
    text: SharedText,
    background: Color,
    size: (u32, u32),
}

impl GlSceneRenderer {
    pub fn new(gl: &glow::Context, level: GlLevel, text: SharedText) -> Result<Self, GpuError> {
        if level == GlLevel::Gles2 {
            enough(gl)?;
        }
        let programs = Programs::new(gl, level, &ATTRIBUTES)?;
        let corners = Corners::new(gl, level)?;
        corners.bind(gl);
        // SAFETY: the context is current (the module's contract); the vertex array of `corners`, where there is one,
        // is bound and keeps the divisors.
        let buffer = unsafe {
            let buffer = gl.create_buffer().map_err(GpuError::Gl)?;
            if level != GlLevel::Gles2 {
                for attribute in 1..=QUAD_ATTRIBUTES {
                    gl.vertex_attrib_divisor(attribute, 1);
                }
            }
            buffer
        };
        // SAFETY: the context is current (the module's contract).
        unsafe { gl.active_texture(glow::TEXTURE0) };
        let atlas_texture = texture(gl, (FIRST_ATLAS_SIDE, FIRST_ATLAS_SIDE), level.gray(), glow::NEAREST)?;
        // SAFETY: the context is current (the module's contract).
        let device_side = unsafe { gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) };
        let media = GlMedia::new(gl, level)?;
        let indices = Indices::new(gl)?;
        check(gl, "making the scene renderer")?;
        Ok(Self {
            level,
            programs,
            refused: None,
            corners,
            buffer,
            // Nothing is allocated yet: the first frame gives the buffer its size.
            capacity: 0,
            atlas_texture,
            atlas: Atlas::new(FIRST_ATLAS_SIDE),
            largest_atlas: MAX_ATLAS_SIDE.min(u32::try_from(device_side).unwrap_or(0)),
            quads: Quads::default(),
            kept: KeptQuads::default(),
            fonts: (0, 0),
            classes: KeptClasses::default(),
            draws: Vec::new(),
            drawn: None,
            added: Vec::new(),
            indices,
            media,
            backdrops: GlBackdrops::new(gl, level)?,
            polygons: PolygonCache::default(),
            big_glyphs: BigGlyphs::default(),
            turned: TurnedPictures::new(text.clone()),
            text,
            background: Color::rgb(0, 0, 0),
            size: (0, 0),
        })
    }

    /// Turns `list` into what `draw` needs for a target of `size` pixels: quads in a buffer, new glyphs in the atlas,
    /// new or changed images in their textures.
    pub fn prepare(
        &mut self,
        gl: &glow::Context,
        list: &DisplayList,
        assets: &dyn Assets,
        size: (u32, u32),
        background: Color,
    ) -> SceneFrameStats {
        (self.background, self.size) = (background, size);
        let window = Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32);
        let mut stats = SceneFrameStats::default();
        self.media.begin_frame(gl);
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
        self.added.extend(ahead);
        let mut changed = Changed::All;
        let mut backdrops;
        let (mut last_round, mut failed) = (false, false);
        loop {
            self.atlas.begin_round(self.kept.is_empty());
            let mut resources = FrameResources {
                gl,
                atlas: &mut self.atlas,
                added: &mut self.added,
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
            backdrops = std::mem::take(&mut resources.backdrops);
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
                    if complete {
                        // Glyphs waiting to be sent belong to the atlas that is replaced or emptied here.
                        self.added.clear();
                        if !self.grow_atlas(gl) {
                            self.atlas.clear();
                            stats.atlas_resets += 1;
                            last_round = true;
                        }
                    }
                }
            }
        }
        stats.atlas_side = self.atlas.side;
        stats.atlas_evicted = self.atlas.take_evicted();
        send_glyphs(gl, self.level, self.atlas_texture, &mut self.added);
        if let Err(error) = self
            .backdrops
            .prepare(gl, with_quads(backdrops, &self.quads.textured), size)
        {
            self.refused = Some(error);
        }
        self.classes.update(&changed, &self.quads.instances);
        let drawn = (self.quads.instances.len(), batches(&self.quads));
        // A frame whose quads are all the last frame's (a video or an image repainted in place) has its draw calls.
        let same =
            matches!(&changed, Changed::Ranges(ranges) if ranges.is_empty()) && self.drawn.as_ref() == Some(&drawn);
        stats.instance_bytes = self.send(gl, changed, &background_quad(window, background));
        if !same {
            self.prepare_draws(gl, drawn, &mut stats);
        }
        stats.instances = self.quads.instances.len();
        stats.draw_calls = self.draws.len();
        stats.textures = self.media.len();
        stats.texture_uploads = self.media.stats.uploads;
        stats.texture_bytes = self.media.stats.uploaded_bytes;
        stats.imported_frames = self.media.stats.imported;
        stats.atlas_glyphs = self.atlas.len();
        stats
    }

    /// A glyph atlas of twice the side, empty, unless the atlas is as large as it may be.
    fn grow_atlas(&mut self, gl: &glow::Context) -> bool {
        let side = self.atlas.side * 2;
        if side > self.largest_atlas {
            return false;
        }
        // SAFETY: the context is current (the module's contract).
        unsafe { gl.active_texture(glow::TEXTURE0) };
        let Ok(grown) = texture(gl, (side, side), self.level.gray(), glow::NEAREST) else {
            return false;
        };
        let old = std::mem::replace(&mut self.atlas_texture, grown);
        // SAFETY: the context is current and made the texture (the module's contract).
        unsafe { gl.delete_texture(old) };
        self.atlas = Atlas::new(side);
        true
    }

    fn prepare_draws(
        &mut self,
        gl: &glow::Context,
        (count, batches): (usize, Vec<Batch>),
        stats: &mut SceneFrameStats,
    ) {
        let runs = runs(&batches, self.classes.as_slice());
        self.drawn = None;
        match self.programs.ensure(gl, &classes(&runs), &ATTRIBUTES) {
            Ok(()) => self.drawn = Some((count, batches)),
            Err(error) => self.refused = Some(error),
        }
        // Each quad its own vertices: an index buffer can list them in any order.
        if self.level == GlLevel::Gles2
            && merging()
            && self.backdrops.is_empty()
            && self.quads.instances.len() <= Indices::MAX_QUADS
        {
            let merged = merge(&runs, &self.quads.instances);
            stats.instance_bytes += self.indices.list(gl, &merged.order);
            self.draws = merged.draws;
        } else {
            self.draws = unmerged(runs, &self.quads.instances);
        }
    }

    /// Why the last `prepare` could not build a program its frame needs; the quads of that class are not drawn.
    pub fn take_refused(&mut self) -> Option<GpuError> {
        self.refused.take()
    }

    /// The bytes one quad takes in the buffer.
    const fn quad_bytes(&self) -> usize {
        match self.level {
            GlLevel::Gles2 => QUAD_BYTES,
            GlLevel::Gles3 | GlLevel::Desktop => INSTANCE_BYTES,
        }
    }

    /// Brings the buffer on the GPU to the quads of this frame, the background quad after them; returns the bytes sent.
    fn send(&mut self, gl: &glow::Context, mut changed: Changed, background: &Instance) -> usize {
        let (instances, quad_bytes) = (&self.quads.instances, self.quad_bytes());
        // SAFETY: the context is current and made the buffer (the module's contract).
        unsafe { gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.buffer)) };
        // One more than the frame's quads: the background quad sits after them.
        if instances.len() >= self.capacity {
            self.capacity = (instances.len() + 1).next_power_of_two().max(INITIAL_INSTANCES);
            let bytes = i32::try_from(self.capacity * quad_bytes).unwrap_or(i32::MAX);
            // SAFETY: as above; the buffer is bound.
            unsafe { gl.buffer_data_size(glow::ARRAY_BUFFER, bytes, glow::DYNAMIC_DRAW) };
            changed = Changed::All;
        }
        let pieces = uploads(&changed, instances.len());
        let pieces = pieces
            .into_iter()
            .filter_map(|(first, end)| Some((first, instances.get(first..end)?)));
        let last = (instances.len(), std::slice::from_ref(background));
        let (mut sent, mut expanded) = (0, Vec::new());
        for (first, quads) in pieces.chain(std::iter::once(last)) {
            let Ok(offset) = i32::try_from(first * quad_bytes) else {
                continue;
            };
            let bytes: &[u8] = if self.level == GlLevel::Gles2 {
                expanded.clear();
                vertices::expand(quads, &mut expanded);
                bytemuck::cast_slice(&expanded)
            } else {
                bytemuck::cast_slice(quads)
            };
            // SAFETY: as above; the piece ends within the capacity the buffer was given.
            unsafe { gl.buffer_sub_data_u8_slice(glow::ARRAY_BUFFER, offset, bytes) };
            sent += bytes.len();
        }
        sent.saturating_sub(quad_bytes)
    }

    /// Clears `target` to the background and draws what `prepare` set up.
    pub fn draw(&self, gl: &glow::Context, target: &GlTarget) {
        self.draw_backdrops(gl);
        plain_state(gl, self.level, target.framebuffer, target.size);
        self.clear_to_background(gl);
        self.draw_batches(gl, target);
    }

    /// Clears the bound target, within the scissor when it is on, to the background.
    fn clear_to_background(&self, gl: &glow::Context) {
        let channel = |value: u8| f32::from(value) / 255.0;
        let background = self.background;
        // SAFETY: the context is current (the module's contract).
        unsafe {
            gl.clear_color(
                channel(background.r),
                channel(background.g),
                channel(background.b),
                channel(background.a),
            );
            gl.clear(glow::COLOR_BUFFER_BIT);
        }
    }

    /// Paints only `regions` of a `target` that still holds the frame before: the background and then every quad,
    /// cut to each region. The rest of the target is not touched. `regions` must cover everything that changed.
    pub fn draw_regions(&self, gl: &glow::Context, target: &GlTarget, regions: &[PixelRect]) {
        // A translucent background would blend with the old frame: each region is cleared to it instead, as `draw`
        // clears the whole target.
        let translucent = self.background.a != 255;
        let Ok(quads) = u32::try_from(self.quads.instances.len()) else {
            return;
        };
        self.draw_backdrops(gl);
        plain_state(gl, self.level, target.framebuffer, target.size);
        self.bind(gl);
        let mut selected = None;
        // SAFETY: the context is current (the module's contract).
        unsafe { gl.enable(glow::SCISSOR_TEST) };
        for region in regions {
            if region.width == 0 || region.height == 0 {
                continue;
            }
            target.scissor(gl, region);
            if translucent {
                self.clear_to_background(gl);
            } else {
                self.draw_quads(
                    gl,
                    (target, &mut selected),
                    Class::Fast,
                    &Span::Quads(quads..quads + 1),
                    None,
                );
            }
            for draw in self.draws.iter().filter(|draw| draw.touches(region)) {
                self.draw_quads(gl, (target, &mut selected), draw.class, &draw.span, draw.texture);
            }
        }
        // SAFETY: as above.
        unsafe { gl.disable(glow::SCISSOR_TEST) };
    }

    /// Draws what `prepare` set up over what `target` already shows.
    pub fn draw_over(&self, gl: &glow::Context, target: &GlTarget) {
        self.draw_backdrops(gl);
        plain_state(gl, self.level, target.framebuffer, target.size);
        self.draw_batches(gl, target);
    }

    fn draw_batches(&self, gl: &glow::Context, target: &GlTarget) {
        if self.draws.is_empty() {
            return;
        }
        self.bind(gl);
        let mut selected = None;
        for draw in &self.draws {
            self.draw_quads(gl, (target, &mut selected), draw.class, &draw.span, draw.texture);
        }
    }

    /// The inputs of the programs and premultiplied blending; the unit of the media texture is left active.
    fn bind(&self, gl: &glow::Context) {
        self.corners.bind(gl);
        // SAFETY: the context is current and made everything bound here (the module's contract).
        unsafe {
            gl.enable(glow::BLEND);
            gl.blend_equation(glow::FUNC_ADD);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.buffer));
            for attribute in 1..=QUAD_ATTRIBUTES {
                gl.enable_vertex_attrib_array(attribute);
            }
            if self.level == GlLevel::Gles2 {
                vertices::point_at(gl, 0);
            }
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.atlas_texture));
            gl.active_texture(glow::TEXTURE1);
        }
    }

    /// Points the attributes of a quad at the bound buffer, the first of them `offset` bytes into it.
    ///
    /// # Safety
    /// The context is current and the buffer bound holds quads `stride` bytes apart from `offset` on.
    unsafe fn point_at_quads(gl: &glow::Context, stride: i32, offset: i32) {
        for attribute in 1..=QUAD_ATTRIBUTES {
            let at = offset + (attribute as i32 - 1) * 16;
            // SAFETY: the caller's contract.
            unsafe { gl.vertex_attrib_pointer_f32(attribute, 4, glow::FLOAT, false, stride, at) };
        }
    }

    /// One draw call for quads of one class with one media texture. `selected` is the class whose program the
    /// previous call of this pass made current: a driver checks a program and its uniforms again at each switch.
    fn draw_quads(
        &self,
        gl: &glow::Context,
        (target, selected): (&GlTarget, &mut Option<Class>),
        class: Class,
        span: &Span,
        texture: Option<u32>,
    ) {
        if *selected != Some(class) {
            let flipped = if target.is_window() { 1.0 } else { 0.0 };
            let numbers = [self.size.0 as f32, self.size.1 as f32, flipped, self.atlas.side as f32];
            if !self.programs.select(gl, class, numbers) {
                return;
            }
            *selected = Some(class);
        }
        let corners = CORNERS.len() as i32;
        let whole = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
        // SAFETY: `bind` ran, so the program's attributes, the quad buffer and on OpenGL ES 2.0 the index buffer are
        // bound; the quads are within what `send` wrote into the buffer and what `prepare` listed.
        unsafe {
            if class == Class::Media {
                gl.bind_texture(glow::TEXTURE_2D, Some(self.media_texture(texture)));
            }
            match (self.level, span) {
                (GlLevel::Gles2, Span::Quads(quads)) => self.indices.draw_in_order(gl, quads.clone()),
                (GlLevel::Gles2, Span::Listed(listed)) => self.indices.draw_listed(gl, listed.clone()),
                (_, Span::Quads(quads)) => {
                    // OpenGL ES 3.0 cannot start instances anywhere but at the attributes' offset, so the offset moves.
                    Self::point_at_quads(gl, INSTANCE_BYTES as i32, whole(quads.start) * INSTANCE_BYTES as i32);
                    gl.draw_arrays_instanced(glow::TRIANGLES, 0, corners, whole(quads.end - quads.start));
                }
                // Listed quads are made only for OpenGL ES 2.0.
                (_, Span::Listed(_)) => {}
            }
        }
    }
}
