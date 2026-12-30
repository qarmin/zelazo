//! A line too long to copy and shape whole: its columns stand on a grid of one column's advance, and only a window of
//! columns around what the editor shows is read, shaped and built as text. Exact for a monospaced font; with another
//! font the text outside the window is placed by the estimate, and the window is wide enough to fill the view.

use std::{borrow::Cow, ops::Range, sync::Arc};

use zelazo_behavior::{line_width, nearest_boundary};
use zelazo_text_core::{Buffer, Position as TextPosition, Tabs, WrapGrid, row_starts};

use super::{BORDER, CodeEditor};

/// A line with more chars than this is read and shaped only around the view.
pub(super) const LONG_LINE: usize = 2048;
/// The window starts and ends on multiples of this many columns, so scrolling within a step reshapes nothing.
const WINDOW_STEP: usize = 64;

/// The text of a long line, read where it is needed.
pub(super) struct LongText<'a> {
    editor: &'a CodeEditor<'a>,
    /// The text of the editor, or a copy with what an input method is composing in it.
    buffer: Cow<'a, Buffer>,
    line: usize,
    start: usize,
    pub(super) chars: usize,
}

impl LongText<'_> {
    pub(super) fn tabs(&self) -> Arc<Tabs> {
        let width = self.editor.tab_width;
        match &self.buffer {
            Cow::Borrowed(_) => self.editor.editor.tabs(self.line, width),
            Cow::Owned(composing) => Arc::new(Tabs::of_line(composing, self.line, width)),
        }
    }

    pub(super) fn row_starts(&self, grid: WrapGrid) -> Arc<Vec<usize>> {
        match &self.buffer {
            Cow::Borrowed(_) => self.editor.editor.row_starts(self.line, grid),
            Cow::Owned(composing) => Arc::new(row_starts(composing.line_chars(self.line), grid)),
        }
    }

    pub(super) fn piece(&self, chars: Range<usize>) -> String {
        let at = |char: usize| self.start + char.min(self.chars);
        self.buffer.slice(at(chars.start)..at(chars.end))
    }
}

/// The shaped window of a long line and what places the rest of it.
#[derive(Debug)]
pub(super) struct LongLine {
    pub(super) advance: f32,
    pub(super) chars: usize,
    pub(super) tabs: Arc<Tabs>,
    /// The shown column the window starts at.
    pub(super) first: usize,
    /// The window's text, tabs shown as spaces.
    pub(super) text: String,
    /// Caret offsets of `text`, from the window's left edge.
    pub(super) offsets: Arc<[f32]>,
}

/// The shown columns `[first, end)` to shape for a view of `view` columns starting at column `left`: a view's width
/// on each side, snapped outward to whole steps.
pub(super) fn window(left: usize, view: usize, shown_len: usize) -> (usize, usize) {
    let first = left.saturating_sub(view) / WINDOW_STEP * WINDOW_STEP;
    let end = (left + 2 * view).div_ceil(WINDOW_STEP) * WINDOW_STEP;
    (first.min(shown_len), end.min(shown_len))
}

/// The text of shown columns `[first, end)` of a line, tabs shown as the spaces of their columns; `piece` gives the chars
/// of the line in a range, fewer at its end.
pub(super) fn shown_text(piece: impl Fn(Range<usize>) -> String, tabs: &Tabs, (first, end): (usize, usize)) -> String {
    let start = tabs.char_at(first);
    let start = if tabs.shown(start) > first {
        start.saturating_sub(1)
    } else {
        start
    };
    let mut column = tabs.shown(start);
    let mut shown = String::with_capacity(end - first);
    // A char takes a column at least.
    for character in piece(start..start + end.saturating_sub(column)).chars() {
        if column >= end {
            break;
        }
        let cells = if character == '\t' { tabs.cells_at(column) } else { 1 };
        for cell in column..column + cells {
            if (first..end).contains(&cell) {
                shown.push(if character == '\t' { ' ' } else { character });
            }
        }
        column += cells;
    }
    shown
}

impl CodeEditor<'_> {
    /// `line` when it is too long to copy in every frame.
    pub(super) fn long_text(&self, line: usize) -> Option<LongText<'_>> {
        let text = self.editor.buffer();
        let chars = text.line_len_chars(line);
        if chars <= LONG_LINE {
            return None;
        }
        let composed = self.composed_on(line).map(|(composed, ..)| composed);
        let buffer = composed.map_or(Cow::Borrowed(text), |composed| {
            let caret = text.index(TextPosition {
                line,
                column: self.caret.column,
            });
            let mut composing = text.clone();
            composing.replace(caret..caret, composed);
            Cow::Owned(composing)
        });
        Some(LongText {
            editor: self,
            start: buffer.line_start(line),
            chars: buffer.line_len_chars(line),
            line,
            buffer,
        })
    }

    /// The shaped window of a long line around the columns the editor shows.
    pub(super) fn long_line(&self, text: &LongText<'_>) -> LongLine {
        let advance = self.advance();
        let tabs = text.tabs();
        let view = self.width.unwrap_or(800.0) - 2.0 * BORDER - self.text_left();
        let columns = |width: f64| (width / f64::from(advance)).max(0.0) as usize;
        let span = window(
            columns(self.scroll.x),
            columns(f64::from(view)) + 1,
            tabs.shown(text.chars),
        );
        let shown = shown_text(|chars| text.piece(chars), &tabs, span);
        LongLine {
            advance,
            chars: text.chars,
            tabs,
            first: span.0,
            offsets: self.offsets_or_grid(&shown, advance),
            text: shown,
        }
    }

    /// The caret offsets of a text without tabs, by the estimate when the runtime has no text engine.
    pub(super) fn offsets_or_grid(&self, text: &str, advance: f32) -> Arc<[f32]> {
        let shaped = self.cx.caret_offsets(text, self.typography);
        shaped.unwrap_or_else(|| (0..=text.chars().count()).map(|at| at as f32 * advance).collect())
    }
}

impl LongLine {
    fn x_of_shown(&self, shown: usize) -> f64 {
        let inside = shown
            .checked_sub(self.first)
            .and_then(|inside| self.offsets.get(inside));
        match inside {
            Some(&x) => self.left() + f64::from(x),
            None => shown as f64 * f64::from(self.advance),
        }
    }

    /// Where a caret stands before char `column`; past the end of the line at the end.
    pub(super) fn x(&self, column: usize) -> f64 {
        self.x_of_shown(self.tabs.shown(column.min(self.chars)))
    }

    /// The char boundary nearest to `x`.
    pub(super) fn column_at(&self, x: f64) -> usize {
        let inside = x - self.left();
        let shown = if (0.0..=f64::from(line_width(&self.offsets))).contains(&inside) {
            self.first + nearest_boundary(&self.offsets, inside as f32)
        } else {
            (x / f64::from(self.advance)).round().max(0.0) as usize
        };
        self.tabs.char_at(shown).min(self.chars)
    }

    /// The window's left edge from the start of the line.
    pub(super) fn left(&self) -> f64 {
        self.first as f64 * f64::from(self.advance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_covers_a_view_on_each_side_in_whole_steps() {
        assert_eq!(window(0, 100, 10_000), (0, 256));
        assert_eq!(window(1000, 100, 10_000), (896, 1216));
        assert_eq!(window(9950, 100, 10_000), (9792, 10_000));
    }

    #[test]
    fn the_shown_text_of_a_window_expands_the_tabs_it_cuts() {
        let text = "a\tbc\t\td";
        let tabs = Tabs::of(text, 4);
        let shown = |span| {
            let piece = |chars: Range<usize>| text.chars().skip(chars.start).take(chars.len()).collect();
            shown_text(piece, &tabs, span)
        };
        assert_eq!(shown((0, 13)), "a   bc      d");
        assert_eq!(shown((2, 7)), "  bc ");
        assert_eq!(shown((9, 13)), "   d");
    }

    #[test]
    fn columns_outside_the_window_stand_on_the_grid_and_inside_follow_the_shaping() {
        let line = LongLine {
            advance: 10.0,
            chars: 1000,
            tabs: Arc::new(Tabs::of("", 4)),
            first: 100,
            text: "abc".to_owned(),
            offsets: Arc::from([0.0, 8.0, 20.0, 31.0]),
        };
        assert_eq!(line.x(50), 500.0);
        assert_eq!(line.x(102), 1020.0);
        assert_eq!(line.x(103), 1031.0);
        assert_eq!(line.x(5000), 10_000.0, "past the end is the end");
        assert_eq!(line.column_at(1009.0), 101);
        assert_eq!(line.column_at(504.0), 50);
        assert_eq!(line.column_at(-3.0), 0);
        assert_eq!(line.column_at(1e9), 1000);
    }
}
