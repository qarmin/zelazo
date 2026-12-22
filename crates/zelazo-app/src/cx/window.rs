use std::sync::atomic::Ordering;

use super::ViewCx;

impl ViewCx {
    /// The size of the main window in units of layout (width, height), as the user left it; (0, 0) before the first
    /// frame. A view that asks is built again when the window is resized.
    pub fn window_size(&self) -> (f32, f32) {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.window_read.store(true, Ordering::Relaxed);
        self.window
    }

    pub(crate) fn set_window_size(&mut self, size: (f32, f32)) -> bool {
        let changed = self.window != size;
        self.window = size;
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

    /// How the main window is framed: whether the view has to draw a title bar and borders itself, and whether the
    /// window is maximized. A view that asks is built again when it changes.
    pub fn window_frame(&self) -> crate::WindowFrame {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.window_read.store(true, Ordering::Relaxed);
        self.window_frame
    }

    pub(crate) fn set_window_frame(&mut self, frame: crate::WindowFrame) -> bool {
        let changed = self.window_frame != frame;
        self.window_frame = frame;
        changed
    }

    pub(crate) fn reads_window_size(&self) -> bool {
        self.window_read.load(Ordering::Relaxed)
    }
}
