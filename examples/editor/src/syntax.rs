//! Colors for Rust, one line at a time: enough to show `CodeEditor::colors`, not a lexer (a comment or a string over
//! several lines is colored only where it starts).

use std::ops::Range;

use zelazo_ir::{Token, tokens::color};

const KEYWORDS: [&str; 34] = [
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "false", "fn", "for", "if",
    "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "static", "struct",
    "super", "trait", "true", "type", "use", "where",
];

pub fn rust_colors(line: &str) -> Vec<(Range<usize>, Token)> {
    let mut colors = Vec::new();
    let mut at = 0;
    while let Some(first) = line.get(at..).and_then(|rest| rest.chars().next()) {
        let rest = line.get(at..).unwrap_or_default();
        let (length, color) = if rest.starts_with("//") {
            (rest.len(), Some(color::ON_SURFACE_MUTED))
        } else if first == '"' {
            (string_length(rest), Some(color::SUCCESS))
        } else if first.is_ascii_digit() {
            (word_length(rest), Some(color::WARNING))
        } else if first.is_alphabetic() || first == '_' {
            let length = word_length(rest);
            let word = rest.get(..length).unwrap_or_default();
            (length, word_color(word))
        } else {
            (first.len_utf8(), None)
        };
        if let Some(color) = color {
            colors.push((at..at + length, Token::new(color)));
        }
        at += length;
    }
    colors
}

fn word_color(word: &str) -> Option<&'static str> {
    if KEYWORDS.contains(&word) {
        Some(color::ACCENT_TEXT)
    } else {
        word.starts_with(char::is_uppercase).then_some(color::INFO)
    }
}

fn word_length(text: &str) -> usize {
    text.find(|char: char| !char.is_alphanumeric() && char != '_')
        .unwrap_or(text.len())
}

/// Up to the closing quote, one after a backslash not being it.
fn string_length(text: &str) -> usize {
    let mut escaped = false;
    for (at, char) in text.char_indices().skip(1) {
        match char {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return at + 1,
            _ => {}
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_taken_apart_into_its_colors() {
        let line = r#"let żółw = Some("a\"b" + 12); // let"#;
        let parts: Vec<_> = rust_colors(line)
            .into_iter()
            .map(|(range, color)| (line.get(range).unwrap(), color))
            .collect();
        let expected = [
            ("let", color::ACCENT_TEXT),
            ("Some", color::INFO),
            (r#""a\"b""#, color::SUCCESS),
            ("12", color::WARNING),
            ("// let", color::ON_SURFACE_MUTED),
        ];
        assert_eq!(parts, expected.map(|(text, color)| (text, Token::new(color))));
    }

    #[test]
    fn a_string_that_does_not_end_goes_to_the_end_of_the_line() {
        assert_eq!(rust_colors("\"ab").len(), 1);
        assert!(rust_colors("").is_empty());
    }
}
