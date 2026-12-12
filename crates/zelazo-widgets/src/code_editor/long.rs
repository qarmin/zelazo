//! A line too long to shape whole: its columns stand on a grid of one column's advance, and only a window of
//! columns around what the editor shows is shaped and built as text. Exact for a monospaced font; with another
//! font the text outside the window is placed by the estimate, and the window is wide enough to fill the view.

use std::sync::Arc;

use zelazo_behavior::nearest_boundary;

use super::{BORDER, CodeEditor};

/// A line with more chars than this is shaped only around the view.
pub(super) const LONG_LINE: usize = 2048;
/// The window starts and ends on multiples of this many columns, so scrolling within a step reshapes nothing.
const WINDOW_STEP: usize = 64;

/// Where the tabs of a line put its chars: for each tab its char index and the shown column after it.
#[derive(Debug, PartialEq)]
pub(super) struct Tabs {
    width: usize,
    stops: Vec<(usize, usize)>,
}

impl Tabs {
    /// The tabs of `text`, each reaching to the next multiple of `width` (at least 1).
    pub(super) fn of(text: &str, width: usize) -> Self {
        let width = width.max(1);
        let mut column = 0;
        let mut stops = Vec::new();
        if text.contains('\t') {
            for (index, character) in text.chars().enumerate() {
                if character == '\t' {
                    column += width - column % width;
                    stops.push((index, column));
                } else {
                    column += 1;
                }
            }
        }
        Self { width, stops }
    }

    /// The shown column of the boundary before char `index`.
    pub(super) fn shown(&self, index: usize) -> usize {
        let before = self.stops.partition_point(|&(tab, _)| tab < index);
        match before.checked_sub(1).and_then(|last| self.stops.get(last)) {
            Some(&(tab, after)) => after + (index - tab - 1),
            None => index,
        }
    }

    /// The char boundary nearest to a shown column; inside a tab the nearer of its two ends.
    pub(super) fn char_at(&self, shown: usize) -> usize {
        let passed = self.stops.partition_point(|&(_, after)| after <= shown);
        let (base_char, base_shown) = passed
            .checked_sub(1)
            .and_then(|last| self.stops.get(last))
            .map_or((0, 0), |&(tab, after)| (tab + 1, after));
        let candidate = base_char + (shown - base_shown);
        match self.stops.get(passed) {
            Some(&(tab, after)) if candidate > tab => {
                let start = self.shown(tab);
                if shown - start <= after - shown { tab } else { tab + 1 }
            }
            _ => candidate,
        }
    }
}

/// The shaped window of a long line and what places the rest of it.
#[derive(Debug)]
pub(super) struct LongLine {
    pub(super) advance: f32,
    pub(super) chars: usize,
    pub(super) tabs: Tabs,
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

/// The text of shown columns `[first, end)` of a line, tabs shown as the spaces of their columns.
pub(super) fn shown_text(text: &str, tabs: &Tabs, (first, end): (usize, usize)) -> String {
    let start = tabs.char_at(first).min(text.chars().count());
    let start = if tabs.shown(start) > first {
        start.saturating_sub(1)
    } else {
        start
    };
    let mut column = tabs.shown(start);
    let mut shown = String::with_capacity(end - first);
    for character in text.chars().skip(start) {
        if column >= end {
            break;
        }
        let cells = if character == '\t' {
            tabs.width - column % tabs.width
        } else {
            1
        };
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
    /// The shaped window of a long line around the columns the editor shows.
    pub(super) fn long_line(&self, text: &str, chars: usize) -> Option<LongLine> {
        let advance = self.advance();
        let tabs = Tabs::of(text, self.tab_width);
        let view = self.width.unwrap_or(800.0) - 2.0 * BORDER - self.text_left();
        let columns = |width: f64| (width / f64::from(advance)).max(0.0) as usize;
        let span = window(columns(self.scroll.x), columns(f64::from(view)) + 1, tabs.shown(chars));
        let shown = shown_text(text, &tabs, span);
        let offsets = self.cx.caret_offsets(&shown, self.typography)?;
        Some(LongLine {
            advance,
            chars,
            tabs,
            first: span.0,
            text: shown,
            offsets,
        })
    }
}

impl LongLine {
    fn x_of_shown(&self, shown: usize) -> f32 {
        match shown
            .checked_sub(self.first)
            .and_then(|inside| self.offsets.get(inside))
        {
            Some(&x) => self.first as f32 * self.advance + x,
            None => shown as f32 * self.advance,
        }
    }

    /// Where a caret stands before char `column`; past the end of the line at the end.
    pub(super) fn x(&self, column: usize) -> f32 {
        self.x_of_shown(self.tabs.shown(column.min(self.chars)))
    }

    /// The char boundary nearest to `x`.
    pub(super) fn column_at(&self, x: f32) -> usize {
        let left = self.first as f32 * self.advance;
        let window = self.offsets.last().copied().unwrap_or(0.0);
        let shown = if (left..=left + window).contains(&x) {
            self.first + nearest_boundary(&self.offsets, x - left)
        } else {
            (x / self.advance).round().max(0.0) as usize
        };
        self.tabs.char_at(shown).min(self.chars)
    }

    /// The window's left edge from the start of the line.
    pub(super) fn left(&self) -> f32 {
        self.first as f32 * self.advance
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_map_chars_to_shown_columns_and_back() {
        let tabs = Tabs::of("a\tbc\t\td", 4);
        let shown: Vec<usize> = (0..=7).map(|index| tabs.shown(index)).collect();
        assert_eq!(shown, [0, 1, 4, 5, 6, 8, 12, 13]);
        let back: Vec<usize> = (0..=13).map(|column| tabs.char_at(column)).collect();
        assert_eq!(back, [0, 1, 1, 2, 2, 3, 4, 4, 5, 5, 5, 6, 6, 7]);
        assert_eq!(Tabs::of("plain", 4).shown(3), 3);
        assert_eq!(Tabs::of("plain", 4).char_at(3), 3);
    }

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
        assert_eq!(shown_text(text, &tabs, (0, 13)), "a   bc      d");
        assert_eq!(shown_text(text, &tabs, (2, 7)), "  bc ");
        assert_eq!(shown_text(text, &tabs, (9, 13)), "   d");
    }

    #[test]
    fn columns_outside_the_window_stand_on_the_grid_and_inside_follow_the_shaping() {
        let line = LongLine {
            advance: 10.0,
            chars: 1000,
            tabs: Tabs::of("", 4),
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
