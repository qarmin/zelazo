//! Finding by a few letters of what is meant: `gcm` finds `Git: commit message`.

use std::ops::Range;

/// A letter right after the one matched before it.
const CONSECUTIVE: i32 = 8;
/// A letter that starts a word, or a hump of `CamelCase`.
const WORD_START: i32 = 10;
/// The first letter of the text, over `WORD_START`.
const TEXT_START: i32 = 4;
/// Each letter skipped between two matched ones.
const SKIPPED: i32 = 1;

/// Where the letters of a query were found in a text, and how well they fit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FuzzyMatch {
    /// The higher the better; only matches of one query compare.
    pub score: i32,
    /// The bytes of the text that matched, in order, neighbours joined.
    pub ranges: Vec<Range<usize>>,
}

/// Finds the letters of each word of `query` in `text`, in their order but not necessarily side by side, in any case;
/// the words themselves may come in any order. `None` when some word is not there; an empty query matches everything.
/// Of the places a word fits, the one with the most starts of words and letters side by side is taken.
pub fn fuzzy_match(query: &str, text: &str) -> Option<FuzzyMatch> {
    if !query.split_whitespace().all(|word| has_letters(word, text)) {
        return None;
    }
    let letters = Letters::of(text);
    let mut found = FuzzyMatch::default();
    let mut places = Vec::new();
    for word in query.split_whitespace() {
        let word: Vec<char> = word.chars().map(folded).collect();
        let (score, matched) = letters.find(&word)?;
        found.score += score;
        places.extend(matched);
    }
    places.sort_unstable();
    places.dedup();
    for place in places {
        let range = letters.range(place, text.len());
        match found.ranges.last_mut() {
            Some(last) if last.end == range.start => last.end = range.end,
            _ => found.ranges.push(range),
        }
    }
    Some(found)
}

/// Whether the letters of `word` are in `text` in their order: most texts of a long list fail here, without an
/// allocation.
pub(crate) fn has_letters(word: &str, text: &str) -> bool {
    let mut letters = text.chars().map(folded);
    word.chars()
        .map(folded)
        .all(|wanted| letters.any(|letter| letter == wanted))
}

fn folded(char: char) -> char {
    if char.is_ascii() {
        char.to_ascii_lowercase()
    } else {
        char.to_lowercase().next().unwrap_or(char)
    }
}

struct Letter {
    at: usize,
    folded: char,
    /// What a match here is worth.
    bonus: i32,
}

struct Letters(Vec<Letter>);

/// The best way to match the letters of a word up to one, ending at a letter of the text.
#[derive(Clone, Copy)]
struct Best {
    score: i32,
    /// The letter of the text the letter before was matched to.
    before: usize,
}

impl Letters {
    fn of(text: &str) -> Self {
        let mut before: Option<char> = None;
        let letters = text.char_indices().map(|(at, char)| {
            let starts = before.is_none_or(|before| {
                let word = char.is_alphanumeric() && !before.is_alphanumeric();
                let hump = char.is_uppercase() && before.is_lowercase();
                word || hump
            });
            let bonus = i32::from(starts) * WORD_START + i32::from(before.is_none()) * TEXT_START;
            before = Some(char);
            Letter {
                at,
                folded: folded(char),
                bonus,
            }
        });
        Self(letters.collect())
    }

    fn range(&self, place: usize, end: usize) -> Range<usize> {
        let at = |place: usize| self.0.get(place).map_or(end, |letter| letter.at);
        at(place)..at(place + 1)
    }

    fn find(&self, word: &[char]) -> Option<(i32, Vec<usize>)> {
        let mut rows: Vec<Vec<Option<Best>>> = Vec::with_capacity(word.len());
        for wanted in word {
            let row = self.row(*wanted, rows.last());
            row.iter().any(Option::is_some).then_some(())?;
            rows.push(row);
        }
        let ends = rows.last()?.iter().enumerate();
        // The first of equals: what matches earlier reads as the better one.
        let (mut place, best) = ends
            .filter_map(|(place, best)| Some((place, (*best)?)))
            .reduce(|kept, next| if next.1.score > kept.1.score { next } else { kept })?;
        let mut places = Vec::with_capacity(word.len());
        for row in rows.iter().rev() {
            places.push(place);
            place = row.get(place).copied().flatten()?.before;
        }
        Some((best.score, places))
    }

    /// The best matches that end with `wanted` at each letter, after those of the letter before it in the word.
    fn row(&self, wanted: char, before: Option<&Vec<Option<Best>>>) -> Vec<Option<Best>> {
        // The best match of the letters before that ended somewhere earlier, less what was skipped since.
        let mut gapped: Option<Best> = None;
        let mut beside: Option<Best> = None;
        let mut row = Vec::with_capacity(self.0.len());
        for (place, letter) in self.0.iter().enumerate() {
            let from = match before {
                None => Some(Best { score: 0, before: 0 }),
                Some(_) => better(
                    beside.map(|best| Best {
                        score: best.score + CONSECUTIVE,
                        ..best
                    }),
                    gapped,
                ),
            };
            row.push(from.filter(|_| letter.folded == wanted).map(|from| Best {
                score: from.score + letter.bonus,
                ..from
            }));
            gapped = better(gapped, beside).map(|best| Best {
                score: best.score - SKIPPED,
                ..best
            });
            beside = before
                .and_then(|row| row.get(place).copied().flatten())
                .map(|best| Best {
                    score: best.score,
                    before: place,
                });
        }
        row
    }
}

fn better(one: Option<Best>, other: Option<Best>) -> Option<Best> {
    match (one, other) {
        (Some(one), Some(other)) if other.score > one.score => Some(other),
        (one, other) => one.or(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marked(query: &str, text: &str) -> Option<String> {
        let mut shown = text.to_owned();
        for range in fuzzy_match(query, text)?.ranges.iter().rev() {
            shown.insert(range.end, ']');
            shown.insert(range.start, '[');
        }
        Some(shown)
    }

    fn best<'a>(query: &str, texts: &[&'a str]) -> &'a str {
        let score = |text: &str| fuzzy_match(query, text).map(|found| found.score);
        let mut found: Vec<_> = texts.iter().filter_map(|text| Some((score(text)?, *text))).collect();
        found.sort_by_key(|(score, _)| -score);
        found.first().unwrap().1
    }

    #[test]
    fn letters_are_found_in_order_at_the_starts_of_words_first() {
        assert_eq!(
            marked("gcm", "Git: commit message").unwrap(),
            "[G]it: [c]ommit [m]essage"
        );
        assert_eq!(
            marked("of", "Unfold the folder: Open File").unwrap(),
            "Unfold the folder: [O]pen [F]ile"
        );
        assert_eq!(marked("nw", "openNewWindow").unwrap(), "open[N]ew[W]indow");
        assert_eq!(marked("mcg", "Git: commit message"), None);
    }

    #[test]
    fn letters_side_by_side_win_over_scattered_ones() {
        assert_eq!(marked("save", "Same value: Save").unwrap(), "Same value: [Save]");
        assert_eq!(best("save", &["Set a viewport edge", "Save"]), "Save");
        assert_eq!(best("fin", &["Format the inner line", "Find"]), "Find");
    }

    #[test]
    fn words_match_in_any_order_and_each_has_to() {
        assert_eq!(marked("file save", "Save File").unwrap(), "[Save] [File]");
        assert_eq!(marked("save all", "Save File"), None);
        assert_eq!(fuzzy_match("  ", "anything"), Some(FuzzyMatch::default()));
        assert_eq!(fuzzy_match("a", ""), None);
    }

    #[test]
    fn other_alphabets_match_in_any_case_at_whole_letters() {
        assert_eq!(marked("ŻÓŁ", "zamknij żółty").unwrap(), "zamknij [żół]ty");
        assert_eq!(marked("i", "İx").unwrap(), "[İ]x");
    }

    #[test]
    fn a_long_text_does_not_overflow_the_count() {
        let text = format!("a{}b", "x".repeat(5000));
        assert!(fuzzy_match("ab", &text).unwrap().score < 0);
    }
}
