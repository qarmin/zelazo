//! A decoder's DMA-BUF imported whole, as one image of its YUV format that the driver converts as it samples it
//! (`samplerExternalOES`): the way left where a driver refuses the planes one by one, as some embedded drivers do.
//! The conversion is the driver's, so its pixels can differ from the CPU's by a few levels; a level of a frame drawn
//! shrunk is the mean of the converted pixels of each block, where the CPU averages Y, U and V before converting.

use glow::HasContext;
use zelazo_video::VideoFrame;

use super::dmabuf::TEXTURE_EXTERNAL_OES;
use super::program::{Corners, WHOLE_VERTEX, link_using};
use super::{GlLevel, plain_state};
use crate::error::GpuError;

const FRAGMENT: &str = "
uniform samplerExternalOES u_frame;
// the stored size, how a shown pixel's x and y make the stored pixel's x (first two) and y (last two), and where the
// shown pixel (0, 0) is stored
uniform vec2 u_size;
uniform vec4 u_d;
uniform vec2 u_t;
// the side of a level's block (at most 32)
uniform float u_block;

void main() {
    vec2 shown = floor(gl_FragCoord.xy);
    vec2 stored = vec2(dot(u_d.xy, shown), dot(u_d.zw, shown)) + u_t;
    vec3 sums = vec3(0.0);
    float count = 0.0;
    for (int j = 0; j < 32; j++) {
        if (float(j) >= u_block) {
            break;
        }
        for (int i = 0; i < 32; i++) {
            if (float(i) >= u_block) {
                break;
            }
            vec2 pixel = stored * u_block + vec2(float(i), float(j));
            if (pixel.x < u_size.x && pixel.y < u_size.y) {
                sums += TEXTURE(u_frame, (pixel + 0.5) / u_size).rgb;
                count += 1.0;
            }
        }
    }
    o_color = vec4(sums / max(count, 1.0), 1.0);
}
";

pub(super) struct GlExternalConverter {
    level: GlLevel,
    program: glow::Program,
    corners: Corners,
    framebuffer: glow::Framebuffer,
    size: Option<glow::UniformLocation>,
    map: Option<glow::UniformLocation>,
    map_origin: Option<glow::UniformLocation>,
    block: Option<glow::UniformLocation>,
}

impl GlExternalConverter {
    /// `None` where the context cannot sample external images (desktop OpenGL, or no `GL_OES_EGL_image_external`).
    pub fn new(gl: &glow::Context, level: GlLevel) -> Result<Option<Self>, GpuError> {
        let extensions = gl.supported_extensions();
        let extension = match level {
            GlLevel::Gles3 if extensions.contains("GL_OES_EGL_image_external_essl3") => {
                "GL_OES_EGL_image_external_essl3"
            }
            GlLevel::Gles2 if extensions.contains("GL_OES_EGL_image_external") => "GL_OES_EGL_image_external",
            _ => return Ok(None),
        };
        let program = link_using(
            gl,
            (level, extension),
            "external video",
            (WHOLE_VERTEX, FRAGMENT),
            &["a_corner"],
        )?;
        let corners = Corners::new(gl, level)?;
        // SAFETY: the context is current (the module's contract) and made `program`.
        unsafe {
            gl.use_program(Some(program));
            gl.uniform_1_i32(gl.get_uniform_location(program, "u_frame").as_ref(), 0);
            Ok(Some(Self {
                level,
                program,
                corners,
                framebuffer: gl.create_framebuffer().map_err(GpuError::Gl)?,
                size: gl.get_uniform_location(program, "u_size"),
                map: gl.get_uniform_location(program, "u_d"),
                map_origin: gl.get_uniform_location(program, "u_t"),
                block: gl.get_uniform_location(program, "u_block"),
            }))
        }
    }

    /// Draws level `level` of the external `image` of `frame` as RGBA into `target`; `false` where the driver cannot
    /// draw into it.
    pub fn convert(
        &self,
        gl: &glow::Context,
        (image, frame, level): (glow::Texture, &VideoFrame, u32),
        target: glow::Texture,
    ) -> bool {
        let stored = (frame.width(), frame.height());
        let level_size = frame.level_size(level);
        plain_state(
            gl,
            self.level,
            Some(self.framebuffer),
            frame.orientation().displayed(level_size),
        );
        self.corners.bind(gl);
        let map = frame.orientation().source_map(level_size);
        // SAFETY: the context is current and made everything bound here (the module's contract); `target` is not the
        // image sampled.
        unsafe {
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(target),
                0,
            );
            if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                return false;
            }
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(TEXTURE_EXTERNAL_OES, Some(image));
            gl.use_program(Some(self.program));
            gl.uniform_2_f32(self.size.as_ref(), stored.0 as f32, stored.1 as f32);
            let [a, b, c, d] = map.m.map(|value| value as f32);
            gl.uniform_4_f32(self.map.as_ref(), a, b, c, d);
            gl.uniform_2_f32(self.map_origin.as_ref(), map.t[0] as f32, map.t[1] as f32);
            gl.uniform_1_f32(self.block.as_ref(), (1_u32 << level) as f32);
            gl.draw_arrays(glow::TRIANGLES, 0, 6);
            gl.bind_texture(TEXTURE_EXTERNAL_OES, None);
        }
        true
    }
}
