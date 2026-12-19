//! Sizes of fixed-size demos that give way on a narrow screen.

use zelazo_app::{Space, ViewCx};

const MIN_WIDTH: f32 = 240.0;

/// `preferred` wide, or what the window leaves of it: the gallery pads the window by Lg on each side (plus the system
/// bars) and the page panel pads its content by Md.
pub(crate) fn width(cx: &ViewCx, preferred: f32) -> f32 {
    let (window, _) = cx.window_size();
    if window <= 0.0 {
        return preferred;
    }
    let covered = cx.safe_area();
    let room = window - covered.left - covered.right - 2.0 * (cx.space(Space::Lg) + cx.space(Space::Md));
    room.clamp(MIN_WIDTH, preferred)
}
