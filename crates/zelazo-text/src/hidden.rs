//! Which bytes of a text the glyphs of its shortened form stand for, so that a color or a line under a part of the text
//! falls on that part also behind an ellipsis.

use std::{borrow::Cow, ops::Range};

use zelazo_theme::Typography;

use super::ELLIPSIS;
use crate::shaped::ShapedText;

/// For every place in `shown`, which `text` was cut to with an ellipsis, and for its end the byte of `text` that stands
/// there; and the bytes of `text` left out.
fn sources(text: &str, shown: &str) -> (Vec<u32>, Range<u32>) {
    let place = |byte: usize| u32::try_from(byte).unwrap_or(u32::MAX);
    let mut sources = vec![0; shown.len() + 1];
    let mut hidden = None;
    let mut next = 0;
    for (at, char) in shown.char_indices() {
        let same = text.get(next..).is_some_and(|rest| rest.starts_with(char));
        if !same && char != '\n' {
            // The ellipsis, or right behind one that stands where the text has one itself.
            let is_ellipsis = shown.get(at..).is_some_and(|rest| rest.starts_with(ELLIPSIS));
            let rest = if is_ellipsis { at + ELLIPSIS.len() } else { at };
            let tail = text.len().saturating_sub(shown.len() - rest).max(next);
            hidden.get_or_insert(place(next)..place(tail));
            if is_ellipsis {
                if let Some(source) = sources.get_mut(at) {
                    *source = place(next);
                }
                next = tail;
                continue;
            }
            next = tail;
        }
        if let Some(source) = sources.get_mut(at) {
            *source = place(next);
        }
        // A line break that is not in the text parts a word wider than the box.
        if same || char != '\n' {
            next += char.len_utf8();
        }
    }
    if let Some(end) = sources.last_mut() {
        *end = place(text.len());
    }
    (sources, hidden.unwrap_or(place(next)..place(text.len())))
}

/// The typography of `shown`, which `text` was cut to: its parts stand where the bytes they are of do, and the ellipsis
/// is set as the text itself.
pub(super) fn of_shown<'a>(text: &str, shown: &str, typography: &'a Typography) -> Cow<'a, Typography> {
    if typography.parts.is_empty() || text == shown {
        return Cow::Borrowed(typography);
    }
    let (mut sources, hidden) = sources(text, shown);
    let mut source = 0;
    for (at, place) in sources.iter_mut().enumerate() {
        if shown.is_char_boundary(at) {
            let ellipsis = *place == hidden.start && shown.get(at..).is_some_and(|rest| rest.starts_with(ELLIPSIS));
            source = if ellipsis { u32::MAX } else { *place };
        }
        *place = source;
    }
    let source = |at: usize| sources.get(at).copied().unwrap_or(u32::MAX);
    Cow::Owned(typography.moved_parts(shown.len(), source))
}

impl ShapedText {
    /// The shaped `shown` with the places of the `text` it was cut from.
    pub(super) fn cut_from(&self, text: &str, shown: &str) -> Self {
        let (sources, hidden) = sources(text, shown);
        let source = |at: usize| sources.get(at).copied().unwrap_or_default();
        let mut cut = self.clone();
        cut.hidden = hidden;
        for line in &mut cut.lines {
            line.text = source(line.text.start) as usize..source(line.text.end) as usize;
        }
        for glyph in cut.runs.iter_mut().flat_map(|run| &mut run.glyphs) {
            glyph.text = source(glyph.text as usize);
        }
        cut
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_shown_stands_for_its_own_part_of_the_text() {
        let of = |text: &str, shown: &str| {
            let (sources, hidden) = sources(text, shown);
            let parts = shown.char_indices().map(|(at, _)| sources[at]).collect::<Vec<_>>();
            (parts, hidden)
        };
        assert_eq!(of("abcdef", "ab…"), (vec![0, 1, 2], 2..6));
        assert_eq!(of("ab cdef", "ab…f"), (vec![0, 1, 2, 6], 2..6));
        assert_eq!(of("ab…def", "ab…"), (vec![0, 1, 2], 5..8), "its own ellipsis");
        assert_eq!(of("ab…def", "ab…f"), (vec![0, 1, 2, 7], 5..7));
        assert_eq!(
            of("abcdef gh", "abc\nde…"),
            (vec![0, 1, 2, 3, 3, 4, 5], 5..9),
            "a broken word"
        );
        assert_eq!(of("zażółć gęś", "za…ęś"), (vec![0, 1, 2, 12, 14], 2..12));
        assert_eq!(of("ab", "…"), (vec![0], 0..2));
    }
}
