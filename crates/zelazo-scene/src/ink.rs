//! How far the ink of a text reaches past its box: what its damage and its clip cover.

use serde::{Deserialize, Serialize};
use zelazo_layout::Rect;

use crate::op::Op;

/// Whole pixels the ink of a text reaches past each side of its box (0 when it stays inside).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InkReach {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// Room for what drawing adds to the outlines measured at layout's size: anti-aliasing reaches into the pixel an
/// edge is in, and a glyph's origin is snapped by up to half a pixel.
const DRAWN_ROOM: f32 = 1.5;

impl InkReach {
    /// The reach of ink covering `ink` (its corners relative to the box's top left) past a box `width` by `height`.
    pub fn of(ink: [f32; 4], (width, height): (f32, f32)) -> Self {
        let past = |overshoot: f32| (overshoot + DRAWN_ROOM).ceil().max(0.0);
        let [left, top, right, bottom] = ink;
        Self {
            left: past(-left),
            top: past(-top),
            right: past(right - width),
            bottom: past(bottom - height),
        }
    }

    /// The same reach on a display `factor` times larger: hinting there may move an edge by another pixel.
    #[must_use]
    pub fn scaled(self, factor: f32) -> Self {
        if factor.to_bits() == 1.0_f32.to_bits() {
            return self;
        }
        let grow = |reach: f32| (reach * factor).ceil() + 1.0;
        Self {
            left: grow(self.left),
            top: grow(self.top),
            right: grow(self.right),
            bottom: grow(self.bottom),
        }
    }

    pub(crate) fn around(self, rect: Rect) -> Rect {
        Rect::new(
            rect.x - self.left,
            rect.y - self.top,
            rect.width + self.left + self.right,
            rect.height + self.top + self.bottom,
        )
    }
}

/// Finds the ink of a text from its shaping, which the scene cannot do itself; [`NoInk`] leaves the scene to a
/// reach estimated from the size.
pub trait TextInk {
    /// Changes whenever the ink of a text may change, as when fonts are added: a kept scene is built again then.
    fn revision(&self) -> u64;

    /// The reach of the ink of an `Op::Text`, `None` for another op or when it cannot be found.
    fn reach(&self, text: &Op) -> Option<InkReach>;

    /// What differs between two drawings of one text, in the coordinates of the window.
    fn change(&self, _before: &Op, _after: &Op) -> TextChange {
        TextChange::Unknown
    }
}

/// See [`TextInk::change`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextChange {
    /// All of both drawings is painted again.
    Unknown,
    /// Not a pixel, as when an empty line is added at the end.
    Nothing,
    /// All that differs lies between these heights.
    Rows { top: f32, bottom: f32 },
}

pub struct NoInk;

impl TextInk for NoInk {
    fn revision(&self) -> u64 {
        0
    }

    fn reach(&self, _: &Op) -> Option<InkReach> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ink_inside_the_box_reaches_nothing_and_ink_past_it_reaches_whole_pixels_with_room() {
        let inside = InkReach::of([3.0, 4.0, 17.0, 16.0], (20.0, 20.0));
        assert_eq!(inside, InkReach::default());
        let past = InkReach::of([-0.2, -5.0, 20.0, 23.4], (20.0, 20.0));
        assert_eq!(
            past,
            InkReach {
                left: 2.0,
                top: 7.0,
                right: 2.0,
                bottom: 5.0
            }
        );
        assert_eq!(
            past.around(Rect::new(10.0, 10.0, 20.0, 20.0)),
            Rect::new(8.0, 3.0, 24.0, 32.0)
        );
        assert_eq!(past.scaled(1.0), past);
        assert_eq!(
            past.scaled(1.5),
            InkReach {
                left: 4.0,
                top: 12.0,
                right: 4.0,
                bottom: 9.0
            }
        );
    }
}
