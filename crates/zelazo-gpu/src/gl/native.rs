//! Frames an application turns into textures of the window's OpenGL context itself: a vendor's way of mapping decoder
//! memory (`glTexDirectVIVMap` on Vivante), its own EGL images or anything else the built-in DMA-BUF import does not
//! cover.

use glow::HasContext;
use zelazo_video::VideoFrame;

use super::GlLevel;

/// What draws a window's video on OpenGL, in `RenderDevice::native` when glow draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlDevice {
    pub level: GlLevel,
}

type Import = dyn Fn(&glow::Context) -> Option<Vec<glow::Texture>> + Send + Sync;

/// A frame's planes made into textures by the application, returned by `GpuSurface::native`. The renderer calls
/// `import` on its render thread with the window's context current, once per frame drawn: one texture per plane of the
/// frame's format and of its plane's size, a one-byte plane in red, interleaved chroma in red and green (U, V), RGBA
/// with premultiplied alpha. `import` may draw (an application's own GPU drawing shown in a node as an RGBA frame):
/// what it leaves bound or switched on that the renderer reads (framebuffer, program, vertex array, buffers, vertex
/// attributes, pixel store) is put back to the defaults after it. The renderer owns the textures from then on (it sets
/// their filtering and deletes them once the stream's next frame replaces them) and converts YUV with the same pass as
/// uploaded planes. `None`, or another count of textures, and the frame is downloaded instead.
pub struct GlPlanes {
    import: Box<Import>,
}

impl GlPlanes {
    pub fn new(import: impl Fn(&glow::Context) -> Option<Vec<glow::Texture>> + Send + Sync + 'static) -> Self {
        Self {
            import: Box::new(import),
        }
    }

    /// The textures of `frame`, with the filtering the converter reads them with; `None`, with nothing left behind,
    /// when the application made none or not one per plane.
    pub(super) fn textures(
        &self,
        gl: &glow::Context,
        level: GlLevel,
        frame: &VideoFrame,
    ) -> Option<Vec<(glow::Texture, (u32, u32))>> {
        let textures = (self.import)(gl);
        restore(gl, level);
        let textures = textures?;
        let format = frame.format();
        if textures.len() != format.plane_count() {
            for texture in textures {
                // SAFETY: the context is current (the module's contract) and the application made the texture in it.
                unsafe { gl.delete_texture(texture) };
            }
            return None;
        }
        Some(
            textures
                .into_iter()
                .enumerate()
                .map(|(index, texture)| {
                    // SAFETY: as above.
                    unsafe {
                        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                        for parameter in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                            gl.tex_parameter_i32(glow::TEXTURE_2D, parameter, glow::NEAREST as i32);
                        }
                        for parameter in [glow::TEXTURE_WRAP_S, glow::TEXTURE_WRAP_T] {
                            gl.tex_parameter_i32(glow::TEXTURE_2D, parameter, glow::CLAMP_TO_EDGE as i32);
                        }
                    }
                    (texture, format.plane_size(index, frame.width(), frame.height()))
                })
                .collect(),
        )
    }
}

impl std::fmt::Debug for GlPlanes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GlPlanes").finish_non_exhaustive()
    }
}

/// The bindings and switches the renderer reads but does not set before every use, back at OpenGL's defaults, and the
/// application's errors dropped, so they are not taken for the renderer's. What the context offers counts, not only
/// the level drawn at: a renderer at `Gles2` may run in an OpenGL ES 3 context, where the application can leave a
/// pixel unpack buffer bound.
fn restore(gl: &glow::Context, level: GlLevel) {
    let version = gl.version();
    let es2_context = version.is_embedded && version.major < 3;
    // SAFETY: the context is current (the module's contract); every call names an object of none or a default value.
    unsafe {
        while gl.get_error() != glow::NO_ERROR {}
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        gl.use_program(None);
        gl.active_texture(glow::TEXTURE0);
        gl.bind_buffer(glow::ARRAY_BUFFER, None);
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
        if !es2_context {
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None);
            for parameter in [
                glow::UNPACK_ROW_LENGTH,
                glow::UNPACK_SKIP_ROWS,
                glow::UNPACK_SKIP_PIXELS,
            ] {
                gl.pixel_store_i32(parameter, 0);
            }
        }
        // A renderer without vertex array objects would read an attribute left on in its next draw.
        if level == GlLevel::Gles2 {
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, None);
            let attributes = u32::try_from(gl.get_parameter_i32(glow::MAX_VERTEX_ATTRIBS)).unwrap_or(0);
            for attribute in 0..attributes {
                gl.disable_vertex_attrib_array(attribute);
            }
        }
    }
}
