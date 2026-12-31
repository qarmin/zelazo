use std::ops::Range;

use ropey::{LineType, Rope};
pub(crate) use ropey::{RopeSlice, iter::Chunks};

const LINES: LineType = LineType::Unicode;

/// A line and a column, both counted from 0; the column is in `char`s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

/// One replacement of the text, enough to undo itself: `removed` stood at `at`, `inserted` took its place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub at: usize,
    pub removed: String,
    pub inserted: String,
}

/// The text. A clone shares all of it, and after a change of either what both still have in common.
#[derive(Clone, Debug, Default)]
pub struct Buffer {
    rope: Rope,
}

impl Buffer {
    pub fn new(text: &str) -> Self {
        Self {
            rope: Rope::from_str(text),
        }
    }

    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    pub fn len_bytes(&self) -> usize {
        self.rope.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rope.len() == 0
    }

    /// Lines as a text editor counts them: an empty buffer and a buffer ending in a line break both have a last,
    /// empty line.
    pub fn len_lines(&self) -> usize {
        self.rope.len_lines(LINES)
    }

    /// The text of a line without its line break; empty for a line past the end.
    pub fn line_text(&self, line: usize) -> String {
        self.rope.get_line(line, LINES).map_or_else(String::new, without_break)
    }

    /// `line_text` of every line in `lines`, the rope walked once instead of looked up line by line; `None` for a line
    /// that takes more than `most` bytes, its break included, which is not copied.
    pub fn line_texts(&self, lines: Range<usize>, most: usize) -> impl Iterator<Item = Option<String>> + '_ {
        let start = lines.start.min(self.len_lines());
        self.rope
            .lines_at(start, LINES)
            .map(move |line| (line.len() <= most).then(|| without_break(line)))
            .chain(std::iter::repeat_with(|| Some(String::new())))
            .take(lines.len())
    }

    /// The text of a line piece by piece, its line break included; nothing past the end.
    pub(crate) fn line_chunks(&self, line: usize) -> impl Iterator<Item = &str> {
        self.rope
            .get_line(line, LINES)
            .into_iter()
            .flat_map(|slice| slice.chunks())
    }

    /// The text from the char `index` on, piece by piece.
    pub(crate) fn chunks_from(&self, index: usize) -> Chunks<'_> {
        let from = self.rope.char_to_byte_idx(self.clamp(index));
        self.rope.slice(from..).chunks()
    }

    /// The chars from `index` on.
    pub(crate) fn chars_from(&self, index: usize) -> impl Iterator<Item = char> + '_ {
        self.rope.chars_at(self.rope.char_to_byte_idx(self.clamp(index)))
    }

    /// The chars before `index`, the nearest first.
    pub(crate) fn chars_before(&self, index: usize) -> impl Iterator<Item = char> + '_ {
        self.rope
            .chars_at(self.rope.char_to_byte_idx(self.clamp(index)))
            .reversed()
    }

    /// The chars of a line, its line break included; none past the end.
    pub fn line_chars(&self, line: usize) -> impl Iterator<Item = char> + '_ {
        self.line_chunks(line).flat_map(str::chars)
    }

    /// The lines with their line breaks, the rope walked once.
    pub(crate) fn lines(&self) -> impl Iterator<Item = RopeSlice<'_>> {
        self.rope.lines(LINES)
    }

    /// The lines from `line` on, as [`Self::lines`]; none past the end.
    pub(crate) fn lines_from(&self, line: usize) -> impl Iterator<Item = RopeSlice<'_>> {
        self.rope.lines_at(line.min(self.len_lines()), LINES)
    }

    pub fn line_len_chars(&self, line: usize) -> usize {
        if line >= self.len_lines() {
            return 0;
        }
        let slice = self.rope.line(line, LINES);
        slice
            .trailing_line_break_idx(LINES)
            .map_or_else(|| slice.len_chars(), |end| slice.byte_to_char_idx(end))
    }

    pub fn line_start(&self, line: usize) -> usize {
        self.line_to_char(line.min(self.len_lines().saturating_sub(1)))
    }

    pub fn line_end(&self, line: usize) -> usize {
        self.line_range(line).end
    }

    /// The chars of a line without its line break; the last line for a line past the end.
    pub fn line_range(&self, line: usize) -> Range<usize> {
        let line = line.min(self.len_lines().saturating_sub(1));
        let bytes = self.rope.line_to_byte_idx(line, LINES)..self.rope.line_to_byte_idx(line + 1, LINES);
        let start = self.rope.byte_to_char_idx(bytes.start);
        let slice = self.rope.slice(bytes);
        let len = slice
            .trailing_line_break_idx(LINES)
            .map_or_else(|| slice.len_chars(), |end| slice.byte_to_char_idx(end));
        start..start + len
    }

    /// What a new line under `line` is parted from it by: the break that ends `line`, for the last one that of the line
    /// above it, or `\n` in a text of one line.
    pub fn break_after(&self, line: usize) -> String {
        let last = self.len_lines().saturating_sub(1);
        if last == 0 {
            return "\n".to_owned();
        }
        let line = line.min(last - 1);
        self.slice(self.line_end(line)..self.line_start(line + 1))
    }

    pub fn clamp(&self, index: usize) -> usize {
        index.min(self.len_chars())
    }

    pub fn position(&self, index: usize) -> Position {
        let index = self.clamp(index);
        let line = self.char_to_line(index);
        Position {
            line,
            column: index - self.line_to_char(line),
        }
    }

    /// The char index of a position, pulled back to the end of the line when the column is past it.
    pub fn index(&self, position: Position) -> usize {
        let line = position.line.min(self.len_lines().saturating_sub(1));
        self.line_start(line) + position.column.min(self.line_len_chars(line))
    }

    pub fn char_at(&self, index: usize) -> Option<char> {
        (index < self.len_chars()).then(|| self.rope.char(self.rope.char_to_byte_idx(index)))
    }

    pub fn slice(&self, range: Range<usize>) -> String {
        let end = self.clamp(range.end);
        let start = self.clamp(range.start).min(end);
        self.rope.slice(self.byte_range(start..end)).to_string()
    }

    /// The lines an edit of `range` can touch, as the first and how many: from the line before its start to the line
    /// after its end, as an edit can join a line break with its neighbor (`\r` and `\n`).
    pub(crate) fn lines_around(&self, range: Range<usize>) -> (usize, usize) {
        let end = self.clamp(range.end);
        let start = self.clamp(range.start).min(end);
        let first = self.char_to_line(start).saturating_sub(1);
        let last = (self.char_to_line(end) + 1).min(self.len_lines() - 1);
        (first, last + 1 - first)
    }

    pub fn text(&self) -> String {
        self.rope.to_string()
    }

    /// Replaces `range` with `text` and returns the edit that records it; the range is clamped to the buffer.
    pub fn replace(&mut self, range: Range<usize>, text: &str) -> Edit {
        let removed = self.slice(range.clone());
        let at = self.splice(range, text);
        Edit {
            at,
            removed,
            inserted: text.to_owned(),
        }
    }

    /// `replace` that remembers nothing; the char index it was done at.
    pub(crate) fn splice(&mut self, range: Range<usize>, text: &str) -> usize {
        let end = self.clamp(range.end);
        let start = self.clamp(range.start).min(end);
        let bytes = self.byte_range(start..end);
        if start < end {
            self.rope.remove(bytes.clone());
        }
        if !text.is_empty() {
            self.rope.insert(bytes.start, text);
        }
        start
    }

    fn byte_range(&self, chars: Range<usize>) -> Range<usize> {
        self.rope.char_to_byte_idx(chars.start)..self.rope.char_to_byte_idx(chars.end)
    }

    fn line_to_char(&self, line: usize) -> usize {
        self.rope.byte_to_char_idx(self.rope.line_to_byte_idx(line, LINES))
    }

    fn char_to_line(&self, index: usize) -> usize {
        self.rope.byte_to_line_idx(self.rope.char_to_byte_idx(index), LINES)
    }
}

impl From<Rope> for Buffer {
    fn from(rope: Rope) -> Self {
        Self { rope }
    }
}

/// The characters a line of a [`Buffer`] ends with.
pub const fn is_line_break(char: char) -> bool {
    matches!(
        char,
        '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

fn without_break(line: RopeSlice<'_>) -> String {
    let mut text = String::with_capacity(line.len());
    line.chunks().for_each(|chunk| text.push_str(chunk));
    let kept = text.trim_end_matches(is_line_break).len();
    text.truncate(kept);
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_positions_and_indexes_agree() {
        let buffer = Buffer::new("ab\ncde\n\nf");
        assert_eq!(buffer.len_lines(), 4);
        assert_eq!(buffer.line_text(1), "cde");
        assert_eq!(buffer.position(4), Position { line: 1, column: 1 });
        assert_eq!(buffer.index(Position { line: 1, column: 99 }), buffer.line_end(1));
        assert_eq!(buffer.line_len_chars(2), 0);
    }

    #[test]
    fn a_line_range_runs_from_the_line_start_over_its_chars_on_every_kind_of_line_break() {
        let long = "é".repeat(3000);
        for text in [
            "",
            "a",
            "a\n",
            "ab\r\ncd\rź\u{2028}\u{85}x\r\n",
            &format!("{long}\n{long}\r\n\n{long}"),
        ] {
            let buffer = Buffer::new(text);
            for line in 0..buffer.len_lines() + 2 {
                let last = line.min(buffer.len_lines() - 1);
                let start = buffer.line_start(last);
                assert_eq!(
                    buffer.line_range(line),
                    start..start + buffer.line_len_chars(last),
                    "{text:?} {line}"
                );
            }
        }
    }

    #[test]
    fn line_texts_of_a_range_are_the_line_texts_one_by_one() {
        let long = "é".repeat(3000);
        for text in [
            "",
            "a\n",
            "ab\r\ncd\rź\u{2028}\u{85}x\r\n",
            &format!("{long}\n{long}\r\n\n{long}"),
        ] {
            let buffer = Buffer::new(text);
            let lines = buffer.len_lines();
            for range in [0..lines, 1..lines + 2, lines..lines + 1, 0..0] {
                let one_by_one: Vec<String> = range.clone().map(|line| buffer.line_text(line)).collect();
                assert_eq!(
                    (buffer.line_texts(range.clone(), usize::MAX).flatten()).collect::<Vec<_>>(),
                    one_by_one,
                    "{text:?} {range:?}"
                );
                let short = buffer.line_texts(range.clone(), 100).map(|text| text.is_some());
                let expected = one_by_one.iter().map(|text| text.len() <= 100);
                assert!(short.eq(expected), "{range:?}");
            }
        }
    }

    #[test]
    fn a_trailing_line_break_leaves_an_empty_last_line() {
        let buffer = Buffer::new("a\n");
        assert_eq!(buffer.len_lines(), 2);
        assert_eq!(buffer.line_text(1), "");
        assert_eq!(buffer.position(2), Position { line: 1, column: 0 });
    }

    #[test]
    fn crlf_is_one_break_and_never_part_of_the_line() {
        let buffer = Buffer::new("a\r\nb");
        assert_eq!(buffer.line_text(0), "a");
        assert_eq!(buffer.line_len_chars(0), 1);
    }

    #[test]
    fn a_new_line_gets_the_break_of_its_neighbor() {
        let buffer = Buffer::new("a\r\nb\nc\u{2028}d");
        let breaks: Vec<String> = (0..5).map(|line| buffer.break_after(line)).collect();
        assert_eq!(breaks, ["\r\n", "\n", "\u{2028}", "\u{2028}", "\u{2028}"]);
        assert_eq!(
            (Buffer::new("a").break_after(0), Buffer::new("").break_after(3)),
            ("\n".to_owned(), "\n".to_owned())
        );
    }

    #[test]
    fn replace_returns_an_edit_that_can_undo_it() {
        let mut buffer = Buffer::new("hello world");
        let edit = buffer.replace(0..5, "goodbye");
        assert_eq!(buffer.text(), "goodbye world");
        assert_eq!((edit.at, edit.inserted.as_str()), (0, "goodbye"));
        buffer.replace(0..7, &edit.removed);
        assert_eq!(buffer.text(), "hello world");
    }

    #[test]
    fn ranges_past_the_end_are_clamped() {
        let mut buffer = Buffer::new("abc");
        let edit = buffer.replace(2..99, "Z");
        assert_eq!(buffer.text(), "abZ");
        assert_eq!(edit.removed, "c");
        assert_eq!(buffer.slice(5..9), "");
    }

    #[test]
    fn multibyte_text_is_counted_in_chars() {
        let buffer = Buffer::new("zażółć\nłódź");
        assert_eq!(buffer.len_chars(), 11);
        assert_eq!(buffer.position(8), Position { line: 1, column: 1 });
        assert_eq!(buffer.char_at(2), Some('ż'));
    }
}
