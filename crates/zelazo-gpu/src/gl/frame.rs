use glow::HasContext;

use super::{
    GlLevel, check, int, plain_state,
    program::{Corners, WHOLE_VERTEX, link},
    texture, write_texels,
};
use crate::{
    error::GpuError,
    rects::{PixelRect, UploadStats},
};

/// Something to draw into: a texture, whose first row is the top of the picture, or the window, whose first row
/// is the bottom of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlTarget {
    pub(super) framebuffer: Option<glow::Framebuffer>,
    pub(super) size: (u32, u32),
}

impl GlTarget {
    /// The window's own framebuffer.
    pub const fn window(size: (u32, u32)) -> Self {
        Self {
            framebuffer: None,
            size,
        }
    }

    pub(super) const fn is_window(&self) -> bool {
        self.framebuffer.is_none()
    }

    /// `region`, given with the top row first, as the target's scissor box.
    pub(super) fn scissor(&self, gl: &glow::Context, region: &PixelRect) {
        let y = if self.is_window() {
            self.size.1.saturating_sub(region.y.saturating_add(region.height))
        } else {
            region.y
        };
        // SAFETY: the context is current (the module's contract).
        unsafe { gl.scissor(int(region.x), int(y), int(region.width), int(region.height)) };
    }
}

impl GlTarget {
    /// The pixels of the target as tightly packed RGBA rows, the top row first: for tests and screenshots.
    pub fn read_pixels(&self, gl: &glow::Context) -> Result<Vec<u8>, GpuError> {
        let row = self.size.0 as usize * 4;
        let mut pixels = vec![0; row * self.size.1 as usize];
        // SAFETY: the context is current and made the framebuffer (the module's contract); `pixels` has four
        // bytes for every pixel read, rows packed without padding.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, self.framebuffer);
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            gl.read_pixels(
                0,
                0,
                int(self.size.0),
                int(self.size.1),
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut pixels)),
            );
        }
        check(gl, "reading pixels back").map_err(|error| GpuError::Readback(error.to_string()))?;
        if self.is_window() && row > 0 {
            pixels = pixels.rchunks(row).flatten().copied().collect();
        }
        Ok(pixels)
    }
}

/// A texture with the framebuffer that draws into it.
pub(super) struct Canvas {
    pub texture: glow::Texture,
    pub framebuffer: glow::Framebuffer,
    pub size: (u32, u32),
}

impl Canvas {
    pub fn new(gl: &glow::Context, level: GlLevel, size: (u32, u32)) -> Result<Self, GpuError> {
        GlFramePresenter::create(gl, level, size)
    }

    pub const fn target(&self) -> GlTarget {
        GlTarget {
            framebuffer: Some(self.framebuffer),
            size: self.size,
        }
    }

    pub fn delete(self, gl: &glow::Context) {
        // SAFETY: the context is current and made both objects (the module's contract).
        unsafe {
            gl.delete_framebuffer(self.framebuffer);
            gl.delete_texture(self.texture);
        }
    }
}

/// The last frame as a texture of the window's size, as `FramePresenter` of the wgpu side: a frame painted on the
/// CPU is uploaded into it region by region, or a scene renderer draws into it, and it is copied to the window.
pub struct GlFramePresenter {
    level: GlLevel,
    program: glow::Program,
    size: Option<glow::UniformLocation>,
    corners: Corners,
    canvas: Option<Canvas>,
    max_side: u32,
}

impl GlFramePresenter {
    pub fn new(gl: &glow::Context, level: GlLevel) -> Result<Self, GpuError> {
        let program = link(
            gl,
            level,
            "frame",
            (WHOLE_VERTEX, include_str!("frame.frag")),
            &["a_corner"],
        )?;
        let corners = Corners::new(gl, level)?;
        // SAFETY: the context is current (the module's contract) and made `program`.
        let (size, max_side) = unsafe {
            gl.use_program(Some(program));
            gl.uniform_1_i32(gl.get_uniform_location(program, "u_frame").as_ref(), 0);
            (
                gl.get_uniform_location(program, "u_size"),
                gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE),
            )
        };
        check(gl, "making the frame program")?;
        Ok(Self {
            level,
            program,
            size,
            corners,
            canvas: None,
            max_side: u32::try_from(max_side).unwrap_or(0),
        })
    }

    fn create(gl: &glow::Context, level: GlLevel, size: (u32, u32)) -> Result<Canvas, GpuError> {
        let texture = texture(gl, size, level.rgba(), glow::NEAREST)?;
        // SAFETY: the context is current (the module's contract) and made `texture` just now.
        unsafe {
            let framebuffer = gl.create_framebuffer().map_err(GpuError::Gl)?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(texture),
                0,
            );
            let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            if status != glow::FRAMEBUFFER_COMPLETE {
                gl.delete_framebuffer(framebuffer);
                gl.delete_texture(texture);
                return Err(GpuError::Gl(format!(
                    "a {}x{} frame texture cannot be drawn into (status 0x{status:04x})",
                    size.0, size.1
                )));
            }
            Ok(Canvas {
                texture,
                framebuffer,
                size,
            })
        }
    }

    /// The canvas of `size`, and whether it is new (first use or another size) and holds nothing yet.
    fn sized(&mut self, gl: &glow::Context, size: (u32, u32)) -> Result<(&Canvas, bool), GpuError> {
        let fresh = self.canvas.as_ref().is_none_or(|canvas| canvas.size != size);
        if fresh {
            if size.0.max(size.1) > self.max_side {
                return Err(GpuError::TooLarge {
                    width: size.0,
                    height: size.1,
                    limit: self.max_side,
                });
            }
            // SAFETY: the context is current (the module's contract).
            unsafe { gl.active_texture(glow::TEXTURE0) };
            let created = Self::create(gl, self.level, size)?;
            if let Some(old) = self.canvas.replace(created) {
                // SAFETY: the context is current and made both objects (the module's contract).
                unsafe {
                    gl.delete_framebuffer(old.framebuffer);
                    gl.delete_texture(old.texture);
                }
            }
        }
        let canvas = self.canvas.as_ref();
        canvas
            .map(|canvas| (canvas, fresh))
            .ok_or_else(|| GpuError::Gl("no frame texture".to_owned()))
    }

    /// The frame texture as something to draw into, for a renderer that keeps its last frame and repaints parts
    /// of it. The flag says the texture is new and holds nothing yet.
    pub fn canvas(&mut self, gl: &glow::Context, size: (u32, u32)) -> Result<(GlTarget, bool), GpuError> {
        if size.0 == 0 || size.1 == 0 {
            return Err(GpuError::Gl("a frame without pixels".to_owned()));
        }
        let (canvas, fresh) = self.sized(gl, size)?;
        let target = GlTarget {
            framebuffer: Some(canvas.framebuffer),
            size,
        };
        Ok((target, fresh))
    }

    /// The frame as the window gets it, as its size and tightly packed RGBA rows with the top row first: what a
    /// screenshot of the window compares with the reference frame. `None` before the first frame.
    pub fn read_pixels(&self, gl: &glow::Context) -> Result<Option<((u32, u32), Vec<u8>)>, GpuError> {
        let Some(canvas) = &self.canvas else {
            return Ok(None);
        };
        let target = GlTarget {
            framebuffer: Some(canvas.framebuffer),
            size: canvas.size,
        };
        Ok(Some((canvas.size, target.read_pixels(gl)?)))
    }

    /// Takes a frame of tightly packed RGBA rows. `damage` lists what changed since the last upload; `None` means
    /// everything. A frame of a new size is always uploaded whole.
    pub fn upload(
        &mut self,
        gl: &glow::Context,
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
        let level = self.level;
        let (canvas, reallocated) = self.sized(gl, size)?;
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
        // SAFETY: the context is current and made the texture (the module's contract).
        unsafe {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(canvas.texture));
        }
        for region in regions {
            let (right, bottom) = (
                region.x.saturating_add(region.width),
                region.y.saturating_add(region.height),
            );
            if region.width == 0 || region.height == 0 || right > width || bottom > height {
                continue;
            }
            let start = (region.y as usize * width as usize + region.x as usize) * 4;
            let rows = rgba.get(start..).unwrap_or_default();
            let part = (region.x, region.y, region.width, region.height);
            write_texels(gl, level, level.rgba(), part, width, rows);
            stats.regions += 1;
            stats.bytes += region.width as usize * region.height as usize * 4;
        }
        Ok(stats)
    }

    /// Copies the frame onto a window of `size` pixels: all of it, or only `regions` where the window's buffer
    /// still holds the rest. A window of another size than the frame is cleared.
    pub fn draw(&self, gl: &glow::Context, size: (u32, u32), regions: Option<&[PixelRect]>) {
        let window = GlTarget::window(size);
        plain_state(gl, self.level, None, size);
        let Some(canvas) = self.canvas.as_ref().filter(|canvas| canvas.size == size) else {
            // SAFETY: the context is current (the module's contract).
            unsafe {
                gl.clear_color(0.0, 0.0, 0.0, 1.0);
                gl.clear(glow::COLOR_BUFFER_BIT);
            }
            return;
        };
        self.corners.bind(gl);
        // SAFETY: the context is current and made everything bound here (the module's contract).
        unsafe {
            gl.use_program(Some(self.program));
            gl.uniform_2_f32(self.size.as_ref(), size.0 as f32, size.1 as f32);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(canvas.texture));
            match regions {
                Some(regions) => {
                    gl.enable(glow::SCISSOR_TEST);
                    for region in regions {
                        window.scissor(gl, region);
                        gl.draw_arrays(glow::TRIANGLES, 0, 6);
                    }
                    gl.disable(glow::SCISSOR_TEST);
                }
                None => gl.draw_arrays(glow::TRIANGLES, 0, 6),
            }
        }
    }
}
