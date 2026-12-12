use std::any::Any;
use std::fmt;
use std::sync::Arc;

use crate::frame::VideoFrame;

/// The modifier of a DMA-BUF whose rows simply follow each other, without tiling or compression.
pub const DRM_FORMAT_MOD_LINEAR: u64 = 0;

/// Where one plane of a frame lies in a DMA-BUF. The descriptor belongs to the surface and stays open while it lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DmaBufPlane {
    pub fd: i32,
    pub offset: u32,
    pub pitch: u32,
}

/// The planes of a frame in DMA-BUFs, one per plane of its `PixelFormat`. Each plane is imported by itself, as a
/// one-byte (`R8`) or, for interleaved chroma, two-byte (`GR88`) image, and converted by the same shader as uploaded
/// planes, so a hardware decoder's NV12 looks exactly as a software decoder's.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DmaBuf {
    pub modifier: u64,
    pub planes: Vec<DmaBufPlane>,
}

/// A decoded picture that stays in GPU memory, made by an external (hardware) decoder. The frame holds it until no
/// renderer needs it any more, so dropping it is where a decoder takes the surface back into its pool.
pub trait GpuSurface: Send + Sync + 'static {
    /// The surface as DMA-BUF planes, which an OpenGL renderer imports through EGL without a copy; `None` when the
    /// surface cannot be exported so.
    fn dma_buf(&self) -> Option<&DmaBuf> {
        None
    }

    /// The surface as a renderer's own textures, made on the device `RenderDevice::native` names: the wgpu renderer
    /// samples a `zelazo_gpu::WgpuPlanes` without a copy, the OpenGL renderer asks a `zelazo_gpu::gl::GlPlanes` for
    /// textures of its context (tried before `dma_buf`). A renderer that does not know the type downloads.
    fn native(&self) -> Option<&dyn Any> {
        None
    }

    /// The picture copied to RAM, in the frame's format and size: for the CPU renderer, screenshots and renderers
    /// that cannot import the surface. Called at most once per frame; `None` leaves the frame transparent.
    fn download(&self) -> Option<VideoFrame>;
}

/// What a window draws its video with, for a decoder that wants to decode on the same GPU and hand its surfaces over.
#[derive(Clone, Default)]
pub struct RenderDevice {
    /// Renderer, version and driver as they name themselves.
    pub description: String,
    /// The DRM render node of the GPU (`/dev/dri/renderD128`), where the platform tells it.
    pub drm_render_node: Option<std::path::PathBuf>,
    /// Frames of `VideoFrame::from_surface` with a `DmaBuf` are drawn without a copy to RAM.
    pub imports_dma_buf: bool,
    /// The renderer's own device, for textures that `GpuSurface::native` hands back: `zelazo_gpu::WgpuDevice` when
    /// wgpu draws, `zelazo_gpu::gl::GlDevice` when OpenGL does.
    pub native: Option<Arc<dyn Any + Send + Sync>>,
}

impl RenderDevice {
    /// The renderer's own device as `T`, when it is one.
    pub fn native<T: Any>(&self) -> Option<&T> {
        self.native.as_deref()?.downcast_ref()
    }
}

impl PartialEq for RenderDevice {
    fn eq(&self, other: &Self) -> bool {
        let native = match (&self.native, &other.native) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        native
            && (&self.description, &self.drm_render_node, self.imports_dma_buf)
                == (&other.description, &other.drm_render_node, other.imports_dma_buf)
    }
}

impl fmt::Debug for RenderDevice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RenderDevice")
            .field("description", &self.description)
            .field("drm_render_node", &self.drm_render_node)
            .field("imports_dma_buf", &self.imports_dma_buf)
            .field("native", &self.native.is_some())
            .finish()
    }
}
