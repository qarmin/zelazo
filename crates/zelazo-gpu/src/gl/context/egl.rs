//! EGL, which makes the contexts on Linux and the BSDs.

use std::{
    ffi::{CStr, c_void},
    path::PathBuf,
    sync::{Condvar, Mutex, PoisonError},
};

pub(super) use glutin::api::egl::{
    config::Config,
    context::{NotCurrentContext, PossiblyCurrentContext},
    display::Display,
    surface::Surface,
};
use glutin::{
    config::GlConfig,
    display::GlDisplay,
    surface::{GlSurface, Rect, WindowSurface},
};
use raw_window_handle::{HasDisplayHandle, RawDisplayHandle, RawWindowHandle};

use super::text;
use crate::{gl::GlLevel, rects::PixelRect};

mod gpu_of;
pub(super) use self::gpu_of::GpuOf;
use self::gpu_of::display_render_node;

/// What makes the contexts, as the startup report names it.
pub const PLATFORM_API: &str = "EGL";

/// An EGL display `warm_up` initialized, with the handle it was made from: kept for the life of the process, since
/// dropping the last reference to one may terminate it.
struct Warm {
    display: Display,
    /// Read right away: Mesa answers `EGL_DEVICE_EXT` with no device once the display is gotten again.
    render_node: Option<PathBuf>,
    _native: Box<dyn Send>,
}
static WARMED: Mutex<Vec<Warm>> = Mutex::new(Vec::new());
/// Warm-ups started and not finished: a context waits for them rather than ask EGL for the display meanwhile.
#[expect(clippy::mutex_atomic, reason = "a context waits for it on the condvar")]
static WARMING: Mutex<usize> = Mutex::new(0);
static WARMED_ONE: Condvar = Condvar::new();

fn wait_for_warm_up() {
    let mut running = WARMING.lock().unwrap_or_else(PoisonError::into_inner);
    while *running > 0 {
        running = WARMED_ONE.wait(running).unwrap_or_else(PoisonError::into_inner);
    }
}

fn warmed() {
    let mut running = WARMING.lock().unwrap_or_else(PoisonError::into_inner);
    *running = running.saturating_sub(1);
    WARMED_ONE.notify_all();
}

/// Loads EGL and the driver and initializes the EGL display of `display` on another thread. On a weak device that
/// takes tens of milliseconds, which the application's first view and layout can use: `GlWindow::new` later gets
/// the same, already initialized display (EGL hands out one per native display), or waits for this to finish.
pub fn warm_up<D: HasDisplayHandle + Send + 'static>(display: D) {
    *WARMING.lock().unwrap_or_else(PoisonError::into_inner) += 1;
    // Without the thread the window's context starts EGL itself, as it would anyway.
    let spawned = std::thread::Builder::new()
        .name("zelazo-egl-warm-up".to_owned())
        .spawn(move || {
            if let Ok(handle) = display.display_handle().map(|handle| handle.as_raw()) {
                // SAFETY: the handle is of `display`, which is kept with the EGL display made from it.
                if let Ok(egl) = unsafe { Display::new(handle) } {
                    let warm = Warm {
                        render_node: display_render_node(&egl),
                        display: egl,
                        _native: Box::new(display),
                    };
                    WARMED.lock().unwrap_or_else(PoisonError::into_inner).push(warm);
                }
            }
            warmed();
            // The thread stays: when it ends, Vivante's EGL (i.MX6) gives a thread other than the main one no
            // display any more, and the render thread makes its context with this display.
            loop {
                std::thread::park();
            }
        });
    if spawned.is_err() {
        warmed();
    }
}

/// # Safety
///
/// The handles belong to a window and its display that outlive what is made of the result.
pub(super) unsafe fn open(display: RawDisplayHandle, _window: RawWindowHandle) -> Result<Display, String> {
    wait_for_warm_up();
    // SAFETY: the caller's contract.
    unsafe { Display::new(display) }.map_err(text)
}

/// The plainest config first.
pub(super) fn rank(config: &Config) -> impl Ord + use<> {
    (
        config.num_samples(),
        config.alpha_size(),
        config.depth_size(),
        config.stencil_size(),
    )
}

pub(super) fn proc_address(display: &Display, level: GlLevel, name: &CStr) -> *const c_void {
    // OpenGL ES 2.0 has program binaries only as an extension, whose functions take the same arguments.
    let extension = match name.to_bytes() {
        b"glGetProgramBinary" => Some(c"glGetProgramBinaryOES"),
        b"glProgramBinary" => Some(c"glProgramBinaryOES"),
        _ => None,
    };
    display.get_proc_address(extension.filter(|_| level == GlLevel::Gles2).unwrap_or(name))
}

/// EGL waits for the display in every swap unless told otherwise.
pub(super) const fn pace(_surface: &Surface<WindowSurface>, _context: &PossiblyCurrentContext) {}

/// Shows the back buffer, telling the compositor the changed regions of a surface `height` pixels high.
pub(super) fn present(
    surface: &Surface<WindowSurface>,
    context: &PossiblyCurrentContext,
    height: u32,
    damage: Option<&[PixelRect]>,
) -> glutin::error::Result<()> {
    let Some(regions) = damage.filter(|regions| !regions.is_empty()) else {
        return surface.swap_buffers(context);
    };
    // EGL counts rows from the bottom.
    let rects: Vec<Rect> = regions
        .iter()
        .map(|region| {
            let bottom = height.saturating_sub(region.y.saturating_add(region.height));
            let side = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
            Rect::new(side(region.x), side(bottom), side(region.width), side(region.height))
        })
        .collect();
    surface.swap_buffers_with_damage(context, &rects)
}
