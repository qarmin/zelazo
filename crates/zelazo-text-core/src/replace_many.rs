//! One text put in many places at once: past a few of them the text is built anew while the places are found, so
//! neither the places nor the edits are kept in memory, however many there are.

use std::ops::Range;

use ropey::RopeBuilder;

use crate::{
    buffer::{Buffer, Chunks},
    editor::Editor,
    find::Query,
    selection::{Selection, Selections},
};

/// Up to this many places are changed one by one, which leaves the rest of the text shared with the undo log.
const FEW: usize = 1024;

impl Editor {
    /// Replaces every place of `query` with `text` as one undo step; the selections stay on their text.
    pub fn replace_all(&mut self, query: &Query, text: &str) {
        let buffer = self.buffer().clone();
        self.replace_each_with(query.find_in(&buffer), text);
    }

    /// `replace_ranges` with one text for all: the ranges in order and apart from each other.
    pub(crate) fn replace_each_with(&mut self, ranges: impl Iterator<Item = Range<usize>> + Clone, text: &str) {
        let few: Vec<_> = ranges.clone().take(FEW + 1).map(|range| (range, text)).collect();
        if few.len() <= FEW {
            self.replace_ranges(&few);
            return;
        }
        let mut selections: Vec<Follower> = self.selections().iter().map(Follower::new).collect();
        let length = text.chars().count();
        let mut old = Walk::new(self.buffer());
        let mut new = RopeBuilder::new();
        let mut around: Option<Range<usize>> = None;
        for range in ranges {
            old.pass(range.start, |kept| new.append(kept));
            old.pass(range.end, |_| ());
            new.append(text);
            for selection in &mut selections {
                selection.see(&range, length);
            }
            around = Some(around.map_or(range.start, |around| around.start)..range.end);
        }
        old.pass(usize::MAX, |kept| new.append(kept));
        let after = selections.into_iter().map(Follower::end).collect();
        self.replace_buffer(
            Buffer::from(new.finish()),
            around.unwrap_or_default(),
            Selections::from_vec(after),
        );
    }
}

/// A way through a text from its start on.
struct Walk<'a> {
    chunks: Chunks<'a>,
    chunk: &'a str,
    at: usize,
}

impl<'a> Walk<'a> {
    fn new(buffer: &'a Buffer) -> Self {
        Self {
            chunks: buffer.chunks_from(0),
            chunk: "",
            at: 0,
        }
    }

    /// Goes on to the char `to`, or to the end, and gives `out` what it passes.
    fn pass(&mut self, to: usize, mut out: impl FnMut(&str)) {
        while self.at < to {
            if self.chunk.is_empty() {
                let Some(chunk) = self.chunks.next() else {
                    return;
                };
                self.chunk = chunk;
            }
            let wanted = to - self.at;
            // As many bytes hold at most as many chars.
            let inside = if self.chunk.len() <= wanted {
                None
            } else {
                self.chunk.char_indices().nth(wanted)
            };
            let (passed, rest) = match inside {
                Some((byte, _)) => self.chunk.split_at(byte),
                None => (self.chunk, ""),
            };
            self.at += inside.map_or_else(|| passed.chars().count(), |_| wanted);
            self.chunk = rest;
            out(passed);
        }
    }
}

/// Where a place of the text goes while ranges before it, in order, get another text.
struct Place {
    at: usize,
    /// Text put in right here comes before the place.
    past: bool,
    shift: isize,
    found: Option<usize>,
}

impl Place {
    fn see(&mut self, range: &Range<usize>, length: usize) {
        if self.found.is_some() {
            return;
        }
        if range.end < self.at || (range.end == self.at && (self.past || !range.is_empty())) {
            self.shift += signed(length) - signed(range.len());
        } else if range.start < self.at {
            // Inside what was replaced: as far into the new text as there is of it.
            let inside = (self.at - range.start).min(length);
            self.found = Some(range.start.saturating_add_signed(self.shift) + inside);
        } else {
            self.found = Some(self.at.saturating_add_signed(self.shift));
        }
    }

    fn end(self) -> usize {
        self.found.unwrap_or(self.at.saturating_add_signed(self.shift))
    }
}

/// A selection that stays on its text while the text around it changes.
pub(crate) struct Follower {
    start: Place,
    end: Place,
    backwards: bool,
}

impl Follower {
    pub(crate) fn new(selection: &Selection) -> Self {
        let place = |at, past| Place {
            at,
            past,
            shift: 0,
            found: None,
        };
        Self {
            // What is put in where a selection starts comes inside it, where a caret stands goes before it.
            start: place(selection.start(), selection.is_caret()),
            end: place(selection.end(), true),
            backwards: selection.head < selection.anchor,
        }
    }

    /// `range` got a text of `length` chars.
    pub(crate) fn see(&mut self, range: &Range<usize>, length: usize) {
        self.start.see(range, length);
        self.end.see(range, length);
    }

    pub(crate) fn end(self) -> Selection {
        let (start, end) = (self.start.end(), self.end.end());
        if self.backwards {
            Selection::new(end, start)
        } else {
            Selection::new(start, end)
        }
    }
}

pub(crate) fn signed(chars: usize) -> isize {
    isize::try_from(chars).unwrap_or(isize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same change made place by place.
    fn one_by_one(editor: &Editor, query: &Query, text: &str) -> Editor {
        let changes: Vec<_> = query.find_in(editor.buffer()).map(|range| (range, text)).collect();
        assert!(changes.len() > FEW, "{}", changes.len());
        let mut editor = editor.clone();
        editor.replace_ranges(&changes);
        editor
    }

    #[test]
    fn many_places_give_the_text_and_the_selections_of_a_change_place_by_place() {
        let text = "żaba i kot\n\tkot żab ".repeat(3000);
        let length = text.chars().count();
        for (wanted, new) in [("kot", "pies"), ("ż", ""), (" ", "\n\n"), ("a", "ąę")] {
            let mut editor = Editor::new(&text);
            editor.set_selections(Selections::from_vec(vec![
                Selection::caret(8),
                Selection::new(1000, 100),
                Selection::new(20_001, 40_002),
                Selection::caret(length),
            ]));
            let query = Query::new(wanted);
            let expected = one_by_one(&editor, &query, new);
            editor.replace_all(&query, new);
            assert!(editor.text() == expected.text(), "{wanted} {new}");
            assert_eq!(editor.selections(), expected.selections(), "{wanted} {new}");
            assert!(editor.undo());
            assert!(editor.text() == text, "undone: {wanted} {new}");
            assert!(editor.redo());
            assert!(editor.text() == expected.text(), "done again: {wanted} {new}");
        }
    }

    #[test]
    fn the_wrapped_rows_follow_a_change_of_many_places() {
        let grid = crate::WrapGrid { columns: 9, tab: 4 };
        let mut editor = Editor::new(&"some words\n".repeat(3000));
        assert_eq!(editor.wraps(grid).rows(), 6001);
        editor.replace_all(&Query::new("some "), "\n");
        assert_eq!(editor.wraps(grid).rows(), 6001);
        assert_eq!(editor.wraps(grid).first_row(3), 3);
    }
}
