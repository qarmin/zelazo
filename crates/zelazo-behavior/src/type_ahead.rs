/// How long after a letter the next one still belongs to the same word.
pub const TYPE_AHEAD_MS: u64 = 1000;

/// Finds a row by the first letters of its name, typed one after another as in a file manager. The same letter again
/// goes on to the next row that starts with it. Fed with the time of the application's clock.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TypeAhead {
    /// What was typed so far, in lower case.
    typed: String,
    last_ms: u64,
}

impl TypeAhead {
    /// Takes `letter` typed at `now_ms` over `count` rows with `current` chosen, and returns the row to go to. `starts`
    /// says whether the row starts with a text given in lower case (see [`starts_with`]); a row that cannot be chosen
    /// answers no. A letter that fits nothing starts a new word, and is forgotten when that fits nothing either.
    pub fn letter(
        &mut self,
        letter: char,
        now_ms: u64,
        count: usize,
        current: Option<usize>,
        starts: impl Fn(usize, &str) -> bool,
    ) -> Option<usize> {
        if now_ms.saturating_sub(self.last_ms) > TYPE_AHEAD_MS {
            self.typed.clear();
        }
        self.last_ms = now_ms;
        let first = self.typed.is_empty();
        self.typed.extend(letter.to_lowercase());
        if !first && let Some(row) = find(&self.typed, count, current.unwrap_or(0), &starts) {
            return Some(row);
        }
        self.typed = letter.to_lowercase().collect();
        let row = find(&self.typed, count, current.map_or(0, |current| current + 1), &starts);
        if row.is_none() {
            self.typed.clear();
        }
        row
    }
}

/// The first row from `start` on, and from the top again past the last, that starts with `typed`.
fn find(typed: &str, count: usize, start: usize, starts: impl Fn(usize, &str) -> bool) -> Option<usize> {
    (0..count)
        .map(|step| (start + step) % count)
        .find(|&row| starts(row, typed))
}

/// Whether `name` starts with `typed`, which is in lower case, whatever the case of `name`.
pub fn starts_with(name: &str, typed: &str) -> bool {
    let mut letters = name.trim_start().chars().flat_map(char::to_lowercase);
    typed.chars().all(|letter| letters.next() == Some(letter))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: [&str; 5] = ["Alpha", "Sala", "Serwer", "sesja", "Żuraw"];

    struct List {
        typing: TypeAhead,
        chosen: Option<usize>,
    }

    impl List {
        fn new() -> Self {
            Self {
                typing: TypeAhead::default(),
                chosen: None,
            }
        }

        fn letter(&mut self, letter: char, at_ms: u64) -> Option<usize> {
            let starts = |row: usize, typed: &str| starts_with(NAMES[row], typed);
            let found = self.typing.letter(letter, at_ms, NAMES.len(), self.chosen, starts);
            self.chosen = found.or(self.chosen);
            found
        }
    }

    #[test]
    fn letters_typed_quickly_are_one_word_and_a_pause_starts_another() {
        let mut list = List::new();
        assert_eq!(list.letter('S', 5000), Some(1));
        assert_eq!(
            list.letter('e', 5200),
            Some(2),
            "a longer word goes on from the row it is at"
        );
        assert_eq!(list.letter('s', 5400), Some(3));
        assert_eq!(list.letter('a', 5400 + TYPE_AHEAD_MS + 1), Some(0));
        assert_eq!(list.letter('ż', 9000), Some(4));
    }

    #[test]
    fn the_same_letter_goes_round_the_rows_that_start_with_it() {
        let mut list = List::new();
        let rows: Vec<_> = (0..4).map(|step| list.letter('s', 100 * step)).collect();
        assert_eq!(rows, [Some(1), Some(2), Some(3), Some(1)]);
    }

    #[test]
    fn a_letter_that_fits_nothing_moves_nothing_and_is_forgotten() {
        let mut list = List::new();
        assert_eq!(list.letter('x', 0), None);
        assert_eq!(list.letter('s', 10), Some(1));
        assert_eq!(list.letter('x', 20), None);
        assert_eq!(list.letter('a', 30), Some(0));
        assert_eq!(
            TypeAhead::default().letter('a', 0, 0, None, |_, _| true),
            None,
            "no rows"
        );
        assert_eq!(
            TypeAhead::default().letter('a', 0, 2, Some(9), |_, _| true),
            Some(0),
            "a row that is gone"
        );
    }
}
