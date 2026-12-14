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

    pub(crate) fn reads_window_size(&self) -> bool {
        self.window_read.load(Ordering::Relaxed)
    }
}
