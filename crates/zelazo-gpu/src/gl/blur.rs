//! The textures and passes of the frame's backdrops on OpenGL, as `Backdrops` of the wgpu side.

use glow::HasContext;

use super::frame::{Canvas, GlTarget};
use super::program::{Corners, WHOLE_VERTEX, link};
use super::{GlLevel, plain_state};
use crate::error::GpuError;
use crate::rects::PixelRect;
use crate::scene::backdrop::{BACKDROP, Job};

struct Program {
    program: glow::Program,
    size: Option<glow::UniformLocation>,
    origin: Option<glow::UniformLocation>,
    step: Option<glow::UniformLocation>,
    blur: Option<glow::UniformLocation>,
    rect: Option<glow::UniformLocation>,
    radii: Option<glow::UniformLocation>,
}

/// What the quads under a backdrop are drawn into and what the pass across writes, both the size of the window,
/// and the texture of each backdrop's box.
pub(super) struct GlBackdrops {
    level: GlLevel,
    program: Option<Program>,
    corners: Corners,
    under: Option<(Canvas, Canvas)>,
    shown: Vec<(Job, Canvas)>,
}

impl GlBackdrops {
    pub fn new(gl: &glow::Context, level: GlLevel) -> Result<Self, GpuError> {
        Ok(Self {
            level,
            program: None,
            corners: Corners::new(gl, level)?,
            under: None,
            shown: Vec::new(),
        })
    }

    fn program(&mut self, gl: &glow::Context) -> Result<&Program, GpuError> {
        if self.program.is_none() {
            let shaders = (WHOLE_VERTEX, include_str!("blur.frag"));
            let program = link(gl, self.level, "blur", shaders, &["a_corner"])?;
            // SAFETY: the context is current (the module's contract) and made `program`.
            let found = unsafe {
                gl.use_program(Some(program));
                gl.uniform_1_i32(gl.get_uniform_location(program, "u_source").as_ref(), 0);
                let at = |name: &str| gl.get_uniform_location(program, name);
                Program {
                    program,
                    size: at("u_size"),
                    origin: at("u_origin"),
                    step: at("u_step"),
                    blur: at("u_blur"),
                    rect: at("u_rect"),
                    radii: at("u_radii"),
                }
            };
            self.program = Some(found);
        }
        self.program
            .as_ref()
            .ok_or_else(|| GpuError::Gl("no blur program".to_owned()))
    }

    /// Sets up `jobs` for a window of `size`: the program and the textures under them are made on the first.
    /// The textures under them live while a frame has backdrops; the texture of a box is kept for a backdrop of the
    /// same size at the same place in the list.
    pub fn prepare(&mut self, gl: &glow::Context, jobs: Vec<Job>, size: (u32, u32)) -> Result<(), GpuError> {
        let mut before = std::mem::take(&mut self.shown).into_iter();
        if (jobs.is_empty() || self.under.as_ref().is_some_and(|(under, _)| under.size != size))
            && let Some((under, across)) = self.under.take()
        {
            under.delete(gl);
            across.delete(gl);
        }
        let made = self.make(gl, jobs, size, &mut before);
        for (_, canvas) in before {
            canvas.delete(gl);
        }
        made
    }

    fn make(
        &mut self,
        gl: &glow::Context,
        jobs: Vec<Job>,
        size: (u32, u32),
        before: &mut impl Iterator<Item = (Job, Canvas)>,
    ) -> Result<(), GpuError> {
        if jobs.is_empty() {
            return Ok(());
        }
        self.program(gl)?;
        if self.under.is_none() {
            self.under = Some((Canvas::new(gl, self.level, size)?, Canvas::new(gl, self.level, size)?));
        }
        for job in jobs {
            let wanted = (job.shown.width, job.shown.height);
            let canvas = match before.next() {
                Some((_, kept)) if kept.size == wanted => kept,
                kept => {
                    if let Some((_, kept)) = kept {
                        kept.delete(gl);
                    }
                    Canvas::new(gl, self.level, wanted)?
                }
            };
            self.shown.push((job, canvas));
        }
        Ok(())
    }

    pub fn jobs(&self) -> impl Iterator<Item = &Job> {
        self.shown.iter().map(|(job, _)| job)
    }

    pub fn is_empty(&self) -> bool {
        self.shown.is_empty()
    }

    /// Where the quads under a backdrop are drawn.
    pub fn under(&self) -> Option<GlTarget> {
        self.under.as_ref().map(|(under, _)| under.target())
    }

    /// The texture of a backdrop's box, when `texture` names one.
    pub fn texture(&self, texture: Option<u32>) -> Option<glow::Texture> {
        let index = texture?.checked_sub(BACKDROP)?;
        self.shown.get(index as usize).map(|(_, canvas)| canvas.texture)
    }

    /// The two passes of the backdrop at `index`, after the quads under it are drawn.
    pub fn blur(&self, gl: &glow::Context, index: usize) {
        let (Some(program), Some((under, across)), Some((job, shown))) =
            (&self.program, &self.under, self.shown.get(index))
        else {
            return;
        };
        let size = under.size;
        let passes = [
            (under, across, (0.0, 0.0), (1.0, 0.0), job.across(size)),
            (
                across,
                shown,
                (job.shown.x as f32, job.shown.y as f32),
                (0.0, 1.0),
                PixelRect {
                    x: 0,
                    y: 0,
                    ..job.shown
                },
            ),
        ];
        for (mask, (source, target, origin, step, scissor)) in passes.into_iter().enumerate() {
            plain_state(gl, self.level, Some(target.framebuffer), target.size);
            self.corners.bind(gl);
            // SAFETY: the context is current and made everything bound here (the module's contract).
            unsafe {
                gl.use_program(Some(program.program));
                gl.uniform_2_f32(program.size.as_ref(), size.0 as f32, size.1 as f32);
                gl.uniform_2_f32(program.origin.as_ref(), origin.0, origin.1);
                gl.uniform_2_f32(program.step.as_ref(), step.0, step.1);
                let (sigma, reach) = (job.sigma(), job.reach() as f32);
                gl.uniform_4_f32(program.blur.as_ref(), sigma, reach, mask as f32, 0.0);
                let rect = job.rect;
                gl.uniform_4_f32(program.rect.as_ref(), rect.x, rect.y, rect.width, rect.height);
                let [top_left, top_right, bottom_right, bottom_left] = job.radii.array();
                gl.uniform_4_f32(program.radii.as_ref(), top_left, top_right, bottom_right, bottom_left);
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(source.texture));
                gl.enable(glow::SCISSOR_TEST);
                target.target().scissor(gl, &scissor);
                gl.draw_arrays(glow::TRIANGLES, 0, 6);
                gl.disable(glow::SCISSOR_TEST);
            }
        }
    }
}
