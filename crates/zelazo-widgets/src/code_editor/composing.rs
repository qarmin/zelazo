//! The text an input method is composing: shown in the line of the caret, though not in the buffer yet, so what stands
//! behind the caret there is moved.

use std::ops::Range;

use zelazo_ir::Token;

use super::{CodeEditor, Colors};

impl CodeEditor<'_> {
    /// What an input method is composing at the caret, in chars: how long it is and where its own cursor is.
    pub(super) fn composed(&self) -> Option<(&str, usize, usize)> {
        let (text, cursor) = self.cx.composition(self.key)?;
        let before = text.get(..cursor).map_or(0, |head| head.chars().count());
        Some((text, text.chars().count(), before))
    }

    fn composed_on(&self, line: usize) -> Option<(&str, usize, usize)> {
        self.composed().filter(|_| self.caret.line == line)
    }

    /// The line as it is in the buffer, and on the caret's line with the composed text put in at the caret: it is
    /// shown there, but is not in the buffer until the input method commits it.
    pub(super) fn shown_line(&self, line: usize) -> String {
        self.shown(line, self.editor.buffer().line_text(line))
    }

    /// `text` of `line` from the buffer as `shown_line` shows it.
    pub(super) fn shown(&self, line: usize, text: String) -> String {
        let Some((composed, ..)) = self.composed_on(line) else {
            return text;
        };
        match text.split_at_checked(byte_of(&text, self.caret.column)) {
            Some((head, tail)) => format!("{head}{composed}{tail}"),
            None => text,
        }
    }

    /// How many chars of the buffer a `shown_line` has: all but the composed text.
    pub(super) fn buffer_chars(&self, line: usize, shown: &str) -> usize {
        let composed = self.composed_on(line);
        shown
            .chars()
            .count()
            .saturating_sub(composed.map_or(0, |(_, length, _)| length))
    }

    /// Columns of a line in the buffer as columns of its `shown_line`.
    pub(super) fn moved_by_composing(&self, line: usize, columns: Range<usize>) -> Range<usize> {
        let Some((_, length, _)) = self.composed_on(line) else {
            return columns;
        };
        let moved = moved_by(columns, self.caret.column, length);
        moved.start..moved.end.max(moved.start)
    }

    /// The colored parts of a line, in bytes of `shown`, its `shown_line`. The syntax gets the text of the buffer: the
    /// composed one is no part of the code yet.
    pub(super) fn parts_of(&self, colors: &Colors<'_>, line: usize, shown: &str) -> Vec<(Range<usize>, Token)> {
        let Some((composed, ..)) = self.composed_on(line) else {
            return colors(line, shown);
        };
        let text = self.editor.buffer().line_text(line);
        let caret = byte_of(&text, self.caret.column);
        let mut parts = colors(line, &text);
        for (range, _) in &mut parts {
            *range = moved_by(range.clone(), caret, composed.len());
        }
        parts
    }

    /// The caret's column in `shown_line`: after the part of the composed text the input method's cursor passed.
    pub(super) fn shown_column(&self) -> usize {
        self.caret.column + self.composed().map_or(0, |(.., before)| before)
    }
}

fn byte_of(text: &str, column: usize) -> usize {
    text.char_indices().nth(column).map_or(text.len(), |(byte, _)| byte)
}

/// Where `range` of a text is after `length` more is put in at `at`; a range that reaches over `at` has it inside.
fn moved_by(range: Range<usize>, at: usize, length: usize) -> Range<usize> {
    let start = if range.start >= at { length } else { 0 };
    let end = if range.end > at { length } else { 0 };
    range.start.saturating_add(start)..range.end.saturating_add(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_starts_at_the_caret_goes_behind_the_composed_text_and_what_ends_there_stays() {
        assert_eq!(moved_by(0..3, 3, 2), 0..3);
        assert_eq!(moved_by(3..5, 3, 2), 5..7);
        assert_eq!(moved_by(1..5, 3, 2), 1..7);
        assert_eq!(moved_by(1..usize::MAX, 3, 2), 1..usize::MAX);
    }
}
