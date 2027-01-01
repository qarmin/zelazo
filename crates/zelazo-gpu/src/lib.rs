//! The GPU side of zelazo, two backends of one design behind cargo features. `wgpu`: `SceneRenderer` draws a display
//! list on the GPU, `FramePresenter` shows a frame painted by the CPU renderer (one texture, only the damaged regions
//! uploaded), both on one device. `glow` (module `gl`): the same pair drawn with OpenGL ES 3.0 / OpenGL 3.3 / OpenGL
//! ES 2.0, for devices whose driver wgpu cannot use. An application that needs one of them builds only that one.
//! `verify` draws a display list without a window and says whether a renderer draws it right.

#[cfg(feature = "wgpu")]
mod context;
mod error;
#[cfg(feature = "wgpu")]
mod fault;
#[cfg(feature = "glow")]
pub mod gl;
#[cfg(feature = "wgpu")]
mod native;
#[cfg(feature = "wgpu")]
mod present;
#[cfg(feature = "wgpu")]
mod readback;
mod rects;
#[cfg(any(feature = "wgpu", feature = "glow"))]
mod scene;
mod stats;
#[cfg(feature = "wgpu")]
mod timer;
// A browser gives a device only through promises, so nothing draws there without a window.
#[cfg(all(any(feature = "wgpu", feature = "glow"), not(target_family = "wasm")))]
pub mod verify;

#[cfg(feature = "wgpu")]
pub use context::{Gpu, SOFTWARE_VARIABLE, software_plan, window_plan};
pub use error::{Attempt, GpuError};
#[cfg(feature = "wgpu")]
pub use native::{WgpuDevice, WgpuPlanes};
#[cfg(feature = "wgpu")]
pub use present::FramePresenter;
#[cfg(feature = "wgpu")]
pub use readback::{OffscreenTarget, read_pixels};
pub use rects::{PixelRect, UploadStats, merged_regions};
#[cfg(feature = "wgpu")]
pub use scene::SceneRenderer;
pub use stats::SceneFrameStats;
#[cfg(feature = "wgpu")]
pub use timer::{GpuTimer, TIMER_FEATURES, Timed, Timing};
#[cfg(feature = "wgpu")]
pub use wgpu;
