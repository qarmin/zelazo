//! Whether the system shows the window. Some systems say a window is covered or minimized (`Occluded`); X11 under a
//! compositing window manager says neither, so a minimized window there would keep drawing, and decoding the video it
//! shows, for nobody. Its minimized state is read from the window manager instead: when the focus changes, when the
//! window is exposed again, and at most once a second while frames are drawn.

use std::time::Duration;

use web_time::Instant;
use winit::window::Window;
use zelazo_app::App;

use super::Handler;

const RECHECK: Duration = Duration::from_secs(1);

#[derive(Default)]
pub(super) struct Visibility {
    occluded: bool,
    minimized: bool,
    /// The application took the window off the screen (`WindowRequest::Visible`).
    withdrawn: bool,
    /// The system put the application into the background (Android).
    suspended: bool,
    checked: Option<Instant>,
}

impl Visibility {
    /// The system hides the whole window: nothing is drawn and its streams hear they are hidden.
    pub(super) fn hidden(&self) -> bool {
        self.occluded || self.minimized || self.withdrawn || self.suspended
    }

    /// Reads the minimized state where the system can tell it; `true` when it changed.
    fn read_minimized(&mut self, window: &Window, now: Instant) -> bool {
        self.checked = Some(now);
        let minimized = window.is_minimized() == Some(true);
        std::mem::replace(&mut self.minimized, minimized) != minimized
    }

    fn due(&self, now: Instant) -> bool {
        self.checked
            .is_none_or(|checked| now.duration_since(checked) >= RECHECK)
    }
}

impl<A: App> Handler<A> {
    pub(super) fn set_occluded(&mut self, occluded: bool) {
        let was = self.visibility.hidden();
        self.visibility.occluded = occluded;
        self.visibility_changed(was);
    }

    pub(super) fn set_withdrawn(&mut self, withdrawn: bool) {
        let was = self.visibility.hidden();
        self.visibility.withdrawn = withdrawn;
        self.visibility_changed(was);
    }

    /// The application went to the background or came back. Its update runs before this returns: the system may end a
    /// process in the background without another word.
    pub(super) fn set_suspended(&mut self, suspended: bool) {
        let was = self.visibility.hidden();
        self.visibility.suspended = suspended;
        self.visibility_changed(was);
    }

    /// Reads whether the window is minimized now (focus moved, the window was exposed).
    pub(super) fn check_minimized(&mut self) {
        let Some(gfx) = &self.gfx else {
            return;
        };
        let was = self.visibility.hidden();
        if self.visibility.read_minimized(&gfx.window, Instant::now()) {
            self.visibility_changed(was);
        }
    }

    /// Before a frame is asked for: the minimized state once a second, so a window minimized while it draws without
    /// focus stops too. `false` while the window is hidden.
    pub(super) fn may_draw(&mut self) -> bool {
        let now = Instant::now();
        if !self.visibility.hidden() && self.visibility.due(now) {
            self.check_minimized();
        }
        !self.visibility.hidden()
    }

    /// Minimizes or restores the window as a `window` request asked.
    pub(super) fn minimize_as_asked(&mut self) {
        if let (Some(minimized), Some(gfx)) = (self.session.minimize_requested.take(), self.gfx.as_ref()) {
            gfx.window.set_minimized(minimized);
        }
    }

    pub(super) fn window_hidden(&self) -> bool {
        self.visibility.hidden()
    }

    fn visibility_changed(&mut self, was: bool) {
        let hidden = self.visibility.hidden();
        if hidden != was {
            if hidden {
                let seen = &self.visibility;
                let gone = seen.minimized || seen.withdrawn || seen.suspended;
                self.session.out_of_sight(gone);
            }
            self.session.harness_mut().set_occluded(hidden);
            self.stale |= !hidden;
        }
    }
}
