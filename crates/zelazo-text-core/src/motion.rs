use unicode_segmentation::UnicodeSegmentation;

use crate::buffer::{Buffer, Position};

/// A way to move a caret; vertical motions keep the column the caret started from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    LineStart,
    /// The first char of the line that is not a blank; from there, and on a line of blanks, the start of the line.
    TextStart,
    LineEnd,
    DocumentStart,
    DocumentEnd,
    PageUp(usize),
    PageDown(usize),
}

/// How far around a position grapheme clusters are looked up; clusters longer than this are not expected in text.
const GRAPHEME_WINDOW: usize = 64;

pub(crate) fn previous_grapheme(buffer: &Buffer, index: usize) -> usize {
    if index == 0 {
        return 0;
    }
    let start = index.saturating_sub(GRAPHEME_WINDOW);
    let text = buffer.slice(start..index);
    let last = text.graphemes(true).next_back().map_or(1, |g| g.chars().count());
    index - last
}

pub(crate) fn next_grapheme(buffer: &Buffer, index: usize) -> usize {
    if index >= buffer.len_chars() {
        return buffer.len_chars();
    }
    let text = buffer.slice(index..index + GRAPHEME_WINDOW);
    let first = text.graphemes(true).next().map_or(1, |g| g.chars().count());
    index + first
}

/// In the order in which one of two that meet is taken for the place between them.
#[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
enum Class {
    Space,
    Other,
    Word,
}

pub(crate) fn is_word(character: char) -> bool {
    class(character) == Class::Word
}

fn class(character: char) -> Class {
    if character.is_whitespace() {
        Class::Space
    } else if character.is_alphanumeric() || character == '_' {
        Class::Word
    } else {
        Class::Other
    }
}

/// The run of chars of one kind (a word, spaces, punctuation) on the line of `index` that touches `index`; where two of
/// them meet the word, else the punctuation, as a press on the right half of a word's last char is nearest to the place
/// behind it. Empty on an empty line.
pub(crate) fn word_around(buffer: &Buffer, index: usize) -> std::ops::Range<usize> {
    let line = buffer.position(index).line;
    let (line_start, line_end) = (buffer.line_start(line), buffer.line_end(line));
    let index = index.clamp(line_start, line_end);
    let class_at = |at: usize| {
        let on_line = (line_start..line_end).contains(&at);
        on_line.then(|| buffer.char_at(at).map(class)).flatten()
    };
    let before = index
        .checked_sub(1)
        .filter(|&before| class_at(before) > class_at(index));
    let pivot = before.unwrap_or(index);
    let Some(kind) = class_at(pivot) else {
        return index..index;
    };
    let before = run(buffer.chars_before(pivot).take(pivot - line_start), kind);
    let after = run(buffer.chars_from(pivot).take(line_end - pivot), kind);
    pivot - before..pivot + after
}

/// How many of the first `chars` are of one class.
fn run(chars: impl Iterator<Item = char>, kind: Class) -> usize {
    chars.take_while(|&char| class(char) == kind).count()
}

pub(crate) fn word_left(buffer: &Buffer, index: usize) -> usize {
    let at = index - run(buffer.chars_before(index), Class::Space);
    match buffer.chars_before(at).next().map(class) {
        Some(kind) => at - run(buffer.chars_before(at), kind),
        None => at,
    }
}

pub(crate) fn word_right(buffer: &Buffer, index: usize) -> usize {
    let at = match buffer.char_at(index).map(class) {
        Some(kind) => index + run(buffer.chars_from(index), kind),
        None => index,
    };
    at + run(buffer.chars_from(at), Class::Space)
}

fn text_start(buffer: &Buffer, line: usize, head: usize) -> usize {
    let (start, end) = (buffer.line_start(line), buffer.line_end(line));
    let text = start + run(buffer.chars_from(start).take(end - start), Class::Space);
    if text == head || text == end { start } else { text }
}

/// The new head for `motion` and the column to remember for the next vertical motion (`None` keeps the old one).
pub(crate) fn apply(buffer: &Buffer, head: usize, goal: Option<usize>, motion: Motion) -> (usize, Option<usize>) {
    let position = buffer.position(head);
    let vertical = |delta: isize| {
        let column = goal.unwrap_or(position.column);
        let last = buffer.len_lines().saturating_sub(1);
        let line = position.line.saturating_add_signed(delta).min(last);
        let at_edge = (delta < 0 && position.line == 0) || (delta > 0 && position.line == last);
        if at_edge {
            let edge = if delta < 0 { 0 } else { buffer.len_chars() };
            return (edge, None);
        }
        (buffer.index(Position { line, column }), Some(column))
    };
    match motion {
        Motion::Left => (previous_grapheme(buffer, head), None),
        Motion::Right => (next_grapheme(buffer, head), None),
        Motion::WordLeft => (word_left(buffer, head), None),
        Motion::WordRight => (word_right(buffer, head), None),
        Motion::LineStart => (buffer.line_start(position.line), None),
        Motion::TextStart => (text_start(buffer, position.line, head), None),
        Motion::LineEnd => (buffer.line_end(position.line), None),
        Motion::DocumentStart => (0, None),
        Motion::DocumentEnd => (buffer.len_chars(), None),
        Motion::Up => vertical(-1),
        Motion::Down => vertical(1),
        Motion::PageUp(lines) => vertical(-(lines as isize)),
        Motion::PageDown(lines) => vertical(lines as isize),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphemes_move_as_one_unit() {
        let buffer = Buffer::new("a\u{301}b");
        assert_eq!(next_grapheme(&buffer, 0), 2);
        assert_eq!(previous_grapheme(&buffer, 2), 0);
        let family = Buffer::new("x👨‍👩‍👧y");
        assert_eq!(next_grapheme(&family, 1), family.len_chars() - 1);
    }

    #[test]
    fn words_skip_runs_of_one_class() {
        let buffer = Buffer::new("foo_bar  +baz");
        assert_eq!(word_right(&buffer, 0), 9);
        assert_eq!(word_right(&buffer, 9), 10);
        assert_eq!(word_left(&buffer, 13), 10);
        assert_eq!(word_left(&buffer, 9), 0);
    }

    #[test]
    fn vertical_motion_remembers_the_column_across_short_lines() {
        let buffer = Buffer::new("abcdef\nab\nabcdef");
        let (on_short, goal) = apply(&buffer, 5, None, Motion::Down);
        assert_eq!(buffer.position(on_short), Position { line: 1, column: 2 });
        let (back, _) = apply(&buffer, on_short, goal, Motion::Down);
        assert_eq!(buffer.position(back), Position { line: 2, column: 5 });
    }

    #[test]
    fn up_on_the_first_line_goes_to_the_start_and_down_on_the_last_to_the_end() {
        let buffer = Buffer::new("abc\ndef");
        assert_eq!(apply(&buffer, 2, None, Motion::Up).0, 0);
        assert_eq!(apply(&buffer, 5, None, Motion::Down).0, 7);
    }

    #[test]
    fn the_start_of_the_text_and_of_the_line_take_turns() {
        let buffer = Buffer::new("  \tab c\n   \n\nd");
        let from = |head| apply(&buffer, head, None, Motion::TextStart).0;
        assert_eq!([7, 4, 3, 0, 1].map(from), [3, 3, 0, 3, 3]);
        assert_eq!([11, 9, 8].map(from), [8, 8, 8], "a line of blanks");
        assert_eq!(from(12), 12, "an empty line");
        assert_eq!([13, 14].map(from), [13, 13], "no indent");
    }

    #[test]
    fn line_motions_stay_on_their_line() {
        let buffer = Buffer::new("ab\ncd");
        assert_eq!(apply(&buffer, 4, None, Motion::LineStart).0, 3);
        assert_eq!(apply(&buffer, 3, None, Motion::LineEnd).0, 5);
        assert_eq!(apply(&buffer, 0, None, Motion::LineEnd).0, 2);
    }
}
