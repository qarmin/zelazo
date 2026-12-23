//! What the window tells the runtime and what it gives back: its size, focus, covered edges, picture and end.

use super::{App, PictureAnswer, Runtime};
use crate::{
    log::Source,
    task::{WindowPicture, is_cancelled},
    window_request::WindowPlacement,
};

impl<A: App> Runtime<A> {
    /// Tells the runtime the size of the main window in units of layout. A change goes to [`App::window_resized`];
    /// a view that read the size is built again. Returns whether anything changed.
    pub fn set_window_size(&mut self, width: f32, height: f32) -> bool {
        if !self.cx.set_window_size((width, height)) {
            return false;
        }
        match self.app.window_resized(width, height) {
            Some(msg) => self.send(msg),
            None if self.cx.reads_window_size() => {
                self.cx.forget_memos();
                self.rebuild();
            }
            None => {}
        }
        true
    }

    /// Tells the runtime that the main window gained or lost the focus (see [`App::window_focused`]). Returns whether a
    /// message was sent.
    pub fn set_window_focused(&mut self, focused: bool) -> bool {
        let Some(msg) = self.app.window_focused(focused) else {
            return false;
        };
        self.send(msg);
        true
    }

    /// Tells the runtime what the system covers at the edges of the main window, in units of layout (see
    /// [`crate::ViewCx::safe_area`]). A view that read it is built again. Returns whether anything changed.
    pub fn set_safe_area(&mut self, area: zelazo_ir::Edges<f32>) -> bool {
        if !self.cx.set_safe_area(area) {
            return false;
        }
        // An on-screen keyboard that came up after the focus did covers the focused field: reveal it again.
        if self.ui.focus.is_some() {
            self.ui.focus_moves += 1;
        }
        if self.cx.reads_window_size() {
            self.cx.forget_memos();
            self.rebuild();
        }
        true
    }

    /// The window is closing: gives the application its last word, once (see [`App::on_close`]).
    pub fn close(&mut self) {
        self.app.on_close(self.placement);
    }

    /// The user asked to close the main window. Returns whether it closes now, which is up to whoever has the window
    /// (then [`Self::close`]); an application with something to settle first got its message instead (see
    /// [`App::close_requested`]).
    pub fn ask_to_close(&mut self) -> bool {
        match self.app.close_requested() {
            Some(msg) => {
                self.send(msg);
                false
            }
            None => true,
        }
    }

    /// Where the main window is now, for [`App::on_close`].
    pub fn set_window_placement(&mut self, placement: WindowPlacement) {
        self.placement = Some(placement);
    }

    /// Whether an update waits for the picture of the current frame (see [`crate::Task::window_picture`]).
    pub fn wants_window_picture(&self) -> bool {
        !self.pictures.is_empty()
    }

    /// Gives the picture of the current frame to every update that asked for one; returns how many messages that was.
    pub fn give_window_picture(&mut self, picture: &WindowPicture) -> usize {
        let mut answers = std::mem::take(&mut self.pictures);
        answers.retain(|asked| !is_cancelled(asked.ticket.as_ref()));
        let given = answers.len();
        for PictureAnswer { answer, .. } in answers {
            self.apply(answer(picture.clone()), Source::Task);
        }
        given
    }
}
