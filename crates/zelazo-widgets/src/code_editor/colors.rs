//! The colored parts of a line, from bytes of its text to bytes of the pieces it is shown as: rows of a wrapped line,
//! the window of a long one, tabs as spaces.

use std::{borrow::Cow, ops::Range};

use zelazo_ir::{Style, Token};
use zelazo_text_core::Tabs;

use super::{
    CodeEditor,
    columns::{Columns, expand_tabs},
    long::LONG_LINE,
};

/// A longer line keeps one color: its whole text would go through the syntax in every frame.
pub(super) const MOST_COLORED: usize = 200_000;

/// The colored parts of each piece of a line, with its row.
#[derive(Default)]
pub(super) struct Colored(Vec<(usize, Vec<(Range<usize>, Token)>)>);

impl Colored {
    /// `style` with the colored parts of the piece shown in `row`.
    pub(super) fn style(&self, row: usize, style: Style) -> Style {
        let parts = self.0.iter().filter(|(of, _)| *of == row).flat_map(|(_, parts)| parts);
        parts.fold(style, |style, (range, color)| {
            style.text_color(range.clone(), color.clone())
        })
    }
}

impl CodeEditor<'_> {
    pub(super) fn colored(&self, line: usize, text: &str, offsets: Option<&Columns>) -> Colored {
        let Some(colors) = &self.colors else {
            return Colored::default();
        };
        let chars = self.editor.buffer().line_len_chars(line);
        let whole_line;
        let text = if chars > MOST_COLORED {
            return Colored::default();
        } else if chars > LONG_LINE {
            whole_line = self.shown_line(line);
            &whole_line
        } else {
            text
        };
        let parts = self.parts_of(colors, line, text);
        if parts.is_empty() {
            return Colored::default();
        }
        let own;
        let (tabs, pieces): (&Tabs, Vec<(usize, usize, Cow<'_, str>)>) = match offsets {
            Some(Columns::Long(long)) => (&long.tabs, vec![(0, long.first, long.text.as_str().into())]),
            Some(Columns::Wrapped(wrapped)) => {
                let rows = wrapped.shaped_rows();
                let pieces = rows.map(|(row, text, _)| (row, wrapped.first_shown(row), text.into()));
                (&wrapped.tabs, pieces.collect())
            }
            // A line shaped whole is shown with its tabs as spaces, one char to a column.
            None | Some(Columns::Shaped(_)) => {
                own = Tabs::of(text, self.tab_width);
                (&own, vec![(0, 0, expand_tabs(text, self.tab_width).0.into())])
            }
        };
        let columns = shown_columns(text, tabs, &parts);
        let pieces = pieces.into_iter();
        Colored(
            pieces
                .map(|(row, first, piece)| (row, within(&piece, first, &columns)))
                .collect(),
        )
    }
}

/// The byte ranges of `text` as shown columns. Ranges out of order, past the end or inside a letter are left out.
fn shown_columns(text: &str, tabs: &Tabs, parts: &[(Range<usize>, Token)]) -> Vec<(Range<usize>, Token)> {
    let (mut byte, mut chars) = (0, 0);
    let mut columns = Vec::with_capacity(parts.len());
    for (range, color) in parts {
        let (Some(before), Some(inside)) = (text.get(byte..range.start), text.get(range.clone())) else {
            continue;
        };
        let start = chars + before.chars().count();
        chars = start + inside.chars().count();
        byte = range.end;
        columns.push((tabs.shown(start)..tabs.shown(chars), color.clone()));
    }
    columns
}

/// The parts of `columns` that fall in `piece`, which shows the columns from `first`, as bytes of it.
fn within(piece: &str, first: usize, columns: &[(Range<usize>, Token)]) -> Vec<(Range<usize>, Token)> {
    let bytes: Vec<usize> = piece.char_indices().map(|(at, _)| at).chain([piece.len()]).collect();
    let last = bytes.len() - 1;
    let byte = |column: usize| bytes.get(column.saturating_sub(first).min(last)).copied().unwrap_or(0);
    columns
        .iter()
        .map(|(range, color)| (byte(range.start)..byte(range.end), color.clone()))
        .filter(|(range, _)| !range.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colored(text: &str, ranges: &[Range<usize>], first: usize, piece: &str) -> Vec<Range<usize>> {
        let parts: Vec<_> = ranges
            .iter()
            .map(|range| (range.clone(), Token::new("color.info")))
            .collect();
        let columns = shown_columns(text, &Tabs::of(text, 4), &parts);
        within(piece, first, &columns)
            .into_iter()
            .map(|(range, _)| range)
            .collect()
    }

    #[test]
    fn bytes_of_the_line_become_bytes_of_what_is_shown() {
        assert_eq!(colored("\tżaba x", &[1..6, 7..8], 0, "    żaba x"), [4..9, 10..11]);
        assert_eq!(
            colored("one two three", &[2..5, 5..9], 4, "two "),
            [0..1, 1..4],
            "a row in the middle"
        );
        assert!(colored("one two", &[0..2, 2..3], 4, "two").is_empty());
    }

    #[test]
    fn a_range_that_cannot_be_is_left_out() {
        assert_eq!(colored("ża", &[1..2, 2..3, 0..2, 3..9], 0, "ża"), vec![2..3]);
    }
}
