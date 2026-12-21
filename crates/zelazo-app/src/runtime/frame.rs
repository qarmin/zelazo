//! The frame of the main window: what the shell tells the view about it and what updates ask of the window manager.

use super::{App, Runtime};
use crate::{WindowFrame, WindowRequest};

impl<A: App> Runtime<A> {
    /// What updates asked of the window manager since the last call (see [`crate::Task::window`]); the window does it.
    pub fn take_window_requests(&mut self) -> Vec<WindowRequest> {
        std::mem::take(&mut self.window_requests)
    }

    /// Tells the view how the main window is framed (see [`crate::ViewCx::window_frame`]). A view that read it is built
    /// again. Returns whether anything changed.
    pub fn set_window_frame(&mut self, frame: WindowFrame) -> bool {
        if !self.cx.set_window_frame(frame) {
            return false;
        }
        if self.cx.reads_window_size() {
            self.cx.forget_memos();
            self.rebuild();
        }
        true
    }
}
