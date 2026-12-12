//! Planes of a decoder's DMA-BUF made textures through EGL images, so a hardware-decoded frame is converted on the
//! GPU straight from the decoder's memory.

use std::ffi::c_void;

use glow::HasContext;
use zelazo_video::{ColorMatrix, DmaBuf, DmaBufPlane, PixelFormat};

use super::{GlSceneRenderer, int};

const EGL_NONE: i32 = 0x3038;
const EGL_WIDTH: i32 = 0x3057;
const EGL_HEIGHT: i32 = 0x3056;
const EGL_LINUX_DMA_BUF_EXT: u32 = 0x3270;
const EGL_LINUX_DRM_FOURCC_EXT: i32 = 0x3271;
const EGL_DMA_BUF_PLANE0_FD_EXT: i32 = 0x3272;
const EGL_DMA_BUF_PLANE0_OFFSET_EXT: i32 = 0x3273;
const EGL_DMA_BUF_PLANE0_PITCH_EXT: i32 = 0x3274;
const EGL_DMA_BUF_PLANE0_MODIFIER_LO_EXT: i32 = 0x3443;
const EGL_DMA_BUF_PLANE0_MODIFIER_HI_EXT: i32 = 0x3444;
const EGL_YUV_COLOR_SPACE_HINT_EXT: i32 = 0x327B;
const EGL_SAMPLE_RANGE_HINT_EXT: i32 = 0x327C;
const EGL_YUV_CHROMA_HORIZONTAL_SITING_HINT_EXT: i32 = 0x327D;
const EGL_YUV_CHROMA_VERTICAL_SITING_HINT_EXT: i32 = 0x327E;
const EGL_ITU_REC601_EXT: i32 = 0x327F;
const EGL_ITU_REC709_EXT: i32 = 0x3280;
const EGL_YUV_FULL_RANGE_EXT: i32 = 0x3282;
const EGL_YUV_NARROW_RANGE_EXT: i32 = 0x3283;
const EGL_YUV_CHROMA_SITING_0_EXT: i32 = 0x3284;
/// Where the attributes of plane `n` are: plane 0's plus three for each plane before it (fd, offset, pitch).
const PLANE_STRIDE: i32 = 3;
const MODIFIER_STRIDE: i32 = 2;
pub(super) const TEXTURE_EXTERNAL_OES: u32 = 0x8D65;
/// A modifier that says nothing: the driver takes the layout the buffer was allocated with.
const DRM_FORMAT_MOD_INVALID: u64 = 0x00ff_ffff_ffff_ffff;

const fn fourcc(code: [u8; 4]) -> i32 {
    i32::from_le_bytes(code)
}

type CreateImage =
    unsafe extern "system" fn(*const c_void, *const c_void, u32, *const c_void, *const i32) -> *const c_void;
type DestroyImage = unsafe extern "system" fn(*const c_void, *const c_void) -> u32;
type TargetTexture = unsafe extern "system" fn(u32, *const c_void);

/// The EGL functions that import a DMA-BUF, of the display a context was made on.
#[derive(Clone, Copy)]
pub struct DmaBufImporter {
    display: *const c_void,
    create: CreateImage,
    destroy: DestroyImage,
    target: TargetTexture,
    modifiers: bool,
    /// The context samples images of YUV formats converted (`GL_OES_EGL_image_external`).
    external: bool,
    whole_first: bool,
}

// SAFETY: the display and the functions are process-wide EGL handles; every call goes through a context that is
// current on the calling thread (the module's contract).
unsafe impl Send for DmaBufImporter {}

impl DmaBufImporter {
    /// From the EGL display `display` and a loader of its functions; `None` when EGL or the context lack an
    /// extension the import needs (`EGL_EXT_image_dma_buf_import`, `GL_OES_EGL_image`).
    ///
    /// # Safety
    ///
    /// `display` is an initialized EGL display that outlives the importer, `proc_address` resolves names on it, and
    /// `gl` is a context of that display, current on this thread.
    #[cfg_attr(
        not(all(unix, not(target_vendor = "apple"), not(target_os = "android"))),
        expect(dead_code, reason = "only an EGL context makes one")
    )]
    pub(super) unsafe fn new(
        display: *const c_void,
        egl_extensions: &dyn Fn(&str) -> bool,
        proc_address: &dyn Fn(&std::ffi::CStr) -> *const c_void,
        gl: &glow::Context,
    ) -> Option<Self> {
        let gl_image = gl.supported_extensions().contains("GL_OES_EGL_image");
        if !(egl_extensions("EGL_EXT_image_dma_buf_import") && gl_image) {
            return None;
        }
        let (create, destroy, target) = (
            proc_address(c"eglCreateImageKHR"),
            proc_address(c"eglDestroyImageKHR"),
            proc_address(c"glEGLImageTargetTexture2DOES"),
        );
        if create.is_null() || destroy.is_null() || target.is_null() {
            return None;
        }
        // SAFETY: the names resolved on this display to the functions of these signatures (EGL_KHR_image_base,
        // GL_OES_EGL_image).
        unsafe {
            Some(Self {
                display,
                create: std::mem::transmute::<*const c_void, CreateImage>(create),
                destroy: std::mem::transmute::<*const c_void, DestroyImage>(destroy),
                target: std::mem::transmute::<*const c_void, TargetTexture>(target),
                modifiers: egl_extensions("EGL_EXT_image_dma_buf_import_modifiers"),
                external: gl.supported_extensions().contains("GL_OES_EGL_image_external"),
                whole_first: false,
            })
        }
    }

    /// Frames are imported whole first (the driver converts them) and plane by plane only where that fails: to see
    /// on a device what the way for drivers that refuse planes gives.
    #[must_use]
    pub const fn whole_first(mut self) -> Self {
        self.whole_first = true;
        self
    }

    /// The frame as planes (`Imported::Planes`) or whole (`Imported::Whole`), in the order this importer tries them.
    pub(super) fn import_any(
        &self,
        gl: &glow::Context,
        frame: &zelazo_video::VideoFrame,
        dma_buf: &DmaBuf,
        whole: bool,
    ) -> Option<Imported> {
        let size = (frame.width(), frame.height());
        let planes = || self.import(gl, frame.format(), size, dma_buf).map(Imported::Planes);
        let image = || {
            whole
                .then(|| self.import_whole(gl, (frame.format(), frame.matrix()), size, dma_buf))
                .flatten()
                .map(Imported::Whole)
        };
        if self.whole_first {
            image().or_else(planes)
        } else {
            planes().or_else(image)
        }
    }

    /// One texture per plane of `dma_buf`, sampled at its nearest texels; `None`, with nothing left behind, when the
    /// driver refuses a plane.
    pub(super) fn import(
        &self,
        gl: &glow::Context,
        format: PixelFormat,
        size: (u32, u32),
        dma_buf: &DmaBuf,
    ) -> Option<Vec<(glow::Texture, (u32, u32))>> {
        let mut textures = Vec::new();
        for (index, plane) in dma_buf.planes.iter().enumerate() {
            let side = format.plane_size(index, size.0, size.1);
            let code = match format.texel_bytes(index) {
                4 => *b"AB24",
                2 => *b"GR88",
                _ => *b"R8  ",
            };
            let image = self
                .attributes(side, code, std::slice::from_ref(plane), dma_buf.modifier)
                .and_then(|attributes| self.image(gl, glow::TEXTURE_2D, &attributes));
            match image {
                Some(texture) => textures.push((texture, side)),
                None => {
                    Self::release(gl, textures);
                    return None;
                }
            }
        }
        Some(textures)
    }

    /// The whole frame as one image of its YUV format, sampled converted to RGB by the driver through
    /// `TEXTURE_EXTERNAL_OES`: for drivers that refuse the planes one by one. `None` for a format without such a
    /// fourcc, or when the driver refuses it too.
    pub(super) fn import_whole(
        &self,
        gl: &glow::Context,
        (format, matrix): (PixelFormat, ColorMatrix),
        size: (u32, u32),
        dma_buf: &DmaBuf,
    ) -> Option<glow::Texture> {
        if !self.external {
            return None;
        }
        let code = match format {
            PixelFormat::Nv12 => *b"NV12",
            PixelFormat::Nv16 => *b"NV16",
            PixelFormat::I420 => *b"YU12",
            PixelFormat::I422 => *b"YU16",
            PixelFormat::I444 => *b"YU24",
            PixelFormat::Gray8 | PixelFormat::Rgba8 => return None,
        };
        let mut attributes = self.attributes(size, code, &dma_buf.planes, dma_buf.modifier)?;
        attributes.pop();
        let (space, range) = match matrix {
            ColorMatrix::Bt601Limited => (EGL_ITU_REC601_EXT, EGL_YUV_NARROW_RANGE_EXT),
            ColorMatrix::Bt601Full => (EGL_ITU_REC601_EXT, EGL_YUV_FULL_RANGE_EXT),
            ColorMatrix::Bt709Limited => (EGL_ITU_REC709_EXT, EGL_YUV_NARROW_RANGE_EXT),
            ColorMatrix::Bt709Full => (EGL_ITU_REC709_EXT, EGL_YUV_FULL_RANGE_EXT),
        };
        attributes.extend([
            EGL_YUV_COLOR_SPACE_HINT_EXT,
            space,
            EGL_SAMPLE_RANGE_HINT_EXT,
            range,
            EGL_YUV_CHROMA_HORIZONTAL_SITING_HINT_EXT,
            EGL_YUV_CHROMA_SITING_0_EXT,
            EGL_YUV_CHROMA_VERTICAL_SITING_HINT_EXT,
            EGL_YUV_CHROMA_SITING_0_EXT,
            EGL_NONE,
        ]);
        self.image(gl, TEXTURE_EXTERNAL_OES, &attributes)
    }

    /// The attributes of an image of `planes`, ending in `EGL_NONE`; `None` for a modifier EGL cannot be told.
    fn attributes(
        &self,
        (width, height): (u32, u32),
        code: [u8; 4],
        planes: &[DmaBufPlane],
        modifier: u64,
    ) -> Option<Vec<i32>> {
        let mut attributes = vec![
            EGL_WIDTH,
            int(width),
            EGL_HEIGHT,
            int(height),
            EGL_LINUX_DRM_FOURCC_EXT,
            fourcc(code),
        ];
        let says_modifier = modifier != DRM_FORMAT_MOD_INVALID;
        if says_modifier && modifier != 0 && !self.modifiers {
            return None;
        }
        for (index, plane) in (0_i32..).zip(planes) {
            attributes.extend([
                EGL_DMA_BUF_PLANE0_FD_EXT + PLANE_STRIDE * index,
                plane.fd,
                EGL_DMA_BUF_PLANE0_OFFSET_EXT + PLANE_STRIDE * index,
                i32::try_from(plane.offset).ok()?,
                EGL_DMA_BUF_PLANE0_PITCH_EXT + PLANE_STRIDE * index,
                i32::try_from(plane.pitch).ok()?,
            ]);
            if self.modifiers && says_modifier {
                let [low, high] = [modifier as u32, (modifier >> 32) as u32].map(|half| half as i32);
                attributes.extend([
                    EGL_DMA_BUF_PLANE0_MODIFIER_LO_EXT + MODIFIER_STRIDE * index,
                    low,
                    EGL_DMA_BUF_PLANE0_MODIFIER_HI_EXT + MODIFIER_STRIDE * index,
                    high,
                ]);
            }
        }
        attributes.push(EGL_NONE);
        Some(attributes)
    }

    fn image(&self, gl: &glow::Context, target: u32, attributes: &[i32]) -> Option<glow::Texture> {
        // SAFETY: the display is initialized (`new`), the attribute list ends with EGL_NONE, and the descriptor in it
        // belongs to a surface the frame keeps alive; a texture made from the image keeps its memory after the image
        // is destroyed, and the context is current (the module's contract).
        unsafe {
            while gl.get_error() != glow::NO_ERROR {}
            let image = (self.create)(
                self.display,
                std::ptr::null(),
                EGL_LINUX_DMA_BUF_EXT,
                std::ptr::null(),
                attributes.as_ptr(),
            );
            if image.is_null() {
                return None;
            }
            let texture = gl.create_texture().ok();
            if let Some(texture) = texture {
                gl.bind_texture(target, Some(texture));
                for parameter in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                    gl.tex_parameter_i32(target, parameter, glow::NEAREST as i32);
                }
                for parameter in [glow::TEXTURE_WRAP_S, glow::TEXTURE_WRAP_T] {
                    gl.tex_parameter_i32(target, parameter, glow::CLAMP_TO_EDGE as i32);
                }
                (self.target)(target, image);
            }
            (self.destroy)(self.display, image);
            let refused = gl.get_error() != glow::NO_ERROR;
            match texture {
                Some(texture) if refused => {
                    gl.delete_texture(texture);
                    None
                }
                texture => texture,
            }
        }
    }

    fn release(gl: &glow::Context, textures: Vec<(glow::Texture, (u32, u32))>) {
        for (texture, _) in textures {
            // SAFETY: the context is current and made the texture (the module's contract).
            unsafe { gl.delete_texture(texture) };
        }
    }
}

/// The textures a frame in GPU memory was imported as.
pub(super) enum Imported {
    /// One per plane, converted by zelazo's own pass.
    Planes(Vec<(glow::Texture, (u32, u32))>),
    /// The whole frame as an external image the driver converts.
    Whole(glow::Texture),
}

impl GlSceneRenderer {
    /// Frames in a decoder's DMA-BUF are imported with `importer` (of the window's context) from now on; without one
    /// they are downloaded and uploaded as planes.
    pub fn set_dma_buf_importer(&mut self, importer: Option<DmaBufImporter>) {
        self.media.set_importer(importer);
    }

    pub const fn imports_dma_buf(&self) -> bool {
        self.media.imports_dma_buf()
    }
}
