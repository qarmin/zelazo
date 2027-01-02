//! The places of the last query, brought up to date after an edit by looking through the lines it touched only.

use std::{
    ops::Range,
    sync::{Arc, Mutex, PoisonError},
};

use crate::{
    buffer::{Buffer, is_line_break},
    find::{MOST_FOUND, Query},
};

/// The places of the last query, until the query changes.
#[derive(Debug, Default)]
pub(crate) struct FindCache(Mutex<Option<Found>>);

#[derive(Clone, Debug)]
struct Found {
    query: Query,
    revision: u64,
    places: Arc<[Range<usize>]>,
    /// The chars of the text looked through.
    length: usize,
    same: Same,
}

/// How many chars at the start and at the end of a text no edit touched.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Same {
    pub(crate) start: usize,
    pub(crate) end: usize,
}

impl Clone for FindCache {
    fn clone(&self) -> Self {
        Self(Mutex::new(
            self.0.lock().unwrap_or_else(PoisonError::into_inner).clone(),
        ))
    }
}

impl FindCache {
    /// The text was edited and is the `same` as before it at both ends.
    pub(crate) fn note(&mut self, same: Same) {
        if let Some(found) = self.0.get_mut().unwrap_or_else(PoisonError::into_inner) {
            found.same.start = found.same.start.min(same.start);
            found.same.end = found.same.end.min(same.end);
        }
    }

    pub(crate) fn forget(&mut self) {
        *self.0.get_mut().unwrap_or_else(PoisonError::into_inner) = None;
    }

    pub(crate) fn get(&self, buffer: &Buffer, query: &Query, revision: u64) -> Arc<[Range<usize>]> {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let found = kept.take().filter(|found| found.query == *query);
        let places = match &found {
            Some(found) if found.revision == revision => Arc::clone(&found.places),
            Some(found) => found
                .after_edits(buffer)
                .unwrap_or_else(|| query.find_in(buffer).take(MOST_FOUND).collect()),
            None => query.find_in(buffer).take(MOST_FOUND).collect(),
        };
        let length = buffer.len_chars();
        *kept = Some(Found {
            query: query.clone(),
            revision,
            places: Arc::clone(&places),
            length,
            same: Same {
                start: length,
                end: length,
            },
        });
        places
    }
}

impl Found {
    /// The places in the edited text; `None` when only looking through all of it tells them. Places lie within lines
    /// then, so what is in an untouched line is where it was, whatever places overlapped before it.
    fn after_edits(&self, buffer: &Buffer) -> Option<Arc<[Range<usize>]>> {
        if self.places.len() >= MOST_FOUND || self.query.text.contains(is_line_break) {
            return None;
        }
        let length = buffer.len_chars();
        let line_of = |index| buffer.position(index).line;
        let from = buffer.line_start(line_of(self.same.start));
        let after = line_of(length.checked_sub(self.same.end)?) + 1;
        let until = if after < buffer.len_lines() {
            buffer.line_start(after)
        } else {
            length
        };
        let old_until = self.length.checked_sub(length - until)?;
        let first = self.places.partition_point(|place| place.start < from);
        let last = self.places.partition_point(|place| place.start < old_until).max(first);
        let moved = |index: usize| index - old_until + until;
        let places = (self.places.get(..first)?.iter().cloned())
            .chain(self.query.find_from(buffer, from).before(until))
            .chain((self.places.get(last..)?.iter()).map(|place| moved(place.start)..moved(place.end)))
            .take(MOST_FOUND);
        Some(places.collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Editor, Selection, Selections};

    struct Random(u32);

    impl Random {
        fn below(&mut self, limit: usize) -> usize {
            self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (self.0 >> 8) as usize % limit
        }
    }

    #[test]
    fn the_places_after_edits_are_those_of_the_whole_text() {
        const WORDS: [&str; 9] = ["żaba", "aba", "a", " ", "ab", "\n", "\r\n", "\r", "_"];
        let wanted = ["aba", "aa", "a", "żab", "b\n", "ab ab", ""];
        for (seed, whole_word) in [(3, false), (11, true), (29, false)] {
            let mut random = Random(seed);
            let text: String = (0..300).map(|_| WORDS[random.below(WORDS.len())]).collect();
            for wanted in wanted {
                let query = Query {
                    whole_word,
                    ..Query::new(wanted)
                };
                let mut editor = Editor::new(&text);
                editor.find(&query);
                for step in 0..200 {
                    let length = editor.buffer().len_chars() + 1;
                    let carets = (0..=random.below(3)).map(|_| {
                        let start = random.below(length);
                        Selection::new(start, start + random.below(4))
                    });
                    editor.set_selections(Selections::from_vec(carets.collect()));
                    match random.below(8) {
                        0 => editor.backspace(),
                        1 => drop(editor.undo()),
                        2 => drop(editor.redo()),
                        3 => editor.replace_all(&Query::new("b"), "ab"),
                        _ => editor.insert(WORDS[random.below(WORDS.len())]),
                    }
                    // Several edits between two looks.
                    if random.below(3) > 0 {
                        let expected: Vec<_> = query.find_in(editor.buffer()).collect();
                        assert_eq!(*editor.find(&query), expected, "{seed} {wanted:?} {step}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_change_kept_as_a_whole_text_is_looked_through_again() {
        let mut editor = Editor::new(&"one two\n".repeat(20_000));
        let query = Query::new("two");
        assert_eq!(editor.find(&query).len(), 20_000);
        editor.replace_all(&Query::new("one"), "two");
        assert_eq!(editor.find(&query).len(), 40_000);
        editor.undo();
        assert_eq!(editor.find(&query).len(), 20_000);
    }
}
