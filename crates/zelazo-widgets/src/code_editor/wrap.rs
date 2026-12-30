//! Soft-wrapped lines: rows of a grid as wide as the editor (one column's advance, exact for a monospaced font),
//! counted for the whole text by `Editor::wraps` and shaped row by row only where the editor shows them.

use std::{ops::Range, sync::Arc};

use zelazo_app::{Key, Modifiers};
use zelazo_behavior::{line_width, nearest_boundary};
use zelazo_text_core::{Position as TextPosition, Tabs, WrapGrid, Wraps, row_starts};

use super::{
    BORDER, CODE_CHAR_WIDTH, CodeEditor, LineOffsets,
    columns::{column_at, place},
    long::{LongText, shown_text},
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
    let x = goal.unwrap_or(here_x as f32);
    let here = rows.first_row(caret.line) + row as u64;
    let target = match key {
        Key::Up => here.checked_sub(1)?,
        Key::Down => Some(here + 1).filter(|&below| below < rows.count())?,
        _ => return None,
    };
    let (line, inside) = rows.line_at(target);
    let column = column_at(Some(offsets.get(&line)?), inside, x.into());
    Some((TextPosition { line, column }, x))
}

/// The text of a row, tabs shown as spaces, and its caret offsets.
type ShapedRow = (String, Arc<[f32]>);

/// A long wrapped line is built from a multiple of this many rows on, so what is inside its node stays where it is
/// while it scrolls.
const ROW_STEP: usize = 64;

/// A line in rows, shaped only where they are in view.
#[derive(Debug)]
pub(super) struct WrappedLine {
    pub(super) advance: f32,
    pub(super) tabs: Arc<Tabs>,
    pub(super) chars: usize,
    /// The char each row starts at.
    pub(super) starts: Arc<Vec<usize>>,
    /// The rows the node of the line covers: all, of a long line those around the view.
    pub(super) built: Range<usize>,
    /// The rows from the first built one on; `None` for one out of view.
    pub(super) shaped: Vec<Option<ShapedRow>>,
}

impl WrappedLine {
    /// The chars of a row; of the last one for a row past the end.
    fn chars_of(&self, row: usize) -> Range<usize> {
        let row = row.min(self.starts.len().saturating_sub(1));
        let start = self.starts.get(row).copied().unwrap_or(0);
        start..self.starts.get(row + 1).copied().unwrap_or(self.chars)
    }

    /// The shown column a row starts at.
    pub(super) fn first_shown(&self, row: usize) -> usize {
        self.tabs.shown(self.chars_of(row).start)
    }

    fn offsets(&self, row: usize) -> Option<&[f32]> {
        let row = row.min(self.starts.len().saturating_sub(1));
        let (_, offsets) = self.shaped.get(row.checked_sub(self.built.start)?)?.as_ref()?;
        Some(offsets)
    }

    /// The rows in view with their texts and offsets.
    pub(super) fn shaped_rows(&self) -> impl Iterator<Item = (usize, &str, &[f32])> {
        let rows = (self.built.start..).zip(&self.shaped);
        rows.filter_map(|(row, shaped)| shaped.as_ref().map(|(text, offsets)| (row, text.as_str(), &**offsets)))
    }

    fn x_in(&self, row: usize, column: usize) -> f32 {
        let chars = self.chars_of(row);
        let shown = self.tabs.shown(column.clamp(chars.start, chars.end)) - self.tabs.shown(chars.start);
        match self.offsets(row) {
            Some(offsets) => offsets.get(shown).or(offsets.last()).copied().unwrap_or(0.0),
            None => shown as f32 * self.advance,
        }
    }

    /// The row a caret before `column` stands in, and its x there; at a break it starts the next row.
    pub(super) fn place(&self, column: usize) -> (usize, f32) {
        let row = self.starts.partition_point(|&start| start <= column).saturating_sub(1);
        (row, self.x_in(row, column))
    }

    pub(super) fn row_width(&self, row: usize) -> f32 {
        match self.offsets(row) {
            Some(offsets) => line_width(offsets),
            None => self.x_in(row, self.chars_of(row).end),
        }
    }

    /// The char boundary nearest to `x` in a row; a row that wraps ends before its last char, as the caret after it
    /// stands on the next row.
    pub(super) fn column_at(&self, row: usize, x: f32) -> usize {
        let chars = self.chars_of(row);
        let shown = match self.offsets(row) {
            Some(offsets) if !offsets.is_empty() => nearest_boundary(offsets, x),
            _ => (x / self.advance).round().max(0.0) as usize,
        };
        let end = if row + 1 >= self.starts.len() {
            chars.end
        } else {
            chars.end.saturating_sub(1).max(chars.start)
        };
        self.tabs
            .char_at(self.tabs.shown(chars.start) + shown)
            .clamp(chars.start, end)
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
    pub(super) fn caret_in_sight(&self, x: f64) -> f64 {
        if self.wrap {
            x.min(self.row_room().max(0.0).into())
        } else {
            x
        }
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
            let shown = match self.long_text(line) {
                Some(long) => long.row_starts(grid).len(),
                None => row_starts(self.shown_line(line).chars(), grid).len(),
            };
            (shown as u64).saturating_sub(wraps.first_row(line + 1) - wraps.first_row(line))
        });
        Rows::Wrapped(wraps, Composing { line, added })
    }

    /// The rows of a line, shaped where they fall into the `shown` rows of the editor.
    pub(super) fn wrapped_line(
        &self,
        line: usize,
        (text, long): (&str, Option<&LongText<'_>>),
        (rows, grid): (&Rows, WrapGrid),
        shown: &Range<usize>,
    ) -> WrappedLine {
        let first_row = usize::try_from(rows.first_row(line)).unwrap_or(usize::MAX);
        let inside = |row: usize| row.saturating_sub(first_row);
        let (tabs, starts, chars) = match long {
            Some(long) => (long.tabs(), long.row_starts(grid), long.chars),
            None => (
                Arc::new(Tabs::of(text, self.tab_width)),
                Arc::new(row_starts(text.chars(), grid)),
                text.chars().count(),
            ),
        };
        let count = starts.len();
        let in_view = inside(shown.start).min(count)..inside(shown.end).min(count);
        let built = match long {
            Some(_) => in_view.start / ROW_STEP * ROW_STEP..in_view.end,
            None => 0..count,
        };
        let advance = self.advance();
        let mut line = WrappedLine {
            advance,
            tabs,
            chars,
            starts,
            built: built.clone(),
            shaped: Vec::new(),
        };
        let piece = |chars: Range<usize>| match long {
            Some(long) => long.piece(chars),
            None => text.chars().skip(chars.start).take(chars.len()).collect(),
        };
        let shape = |row: usize| {
            let chars = line.chars_of(row);
            let shown = shown_text(
                piece,
                &line.tabs,
                (line.tabs.shown(chars.start), line.tabs.shown(chars.end)),
            );
            let offsets = self.offsets_or_grid(&shown, advance);
            (shown, offsets)
        };
        line.shaped = built.map(|row| in_view.contains(&row).then(|| shape(row))).collect();
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line() -> WrappedLine {
        let row = |text: &str| Some((text.to_owned(), (0..=text.len()).map(|i| i as f32 * 10.0).collect()));
        WrappedLine {
            advance: 10.0,
            tabs: Arc::new(Tabs::of("", 4)),
            chars: 11,
            starts: Arc::new(vec![0, 6]),
            built: 0..2,
            shaped: vec![row("hello "), row("world")],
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
