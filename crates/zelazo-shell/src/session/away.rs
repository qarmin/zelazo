//! What is over when the window loses the keyboard or goes out of sight: the system tells of no key and no button that is
//! let go over another window.

use zelazo_app::App;

use super::Session;

impl<A: App> Session<A> {
    /// The window lost the keyboard (`false`) or has it again.
    pub(crate) fn focus_moved(&mut self, focused: bool) {
        if focused {
            // A button down since before, whose release never came; a new press would have cleared the mark.
            if self.held_at_blur {
                self.drop_press();
            }
            return;
        }
        self.hidden_by_typing = false;
        // The button stays: a drag may go on over the window of somebody else, and most systems tell its end.
        self.held_at_blur = self.held.is_some();
        let result = self.harness_mut().release_keys();
        self.settle(result);
        self.ime_finish();
    }

    /// Nothing is under the pointer of a window nobody sees; what it covered is found again by the next move. A window
    /// that is `gone` from the screen, not only covered by another one, has no button held either.
    pub fn out_of_sight(&mut self, gone: bool) {
        if gone && self.held.is_some() {
            self.drop_press();
        }
        self.pointer_left();
    }

    fn drop_press(&mut self) {
        self.held_at_blur = false;
        if self.fingers.is_pressing() {
            return;
        }
        // Where the pointer moved before is still applied.
        self.harness_mut();
        self.held = None;
        self.clicks.cancel();
        self.harness_mut().cancel_press();
    }
}
