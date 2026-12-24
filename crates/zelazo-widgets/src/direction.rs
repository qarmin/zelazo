//! What points onward and back where the text runs from the right (`ViewCx::directed`).

use zelazo_app::{Key, ViewCx};
use zelazo_ir::{Align, Anchor, AnchorAlign, AnchorSide, Grid, GridPlace, WritingDirection};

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

/// As [`onward`] and [`backward`], for a step further than theirs.
pub(crate) fn far_onward(cx: &ViewCx) -> Glyph {
    match cx.direction() {
        WritingDirection::Ltr => Glyph::ChevronsRight,
        WritingDirection::Rtl => Glyph::ChevronsLeft,
    }
}

pub(crate) fn far_backward(cx: &ViewCx) -> Glyph {
    match cx.direction() {
        WritingDirection::Ltr => Glyph::ChevronsLeft,
        WritingDirection::Rtl => Glyph::ChevronsRight,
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

/// The side of a column where the text begins.
pub(crate) fn start(cx: &ViewCx) -> Align {
    match cx.direction() {
        WritingDirection::Ltr => Align::Start,
        WritingDirection::Rtl => Align::End,
    }
}

/// Under a control, or over it where the window leaves more room there, beginning where the control begins.
pub(crate) fn under(cx: &ViewCx, gap: f32) -> Anchor {
    let align = match cx.direction() {
        WritingDirection::Ltr => AnchorAlign::Start,
        WritingDirection::Rtl => AnchorAlign::End,
    };
    Anchor::new(AnchorSide::Bottom).align(align).gap(gap)
}

/// The place of the cell `index` of a grid with `columns` columns, filled row by row the way the text runs.
pub(crate) fn grid_cell(cx: &ViewCx, index: usize, columns: usize) -> Grid {
    let columns = columns.max(1);
    let (row, column) = (index / columns, index % columns);
    let column = match cx.direction() {
        WritingDirection::Ltr => column,
        WritingDirection::Rtl => columns - 1 - column,
    };
    let at = |track: usize| GridPlace::at(i16::try_from(track + 1).unwrap_or(i16::MAX));
    Grid {
        column: at(column),
        row: at(row),
        ..Grid::default()
    }
}
