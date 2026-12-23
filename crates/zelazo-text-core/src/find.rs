use std::{
    ops::Range,
    sync::{Arc, Mutex, PoisonError},
};

use crate::{buffer::Buffer, motion::is_word};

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

    /// Every place of the text in `buffer`, in chars, from the start and without overlaps.
    pub fn find_in(&self, buffer: &Buffer) -> Vec<Range<usize>> {
        if self.text.is_empty() {
            return Vec::new();
        }
        let (text, wanted) = (self.folded(buffer.text()), self.folded(self.text.clone()));
        let length = wanted.chars().count();
        let (mut chars, mut counted) = (0, 0);
        let mut found = Vec::new();
        for (at, _) in text.match_indices(&wanted) {
            let (before, after) = (text.get(..at), text.get(at + wanted.len()..));
            if self.whole_word && goes_on(before.unwrap_or_default(), &wanted, after.unwrap_or_default()) {
                continue;
            }
            chars += text.get(counted..at).map_or(0, |between| between.chars().count());
            counted = at;
            found.push(chars..chars + length);
        }
        found
    }

    /// The text to compare, with as many chars as `text`.
    fn folded(&self, mut text: String) -> String {
        if self.match_case {
            return text;
        }
        if text.is_ascii() {
            text.make_ascii_lowercase();
            return text;
        }
        text.chars().map(lower).collect()
    }
}

fn lower(letter: char) -> char {
    let mut lower = letter.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(only), None) => only,
        _ => letter,
    }
}

/// Whether a word reaches over an edge of `found`, which stands between `before` and `after`.
fn goes_on(before: &str, found: &str, after: &str) -> bool {
    let joined = |left: Option<char>, right: Option<char>| left.is_some_and(is_word) && right.is_some_and(is_word);
    joined(before.chars().next_back(), found.chars().next()) || joined(found.chars().next_back(), after.chars().next())
}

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
        let matches: Arc<[Range<usize>]> = query.find_in(buffer).into();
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
        query.find_in(&Buffer::new(text))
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
}
