//! The pointer in the window: moves, buttons and the wheel, gathered so that a frame works them out once.

use zelazo_app::{App, PointerButton};
use zelazo_test::Selector;

use super::Session;
use crate::clicks::PressedWith;

impl<A: App> Session<A> {
    /// The pointer is at this physical pixel of the window.
    pub fn pointer_moved(&mut self, x: f32, y: f32) {
        let scale = self.harness().scale_factor();
        let (x, y) = (x / scale, y / scale);
        // A wheel request repeats the position; applying the summed wheel here would rebuild the view per turn.
        if self.pointer == Some((x, y)) && self.held.is_none() && self.pending_wheel.is_some() {
            return;
        }
        // Some window systems repeat the place when what is under the pointer changes.
        self.hidden_by_typing &= self.pointer == Some((x, y));
        self.pointer = Some((x, y));
        self.client_spoke = false;
        if self.held.is_some() {
            self.pending_drag = Some((x, y));
            return;
        }
        if self.harness().hears_moves_at(x, y) {
            self.pending_move = Some((x, y));
        } else {
            self.hover_at(x, y);
        }
        self.follow_pick();
    }

    /// The pointer without a button came to `(x, y)`, in units of layout.
    pub(super) fn hover_at(&mut self, x: f32, y: f32) {
        // Most moves stay over the same node; only a change of the hovered node is worth a frame.
        let over = self.harness_mut().hovered_at(x, y).ok().flatten();
        let result = if over.as_ref() == self.harness().runtime().ui().hover.as_ref() {
            self.harness_mut().pointer_moved_within(x, y)
        } else {
            self.harness_mut().hover((x, y))
        };
        self.settle(result);
    }

    /// The content moved under a pointer that did not (a wheel turn, a glide, a node that appeared there): what is
    /// under it now is hovered as if it had moved, in the next frame.
    pub(super) fn hover_under_resting_pointer(&mut self) {
        let (Some((x, y)), None, false) = (self.pointer, self.held, self.client_spoke) else {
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
        self.hidden_by_typing = false;
        self.pending_move = None;
        self.follow_pick();
        if self.held.is_none() && self.harness().is_pointer_noticed() {
            self.harness_mut().pointer_leave();
        }
    }

    /// The main button went down or up where the pointer is; `at_ms` tells double clicks from slow ones.
    pub fn button(&mut self, down: bool, at_ms: u64) {
        self.held_at_blur = false;
        self.hidden_by_typing = false;
        let Some((x, y)) = self.pointer else {
            self.lose_release(PointerButton::Primary, down);
            return;
        };
        if down && self.pick_here(x, y) {
            return;
        }
        let with = if self.fingers.is_pressing() {
            PressedWith::Finger
        } else {
            PressedWith::Mouse
        };
        let result = match (down, self.held) {
            (true, None | Some(PointerButton::Primary)) => {
                self.held = Some(PointerButton::Primary);
                let number = self.clicks.press(with, (at_ms, self.double_click_ms), x, y);
                let modifiers = self.modifiers;
                self.harness_mut().press_at((x, y), modifiers, number)
            }
            (false, Some(PointerButton::Primary)) => {
                self.held = None;
                self.clicks.release(with, x, y);
                self.harness_mut().release((x, y)).map(|_| ())
            }
            _ => Ok(()),
        };
        self.settle(result);
    }

    /// The main button was let go over something else than the window, its title bar for one.
    pub fn released_elsewhere(&mut self) {
        self.lose_release(PointerButton::Primary, false);
    }

    /// A button let go where the window does not know the pointer: the press is over, and nothing was clicked.
    fn lose_release(&mut self, button: PointerButton, down: bool) {
        if !down && self.held == Some(button) {
            self.held = None;
            self.harness_mut().cancel_press();
        }
    }

    /// The secondary or the middle button went down or up where the pointer is.
    pub fn other_button(&mut self, button: PointerButton, down: bool) {
        self.held_at_blur = false;
        self.hidden_by_typing = false;
        let Some((x, y)) = self.pointer else {
            self.lose_release(button, down);
            return;
        };
        let at = Selector::Point(x, y);
        let result = if down {
            let modifiers = self.modifiers;
            let pressed = self.harness_mut().button_down(at, button, modifiers).map(drop);
            if self.held.is_none() {
                self.held = self.harness().held_button();
            }
            pressed
        } else if button == PointerButton::Middle && self.harness().middle_scroll_held() {
            self.harness_mut().button_up(at, button).map(drop)
        } else if self.held == Some(button) {
            // The last moves are still dragged.
            self.harness_mut();
            self.held = None;
            self.harness_mut().button_up(at, button).map(drop)
        } else {
            return;
        };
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
        self.hidden_by_typing = false;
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
