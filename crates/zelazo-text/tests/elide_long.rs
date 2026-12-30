//! A text of many kilobytes is cut where a short one with the same beginning and end is.

use std::num::NonZeroU8;

use zelazo_ir::{TextOverflow, Token, WritingDirection};
use zelazo_text::TextEngine;
use zelazo_theme::{Theme, Typography};

const WORDS: [&str; 4] = [
    "Ąę jumps over the lazy dog, ",
    "var a=1;",
    "W\u{301}ill \u{5e9}\u{5dc}\u{5d5}\u{5dd} fi ffl 12 ",
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd} ab ",
];
const WIDTHS: [f32; 5] = [0.0, 7.0, 90.5, 333.0, 1200.0];
const DIRECTIONS: [WritingDirection; 2] = [WritingDirection::Ltr, WritingDirection::Rtl];

fn body() -> Typography {
    Theme::dark()
        .typography(&Token::from("type.body"))
        .expect("the body text of the theme")
}

fn long(words: &str) -> String {
    words.repeat(200_000 / words.len())
}

/// About as much of `words` as is never looked at in parts.
fn short(words: &str) -> String {
    words.repeat(4000 / words.len())
}

#[test]
fn a_long_line_ends_where_a_short_one_does() {
    let mut engine = TextEngine::new();
    for words in WORDS {
        for width in WIDTHS {
            for direction in DIRECTIONS {
                let cut = engine.elide(&long(words), &body(), width, direction);
                assert_eq!(
                    cut,
                    engine.elide(&short(words), &body(), width, direction),
                    "{width} {direction:?}"
                );
                assert_eq!(
                    engine.measure(&long(words), &body(), Some(width), TextOverflow::Ellipsis, direction),
                    engine.measure(&short(words), &body(), Some(width), TextOverflow::Ellipsis, direction),
                );
            }
        }
    }
}

#[test]
fn a_long_line_loses_its_middle_as_a_short_one_does() {
    let mut engine = TextEngine::new();
    for words in WORDS {
        for width in WIDTHS {
            for direction in DIRECTIONS {
                let cut = engine.elide_middle(&long(words), &body(), width, direction);
                let known = engine.elide_middle(&short(words), &body(), width, direction);
                assert_eq!(cut, known, "{width} {direction:?}");
            }
        }
    }
}

#[test]
fn a_long_text_ends_after_the_lines_a_short_one_does() {
    let mut engine = TextEngine::new();
    let paragraphs = format!("{}\n\n{}\n", "Some words ".repeat(7), "n".repeat(300));
    for words in WORDS.into_iter().chain([paragraphs.as_str()]) {
        for width in WIDTHS.into_iter().skip(2).take(2) {
            for lines in [1, 2, 3].map(|lines| NonZeroU8::new(lines).unwrap()) {
                for direction in DIRECTIONS {
                    let cut = engine.elide_lines(&long(words), &body(), Some(width), lines, direction);
                    let known = engine.elide_lines(&short(words), &body(), Some(width), lines, direction);
                    assert_eq!(cut, known, "{width} {lines} {direction:?}");
                }
            }
        }
    }
}

#[test]
fn a_long_line_that_fits_is_whole() {
    let mut engine = TextEngine::new();
    let text = long(WORDS[0]);
    assert_eq!(
        *engine.elide(&text, &body(), f32::INFINITY, WritingDirection::Ltr),
        *text
    );
    assert_eq!(*engine.elide_middle(&text, &body(), 1e9, WritingDirection::Ltr), *text);
}
