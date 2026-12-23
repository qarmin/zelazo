//! The pointer in the window: moves, buttons and the wheel, gathered so that a frame works them out once.

use zelazo_app::{App, PointerButton};
use zelazo_test::Selector;

use super::Session;

impl<A: App> Session<A> {
    /// The pointer is at this physical pixel of the window.
    pub fn pointer_moved(&mut self, x: f32, y: f32) {
        let scale = self.harness().scale_factor();
        let (x, y) = (x / scale, y / scale);
        // A wheel request repeats the position; applying the summed wheel here would rebuild the view per turn.
        if self.pointer == Some((x, y)) && !self.button_down && self.pending_wheel.is_some() {
            return;
        }
        self.pointer = Some((x, y));
        self.client_spoke = false;
        if self.button_down {
            self.pending_drag = Some((x, y));
            return;
        }
        // Most moves stay over the same node; only a change of the hovered node is worth a frame.
        let over = self.harness_mut().hovered_at(x, y).ok().flatten();
        let runtime = self.harness().runtime();
        let reads_pointer = over.as_ref().is_some_and(|key| runtime.view_reads_pointer_over(key));
        let result = if over.as_ref() == self.harness().runtime().ui().hover.as_ref() && !reads_pointer {
            Ok(())
        } else {
            self.harness_mut().hover((x, y))
        };
        self.settle(result);
        self.follow_pick();
    }

    /// The content moved under a pointer that did not (a wheel turn, a glide, a node that appeared there): what is
    /// under it now is hovered as if it had moved, in the next frame.
    pub(super) fn hover_under_resting_pointer(&mut self) {
        let (Some((x, y)), false, false) = (self.pointer, self.button_down, self.client_spoke) else {
            return;
        };
        let over = self.server.harness_mut().resolve((x, y)).ok();
        if over.as_ref() != self.harness().runtime().ui().hover.as_ref() {
            let result = self.server.harness_mut().hover((x, y));
            self.settle(result);
        }
    }

    pub fn pointer_left(&mut self) {
        self.pointer = None;
        self.follow_pick();
        if !self.button_down && self.harness().runtime().ui().hover.is_some() {
            self.harness_mut().pointer_leave();
        }
    }

    /// The main button went down or up where the pointer is; `at_ms` tells double clicks from slow ones.
    pub fn button(&mut self, down: bool, at_ms: u64) {
        let Some((x, y)) = self.pointer else {
            return;
        };
        if down && self.pick_here(x, y) {
            return;
        }
        let result = if down {
            self.button_down = true;
            self.press_number = self.clicks.press(at_ms, x, y);
            let (modifiers, number) = (self.modifiers, self.press_number);
            self.harness_mut().press_at((x, y), modifiers, number)
        } else if self.button_down {
            self.button_down = false;
            let number = self.press_number;
            self.harness_mut().release_at((x, y), number).map(|_| ())
        } else {
            Ok(())
        };
        self.settle(result);
    }

    /// The secondary button went down where the pointer is.
    pub fn context_click(&mut self) {
        let Some((x, y)) = self.pointer else {
            return;
        };
        let result = self.harness_mut().context_click(Selector::Point(x, y)).map(drop);
        self.settle(result);
    }

    /// The middle button went down where the pointer is.
    pub fn middle_click(&mut self) {
        let Some((x, y)) = self.pointer else {
            return;
        };
        let result = self.harness_mut().middle_click(Selector::Point(x, y)).map(drop);
        self.settle(result);
    }

    /// The back or forward side button went down where the pointer is.
    pub fn nav_click(&mut self, button: PointerButton) {
        let Some((x, y)) = self.pointer else {
            return;
        };
        let result = self.harness_mut().nav_click(Selector::Point(x, y), button).map(drop);
        self.settle(result);
    }

    /// A wheel or touchpad delta in units of layout of content movement.
    pub fn wheel(&mut self, dx: f32, dy: f32) {
        let Some((x, y)) = self.pointer else {
            return;
        };
        let ctrl = self.modifiers.ctrl;
        // Not through `harness_mut`: that would apply the wheel summed so far and defeat the summing.
        // A zoom view that asked for it zooms with the plain wheel and scrolls with Ctrl.
        if ctrl != self.server.harness_mut().wheel_zooms_at(x, y) && self.zoom_by_wheel((x, y), dy) {
            return;
        }
        self.pending_wheel = match self.pending_wheel {
            Some((at_x, at_y, sum_x, sum_y)) if (at_x, at_y) == (x, y) => Some((x, y, sum_x + dx, sum_y + dy)),
            _ => {
                // The pointer moved since: what was summed belongs where it was.
                if self.pending_wheel.is_some() {
                    self.harness_mut();
                }
                Some((x, y, dx, dy))
            }
        };
    }
}
