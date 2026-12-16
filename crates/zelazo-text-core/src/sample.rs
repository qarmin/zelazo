//! Generated text for the "add N lines" and "N lines to the clipboard" buttons of the editor example, so large
//! documents are made with one click instead of by hand. Deterministic: the same arguments give the same text.

use std::fmt::Write as _;

const WORDS: [&str; 16] = [
    "alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india", "juliet", "kilo", "lima",
    "mike", "november", "oscar", "papa",
];

/// `count` lines numbered from `first` (1-based, so `first` is the number of the first line), each ending in `\n`.
pub fn lines(first: usize, count: usize) -> String {
    let mut text = String::with_capacity(count * 72);
    for number in first..first + count {
        let _ = write!(text, "{number:08}: ");
        for step in 0..8 {
            if step > 0 {
                text.push(' ');
            }
            text.push_str(
                WORDS
                    .get((number.wrapping_mul(31) + step * 7) % WORDS.len())
                    .copied()
                    .unwrap_or_default(),
            );
        }
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_numbered_and_deterministic() {
        let text = lines(5, 3);
        assert_eq!(text, lines(5, 3));
        let numbers: Vec<&str> = text.lines().map(|l| l.split(':').next().unwrap_or_default()).collect();
        assert_eq!(numbers, ["00000005", "00000006", "00000007"]);
        assert!(text.ends_with('\n'));
    }

    #[test]
    fn a_million_lines_are_cheap_to_make() {
        assert_eq!(lines(1, 1_000_000).lines().count(), 1_000_000);
    }
}
