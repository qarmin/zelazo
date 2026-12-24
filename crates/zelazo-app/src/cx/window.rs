use std::sync::atomic::Ordering;

use super::ViewCx;
use crate::WindowState;

impl ViewCx {
    /// The size of the main window in units of layout (width, height), as the user left it; (0, 0) before the first
    /// frame. A view that asks is built again when the window is resized.
    pub fn window_size(&self) -> (f32, f32) {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.window_read.store(true, Ordering::Relaxed);
        (self.window.width, self.window.height)
    }

    /// The main window as it is now: its size and scale, whether it has the keyboard, is maximized or fills the
    /// monitor, and whether the view has to draw a title bar and borders itself. A view that asks is built again when
    /// any of it changes.
    pub fn window(&self) -> WindowState {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.window_read.store(true, Ordering::Relaxed);
        self.window
    }

    pub(crate) fn set_window(&mut self, window: WindowState) -> bool {
        let changed = self.window != window;
        self.window = window;
        changed
    }

    /// What the system covers at the edges of the main window, in units of layout (the status and navigation bars, a
    /// camera cut-out): content that must stay visible and reachable is padded by it. All zero on a desktop. A view
    /// that asks is built again when it changes (rotation, the bars hiding).
    pub fn safe_area(&self) -> zelazo_ir::Edges<f32> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.window_read.store(true, Ordering::Relaxed);
        self.safe_area
    }

    pub(crate) fn set_safe_area(&mut self, area: zelazo_ir::Edges<f32>) -> bool {
        let changed = self.safe_area != area;
        self.safe_area = area;
        changed
    }

    /// The accent color the user chose in the system's settings (the portal's `accent-color`), or `None` where the
    /// system has none. A theme does not follow it by itself: a view that wants to, builds its accent from it.
    pub fn system_accent(&self) -> Option<zelazo_theme::Color> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.system_accent
    }

    pub(crate) fn set_system_accent(&mut self, accent: Option<zelazo_theme::Color>) -> bool {
        let changed = self.system_accent != accent;
        self.system_accent = accent;
        changed
    }

    pub(crate) fn reads_window(&self) -> bool {
        self.window_read.load(Ordering::Relaxed)
    }
}
