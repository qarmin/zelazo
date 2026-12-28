use zelazo_ir::{TextPlacement, Token};
use zelazo_theme::Theme;

use super::*;

fn body() -> Typography {
    Theme::dark()
        .typography(&Token::from("type.body"))
        .expect("the body type")
}

#[test]
fn a_wrapped_text_starts_its_second_line_at_the_left_edge() {
    let mut engine = TextEngine::new();
    let typography = body();
    let one_line = engine.caret_offsets("hello world", &typography, WritingDirection::Ltr);
    let width = one_line[6] + 2.0;
    let places = engine.wrapped_carets(
        "hello world",
        &typography,
        width,
        TextAlign::Start,
        WritingDirection::Ltr,
    );
    assert_eq!(places.len(), 12);
    assert_eq!(places[0], CaretPlace { x: 0.0, line: 0 });
    assert_eq!(places[6], CaretPlace { x: 0.0, line: 1 }, "before the w");
    assert!((places[11].x - (one_line[11] - one_line[6])).abs() < 0.5);
    assert_eq!(places[11].line, 1);
    let wide = engine.wrapped_carets(
        "hello world",
        &typography,
        1000.0,
        TextAlign::Start,
        WritingDirection::Ltr,
    );
    assert!(wide.iter().all(|place| place.line == 0));
}

#[test]
fn a_line_break_starts_a_line_and_a_final_one_puts_the_caret_below() {
    let mut engine = TextEngine::new();
    let typography = body();
    let places = engine.wrapped_carets("ab\ncd\n", &typography, 1000.0, TextAlign::Start, WritingDirection::Ltr);
    assert_eq!(places.len(), 7);
    assert_eq!(places[3], CaretPlace { x: 0.0, line: 1 }, "before the c");
    assert_eq!(places[2].line, 0, "before the break");
    assert_eq!(places[6], CaretPlace { x: 0.0, line: 2 });
    assert_eq!(
        engine.wrapped_carets("", &typography, 100.0, TextAlign::Start, WritingDirection::Ltr),
        [CaretPlace::default()].into()
    );
}

#[test]
fn carets_of_aligned_lines_stand_where_the_lines_are_painted() {
    let (mut engine, typography) = (TextEngine::new(), body());
    let text = "one two\nx\n";
    let start = engine.wrapped_carets(text, &typography, 200.0, TextAlign::Start, WritingDirection::Ltr);
    for (align, share) in [(TextAlign::Center, 0.5), (TextAlign::End, 1.0)] {
        let placement = TextPlacement {
            align,
            ..TextPlacement::default()
        };
        let painted = engine.shape_placed(text, &typography, (200.0, 0.0, None), placement);
        let places = engine.wrapped_carets(text, &typography, 200.0, align, WritingDirection::Ltr);
        for (place, unaligned) in places.iter().zip(start.iter()) {
            let shift = painted
                .lines
                .get(place.line as usize)
                .map_or(200.0 * share, |line| line.x);
            assert!((place.x - unaligned.x - shift).abs() < 0.01, "{align:?} {place:?}");
        }
        assert_eq!(
            places.last().map(|place| (place.x, place.line)),
            Some((200.0 * share, 2))
        );
    }
}
