//! Hebrew words measured, cut and selected. No embedded font has the letters, so each is the box of a missing glyph,
//! as wide as any column of the mono font.

use std::num::NonZeroU8;

use zelazo_ir::{TextAlign, Token};
use zelazo_text::TextEngine;
use zelazo_theme::{Theme, Typography};

const WORD: &str = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}";

fn mono() -> Typography {
    Theme::dark()
        .typography(&Token::from("type.mono"))
        .expect("the mono type")
}

fn columns(offsets: &[f32], advance: f32) -> Vec<f32> {
    offsets.iter().map(|x| (x / advance).round()).collect()
}

#[test]
fn a_caret_after_the_last_letter_stands_where_the_next_one_goes() {
    let mut engine = TextEngine::new();
    let letter = engine.shape(WORD, &mono(), None).width / 4.0;
    let offsets = engine.caret_offsets(WORD, &mono());
    assert_eq!(columns(&offsets, letter), [4.0, 3.0, 2.0, 1.0, 0.0]);
    let places = engine.wrapped_carets(WORD, &mono(), 500.0, TextAlign::Start);
    let places: Vec<f32> = places.iter().map(|place| place.x).collect();
    assert_eq!(places, *offsets);
}

#[test]
fn a_cut_text_keeps_as_many_letters_as_fit() {
    let mut engine = TextEngine::new();
    let line = WORD.repeat(5);
    let letter = engine.shape(WORD, &mono(), None).width / 4.0;
    let dots = engine.shape("\u{2026}", &mono(), None).width;
    let room = 6.5 * letter + dots;
    let kept = |text: &str| text.chars().filter(|&ch| ch != '\u{2026}' && ch != '\n').count();
    assert_eq!(kept(&engine.elide(&line, &mono(), room)), 6);
    assert_eq!(kept(&engine.elide_middle(&line, &mono(), room)), 6);
    let two = engine.elide_lines(&line, &mono(), Some(room), NonZeroU8::new(2).unwrap());
    let rows: Vec<usize> = two.lines().map(kept).collect();
    assert_eq!(rows.len(), 2);
    assert!(rows[0] >= 6 && rows[1] == 6, "{rows:?}");
}

#[test]
fn a_selection_over_a_change_of_direction_has_a_part_on_each_side() {
    let mut engine = TextEngine::new();
    let text = format!("ab {WORD} cd");
    let letter = engine.shape("0", &mono(), None).width;
    let mut parts = |chars, wrapped| -> Vec<(u32, f32, f32)> {
        let spans = engine.selected_spans(&text, &mono(), &chars, wrapped);
        let column = |x: f32| (x / letter).round();
        let part = |span: &zelazo_text::SelectedSpan| (span.line, column(span.left), column(span.right));
        spans.iter().map(part).collect()
    };
    assert_eq!(parts(1..5, None), [(0, 1.0, 3.0), (0, 5.0, 7.0)]);
    assert_eq!(parts(0..10, None), [(0, 0.0, 10.0)], "all of it is one part");
    assert_eq!(parts(4..4, None), []);
    let narrow = 7.5 * letter;
    let start = parts(1..9, Some((narrow, TextAlign::Start)));
    assert_eq!(start, [(0, 1.0, 8.0), (1, 0.0, 1.0)], "the space at the end hangs");
    let end = parts(8..9, Some((8.0 * letter, TextAlign::End)));
    assert_eq!(end, [(1, 6.0, 7.0)]);
}
