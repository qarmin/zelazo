use zelazo_ir::{TextAlign, TextOverflow, TextPlacement, Token, WritingDirection};
use zelazo_theme::{TextAdvances, Theme, Typography};

use super::*;

const URL: &str = "see example_with_a_very_long_name_that_has_no_place_to_break_at_all/query=1 there";
const HEBREW: &str =
    "\u{5d0}\u{5d1}\u{5d2}\u{5d3}\u{5d4}\u{5d5}\u{5d6}\u{5d7}\u{5d8}\u{5d9}\u{5da}\u{5db}\u{5dc}\u{5dd}";
const ROOM: f32 = 90.0;

fn body(advances: TextAdvances) -> Typography {
    let body = Theme::dark().typography(&Token::from("type.body")).unwrap();
    Typography { advances, ..body }
}

fn breaking(direction: WritingDirection) -> TextPlacement {
    TextPlacement {
        overflow: TextOverflow::BreakWords,
        direction: Some(direction),
        ..TextPlacement::default()
    }
}

#[test]
fn no_line_is_wider_than_its_room_and_none_of_the_text_is_lost() {
    let texts = [
        URL.to_owned(),
        "m".repeat(100),
        format!("{HEBREW}{HEBREW} ab"),
        format!("short\n{}\n\nend", "word".repeat(20)),
        "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}".repeat(12),
    ];
    for advances in [TextAdvances::Fractional, TextAdvances::Pixel] {
        let typography = body(advances);
        for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
            for text in &texts {
                let mut engine = TextEngine::new();
                let shaped = engine.shape_placed(text, &typography, (ROOM, 400.0, None), breaking(direction));
                let mut next = 0;
                for line in &shaped.lines {
                    assert!(
                        line.width <= ROOM + 1.0,
                        "{text:?} {direction:?} {advances:?}: {}",
                        line.width
                    );
                    assert_eq!(line.text.start, next, "{text:?}");
                    assert!(text.is_char_boundary(line.text.end));
                    next = line.text.end;
                }
                assert_eq!(next, text.len(), "{text:?}");
                let (width, height) =
                    engine.measure(text, &typography, Some(ROOM), TextOverflow::BreakWords, direction);
                assert!(width <= ROOM + 1.0);
                assert_eq!(height, shaped.height, "{text:?} is measured as it is painted");
            }
        }
    }
}

#[test]
fn a_caret_stands_on_the_line_its_char_is_painted_on() {
    for advances in [TextAdvances::Fractional, TextAdvances::Pixel] {
        let typography = body(advances);
        for text in [URL.to_owned(), format!("ab\n{HEBREW}{HEBREW}")] {
            for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
                let mut engine = TextEngine::new();
                let places = engine.wrapped_carets(&text, &typography, ROOM, TextAlign::Start, direction);
                let shaped = engine.shape_placed(&text, &typography, (ROOM, 400.0, None), breaking(direction));
                for ((byte, char), place) in text.char_indices().zip(places.iter()) {
                    let line = shaped.lines.iter().position(|line| line.text.contains(&byte)).unwrap();
                    assert_eq!(
                        place.line as usize, line,
                        "{char:?} at {byte} {direction:?} {advances:?}"
                    );
                    assert!((-1.0..=ROOM + 1.0).contains(&place.x), "{char:?} at {byte}: {place:?}");
                }
            }
        }
    }
}

#[test]
fn a_word_wider_than_the_room_starts_a_line_of_its_own_and_a_text_without_one_is_the_wrapped_text() {
    let mut engine = TextEngine::new();
    let typography = body(TextAdvances::Fractional);
    let shaped = engine.shape_breaking(URL, &typography, ROOM, Base::Own);
    assert_eq!(URL.get(shaped.lines[0].text.clone()), Some("see "));
    let plain = "words that all fit in the room they have";
    let whole = engine.shape(plain, &typography, Some(ROOM));
    assert!(Arc::ptr_eq(
        &whole,
        &engine.shape_breaking(plain, &typography, ROOM, Base::Own)
    ));
}
