//! Which parts of a line lie under some of its columns: a selection, a found place, composed text.

use std::ops::Range;

use zelazo_ir::has_right_to_left;

use super::{
    CodeEditor,
    columns::{Columns, expand_tabs, row_width, spans},
};

/// A line as it is shown: its text (of a long one the part in view), how many chars it has and where their columns are.
#[derive(Clone, Copy)]
pub(super) struct Shown<'a> {
    pub(super) text: &'a str,
    pub(super) chars: usize,
    pub(super) columns: Option<&'a Columns>,
}

/// What one selection selects of a line.
pub(super) struct SelectedPart {
    /// Its place among the selections that are no carets.
    pub(super) selection: usize,
    /// The chars of the line, as it is shown with the text being composed in it.
    pub(super) chars: Range<usize>,
    pub(super) has_break: bool,
}

impl CodeEditor<'_> {
    /// The parts of the matches on a line, each with the place of its match among all.
    pub(super) fn matched_parts(&self, line: usize) -> Vec<(usize, Range<usize>)> {
        if self.matches.is_empty() {
            return Vec::new();
        }
        let Range { start, end } = self.editor.buffer().line_range(line);
        let first = self.matches.partition_point(|range| range.end <= start);
        let here = self.matches.iter().enumerate().skip(first);
        here.take_while(|(_, range)| range.start < end)
            .map(|(index, range)| {
                let part = range.start.max(start) - start..range.end.min(end) - start;
                (index, self.moved_by_composing(line, part))
            })
            .collect()
    }

    pub(super) fn selected_parts(&self, line: usize) -> Vec<SelectedPart> {
        let mut ranged = self.editor.selections().iter().filter(|s| !s.is_caret()).peekable();
        if ranged.peek().is_none() {
            return Vec::new();
        }
        let buffer = self.editor.buffer();
        let Range { start, end } = buffer.line_range(line);
        let break_length = usize::from(line + 1 < buffer.len_lines());
        ranged
            .enumerate()
            .filter_map(|(index, selection)| {
                let from = selection.start().max(start);
                let to = selection.end().min(end + break_length);
                (from < to).then(|| SelectedPart {
                    selection: index,
                    chars: self.moved_by_composing(line, from - start..to.min(end) - start),
                    has_break: to > end,
                })
            })
            .collect()
    }

    /// The parts of the rows the columns `from..to` of a line cover: `(row, left, right)`, from left to right on a row.
    pub(super) fn covered(&self, line: Shown<'_>, (from, to): (usize, usize)) -> Vec<(usize, f64, f64)> {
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
    fn turning(&self, line: Shown<'_>, chars: Range<usize>) -> Option<Vec<(usize, f64, f64)>> {
        let on_row = |row: usize, left: f64, text: &str, shown: Range<usize>| {
            let parts = self.cx.selected_spans(text, self.typography, &shown, None);
            let parts = parts.unwrap_or_else(|| self.straight(text, &shown)).into_iter();
            parts.map(move |(_, from, to)| (row, left + f64::from(from), left + f64::from(to)))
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
                let parts = wrapped.shaped_rows().flat_map(|(row, text, _)| {
                    let first = wrapped.first_shown(row);
                    let inside = |char: usize| wrapped.tabs.shown(char).saturating_sub(first);
                    on_row(row, 0.0, text, inside(chars.start)..inside(chars.end))
                });
                Some(parts.collect())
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
