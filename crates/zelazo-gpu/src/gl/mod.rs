//! The glow side of zelazo: the same display list and the same frames as the wgpu side, drawn with plain OpenGL
//! (`GlLevel`: OpenGL ES 3.0, OpenGL 3.3, or OpenGL ES 2.0 where there is nothing newer) for devices whose driver
//! wgpu cannot use. `GlSceneRenderer` draws a display list, `GlFramePresenter` holds the last frame as a texture and
//! copies it to the window.
//!
//! Every function taking a `glow::Context` expects that context to be current on the calling thread and to be the one
//! that made the objects it is used with; `GlWindow` and `GlHeadless` hand out theirs only when that holds.

mod blur;
mod cache;
#[cfg(any(windows, all(unix, not(target_vendor = "apple"), not(target_os = "android"))))]
mod context;
mod dmabuf;
mod external;
mod frame;
mod kinds;
mod media;
mod merge;
mod native;
mod pictures;
mod program;
mod resources;
mod scene;
mod timer;
#[cfg(not(any(windows, all(unix, not(target_vendor = "apple"), not(target_os = "android")))))]
mod unavailable;
mod vertices;
mod yuv;

use glow::HasContext;

#[cfg(any(windows, all(unix, not(target_vendor = "apple"), not(target_os = "android"))))]
pub use self::context::{GlHeadless, GlWindow, PLATFORM_API, warm_up};
#[cfg(not(any(windows, all(unix, not(target_vendor = "apple"), not(target_os = "android")))))]
pub use self::unavailable::{GlHeadless, GlWindow, PLATFORM_API, warm_up};
pub use self::{
    cache::{program_cache, set_program_cache},
    dmabuf::DmaBufImporter,
    frame::{GlFramePresenter, GlTarget},
    native::{GlDevice, GlPlanes},
    scene::GlSceneRenderer,
    timer::{GlTimeSource, GlTimer, GlTiming},
};
use crate::{error::GpuError, scene::FIRST_ATLAS_SIDE};

/// A size or a position as OpenGL takes it.
fn int(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// Which OpenGL a context speaks, and so how the renderers draw with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlLevel {
    /// One instanced quad per drawing, video converted by a pass.
    Gles3,
    /// OpenGL 3.3 core: drawn as `Gles3`.
    Desktop,
    /// No instancing, no integers in shaders, no vertex array objects: quads go as four vertices each, the planes of
    /// a video frame are luminance textures. Refused where fragment shaders lack 32-bit floats.
    Gles2,
}

impl GlLevel {
    /// In the order they are tried: OpenGL ES first where the drivers of small devices are, the desktop's own OpenGL
    /// first on Windows, whose drivers offer OpenGL ES only as an extension.
    pub const ALL: [Self; 3] = if cfg!(windows) {
        [Self::Desktop, Self::Gles3, Self::Gles2]
    } else {
        [Self::Gles3, Self::Desktop, Self::Gles2]
    };

    pub const fn name(self) -> &'static str {
        match self {
            Self::Gles3 => "OpenGL ES 3.0",
            Self::Desktop => "OpenGL 3.3",
            Self::Gles2 => "OpenGL ES 2.0",
        }
    }

    /// What `ZELAZO_GL_API` calls it: `gles3`, `gl` or `gles2`.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "gles3" => Some(Self::Gles3),
            "gl" => Some(Self::Desktop),
            "gles2" => Some(Self::Gles2),
            _ => None,
        }
    }

    /// One byte per pixel, read by shaders as red. OpenGL ES 3.0 still takes the luminance format of 2.0, and
    /// Vivante's driver writes it several times faster than R8 (the first glyphs of a list: 4 ms against 28 ms on a
    /// GC2000); core OpenGL has only red.
    const fn gray(self) -> Texels {
        match self {
            Self::Gles2 | Self::Gles3 => Texels {
                internal: glow::LUMINANCE,
                format: glow::LUMINANCE,
            },
            Self::Desktop => Texels {
                internal: glow::R8,
                format: glow::RED,
            },
        }
    }

    const fn rgba(self) -> Texels {
        match self {
            Self::Gles2 => Texels {
                internal: glow::RGBA,
                format: glow::RGBA,
            },
            Self::Gles3 | Self::Desktop => Texels {
                internal: glow::RGBA8,
                format: glow::RGBA,
            },
        }
    }
}

#[derive(Clone, Copy)]
struct Texels {
    internal: u32,
    format: u32,
}

impl GlLevel {
    /// Two bytes per pixel: red and green, or luminance and alpha on OpenGL ES 2.0.
    const fn pair(self) -> Texels {
        match self {
            Self::Gles2 => Texels {
                internal: glow::LUMINANCE_ALPHA,
                format: glow::LUMINANCE_ALPHA,
            },
            Self::Gles3 | Self::Desktop => Texels {
                internal: glow::RG8,
                format: glow::RG,
            },
        }
    }
}

/// What OpenGL ES 2.0 leaves optional and the pass cannot do without: fragment shaders compute distances in pixels
/// and unpack whole numbers of 24 bits, which takes 32-bit floats, and the glyph atlas is one texture.
pub(super) fn enough(gl: &glow::Context) -> Result<(), GpuError> {
    // SAFETY: the context is current (the module's contract).
    let (floats, side) = unsafe {
        (
            gl.get_shader_precision_format(glow::FRAGMENT_SHADER, glow::HIGH_FLOAT),
            gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE),
        )
    };
    let bits = floats.map_or(0, |format| format.precision);
    if bits < 23 {
        return Err(GpuError::Gl(format!(
            "fragment shaders have floats of {bits} bits of precision, the pass needs 23"
        )));
    }
    if u32::try_from(side).unwrap_or(0) < FIRST_ATLAS_SIDE {
        return Err(GpuError::Gl(format!(
            "textures are at most {side} pixels wide, the glyph atlas needs {FIRST_ATLAS_SIDE}"
        )));
    }
    Ok(())
}

/// An empty texture without mipmaps, left bound to the active unit.
fn texture(gl: &glow::Context, size: (u32, u32), texels: Texels, filter: u32) -> Result<glow::Texture, GpuError> {
    // SAFETY: the context is current (the module's contract); the texture is made here and no pixels are read.
    unsafe {
        let texture = gl.create_texture().map_err(GpuError::Gl)?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        for (parameter, value) in [
            (glow::TEXTURE_MIN_FILTER, filter),
            (glow::TEXTURE_MAG_FILTER, filter),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, parameter, value as i32);
        }
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            texels.internal as i32,
            int(size.0),
            int(size.1),
            0,
            texels.format,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(None),
        );
        Ok(texture)
    }
}

/// Writes tightly packed rows into a part of the texture bound to the active unit. `row_pixels` is the width of the
/// picture `data` starts a row of, when that is wider than the part written.
fn write_texels(
    gl: &glow::Context,
    level: GlLevel,
    texels: Texels,
    part: (u32, u32, u32, u32),
    row_pixels: u32,
    data: &[u8],
) {
    let (x, y, width, height) = part;
    let channels = match texels.format {
        glow::RED | glow::LUMINANCE => 1,
        glow::RG | glow::LUMINANCE_ALPHA => 2,
        _ => 4,
    };
    let (row, stride) = (width as usize * channels, row_pixels as usize * channels);
    let needed = (height as usize).saturating_sub(1) * stride + row;
    if width == 0 || height == 0 || width > row_pixels || data.len() < needed {
        return;
    }
    // OpenGL ES 2.0 cannot skip the rest of a wider row, so the part is packed first.
    let packed: Option<Vec<u8>> = (level == GlLevel::Gles2 && row_pixels != width).then(|| {
        let mut packed = Vec::with_capacity(row * height as usize);
        for line in data.chunks(stride).take(height as usize) {
            packed.extend_from_slice(line.get(..row).unwrap_or(line));
        }
        packed
    });
    // SAFETY: the context is current (the module's contract), and the bytes given hold every row the driver reads:
    // `data` was checked above against the row length set here, and `packed` has exactly the rows of the part.
    unsafe {
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        if level != GlLevel::Gles2 {
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, int(row_pixels));
        }
        gl.tex_sub_image_2d(
            glow::TEXTURE_2D,
            0,
            int(x),
            int(y),
            int(width),
            int(height),
            texels.format,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(packed.as_deref().unwrap_or(data))),
        );
        if level != GlLevel::Gles2 {
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
        }
    }
}

/// The state every pass starts from: nothing but the color buffer, written as the shader returns it.
fn plain_state(gl: &glow::Context, level: GlLevel, framebuffer: Option<glow::Framebuffer>, size: (u32, u32)) {
    // SAFETY: the context is current and made `framebuffer` (the module's contract).
    unsafe {
        gl.bind_framebuffer(glow::FRAMEBUFFER, framebuffer);
        gl.viewport(0, 0, int(size.0), int(size.1));
        for off in [
            glow::DEPTH_TEST,
            glow::STENCIL_TEST,
            glow::CULL_FACE,
            glow::DITHER,
            glow::SCISSOR_TEST,
            glow::BLEND,
        ] {
            gl.disable(off);
        }
        // The colors of a display list are already encoded for the display; OpenGL ES never encodes on its own.
        if level == GlLevel::Desktop {
            gl.disable(glow::FRAMEBUFFER_SRGB);
        }
        gl.color_mask(true, true, true, true);
    }
}

/// What the driver has to say about the calls since the last check.
fn check(gl: &glow::Context, doing: &str) -> Result<(), GpuError> {
    // SAFETY: the context is current (the module's contract).
    match unsafe { gl.get_error() } {
        glow::NO_ERROR => Ok(()),
        code => Err(GpuError::Gl(format!("{doing}: OpenGL error 0x{code:04x}"))),
    }
}
