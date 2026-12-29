//! WGL, which makes the contexts on Windows.

use std::ffi::{CStr, c_void};

pub(super) use glutin::api::wgl::{
    config::Config,
    context::{NotCurrentContext, PossiblyCurrentContext},
    display::Display,
    surface::Surface,
};
use glutin::{
    config::{ColorBufferType, GlConfig},
    display::{GetDisplayExtensions, GlDisplay},
    surface::{GlSurface, SwapInterval, WindowSurface},
};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

use super::text;
use crate::{
    gl::{DmaBufImporter, GlLevel},
    rects::PixelRect,
};

/// What makes the contexts, as the startup report names it.
pub const PLATFORM_API: &str = "WGL";

const PLAIN_COLOR_BITS: u32 = 24;

/// Nothing can start early: WGL finds the driver through a window.
pub fn warm_up<D>(_display: D) {}

/// The display of `window`, refused before the window is touched where Windows has only its own OpenGL 1.1 (no
/// driver, a remote desktop): the pixel format of a window is set for good, and the CPU renderer comes next.
///
/// # Safety
///
/// The handles belong to a window that outlives what is made of the result.
pub(super) unsafe fn open(display: RawDisplayHandle, window: RawWindowHandle) -> Result<Display, String> {
    // Glutin takes the module of the window for granted and panics without it.
    if !matches!(window, RawWindowHandle::Win32(handle) if handle.hinstance.is_some()) {
        return Err("the window has no Win32 handle with its module".to_owned());
    }
    // SAFETY: the caller's contract.
    let display = unsafe { Display::new(display, Some(window)) }.map_err(text)?;
    if display.extensions().contains("WGL_ARB_create_context") {
        Ok(display)
    } else {
        Err("no OpenGL driver of a graphics card, only the OpenGL 1.1 of Windows".to_owned())
    }
}

/// The format of a driver before one drawn in software, eight bits a color, then the plainest. It does not depend on
/// the level, so every level tried on a window asks for the one pixel format the window can ever have.
pub(super) fn rank(config: &Config) -> impl Ord + use<> {
    let bits = match config.color_buffer_type() {
        Some(ColorBufferType::Rgb { r_size, g_size, b_size }) => {
            [r_size, g_size, b_size].into_iter().map(u32::from).sum()
        }
        _ => 0,
    };
    (
        !config.hardware_accelerated(),
        bits.abs_diff(PLAIN_COLOR_BITS),
        config.num_samples(),
        config.alpha_size(),
        config.depth_size(),
        config.stencil_size(),
    )
}

pub(super) fn proc_address(display: &Display, _level: GlLevel, name: &CStr) -> *const c_void {
    let address = display.get_proc_address(name);
    // Some drivers answer a name they do not know with a small number or -1 instead of null.
    if matches!(address as isize, -1..=3) {
        std::ptr::null()
    } else {
        address
    }
}

/// Every swap waits for the display, whatever the default of the driver; one that cannot be told keeps its own.
pub(super) fn pace(surface: &Surface<WindowSurface>, context: &PossiblyCurrentContext) {
    drop(surface.set_swap_interval(context, SwapInterval::Wait(std::num::NonZeroU32::MIN)));
}

/// Shows the back buffer whole: WGL takes no damage, and it tells no age of a buffer, so none is ever given.
pub(super) fn present(
    surface: &Surface<WindowSurface>,
    context: &PossiblyCurrentContext,
    _height: u32,
    _damage: Option<&[PixelRect]>,
) -> glutin::error::Result<()> {
    surface.swap_buffers(context)
}

/// Windows has neither DMA-BUFs nor render nodes.
#[derive(Clone, Default)]
pub(super) struct GpuOf {
    pub(super) importer: Option<DmaBufImporter>,
    pub(super) render_node: Option<std::path::PathBuf>,
}

impl GpuOf {
    pub(super) fn of(_display: &Display, _gl: &glow::Context) -> Self {
        Self::default()
    }
}
