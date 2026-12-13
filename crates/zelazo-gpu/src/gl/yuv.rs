use glow::HasContext;
use zelazo_video::{Chroma, PixelFormat, VideoFrame};

use super::{
    GlLevel, Texels, plain_state,
    program::{Corners, WHOLE_VERTEX, link},
    texture, write_texels,
};
use crate::error::GpuError;

/// The program that turns YUV planes into RGBA; one for the renderer, shared by every stream.
pub(super) struct GlYuvConverter {
    level: GlLevel,
    program: glow::Program,
    corners: Corners,
    framebuffer: glow::Framebuffer,
    a: Option<glow::UniformLocation>,
    b: Option<glow::UniformLocation>,
    c: Option<glow::UniformLocation>,
    plane_sizes: Option<glow::UniformLocation>,
    map: Option<glow::UniformLocation>,
    map_origin: Option<glow::UniformLocation>,
    block: Option<glow::UniformLocation>,
}

/// The plane textures of one stream, kept while its size and format stay, so a playing stream allocates nothing.
pub(super) struct GlYuvPlanes {
    format: PixelFormat,
    size: (u32, u32),
    planes: Vec<(glow::Texture, Texels, (u32, u32))>,
    /// Textures over a decoder's DMA-BUF, made for one frame: nothing is uploaded into them, and the next frame
    /// makes its own.
    imported: bool,
}

impl GlYuvPlanes {
    pub fn delete(self, gl: &glow::Context) {
        for (plane, ..) in self.planes {
            // SAFETY: the context is current and made the texture (the module's contract).
            unsafe { gl.delete_texture(plane) };
        }
    }
}

impl GlYuvConverter {
    pub fn new(gl: &glow::Context, level: GlLevel) -> Result<Self, GpuError> {
        let program = link(
            gl,
            level,
            "video",
            (WHOLE_VERTEX, include_str!("yuv.frag")),
            &["a_corner"],
        )?;
        let corners = Corners::new(gl, level)?;
        // SAFETY: the context is current (the module's contract) and made `program`.
        unsafe {
            gl.use_program(Some(program));
            for (unit, name) in ["u_y", "u_u", "u_v"].into_iter().enumerate() {
                gl.uniform_1_i32(gl.get_uniform_location(program, name).as_ref(), unit as i32);
            }
            Ok(Self {
                level,
                program,
                corners,
                framebuffer: gl.create_framebuffer().map_err(GpuError::Gl)?,
                a: gl.get_uniform_location(program, "u_a"),
                b: gl.get_uniform_location(program, "u_b"),
                c: gl.get_uniform_location(program, "u_c"),
                plane_sizes: gl.get_uniform_location(program, "u_size"),
                map: gl.get_uniform_location(program, "u_d"),
                map_origin: gl.get_uniform_location(program, "u_t"),
                block: gl.get_uniform_location(program, "u_e"),
            })
        }
    }

    /// Plane textures for `frame`, reusing `planes` when they fit.
    pub fn planes_for(
        &self,
        gl: &glow::Context,
        planes: Option<GlYuvPlanes>,
        frame: &VideoFrame,
    ) -> Result<GlYuvPlanes, GpuError> {
        let size = (frame.width(), frame.height());
        match planes {
            Some(planes) if planes.format == frame.format() && planes.size == size && !planes.imported => {
                return Ok(planes);
            }
            Some(planes) => planes.delete(gl),
            None => {}
        }
        let (gray, pair) = (self.level.gray(), self.level.pair());
        let format = frame.format();
        let planes = (0..format.plane_count())
            .map(|index| {
                let texels = if format.texel_bytes(index) == 1 { gray } else { pair };
                let size = format.plane_size(index, size.0, size.1);
                Ok((texture(gl, size, texels, glow::NEAREST)?, texels, size))
            })
            .collect::<Result<_, GpuError>>()?;
        Ok(GlYuvPlanes {
            format: frame.format(),
            size,
            planes,
            imported: false,
        })
    }

    /// The planes of a frame imported from a DMA-BUF or made by the application, as the converter reads them.
    pub fn imported(&self, frame: &VideoFrame, textures: Vec<(glow::Texture, (u32, u32))>) -> GlYuvPlanes {
        let format = frame.format();
        let planes = textures
            .into_iter()
            .enumerate()
            .map(|(index, (texture, size))| {
                let texels = if format.texel_bytes(index) == 1 {
                    self.level.gray()
                } else {
                    self.level.pair()
                };
                (texture, texels, size)
            })
            .collect();
        GlYuvPlanes {
            format,
            size: (frame.width(), frame.height()),
            planes,
            imported: true,
        }
    }

    /// Uploads the planes of `frame` and draws level `level` of it as RGBA into `target`; returns the bytes uploaded,
    /// `None` where the driver cannot draw into `target`.
    pub fn convert(
        &self,
        gl: &glow::Context,
        (planes, frame, level): (&GlYuvPlanes, &VideoFrame, u32),
        target: glow::Texture,
    ) -> Option<usize> {
        let c = frame.matrix().coefficients();
        let chroma = match (frame.format(), frame.format().chroma()) {
            (PixelFormat::Rgba8, _) => 3.0,
            (_, Chroma::Planar) => 0.0,
            (_, Chroma::Interleaved) => 1.0,
            (_, Chroma::None) => 2.0,
        };
        let (mut bytes, data) = (0, if planes.imported { Vec::new() } else { frame.planes() });
        for unit in 0..3_usize {
            // Interleaved chroma has one texture and grey none; the last one fills the empty slots, which the shader
            // ignores.
            let index = unit.min(planes.planes.len().saturating_sub(1));
            let Some((plane, texels, size)) = planes.planes.get(index) else {
                continue;
            };
            // SAFETY: the context is current and made the plane (the module's contract).
            unsafe {
                gl.active_texture(glow::TEXTURE0 + unit as u32);
                gl.bind_texture(glow::TEXTURE_2D, Some(*plane));
            }
            if let Some(data) = data.get(unit).filter(|_| index == unit) {
                let row_texels = (data.stride() / data.texel_bytes()) as u32;
                write_texels(gl, self.level, *texels, (0, 0, size.0, size.1), row_texels, data.data());
                bytes += data.row_bytes() * size.1 as usize;
            }
        }
        let level_size = frame.level_size(level);
        plain_state(
            gl,
            self.level,
            Some(self.framebuffer),
            frame.orientation().displayed(level_size),
        );
        self.corners.bind(gl);
        // SAFETY: the context is current and made everything bound here (the module's contract); `target` is not
        // one of the textures sampled.
        unsafe {
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(target),
                0,
            );
            if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                return None;
            }
            let (across, down) = frame.format().subsampling();
            let chroma_size = frame.chroma_size();
            let size = [planes.size.0, planes.size.1, chroma_size.0, chroma_size.1].map(|side| side as f32);
            gl.use_program(Some(self.program));
            gl.uniform_4_f32_slice(self.plane_sizes.as_ref(), &size);
            gl.uniform_4_f32(self.a.as_ref(), c.y_offset, c.y_scale, c.c_scale, c.rv);
            gl.uniform_4_f32(self.b.as_ref(), c.gu, c.gv, c.bu, chroma);
            let map = frame.orientation().source_map(level_size);
            let block = (1_u32 << level) as f32;
            gl.uniform_4_f32(
                self.block.as_ref(),
                block,
                planes.size.0 as f32,
                planes.size.1 as f32,
                0.0,
            );
            let [a, b, c_, d] = map.m.map(|value| value as f32);
            gl.uniform_4_f32(self.map.as_ref(), a, b, c_, d);
            gl.uniform_2_f32(self.map_origin.as_ref(), map.t[0] as f32, map.t[1] as f32);
            let red_green = if planes.imported { 1.0 } else { 0.0 };
            gl.uniform_4_f32(self.c.as_ref(), across as f32, down as f32, red_green, 0.0);
            gl.draw_arrays(glow::TRIANGLES, 0, 6);
        }
        Some(bytes)
    }
}
