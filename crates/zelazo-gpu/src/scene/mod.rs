//! What both GPU renderers draw a display list with: the instances of its quads, the glyph atlas, the shapes, the
//! media as pixels and the runs of quads per texture. `SceneRenderer` draws it with wgpu in one instanced pass, the
//! same commands the CPU renderer draws.

pub(crate) mod atlas;
pub(crate) mod backdrop;
pub(crate) mod batch;
pub(crate) mod big_glyphs;
#[cfg(feature = "wgpu")]
mod blur;
#[cfg(feature = "wgpu")]
pub(crate) mod dmabuf;
#[cfg(feature = "wgpu")]
mod frame;
pub(crate) mod instances;
#[cfg(feature = "wgpu")]
mod media;
pub(crate) mod pixels;
#[cfg(feature = "wgpu")]
mod renderer;
pub(crate) mod shapes;
pub(crate) mod triangles;
#[cfg(feature = "wgpu")]
mod yuv;

#[cfg(feature = "wgpu")]
pub use self::renderer::SceneRenderer;

/// Side of the glyph atlas a renderer starts with (256 KB): room for the glyphs of most screens.
pub(crate) const FIRST_ATLAS_SIDE: u32 = 512;
/// The atlas doubles while a frame does not fit, up to this side (16 MB) or the device's limit, and is only emptied
/// when it cannot grow any more.
pub(crate) const MAX_ATLAS_SIDE: u32 = 4096;
pub(crate) const INITIAL_INSTANCES: usize = 1024;
/// More changed runs of quads than this go to the GPU as one piece.
pub(crate) const MAX_UPLOADS: usize = 64;

pub(crate) use crate::stats::SceneFrameStats;
