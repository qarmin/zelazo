//! Scrolling with fingers on a touchpad where the system sends their movement and nothing after it (X11, Wayland): what they
//! scrolled glides on from the speed they left it at. Windows, macOS and browsers send the momentum themselves.

use zelazo_app::App;
use zelazo_behavior::Velocity;

use super::Session;

/// How far the fingers scrolled, and when.
#[derive(Default)]
pub(super) struct Touchpad {
    way: (f64, f64),
    velocity: Velocity,
}

impl<A: App> Session<A> {
    /// The fingers moved the content by this much, in units of layout.
    pub fn touchpad_scrolled(&mut self, dx: f32, dy: f32) {
        let now = self.harness().runtime().clock().now_ms();
        let pad = &mut self.touchpad;
        pad.way = (pad.way.0 + f64::from(dx), pad.way.1 + f64::from(dy));
        pad.velocity.push(now, pad.way.0, pad.way.1);
        self.wheel(dx, dy);
    }

    /// The fingers left the touchpad.
    pub fn touchpad_lifted(&mut self) {
        let now = self.harness().runtime().clock().now_ms();
        let (x, y) = std::mem::take(&mut self.touchpad).velocity.at(now);
        if (x, y) != (0.0, 0.0) {
            let result = self.harness_mut().wheel_lifted(x as f32, y as f32);
            self.settle(result);
        }
    }
}
