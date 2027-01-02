//! Where the columns of a line are: tabs shown as spaces, a column's x from the shaped offsets (or the mono
//! estimate), and the text position under a point of the editor.

use std::{ops::Range, sync::Arc};

use zelazo_app::{DragMove, ScrollOffset};
use zelazo_behavior::{line_width, nearest_boundary};
use zelazo_text_core::Position as TextPosition;

use super::{
    BORDER, CODE_CHAR_WIDTH, LineOffsets,
    long::LongLine,
    wrap::{Rows, WrappedLine},
};

/// Enough to be in a row and not at the start of the next one.
const ROW_INSIDE: f32 = 0.5;

/// Where the columns of a built line are.
#[derive(Debug)]
pub(super) enum Columns {
    /// The whole line shaped: caret offsets of its chars, `chars + 1` of them.
    Shaped(Arc<[f32]>),
    /// A line too long to shape whole.
    Long(LongLine),
    /// A line wrapped into rows.
    Wrapped(WrappedLine),
}

impl Columns {
    pub(super) fn rows(&self) -> usize {
        match self {
            Self::Wrapped(line) => line.starts.len(),
            Self::Shaped(_) | Self::Long(_) => 1,
        }
    }

    /// The rows of the line its node covers.
    pub(super) fn built_rows(&self) -> Range<usize> {
        match self {
            Self::Wrapped(line) => line.built.clone(),
            Self::Shaped(_) | Self::Long(_) => 0..1,
        }
    }
}

/// The line as it is shown, with every tab replaced by the spaces that reach the next multiple of `tab_width`, and for
/// each char boundary of the line the boundary of the shown text it corresponds to (`chars + 1` entries).
pub(super) fn expand_tabs(text: &str, tab_width: usize) -> (String, Vec<usize>) {
    let mut shown = String::with_capacity(text.len());
    let mut boundaries = Vec::with_capacity(text.len() + 1);
    let mut column = 0;
    for character in text.chars() {
        boundaries.push(column);
        if character == '\t' {
            let cells = tab_width - column % tab_width;
            shown.extend(std::iter::repeat_n(' ', cells));
            column += cells;
        } else {
            shown.push(character);
            column += 1;
        }
    }
    boundaries.push(column);
    (shown, boundaries)
}

/// The row of its line a caret before `column` stands in, and its x there.
pub(super) fn place(columns: Option<&Columns>, column: usize) -> (usize, f64) {
    match columns {
        Some(Columns::Wrapped(line)) => {
            let (row, x) = line.place(column);
            (row, x.into())
        }
        _ => (0, column_x(columns, column)),
    }
}

/// How wide the first `chars` of a line are in a row of it.
pub(super) fn row_width(columns: Option<&Columns>, row: usize, chars: usize) -> f64 {
    match columns {
        Some(Columns::Wrapped(line)) => line.row_width(row).into(),
        Some(Columns::Shaped(offsets)) => line_width(offsets.get(..=chars).unwrap_or(offsets)).into(),
        _ => column_x(columns, chars),
    }
}

/// The parts of the built rows the columns `from..to` of a line cover: `(row, left, right)`, empty ones left out.
pub(super) fn spans(columns: Option<&Columns>, (from, to): (usize, usize), chars: usize) -> Vec<(usize, f64, f64)> {
    let built = columns.map_or(0..1, Columns::built_rows);
    let ((first, left), (last, right)) = (place(columns, from), place(columns, to));
    if first == last {
        return vec![(first, left, right)];
    }
    let mut spans = vec![(first, left, row_width(columns, first, chars))];
    let between = (first + 1).max(built.start)..last.min(built.end);
    spans.extend(between.map(|row| (row, 0.0, row_width(columns, row, chars))));
    spans.push((last, 0.0, right));
    spans.retain(|(row, left, right)| right > left && built.contains(row));
    spans
}

/// Where a caret stands before `column` in its row; past the end of the line it stands at the end.
pub(super) fn column_x(columns: Option<&Columns>, column: usize) -> f64 {
    let estimate = column as f64 * f64::from(CODE_CHAR_WIDTH);
    match columns {
        Some(Columns::Wrapped(line)) => line.place(column).1.into(),
        Some(Columns::Shaped(offsets)) => match **offsets {
            [.., last] => offsets.get(column).copied().unwrap_or(last).into(),
            [] => estimate,
        },
        Some(Columns::Long(line)) => line.x(column),
        None => estimate,
    }
}

/// The column whose boundary is nearest to `x` in a row of the line.
pub(super) fn column_at(columns: Option<&Columns>, row: usize, x: f64) -> usize {
    match columns {
        Some(Columns::Wrapped(line)) => line.column_at(row, x as f32),
        Some(Columns::Shaped(offsets)) if !offsets.is_empty() => nearest_boundary(offsets, x as f32),
        Some(Columns::Long(line)) => line.column_at(x),
        _ => (x / f64::from(CODE_CHAR_WIDTH)).round().max(0.0) as usize,
    }
}

/// Where the rows of text are in the editor.
#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub(super) scroll: ScrollOffset,
    /// Where the text starts, from the edge of the content.
    pub(super) left: f32,
    pub(super) row_height: f32,
}

/// Where a drag points, moved onto a row and a column that is in view: the caret it leads never makes the editor scroll
/// by itself, which the drag at the edge does at its own speed.
pub(super) fn shown_whole(frame: Frame, drag: &DragMove) -> (f32, f32) {
    let (first, last) = (
        BORDER + frame.row_height - ROW_INSIDE,
        drag.height - BORDER - frame.row_height,
    );
    let y = if first < last {
        drag.y.clamp(first, last)
    } else {
        drag.y
    };
    (drag.x.clamp(0.0, drag.width.max(0.0)), y)
}

fn row_at(frame: Frame, y: f32) -> u64 {
    ((f64::from(y - BORDER) + frame.scroll.y) / f64::from(frame.row_height))
        .floor()
        .max(0.0) as u64
}

/// Where a point `x` from the editor's corner is in the text.
fn text_x(frame: Frame, x: f32) -> f64 {
    f64::from(x - BORDER - frame.left) + frame.scroll.x
}

/// Whether a point given as for `text_position` lies on the text of its row and not right of its end.
pub(super) fn is_on_text(frame: Frame, (rows, offsets): (&Rows, &LineOffsets), (x, y): (f32, f32)) -> bool {
    let (line, inside) = rows.line_at(row_at(frame, y));
    text_x(frame, x) <= row_width(offsets.get(&line), inside, usize::MAX)
}

/// Whether a point given as for `text_position` lies on the letters between two places of the text, at `position`.
pub(super) fn is_on_part(
    frame: Frame,
    map: (&Rows, &LineOffsets),
    (point, position): ((f32, f32), TextPosition),
    part: &Range<TextPosition>,
) -> bool {
    let in_text = point.0 >= BORDER + frame.left && is_on_text(frame, map, point);
    let x = text_x(frame, point.0);
    let edge = |at: TextPosition| place(map.1.get(&at.line), at.column).1;
    in_text
        && (part.start..=part.end).contains(&position)
        && (position != part.start || x >= edge(part.start))
        && (position != part.end || x < edge(part.end))
}

/// The text position under a point given relative to the editor's corner; the nearest column boundary wins, and a
/// point left of the text or above it is the first column or line. Past the end is clamped when it is applied.
pub(super) fn text_position(frame: Frame, (rows, offsets): (&Rows, &LineOffsets), (x, y): (f32, f32)) -> TextPosition {
    let (line, inside) = rows.line_at(row_at(frame, y));
    let column = column_at(offsets.get(&line), inside, text_x(frame, x));
    TextPosition { line, column }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_maps_to_the_nearest_column_boundary_of_the_scrolled_text() {
        let left = 64.0;
        let at = |scroll_x: f64, scroll_y: f64, x: f32, y: f32| {
            let frame = Frame {
                scroll: ScrollOffset {
                    x: scroll_x,
                    y: scroll_y,
                },
                left,
                row_height: 18.0,
            };
            let position = text_position(frame, (&Rows::Lines(100), &LineOffsets::new()), (x, y));
            (position.line, position.column)
        };
        let start = left + BORDER;
        assert_eq!(at(0.0, 0.0, start, BORDER), (0, 0));
        assert_eq!(at(0.0, 0.0, start + 0.4 * CODE_CHAR_WIDTH, BORDER + 17.9), (0, 0));
        assert_eq!(at(0.0, 0.0, start + 0.6 * CODE_CHAR_WIDTH, BORDER + 18.0), (1, 1));
        assert_eq!(at(0.0, 0.0, 3.0, -40.0), (0, 0), "the gutter and above the text");
        assert_eq!(at(f64::from(10.0 * CODE_CHAR_WIDTH), 180.0, start, BORDER), (10, 10));
    }

    #[test]
    fn tabs_are_shown_as_spaces_up_to_the_next_tab_stop() {
        assert_eq!(
            expand_tabs("a\tbc\t\td", 4),
            ("a   bc      d".to_owned(), vec![0, 1, 4, 5, 6, 8, 12, 13])
        );
        assert_eq!(
            expand_tabs("a\tbc\td", 2),
            ("a bc  d".to_owned(), vec![0, 1, 2, 3, 4, 6, 7])
        );
        assert_eq!(expand_tabs("", 4), (String::new(), vec![0]));
    }

    #[test]
    fn columns_come_from_the_shaped_offsets_when_there_are_any() {
        let offsets = Columns::Shaped(Arc::from([0.0, 10.0, 10.0, 30.0]));
        assert_eq!(column_x(Some(&offsets), 3), 30.0);
        assert_eq!(column_x(Some(&offsets), 9), 30.0, "past the end is the end");
        assert_eq!(column_x(None, 2), 2.0 * f64::from(CODE_CHAR_WIDTH));
        let at = |x: f64| column_at(Some(&offsets), 0, x);
        assert_eq!(
            (at(-5.0), at(4.0), at(6.0), at(19.0), at(21.0), at(99.0)),
            (0, 0, 1, 1, 3, 3)
        );
        assert_eq!(
            column_at(Some(&Columns::Shaped(Arc::from([]))), 0, 20.0),
            3,
            "no offsets: the estimate"
        );
    }
}
