//! Soft-wrapped lines: rows of a grid as wide as the editor (one column's advance, exact for a monospaced font),
//! counted for the whole text by `Editor::wraps` and shaped row by row only where the editor shows them.

use std::{ops::Range, sync::Arc};

use zelazo_app::{Key, Modifiers};
use zelazo_behavior::{line_width, nearest_boundary};
use zelazo_text_core::{Position as TextPosition, WrapGrid, Wraps, row_breaks};

use super::{
    BORDER, CODE_CHAR_WIDTH, CodeEditor, LineOffsets,
    columns::{column_at, place},
    long::{Tabs, shown_text},
};

/// How the rows the editor scrolls through map to lines.
#[derive(Clone, Debug)]
pub(super) enum Rows {
    /// A row per line.
    Lines(usize),
    Wrapped(Arc<Wraps>, Composing),
}

/// Rows an input method's composed text adds to its line beyond what the index of the buffer counts: shown, though
/// not in the buffer, so the lines below move down by them.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Composing {
    pub(super) line: usize,
    pub(super) added: u64,
}

impl Rows {
    pub(super) fn count(&self) -> u64 {
        match self {
            Self::Lines(lines) => *lines as u64,
            Self::Wrapped(wraps, composing) => wraps.rows() + composing.added,
        }
    }

    pub(super) fn first_row(&self, line: usize) -> u64 {
        match self {
            Self::Lines(_) => line as u64,
            Self::Wrapped(wraps, composing) if line > composing.line => wraps.first_row(line) + composing.added,
            Self::Wrapped(wraps, _) => wraps.first_row(line),
        }
    }

    /// The line of a row and the row's place in it.
    pub(super) fn line_at(&self, row: u64) -> (usize, usize) {
        let (line, inside) = match self {
            Self::Lines(_) => (usize::try_from(row).unwrap_or(usize::MAX), 0),
            Self::Wrapped(wraps, composing) => {
                let start = wraps.first_row(composing.line);
                let end = wraps.first_row(composing.line + 1) + composing.added;
                if composing.added > 0 && (start..end).contains(&row) {
                    (composing.line, row - start)
                } else if row >= end {
                    wraps.line_at(row - composing.added)
                } else {
                    wraps.line_at(row)
                }
            }
        };
        (line, usize::try_from(inside).unwrap_or(usize::MAX))
    }

    /// The lines that have a row in `rows`.
    pub(super) fn lines_of(&self, rows: Range<usize>) -> Range<usize> {
        if rows.is_empty() {
            return 0..0;
        }
        let first = self.line_at(rows.start as u64).0;
        let last = self.line_at(rows.end as u64 - 1).0;
        first..last + 1
    }
}

/// Where Up or Down moves a caret in wrapped lines: to the row above or below at the x it aims for (`goal`, or the x
/// it has), when both rows are built; with that x. `None` leaves the key to the editor, which moves by lines.
pub(super) fn row_step(
    (rows, offsets): (&Rows, &LineOffsets),
    (caret, goal): (TextPosition, Option<f32>),
    key: Key,
    modifiers: Modifiers,
) -> Option<(TextPosition, f32)> {
    if matches!(rows, Rows::Lines(_)) {
        return None;
    }
    if modifiers.ctrl || modifiers.alt {
        return None;
    }
    let (row, here_x) = place(Some(offsets.get(&caret.line)?), caret.column);
    let x = goal.unwrap_or(here_x);
    let here = rows.first_row(caret.line) + row as u64;
    let target = match key {
        Key::Up => here.checked_sub(1)?,
        Key::Down => Some(here + 1).filter(|&below| below < rows.count())?,
        _ => return None,
    };
    let (line, inside) = rows.line_at(target);
    let column = column_at(Some(offsets.get(&line)?), inside, x);
    Some((TextPosition { line, column }, x))
}

/// One row of a wrapped line: its chars, where its shown columns start, and its shaping when it is in view.
#[derive(Debug)]
pub(super) struct WrappedRow {
    pub(super) chars: Range<usize>,
    pub(super) first_shown: usize,
    /// The row's text, tabs shown as spaces, and its caret offsets; `None` for a row out of view.
    pub(super) shaped: Option<(String, Arc<[f32]>)>,
}

#[derive(Debug)]
pub(super) struct WrappedLine {
    pub(super) advance: f32,
    pub(super) tabs: Tabs,
    pub(super) rows: Vec<WrappedRow>,
}

impl WrappedLine {
    /// A row of the line; one past the end is the last.
    fn row(&self, row: usize) -> Option<&WrappedRow> {
        self.rows.get(row).or(self.rows.last())
    }

    fn x_in(&self, row: &WrappedRow, column: usize) -> f32 {
        let shown = self.tabs.shown(column.clamp(row.chars.start, row.chars.end)) - row.first_shown;
        match &row.shaped {
            Some((_, offsets)) => offsets.get(shown).or(offsets.last()).copied().unwrap_or(0.0),
            None => shown as f32 * self.advance,
        }
    }

    /// The row a caret before `column` stands in, and its x there; at a break it starts the next row.
    pub(super) fn place(&self, column: usize) -> (usize, f32) {
        let row = self
            .rows
            .partition_point(|row| row.chars.start <= column)
            .saturating_sub(1);
        (row, self.row(row).map_or(0.0, |found| self.x_in(found, column)))
    }

    pub(super) fn row_width(&self, row: usize) -> f32 {
        self.row(row).map_or(0.0, |row| match &row.shaped {
            Some((_, offsets)) => line_width(offsets),
            None => self.x_in(row, row.chars.end),
        })
    }

    /// The char boundary nearest to `x` in a row; a row that wraps ends before its last char, as the caret after it
    /// stands on the next row.
    pub(super) fn column_at(&self, row: usize, x: f32) -> usize {
        let last = row + 1 >= self.rows.len();
        let Some(row) = self.row(row) else {
            return 0;
        };
        let shown = match &row.shaped {
            Some((_, offsets)) if !offsets.is_empty() => nearest_boundary(offsets, x),
            _ => (x / self.advance).round().max(0.0) as usize,
        };
        let end = if last {
            row.chars.end
        } else {
            row.chars.end.saturating_sub(1).max(row.chars.start)
        };
        self.tabs.char_at(row.first_shown + shown).clamp(row.chars.start, end)
    }
}

impl CodeEditor<'_> {
    /// One column's advance in the editor's typography, the estimate without a text engine.
    pub(super) fn advance(&self) -> f32 {
        self.cx
            .caret_offsets("0", self.typography)
            .and_then(|offsets| offsets.get(1).copied())
            .filter(|advance| *advance > 0.0)
            .unwrap_or(CODE_CHAR_WIDTH)
    }

    /// How wide the rows of wrapped lines can be.
    fn row_room(&self) -> f32 {
        self.width.unwrap_or(800.0) - 2.0 * BORDER - self.text_left() - super::SCROLLBAR_ROOM
    }

    /// Where a caret at `x` of its row is shown: behind whitespace that hangs past a wrapped row it stays at the edge.
    pub(super) fn caret_in_sight(&self, x: f32) -> f32 {
        if self.wrap { x.min(self.row_room().max(0.0)) } else { x }
    }

    pub(super) fn rows(&self) -> Rows {
        if !self.wrap {
            return Rows::Lines(self.editor.buffer().len_lines());
        }
        let grid = WrapGrid {
            columns: ((self.row_room() / self.advance()).floor() as usize).max(1),
            tab: self.tab_width,
        };
        let wraps = self.editor.wraps(grid);
        let line = self.caret.line;
        let added = self.composed().map_or(0, |_| {
            let shown = row_breaks(&self.shown_line(line), grid).len() as u64 + 1;
            shown.saturating_sub(wraps.first_row(line + 1) - wraps.first_row(line))
        });
        Rows::Wrapped(wraps, Composing { line, added })
    }

    /// The rows of a line, shaped where they fall into the `shown` rows of the editor.
    pub(super) fn wrapped_line(
        &self,
        line: usize,
        text: &str,
        (rows, grid): (&Rows, WrapGrid),
        shown: &Range<usize>,
    ) -> Option<WrappedLine> {
        let tabs = Tabs::of(text, self.tab_width);
        let chars = text.chars().count();
        let mut starts = vec![0];
        starts.extend(row_breaks(text, grid));
        let first_row = rows.first_row(line);
        let mut rows = Vec::with_capacity(starts.len());
        for (index, &start) in starts.iter().enumerate() {
            let end = starts.get(index + 1).copied().unwrap_or(chars);
            let span = (tabs.shown(start), tabs.shown(end));
            let in_view = usize::try_from(first_row + index as u64).is_ok_and(|row| shown.contains(&row));
            let shaped = if in_view {
                let shown_text = shown_text(text, &tabs, span);
                let offsets = self.cx.caret_offsets(&shown_text, self.typography)?;
                Some((shown_text, offsets))
            } else {
                None
            };
            rows.push(WrappedRow {
                chars: start..end,
                first_shown: span.0,
                shaped,
            });
        }
        Some(WrappedLine {
            advance: self.advance(),
            tabs,
            rows,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line() -> WrappedLine {
        let row = |chars: Range<usize>, text: &str| WrappedRow {
            first_shown: chars.start,
            chars,
            shaped: Some((text.to_owned(), (0..=text.len()).map(|i| i as f32 * 10.0).collect())),
        };
        WrappedLine {
            advance: 10.0,
            tabs: Tabs::of("", 4),
            rows: vec![row(0..6, "hello "), row(6..11, "world")],
        }
    }

    #[test]
    fn a_caret_at_a_break_starts_the_next_row() {
        let line = line();
        assert_eq!(line.place(0), (0, 0.0));
        assert_eq!(line.place(5), (0, 50.0));
        assert_eq!(line.place(6), (1, 0.0));
        assert_eq!(line.place(11), (1, 50.0));
        assert_eq!(line.row_width(0), 60.0);
    }

    #[test]
    fn a_click_past_a_wrapping_row_stays_on_it_and_past_the_last_row_is_the_end() {
        let line = line();
        assert_eq!(line.column_at(0, 999.0), 5);
        assert_eq!(line.column_at(1, 999.0), 11);
        assert_eq!(line.column_at(1, 21.0), 8);
        assert_eq!(line.column_at(7, 0.0), 6, "a row past the end is the last one");
    }

    #[test]
    fn rows_map_to_lines_and_back() {
        let rows = Rows::Lines(10);
        assert_eq!((rows.count(), rows.first_row(4), rows.line_at(4)), (10, 4, (4, 0)));
        assert_eq!(rows.lines_of(2..5), 2..5);
        assert_eq!(rows.lines_of(3..3), 0..0);
    }

    #[test]
    fn rows_a_composed_text_adds_push_the_lines_below_down() {
        let editor = zelazo_text_core::Editor::new("a\nb\nc");
        let wraps = editor.wraps(WrapGrid { columns: 10, tab: 4 });
        let rows = Rows::Wrapped(wraps, Composing { line: 0, added: 2 });
        assert_eq!(rows.count(), 5);
        assert_eq!((rows.first_row(0), rows.first_row(1), rows.first_row(2)), (0, 3, 4));
        let lines: Vec<_> = (0..5).map(|row| rows.line_at(row)).collect();
        assert_eq!(lines, [(0, 0), (0, 1), (0, 2), (1, 0), (2, 0)]);
    }
}
