//! Which parts of a line lie under some of its columns: a selection, a found place, composed text.

use std::ops::Range;

use zelazo_ir::has_right_to_left;

use super::{
    CodeEditor,
    columns::{Columns, expand_tabs, row_width, spans},
};

/// A line as it is shown: its text, how many chars it has and where their columns are.
#[derive(Clone, Copy)]
pub(super) struct Shown<'a> {
    pub(super) text: &'a str,
    pub(super) chars: usize,
    pub(super) columns: Option<&'a Columns>,
}

impl CodeEditor<'_> {
    /// The parts of the rows the columns `from..to` of a line cover: `(row, left, right)`, from left to right on a row.
    pub(super) fn covered(&self, line: Shown<'_>, (from, to): (usize, usize)) -> Vec<(usize, f32, f32)> {
        let plain = || spans(line.columns, (from, to), line.chars);
        if !has_right_to_left(line.text) {
            return plain();
        }
        if from >= to {
            // Nothing but the line break, which is drawn behind the line.
            let last = line.columns.map_or(0, |columns| columns.rows().saturating_sub(1));
            let end = row_width(line.columns, last, line.chars);
            return vec![(last, end, end)];
        }
        self.turning(line, from..to).unwrap_or_else(plain)
    }

    /// `covered` by the text engine, for a line with right-to-left letters.
    fn turning(&self, line: Shown<'_>, chars: Range<usize>) -> Option<Vec<(usize, f32, f32)>> {
        let on_row = |row: usize, left: f32, text: &str, shown: Range<usize>| {
            let parts = self.cx.selected_spans(text, self.typography, &shown, None);
            let parts = parts.unwrap_or_else(|| self.straight(text, &shown)).into_iter();
            parts.map(move |(_, from, to)| (row, left + from, left + to))
        };
        match line.columns? {
            Columns::Shaped(_) => {
                let (text, boundaries) = expand_tabs(line.text, self.tab_width);
                let shown = |char: usize| boundaries.get(char).or(boundaries.last()).copied().unwrap_or(0);
                Some(on_row(0, 0.0, &text, shown(chars.start)..shown(chars.end)).collect())
            }
            Columns::Long(long) => {
                let inside = |char: usize| long.tabs.shown(char).saturating_sub(long.first);
                let shown = inside(chars.start)..inside(chars.end);
                Some(on_row(0, long.left(), &long.text, shown).collect())
            }
            Columns::Wrapped(wrapped) => {
                let rows = wrapped.rows.iter().enumerate();
                let shaped = rows.filter_map(|(index, row)| Some((index, row, &row.shaped.as_ref()?.0)));
                Some(
                    shaped
                        .flat_map(|(index, row, text)| {
                            let inside = |char: usize| wrapped.tabs.shown(char).saturating_sub(row.first_shown);
                            on_row(index, 0.0, text, inside(chars.start)..inside(chars.end))
                        })
                        .collect(),
                )
            }
        }
    }

    /// `selected_spans` of a piece that runs only from the left.
    fn straight(&self, text: &str, chars: &Range<usize>) -> Vec<(u32, f32, f32)> {
        let offsets = self.cx.caret_offsets(text, self.typography).unwrap_or_default();
        let at = |char: usize| offsets.get(char).or(offsets.last()).copied().unwrap_or(0.0);
        let (left, right) = (at(chars.start), at(chars.end));
        if left < right {
            vec![(0, left, right)]
        } else {
            Vec::new()
        }
    }
}
