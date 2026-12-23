//! What points onward and back where the text runs from the right (`ViewCx::directed`).

use zelazo_app::{Key, ViewCx};
use zelazo_ir::WritingDirection;

use crate::icons::Glyph;

/// The chevron that points the way the text runs.
pub(crate) fn onward(cx: &ViewCx) -> Glyph {
    match cx.direction() {
        WritingDirection::Ltr => Glyph::ChevronRight,
        WritingDirection::Rtl => Glyph::ChevronLeft,
    }
}

pub(crate) fn backward(cx: &ViewCx) -> Glyph {
    match cx.direction() {
        WritingDirection::Ltr => Glyph::ChevronLeft,
        WritingDirection::Rtl => Glyph::ChevronRight,
    }
}

/// The arrow key that goes the way the text runs, then the one that goes back.
pub(crate) fn onward_and_back_keys(cx: &ViewCx) -> (Key, Key) {
    match cx.direction() {
        WritingDirection::Ltr => (Key::Right, Key::Left),
        WritingDirection::Rtl => (Key::Left, Key::Right),
    }
}

/// `(left, right)` of `start` units before and `end` after what runs along the text.
pub(crate) fn sides<T>(cx: &ViewCx, start: T, end: T) -> (T, T) {
    match cx.direction() {
        WritingDirection::Ltr => (start, end),
        WritingDirection::Rtl => (end, start),
    }
}
