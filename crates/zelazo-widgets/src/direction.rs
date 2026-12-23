//! What points onward and back where the text runs from the right (`ViewCx::directed`).

use zelazo_app::{Element, Key, ViewCx};
use zelazo_ir::{Align, Dimension, Grid, GridPlace, LayoutStyle, NodeKey, Size, WritingDirection};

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

/// The side of a column where the text begins.
pub(crate) fn start(cx: &ViewCx) -> Align {
    match cx.direction() {
        WritingDirection::Ltr => Align::Start,
        WritingDirection::Rtl => Align::End,
    }
}

/// The children of a row that scrolls sideways (`ViewCx::scrolls_with_text`), `gap` apart. A reversed row that overflows
/// does so to the left, where nothing scrolls to, so there they stand in a box `row` as wide as all of them, which has
/// no more than it holds.
pub(crate) fn row_along_text<Msg>(
    cx: &ViewCx,
    row: NodeKey,
    gap: f32,
    children: Vec<Element<Msg>>,
) -> Vec<Element<Msg>> {
    if cx.direction() == WritingDirection::Ltr {
        return children;
    }
    let all_of_them = Element::container(row)
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            gap,
            min_size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Auto,
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .with_children(children);
    vec![all_of_them]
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
