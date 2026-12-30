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
use crate::style::selected_variant;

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
    /// `on_boxes` are the chars that lie on the box of the selection or of a match, in any order.
    pub(super) fn colored(
        &self,
        line: usize,
        text: &str,
        offsets: Option<&Columns>,
        on_boxes: Vec<Range<usize>>,
    ) -> Colored {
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
        let mut columns = shown_columns(text, tabs, &parts);
        if !on_boxes.is_empty() {
            let on_boxes = joined(on_boxes).into_iter();
            let on_boxes: Vec<_> = on_boxes
                .map(|chars| tabs.shown(chars.start)..tabs.shown(chars.end))
                .collect();
            columns = parted(columns, &on_boxes, |color| selected_variant(self.cx, color));
        }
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

/// The same chars as ranges in order that do not overlap.
fn joined(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_unstable_by_key(|range| range.start);
    ranges.dedup_by(|next, last| {
        let joins = next.start <= last.end;
        if joins {
            last.end = last.end.max(next.end);
        }
        joins
    });
    ranges
}

/// `columns` with the parts of them in one of `selected`, which are in order and do not overlap, in the color `variant`
/// gives.
fn parted(
    columns: Vec<(Range<usize>, Token)>,
    selected: &[Range<usize>],
    variant: impl Fn(&Token) -> Option<Token>,
) -> Vec<(Range<usize>, Token)> {
    let mut parted = Vec::with_capacity(columns.len());
    for (range, color) in columns {
        let first = selected.partition_point(|selected| selected.end <= range.start);
        let mut here = selected
            .iter()
            .skip(first)
            .take_while(|it| it.start < range.end)
            .peekable();
        let Some(variant) = here.peek().and_then(|_| variant(&color)) else {
            parted.push((range, color));
            continue;
        };
        let mut at = range.start;
        for selected in here {
            let inside = selected.start.max(at)..selected.end.min(range.end);
            parted.push((at..inside.start, color.clone()));
            at = inside.end;
            parted.push((inside, variant.clone()));
        }
        parted.push((at..range.end, color));
    }
    parted.retain(|(range, _)| !range.is_empty());
    parted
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
    fn a_colored_part_changes_its_color_where_it_is_selected() {
        let color = Token::new("color.info");
        let split = |selected: &[Range<usize>]| -> Vec<(Range<usize>, bool)> {
            let columns = vec![(2..6, color.clone()), (8..10, color.clone())];
            let variant = |_: &Token| Some(Token::new("color.info-selected"));
            let parts = parted(columns, selected, variant).into_iter();
            parts.map(|(range, shown)| (range, shown != color)).collect()
        };
        assert_eq!(split(&[0..2, 20..21]), [(2..6, false), (8..10, false)]);
        assert_eq!(
            split(&[0..3, 4..9]),
            [(2..3, true), (3..4, false), (4..6, true), (8..9, true), (9..10, false)]
        );
        assert_eq!(split(&[0..20, 20..21]), [(2..6, true), (8..10, true)]);
    }

    #[test]
    fn a_match_inside_the_selection_is_one_range_with_it() {
        assert_eq!(joined(vec![9..20, 0..5, 3..4, 5..6]), [0..6, 9..20]);
        assert!(joined(Vec::new()).is_empty());
    }

    #[test]
    fn a_range_that_cannot_be_is_left_out() {
        assert_eq!(colored("ża", &[1..2, 2..3, 0..2, 3..9], 0, "ża"), vec![2..3]);
    }
}
