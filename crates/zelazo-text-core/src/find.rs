use std::{
    ops::Range,
    sync::{Arc, Mutex, PoisonError},
};

use crate::{
    buffer::{Buffer, Chunks},
    editor::Editor,
    motion::is_word,
};

/// What to look for in a text. A letter whose other case is more than one letter (German sharp s) matches only itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub text: String,
    pub match_case: bool,
    /// Only where no letter, digit or underscore goes on before or after.
    pub whole_word: bool,
}

impl Query {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// Every place of the text in `buffer`, in chars, from the start and without overlaps. The text is read piece by
    /// piece, so a huge one is not copied.
    pub fn find_in<'a>(&self, buffer: &'a Buffer) -> impl Iterator<Item = Range<usize>> + Clone + use<'a> {
        self.find_from(buffer, 0)
    }

    /// [`Self::find_in`] from the char `from` on.
    pub(crate) fn find_from<'a>(&self, buffer: &'a Buffer, from: usize) -> Finding<'a> {
        let from = buffer.clamp(from);
        let wanted: Arc<str> = self.folded(&self.text).into();
        Finding {
            length: wanted.chars().count(),
            rest: if wanted.is_empty() {
                None
            } else {
                Some(buffer.chunks_from(from))
            },
            query: self.options(),
            wanted,
            window: String::new(),
            at: 0,
            chars: from,
            before: from.checked_sub(1).and_then(|before| buffer.char_at(before)),
        }
    }

    /// The last place that starts before the char `before`.
    pub(crate) fn last_before(&self, buffer: &Buffer, before: usize) -> Option<Range<usize>> {
        let (mut end, mut reach) = (buffer.clamp(before), PIECE);
        while end > 0 {
            let start = end.saturating_sub(reach);
            let places = self.find_from(buffer, start).take_while(|place| place.start < end);
            if let Some(last) = places.last() {
                return Some(last);
            }
            (end, reach) = (start, reach.saturating_mul(2));
        }
        None
    }

    fn options(&self) -> Self {
        Self {
            text: String::new(),
            ..*self
        }
    }

    /// The text to compare, with as many chars as `text`.
    fn folded(&self, text: &str) -> String {
        if self.match_case {
            text.to_owned()
        } else if text.is_ascii() {
            text.to_ascii_lowercase()
        } else {
            text.chars().map(lower).collect()
        }
    }
}

fn lower(letter: char) -> char {
    let mut lower = letter.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(only), None) => only,
        _ => letter,
    }
}

impl Editor {
    /// The first place of `query` that starts at the char `from` or after it, also past those [`Editor::find`] lists.
    pub fn find_after(&self, query: &Query, from: usize) -> Option<Range<usize>> {
        let listed = self.find(query);
        match listed.get(listed.partition_point(|range| range.start < from)) {
            None if listed.len() == MOST_FOUND => query.find_from(self.buffer(), from).next(),
            place => place.cloned(),
        }
    }

    /// The last place of `query` that starts before the char `before`, also past those [`Editor::find`] lists.
    pub fn find_before(&self, query: &Query, before: usize) -> Option<Range<usize>> {
        let listed = self.find(query);
        let index = listed.partition_point(|range| range.start < before);
        if index == MOST_FOUND {
            query.last_before(self.buffer(), before)
        } else {
            listed.get(index.checked_sub(1)?).cloned()
        }
    }
}

/// How many bytes of the text are looked through at a time.
const PIECE: usize = 64 * 1024;

/// The places of a query found so far and what is left to look through.
#[derive(Clone)]
pub(crate) struct Finding<'a> {
    query: Query,
    /// What is looked for, folded as the text is.
    wanted: Arc<str>,
    /// Its chars.
    length: usize,
    /// `None` after the last piece.
    rest: Option<Chunks<'a>>,
    /// The piece of the text looked at.
    window: String,
    /// The byte of the window to go on from, and the char of the text that is.
    at: usize,
    chars: usize,
    /// The char before the window.
    before: Option<char>,
}

impl Finding<'_> {
    /// Goes to `byte` of the window.
    fn pass(&mut self, byte: usize) {
        self.chars += self
            .window
            .get(self.at..byte)
            .map_or(0, |passed| passed.chars().count());
        self.at = byte;
    }

    /// Reads the next piece behind what is left of the window; whether there was any.
    fn read_on(&mut self) -> bool {
        let Some(chunks) = &mut self.rest else {
            return false;
        };
        self.before = (self.window.get(..self.at))
            .and_then(|passed| passed.chars().next_back())
            .or(self.before);
        self.window.drain(..self.at);
        self.at = 0;
        let full = self.window.len() + PIECE;
        while self.window.len() < full {
            let Some(chunk) = chunks.next() else {
                self.rest = None;
                break;
            };
            self.window.push_str(&self.query.folded(chunk));
        }
        true
    }

    /// Whether a word reaches over an edge of the found `place` of the window.
    fn goes_on(&self, place: &Range<usize>) -> bool {
        let joined = |left: Option<char>, right: Option<char>| left.is_some_and(is_word) && right.is_some_and(is_word);
        let before = self.window.get(..place.start).and_then(|text| text.chars().next_back());
        let after = self.window.get(place.end..).and_then(|text| text.chars().next());
        joined(before.or(self.before), self.wanted.chars().next()) || joined(self.wanted.chars().next_back(), after)
    }
}

impl Iterator for Finding<'_> {
    type Item = Range<usize>;

    fn next(&mut self) -> Option<Range<usize>> {
        loop {
            let ahead = self.window.get(self.at..).unwrap_or_default();
            let found = ahead.find(&*self.wanted).filter(|_| !self.wanted.is_empty());
            let place = found.map(|at| self.at + at..self.at + at + self.wanted.len());
            match place {
                // Whether the word goes on is in the next piece.
                Some(place) if place.end == self.window.len() && self.rest.is_some() => {
                    self.pass(place.start);
                    self.read_on();
                }
                Some(place) => {
                    self.pass(place.start);
                    let start = self.chars;
                    let whole = !self.query.whole_word || !self.goes_on(&place);
                    self.at = place.end;
                    self.chars += self.length;
                    if whole {
                        return Some(start..self.chars);
                    }
                }
                None => {
                    let start = (self.window.len() + 1).saturating_sub(self.wanted.len()).max(self.at);
                    self.pass(self.window.floor_char_boundary(start));
                    if !self.read_on() {
                        return None;
                    }
                }
            }
        }
    }
}

/// [`Editor::find`](crate::Editor::find) answers with no more places than this.
pub const MOST_FOUND: usize = 1_000_000;

/// The matches of the last query, kept while neither the text nor the query changes.
#[derive(Debug, Default)]
pub(crate) struct FindCache(Mutex<Option<Found>>);

#[derive(Clone, Debug)]
struct Found {
    query: Query,
    revision: u64,
    matches: Arc<[Range<usize>]>,
}

impl Clone for FindCache {
    fn clone(&self) -> Self {
        Self(Mutex::new(
            self.0.lock().unwrap_or_else(PoisonError::into_inner).clone(),
        ))
    }
}

impl FindCache {
    pub(crate) fn get(&self, buffer: &Buffer, query: &Query, revision: u64) -> Arc<[Range<usize>]> {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = kept
            .as_ref()
            .filter(|found| found.revision == revision && found.query == *query)
        {
            return Arc::clone(&found.matches);
        }
        let matches: Arc<[Range<usize>]> = query.find_in(buffer).take(MOST_FOUND).collect();
        *kept = Some(Found {
            query: query.clone(),
            revision,
            matches: Arc::clone(&matches),
        });
        matches
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str, query: &Query) -> Vec<Range<usize>> {
        query.find_in(&Buffer::new(text)).collect()
    }

    #[test]
    fn places_are_counted_in_chars_and_do_not_overlap() {
        assert_eq!(found("żaba, żaby i żabka", &Query::new("żab")), [0..3, 6..9, 13..16]);
        assert_eq!(found("aaaa", &Query::new("aa")), [0..2, 2..4]);
        assert_eq!(found("one\ntwo", &Query::new("e\nt")), vec![2..5]);
        assert!(found("anything", &Query::default()).is_empty());
    }

    #[test]
    fn case_is_ignored_unless_asked_for_and_never_shifts_the_places() {
        let exact = Query {
            match_case: true,
            ..Query::new("Żółw")
        };
        assert_eq!(found("ŻÓŁW Żółw żółw", &Query::new("żółw")), [0..4, 5..9, 10..14]);
        assert_eq!(found("ŻÓŁW Żółw żółw", &exact), vec![5..9]);
        // The lower case of this letter is two chars long.
        assert_eq!(found("İİ x", &Query::new("X")), vec![3..4]);
    }

    #[test]
    fn a_whole_word_ends_where_letters_digits_and_underscores_do() {
        let word = |text: &str| Query {
            whole_word: true,
            ..Query::new(text)
        };
        assert_eq!(found("cat concat cat_2 (cat)", &word("cat")), [0..3, 18..21]);
        assert_eq!(
            found("a->b ->", &word("->")),
            [1..3, 5..7],
            "signs are no word to go on"
        );
    }

    /// Told apart from `find_in` by going over the whole text at once.
    fn at_once(text: &str, query: &Query) -> Vec<Range<usize>> {
        let (text, wanted) = (query.folded(text), query.folded(&query.text));
        let places = text.match_indices(&wanted).map(|(at, _)| at..at + wanted.len());
        let whole = |place: &Range<usize>| {
            let edge =
                |left: Option<char>, right: Option<char>| left.is_some_and(is_word) && right.is_some_and(is_word);
            let part = |part: Range<usize>| text.get(part).unwrap_or_default().chars();
            let (before, after) = (part(0..place.start).next_back(), part(place.end..text.len()).next());
            !edge(before, wanted.chars().next()) && !edge(wanted.chars().next_back(), after)
        };
        let (mut byte, mut char) = (0, 0);
        let mut chars_to = |to: usize| {
            char += text.get(byte..to).unwrap_or_default().chars().count();
            byte = to;
            char
        };
        places
            .filter(|place| !query.whole_word || whole(place))
            .map(|place| chars_to(place.start)..chars_to(place.end))
            .collect()
    }

    #[test]
    fn places_over_the_edges_of_the_pieces_are_found_as_in_the_whole_text() {
        let words = ["żaba", "ż", "aba", " ", "ab", "\n", "Żabaż", "aaaa"];
        for (seed, length) in [(1u32, 40_000), (7, 60_000)] {
            let mut state = seed;
            let text: String = (0..length)
                .map(|_| {
                    state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                    words[(state >> 16) as usize % words.len()]
                })
                .collect();
            let long: String = text.chars().skip(30_000).take(3000).collect();
            for wanted in ["żaba", "aa", "a", "abaż", "b\n", &long] {
                for (match_case, whole_word) in [(false, false), (true, false), (false, true)] {
                    let query = Query {
                        match_case,
                        whole_word,
                        ..Query::new(wanted)
                    };
                    let expected = at_once(&text, &query);
                    assert!(found(&text, &query) == expected, "{seed} {query:?}");
                    let buffer = Buffer::new(&text);
                    if let [.., before, last] = &*expected {
                        assert_eq!(query.last_before(&buffer, last.start), Some(before.clone()));
                        assert_eq!(query.find_from(&buffer, last.start).next(), Some(last.clone()));
                    }
                }
            }
        }
    }
}
