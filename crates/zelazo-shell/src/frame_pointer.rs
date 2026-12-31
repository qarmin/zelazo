//! The main button on the title bar winit draws on Wayland (`docs/EXTERNAL_DEPS.md`, WI-20). That title bar closes the
//! window on any release over its close button, wherever the press was, and mutter moves the pointer from the content to
//! the title bar with the button held; the window also never hears of a release there. A `wl_pointer` of our own sees
//! where each press and release was.

use winit::{event_loop::ActiveEventLoop, window::Window};

#[cfg(all(target_os = "linux", feature = "wayland"))]
mod clicks;
#[cfg(all(target_os = "linux", feature = "wayland"))]
mod wayland;

/// Watches the pointer where winit draws title bars, and does nothing anywhere else.
#[derive(Default)]
pub(crate) struct FramePointer {
    #[cfg(all(target_os = "linux", feature = "wayland"))]
    listener: Option<wayland::Listener>,
}

#[cfg(all(target_os = "linux", feature = "wayland"))]
impl FramePointer {
    pub(crate) fn new(event_loop: &ActiveEventLoop) -> Self {
        if crate::decorations::system_decorates(event_loop) {
            return Self::default();
        }
        let listener = wayland::Listener::new(event_loop)
            .inspect_err(|error| log::warn!("clicks on the title bar are not checked: {error}"))
            .ok();
        Self { listener }
    }

    /// Takes in what the pointer did since the last call.
    pub(crate) fn follow(&mut self) {
        if let Some(listener) = &mut self.listener {
            listener.follow();
        }
    }

    /// Whether a button pressed in the content of a window was let go outside it, which no window has heard of yet.
    pub(crate) fn release_is_lost(&self) -> bool {
        self.listener
            .as_ref()
            .is_some_and(|listener| listener.clicks.lost.is_some())
    }

    /// Whether that window is `window`; told once.
    pub(crate) fn take_lost_release(&mut self, window: &Window) -> bool {
        self.listener.as_mut().is_some_and(|listener| {
            let lost = listener.clicks.lost;
            lost.is_some() && lost == wayland::surface_of(window) && listener.clicks.lost.take().is_some()
        })
    }

    /// Whether the wish to close `window` that just came is of a release over the close button without a press on it.
    pub(crate) fn is_stray_close(&self, window: &Window) -> bool {
        let width = f64::from(window.inner_size().width) / window.scale_factor();
        self.listener
            .as_ref()
            .is_some_and(|listener| listener.clicks.is_stray(width, wayland::now_ms()))
    }
}

#[cfg(not(all(target_os = "linux", feature = "wayland")))]
#[expect(
    clippy::unused_self,
    clippy::needless_pass_by_ref_mut,
    reason = "the same calls as on Wayland"
)]
impl FramePointer {
    pub(crate) fn new(_event_loop: &ActiveEventLoop) -> Self {
        Self::default()
    }

    pub(crate) fn follow(&mut self) {}

    pub(crate) fn release_is_lost(&self) -> bool {
        false
    }

    pub(crate) fn take_lost_release(&mut self, _window: &Window) -> bool {
        false
    }

    pub(crate) fn is_stray_close(&self, _window: &Window) -> bool {
        false
    }
}
