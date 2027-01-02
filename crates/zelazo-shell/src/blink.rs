//! The blinking text caret and the pointer's shape: the two things a window shows that no message of the
//! application causes.

use zelazo_app::App;
use zelazo_ir::Cursor;

use crate::session::Session;

/// How long the caret stays on, and then off, unless the system or `WindowOptions::caret_blink` says otherwise: the
/// Windows default.
pub const BLINK_MS: u64 = 530;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Blink {
    pub enabled: bool,
    pub window_focused: bool,
    visible: bool,
    toggle_at: u64,
}

impl Default for Blink {
    fn default() -> Self {
        Self {
            enabled: true,
            window_focused: false,
            visible: true,
            toggle_at: 0,
        }
    }
}

impl<A: App> Session<A> {
    /// A caret that never blinks: what a test comparing the screen with a screenshot needs.
    pub fn set_caret_blink(&mut self, enabled: bool) {
        self.blink.enabled = enabled;
        self.caret_steady &= !enabled;
        self.restart_blink();
    }

    pub fn caret_blink(&self) -> bool {
        self.blink.enabled && !self.caret_steady
    }

    /// The caret of no window blinks, or those of all do where `set_caret_blink` did not turn it off.
    pub(crate) fn set_caret_steady(&mut self, steady: bool) {
        self.caret_steady = steady;
        self.restart_blink();
    }

    /// How long the caret stays on, and then off; at least a millisecond.
    pub fn set_caret_blink_ms(&mut self, half_period_ms: u64) {
        self.blink_ms = half_period_ms.max(1);
        self.restart_blink();
    }

    /// Carets blink only in the window that has the keyboard.
    pub fn set_window_focused(&mut self, focused: bool) {
        self.blink.window_focused = focused;
        self.focus_moved(focused);
        self.harness_mut().set_window_focused(focused);
        self.restart_blink();
    }

    /// Anything the user does shows the caret and starts its period again, so it never hides while typing.
    pub(crate) fn restart_blink(&mut self) {
        self.blink.visible = true;
        self.blink.toggle_at = self.now_ms + self.blink_ms;
        self.harness_mut().set_caret_visible(true);
    }

    /// Flips the caret when its time has come. Returns the time of the next flip, or `None` when nothing blinks
    /// (no caret on screen, the window without the keyboard) and the window may sleep until the next event.
    pub fn blink(&mut self) -> Option<u64> {
        let blinking = self.caret_blink() && self.blink.window_focused && self.harness().has_caret();
        if !blinking {
            if !self.blink.visible {
                self.restart_blink();
            }
            return None;
        }
        if self.now_ms >= self.blink.toggle_at {
            self.blink.visible = !self.blink.visible;
            self.blink.toggle_at = self.now_ms + self.blink_ms;
            let visible = self.blink.visible;
            self.harness_mut().set_caret_visible(visible);
        }
        Some(self.blink.toggle_at)
    }

    /// The pointer shape for what is under it.
    pub fn cursor(&self) -> Cursor {
        match self.pointer {
            Some(_) if self.picking() => Cursor::Crosshair,
            Some(_) if self.hidden_by_typing => Cursor::Hidden,
            Some((x, y)) => self.harness().cursor_at(x, y),
            None => Cursor::Arrow,
        }
    }
}
